//! GPUI desktop entry point and background hook/tray orchestrator for GestureSign RS V2.

#![forbid(unsafe_code)]
#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod pages;
mod pie_popup;
mod shell;
mod state;
mod theme;
mod tray;
mod wakeup;
mod widgets;

use gpui::{
    App, Bounds, Entity, Focusable, QuitMode, TitlebarOptions, WindowBounds, WindowHandle, WindowOptions,
    prelude::*, px, size,
};
use gs_core::TipTapContact;
use gs_daemon::{CaptureMode, service::MousePreview};
use gs_win32::{
    IpcCommand, RawInputEvent, SingleInstance, Win32Actuator, acquire_single_instance,
    ensure_process_dpi_aware, forward_to_running_instance, hide_trail_overlay,
    monitor_metrics_at, monotonic_ms, replay_mouse_click, reset_mouse_hook_state, scale_logical_px,
    start_input_hooks_notified, start_ipc_server, stop_input_hooks, update_trail_overlay,
    window_context_at_point,
};
use shell::GestureSignShell;
use state::UiState;
use gs_win32::pie::PieTarget;
use std::sync::Arc;
use std::time::Duration;
use tray::{SystemTrayHandle, TrayCommand};
use wakeup::EventSignal;

#[derive(Default)]
struct WindowState {
    main_window: Option<WindowHandle<GestureSignShell>>,
    opening: bool,
    opening_pie: bool,
}

impl gpui::Global for WindowState {}

fn now_ms() -> i64 {
    monotonic_ms()
}

fn teardown_runtime(cx: &mut App) {
    hide_trail_overlay();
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
    let display_opt = cx
        .primary_display()
        .or_else(|| cx.displays().into_iter().next());
    let bounds = if let Some(disp) = display_opt {
        let vis = disp.visible_bounds();
        let w = px((f32::from(vis.size.width) * 0.90).clamp(720.0, 1340.0));
        let h = px((f32::from(vis.size.height) * 0.88).clamp(520.0, 860.0));
        Bounds::centered(Some(disp.id()), size(w, h), cx)
    } else {
        Bounds::centered(None, size(px(1280.0), px(800.0)), cx)
    };
    let opening = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("GestureSign RS 2.0 — 鼠标手势控制".into()),
                ..Default::default()
            }),
            focus: true,
            window_min_size: Some(size(px(720.0), px(520.0))),
            app_id: Some("gesturesign-rs".to_owned()),
            ..Default::default()
        },
        move |window, cx| {
            entity_for_open.read(cx).focus_handle(cx).focus(window, cx);
            entity_for_open
        },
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

fn parse_trail_argb(hex_str: &str) -> u32 {
    let clean = hex_str.trim().trim_start_matches('#');
    if clean.len() == 8
        && let Ok(rgba) = u32::from_str_radix(clean, 16)
    {
        let r = (rgba >> 24) & 0xff;
        let g = (rgba >> 16) & 0xff;
        let b = (rgba >> 8) & 0xff;
        let a = rgba & 0xff;
        return (a << 24) | (r << 16) | (g << 8) | b;
    }
    0xDD00_BFFF
}

fn render_mouse_trail_hud(state: &mut UiState, tail: gs_core::Point2) {
    if !state.config.show_mouse_trail && !state.config.show_gesture_action_hint {
        hide_trail_overlay();
        return;
    }
    let daemon = &mut state.daemon;
    let Some(pts) = daemon.capture.strokes.first_mut() else {
        hide_trail_overlay();
        return;
    };
    // Include the unsampled tip for this frame only. Keep it out of the final gesture.
    let temporary_tip = pts.last().copied() != Some(tail);
    if temporary_tip {
        pts.push(tail);
    }
    let label = if state.config.show_gesture_action_hint {
        let preview = state.mouse_preview.get_or_insert_with(|| {
            let fallback = gs_core::WindowContext::default();
            let win = state.active_mouse_window.as_ref().unwrap_or(&fallback);
            MousePreview::new(&daemon.apps, win)
        });
        preview
            .recognize(
                &mut daemon.gestures,
                std::slice::from_ref(pts),
                &daemon.config,
                daemon.capture.mode,
            )
            .map(|(g, act)| match act {
                Some(a) => format!("{g}    {a}"),
                None => g,
            })
    } else {
        None
    };
    if state.config.show_mouse_trail || label.is_some() {
        let argb = if state.config.show_mouse_trail {
            parse_trail_argb(&state.config.visual_feedback_color)
        } else {
            0
        };
        update_trail_overlay(pts, argb, state.config.visual_feedback_width, label.as_deref());
    } else {
        hide_trail_overlay();
    }
    if temporary_tip {
        pts.pop();
    }
}

