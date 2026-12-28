//! Windows-specific actuation (`SendInput`, CoreAudio COM, WMI brightness, ShellExecute).

use gs_plugins::catalog::{
    HotKeySettings, MouseActionKind, MouseActionSettings, RunCommandSettings, ScriptEngine,
    VolumeMethod,
};
use gs_plugins::PluginKind;
use std::os::windows::process::CommandExt;
use std::process::Command;
use windows::Win32::Foundation::POINT;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationScrollPattern, UIA_EditControlTypeId,
    UIA_ScrollPatternId, UIA_ScrollPatternNoScroll,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL, MOUSEINPUT, MapVirtualKeyW,
    SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GWL_EXSTYLE, GetAncestor, GetClassNameW, GetForegroundWindow, GetSystemMetrics,
    GetWindowLongW, GetWindowThreadProcessId, WindowFromPoint,
    HWND_NOTOPMOST, HWND_TOPMOST, IsZoomed, SM_SWAPBUTTON, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE,
    SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowPos, ShowWindow, WS_EX_TOPMOST,
};
use windows::core::{HSTRING, PCWSTR};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const GS_SYNTHETIC_EXTRA_INFO: usize = 0x4753_5253;

fn is_extended_vk(vk: u16) -> bool {
    matches!(
        vk,
        0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0x5D | 0x6F | 0x90 | 0xA3 | 0xA5 | 0xA6..=0xAC
    )
}

fn key_input(vk: u16, up: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) } as u16;
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if is_extended_vk(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: GS_SYNTHETIC_EXTRA_INFO,
            },
        },
    }
}

pub fn scroll_page_at((x, y): (i32, i32), key: &HotKeySettings) -> Result<(), String> {
    let point = POINT { x, y };
    let target = unsafe { GetForegroundWindow() };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(target, Some(&mut pid)) };
    if pid == 0 || unsafe { GetAncestor(WindowFromPoint(point), GA_ROOT) } != target {
        return Err("手势起点窗口已失去焦点".into());
    }
    let hwnd = target.0 as isize;
    let percent = if key.key_codes == [0x24] { 0.0 } else { 100.0 };
    let fallback = key.clone();
    // UI Automation providers can block. All COM objects stay on this worker.
    std::thread::Builder::new()
        .name("gs-scroll".into())
        .spawn(move || {
            crate::ensure_thread_per_monitor_dpi();
            let active = || unsafe {
                GetForegroundWindow().0 as isize == hwnd
                    && GetAncestor(WindowFromPoint(point), GA_ROOT).0 as isize == hwnd
            };
            if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok() {
                let handled = scroll_region(point, pid, percent, active).is_some();
                unsafe { CoUninitialize() };
                if handled {
                    return;
                }
            }
            if active() {
                let _ = send_hotkey(&fallback);
            }
        })
        .map(|_| ())
        .map_err(|err| err.to_string())
}

fn scroll_region(point: POINT, pid: u32, percent: f64, active: impl Fn() -> bool) -> Option<()> {
    unsafe {
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).ok()?;
        // Chrome resolves hits asynchronously. Its first answer can be the previous pane.
        let _ = ui.ElementFromPoint(point);
        std::thread::sleep(std::time::Duration::from_millis(80));
        if !active() {
            return None;
        }
        let mut element = ui.ElementFromPoint(point).ok()?;
        let walker = ui.RawViewWalker().ok()?;
        // Prefer the innermost scrollable ancestor. Bound calls into the external provider.
        for _ in 0..48 {
            if element.CurrentProcessId().ok()? as u32 != pid {
                return None;
            }
            if let Ok(scroll) =
                element.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId)
                && scroll.CurrentVerticallyScrollable().is_ok_and(|v| v.as_bool())
            {
                let edit = ui.GetFocusedElement().ok().and_then(|field| {
                    if field.CurrentControlType().ok()? != UIA_EditControlTypeId
                        || field.CurrentProcessId().ok()? as u32 != pid
                    {
                        return None;
                    }
                    Some((field.CurrentBoundingRectangle().ok()?, field))
                });
                if !active() {
                    return None;
                }
                scroll.SetScrollPercent(UIA_ScrollPatternNoScroll, percent).ok()?;
                // Chrome can focus the document when scrolling. Only refocus a stationary
                // visible edit field, and only if focus went to this scroll target.
                if let Some((bounds, field)) = edit {
                    std::thread::sleep(std::time::Duration::from_millis(60));
                    if let Ok(current) = ui.GetFocusedElement()
                        && ui.CompareElements(&current, &element).is_ok_and(|v| v.as_bool())
                        && field.CurrentBoundingRectangle().ok() == Some(bounds)
                        && field.CurrentIsOffscreen().is_ok_and(|v| !v.as_bool())
                        && active()
                    {
                        let _ = field.SetFocus();
                    }
                }
                return Some(());
            }
            element = walker.GetParentElement(&element).ok()?;
        }
        None
    }
}

