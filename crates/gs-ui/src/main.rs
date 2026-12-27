//! GPUI desktop entry point and background hook/tray orchestrator for GestureSign RS V2.

#![forbid(unsafe_code)]
#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod pages;
mod shell;
mod state;
mod theme;
mod tray;
mod wakeup;
mod widgets;

use gpui::{
    App, Bounds, Entity, QuitMode, TitlebarOptions, WindowBounds, WindowHandle, WindowOptions,
    prelude::*, px, size,
};
use gs_core::TipTapContact;
use gs_daemon::CaptureMode;
use gs_win32::{
    IpcCommand, RawInputEvent, Win32Actuator, start_input_hooks_notified, start_ipc_server,
    stop_input_hooks, window_context_at_point,
};
use shell::GestureSignShell;
use state::{NavTab, UiState};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tray::{SystemTrayHandle, TrayCommand};
use wakeup::EventSignal;

#[derive(Default)]
struct WindowState {
    main_window: Option<WindowHandle<GestureSignShell>>,
    opening: bool,
}

impl gpui::Global for WindowState {}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn teardown_runtime(cx: &mut App) {
    stop_input_hooks();
    if let Some(tray) = cx.try_global::<SystemTrayHandle>() {
        tray.shutdown();
    }
}

fn shutdown_and_quit(cx: &mut App) {
    teardown_runtime(cx);
    for win in cx.windows() {
        let _ = win.update(cx, |_, window, _| {
            window.remove_window();
        });
    }
    cx.quit();
}

fn open_or_activate_main_window(cx: &mut App, shell_entity: &Entity<GestureSignShell>) {
    let existing = cx
        .try_global::<WindowState>()
        .and_then(|st| st.main_window)
        .filter(|h| cx.windows().contains(&(*h).into()));
    if let Some(handle) = existing {
        cx.activate(true);
        let _ = handle.update(cx, |_, window, _| {
            window.activate_window();
        });
        return;
    }

    if cx.try_global::<WindowState>().is_some_and(|st| st.opening) {
        return;
    }
    if cx.try_global::<WindowState>().is_some() {
        cx.global_mut::<WindowState>().opening = true;
    }

    let entity_for_open = shell_entity.clone();
    let bounds = Bounds::centered(None, size(px(1260.0), px(820.0)), cx);
    let opening = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("GestureSign RS 2.0 — 鼠标手势控制".into()),
                ..Default::default()
            }),
            focus: true,
            app_id: Some("gesturesign-rs".to_owned()),
            ..Default::default()
        },
        move |_, _| entity_for_open,
    );

    cx.spawn(async move |cx| {
        if let Ok(handle) = opening.await {
            cx.update(|cx| {
                if cx.try_global::<WindowState>().is_some() {
                    let st = cx.global_mut::<WindowState>();
                    st.main_window = Some(handle);
                    st.opening = false;
                }
                cx.activate(true);
                let _ = handle.update(cx, |_, window, _| {
                    window.activate_window();
                });
            });
        } else {
            cx.update(|cx| {
                if cx.try_global::<WindowState>().is_some() {
                    cx.global_mut::<WindowState>().opening = false;
                }
            });
        }
    })
    .detach();
}

fn sync_tray_recognition_check(cx: &App, enabled: bool) {
    if let Some(tray) = cx.try_global::<SystemTrayHandle>() {
        tray.set_recognition_enabled(enabled);
    }
}

fn handle_raw_input(
    ev: RawInputEvent,
    shell_entity: &Entity<GestureSignShell>,
    actuator: &Win32Actuator,
    cx: &mut App,
) {
    shell_entity.update(cx, |shell, cx| {
        let mut dirty = false;
        let ts = now_ms();
        match ev {
            RawInputEvent::MouseDown { button, point } => {
                if button == shell.state.config.mouse_gesture_button {
                    shell.state.daemon.capture.begin_mouse(button, point, ts);
                }
            }
            RawInputEvent::MouseMove { point } => {
                shell.state.daemon.capture.push_mouse_point(point, ts);
            }
            RawInputEvent::MouseUp { button, point } => {
                if let Some(strokes) = shell.state.daemon.capture.finish_mouse(button)
                    && strokes.first().is_some_and(|s| s.len() >= 2)
                {
                    let win = window_context_at_point(point.x, point.y);
                    let outcome = shell.state.daemon.process_completed_strokes(
                        &strokes,
                        &win,
                        None,
                        ts.max(0) as u64,
                        actuator,
                    );
                    if outcome.gesture_name.is_some() {
                        dirty = true;
                    }
                }
            }
            RawInputEvent::GlobalHotkey { .. } => {
                shell.state.show_pie_overlay = !shell.state.show_pie_overlay;
                dirty = true;
            }
            RawInputEvent::PointerContacts {
                contacts,
                timestamp_ms,
                ..
            } => {
                if shell.state.config.tip_tap_enabled && !contacts.is_empty() {
                    const ZERO: TipTapContact = TipTapContact {
                        id: 0,
                        x: 0.0,
                        y: 0.0,
                    };
                    let mut buf = [ZERO; 8];
                    let mut len = 0_usize;
                    for c in contacts.iter().filter(|c| c.3).take(8) {
                        buf[len] = TipTapContact {
                            id: c.0,
                            x: f64::from(c.1) / 1000.0,
                            y: f64::from(c.2) / 1000.0,
                        };
                        len += 1;
                    }
                    let res = shell
                        .state
                        .daemon
                        .tiptap
                        .update(&buf[..len], timestamp_ms, None);
                    if res.recognized.is_some() {
                        dirty = true;
                    }
                }
            }
        }
        if dirty {
            cx.notify();
        }
    });
}

