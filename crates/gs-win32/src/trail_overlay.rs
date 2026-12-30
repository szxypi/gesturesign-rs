//! Hardware-friendly Win32 click-through layered HUD for live mouse stroke trail & action hint.
//!
//! Optimized for multi-monitor, mixed-DPI (100%–400%), high-resolution (4K/8K/Ultrawide),
//! and high-refresh (60Hz–360Hz+) configurations:
//! - A pooled DIB and independently sized viewport reduce allocations and full uploads.
//! - Retained segments and partial uploads keep redraws local to the tip and hint.
//! - Cross-monitor stroke bounding + active-monitor taskbar-safe pill clamping prevents dead-zone clipping.
//! - Dynamic `HFONT` scaling & `DT_CALCRECT` pill sizing adapt smoothly per monitor DPI.

use crate::display::DisplayMetrics;
use gs_core::Point2;

const MAX_SURFACE_W: i32 = 4096;
const MAX_SURFACE_H: i32 = 2560;
const TRAIL_PADDING: f32 = 24.0;
#[cfg(any(windows, test))]
const MIN_HINT_WIDTH: f32 = 156.0;

/// Portable computed placement of the overlay surface and centered HUD action pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayLayout {
    /// Virtual-screen left X of overlay window.
    pub origin_x: i32,
    /// Virtual-screen top Y of overlay window.
    pub origin_y: i32,
    /// Visible surface width (px).
    pub width: i32,
    /// Visible surface height (px).
    pub height: i32,
    /// Pill rect `(x, y, w, h)` relative to `(origin_x, origin_y)` if a hint is displayed.
    pub pill_rect: Option<(i32, i32, i32, i32)>,
}

/// Computes DPI-scaled, cross-monitor-safe overlay surface and active-monitor HUD pill placement.
#[must_use]
pub fn compute_overlay_layout(
    points: &[Point2],
    mon: &DisplayMetrics,
    pill_size: Option<(i32, i32)>,
) -> Option<OverlayLayout> {
    if points.len() < 2 {
        return None;
    }
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    for p in points {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }

    let tail = *points.last()?;
    let pad = (TRAIL_PADDING * mon.dpi_scale).round() as i32;
    let mut left = min_x - pad;
    let mut right = max_x + pad;
    let mut top = min_y - pad;
    let mut bottom = max_y + pad;

    let mut abs_pill = None;
    if let Some((pw, ph)) = pill_size {
        let (wl, wt, wr, wb) = mon.work_rect;
        let margin = (10.0 * mon.dpi_scale).round() as i32;
        let max_pw = ((wr - wl) - margin * 2).max(64);
        let eff_pw = pw.clamp(64, max_pw);
        let max_ph = ((wb - wt) - margin * 2).max(28);
        let eff_ph = ph.clamp(28, max_ph);

        let cx = ((min_x + max_x) / 2).clamp(wl + margin + eff_pw / 2, (wr - margin - eff_pw / 2).max(wl + margin + eff_pw / 2));
        let p_left = (cx - eff_pw / 2).clamp(wl + margin, (wr - margin - eff_pw).max(wl + margin));
        let p_top = (bottom + 4).clamp(wt + margin, (wb - margin - eff_ph).max(wt + margin));
        let p_right = p_left + eff_pw;
        let p_bottom = p_top + eff_ph;

        left = left.min(p_left - 8);
        top = top.min(p_top - 4);
        right = right.max(p_right + 8);
        bottom = bottom.max(p_bottom + 8);
        abs_pill = Some((p_left, p_top, eff_pw, eff_ph));
    }

    let (vl, vt, vr, vb) = mon.virtual_rect;
    let virt_w = (vr - vl).max(64);
    let virt_h = (vb - vt).max(64);
    let min_w = (64.0 * mon.dpi_scale).round() as i32;
    let min_h = (64.0 * mon.dpi_scale).round() as i32;

    let mut width = (right - left).clamp(min_w, MAX_SURFACE_W.min(virt_w));
    let mut height = (bottom - top).clamp(min_h, MAX_SURFACE_H.min(virt_h));
    width = width.min(virt_w);
    height = height.min(virt_h);

    let mut origin_x = if right - left > width {
        tail.x - width / 2
    } else {
        left
    };
    let mut origin_y = if bottom - top > height {
        tail.y - height / 2
    } else {
        top
    };

    if let Some((pl, pt, pw, ph)) = abs_pill {
        if pl < origin_x {
            origin_x = pl - 8;
        } else if pl + pw + 8 > origin_x + width {
            origin_x = pl + pw + 8 - width;
        }
        if pt < origin_y {
            origin_y = pt - 4;
        } else if pt + ph + 8 > origin_y + height {
            origin_y = pt + ph + 8 - height;
        }
    }

    let max_ox = (vr - width).max(vl);
    let max_oy = (vb - height).max(vt);
    origin_x = origin_x.clamp(vl, max_ox);
    origin_y = origin_y.clamp(vt, max_oy);

    let pill_rect = abs_pill.map(|(pl, pt, pw, ph)| {
        let rx = (pl - origin_x).clamp(4, (width - pw - 4).max(4));
        let ry = (pt - origin_y).clamp(4, (height - ph - 4).max(4));
        (rx, ry, pw, ph)
    });

    Some(OverlayLayout {
        origin_x,
        origin_y,
        width,
        height,
        pill_rect,
    })
}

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