pub fn send_hotkey(settings: &HotKeySettings) -> Result<(), String> {
    if settings.alt
        && !settings.control
        && !settings.windows
        && settings.key_codes == [0x73]
        && is_foreground_desktop_or_shell()
    {
        return Ok(());
    }
    let mut mods = Vec::new();
    if settings.windows {
        mods.push(VK_LWIN.0);
    }
    if settings.control {
        mods.push(VK_CONTROL.0);
    }
    if settings.shift {
        mods.push(VK_SHIFT.0);
    }
    if settings.alt {
        mods.push(VK_MENU.0);
    }

    let mut inputs = Vec::with_capacity((mods.len() + settings.key_codes.len()) * 2);
    for &m in &mods {
        inputs.push(key_input(m, false));
    }
    for &k in &settings.key_codes {
        inputs.push(key_input(k, false));
    }
    for &k in settings.key_codes.iter().rev() {
        inputs.push(key_input(k, true));
    }
    for &m in mods.iter().rev() {
        inputs.push(key_input(m, true));
    }
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent == 0 {
        Err("SendInput failed".into())
    } else {
        Ok(())
    }
}

pub fn send_unicode_text(text: &str) -> Result<(), String> {
    let mut inputs = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: unit,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: GS_SYNTHETIC_EXTRA_INFO,
                    },
                },
            });
        }
    }
    if !inputs.is_empty() {
        unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    }
    Ok(())
}

pub fn send_mouse(settings: &MouseActionSettings, _point: (i32, i32)) -> Result<(), String> {
    let mut inputs = Vec::new();
    let make = |flags, data: u32| INPUT {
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
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let left_down = if swapped { MOUSEEVENTF_RIGHTDOWN } else { MOUSEEVENTF_LEFTDOWN };
    let left_up = if swapped { MOUSEEVENTF_RIGHTUP } else { MOUSEEVENTF_LEFTUP };
    let right_down = if swapped { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_RIGHTDOWN };
    let right_up = if swapped { MOUSEEVENTF_LEFTUP } else { MOUSEEVENTF_RIGHTUP };
    match settings.kind {
        MouseActionKind::LeftClick => {
            inputs.push(make(left_down, 0));
            inputs.push(make(left_up, 0));
        }
        MouseActionKind::RightClick => {
            inputs.push(make(right_down, 0));
            inputs.push(make(right_up, 0));
        }
        MouseActionKind::MiddleClick => {
            inputs.push(make(MOUSEEVENTF_MIDDLEDOWN, 0));
            inputs.push(make(MOUSEEVENTF_MIDDLEUP, 0));
        }
        MouseActionKind::DoubleClick => {
            for _ in 0..2 {
                inputs.push(make(left_down, 0));
                inputs.push(make(left_up, 0));
            }
        }
        MouseActionKind::WheelUp => {
            inputs.push(make(MOUSEEVENTF_WHEEL, settings.wheel_delta.unsigned_abs()));
        }
        MouseActionKind::WheelDown => {
            inputs.push(make(
                MOUSEEVENTF_WHEEL,
                settings.wheel_delta.unsigned_abs().wrapping_neg(),
            ));
        }
    }
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    Ok(())
}

pub fn shell_execute(path: &str, args: &str) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("Empty launch path".into());
    }
    let op = HSTRING::from("open");
    let file = HSTRING::from(path);
    let params = HSTRING::from(args);
    let res = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(op.as_ptr()),
            PCWSTR(file.as_ptr()),
            if args.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(params.as_ptr())
            },
            PCWSTR::null(),
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) <= 32 {
        Err(format!("ShellExecuteW failed ({})", res.0 as isize))
    } else {
        Ok(())
    }
}

pub fn run_script(settings: &RunCommandSettings) -> Result<(), String> {
    if settings.command.trim().is_empty() {
        return Err("Empty script command".into());
    }
    let mut cmd = match settings.engine {
        ScriptEngine::PowerShell => {
            let mut c = Command::new("powershell.exe");
            let lower = settings.command.trim().to_ascii_lowercase();
            if lower.ends_with(".ps1") {
                c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", &settings.command]);
            } else {
                c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &settings.command]);
            }
            c
        }
        ScriptEngine::Python => {
            let mut c = Command::new("python.exe");
            c.arg(&settings.command);
            c
        }
        ScriptEngine::AutoHotkey => {
            let mut c = Command::new("AutoHotkey.exe");
            c.arg(&settings.command);
            c
        }
        ScriptEngine::Batch | ScriptEngine::CommandLine => {
            let mut c = Command::new("cmd.exe");
            c.args(["/C", &settings.command]);
            c
        }
    };
    if !settings.arguments.trim().is_empty() {
        cmd.args(settings.arguments.split_whitespace());
    }
    if settings.run_hidden {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("spawn script failed: {e}"))
}

