//! Hardware-friendly Win32 click-through layered HUD for live mouse stroke trail & action hint.

use gs_core::Point2;

/// Updates the screen mouse trail & action hint pill around `points`.
pub fn update_trail_overlay(points: &[Point2], stroke_argb: u32, width_px: f32, hint: Option<&str>) {
    #[cfg(windows)]
    win_impl::update(points, stroke_argb, width_px, hint);
    #[cfg(not(windows))]
    let _ = (points, stroke_argb, width_px, hint);
}

/// Immediately hides the mouse trail HUD overlay (`0%` idle overhead).
pub fn hide_trail_overlay() {
    #[cfg(windows)]
    win_impl::hide();
}

#[cfg(windows)]
mod win_impl {
    use super::Point2;
    use std::cell::RefCell;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DIB_RGB_COLORS,
        DeleteDC, DeleteObject, DrawTextW, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
        FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FONT_QUALITY, GetMonitorInfoW,
        HBITMAP, HDC, HFONT, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
        SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SW_HIDE,
        SW_SHOWNOACTIVATE, ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WNDCLASSW, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows::core::PCWSTR;

    struct OverlaySurface {
        hwnd: HWND,
        mem_dc: HDC,
        bmp: HBITMAP,
        bits: *mut u32,
        w: i32,
        h: i32,
        font: HFONT,
    }

    impl Drop for OverlaySurface {
        fn drop(&mut self) {
            if !self.bmp.0.is_null() {
                let _ = unsafe { DeleteObject(self.bmp.into()) };
            }
            if !self.font.0.is_null() {
                let _ = unsafe { DeleteObject(self.font.into()) };
            }
            if !self.mem_dc.0.is_null() {
                let _ = unsafe { DeleteDC(self.mem_dc) };
            }
            if !self.hwnd.0.is_null() {
                let _ = unsafe { DestroyWindow(self.hwnd) };
            }
        }
    }

    unsafe extern "system" fn overlay_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    thread_local! {
        static SURFACE: RefCell<Option<OverlaySurface>> = const { RefCell::new(None) };
    }

    pub fn hide() {
        SURFACE.with(|cell| {
            if let Some(s) = cell.borrow().as_ref()
                && !s.hwnd.0.is_null()
            {
                let _ = unsafe { ShowWindow(s.hwnd, SW_HIDE) };
            }
        });
    }

