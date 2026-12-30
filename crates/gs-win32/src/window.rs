//! Win32 window inspection, process executable resolution, fullscreen check, and focus helper.

use gs_core::WindowContext;

/// Fast hook-thread window probe result including desktop/taskbar shell bypass flag.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookWindowProbe {
    /// Native root `HWND` handle value (`0` if unavailable).
    pub hwnd: isize,
    /// Resolved executable, class, title, and fullscreen status.
    pub context: WindowContext,
    /// True when the cursor is over the Taskbar, Start/Search/Widgets shell, or an open popup menu.
    pub is_shell_surface: bool,
    /// True when the cursor is over the Windows Desktop wallpaper or desktop icons (`Progman`/`WorkerW`).
    pub is_desktop_surface: bool,
    /// True when the root window's process has a higher integrity level than GestureSign itself.
    /// Synthetic `SendInput` replay is blocked by UIPI for such windows, so pass them through untouched.
    pub is_elevated_target: bool,
    /// True when the cursor is hidden, clipped, captured, or interacting with a menu or window frame.
    pub app_owns_pointer: bool,
    /// True for borderless fullscreen, excluding maximized work windows with custom frames.
    pub is_borderless_fullscreen: bool,
}

pub use gs_core::app::is_desktop_surface;

// Use the root process. Qt, Chromium and GPUI window classes are shared by unrelated apps.
#[cfg(any(windows, test))]
pub(crate) fn is_daily_app(executable: &str) -> bool {
    const PROCESSES: &[&str] = &[
        "Weixin.exe",
        "WeChat.exe",
        "WeChatAppEx.exe",
        "QQ.exe",
        "QQNT.exe",
        "DingTalk.exe",
        "DingTalkGov.exe",
        "wps.exe",
        "et.exe",
        "wpp.exe",
        "wpspdf.exe",
        "ds-note-rs.exe",
        "navicat.exe",
        "notepad++.exe",
        "herdr-app.exe",
    ];
    PROCESSES
        .iter()
        .any(|name| executable.eq_ignore_ascii_case(name))
}

#[cfg(any(windows, test))]
fn is_app_popup_class(class: &str) -> bool {
    matches!(
        class,
        "DingMenuWnd" | "ComboLBox" | "ListBoxX" | "tooltips_class32" | "CToolTipEx"
    ) || (class.starts_with("Qt")
        && (class.contains("QWindowPopup") || class.ends_with("QWindowToolSaveBits")))
}

/// Returns `true` when `(class_name, executable)` belongs to a non-gesture shell overlay:
/// Taskbar, system tray overflow, classic/Win11 context menus, Start/Search, Widgets, or Lock screen.
/// Windows Desktop (`Progman`/`WorkerW`) and Explorer folder windows (`CabinetWClass`) return `false`.
#[must_use]
pub fn is_protected_shell_surface(class_name: &str, executable: &str) -> bool {
    if matches!(
        class_name,
        "#32768"
            | "Xaml_WindowedPopupClass"
            | "Microsoft.UI.Content.PopupWindowSiteBridge"
            | "PopupHost"
    ) {
        return true;
    }
    let is_shell_proc = executable.is_empty()
        || executable.eq_ignore_ascii_case("explorer.exe")
        || executable.eq_ignore_ascii_case("ShellHost.exe");
    if is_shell_proc
        && matches!(
            class_name,
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "TaskListThumbnailWnd"
                | "Shell_Flyout"
                | "MultitaskingViewFrame"
                | "ForegroundStaging"
                | "DesktopWindowXamlSource"
                | "Windows.UI.Input.InputSite.WindowClass"
                | "Windows.UI.Core.CoreWindow"
        )
    {
        return true;
    }
    executable.eq_ignore_ascii_case("StartMenuExperienceHost.exe")
        || executable.eq_ignore_ascii_case("ShellExperienceHost.exe")
        || executable.eq_ignore_ascii_case("ShellHost.exe")
        || executable.eq_ignore_ascii_case("SearchHost.exe")
        || executable.eq_ignore_ascii_case("SearchApp.exe")
        || executable.eq_ignore_ascii_case("LockApp.exe")
        || executable.eq_ignore_ascii_case("Widgets.exe")
        || executable.eq_ignore_ascii_case("WidgetBoard.exe")
        || executable.eq_ignore_ascii_case("WidgetService.exe")
}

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
        win_impl::window_for_hook(x, y, need_title, true)
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y, need_title);
        HookWindowProbe::default()
    }
}

