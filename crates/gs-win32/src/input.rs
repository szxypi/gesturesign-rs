//! Low-level mouse hook (`WH_MOUSE_LL`) and Raw Input HID touch/pen listener.

#[cfg(windows)]
use crate::mouse_hook::MouseHookConfig;
use gs_core::{AppConfig, ApplicationManager, DeviceFlags, MouseButton, Point2};
use std::sync::mpsc::Sender;
#[cfg(windows)]
use std::sync::{OnceLock, RwLock};

#[cfg(any(windows, test))]
mod ignore;

#[cfg(windows)]
struct RuntimeHookPolicy {
    pie_hotkey: String,
    config: MouseHookConfig,
    ignore_fullscreen: bool,
    smart_passthrough: bool,
    wheel_volume_global: bool,
    exclusions: ignore::Exclusions,
}

#[cfg(windows)]
static HOOK_POLICY: OnceLock<RwLock<RuntimeHookPolicy>> = OnceLock::new();

#[cfg(windows)]
fn policy_lock() -> &'static RwLock<RuntimeHookPolicy> {
    HOOK_POLICY.get_or_init(|| {
        RwLock::new(RuntimeHookPolicy {
            pie_hotkey: AppConfig::default().quick_actions_hotkey,
            config: MouseHookConfig::default(),
            ignore_fullscreen: false,
            smart_passthrough: true,
            wheel_volume_global: false,
            exclusions: ignore::Exclusions::default(),
        })
    })
}

/// Updates live mouse hook interception policy (trigger button, thresholds, ignored apps).
pub fn set_mouse_hook_runtime(config: &AppConfig, apps: &ApplicationManager) {
    #[cfg(windows)]
    {
        let exclusions = ignore::Exclusions::new(apps);
        if let Ok(mut guard) = policy_lock().write() {
            let shortcut_changed = guard.pie_hotkey != config.quick_actions_hotkey;
            *guard = RuntimeHookPolicy {
                pie_hotkey: config.quick_actions_hotkey.clone(),
                config: MouseHookConfig {
                    enabled: config.recognition_enabled,
                    trigger_button: config.mouse_gesture_button,
                    drag_threshold_px: config.mouse_drag_threshold,
                    rocker_enabled: config.mouse_rocker_enabled,
                    wheel_enabled: config.mouse_wheel_tab_switch,
                    hold_passthrough_ms: i64::from(config.mouse_hold_passthrough_ms),
                    watchdog_ms: 8000,
                },
                ignore_fullscreen: config.ignore_fullscreen || config.ignore_fullscreen_video,
                smart_passthrough: config.smart_passthrough,
                wheel_volume_global: config.mouse_wheel_volume_global,
                exclusions,
            };
            if shortcut_changed {
                win_impl::post_hotkey_update();
            }
        }
    }
    #[cfg(not(windows))]
    let _ = (config, apps);
}

/// Normalized input event streamed from Win32 hooks into `gs-daemon`.
#[derive(Debug, Clone, PartialEq)]
pub enum RawInputEvent {
    /// Mouse gesture trigger button drag initiated (after exceeding drag threshold).
    MouseDown {
        /// Button that initiated drag.
        button: MouseButton,
        /// Initial press screen coordinates.
        point: Point2,
    },
    /// Mouse cursor movement while capturing.
    MouseMove {
        /// Screen coordinates.
        point: Point2,
    },
    /// Mouse gesture drag completed on release.
    MouseUp {
        /// Button that was released.
        button: MouseButton,
        /// Screen coordinates.
        point: Point2,
    },
    /// Mouse rocker gesture triggered (`Hold Right + Left Click`).
    MouseRockerBack {
        /// Screen coordinates.
        point: Point2,
    },
    /// Mouse wheel step while holding gesture button (`up = true` scrolls up).
    MouseWheelStep {
        /// `true` if wheel scrolled upward.
        up: bool,
        /// Screen coordinates.
        point: Point2,
    },
    /// Active mouse capture ended without normal completion (reset HUD/capture).
    MouseCancel,
    /// TouchPad, TouchScreen, or Pen contact frame.
    PointerContacts {
        /// Source device class (`TOUCH_PAD`, `TOUCH_SCREEN`, `PEN`).
        device: DeviceFlags,
        /// Contact samples `(contact_id, x, y, is_down)`.
        contacts: Vec<(i32, i32, i32, bool)>,
        /// Timestamp in ms.
        timestamp_ms: i64,
    },
    /// Global hotkey pressed (e.g. PieMenu trigger).
    GlobalHotkey {
        /// Registered hotkey id.
        id: i32,
    },
    /// The configured radial menu shortcut could not be registered.
    HotkeyFailed(String),
}

