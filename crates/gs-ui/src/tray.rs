//! Windows system tray integration (`tray-icon`) for GestureSign RS V2.

#[cfg(any(windows, test))]
use std::time::{Duration, Instant};

#[cfg(windows)]
const MENU_ID_OPEN: &str = "gs-open";
#[cfg(windows)]
const MENU_ID_TOGGLE: &str = "gs-toggle";
#[cfg(windows)]
const MENU_ID_PIE: &str = "gs-pie";
#[cfg(windows)]
const MENU_ID_RECOVER: &str = "gs-recover";
#[cfg(windows)]
const MENU_ID_QUIT: &str = "gs-quit";
#[cfg(windows)]
const TRAY_ICON_ID: &str = "gesturesign-rs-tray";
#[cfg(windows)]
const TRAY_ICON_GUID: u128 = 0x8d4f2c61_5b7e_4a93_b1d8_3f6a9c0e2d47;

/// Commands emitted from the system tray menu into the GPUI UI/daemon loop.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    /// Open or focus the GPUI settings window.
    OpenSettings,
    /// Toggle gesture recognition pause/resume.
    ToggleRecognition,
    /// Show the native GPUI radial PieMenu.
    ShowPieMenu(gs_win32::pie::PieTarget),
    /// Recover stuck raw input / mouse hooks.
    RecoverInput,
    /// Quit GestureSign RS completely.
    Quit,
}

/// Maps a tray menu item ID to a [`TrayCommand`].
#[cfg(any(windows, test))]
#[must_use]
pub fn parse_tray_menu_command(id: &str) -> Option<TrayCommand> {
    match id {
        "gs-open" => Some(TrayCommand::OpenSettings),
        "gs-toggle" => Some(TrayCommand::ToggleRecognition),
        "gs-pie" => Some(TrayCommand::ShowPieMenu(Default::default())),
        "gs-recover" => Some(TrayCommand::RecoverInput),
        "gs-quit" => Some(TrayCommand::Quit),
        _ => None,
    }
}

/// Debounces consecutive left-click-up / double-click tray events within 350ms.
#[cfg(any(windows, test))]
#[must_use]
pub fn should_emit_tray_open(last: &mut Option<Instant>, now: Instant) -> bool {
    if let Some(prev) = *last
        && now.duration_since(prev) < Duration::from_millis(350)
    {
        return false;
    }
    *last = Some(now);
    true
}

#[cfg(windows)]
mod win_state {
    use super::TrayCommand;
    use parking_lot::Mutex;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::sync::mpsc::Sender;
    use std::time::Instant;

    pub(super) struct TrayDispatch {
        pub tx: Sender<TrayCommand>,
        pub wake: Arc<dyn Fn() + Send + Sync>,
        pub last_open: Option<Instant>,
        pub pie_target: gs_win32::pie::PieTarget,
    }

    pub(super) struct WindowsTrayState {
        // Kept alive for its Drop, which removes the notification icon via NIM_DELETE.
        pub _tray: tray_icon::TrayIcon,
        pub toggle_item: tray_icon::menu::CheckMenuItem,
    }

    pub(super) static TRAY_ACTIVE: AtomicBool = AtomicBool::new(false);
    pub(super) static HANDLERS_REGISTERED: AtomicBool = AtomicBool::new(false);
    pub(super) static TRAY_DISPATCH: Mutex<Option<TrayDispatch>> = Mutex::new(None);
}

/// Handle keeping the native tray icon alive until [`Self::shutdown`] or [`Drop`].
pub struct SystemTrayHandle {
    #[cfg(windows)]
    inner: parking_lot::Mutex<Option<win_state::WindowsTrayState>>,
    #[cfg(windows)]
    owns_active_slot: std::sync::atomic::AtomicBool,
}

impl gpui::Global for SystemTrayHandle {}

