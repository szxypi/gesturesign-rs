//! Low-level mouse hook (`WH_MOUSE_LL`) and Raw Input HID touch/pen listener.

#[cfg(windows)]
use crate::mouse_hook::MouseHookConfig;
use gs_core::{AppConfig, ApplicationManager, DeviceFlags, MouseButton, Point2};
use std::sync::mpsc::Sender;
#[cfg(windows)]
use std::sync::{OnceLock, RwLock};

#[cfg(windows)]
struct RuntimeHookPolicy {
    epoch: u64,
    config: MouseHookConfig,
    ignore_fullscreen: bool,
    need_title: bool,
    need_class: bool,
    apps: ApplicationManager,
}

#[cfg(windows)]
static HOOK_POLICY: OnceLock<RwLock<RuntimeHookPolicy>> = OnceLock::new();

#[cfg(windows)]
fn policy_lock() -> &'static RwLock<RuntimeHookPolicy> {
    HOOK_POLICY.get_or_init(|| {
        RwLock::new(RuntimeHookPolicy {
            epoch: 1,
            config: MouseHookConfig::default(),
            ignore_fullscreen: false,
            need_title: false,
            need_class: false,
            apps: ApplicationManager::default(),
        })
    })
}

/// Updates live mouse hook interception policy (trigger button, thresholds, ignored apps).
pub fn set_mouse_hook_runtime(config: &AppConfig, apps: &ApplicationManager) {
    #[cfg(windows)]
    {
        use gs_core::{AppTargetKind, MatchUsing};
        if let Ok(mut guard) = policy_lock().write() {
            guard.epoch = guard.epoch.wrapping_add(1);
            guard.config = MouseHookConfig {
                enabled: config.recognition_enabled,
                trigger_button: config.mouse_gesture_button,
                drag_threshold_px: config.mouse_drag_threshold,
                rocker_enabled: config.mouse_rocker_enabled,
                wheel_enabled: config.mouse_wheel_tab_switch,
                watchdog_ms: 8000,
            };
            guard.ignore_fullscreen = config.ignore_fullscreen || config.ignore_fullscreen_video;
            guard.need_title = apps.rules.iter().any(|r| {
                matches!(r.kind, AppTargetKind::Ignored | AppTargetKind::User)
                    && r.is_enabled
                    && matches!(
                        r.match_using,
                        MatchUsing::WindowTitle | MatchUsing::TitleAndExecutable
                    )
            });
            guard.need_class = apps.rules.iter().any(|r| {
                matches!(r.kind, AppTargetKind::Ignored | AppTargetKind::User)
                    && r.is_enabled
                    && matches!(r.match_using, MatchUsing::WindowClass)
            });
            guard.apps = apps.clone();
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
    use crate::window::window_context_for_hook;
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
        GetAsyncKeyState, INPUT, INPUT_0, INPUT_MOUSE, MOD_ALT, MOD_CONTROL, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN,
        MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, RegisterHotKey,
        SendInput, UnregisterHotKey, VK_CONTROL, VK_LBUTTON, VK_LWIN, VK_MBUTTON, VK_MENU,
        VK_RBUTTON, VK_RWIN, VK_SHIFT, VK_XBUTTON1, VK_XBUTTON2,
    };
    use windows::Win32::UI::Input::{
        RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, GetRawInputData,
        RegisterRawInputDevices,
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
    use windows::core::{HSTRING, PCWSTR};

    const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
    const HID_USAGE_GENERIC_MOUSE: u16 = 0x02;
    const HID_USAGE_PAGE_DIGITIZER: u16 = 0x0D;
    const WM_REPLAY_CLICK: u32 = WM_APP + 101;
    const WM_RESET_HOOK: u32 = WM_APP + 102;
    const GS_SYNTHETIC_EXTRA_INFO: usize = 0x4753_5253;
    const MI_WP_SIGNATURE_MASK: usize = 0xFFFF_FF00;
    const MI_WP_SIGNATURE_VAL: usize = 0xFF51_5700;
    const IGNORE_CACHE_TTL_MS: i64 = 250;

    #[derive(Clone, Copy, Default)]
    struct IgnoreCacheEntry {
        epoch: u64,
        hwnd: isize,
        checked_ms: i64,
        ignored: bool,
        desktop: bool,
    }

    static HOOK_TX: OnceLock<Mutex<Sender<RawInputEvent>>> = OnceLock::new();
    static HOOK_WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
    static MOUSE_HOOK: AtomicIsize = AtomicIsize::new(0);
    static HOOK_HWND: AtomicIsize = AtomicIsize::new(0);
    static REPLAY_QUEUE: OnceLock<Mutex<VecDeque<(MouseButton, Point2)>>> = OnceLock::new();

    thread_local! {
        static HOOK_MACHINE: RefCell<MouseHookMachine> = const { RefCell::new(MouseHookMachine::new()) };
        static IGNORE_CACHE: RefCell<IgnoreCacheEntry> = const {
            RefCell::new(IgnoreCacheEntry {
                epoch: 0,
                hwnd: 0,
                checked_ms: 0,
                ignored: false,
                desktop: false,
            })
        };
    }

    fn has_open_popup_menu() -> bool {
        let classic_cls = HSTRING::from("#32768");
        if let Ok(menu) = unsafe { FindWindowW(PCWSTR(classic_cls.as_ptr()), PCWSTR::null()) }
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

    fn replay_queue() -> &'static Mutex<VecDeque<(MouseButton, Point2)>> {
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

    fn snapshot_config_and_ignored(
        pt: Point2,
        now: i64,
        check_window: bool,
    ) -> (MouseHookConfig, bool, bool) {
        let Ok(guard) = policy_lock().read() else {
            return (MouseHookConfig::default(), false, false);
        };
        let cfg = guard.config;
        if !check_window || !cfg.enabled {
            return (cfg, false, false);
        }
        if has_open_popup_menu() {
            return (cfg, true, false);
        }
        let probe = window_context_for_hook(
            pt.x,
            pt.y,
            guard.need_title,
            guard.need_class,
        );
        if probe.hwnd != 0 {
            let cached = IGNORE_CACHE.with(|cell| {
                let entry = *cell.borrow();
                (entry.epoch == guard.epoch
                    && entry.hwnd == probe.hwnd
                    && now.saturating_sub(entry.checked_ms) <= IGNORE_CACHE_TTL_MS)
                    .then_some((entry.ignored, entry.desktop))
            });
            if let Some((ign, desk)) = cached {
                return (cfg, ign, desk);
            }
        }

        let ignored = probe.is_shell_surface
            || (guard.ignore_fullscreen && probe.context.is_fullscreen)
            || guard.apps.is_window_ignored(&probe.context);
        let desktop = !ignored && probe.is_desktop_surface;
        if probe.hwnd != 0 {
            IGNORE_CACHE.with(|cell| {
                *cell.borrow_mut() = IgnoreCacheEntry {
                    epoch: guard.epoch,
                    hwnd: probe.hwnd,
                    checked_ms: now,
                    ignored,
                    desktop,
                };
            });
        }
        (cfg, ignored, desktop)
    }

    pub fn enqueue_replay(button: MouseButton, pt: Point2) {
        if let Ok(mut q) = replay_queue().lock() {
            q.push_back((button, pt));
        }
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

    fn flush_replay_clicks() {
        loop {
            let item = replay_queue()
                .lock()
                .ok()
                .and_then(|mut q| q.pop_front());
            let Some((button, pt)) = item else {
                break;
            };
            let mut cur = POINT::default();
            let need_warp = !unsafe { GetCursorPos(&mut cur) }.is_ok()
                || (cur.x - pt.x).abs() > 1
                || (cur.y - pt.y).abs() > 1;
            if need_warp {
                let _ = unsafe { SetCursorPos(pt.x, pt.y) };
            }
            let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
            let (down_flag, up_flag, data) = match button {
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
            };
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
            let inputs = [make(down_flag), make(up_flag)];
            unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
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
            RAWINPUTDEVICE {
                usUsagePage: HID_USAGE_PAGE_GENERIC,
                usUsage: HID_USAGE_GENERIC_MOUSE,
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: hwnd,
            },
        ];
        let _ = unsafe { RegisterRawInputDevices(&devices, size_of::<RAWINPUTDEVICE>() as u32) };
        let _ = unsafe { RegisterHotKey(Some(hwnd), 1, MOD_CONTROL | MOD_ALT, 0x20) }; // Ctrl+Alt+Space

        if let Ok(hook) = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0) } {
            MOUSE_HOOK.store(hook.0 as isize, Ordering::Release);
        }
        HOOK_HWND.store(hwnd.0 as isize, Ordering::Release);

        let mut msg = MSG::default();
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
            let _ = unsafe { TranslateMessage(&msg) };
            unsafe { DispatchMessageW(&msg) };
        }

        let hook_raw = MOUSE_HOOK.swap(0, Ordering::AcqRel);
        if hook_raw != 0 {
            let _ = unsafe { UnhookWindowsHookEx(HHOOK(hook_raw as *mut _)) };
        }
        let _ = unsafe { UnregisterHotKey(Some(hwnd), 1) };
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
            WM_HOTKEY => {
                emit_event(RawInputEvent::GlobalHotkey { id: wparam.0 as i32 });
                LRESULT(0)
            }
            WM_INPUT => {
                let mut size: u32 = 0;
                let hraw = windows::Win32::UI::Input::HRAWINPUT(lparam.0 as *mut _);
                let hdr_size = size_of::<RAWINPUTHEADER>() as u32;
                let _ = unsafe { GetRawInputData(hraw, RID_INPUT, None, &mut size, hdr_size) };
                if size > 0 && size < 4096 {
                    let mut buf = [0_u8; 4096];
                    let got = unsafe {
                        GetRawInputData(
                            hraw,
                            RID_INPUT,
                            Some(buf.as_mut_ptr().cast()),
                            &mut size,
                            hdr_size,
                        )
                    };
                    if got > 0 && (got as usize) >= size_of::<RAWINPUTHEADER>() {
                        let raw = unsafe { &*(buf.as_ptr().cast::<RAWINPUT>()) };
                        if raw.header.dwType == 2 {
                            emit_event(RawInputEvent::PointerContacts {
                                device: DeviceFlags::TOUCH_PAD,
                                contacts: Vec::new(),
                                timestamp_ms: now_ms(),
                            });
                        }
                    }
                }
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    fn classify_hook_input(
        wparam: u32,
        info: &MSLLHOOKSTRUCT,
        trigger: MouseButton,
        now: i64,
        desktop_surface: bool,
    ) -> Option<HookInput> {
        let pt = Point2::new(info.pt.x, info.pt.y);
        match wparam {
            WM_MOUSEMOVE => Some(HookInput::Move {
                point: pt,
                now_ms: now,
                trigger_physically_down: is_trigger_physically_down(trigger),
            }),
            WM_LBUTTONDOWN => Some(HookInput::LeftDown {
                point: pt,
                now_ms: now,
                trigger_physically_down: is_trigger_physically_down(trigger),
            }),
            WM_LBUTTONUP => Some(HookInput::LeftUp(pt)),
            WM_MOUSEWHEEL => {
                let delta = ((info.mouseData >> 16) as u16) as i16 as i32;
                Some(HookInput::Wheel {
                    delta,
                    point: pt,
                    now_ms: now,
                    trigger_physically_down: is_trigger_physically_down(trigger),
                })
            }
            WM_RBUTTONDOWN if trigger == MouseButton::Right => {
                let mon = monitor_metrics_at(pt.x, pt.y);
                Some(HookInput::TriggerDown {
                    point: pt,
                    now_ms: now,
                    chord_active: is_chord_active(trigger),
                    dpi_scale_pct: mon.dpi_scale_pct,
                    injected_source: (info.flags & LLMHF_INJECTED) != 0 || mon.is_remote_session,
                    desktop_surface,
                })
            }
            WM_RBUTTONUP if trigger == MouseButton::Right => Some(HookInput::TriggerUp { point: pt }),
            WM_MBUTTONDOWN if trigger == MouseButton::Middle => {
                let mon = monitor_metrics_at(pt.x, pt.y);
                Some(HookInput::TriggerDown {
                    point: pt,
                    now_ms: now,
                    chord_active: is_chord_active(trigger),
                    dpi_scale_pct: mon.dpi_scale_pct,
                    injected_source: (info.flags & LLMHF_INJECTED) != 0 || mon.is_remote_session,
                    desktop_surface,
                })
            }
            WM_MBUTTONUP if trigger == MouseButton::Middle => {
                Some(HookInput::TriggerUp { point: pt })
            }
            WM_XBUTTONDOWN => {
                let btn = if (info.mouseData >> 16) == 1 {
                    MouseButton::XButton1
                } else {
                    MouseButton::XButton2
                };
                (btn == trigger).then(|| {
                    let mon = monitor_metrics_at(pt.x, pt.y);
                    HookInput::TriggerDown {
                        point: pt,
                        now_ms: now,
                        chord_active: is_chord_active(trigger),
                        dpi_scale_pct: mon.dpi_scale_pct,
                        injected_source: (info.flags & LLMHF_INJECTED) != 0 || mon.is_remote_session,
                        desktop_surface,
                    }
                })
            }
            WM_XBUTTONUP => {
                let btn = if (info.mouseData >> 16) == 1 {
                    MouseButton::XButton1
                } else {
                    MouseButton::XButton2
                };
                (btn == trigger).then_some(HookInput::TriggerUp { point: pt })
            }
            _ => None,
        }
    }

    unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let mut suppress = false;
        if code >= 0 && lparam.0 != 0 {
            let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
            // Ignore our own replayed clicks / synthetic actions and Windows legacy touch-to-mouse
            // promotion, while ALLOWING RDP / RustDesk / ToDesk / AnyDesk (`LLMHF_INJECTED`) input.
            let is_self_or_touch = info.dwExtraInfo == GS_SYNTHETIC_EXTRA_INFO
                || (info.dwExtraInfo & MI_WP_SIGNATURE_MASK) == MI_WP_SIGNATURE_VAL;
            if !is_self_or_touch {
                let pt = Point2::new(info.pt.x, info.pt.y);
                let msg_id = wparam.0 as u32;
                let now = now_ms();
                let is_down = matches!(msg_id, WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN);
                let (cfg, fast_skip, desktop_surface) = snapshot_config_and_ignored(pt, now, is_down);
                if !fast_skip
                    && let Some(ev) =
                        classify_hook_input(msg_id, info, cfg.trigger_button, now, desktop_surface)
                {
                    let decision =
                        HOOK_MACHINE.with(|cell| cell.borrow_mut().handle(ev, cfg, fast_skip));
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