#[cfg(any(windows, test))]
mod raster;

#[cfg(windows)]
mod win_impl {
    use super::raster::{Pen, TrailRaster, Update, bitmap_capacity};
    use super::{MIN_HINT_WIDTH, OverlayLayout, Point2, compute_overlay_layout};
    use crate::display::{
        ensure_thread_per_monitor_dpi, invalidate_display_cache, monitor_metrics_at,
    };
    use std::cell::RefCell;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
        CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DIB_RGB_COLORS,
        DT_CALCRECT, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject,
        DrawTextW, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FONT_QUALITY,
        GdiFlush, HBITMAP, HDC, HFONT, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_TOPMOST, RegisterClassW, SW_HIDE,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow,
        ULW_ALPHA, ULW_EX_NORESIZE, UPDATE_LAYERED_WINDOW_FLAGS, UPDATELAYEREDWINDOWINFO,
        UpdateLayeredWindow, UpdateLayeredWindowIndirect, WM_DISPLAYCHANGE, WM_DPICHANGED,
        WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows::core::PCWSTR;

    #[derive(Default)]
    struct Hint {
        label: String,
        dpi: u16,
        wide: Vec<u16>,
        size: Option<(i32, i32)>,
        cached_size: Option<(i32, i32)>,
        pixels: Vec<u32>,
    }

    struct OverlaySurface {
        hwnd: HWND,
        mem_dc: HDC,
        bmp: HBITMAP,
        bits: *mut u32,
        cap_w: i32,
        cap_h: i32,
        raster: TrailRaster,
        visible: bool,
        hint: Hint,
        font: HFONT,
        font_px: i32,
    }

