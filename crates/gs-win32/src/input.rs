//! Low-level mouse hook (`WH_MOUSE_LL`) and Raw Input HID touch/pen listener.

use gs_core::{DeviceFlags, MouseButton, Point2};
use std::sync::mpsc::Sender;

/// Normalized input event streamed from Win32 hooks into `gs-daemon`.
#[derive(Debug, Clone, PartialEq)]
pub enum RawInputEvent {
    /// Mouse button press.
    MouseDown {
        /// Button that went down.
        button: MouseButton,
        /// Screen coordinates.
        point: Point2,
    },
    /// Mouse cursor movement while capturing.
    MouseMove {
        /// Screen coordinates.
        point: Point2,
    },
    /// Mouse button release.
    MouseUp {
        /// Button that went up.
        button: MouseButton,
        /// Screen coordinates.
        point: Point2,
    },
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

/// Spawns the Win32 hook & message-loop thread feeding `tx` and invoking `on_event` upon arrival.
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

/// Signals the background Win32 input hook thread to unhook and exit its message loop.
pub fn stop_input_hooks() {
    #[cfg(windows)]
    win_impl::stop_hook_thread();
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, RegisterHotKey, UnregisterHotKey,
    };
    use windows::Win32::UI::Input::{
        RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, GetRawInputData,
        RegisterRawInputDevices,
    };
    const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
    const HID_USAGE_GENERIC_MOUSE: u16 = 0x02;
    const HID_USAGE_PAGE_DIGITIZER: u16 = 0x0D;
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        GetMessageW, HHOOK, HWND_MESSAGE, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, PostMessageW,
        PostQuitMessage, RegisterClassW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
        WH_MOUSE_LL, WM_CLOSE, WM_DESTROY, WM_HOTKEY, WM_INPUT, WM_LBUTTONDOWN, WM_LBUTTONUP,
        WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP,
        WM_XBUTTONDOWN, WM_XBUTTONUP, WNDCLASSW,
    };
    use windows::core::PCWSTR;

    static HOOK_TX: OnceLock<Mutex<Sender<RawInputEvent>>> = OnceLock::new();
    static HOOK_WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
    static MOUSE_HOOK: AtomicIsize = AtomicIsize::new(0);
    static HOOK_HWND: AtomicIsize = AtomicIsize::new(0);

    fn now_ms() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64)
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

    fn emit_event(ev: RawInputEvent) {
        if let Some(lock) = HOOK_TX.get()
            && let Ok(tx) = lock.lock()
            && tx.send(ev).is_ok()
            && let Some(wake) = HOOK_WAKE.get()
        {
            wake();
        }
    }

    unsafe fn run_message_loop() {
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

    unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && lparam.0 != 0 {
            let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
            if (info.flags & LLMHF_INJECTED) == 0 {
                let pt = Point2::new(info.pt.x, info.pt.y);
                let ev = match wparam.0 as u32 {
                    WM_LBUTTONDOWN => Some(RawInputEvent::MouseDown { button: MouseButton::Left, point: pt }),
                    WM_LBUTTONUP => Some(RawInputEvent::MouseUp { button: MouseButton::Left, point: pt }),
                    WM_RBUTTONDOWN => Some(RawInputEvent::MouseDown { button: MouseButton::Right, point: pt }),
                    WM_RBUTTONUP => Some(RawInputEvent::MouseUp { button: MouseButton::Right, point: pt }),
                    WM_MBUTTONDOWN => Some(RawInputEvent::MouseDown { button: MouseButton::Middle, point: pt }),
                    WM_MBUTTONUP => Some(RawInputEvent::MouseUp { button: MouseButton::Middle, point: pt }),
                    WM_XBUTTONDOWN => {
                        let btn = if (info.mouseData >> 16) == 1 {
                            MouseButton::XButton1
                        } else {
                            MouseButton::XButton2
                        };
                        Some(RawInputEvent::MouseDown { button: btn, point: pt })
                    }
                    WM_XBUTTONUP => {
                        let btn = if (info.mouseData >> 16) == 1 {
                            MouseButton::XButton1
                        } else {
                            MouseButton::XButton2
                        };
                        Some(RawInputEvent::MouseUp { button: btn, point: pt })
                    }
                    WM_MOUSEMOVE => Some(RawInputEvent::MouseMove { point: pt }),
                    _ => None,
                };
                if let Some(event) = ev {
                    emit_event(event);
                }
            }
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