#[cfg(any(windows, test))]
fn parse_pie_hotkey(spec: &str) -> Option<gs_plugins::HotKeySettings> {
    use gs_plugins::HotKeySettings;
    // The command parser skips unknown tokens. Reject them for global bindings.
    if spec.split('+').any(|token| HotKeySettings::parse_shortcut(token) == HotKeySettings::default()) {
        return None;
    }
    let keys = HotKeySettings::parse_shortcut(spec);
    (keys.key_codes.len() == 1).then_some(keys)
}

#[test]
fn pie_hotkey_requires_one_key_and_valid_modifiers() {
    let default = parse_pie_hotkey(&AppConfig::default().quick_actions_hotkey).unwrap();
    assert!(default.control && default.alt);
    assert_eq!(default.key_codes, [32]);
    assert_eq!(parse_pie_hotkey("Win + Shift + F8").unwrap().display(), "Win+Shift+F8");
    for invalid in ["", "Ctrl+Alt", "Ctrl+A+B", "Ctrll+Space", "Win++F8"] {
        assert!(parse_pie_hotkey(invalid).is_none());
    }
}

#[test]
fn hook_exclusions_match_live_rules_across_windows_and_reloads() {
    use gs_core::WindowContext;
    let mut apps = ApplicationManager::from_json_str(
        r#"[
            {"$type":"IgnoredApp","MatchUsing":2,"MatchString":" Paint ; wPs.ExE, 邮件.exe | |工具 "},
            {"$type":"IgnoredApp","MatchUsing":0,"MatchString":"Popup"},
            {"$type":"IgnoredApp","MatchUsing":1,"MatchString":"Private"},
            {"$type":"IgnoredApp","MatchUsing":3,"MatchString":"^Doc[0-9]+[|]edit[.]exe$","IsRegEx":true},
            {"$type":"IgnoredApp","MatchUsing":2,"MatchString":"^editor[0-9]+","IsRegEx":true},
            {"$type":"IgnoredApp","MatchUsing":2,"MatchString":"edit","IsEnabled":false},
            {"$type":"UserApp","MatchUsing":2,"MatchString":"edit"}
        ]"#,
    )
    .unwrap();
    let check = |apps: &ApplicationManager| {
        let exclusions = ignore::Exclusions::new(apps);
        assert!(exclusions.need_title);
        for (exe, class, title) in [
            ("edit.exe", "Main", "Doc"),
            ("edit.exe", "Main", "Private"),
            ("edit.exe", "Main", "Doc"),
            ("edit.exe", "Popup", "Doc"),
            ("edit.exe", "Main", "Doc2"),
            ("Editor7", "", ""),
            ("PAINT.EXE", "", ""),
            ("paint.exe.exe", "", ""),
            ("WPS", "", ""),
            ("WPS.exe.exe", "", ""),
            ("邮件", "", ""),
            ("工具.exe", "", ""),
            ("", "", ""),
            ("edit.exe", "Main", "Doc"),
        ] {
            let win = WindowContext {
                executable: exe.into(),
                class_name: class.into(),
                title: title.into(),
                ..Default::default()
            };
            for _ in 0..2 {
                assert_eq!(
                    exclusions.is_ignored(&win),
                    apps.is_window_ignored(&win),
                    "{win:?}"
                );
            }
        }
    };
    check(&apps);
    apps.rules[5].is_enabled = true;
    check(&apps);
}

