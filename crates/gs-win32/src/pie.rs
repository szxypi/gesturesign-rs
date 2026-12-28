//! Window and pointer state captured before showing the radial menu.

#[cfg(windows)]
use windows::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint},
    UI::WindowsAndMessaging::{
        GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible,
        SetForegroundWindow,
    },
};

/// The original foreground window and its owner, used to reject stale handles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PieTarget {
    #[cfg(windows)]
    hwnd: isize,
    #[cfg(windows)]
    pid: u32,
}

impl PieTarget {
    /// Capture before the popup or the tray context menu takes focus.
    #[must_use]
    pub fn capture() -> Self {
        #[cfg(windows)]
        {
            let hwnd = unsafe { GetForegroundWindow() };
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            Self {
                hwnd: hwnd.0 as isize,
                pid,
            }
        }
        #[cfg(not(windows))]
        Self::default()
    }

    /// Only allow keyboard input after verifying the original target has focus.
    #[must_use]
    pub fn restore(self) -> bool {
        #[cfg(windows)]
        {
            let hwnd = HWND(self.hwnd as *mut _);
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            if pid == 0 || pid != self.pid || !unsafe { IsWindowVisible(hwnd) }.as_bool() {
                return false;
            }
            if unsafe { GetForegroundWindow() } != hwnd {
                let _ = unsafe { SetForegroundWindow(hwnd) };
            }
            unsafe { GetForegroundWindow() == hwnd }
        }
        #[cfg(not(windows))]
        true
    }
}

/// Monitor handle and pointer position in that monitor's logical screen coordinates.
#[must_use]
pub fn cursor_location() -> Option<(u64, f32, f32)> {
    #[cfg(windows)]
    {
        let mut pt = POINT::default();
        unsafe { GetCursorPos(&mut pt) }.ok()?;
        let monitor = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
        let dpi = crate::monitor_metrics_at(pt.x, pt.y).dpi_scale;
        Some((monitor.0 as u64, pt.x as f32 / dpi, pt.y as f32 / dpi))
    }
    #[cfg(not(windows))]
    None
}