impl SystemTrayHandle {
    /// Initializes the tray icon with an event-driven wakeup callback on Windows.
    #[must_use]
    pub fn create_notified<F>(
        recognition_enabled: bool,
        on_event: F,
    ) -> (Self, std::sync::mpsc::Receiver<TrayCommand>)
    where
        F: Fn() + Send + Sync + 'static,
    {
        let (tx, rx) = std::sync::mpsc::channel();
        #[cfg(windows)]
        {
            use std::sync::Arc;
            use std::sync::atomic::{AtomicBool, Ordering};

            if win_state::TRAY_ACTIVE
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return (
                    Self {
                        inner: parking_lot::Mutex::new(None),
                        owns_active_slot: AtomicBool::new(false),
                    },
                    rx,
                );
            }

            let state = win_impl::build_tray(tx, recognition_enabled, Arc::new(on_event));
            let active = state.is_some();
            if !active {
                *win_state::TRAY_DISPATCH.lock() = None;
                win_state::TRAY_ACTIVE.store(false, Ordering::Release);
            }
            (
                Self {
                    inner: parking_lot::Mutex::new(state),
                    owns_active_slot: AtomicBool::new(active),
                },
                rx,
            )
        }
        #[cfg(not(windows))]
        {
            let _ = (tx, recognition_enabled, on_event);
            (Self {}, rx)
        }
    }

    /// Synchronizes the native tray checkmark for gesture recognition enabled state.
    pub fn set_recognition_enabled(&self, enabled: bool) {
        #[cfg(windows)]
        {
            let guard = self.inner.lock();
            if let Some(state) = guard.as_ref() {
                state.toggle_item.set_checked(enabled);
            }
        }
        #[cfg(not(windows))]
        let _ = enabled;
    }

    /// Explicitly hides and destroys the native tray icon and clears event dispatch handlers.
    pub fn shutdown(&self) {
        #[cfg(windows)]
        {
            use std::sync::atomic::Ordering;
            if let Some(state) = self.inner.lock().take() {
                drop(state);
            }
            if self.owns_active_slot.swap(false, Ordering::AcqRel) {
                *win_state::TRAY_DISPATCH.lock() = None;
                tray_icon::menu::MenuEvent::set_event_handler(None);
                tray_icon::TrayIconEvent::set_event_handler::<fn(tray_icon::TrayIconEvent)>(None);
                win_state::TRAY_ACTIVE.store(false, Ordering::Release);
            }
        }
    }
}

impl Drop for SystemTrayHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(windows)]
mod win_impl {
    use super::win_state::{HANDLERS_REGISTERED, TRAY_DISPATCH, TrayDispatch, WindowsTrayState};
    use super::{
        MENU_ID_OPEN, MENU_ID_PIE, MENU_ID_QUIT, MENU_ID_RECOVER, MENU_ID_TOGGLE, TRAY_ICON_GUID,
        TRAY_ICON_ID, TrayCommand, parse_tray_menu_command, should_emit_tray_open,
    };
    use std::sync::Arc;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::Sender;
    use std::time::Instant;
    use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    pub(super) fn build_tray(
        tx: Sender<TrayCommand>,
        enabled: bool,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Option<WindowsTrayState> {
        let menu = Menu::new();
        let open_item = MenuItem::with_id(MENU_ID_OPEN, "打开 GestureSign RS", true, None);
        let toggle_item =
            CheckMenuItem::with_id(MENU_ID_TOGGLE, "启用手势识别", true, enabled, None);
        let pie_item = MenuItem::with_id(MENU_ID_PIE, "打开快捷轮盘", true, None);
        let recover_item = MenuItem::with_id(MENU_ID_RECOVER, "重置输入捕获", true, None);
        let quit_item = MenuItem::with_id(MENU_ID_QUIT, "退出 GestureSign RS", true, None);

        let menu_ok = menu.append(&open_item).is_ok()
            && menu.append(&pie_item).is_ok()
            && menu.append(&PredefinedMenuItem::separator()).is_ok()
            && menu.append(&toggle_item).is_ok()
            && menu.append(&recover_item).is_ok()
            && menu.append(&PredefinedMenuItem::separator()).is_ok()
            && menu.append(&quit_item).is_ok();

        if !menu_ok {
            return None;
        }

        let rgba = generate_tray_rgba();
        let icon = Icon::from_rgba(rgba, 32, 32).ok()?;

        *TRAY_DISPATCH.lock() = Some(TrayDispatch {
            tx,
            wake,
            last_open: None,
            pie_target: Default::default(),
        });

        MenuEvent::set_event_handler(Some(Arc::new(move |ev: MenuEvent| {
            let dispatch = {
                let guard = TRAY_DISPATCH.lock();
                guard.as_ref().and_then(|st| {
                    let mut cmd = parse_tray_menu_command(ev.id().0.as_str())?;
                    if let TrayCommand::ShowPieMenu(target) = &mut cmd {
                        *target = st.pie_target;
                    }
                    Some((cmd, st.tx.clone(), Arc::clone(&st.wake)))
                })
            };
            if let Some((cmd, sender, wake_cb)) = dispatch
                && sender.send(cmd).is_ok()
            {
                wake_cb();
            }
        })));

        if !HANDLERS_REGISTERED.swap(true, Ordering::AcqRel) {
            TrayIconEvent::set_event_handler(Some(|ev: TrayIconEvent| {
                // The native context menu takes foreground focus on right-button release.
                if matches!(
                    ev,
                    TrayIconEvent::Click {
                        button: MouseButton::Right,
                        button_state: MouseButtonState::Down,
                        ..
                    }
                ) && let Some(st) = TRAY_DISPATCH.lock().as_mut()
                {
                    st.pie_target = gs_win32::pie::PieTarget::capture();
                }
                if matches!(
                    ev,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    }
                ) {
                    let dispatch = {
                        let mut guard = TRAY_DISPATCH.lock();
                        guard.as_mut().and_then(|st| {
                            should_emit_tray_open(&mut st.last_open, Instant::now())
                                .then(|| (st.tx.clone(), Arc::clone(&st.wake)))
                        })
                    };
                    if let Some((sender, wake_cb)) = dispatch
                        && sender.send(TrayCommand::OpenSettings).is_ok()
                    {
                        wake_cb();
                    }
                }
            }));
        }

        let tray = TrayIconBuilder::new()
            .with_id(TRAY_ICON_ID)
            .with_guid(TRAY_ICON_GUID)
            .with_menu(Box::new(menu))
            .with_tooltip("GestureSign RS — 鼠标手势控制")
            .with_icon(icon)
            .with_menu_on_left_click(false)
            .build()
            .ok()?;

        Some(WindowsTrayState { _tray: tray, toggle_item })
    }