fn has_valid_mouse_span(
    strokes: &[Vec<gs_core::Point2>],
    dpi_scale_pct: u16,
    drag_threshold_px: i32,
) -> bool {
    let Some(s) = strokes.first() else {
        return false;
    };
    if s.len() < 2 {
        return false;
    }
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (i32::MAX, i32::MIN, i32::MAX, i32::MIN);
    for p in s {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    let dx = i64::from(max_x - min_x);
    let dy = i64::from(max_y - min_y);
    let min_span = i64::from(scale_logical_px(drag_threshold_px.clamp(3, 40), dpi_scale_pct));
    dx * dx + dy * dy >= min_span * min_span
}

#[cfg(all(test, not(windows)))]
#[test]
fn preview_tip_is_never_committed_to_the_mouse_capture() {
    use gs_core::{MouseButton, Point2};

    let mut state = UiState::load();
    state.config.show_mouse_trail = false;
    state.config.show_gesture_action_hint = true;
    let start = Point2::new(0, 0);
    let sample = Point2::new(100, 0);
    let capture = &mut state.daemon.capture;
    capture.min_point_distance = 8;
    assert!(capture.begin_mouse(MouseButton::Right, start, 0));
    assert!(capture.push_mouse_point(sample, 10));
    render_mouse_trail_hud(&mut state, sample);
    render_mouse_trail_hud(&mut state, Point2::new(101, 0));
    state.daemon.capture.mode = CaptureMode::UserDisabled;
    render_mouse_trail_hud(&mut state, Point2::new(102, 0));
    assert_eq!(
        state.daemon.capture.finish_mouse(MouseButton::Right),
        Some(vec![vec![start, sample]])
    );
}

fn flush_moved_batch(
    move_buf: &mut Vec<(gs_core::Point2, i64)>,
    shell_entity: &Entity<GestureSignShell>,
    last_hud_ms: &mut i64,
    next: Option<&RawInputEvent>,
    cx: &mut App,
) {
    let Some(&(tail, tail_ts)) = move_buf.last() else {
        return;
    };
    shell_entity.update(cx, |shell, _| {
        for (pt, ts) in move_buf.drain(..) {
            shell.state.daemon.capture.push_mouse_point(pt, ts);
        }
        // Keep every sample for recognition. Skip the preview if the next
        // queued event immediately hides the overlay.
        if matches!(
            next,
            Some(
                RawInputEvent::MouseUp { .. }
                    | RawInputEvent::MouseCancel
                    | RawInputEvent::MouseRockerBack { .. }
                    | RawInputEvent::MouseWheelStep { .. }
            )
        ) {
            return;
        }
        if *last_hud_ms < 0
            || tail_ts - *last_hud_ms >= monitor_metrics_at(tail.x, tail.y).hud_interval_ms
        {
            *last_hud_ms = tail_ts;
            render_mouse_trail_hud(&mut shell.state, tail);
        }
    });
}

fn handle_raw_input_batch(
    hook_rx: &std::sync::mpsc::Receiver<RawInputEvent>,
    move_buf: &mut Vec<(gs_core::Point2, i64)>,
    shell_entity: &Entity<GestureSignShell>,
    actuator: &Win32Actuator,
    last_hud_ms: &mut i64,
    cx: &mut App,
) {
    while let Ok(ev) = hook_rx.try_recv() {
        let ts = now_ms();
        match ev {
            RawInputEvent::MouseMove { point } => {
                move_buf.push((point, ts));
            }
            other => {
                flush_moved_batch(move_buf, shell_entity, last_hud_ms, Some(&other), cx);
                handle_raw_input_single(other, shell_entity, actuator, last_hud_ms, ts, cx);
            }
        }
    }
    flush_moved_batch(move_buf, shell_entity, last_hud_ms, None, cx);
}

fn handle_raw_input_single(
    ev: RawInputEvent,
    shell_entity: &Entity<GestureSignShell>,
    actuator: &Win32Actuator,
    last_hud_ms: &mut i64,
    ts: i64,
    cx: &mut App,
) {
    shell_entity.update(cx, |shell, cx| {
        let mut dirty = false;
        match ev {
            RawInputEvent::MouseDown { button, point } => {
                if button == shell.state.config.mouse_gesture_button {
                    // The hook emits down and the first drag sample in the same batch.
                    // Allow the first segment to paint even if the pointer then stops.
                    *last_hud_ms = -1;
                    let dpi_pct = monitor_metrics_at(point.x, point.y).dpi_scale_pct;
                    shell.state.mouse_preview = None;
                    shell.state.active_mouse_window = Some(window_context_at_point(point.x, point.y));
                    shell
                        .state
                        .daemon
                        .capture
                        .begin_mouse_with_dpi(button, point, ts, dpi_pct);
                    hide_trail_overlay();
                }
            }
            RawInputEvent::MouseMove { point } => {
                shell.state.daemon.capture.push_mouse_point(point, ts);
                let hud_interval = monitor_metrics_at(point.x, point.y).hud_interval_ms;
                if *last_hud_ms < 0 || ts - *last_hud_ms >= hud_interval {
                    *last_hud_ms = ts;
                    render_mouse_trail_hud(&mut shell.state, point);
                }
            }
            RawInputEvent::MouseUp { button, point } => {
                hide_trail_overlay();
                shell.state.mouse_preview = None;
                let win_opt = shell.state.active_mouse_window.take();
                let dpi_pct = shell.state.daemon.capture.dpi_scale_pct;
                let drag_thresh = shell.state.config.mouse_drag_threshold;
                if let Some(strokes) = shell.state.daemon.capture.finish_mouse(button) {
                    if has_valid_mouse_span(&strokes, dpi_pct, drag_thresh) {
                        let win =
                            win_opt.unwrap_or_else(|| window_context_at_point(point.x, point.y));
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
                    } else {
                        let click_pt = strokes
                            .first()
                            .and_then(|s| s.first())
                            .copied()
                            .unwrap_or(point);
                        replay_mouse_click(button, click_pt);
                    }
                }
            }
            RawInputEvent::MouseRockerBack { point } => {
                hide_trail_overlay();
                shell.state.cancel_mouse_capture();
                let win = shell
                    .state
                    .active_mouse_window
                    .take()
                    .unwrap_or_else(|| window_context_at_point(point.x, point.y));
                if shell
                    .state
                    .daemon
                    .execute_mouse_rocker_back(&win, point, ts.max(0) as u64, actuator)
                    .is_some()
                {
                    dirty = true;
                }
            }
            RawInputEvent::MouseWheelStep { up, point } => {
                hide_trail_overlay();
                shell.state.cancel_mouse_capture();
                let win = shell
                    .state
                    .active_mouse_window
                    .clone()
                    .unwrap_or_else(|| window_context_at_point(point.x, point.y));
                if shell
                    .state
                    .daemon
                    .execute_mouse_wheel_step(up, &win, point, ts.max(0) as u64, actuator)
                    .is_some()
                {
                    dirty = true;
                }
            }
            RawInputEvent::MouseCancel => {
                hide_trail_overlay();
                shell.state.active_mouse_window = None;
                shell.state.cancel_mouse_capture();
            }
            RawInputEvent::GlobalHotkey { .. } => {
                pie_popup::show(shell, PieTarget::capture(), true, cx);
            }
            RawInputEvent::HotkeyFailed(message) => {
                shell.state.status_banner = Some(message);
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
    if matches!(cmd, IpcCommand::OpenSettings) {
        open_or_activate_main_window(cx, shell_entity);
        return false;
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
                pie_popup::show(shell, PieTarget::capture(), false, cx);
            }
            IpcCommand::RecoverInput => {
                reset_mouse_hook_state();
                hide_trail_overlay();
                shell.state.cancel_mouse_capture();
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
        TrayCommand::ShowPieMenu(target) => {
            shell_entity.update(cx, |shell, cx| {
                pie_popup::show(shell, target, false, cx);
            });
            false
        }
        TrayCommand::RecoverInput => {
            reset_mouse_hook_state();
            hide_trail_overlay();
            shell_entity.update(cx, |shell, cx| {
                shell.state.cancel_mouse_capture();
                shell.state.daemon.tiptap.reset();
                shell.state.status_banner = Some("已重置输入捕获状态".into());
                cx.notify();
            });
            false
        }
    }
}

fn main() {
    let _single_instance_guard = match acquire_single_instance() {
        SingleInstance::Primary(guard) => guard,
        SingleInstance::AlreadyRunning => {
            // Hand off activation to the running instance. Exit before creating hooks, the IPC
            // pipe server, or a tray icon.
            let _ = forward_to_running_instance(&IpcCommand::OpenSettings, Duration::from_secs(5));
            return;
        }
    };

    ensure_process_dpi_aware();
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
            let mut last_hud_ms = 0_i64;
            let mut move_buf = Vec::with_capacity(32);
            loop {
                // True event-driven wakeup: 0.00% idle CPU & 0 background timer wakeups.
                signal.notified().await;

                let mut should_quit = false;
                cx.update(|cx| {
                    handle_raw_input_batch(
                        &hook_rx,
                        &mut move_buf,
                        &loop_shell,
                        &actuator,
                        &mut last_hud_ms,
                        cx,
                    );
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
