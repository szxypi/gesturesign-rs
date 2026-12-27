//! Win32 window inspection, process executable resolution, and fullscreen detection.

use gs_core::WindowContext;

/// Resolves the root window context at screen point `(x, y)` (falls back to foreground window).
#[must_use]
pub fn window_context_at_point(x: i32, y: i32) -> WindowContext {
    #[cfg(windows)]
    {
        win_impl::window_at_point(x, y)
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y);
        WindowContext::default()
    }
}

/// Brings the root window at screen point `(x, y)` to the foreground (ignoring desktop shells).
pub fn focus_root_window_at_point(x: i32, y: i32) {
    #[cfg(windows)]
    win_impl::focus_at_point(x, y);
    #[cfg(not(windows))]
    let _ = (x, y);
}

/// Resolves the current foreground window context.
#[must_use]
pub fn foreground_window_context() -> WindowContext {
    #[cfg(windows)]
    {
        win_impl::foreground_window()
    }
    #[cfg(not(windows))]
    {
        WindowContext::default()
    }
}

/// Detects whether Windows Xbox Game Bar / Gaming Fullscreen Experience is active.
#[must_use]
pub fn is_xbox_fullscreen_active() -> bool {
    #[cfg(windows)]
    {
        win_impl::check_xbox_shell()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
mod win_impl {
    use gs_core::WindowContext;
    use std::path::Path;
    use windows::Win32::Foundation::{HWND, MAX_PATH, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GA_ROOT, GetAncestor, GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, SetForegroundWindow, WindowFromPoint,
    };
    use windows::core::PWSTR;

    pub fn foreground_window() -> WindowContext {
        let hwnd = unsafe { GetForegroundWindow() };
        inspect_hwnd(hwnd)
    }

    pub fn root_hwnd_at_point(x: i32, y: i32) -> HWND {
        let pt = POINT { x, y };
        let hwnd = unsafe { WindowFromPoint(pt) };
        if hwnd.0.is_null() {
            return unsafe { GetForegroundWindow() };
        }
        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        if root.0.is_null() { hwnd } else { root }
    }

    pub fn window_at_point(x: i32, y: i32) -> WindowContext {
        let hwnd = root_hwnd_at_point(x, y);
        if hwnd.0.is_null() {
            foreground_window()
        } else {
            inspect_hwnd(hwnd)
        }
    }

    pub fn focus_at_point(x: i32, y: i32) {
        let hwnd = root_hwnd_at_point(x, y);
        if hwnd.0.is_null() {
            return;
        }
        let fg = unsafe { GetForegroundWindow() };
        if hwnd == fg {
            return;
        }
        let mut class_buf = [0_u16; 64];
        let clen = unsafe { GetClassNameW(hwnd, &mut class_buf) };
        if clen > 0 {
            let cname = String::from_utf16_lossy(&class_buf[..clen as usize]);
            if matches!(cname.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
                return;
            }
        }
        let _ = unsafe { SetForegroundWindow(hwnd) };
    }

    pub fn check_xbox_shell() -> bool {
        let ctx = foreground_window();
        let exe = ctx.executable.to_ascii_lowercase();
        exe.contains("gamebar") || exe.contains("xboxapp") || exe.contains("xboxpcapp")
    }

    fn inspect_hwnd(hwnd: HWND) -> WindowContext {
        if hwnd.0.is_null() {
            return WindowContext::default();
        }
        let mut title_buf = [0_u16; 256];
        let title_len = unsafe { GetWindowTextW(hwnd, &mut title_buf) };
        let title = if title_len > 0 {
            String::from_utf16_lossy(&title_buf[..title_len as usize])
        } else {
            String::new()
        };

        let mut class_buf = [0_u16; 256];
        let class_len = unsafe { GetClassNameW(hwnd, &mut class_buf) };
        let class_name = if class_len > 0 {
            String::from_utf16_lossy(&class_buf[..class_len as usize])
        } else {
            String::new()
        };

        let mut pid: u32 = 0;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let executable = if pid != 0 {
            process_name(pid)
        } else {
            String::new()
        };

        let is_fullscreen = is_hwnd_fullscreen(hwnd);

        WindowContext {
            executable,
            class_name,
            title,
            is_fullscreen,
        }
    }

    fn process_name(pid: u32) -> String {
        let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
        else {
            return String::new();
        };
        let mut buf = [0_u16; MAX_PATH as usize];
        let mut len = buf.len() as u32;
        let ok = unsafe {
            QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
        };
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(handle) };
        if ok.is_err() || len == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        Path::new(&full)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&full)
            .to_string()
    }

    fn is_hwnd_fullscreen(hwnd: HWND) -> bool {
        let mut wr = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut wr) }.is_err() {
            return false;
        }
        let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool() {
            return false;
        }
        let mr = mi.rcMonitor;
        wr.left <= mr.left && wr.top <= mr.top && wr.right >= mr.right && wr.bottom >= mr.bottom
    }
}
