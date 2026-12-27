//! Win32 window inspection, process executable resolution, fullscreen check, and focus helper.

use gs_core::WindowContext;

/// Fast hook-thread window probe result including desktop/taskbar shell bypass flag.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookWindowProbe {
    /// Native root `HWND` handle value (`0` if unavailable).
    pub hwnd: isize,
    /// Resolved executable, class, title, and fullscreen status.
    pub context: WindowContext,
    /// True when the cursor is over the Windows Desktop, Taskbar, Start/Search shell, or open menu.
    pub is_shell_surface: bool,
}

/// Returns `true` when `(class_name, executable)` belongs to the Windows Desktop wallpaper/icons,
/// Taskbar, system tray overflow, active Win32 popup context menu, or Start/Search shell host
/// (normal Explorer file windows like `CabinetWClass` return `false`).
#[must_use]
pub fn is_protected_shell_surface(class_name: &str, executable: &str) -> bool {
    if class_name == "#32768" {
        return true;
    }
    let is_explorer = executable.is_empty() || executable.eq_ignore_ascii_case("explorer.exe");
    if is_explorer
        && matches!(
            class_name,
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
        )
    {
        return true;
    }
    executable.eq_ignore_ascii_case("StartMenuExperienceHost.exe")
        || executable.eq_ignore_ascii_case("ShellExperienceHost.exe")
        || executable.eq_ignore_ascii_case("SearchHost.exe")
        || executable.eq_ignore_ascii_case("SearchApp.exe")
        || executable.eq_ignore_ascii_case("LockApp.exe")
}

/// Resolves the root window context at screen point `(x, y)` (falls back to foreground window).
#[must_use]
pub fn window_context_at_point(x: i32, y: i32) -> WindowContext {
    #[cfg(windows)]
    {
        win_impl::window_at_point(x, y, true, true)
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y);
        WindowContext::default()
    }
}

/// Fast root-window metadata at `(x, y)` skipping cross-window title calls unless needed.
#[must_use]
pub fn window_context_for_hook(
    x: i32,
    y: i32,
    need_title: bool,
    _need_class: bool,
) -> HookWindowProbe {
    #[cfg(windows)]
    {
        win_impl::window_for_hook(x, y, need_title)
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y, need_title);
        HookWindowProbe::default()
    }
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

/// Brings the root window at screen point `(x, y)` to the foreground (ignoring desktop shells & hung windows).
pub fn focus_root_window_at_point(x: i32, y: i32) {
    #[cfg(windows)]
    win_impl::focus_at_point(x, y);
    #[cfg(not(windows))]
    let _ = (x, y);
}