fn handle_ipc_command(
    cmd: IpcCommand,
    shell_entity: &Entity<GestureSignShell>,
    cx: &mut App,
) -> bool {
    if matches!(cmd, IpcCommand::Exit) {
        return true;
    }
    let updated_rec = shell_entity.update(cx, |shell, cx| {
        match cmd {
            IpcCommand::LoadConfiguration
            | IpcCommand::LoadGestures
            | IpcCommand::LoadApplications => {
                shell.state.reload_from_disk();
            }
            IpcCommand::EnableRecognition => {
                shell.state.config.recognition_enabled = true;
                shell.state.daemon.capture.mode = CaptureMode::Normal;
            }
            IpcCommand::DisableRecognition => {
                shell.state.config.recognition_enabled = false;
                shell.state.daemon.capture.mode = CaptureMode::UserDisabled;
            }
            IpcCommand::ShowPieMenu => {
                shell.state.show_pie_overlay = true;
                shell.state.active_tab = NavTab::QuickActions;
            }
            IpcCommand::RecoverInput => {
                shell.state.daemon.capture.cancel();
                shell.state.daemon.tiptap.reset();
            }
            IpcCommand::Exit => {}
            _ => {}
        }
        cx.notify();
        shell.state.config.recognition_enabled
    });
    sync_tray_recognition_check(cx, updated_rec);
    false
}

fn handle_tray_command(
    tcmd: TrayCommand,
    shell_entity: &Entity<GestureSignShell>,
    cx: &mut App,
) -> bool {
    match tcmd {
        TrayCommand::Quit => true,
        TrayCommand::OpenSettings => {
            open_or_activate_main_window(cx, shell_entity);
            false
        }
        TrayCommand::ToggleRecognition => {
            let enabled = shell_entity.update(cx, |shell, cx| {
                shell.state.config.recognition_enabled = !shell.state.config.recognition_enabled;
                shell.state.daemon.capture.mode = if shell.state.config.recognition_enabled {
                    CaptureMode::Normal
                } else {
                    CaptureMode::UserDisabled
                };
                shell.state.sync_config();
                cx.notify();
                shell.state.config.recognition_enabled
            });
            sync_tray_recognition_check(cx, enabled);
            false
        }
        TrayCommand::ShowPieMenu => {
            shell_entity.update(cx, |shell, cx| {
                shell.state.show_pie_overlay = true;
                shell.state.active_tab = NavTab::QuickActions;
                cx.notify();
            });
            open_or_activate_main_window(cx, shell_entity);
            false
        }
        TrayCommand::RecoverInput => {
            shell_entity.update(cx, |shell, cx| {
                shell.state.daemon.capture.cancel();
                shell.state.daemon.tiptap.reset();
                shell.state.status_banner = Some("已重置输入捕获状态".into());
                cx.notify();
            });
            false
        }
    }
}

fn main() {
    let state = UiState::load();
    let rec_enabled = state.config.recognition_enabled;

    let signal = EventSignal::new();

    let (hook_tx, hook_rx) = std::sync::mpsc::channel::<RawInputEvent>();
    let sig_hook = Arc::clone(&signal);
    let _ = start_input_hooks_notified(hook_tx, move || {
        sig_hook.notify();
    });

    let (ipc_tx, ipc_rx) = std::sync::mpsc::channel::<IpcCommand>();
    let sig_ipc = Arc::clone(&signal);
    let _ = start_ipc_server(move |cmd| {
        if ipc_tx.send(cmd).is_ok() {
            sig_ipc.notify();
        }
    });

    let app = gpui_platform::application().with_quit_mode(QuitMode::Explicit);

    app.run(move |cx: &mut App| {
        let sig_tray = Arc::clone(&signal);
        let (tray_handle, tray_rx) = SystemTrayHandle::create_notified(rec_enabled, move || {
            sig_tray.notify();
        });
        cx.set_global(tray_handle);
        cx.set_global(WindowState::default());

        let shell_entity = cx.new(|cx| GestureSignShell::new(state, cx));
        open_or_activate_main_window(cx, &shell_entity);

        cx.on_app_quit(|cx| {
            teardown_runtime(cx);
            async {}
        })
        .detach();

        let loop_shell = shell_entity.clone();
        cx.spawn(async move |cx| {
            let actuator = Win32Actuator;
            loop {
                // True event-driven wakeup: 0.00% idle CPU & 0 background timer wakeups.
                signal.notified().await;

                let mut should_quit = false;
                cx.update(|cx| {
                    while let Ok(ev) = hook_rx.try_recv() {
                        handle_raw_input(ev, &loop_shell, &actuator, cx);
                    }
                    while let Ok(cmd) = ipc_rx.try_recv() {
                        if handle_ipc_command(cmd, &loop_shell, cx) {
                            should_quit = true;
                        }
                    }
                    while let Ok(tcmd) = tray_rx.try_recv() {
                        if handle_tray_command(tcmd, &loop_shell, cx) {
                            should_quit = true;
                        }
                    }
                    if should_quit {
                        shutdown_and_quit(cx);
                    }
                });

                if should_quit {
                    break;
                }
            }
        })
        .detach();
    });
}