#[cfg(windows)]
pub(crate) use win_impl::window_for_hook;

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

/// Focuses the root window at the gesture origin without raising the desktop over applications.
pub fn focus_root_window_at_point(x: i32, y: i32) {
    let _ = try_focus_root_window_at_point(x, y);
}

pub(crate) fn try_focus_root_window_at_point(x: i32, y: i32) -> Result<(), String> {
    #[cfg(windows)]
    return win_impl::focus_at_point(x, y);
    #[cfg(not(windows))]
    {
        let _ = (x, y);
        Ok(())
    }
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

/// Returns `true` when the target integrity level exceeds GestureSign's own.
/// Windows UIPI silently drops `SendInput` events aimed at higher-integrity windows.
#[cfg(any(windows, test))]
#[must_use]
pub(crate) fn is_higher_integrity(own: Option<u32>, target: Option<u32>) -> bool {
    matches!((own, target), (Some(own), Some(target)) if target > own)
}

#[cfg(windows)]
mod win_impl {
    use super::{
        HookWindowProbe, is_app_popup_class, is_daily_app, is_desktop_surface, is_higher_integrity,
        is_protected_shell_surface,
    };
    use crate::display::{ensure_thread_per_monitor_dpi, monotonic_ms};
    use gs_core::WindowContext;
    use std::cell::RefCell;
    use std::path::Path;
    use std::sync::OnceLock;
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, MAX_PATH, POINT, RECT};
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows::Win32::Security::{
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
        TOKEN_QUERY, TokenIntegrityLevel,
    };
    use windows::Win32::System::Threading::{
        AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId, OpenProcess, OpenProcessToken,
        PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, CURSOR_SHOWING, CURSORINFO, EnumWindows, GA_ROOT, GUI_INMENUMODE,
        GUI_INMOVESIZE, GUI_POPUPMENUMODE, GUI_SYSTEMMENUMODE, GUITHREADINFO, GW_OWNER,
        GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetClassNameW, GetClipCursor, GetCursorInfo,
        GetForegroundWindow, GetGUIThreadInfo, GetSystemMetrics, GetWindow, GetWindowLongW,
        GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
        IsHungAppWindow, IsIconic, IsWindowVisible, IsZoomed, SM_CXVIRTUALSCREEN,
        SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_RESTORE, SetForegroundWindow,
        ShowWindow, WS_CAPTION, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_THICKFRAME,
        WindowFromPoint,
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

    pub fn window_at_point(x: i32, y: i32) -> WindowContext {
        let hwnd = root_hwnd_at_point(x, y);
        if hwnd.0.is_null() {
            foreground_window()
        } else {
            inspect_hwnd(hwnd, true, true)
        }
    }

    pub fn window_for_hook(
        x: i32,
        y: i32,
        need_title: bool,
        need_fullscreen: bool,
    ) -> HookWindowProbe {
        ensure_thread_per_monitor_dpi();
        let pt = POINT { x, y };
        let hit_hwnd = unsafe { WindowFromPoint(pt) };
        let hwnd = if hit_hwnd.0.is_null() {
            unsafe { GetForegroundWindow() }
        } else {
            let root = unsafe { GetAncestor(hit_hwnd, GA_ROOT) };
            if root.0.is_null() { hit_hwnd } else { root }
        };
        if hwnd.0.is_null() {
            return HookWindowProbe::default();
        }
        // Always read class_name (local win32k metadata, never blocks on WM_GETTEXT) so
        // Taskbar/popup context menus pass straight through and Desktop applies safe thresholds.
        let context = inspect_hwnd(hwnd, need_title, need_fullscreen);
        let mut is_shell_surface =
            is_protected_shell_surface(&context.class_name, &context.executable);
        let daily_app = is_daily_app(&context.executable);
        let mut app_popup = daily_app && is_app_popup_class(&context.class_name);
        let hit_child = !hit_hwnd.0.is_null() && hit_hwnd != hwnd;
        if !is_shell_surface && hit_child {
            let mut hit_cls = [0_u16; 96];
            let len = unsafe { GetClassNameW(hit_hwnd, &mut hit_cls) };
            if len > 0 {
                let hit_name = String::from_utf16_lossy(&hit_cls[..len as usize]);
                is_shell_surface = is_protected_shell_surface(&hit_name, &context.executable);
                app_popup |= daily_app && is_app_popup_class(&hit_name);
            }
        }
        let is_desktop =
            !is_shell_surface && is_desktop_surface(&context.class_name, &context.executable);
        let mut pid: u32 = 0;
        let tid = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let is_elevated_target = !is_shell_surface && pid != 0 && process_is_more_privileged(pid);
        let mut is_borderless_fullscreen = false;
        if daily_app || context.is_fullscreen {
            // SAFETY: These calls read scalar metadata from the root HWND and tolerate a closed window.
            let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
            let frameless = style & WS_CAPTION.0 != WS_CAPTION.0 && style & WS_THICKFRAME.0 == 0;
            // Frameless main windows can also use WS_POPUP. Only bypass transient tools.
            if daily_app && frameless && style & WS_POPUP.0 != 0 {
                let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
                app_popup |= ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0;
            }
            is_borderless_fullscreen = context.is_fullscreen
                && frameless
                && !(daily_app && unsafe { IsZoomed(hwnd) }.as_bool());
        }
        let mut app_owns_pointer = !is_shell_surface && (app_popup || pointer_owned_by_app(tid));
        if daily_app && hit_child && !is_shell_surface && !app_owns_pointer {
            // Embedded views can capture the mouse on a different GUI thread.
            // SAFETY: The hit HWND came from WindowFromPoint. No output pointer is supplied.
            let child_tid = unsafe { GetWindowThreadProcessId(hit_hwnd, None) };
            app_owns_pointer = child_tid != tid && thread_owns_pointer(child_tid);
        }
        HookWindowProbe {
            hwnd: hwnd.0 as isize,
            context,
            is_shell_surface,
            is_desktop_surface: is_desktop,
            is_elevated_target,
            app_owns_pointer,
            is_borderless_fullscreen,
        }
    }

    fn pointer_owned_by_app(tid: u32) -> bool {
        let mut ci = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetCursorInfo(&mut ci) }.is_ok() && (ci.flags.0 & CURSOR_SHOWING.0) == 0 {
            return true;
        }
        let mut clip = RECT::default();
        if unsafe { GetClipCursor(&mut clip) }.is_ok() {
            let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
            let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
            let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
            let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
            if clip.left > vx || clip.top > vy || clip.right < vx + vw || clip.bottom < vy + vh {
                return true;
            }
        }
        thread_owns_pointer(tid)
    }

    fn thread_owns_pointer(tid: u32) -> bool {
        if tid == 0 {
            return false;
        }
        let mut gti = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let busy = GUI_INMENUMODE | GUI_POPUPMENUMODE | GUI_INMOVESIZE | GUI_SYSTEMMENUMODE;
        // SAFETY: gti has the required size and is exclusively borrowed for this call.
        unsafe { GetGUIThreadInfo(tid, &mut gti) }.is_ok()
            && (!gti.hwndCapture.0.is_null() || (gti.flags & busy).0 != 0)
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

    pub fn focus_at_point(x: i32, y: i32) -> Result<(), String> {
        let hwnd = root_hwnd_at_point(x, y);
        if hwnd.0.is_null() || unsafe { IsHungAppWindow(hwnd) }.as_bool() {
            return Err("无法激活手势起点窗口".into());
        }
        let fg = unsafe { GetForegroundWindow() };
        if hwnd == fg {
            return Ok(());
        }
        let mut class_buf = [0_u16; 96];
        let clen = unsafe { GetClassNameW(hwnd, &mut class_buf) };
        if clen > 0 {
            let cname = String::from_utf16_lossy(&class_buf[..clen as usize]);
            if is_protected_shell_surface(&cname, "") {
                return Err("系统菜单不接收手势快捷键".into());
            }
            if is_desktop_surface(&cname, "") {
                // A suppressed right press does not move keyboard focus to the desktop.
                // Never call BringWindowToTop on the shell's wallpaper host.
                let _ = unsafe { SetForegroundWindow(hwnd) };
                let active = foreground_window();
                return if is_desktop_surface(&active.class_name, &active.executable) {
                    Ok(())
                } else {
                    Err("无法激活桌面，已取消发送按键".into())
                };
            }
        }
        bring_hwnd_to_front(hwnd);
        Ok(())
    }

    pub fn check_xbox_shell() -> bool {
        let ctx = foreground_window();
        let exe = ctx.executable.to_ascii_lowercase();
        exe.contains("gamebar") || exe.contains("xboxapp") || exe.contains("xboxpcapp")
    }

    fn inspect_hwnd(hwnd: HWND, need_title: bool, need_fullscreen: bool) -> WindowContext {
        if hwnd.0.is_null() {
            return WindowContext::default();
        }
        let title = if need_title && !unsafe { IsHungAppWindow(hwnd) }.as_bool() {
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

        let mut class_buf = [0_u16; 256];
        let class_len = unsafe { GetClassNameW(hwnd, &mut class_buf) };
        let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);

        let mut pid: u32 = 0;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let executable = if pid != 0 {
            window_process_name(hwnd, pid)
        } else {
            String::new()
        };

        let is_fullscreen = need_fullscreen
            && !is_desktop_surface(&class_name, &executable)
            && !is_protected_shell_surface(&class_name, &executable)
            && is_hwnd_fullscreen(hwnd);

        WindowContext {
            executable,
            class_name,
            title,
            is_fullscreen,
        }
    }

    // Only the executable is stable across tab changes, child popups and fullscreen transitions.
    fn window_process_name(hwnd: HWND, pid: u32) -> String {
        struct Entry {
            hwnd: HWND,
            pid: u32,
            checked_ms: i64,
            name: String,
        }
        thread_local! {
            static LAST: RefCell<Option<Entry>> = const { RefCell::new(None) };
        }
        let now = monotonic_ms();
        if let Some(name) = LAST.with_borrow(|entry| {
            entry
                .as_ref()
                .filter(|e| e.hwnd == hwnd && e.pid == pid && now - e.checked_ms <= 250)
                .map(|e| e.name.clone())
        }) {
            return name;
        }
        let name = process_name(pid);
        if !name.is_empty() {
            LAST.set(Some(Entry {
                hwnd,
                pid,
                checked_ms: now,
                name: name.clone(),
            }));
        }
        name
    }

    fn process_is_more_privileged(pid: u32) -> bool {
        struct Cached {
            pid: u32,
            checked_ms: i64,
            elevated: bool,
        }
        thread_local! {
            static LAST: RefCell<Option<Cached>> = const { RefCell::new(None) };
        }
        let now = monotonic_ms();
        if let Some(elevated) = LAST.with_borrow(|entry| {
            entry
                .as_ref()
                .filter(|e| e.pid == pid && now.saturating_sub(e.checked_ms) <= 250)
                .map(|e| e.elevated)
        }) {
            return elevated;
        }
        static OWN_INTEGRITY: OnceLock<Option<u32>> = OnceLock::new();
        let own = *OWN_INTEGRITY
            .get_or_init(|| process_integrity_level(unsafe { GetCurrentProcessId() }));
        let elevated = is_higher_integrity(own, process_integrity_level(pid));
        LAST.set(Some(Cached {
            pid,
            checked_ms: now,
            elevated,
        }));
        elevated
    }

    fn process_integrity_level(pid: u32) -> Option<u32> {
        if pid == 0 {
            return None;
        }
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut token = HANDLE::default();
            let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token);
            let _ = CloseHandle(process);
            opened.ok()?;
            let mut needed = 0_u32;
            let _ = GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut needed);
            if needed == 0 {
                let _ = CloseHandle(token);
                return None;
            }
            let mut buffer = vec![0_u64; (needed as usize).div_ceil(size_of::<u64>())];
            let read = GetTokenInformation(
                token,
                TokenIntegrityLevel,
                Some(buffer.as_mut_ptr().cast()),
                needed,
                &mut needed,
            );
            let _ = CloseHandle(token);
            read.ok()?;
            let label = &*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>();
            let sid = label.Label.Sid;
            if sid.0.is_null() {
                return None;
            }
            let count_ptr = GetSidSubAuthorityCount(sid);
            if count_ptr.is_null() {
                return None;
            }
            let count = *count_ptr;
            if count == 0 {
                return None;
            }
            let rid = GetSidSubAuthority(sid, u32::from(count - 1));
            if rid.is_null() {
                return None;
            }
            Some(*rid)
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
        for popup in [
            "Qt51511QWindowPopupSaveBits",
            "Qt6QWindowPopup",
            "Qt51511QWindowToolSaveBits",
            "DingMenuWnd",
            "ComboLBox",
            "ListBoxX",
        ] {
            assert!(is_app_popup_class(popup), "{popup}");
        }
        for main in [
            "Qt51514QWindowIcon",
            "Chrome_WidgetWin_1",
            "StandardFrame_DingTalkGov",
            "Zed::Window",
            "Notepad++",
            "Scintilla",
        ] {
            assert!(!is_app_popup_class(main), "{main}");
        }

        // Windows Desktop (`Progman`/`WorkerW`) supports gestures while remaining flagged as desktop surface
        assert!(is_desktop_surface("Progman", "explorer.exe"));
        assert!(is_desktop_surface("WorkerW", "explorer.exe"));
        assert!(is_desktop_surface("SHELLDLL_DefView", "explorer.exe"));
        assert!(!is_desktop_surface("CabinetWClass", "explorer.exe"));
        assert!(!is_protected_shell_surface("Progman", "explorer.exe"));
        assert!(!is_protected_shell_surface("WorkerW", "explorer.exe"));

        // Taskbar, classic menus, Win11 modern XAML context menus, Start, Search, Widgets remain protected
        assert!(is_protected_shell_surface("Shell_TrayWnd", "explorer.exe"));
        assert!(is_protected_shell_surface("Shell_SecondaryTrayWnd", "explorer.exe"));
        assert!(is_protected_shell_surface("#32768", "notepad.exe"));
        assert!(is_protected_shell_surface(
            "Xaml_WindowedPopupClass",
            "explorer.exe"
        ));
        assert!(is_protected_shell_surface(
            "Microsoft.UI.Content.PopupWindowSiteBridge",
            "explorer.exe"
        ));
        assert!(is_protected_shell_surface(
            "Windows.UI.Core.CoreWindow",
            "StartMenuExperienceHost.exe"
        ));
        assert!(is_protected_shell_surface(
            "Windows.UI.Core.CoreWindow",
            "SearchHost.exe"
        ));
        assert!(is_protected_shell_surface("Windows.UI.Core.CoreWindow", "ShellHost.exe"));
        assert!(is_protected_shell_surface("Chrome_WidgetWin_1", "Widgets.exe"));

        // Regular File Explorer folders & browsers remain gesture-enabled
        assert!(!is_protected_shell_surface("CabinetWClass", "explorer.exe"));
        assert!(!is_protected_shell_surface("ExploreWClass", "explorer.exe"));
        assert!(!is_protected_shell_surface("Chrome_WidgetWin_1", "chrome.exe"));
    }

    #[test]
    fn higher_integrity_targets_pass_through_only_when_strictly_more_privileged() {
        // Verified integrity RIDs: 0x2000 medium, 0x3000 high (elevated app), 0x1000 low.
        assert!(is_higher_integrity(Some(0x2000), Some(0x3000)));
        assert!(!is_higher_integrity(Some(0x2000), Some(0x2000)));
        assert!(!is_higher_integrity(Some(0x3000), Some(0x2000)));
        assert!(!is_higher_integrity(Some(0x3000), Some(0x3000)));
        // Elevated GestureSign can legitimately inject into medium-integrity targets.
        assert!(!is_higher_integrity(Some(0x3000), Some(0x2000)));
        // Unknown token read must never drop a normal target.
        assert!(!is_higher_integrity(None, Some(0x3000)));
        assert!(!is_higher_integrity(Some(0x2000), None));
    }
}