/// Restores and brings to the foreground an already-open visible top-level window matching `exe_name`.
/// Returns `true` if a running browser/app window was found and activated.
#[must_use]
pub fn activate_visible_app_window(exe_name: &str) -> bool {
    #[cfg(windows)]
    {
        win_impl::activate_visible_app(exe_name)
    }
    #[cfg(not(windows))]
    {
        let _ = exe_name;
        false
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
    use super::{HookWindowProbe, is_protected_shell_surface};
    use crate::display::ensure_thread_per_monitor_dpi;
    use gs_core::WindowContext;
    use std::path::Path;
    use windows::Win32::Foundation::{HWND, LPARAM, MAX_PATH, POINT, RECT};
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows::Win32::System::Threading::{
        AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GA_ROOT, GW_OWNER, GWL_EXSTYLE, GetAncestor,
        GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect,
        GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsHungAppWindow,
        IsIconic, IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindow,
        WS_EX_TOOLWINDOW, WindowFromPoint,
    };
    use windows::core::{BOOL, PWSTR};

    pub fn foreground_window() -> WindowContext {
        ensure_thread_per_monitor_dpi();
        let hwnd = unsafe { GetForegroundWindow() };
        inspect_hwnd(hwnd, true, true)
    }

    pub fn root_hwnd_at_point(x: i32, y: i32) -> HWND {
        ensure_thread_per_monitor_dpi();
        let pt = POINT { x, y };
        let hwnd = unsafe { WindowFromPoint(pt) };
        if hwnd.0.is_null() {
            return unsafe { GetForegroundWindow() };
        }
        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        if root.0.is_null() { hwnd } else { root }
    }

    pub fn window_at_point(x: i32, y: i32, need_title: bool, need_class: bool) -> WindowContext {
        let hwnd = root_hwnd_at_point(x, y);
        if hwnd.0.is_null() {
            foreground_window()
        } else {
            inspect_hwnd(hwnd, need_title, need_class)
        }
    }

    pub fn window_for_hook(x: i32, y: i32, need_title: bool) -> HookWindowProbe {
        let hwnd = root_hwnd_at_point(x, y);
        if hwnd.0.is_null() {
            return HookWindowProbe::default();
        }
        // Always read class_name (local win32k metadata, never blocks on WM_GETTEXT) so
        // Desktop/Taskbar/popup context menus pass straight through without lag or hijacking.
        let context = inspect_hwnd(hwnd, need_title, true);
        let is_shell_surface = is_protected_shell_surface(&context.class_name, &context.executable);
        HookWindowProbe {
            hwnd: hwnd.0 as isize,
            context,
            is_shell_surface,
        }
    }

    fn bring_hwnd_to_front(hwnd: HWND) {
        if hwnd.0.is_null() || unsafe { IsHungAppWindow(hwnd) }.as_bool() {
            return;
        }
        if unsafe { IsIconic(hwnd) }.as_bool() {
            let _ = unsafe { ShowWindow(hwnd, SW_RESTORE) };
        }
        let fg = unsafe { GetForegroundWindow() };
        if hwnd == fg {
            return;
        }
        let fg_hung = !fg.0.is_null() && unsafe { IsHungAppWindow(fg) }.as_bool();
        if !fg.0.is_null() && !fg_hung {
            let cur_tid = unsafe { GetCurrentThreadId() };
            let fg_tid = unsafe { GetWindowThreadProcessId(fg, None) };
            let attached = fg_tid != 0
                && fg_tid != cur_tid
                && unsafe { AttachThreadInput(cur_tid, fg_tid, true) }.as_bool();
            let _ = unsafe { SetForegroundWindow(hwnd) };
            let _ = unsafe { BringWindowToTop(hwnd) };
            if attached {
                let _ = unsafe { AttachThreadInput(cur_tid, fg_tid, false) };
            }
        } else {
            let _ = unsafe { SetForegroundWindow(hwnd) };
            let _ = unsafe { BringWindowToTop(hwnd) };
        }
    }

    struct AppWindowSearch {
        target_exe_lower: String,
        best_uncloaked: Option<HWND>,
        best_any: Option<HWND>,
    }

    unsafe extern "system" fn enum_app_window_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return BOOL(1);
        }
        let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
        if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
            return BOOL(1);
        }
        if unsafe { GetWindow(hwnd, GW_OWNER) }
            .is_ok_and(|owner| !owner.0.is_null())
        {
            return BOOL(1);
        }
        if unsafe { GetWindowTextLengthW(hwnd) } <= 0 {
            return BOOL(1);
        }

        let mut pid: u32 = 0;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == 0 {
            return BOOL(1);
        }

        let search = unsafe { &mut *(lparam.0 as *mut AppWindowSearch) };
        let exe = process_name(pid);
        if !exe.eq_ignore_ascii_case(&search.target_exe_lower) {
            return BOOL(1);
        }

        let mut cloaked: u32 = 0;
        let is_cloaked = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            )
        }
        .is_ok()
            && cloaked != 0;

        if !is_cloaked {
            search.best_uncloaked = Some(hwnd);
            return BOOL(0);
        }
        if search.best_any.is_none() {
            search.best_any = Some(hwnd);
        }
        BOOL(1)
    }

    pub fn activate_visible_app(exe_name: &str) -> bool {
        ensure_thread_per_monitor_dpi();
        let base = Path::new(exe_name.trim())
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_else(|| exe_name.trim());
        if base.is_empty() {
            return false;
        }
        let target_exe_lower = if base.contains('.') {
            base.to_ascii_lowercase()
        } else {
            format!("{}.exe", base.to_ascii_lowercase())
        };
        let mut search = AppWindowSearch {
            target_exe_lower,
            best_uncloaked: None,
            best_any: None,
        };
        let _ = unsafe { EnumWindows(Some(enum_app_window_cb), LPARAM(&raw mut search as isize)) };
        let Some(hwnd) = search.best_uncloaked.or(search.best_any) else {
            return false;
        };
        bring_hwnd_to_front(hwnd);
        true
    }

    pub fn focus_at_point(x: i32, y: i32) {
        let hwnd = root_hwnd_at_point(x, y);
        if hwnd.0.is_null() || unsafe { IsHungAppWindow(hwnd) }.as_bool() {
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
            if matches!(
                cname.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                return;
            }
        }
        bring_hwnd_to_front(hwnd);
    }

    pub fn check_xbox_shell() -> bool {
        let ctx = foreground_window();
        let exe = ctx.executable.to_ascii_lowercase();
        exe.contains("gamebar") || exe.contains("xboxapp") || exe.contains("xboxpcapp")
    }

    fn inspect_hwnd(hwnd: HWND, need_title: bool, need_class: bool) -> WindowContext {
        if hwnd.0.is_null() {
            return WindowContext::default();
        }
        let is_hung = unsafe { IsHungAppWindow(hwnd) }.as_bool();
        let title = if need_title && !is_hung {
            let mut title_buf = [0_u16; 256];
            let title_len = unsafe { GetWindowTextW(hwnd, &mut title_buf) };
            if title_len > 0 {
                String::from_utf16_lossy(&title_buf[..title_len as usize])
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        let class_name = if need_class {
            let mut class_buf = [0_u16; 256];
            let class_len = unsafe { GetClassNameW(hwnd, &mut class_buf) };
            if class_len > 0 {
                String::from_utf16_lossy(&class_buf[..class_len as usize])
            } else {
                String::new()
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_shell_surfaces_spare_desktop_but_keep_explorer_windows() {
        assert!(is_protected_shell_surface("Progman", "explorer.exe"));
        assert!(is_protected_shell_surface("WorkerW", "explorer.exe"));
        assert!(is_protected_shell_surface("Shell_TrayWnd", "explorer.exe"));
        assert!(is_protected_shell_surface("Shell_SecondaryTrayWnd", "explorer.exe"));
        assert!(is_protected_shell_surface("#32768", "notepad.exe"));
        assert!(is_protected_shell_surface(
            "Windows.UI.Core.CoreWindow",
            "StartMenuExperienceHost.exe"
        ));
        assert!(is_protected_shell_surface(
            "Windows.UI.Core.CoreWindow",
            "SearchHost.exe"
        ));

        // Regular File Explorer folders & browsers remain gesture-enabled
        assert!(!is_protected_shell_surface("CabinetWClass", "explorer.exe"));
        assert!(!is_protected_shell_surface("ExploreWClass", "explorer.exe"));
        assert!(!is_protected_shell_surface("Chrome_WidgetWin_1", "chrome.exe"));
    }
}