/// Spawns the dedicated Win32 hook & message-loop thread feeding `tx`.
pub fn start_input_hooks(tx: Sender<RawInputEvent>) -> Result<(), String> {
    start_input_hooks_notified(tx, || {})
}

/// Spawns the dedicated Win32 hook & message-loop thread feeding `tx` and invoking `on_event` upon arrival.
pub fn start_input_hooks_notified<F>(tx: Sender<RawInputEvent>, on_event: F) -> Result<(), String>
where
    F: Fn() + Send + Sync + 'static,
{
    #[cfg(windows)]
    {
        win_impl::spawn_hook_thread(tx, Box::new(on_event))
    }
    #[cfg(not(windows))]
    {
        let _ = (tx, on_event);
        Ok(())
    }
}

/// Resets any active low-level mouse capture state on the hook thread (`Recover Input`).
pub fn reset_mouse_hook_state() {
    #[cfg(windows)]
    win_impl::post_reset_hook();
}

/// Enqueues a synthetic single click at `point` outside the gesture hook state machine.
pub fn replay_mouse_click(button: MouseButton, point: Point2) {
    #[cfg(windows)]
    win_impl::enqueue_replay(button, point);
    #[cfg(not(windows))]
    let _ = (button, point);
}

/// Signals the background Win32 input hook thread to unhook and exit its message loop.
pub fn stop_input_hooks() {
    #[cfg(windows)]
    win_impl::stop_hook_thread();
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use crate::display::{
        ensure_thread_per_monitor_dpi, invalidate_display_cache, monitor_metrics_at, monotonic_ms,
    };
    use crate::mouse_hook::{HookDecision, HookInput, MouseHookMachine};
    use crate::window::window_for_hook;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::{Mutex, OnceLock};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, INPUT, INPUT_0, INPUT_MOUSE, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
        MOD_SHIFT, MOD_WIN, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN,
        MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, RegisterHotKey,
        SendInput, UnregisterHotKey, VK_CONTROL, VK_LBUTTON, VK_LWIN, VK_MBUTTON, VK_MENU,
        VK_RBUTTON, VK_RWIN, VK_SHIFT, VK_XBUTTON1, VK_XBUTTON2,
    };
    use windows::Win32::UI::Input::{
        GetRawInputData, HRAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_HEADER, RIDEV_INPUTSINK,
        RIM_TYPEHID, RegisterRawInputDevices,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        FindWindowW, GetClassNameW, GetCursorPos, GetForegroundWindow, GetMessageW,
        GetSystemMetrics, HHOOK, HWND_MESSAGE, IsWindowVisible, LLMHF_INJECTED, MSG,
        MSLLHOOKSTRUCT, PostMessageW, PostQuitMessage, RegisterClassW, SM_SWAPBUTTON, SetCursorPos,
        SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP, WM_CLOSE,
        WM_DESTROY, WM_DISPLAYCHANGE, WM_HOTKEY, WM_INPUT, WM_LBUTTONDOWN, WM_LBUTTONUP,
        WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP,
        WM_XBUTTONDOWN, WM_XBUTTONUP, WNDCLASSW,
    };
    use windows::core::{PCWSTR, w};

    const HID_USAGE_PAGE_DIGITIZER: u16 = 0x0D;
    const WM_REPLAY_CLICK: u32 = WM_APP + 101;
    const WM_RESET_HOOK: u32 = WM_APP + 102;
    const WM_UPDATE_HOTKEY: u32 = WM_APP + 103;
    const PIE_HOTKEY_ID: i32 = 1;
    const GS_SYNTHETIC_EXTRA_INFO: usize = 0x4753_5253;
    const MI_WP_SIGNATURE_MASK: usize = 0xFFFF_FF00;
    const MI_WP_SIGNATURE_VAL: usize = 0xFF51_5700;

    enum Replay {
        Click(MouseButton, Point2),
        Press(MouseButton),
    }

    static HOOK_TX: OnceLock<Mutex<Sender<RawInputEvent>>> = OnceLock::new();
    static HOOK_WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
    static MOUSE_HOOK: AtomicIsize = AtomicIsize::new(0);
    static HOOK_HWND: AtomicIsize = AtomicIsize::new(0);
    static REPLAY_QUEUE: OnceLock<Mutex<VecDeque<Replay>>> = OnceLock::new();

    thread_local! {
        static HOOK_MACHINE: RefCell<MouseHookMachine> = const { RefCell::new(MouseHookMachine::new()) };
    }

    fn has_open_popup_menu() -> bool {
        if let Ok(menu) = unsafe { FindWindowW(w!("#32768"), PCWSTR::null()) }
            && !menu.0.is_null()
            && unsafe { IsWindowVisible(menu) }.as_bool()
        {
            return true;
        }
        let fg = unsafe { GetForegroundWindow() };
        if !fg.0.is_null() {
            let mut cls = [0_u16; 64];
            let len = unsafe { GetClassNameW(fg, &mut cls) };
            if len > 0 {
                let name = String::from_utf16_lossy(&cls[..len as usize]);
                if matches!(
                    name.as_str(),
                    "#32768"
                        | "Xaml_WindowedPopupClass"
                        | "Microsoft.UI.Content.PopupWindowSiteBridge"
                        | "PopupHost"
                ) {
                    return true;
                }
            }
        }
        false
    }

    fn now_ms() -> i64 {
        monotonic_ms()
    }

    fn replay_queue() -> &'static Mutex<VecDeque<Replay>> {
        REPLAY_QUEUE.get_or_init(|| Mutex::new(VecDeque::with_capacity(8)))
    }

    pub fn spawn_hook_thread(
        tx: Sender<RawInputEvent>,
        wake: Box<dyn Fn() + Send + Sync>,
    ) -> Result<(), String> {
        let _ = HOOK_TX.set(Mutex::new(tx));
        let _ = HOOK_WAKE.set(wake);
        std::thread::Builder::new()
            .name("gs-win32-input".into())
            .spawn(move || unsafe { run_message_loop() })
            .map_err(|e| format!("failed to spawn hook thread: {e}"))?;
        Ok(())
    }

    pub fn post_reset_hook() {
        let hwnd_raw = HOOK_HWND.load(Ordering::Acquire);
        if hwnd_raw != 0 {
            let _ = unsafe {
                PostMessageW(
                    Some(HWND(hwnd_raw as *mut _)),
                    WM_RESET_HOOK,
                    WPARAM(0),
                    LPARAM(0),
                )
            };
        }
    }

    pub fn post_hotkey_update() {
        let raw = HOOK_HWND.load(Ordering::Acquire);
        if raw != 0 {
            let _ = unsafe {
                PostMessageW(Some(HWND(raw as *mut _)), WM_UPDATE_HOTKEY, WPARAM(0), LPARAM(0))
            };
        }
    }

    fn register_pie_hotkey(hwnd: HWND) {
        let Ok(policy) = policy_lock().read() else { return };
        let spec = policy.pie_hotkey.clone();
        drop(policy);
        let spec = spec.trim();
        if spec.is_empty() || spec.eq_ignore_ascii_case("none") {
            return;
        }
        let Some(keys) = parse_pie_hotkey(spec) else {
            emit_event(RawInputEvent::HotkeyFailed(format!("快捷轮盘快捷键格式无效：{spec}")));
            return;
        };
        let mut mods = MOD_NOREPEAT;
        for (enabled, flag) in [
            (keys.control, MOD_CONTROL),
            (keys.alt, MOD_ALT),
            (keys.shift, MOD_SHIFT),
            (keys.windows, MOD_WIN),
        ] {
            if enabled {
                mods |= flag;
            }
        }
        let vk = u32::from(keys.key_codes[0]);
        if let Err(err) = unsafe { RegisterHotKey(Some(hwnd), PIE_HOTKEY_ID, mods, vk) } {
            emit_event(RawInputEvent::HotkeyFailed(format!("无法注册快捷轮盘快捷键 {spec}：{err}")));
        }
    }

    fn emit_event(ev: RawInputEvent) {
        if let Some(lock) = HOOK_TX.get()
            && let Ok(tx) = lock.lock()
            && tx.send(ev).is_ok()
            && let Some(wake) = HOOK_WAKE.get()
        {
            wake();
        }
    }

    fn is_vk_down(vk: u16) -> bool {
        (unsafe { GetAsyncKeyState(i32::from(vk)) } as u16 & 0x8000) != 0
    }

    fn effective_mouse_vk(btn: MouseButton) -> u16 {
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        match btn {
            MouseButton::Left => {
                if swapped { VK_RBUTTON.0 } else { VK_LBUTTON.0 }
            }
            MouseButton::Right => {
                if swapped { VK_LBUTTON.0 } else { VK_RBUTTON.0 }
            }
            MouseButton::Middle => VK_MBUTTON.0,
            MouseButton::XButton1 => VK_XBUTTON1.0,
            MouseButton::XButton2 => VK_XBUTTON2.0,
            MouseButton::None => 0,
        }
    }

    fn is_chord_active(trigger: MouseButton) -> bool {
        if is_vk_down(VK_CONTROL.0)
            || is_vk_down(VK_MENU.0)
            || is_vk_down(VK_SHIFT.0)
            || is_vk_down(VK_LWIN.0)
            || is_vk_down(VK_RWIN.0)
        {
            return true;
        }
        trigger != MouseButton::Left && is_vk_down(effective_mouse_vk(MouseButton::Left))
    }

    fn is_trigger_physically_down(trigger: MouseButton) -> bool {
        let vk = effective_mouse_vk(trigger);
        vk != 0 && is_vk_down(vk)
    }

    fn mouse_button_flags(button: MouseButton) -> (
        windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS,
        windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS,
        u32,
    ) {
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        match button {
            MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0_u32),
            MouseButton::XButton1 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1_u32),
            MouseButton::XButton2 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2_u32),
            MouseButton::Left => {
                if swapped {
                    (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0_u32)
                } else {
                    (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0_u32)
                }
            }
            MouseButton::Right | MouseButton::None => {
                if swapped {
                    (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0_u32)
                } else {
                    (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0_u32)
                }
            }
        }
    }

    fn post_replay_message() {
        let hwnd_raw = HOOK_HWND.load(Ordering::Acquire);
        if hwnd_raw != 0 {
            let _ = unsafe {
                PostMessageW(
                    Some(HWND(hwnd_raw as *mut _)),
                    WM_REPLAY_CLICK,
                    WPARAM(0),
                    LPARAM(0),
                )
            };
        }
    }

    pub fn enqueue_replay(button: MouseButton, pt: Point2) {
        if let Ok(mut q) = replay_queue().lock() {
            q.push_back(Replay::Click(button, pt));
        }
        post_replay_message();
    }

    fn enqueue_press(button: MouseButton) {
        if let Ok(mut q) = replay_queue().lock() {
            q.push_back(Replay::Press(button));
        }
        post_replay_message();
    }

    fn flush_replay_clicks() {
        loop {
            let item = replay_queue()
                .lock()
                .ok()
                .and_then(|mut q| q.pop_front());
            let Some(replay) = item else {
                break;
            };
            let (button, pt_opt) = match replay {
                Replay::Click(button, pt) => (button, Some(pt)),
                Replay::Press(button) => (button, None),
            };
            if let Some(pt) = pt_opt {
                let mut cur = POINT::default();
                let need_warp = !unsafe { GetCursorPos(&mut cur) }.is_ok()
                    || (cur.x - pt.x).abs() > 1
                    || (cur.y - pt.y).abs() > 1;
                if need_warp {
                    let _ = unsafe { SetCursorPos(pt.x, pt.y) };
                }
            }
            let (down_flag, up_flag, data) = mouse_button_flags(button);
            let make = |flags| INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: data,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: GS_SYNTHETIC_EXTRA_INFO,
                    },
                },
            };
            if pt_opt.is_some() {
                let inputs = [make(down_flag), make(up_flag)];
                unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
            } else {
                let inputs = [make(down_flag)];
                unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
            }
        }
    }

    unsafe fn run_message_loop() {
        ensure_thread_per_monitor_dpi();
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
        let hmod = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let class_name: Vec<u16> = "GestureSignRsInputSink\0".encode_utf16().collect();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hmod.into(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        unsafe { RegisterClassW(&wc) };
        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                PCWSTR(class_name.as_ptr()),
                PCWSTR::null(),
                Default::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(hmod.into()),
                None,
            )
            .unwrap_or_default()
        };

        // Register Raw Input for Precision TouchPad (0x0D / 0x05) and TouchScreen (0x0D / 0x04) & Pen (0x0D / 0x02)
        let devices = [
            RAWINPUTDEVICE {
                usUsagePage: HID_USAGE_PAGE_DIGITIZER,
                usUsage: 0x05,
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: hwnd,
            },
            RAWINPUTDEVICE {
                usUsagePage: HID_USAGE_PAGE_DIGITIZER,
                usUsage: 0x04,
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: hwnd,
            },
            RAWINPUTDEVICE {
                usUsagePage: HID_USAGE_PAGE_DIGITIZER,
                usUsage: 0x02,
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: hwnd,
            },
        ];
        let _ = unsafe { RegisterRawInputDevices(&devices, size_of::<RAWINPUTDEVICE>() as u32) };

        if let Ok(hook) = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0) } {
            MOUSE_HOOK.store(hook.0 as isize, Ordering::Release);
        }
        HOOK_HWND.store(hwnd.0 as isize, Ordering::Release);
        register_pie_hotkey(hwnd);

        let mut msg = MSG::default();
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
            let _ = unsafe { TranslateMessage(&msg) };
            unsafe { DispatchMessageW(&msg) };
        }

        let hook_raw = MOUSE_HOOK.swap(0, Ordering::AcqRel);
        if hook_raw != 0 {
            let _ = unsafe { UnhookWindowsHookEx(HHOOK(hook_raw as *mut _)) };
        }
        let _ = unsafe { UnregisterHotKey(Some(hwnd), PIE_HOTKEY_ID) };
        HOOK_HWND.store(0, Ordering::Release);
    }

    pub fn stop_hook_thread() {
        let hook_raw = MOUSE_HOOK.swap(0, Ordering::AcqRel);
        if hook_raw != 0 {
            let _ = unsafe { UnhookWindowsHookEx(HHOOK(hook_raw as *mut _)) };
        }
        let hwnd_raw = HOOK_HWND.swap(0, Ordering::AcqRel);
        if hwnd_raw != 0 {
            let _ = unsafe {
                PostMessageW(
                    Some(HWND(hwnd_raw as *mut _)),
                    WM_CLOSE,
                    WPARAM(0),
                    LPARAM(0),
                )
            };
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_CLOSE => {
                let _ = unsafe { DestroyWindow(hwnd) };
                LRESULT(0)
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            WM_REPLAY_CLICK => {
                flush_replay_clicks();
                LRESULT(0)
            }
            WM_RESET_HOOK => {
                HOOK_MACHINE.with(|cell| cell.borrow_mut().reset());
                LRESULT(0)
            }
            WM_DISPLAYCHANGE => {
                invalidate_display_cache();
                HOOK_MACHINE.with(|cell| cell.borrow_mut().reset());
                emit_event(RawInputEvent::MouseCancel);
                LRESULT(0)
            }
            WM_UPDATE_HOTKEY => {
                let _ = unsafe { UnregisterHotKey(Some(hwnd), PIE_HOTKEY_ID) };
                register_pie_hotkey(hwnd);
                LRESULT(0)
            }
            WM_HOTKEY if wparam.0 as i32 == PIE_HOTKEY_ID => {
                emit_event(RawInputEvent::GlobalHotkey { id: wparam.0 as i32 });
                LRESULT(0)
            }
            WM_INPUT => {
                // Only the device type is consumed. Read into an aligned header, not a HID packet.
                let mut header = RAWINPUTHEADER::default();
                let hdr_size = size_of::<RAWINPUTHEADER>() as u32;
                let mut size = hdr_size;
                let got = unsafe {
                    GetRawInputData(
                        HRAWINPUT(lparam.0 as *mut _),
                        RID_HEADER,
                        Some((&raw mut header).cast()),
                        &mut size,
                        hdr_size,
                    )
                };
                if got == hdr_size && header.dwType == RIM_TYPEHID.0 {
                    emit_event(RawInputEvent::PointerContacts {
                        device: DeviceFlags::TOUCH_PAD,
                        contacts: Vec::new(),
                        timestamp_ms: now_ms(),
                    });
                }
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn classify_hook_input(
        msg: u32,
        info: &MSLLHOOKSTRUCT,
    ) -> Option<(HookInput, MouseHookConfig)> {
        // Idle motion, scrolling and ordinary left clicks need no policy lock or key polling.
        let interested = match msg {
            WM_MOUSEMOVE | WM_MOUSEWHEEL | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP => {
                HOOK_MACHINE.with_borrow(MouseHookMachine::is_active)
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP => {
                HOOK_MACHINE.with_borrow(MouseHookMachine::needs_left_events)
            }
            WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => true,
            _ => false,
        };
        if !interested {
            return None;
        }

        let policy = policy_lock().read().ok()?;
        let mut cfg = policy.config;
        let trigger = cfg.trigger_button;
        let point = Point2::new(info.pt.x, info.pt.y);
        let now_ms = now_ms();
        let trigger_down = || {
            !HOOK_MACHINE.with_borrow(|machine| machine.needs_button_poll(now_ms))
                || is_trigger_physically_down(trigger)
        };
        let event = match msg {
            WM_MOUSEMOVE => HookInput::Move {
                point,
                now_ms,
                trigger_physically_down: trigger_down(),
            },
            WM_LBUTTONDOWN => HookInput::LeftDown {
                point,
                now_ms,
                trigger_physically_down: trigger_down(),
            },
            WM_LBUTTONUP => HookInput::LeftUp(point),
            WM_MOUSEWHEEL => HookInput::Wheel {
                delta: (info.mouseData >> 16) as i16 as i32,
                point,
                now_ms,
                trigger_physically_down: trigger_down(),
            },
            _ => {
                let button = match msg {
                    WM_RBUTTONDOWN | WM_RBUTTONUP => MouseButton::Right,
                    WM_MBUTTONDOWN | WM_MBUTTONUP => MouseButton::Middle,
                    WM_XBUTTONDOWN | WM_XBUTTONUP => match info.mouseData >> 16 {
                        1 => MouseButton::XButton1,
                        2 => MouseButton::XButton2,
                        _ => return None,
                    },
                    _ => return None,
                };
                if button != trigger {
                    return None;
                }
                if matches!(msg, WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP) {
                    return Some((HookInput::TriggerUp { point }, cfg));
                }

                // A repeated DOWN must reach the machine even over an ignored window.
                let active = HOOK_MACHINE.with_borrow(MouseHookMachine::is_active);
                let (desktop_surface, wheel_allowed) = if active {
                    (false, false)
                } else {
                    if !cfg.enabled || is_chord_active(trigger) || has_open_popup_menu() {
                        return None;
                    }
                    let probe = window_for_hook(
                        point.x,
                        point.y,
                        policy.exclusions.need_title,
                        policy.ignore_fullscreen || policy.smart_passthrough,
                    );
                    let is_browser = gs_core::is_browser_executable(&probe.context.executable);
                    if probe.is_shell_surface
                        || probe.is_elevated_target
                        || (policy.ignore_fullscreen && probe.context.is_fullscreen)
                        || (policy.smart_passthrough && probe.app_owns_pointer)
                        || (policy.smart_passthrough
                            && probe.is_borderless_fullscreen
                            && !is_browser)
                        || policy.exclusions.is_ignored(&probe.context)
                    {
                        return None;
                    }
                    let wheel_allowed =
                        cfg.wheel_enabled && (policy.wheel_volume_global || is_browser);
                    cfg = cfg.for_press(policy.smart_passthrough, &probe.context.executable);
                    (probe.is_desktop_surface, wheel_allowed)
                };
                let mon = monitor_metrics_at(point.x, point.y);
                HookInput::TriggerDown {
                    point,
                    now_ms,
                    chord_active: false,
                    dpi_scale_pct: mon.dpi_scale_pct,
                    injected_source: (info.flags & LLMHF_INJECTED) != 0 || mon.is_remote_session,
                    desktop_surface,
                    wheel_allowed,
                }
            }
        };
        Some((event, cfg))
    }

    unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let mut suppress = false;
        if code >= 0 && lparam.0 != 0 {
            let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
            // Ignore our own replayed clicks / synthetic actions and Windows legacy touch-to-mouse
            // promotion, while ALLOWING RDP / RustDesk / ToDesk / AnyDesk (`LLMHF_INJECTED`) input.
            let is_self_or_touch = info.dwExtraInfo == GS_SYNTHETIC_EXTRA_INFO
                || (info.dwExtraInfo & MI_WP_SIGNATURE_MASK) == MI_WP_SIGNATURE_VAL;
            if !is_self_or_touch && let Some((ev, cfg)) = classify_hook_input(wparam.0 as u32, info)
            {
                let decision =
                    HOOK_MACHINE.with_borrow_mut(|machine| machine.handle(ev, cfg, false));
                match decision {
                    HookDecision::PassThrough => {}
                    HookDecision::SuppressOnly => {
                        suppress = true;
                        if matches!(ev, HookInput::TriggerUp { .. }) {
                            emit_event(RawInputEvent::MouseCancel);
                        }
                    }
                    HookDecision::ResetAndCancel => {
                        emit_event(RawInputEvent::MouseCancel);
                    }
                    HookDecision::StartDrag { start, current } => {
                        emit_event(RawInputEvent::MouseDown {
                            button: cfg.trigger_button,
                            point: start,
                        });
                        emit_event(RawInputEvent::MouseMove { point: current });
                    }
                    HookDecision::DragMove { current } => {
                        emit_event(RawInputEvent::MouseMove { point: current });
                    }
                    HookDecision::ReplayClickAndSuppress { button, point } => {
                        suppress = true;
                        enqueue_replay(button, point);
                    }
                    HookDecision::ReleaseHeldPress { button } => {
                        enqueue_press(button);
                    }
                    HookDecision::FinishDragAndSuppress { button, point } => {
                        suppress = true;
                        emit_event(RawInputEvent::MouseUp { button, point });
                    }
                    HookDecision::TriggerRockerBackAndSuppress { point } => {
                        suppress = true;
                        emit_event(RawInputEvent::MouseCancel);
                        emit_event(RawInputEvent::MouseRockerBack { point });
                    }
                    HookDecision::TriggerWheelStepAndSuppress { up, point } => {
                        suppress = true;
                        emit_event(RawInputEvent::MouseCancel);
                        emit_event(RawInputEvent::MouseWheelStep { up, point });
                    }
                }
            }
        }
        if suppress {
            return LRESULT(1);
        }
        let hook = MOUSE_HOOK.load(Ordering::Acquire);
        let hhook = if hook != 0 {
            Some(HHOOK(hook as *mut _))
        } else {
            None
        };
        unsafe { CallNextHookEx(hhook, code, wparam, lparam) }
    }
}