    pub fn update(points: &[Point2], stroke_argb: u32, width_px: f32, hint: Option<&str>) {
        if points.len() < 2 {
            hide();
            return;
        }
        let mut min_x = i32::MAX;
        let mut max_x = i32::MIN;
        let mut min_y = i32::MAX;
        let mut max_y = i32::MIN;
        for p in points {
            min_x = min_x.min(p.x);
            max_x = max_x.max(p.x);
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
        }

        let tail = points
            .last()
            .copied()
            .unwrap_or(gs_core::Point2 { x: 0, y: 0 });
        let mon = unsafe { MonitorFromPoint(POINT { x: tail.x, y: tail.y }, MONITOR_DEFAULTTONEAREST) };
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let has_mon = unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool();

        let pad = 28_i32;
        let hud_h = if hint.is_some() { 52_i32 } else { 0_i32 };
        let min_w = if hint.is_some() { 260_i32 } else { 64_i32 };
        let raw_w = (max_x - min_x + pad * 2).clamp(min_w, 2000);
        let raw_h = (max_y - min_y + pad * 2 + hud_h).clamp(72, 1300);
        let mut origin_x = min_x - pad;
        let mut origin_y = min_y - pad;
        if has_mon {
            let max_ox = (mi.rcWork.right - raw_w).max(mi.rcWork.left);
            let max_oy = (mi.rcWork.bottom - raw_h).max(mi.rcWork.top);
            origin_x = origin_x.clamp(mi.rcWork.left, max_ox);
            origin_y = origin_y.clamp(mi.rcWork.top, max_oy);
        }

        SURFACE.with(|cell| {
            let mut slot = cell.borrow_mut();
            let surface = slot.get_or_insert_with(create_overlay);
            if surface.hwnd.0.is_null() {
                return;
            }
            if !ensure_bitmap(surface, raw_w, raw_h) {
                return;
            }

            let pixel_len = (surface.w * surface.h) as usize;
            let buf = unsafe { std::slice::from_raw_parts_mut(surface.bits, pixel_len) };
            buf.fill(0);

            let radius = (width_px * 0.5).clamp(2.0, 12.0);
            let a = ((stroke_argb >> 24) & 0xff) as f32 / 255.0;
            let r = ((stroke_argb >> 16) & 0xff) as f32;
            let g = ((stroke_argb >> 8) & 0xff) as f32;
            let b = (stroke_argb & 0xff) as f32;

            for pair in points.windows(2) {
                let x0 = (pair[0].x - origin_x) as f32;
                let y0 = (pair[0].y - origin_y) as f32;
                let x1 = (pair[1].x - origin_x) as f32;
                let y1 = (pair[1].y - origin_y) as f32;
                draw_aa_segment(buf, surface.w, surface.h, x0, y0, x1, y1, radius, a, r, g, b);
            }

            if let Some(label) = hint
                && !label.is_empty()
            {
                let pill_w = 244.min(surface.w - 16);
                let pill_h = 38;
                let px0 = (surface.w - pill_w) / 2;
                let py0 = surface.h - pill_h - 8;
                draw_pill_bg(buf, surface.w, surface.h, px0, py0, pill_w, pill_h);

                unsafe {
                    let old_font = SelectObject(surface.mem_dc, surface.font.into());
                    let _ = SetBkMode(surface.mem_dc, TRANSPARENT);
                    let _ = SetTextColor(surface.mem_dc, COLORREF(0x00F8_FAFC));
                    let mut rc = RECT {
                        left: px0 + 8,
                        top: py0,
                        right: px0 + pill_w - 8,
                        bottom: py0 + pill_h,
                    };
                    let mut wide: Vec<u16> = label.encode_utf16().collect();
                    let _ = DrawTextW(
                        surface.mem_dc,
                        &mut wide,
                        &mut rc,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                    let _ = SelectObject(surface.mem_dc, old_font);
                }
                // Fix GDI DrawTextW zeroed alpha byte inside the pill rect.
                fix_pill_alpha(buf, surface.w, surface.h, px0, py0, pill_w, pill_h);
            }

            let dst_pt = POINT {
                x: origin_x,
                y: origin_y,
            };
            let dst_sz = SIZE {
                cx: surface.w,
                cy: surface.h,
            };
            let src_pt = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            unsafe {
                let _ = ShowWindow(surface.hwnd, SW_SHOWNOACTIVATE);
                let _ = UpdateLayeredWindow(
                    surface.hwnd,
                    None,
                    Some(&dst_pt),
                    Some(&dst_sz),
                    Some(surface.mem_dc),
                    Some(&src_pt),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
            }
        });
    }

    fn create_overlay() -> OverlaySurface {
        let hmod = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let cls: Vec<u16> = "GestureSignRsTrailHud\0".encode_utf16().collect();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(overlay_wnd_proc),
            hInstance: hmod.into(),
            hbrBackground: unsafe { CreateSolidBrush(COLORREF(0)) },
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        unsafe { RegisterClassW(&wc) };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE,
                PCWSTR(cls.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(hmod.into()),
                None,
            )
            .unwrap_or_default()
        };
        let mem_dc = unsafe { CreateCompatibleDC(None) };
        let face: Vec<u16> = "Microsoft YaHei UI\0".encode_utf16().collect();
        let font = unsafe {
            CreateFontW(
                -18,
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                FONT_CHARSET(1),
                FONT_OUTPUT_PRECISION(0),
                FONT_CLIP_PRECISION(0),
                FONT_QUALITY(5),
                0,
                PCWSTR(face.as_ptr()),
            )
        };
        OverlaySurface {
            hwnd,
            mem_dc,
            bmp: HBITMAP::default(),
            bits: std::ptr::null_mut(),
            w: 0,
            h: 0,
            font,
        }
    }

    fn ensure_bitmap(s: &mut OverlaySurface, w: i32, h: i32) -> bool {
        if !s.bmp.0.is_null() && s.w == w && s.h == h {
            return true;
        }
        if !s.bmp.0.is_null() {
            let _ = unsafe { DeleteObject(s.bmp.into()) };
            s.bmp = HBITMAP::default();
            s.bits = std::ptr::null_mut();
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut raw_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(bmp) = (unsafe { CreateDIBSection(Some(s.mem_dc), &bmi, DIB_RGB_COLORS, &mut raw_ptr, None, 0) }) else {
            return false;
        };
        if raw_ptr.is_null() {
            let _ = unsafe { DeleteObject(bmp.into()) };
            return false;
        }
        let _ = unsafe { SelectObject(s.mem_dc, bmp.into()) };
        s.bmp = bmp;
        s.bits = raw_ptr.cast::<u32>();
        s.w = w;
        s.h = h;
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_aa_segment(
        buf: &mut [u32],
        w: i32,
        h: i32,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        radius: f32,
        alpha: f32,
        r: f32,
        g: f32,
        b: f32,
    ) {
        let bx0 = ((x0.min(x1) - radius - 2.0).floor() as i32).max(0);
        let bx1 = ((x0.max(x1) + radius + 2.0).ceil() as i32).min(w - 1);
        let by0 = ((y0.min(y1) - radius - 2.0).floor() as i32).max(0);
        let by1 = ((y0.max(y1) + radius + 2.0).ceil() as i32).min(h - 1);
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len_sq = vx * vx + vy * vy;

        for py in by0..=by1 {
            for px in bx0..=bx1 {
                let wx = (px as f32) + 0.5 - x0;
                let wy = (py as f32) + 0.5 - y0;
                let t = if len_sq > 1e-4 {
                    ((wx * vx + wy * vy) / len_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let dx = wx - t * vx;
                let dy = wy - t * vy;
                let dist = (dx * dx + dy * dy).sqrt();
                let cov = (radius + 0.8 - dist).clamp(0.0, 1.0) * alpha;
                if cov <= 0.01 {
                    continue;
                }
                let idx = (py * w + px) as usize;
                let dst = buf[idx];
                let da = ((dst >> 24) & 0xff) as f32 / 255.0;
                if cov > da {
                    let pa = (cov * 255.0).round().clamp(0.0, 255.0) as u32;
                    let pr = (r * cov).round().clamp(0.0, 255.0) as u32;
                    let pg = (g * cov).round().clamp(0.0, 255.0) as u32;
                    let pb = (b * cov).round().clamp(0.0, 255.0) as u32;
                    buf[idx] = (pa << 24) | (pr << 16) | (pg << 8) | pb;
                }
            }
        }
    }

    fn draw_pill_bg(buf: &mut [u32], w: i32, h: i32, x0: i32, y0: i32, pw: i32, ph: i32) {
        let radius = (ph as f32) * 0.5;
        let x1 = (x0 + pw).min(w);
        let y1 = (y0 + ph).min(h);
        for py in y0.max(0)..y1 {
            for px in x0.max(0)..x1 {
                let lx = (px - x0) as f32 + 0.5;
                let ly = (py - y0) as f32 + 0.5;
                let cx = lx.clamp(radius, (pw as f32) - radius);
                let cy = radius;
                let d = ((lx - cx).powi(2) + (ly - cy).powi(2)).sqrt();
                if d <= radius {
                    buf[(py * w + px) as usize] = 0xDE_0F172A; // ~87% dark slate pill
                }
            }
        }
    }

    fn fix_pill_alpha(buf: &mut [u32], w: i32, h: i32, x0: i32, y0: i32, pw: i32, ph: i32) {
        let x1 = (x0 + pw).min(w);
        let y1 = (y0 + ph).min(h);
        for py in y0.max(0)..y1 {
            for px in x0.max(0)..x1 {
                let idx = (py * w + px) as usize;
                let px_val = buf[idx];
                if (px_val >> 24) == 0 && (px_val & 0x00FF_FFFF) != 0 {
                    buf[idx] = px_val | 0xFF00_0000;
                }
            }
        }
    }
}
