//! Win32 command actuation (`SendInput`, CoreAudio volume, display brightness,
//! process/script launching, and window state control).

#[cfg(windows)]
use crate::actuator_win;
use gs_plugins::catalog::{HotKeySettings, MouseActionSettings, RunCommandSettings, VolumeMethod};
use gs_plugins::{PlatformActuator, PluginKind};

/// Win32 implementation of [`PlatformActuator`].
#[derive(Debug, Default, Clone)]
pub struct Win32Actuator;

impl PlatformActuator for Win32Actuator {
    fn send_hotkey(&self, settings: &HotKeySettings) -> Result<(), String> {
        #[cfg(windows)]
        {
            actuator_win::send_hotkey(settings)
        }
        #[cfg(not(windows))]
        {
            let _ = settings;
            Ok(())
        }
    }

    #[cfg(windows)]
    fn scroll_page_at(&self, point: (i32, i32), key: &HotKeySettings) -> Result<(), String> {
        actuator_win::scroll_page_at(point, key)
    }

    fn send_text(&self, text: &str) -> Result<(), String> {
        #[cfg(windows)]
        {
            actuator_win::send_unicode_text(text)
        }
        #[cfg(not(windows))]
        {
            let _ = text;
            Ok(())
        }
    }

    fn send_mouse(&self, settings: &MouseActionSettings, point: (i32, i32)) -> Result<(), String> {
        #[cfg(windows)]
        {
            actuator_win::send_mouse(settings, point)
        }
        #[cfg(not(windows))]
        {
            let _ = (settings, point);
            Ok(())
        }
    }

    fn launch_path(&self, path: &str, args: &str) -> Result<(), String> {
        #[cfg(windows)]
        {
            actuator_win::shell_execute(path, args)
        }
        #[cfg(not(windows))]
        {
            let _ = (path, args);
            Ok(())
        }
    }

    fn activate_or_launch(&self, path: &str, args: &str) -> Result<(), String> {
        let exe_token = std::path::Path::new(path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(path);
        if crate::window::activate_visible_app_window(exe_token) {
            return Ok(());
        }
        if let Ok(()) = self.launch_path(path, args) {
            return Ok(());
        }
        if exe_token.eq_ignore_ascii_case("chrome.exe") {
            for var in ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"] {
                if let Some(root) = std::env::var_os(var) {
                    let candidate = std::path::PathBuf::from(root)
                        .join("Google")
                        .join("Chrome")
                        .join("Application")
                        .join("chrome.exe");
                    if candidate.is_file()
                        && let Some(cand_str) = candidate.to_str()
                        && self.launch_path(cand_str, args).is_ok()
                    {
                        return Ok(());
                    }
                }
            }
        }
        Err(format!("未能启动或唤醒程序: {path}"))
    }

    fn run_script(&self, settings: &RunCommandSettings) -> Result<(), String> {
        #[cfg(windows)]
        {
            actuator_win::run_script(settings)
        }
        #[cfg(not(windows))]
        {
            let _ = settings;
            Ok(())
        }
    }

    fn open_default_browser(&self) -> Result<(), String> {
        self.launch_path("https://www.bing.com", "")
    }

    fn adjust_volume(&self, method: VolumeMethod, percent: i32) -> Result<(), String> {
        #[cfg(windows)]
        {
            actuator_win::adjust_volume(method, percent)
        }
        #[cfg(not(windows))]
        {
            let _ = (method, percent);
            Ok(())
        }
    }

    fn adjust_brightness(&self, method: i32, percent: i32) -> Result<(), String> {
        #[cfg(windows)]
        {
            actuator_win::adjust_brightness(method, percent)
        }
        #[cfg(not(windows))]
        {
            let _ = (method, percent);
            Ok(())
        }
    }

    fn media_command(&self, kind: PluginKind) -> Result<(), String> {
        #[cfg(windows)]
        {
            actuator_win::send_media_vk(kind)
        }
        #[cfg(not(windows))]
        {
            let _ = kind;
            Ok(())
        }
    }

    fn window_command(&self, kind: PluginKind) -> Result<(), String> {
        #[cfg(windows)]
        {
            actuator_win::window_command(kind)
        }
        #[cfg(not(windows))]
        {
            let _ = kind;
            Ok(())
        }
    }

    fn focus_window_at(&self, point: (i32, i32)) -> Result<(), String> {
        crate::window::try_focus_root_window_at_point(point.0, point.1)
    }

    fn smart_browser_or_window(&self, kind: PluginKind, is_browser: bool) -> Result<(), String> {
        let mut hk = HotKeySettings::default();
        match (kind, is_browser) {
            (PluginKind::SmartClose, true) => {
                hk.control = true;
                hk.key_codes = vec![0x57];
            }
            (PluginKind::SmartClose, false) => {
                hk.alt = true;
                hk.key_codes = vec![0x73];
            }
            (PluginKind::SmartNewTab, _) => {
                hk.control = true;
                hk.key_codes = vec![0x54];
            }
            _ => return Ok(()),
        }
        self.send_hotkey(&hk)
    }

    fn notify(&self, title: &str, message: &str) -> Result<(), String> {
        let _ = (title, message);
        Ok(())
    }

    fn toggle_touch_keyboard(&self) -> Result<(), String> {
        self.launch_path(r"C:\Program Files\Common Files\microsoft shared\ink\TabTip.exe", "")
    }

    fn toggle_recognition(&self, temporary: bool) -> Result<(), String> {
        let _ = temporary;
        Ok(())
    }
}