pub fn adjust_volume(method: VolumeMethod, percent: i32) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("MMDeviceEnumerator: {e}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .map_err(|e| format!("GetDefaultAudioEndpoint: {e}"))?;
        let endpoint: IAudioEndpointVolume = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("IAudioEndpointVolume: {e}"))?;

        match method {
            VolumeMethod::Mute => {
                let muted = endpoint.GetMute().map_err(|e| e.to_string())?.as_bool();
                endpoint.SetMute(!muted, std::ptr::null()).map_err(|e| e.to_string())?;
            }
            VolumeMethod::Set => {
                let target = (percent.clamp(0, 100) as f32) / 100.0;
                endpoint
                    .SetMasterVolumeLevelScalar(target, std::ptr::null())
                    .map_err(|e| e.to_string())?;
            }
            VolumeMethod::VolumeUp | VolumeMethod::VolumeDown => {
                let cur = endpoint
                    .GetMasterVolumeLevelScalar()
                    .map_err(|e| e.to_string())?;
                let delta = (percent.clamp(1, 100) as f32) / 100.0;
                let next = if method == VolumeMethod::VolumeUp {
                    (cur + delta).clamp(0.0, 1.0)
                } else {
                    (cur - delta).clamp(0.0, 1.0)
                };
                endpoint
                    .SetMasterVolumeLevelScalar(next, std::ptr::null())
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
}

pub fn adjust_brightness(method: i32, percent: i32) -> Result<(), String> {
    let script = match method {
        1 => format!(
            "$m = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods; $cur = (Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness).CurrentBrightness; $m.WmiSetBrightness(1, [Math]::Max(0, $cur - {percent}))"
        ),
        2 => format!(
            "$m = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods; $m.WmiSetBrightness(1, [Math]::Clamp({percent}, 0, 100))"
        ),
        _ => format!(
            "$m = Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods; $cur = (Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness).CurrentBrightness; $m.WmiSetBrightness(1, [Math]::Min(100, $cur + {percent}))"
        ),
    };
    Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("brightness command failed: {e}"))
}

pub fn send_media_vk(kind: PluginKind) -> Result<(), String> {
    let vk = match kind {
        PluginKind::MediaPlay => 0xFA,
        PluginKind::MediaPause => 0x13,
        PluginKind::MediaNext => 0xB0,
        PluginKind::MediaPrevious => 0xB1,
        PluginKind::MediaPlayPause => 0xB3,
        PluginKind::MediaForward => 0xB0,
        PluginKind::MediaBackward => 0xB1,
        _ => return Ok(()),
    };
    send_hotkey(&HotKeySettings {
        key_codes: vec![vk],
        ..Default::default()
    })
}

fn is_foreground_desktop_or_shell() -> bool {
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        return false;
    }
    let mut cls = [0_u16; 96];
    let len = unsafe { GetClassNameW(fg, &mut cls) };
    if len <= 0 {
        return false;
    }
    let name = String::from_utf16_lossy(&cls[..len as usize]);
    crate::window::is_desktop_surface(&name, "")
        || crate::window::is_protected_shell_surface(&name, "")
}

pub fn window_command(kind: PluginKind) -> Result<(), String> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return Ok(());
    }
    if matches!(
        kind,
        PluginKind::Minimize
            | PluginKind::MaximizeRestore
            | PluginKind::ToggleWindowTopmost
            | PluginKind::ActivateWindow
    ) && is_foreground_desktop_or_shell()
    {
        return Ok(());
    }
    match kind {
        PluginKind::Minimize => {
            let _ = unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
        }
        PluginKind::MaximizeRestore => {
            let zoomed = unsafe { IsZoomed(hwnd) }.as_bool();
            let _ = unsafe { ShowWindow(hwnd, if zoomed { SW_RESTORE } else { SW_MAXIMIZE }) };
        }
        PluginKind::ToggleWindowTopmost => {
            let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
            let insert_after = if (ex_style & WS_EX_TOPMOST.0) != 0 {
                HWND_NOTOPMOST
            } else {
                HWND_TOPMOST
            };
            let _ = unsafe {
                SetWindowPos(hwnd, Some(insert_after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE)
            };
        }
        PluginKind::NextApplication => {
            return send_hotkey(&HotKeySettings {
                alt: true,
                key_codes: vec![0x09],
                ..Default::default()
            });
        }
        PluginKind::PreviousApplication => {
            return send_hotkey(&HotKeySettings {
                alt: true,
                shift: true,
                key_codes: vec![0x09],
                ..Default::default()
            });
        }
        PluginKind::ActivateWindow => {
            let _ = unsafe { SetForegroundWindow(hwnd) };
        }
        _ => {}
    }
    Ok(())
}