    fn generate_tray_rgba() -> Vec<u8> {
        let mut buf = vec![0_u8; 32 * 32 * 4];
        // Average subpixels so the rounded corners and the stroke survive 16 px tray scaling.
        const PATH: [(f32, f32); 4] = [(5.5, 23.), (11., 9.), (19., 21.), (25., 8.)];
        for (idx, pixel) in buf.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let mut coverage = 0;
            let mut ink = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let x = (idx % 32) as f32 + (sx as f32 + 0.5) / 4.;
                    let y = (idx / 32) as f32 + (sy as f32 + 0.5) / 4.;
                    let corners = ((x - 16.).abs() - 9.).max(0.).powi(2)
                        + ((y - 16.).abs() - 9.).max(0.).powi(2);
                    if corners > 36. {
                        continue;
                    }
                    coverage += 1;
                    if (x - 25.).powi(2) + (y - 8.).powi(2) <= 8.
                        || PATH.windows(2).any(|pair| {
                            let (a, b) = pair[0];
                            let (u, v) = (pair[1].0 - a, pair[1].1 - b);
                            let t = (((x - a) * u + (y - b) * v) / (u * u + v * v)).clamp(0., 1.);
                            (x - a - u * t).powi(2) + (y - b - v * t).powi(2) <= 2.8
                        })
                    {
                        ink += 1;
                    }
                }
            }
            if coverage > 0 {
                let blend = |base: i32| (base + (255 - base) * ink / coverage) as u8;
                pixel.copy_from_slice(&[
                    blend(89),
                    blend(69),
                    blend(181),
                    ((255 * coverage + 8) / 16) as u8,
                ]);
            }
        }
        buf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_menu_command_mapping_and_open_debounce() {
        assert_eq!(
            parse_tray_menu_command("gs-open"),
            Some(TrayCommand::OpenSettings)
        );
        assert_eq!(
            parse_tray_menu_command("gs-toggle"),
            Some(TrayCommand::ToggleRecognition)
        );
        assert!(matches!(
            parse_tray_menu_command("gs-pie"),
            Some(TrayCommand::ShowPieMenu(_))
        ));
        assert_eq!(
            parse_tray_menu_command("gs-recover"),
            Some(TrayCommand::RecoverInput)
        );
        assert_eq!(parse_tray_menu_command("gs-quit"), Some(TrayCommand::Quit));
        assert_eq!(parse_tray_menu_command("unknown"), None);

        let base = Instant::now();
        let mut last = None;
        assert!(should_emit_tray_open(&mut last, base));
        assert!(!should_emit_tray_open(
            &mut last,
            base + Duration::from_millis(120)
        ));
        assert!(should_emit_tray_open(
            &mut last,
            base + Duration::from_millis(400)
        ));
    }
}