    impl Drop for OverlaySurface {
        fn drop(&mut self) {
            // Release the DC's selection before deleting its backing bitmap.
            if !self.mem_dc.0.is_null() {
                let _ = unsafe { DeleteDC(self.mem_dc) };
            }
            if !self.bmp.0.is_null() {
                let _ = unsafe { DeleteObject(self.bmp.into()) };
            }
            if !self.font.0.is_null() {
                let _ = unsafe { DeleteObject(self.font.into()) };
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
        if matches!(msg, WM_DISPLAYCHANGE | WM_DPICHANGED) {
            invalidate_display_cache();
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    thread_local! {
        static SURFACE: RefCell<Option<OverlaySurface>> = const { RefCell::new(None) };
    }

    pub fn hide() {
        SURFACE.with(|cell| {
            if let Some(s) = cell.borrow_mut().as_mut()
                && s.visible
            {
                s.visible = false;
                s.raster.hide();
                let _ = unsafe { ShowWindow(s.hwnd, SW_HIDE) };
            }
        });
    }

    pub fn update(points: &[Point2], stroke_argb: u32, width_px: f32, hint: Option<&str>) {
        if points.len() < 2 {
            hide();
            return;
        }
        ensure_thread_per_monitor_dpi();
        let Some(&tail) = points.last() else {
            return;
        };
        let mon = monitor_metrics_at(tail.x, tail.y);
        let target_font_px = -((16.0 * mon.dpi_scale).round() as i32).clamp(16, 48);

        SURFACE.with(|cell| {
            let mut slot = cell.borrow_mut();
            let surface = slot.get_or_insert_with(|| create_overlay(target_font_px));
            if surface.hwnd.0.is_null() {
                return;
            }
            ensure_font(surface, target_font_px);

            let label = hint.unwrap_or_default();
            let label_changed =
                surface.hint.label != label || surface.hint.dpi != mon.dpi_scale_pct;
            if label_changed {
                let hint = &mut surface.hint;
                hint.label.clear();
                hint.label.push_str(label);
                hint.dpi = mon.dpi_scale_pct;
                hint.wide.clear();
                hint.wide.extend(label.encode_utf16());
                hint.cached_size = None;
                surface.hint.size =
                    (!label.is_empty()).then(|| measure_pill_size(surface, mon.dpi_scale));
            }

            let Some(mut layout) = compute_overlay_layout(points, &mon, surface.hint.size) else {
                return;
            };
            // Hint-only mode needs a bitmap the size of the hint, even on a long drag.
            if stroke_argb >> 24 == 0
                && let Some((x, y, w, h)) = layout.pill_rect
            {
                layout.origin_x += x;
                layout.origin_y += y;
                layout.width = w;
                layout.height = h;
                layout.pill_rect = Some((0, 0, w, h));
            }
            let layout = surface.raster.viewport(layout, &mon, points[0], tail);
            if !ensure_bitmap_capacity(surface, layout.width, layout.height) {
                surface.raster.reset();
                return;
            }

            let stride = surface.cap_w;
            let pixel_len = (stride * surface.cap_h) as usize;
            let buf = unsafe { std::slice::from_raw_parts_mut(surface.bits, pixel_len) };
            let pen = Pen {
                argb: stroke_argb,
                radius: (width_px * mon.dpi_scale * 0.5).clamp(2.0, 24.0),
            };
            let update = surface
                .raster
                .paint(buf, stride, layout, points, pen, label_changed);
            if update.dirty.empty() {
                return;
            }
            if update.paint_pill
                && let Some(pill) = layout.pill_rect
            {
                paint_hint(surface, layout, pill, update.pill_off_trail);
            }
            if !present(surface, layout, update) {
                surface.raster.reset();
                return;
            }
            if !surface.visible {
                surface.visible = unsafe {
                    SetWindowPos(
                        surface.hwnd,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    )
                }
                .is_ok();
                if !surface.visible {
                    surface.raster.reset();
                }
            }
        });
    }

    fn paint_hint(
        surface: &mut OverlaySurface,
        layout: OverlayLayout,
        (x, y, w, h): (i32, i32, i32, i32),
        off_trail: bool,
    ) {
        let stride = surface.cap_w;
        let len = (stride * surface.cap_h) as usize;
        let buf = unsafe { std::slice::from_raw_parts_mut(surface.bits, len) };
        let rows = || {
            (y..y + h).map(|py| {
                let start = (py * stride + x) as usize;
                start..start + w as usize
            })
        };
        // Only cache isolated labels. A clamped hint can overlap the trail, and
        // its rounded corners must then preserve the pixels underneath.
        let clear = x >= 0
            && y >= 0
            && x + w <= layout.width
            && y + h <= layout.height
            && (off_trail || rows().all(|row| buf[row].iter().all(|&px| px == 0)));
        if clear && surface.hint.cached_size == Some((w, h)) {
            for (row, src) in rows().zip(surface.hint.pixels.chunks_exact(w as usize)) {
                buf[row].copy_from_slice(src);
            }
            return;
        }
        draw_pill_bg(buf, stride, layout.width, layout.height, x, y, w, h);
        unsafe {
            let old_font = SelectObject(surface.mem_dc, surface.font.into());
            let _ = SetBkMode(surface.mem_dc, TRANSPARENT);
            let _ = SetTextColor(surface.mem_dc, COLORREF(0x00FF_FFFF));
            let mut rc = RECT {
                left: x + 8,
                top: y,
                right: x + w - 8,
                bottom: y + h,
            };
            let _ = DrawTextW(
                surface.mem_dc,
                &mut surface.hint.wide,
                &mut rc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | windows::Win32::Graphics::Gdi::DT_END_ELLIPSIS,
            );
            let _ = SelectObject(surface.mem_dc, old_font);
            let _ = GdiFlush();
        }
        // GDI can zero the alpha byte on text pixels.
        let buf = unsafe { std::slice::from_raw_parts_mut(surface.bits, len) };
        fix_pill_alpha(buf, stride, layout.width, layout.height, x, y, w, h);
        if clear {
            surface.hint.pixels.clear();
            for row in rows() {
                surface.hint.pixels.extend_from_slice(&buf[row]);
            }
            surface.hint.cached_size = Some((w, h));
        }
    }

    fn present(s: &OverlaySurface, layout: OverlayLayout, update: Update) -> bool {
        let dst = POINT {
            x: layout.origin_x,
            y: layout.origin_y,
        };
        let size = SIZE {
            cx: layout.width,
            cy: layout.height,
        };
        let src = POINT::default();
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        if !update.full {
            let dirty = RECT {
                left: update.dirty.left,
                top: update.dirty.top,
                right: update.dirty.right,
                bottom: update.dirty.bottom,
            };
            let info = UPDATELAYEREDWINDOWINFO {
                cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                psize: &size,
                hdcSrc: s.mem_dc,
                pptSrc: &src,
                pblend: &blend,
                dwFlags: UPDATE_LAYERED_WINDOW_FLAGS(ULW_ALPHA.0 | ULW_EX_NORESIZE.0),
                prcDirty: &dirty,
                ..Default::default()
            };
            if unsafe { UpdateLayeredWindowIndirect(s.hwnd, &info) }.as_bool() {
                return true;
            }
        }
        // A resize or a failed partial upload requires the entire backing bitmap.
        unsafe {
            UpdateLayeredWindow(
                s.hwnd,
                None,
                Some(&dst),
                Some(&size),
                Some(s.mem_dc),
                Some(&src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
        .is_ok()
    }

    fn create_ui_font(font_px: i32) -> HFONT {
        let face: Vec<u16> = "Microsoft YaHei UI\0".encode_utf16().collect();
        unsafe {
            CreateFontW(
                font_px,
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
        }
    }

    fn ensure_font(s: &mut OverlaySurface, target_px: i32) {
        if s.font_px == target_px && !s.font.0.is_null() {
            return;
        }
        if !s.font.0.is_null() {
            let _ = unsafe { DeleteObject(s.font.into()) };
        }
        s.hint.dpi = 0;
        s.font = create_ui_font(target_px);
        s.font_px = target_px;
    }

    fn measure_pill_size(s: &mut OverlaySurface, dpi: f32) -> (i32, i32) {
        let mut rc = RECT::default();
        unsafe {
            let old = SelectObject(s.mem_dc, s.font.into());
            let _ = DrawTextW(
                s.mem_dc,
                &mut s.hint.wide,
                &mut rc,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            let _ = SelectObject(s.mem_dc, old);
        }
        let h_pad = (36.0 * dpi).round() as i32;
        let min_w = (MIN_HINT_WIDTH * dpi).round() as i32;
        let max_w = (680.0 * dpi).round() as i32;
        let pw = (rc.right - rc.left + h_pad).clamp(min_w, max_w);
        let ph = (36.0 * dpi).round() as i32;
        (pw, ph)
    }

    fn create_overlay(font_px: i32) -> OverlaySurface {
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
        let font = create_ui_font(font_px);
        OverlaySurface {
            hwnd,
            mem_dc,
            bmp: HBITMAP::default(),
            bits: std::ptr::null_mut(),
            cap_w: 0,
            cap_h: 0,
            raster: TrailRaster::default(),
            visible: false,
            hint: Hint::default(),
            font,
            font_px,
        }
    }

    fn ensure_bitmap_capacity(s: &mut OverlaySurface, w: i32, h: i32) -> bool {
        let current = (s.cap_w, s.cap_h);
        let (cap_w, cap_h) = bitmap_capacity(current, (w, h), s.visible);
        if !s.bmp.0.is_null() && current == (cap_w, cap_h) {
            return true;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: cap_w,
                biHeight: -cap_h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut raw_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(bmp) = (unsafe {
            CreateDIBSection(Some(s.mem_dc), &bmi, DIB_RGB_COLORS, &mut raw_ptr, None, 0)
        }) else {
            return false;
        };
        if raw_ptr.is_null() {
            let _ = unsafe { DeleteObject(bmp.into()) };
            return false;
        }
        let previous = unsafe { SelectObject(s.mem_dc, bmp.into()) };
        if previous.0.is_null() {
            let _ = unsafe { DeleteObject(bmp.into()) };
            return false;
        }
        if !s.bmp.0.is_null() {
            let _ = unsafe { DeleteObject(s.bmp.into()) };
        }
        s.raster.reset();
        s.bmp = bmp;
        s.bits = raw_ptr.cast::<u32>();
        s.cap_w = cap_w;
        s.cap_h = cap_h;
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pill_bg(
        buf: &mut [u32],
        stride: i32,
        w: i32,
        h: i32,
        x0: i32,
        y0: i32,
        pw: i32,
        ph: i32,
    ) {
        let radius = (ph as f32) * 0.25;
        let radius_sq = radius * radius;
        let x1 = (x0 + pw).min(w);
        let y1 = (y0 + ph).min(h);
        for py in y0.max(0)..y1 {
            let row_off = (py * stride) as usize;
            let ly = (py - y0) as f32 + 0.5;
            let dy = ly - ly.clamp(radius,ph as f32-radius);
            let dy_sq = dy * dy;
            for px in x0.max(0)..x1 {
                let lx = (px - x0) as f32 + 0.5;
                let cx = lx.clamp(radius, (pw as f32) - radius);
                let dx = lx - cx;
                if dx * dx + dy_sq <= radius_sq {
                    buf[row_off + (px as usize)] = 0xF2_27233C;
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fix_pill_alpha(
        buf: &mut [u32],
        stride: i32,
        w: i32,
        h: i32,
        x0: i32,
        y0: i32,
        pw: i32,
        ph: i32,
    ) {
        let x1 = (x0 + pw).min(w);
        let y1 = (y0 + ph).min(h);
        for py in y0.max(0)..y1 {
            let row_off = (py * stride) as usize;
            for px in x0.max(0)..x1 {
                let idx = row_off + (px as usize);
                let px_val = buf[idx];
                if (px_val >> 24) == 0 && (px_val & 0x00FF_FFFF) != 0 {
                    buf[idx] = px_val | 0xFF00_0000;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::hud_interval_for_display;

    #[test]
    fn partial_trail_uploads_match_full_redraws() {
        use super::raster::{Pen, TrailRaster};

        let mon = DisplayMetrics {
            virtual_rect: (-640, -480, 640, 480),
            ..DisplayMetrics::default()
        };
        let mut raster = TrailRaster::default();
        // Deliberately use a wider DIB than the visible viewport.
        const STRIDE: i32 = 768;
        let mut pixels = vec![0xdeadbeef; STRIDE as usize * 512];
        let mut uploaded = vec![0; pixels.len()];
        let mut reference = vec![0; pixels.len()];
        let mut points = vec![Point2::new(-110, -80)];
        let mut pen = Pen {
            argb: 0xdd00bfff,
            radius: 5.625,
        };
        let mut layout = OverlayLayout {
            origin_x: -130,
            origin_y: -100,
            width: 200,
            height: 200,
            pill_rect: Some((50, 70, 80, 32)),
        };
        for frame in 0..13 {
            let mut label_changed = false;
            match frame {
                0 => points.push(Point2::new(40, 60)),
                1 => points.push(Point2::new(50, 65)),
                2 => points[2] = Point2::new(-40, 40), // Replace a temporary tip.
                3 => layout.pill_rect = Some((60, 90, 80, 32)),
                4 => label_changed = true,
                5 => layout.pill_rect = None,
                6 => points.push(Point2::new(20, -50)),
                7 => points[0].y = -20, // A different stroke with the same length.
                8 => pen.radius = 14.0,
                9 => layout.origin_x -= 100,
                10 => {
                    raster.hide();
                    points = vec![Point2::new(-205, -70), Point2::new(-60, 40)];
                    layout.pill_rect = Some((34, 65, 96, 32));
                }
                11 => {
                    raster.hide();
                    layout.pill_rect = None;
                    pen.argb = 0;
                }
                _ => {
                    raster.reset();
                    pixels.fill(0xdeadbeef);
                }
            }
            let view = raster.viewport(layout, &mon, points[0], *points.last().unwrap());
            let update = raster.paint(&mut pixels, STRIDE, view, &points, pen, label_changed);
            TrailRaster::default().paint(&mut reference, STRIDE, view, &points, pen, true);
            if let Some((x, y, w, h)) = view.pill_rect {
                // Simulate a label crossing the stroke without requiring GDI.
                let color = if label_changed {
                    0xff00ff00
                } else {
                    0xff0000ff
                };
                for row in y..y + h {
                    let start = (row * STRIDE + x) as usize;
                    let span = start..start + w as usize;
                    reference[span.clone()].fill(color);
                    if update.paint_pill {
                        pixels[span].fill(color);
                    }
                }
            }
            let dirty = update.dirty;
            if frame == 0 {
                assert!(!update.pill_off_trail);
            }
            if frame == 1 {
                assert!(!update.full && !update.paint_pill && dirty.left > 0);
            }
            if frame >= 10 {
                assert!(update.full);
            }
            assert!(pixels == reference, "stale bitmap pixels on frame {frame}");
            if update.full {
                // A full upload replaces the window, including a change in size.
                assert_eq!((dirty.left, dirty.top), (0, 0));
                assert_eq!((dirty.right, dirty.bottom), (view.width, view.height));
                uploaded.fill(0);
            }
            for row in dirty.top..dirty.bottom {
                let span =
                    (row * STRIDE + dirty.left) as usize..(row * STRIDE + dirty.right) as usize;
                uploaded[span.clone()].copy_from_slice(&pixels[span]);
            }
            assert!(uploaded == reference, "mismatched pixels on frame {frame}");
        }
    }

    #[test]
    fn short_swipe_keeps_one_viewport_when_the_hint_appears() {
        use super::raster::{Pen, TrailRaster, bitmap_capacity};

        let mon = DisplayMetrics {
            dpi_scale: 1.25,
            dpi_scale_pct: 125,
            virtual_rect: (-2560, 0, 0, 1440),
            work_rect: (-2560, 0, 0, 1380),
            ..DisplayMetrics::default()
        };
        let mut raster = TrailRaster::default();
        let mut points = vec![Point2::new(-2300, 188)];
        let mut pixels = vec![0; 1024 * 512];
        let pen = Pen {
            argb: 0xdd00bfff,
            radius: 5.625,
        };
        for i in 1..=24 {
            points.push(Point2::new(-2300 + i * 15, 188));
            let hint = (i >= 3).then_some((195, 45));
            let layout = compute_overlay_layout(&points, &mon, hint).unwrap();
            let view = raster.viewport(layout, &mon, points[0], points[i as usize]);
            let position = |l: OverlayLayout| {
                l.pill_rect
                    .map(|(x, y, w, h)| (l.origin_x + x, l.origin_y + y, w, h))
            };
            assert_eq!(position(view), position(layout));
            let update = raster.paint(&mut pixels, 1024, view, &points, pen, i == 3);
            assert_eq!(update.full, i == 1, "sample {i}");
            if update.paint_pill {
                assert!(update.pill_off_trail);
            }
        }

        let small = (512, 256);
        let normal = (1536, 1024);
        let large = (MAX_SURFACE_W, MAX_SURFACE_H);
        assert_eq!(bitmap_capacity(normal, small, false), normal);
        assert_eq!(bitmap_capacity(small, large, true), large);
        assert_eq!(bitmap_capacity(large, small, true), large);
        assert_eq!(bitmap_capacity(large, small, false), small);
    }

    #[test]
    fn cross_monitor_and_asymmetric_4k_overlay_layout() {
        // Left: 1920x1080@100%, Right: 3840x2160@200% (negative Y aligned bottom-flush)
        let right_4k = DisplayMetrics {
            dpi_scale: 2.0,
            dpi_scale_pct: 200,
            refresh_hz: 144,
            hud_interval_ms: hud_interval_for_display(144, false),
            is_remote_session: false,
            monitor_rect: (1920, -1080, 5760, 1080),
            work_rect: (1920, -1080, 5760, 1000),
            virtual_rect: (0, -1080, 5760, 1080),
        };

        // Cross-monitor stroke from left 1080p into right 4K screen
        let pts = vec![Point2::new(1500, 300), Point2::new(2600, 960)];
        let layout = compute_overlay_layout(&pts, &right_4k, Some((360, 72))).expect("layout");
        assert!(layout.width > 1100);
        assert!(layout.origin_x < 1500);
        assert!(layout.origin_x + layout.width >= 2600);

        // Pill stays inside right 4K monitor's work area (never clips taskbar or enters dead zone)
        let (px, py, pw, ph) = layout.pill_rect.expect("pill");
        let abs_px = layout.origin_x + px;
        let abs_py = layout.origin_y + py;
        assert!(abs_px >= right_4k.work_rect.0);
        assert!(abs_px + pw <= right_4k.work_rect.2);
        assert!(abs_py >= right_4k.work_rect.1);
        assert!(abs_py + ph <= right_4k.work_rect.3);
    }
}
