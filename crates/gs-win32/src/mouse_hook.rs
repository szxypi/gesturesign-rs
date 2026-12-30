//! Low-level mouse gesture capture state machine:
//! - Click replay vs drag suppression (`< drag_threshold_px` replays synthetic click)
//! - High-resolution mouse wheel detent accumulator (`±120` per step)
//! - Rocker combos (`Hold Trigger + Left Click` -> Back)
//! - Hold-still passthrough (handing native press back to the target app after a delay)
//! - Target-gated mouse wheel combos
//! - 4px move jitter coalescing for 1000Hz–8000Hz gaming mice
//! - Watchdog & physical-button auto-recovery across UAC / UIPI / elevated windows

use gs_core::{MouseButton, Point2};

/// Runtime parameters governing low-level mouse gesture interception.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseHookConfig {
    /// Master enable switch (pass all events through when `false`).
    pub enabled: bool,
    /// Mouse button that initiates gesture drawing (default: Right).
    pub trigger_button: MouseButton,
    /// Minimum logical drag distance before suppressing click replay and starting gesture capture.
    pub drag_threshold_px: i32,
    /// Enable hold-trigger + Left click rocker back gesture.
    pub rocker_enabled: bool,
    /// Enable hold-trigger + mouse wheel step gesture.
    pub wheel_enabled: bool,
    /// Hold-still delay (ms) before dragging hands the native press back to the app (`0` disables).
    pub hold_passthrough_ms: i64,
    /// Watchdog timeout (ms) after which stale capture auto-resets.
    pub watchdog_ms: i64,
}

impl Default for MouseHookConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            trigger_button: MouseButton::Right,
            drag_threshold_px: 8,
            rocker_enabled: true,
            wheel_enabled: true,
            hold_passthrough_ms: 600,
            watchdog_ms: 8000,
        }
    }
}

/// Low-level mouse input event normalized for [`MouseHookMachine`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookInput {
    /// Configured gesture trigger button went down.
    TriggerDown {
        /// Screen pointer location.
        point: Point2,
        /// Timestamp in milliseconds.
        now_ms: i64,
        /// True when any modifier (`Ctrl`/`Alt`/`Shift`/`Win`) or another mouse button is already held.
        chord_active: bool,
        /// Active monitor DPI scaling percentage (`100` = 96 DPI, `200` = 192 DPI).
        dpi_scale_pct: u16,
        /// True for RDP/remote-control injected mouse sessions (`LLMHF_INJECTED` or `SM_REMOTESESSION`),
        /// where OS `GetAsyncKeyState` hardware polling does not track virtual button holds.
        injected_source: bool,
        /// True when the cursor starts on the Windows Desktop (`Progman`/`WorkerW`), applying a higher
        /// right-click jitter floor so rapid desktop/icon right-clicks stay crisp and reliable.
        desktop_surface: bool,
        /// True when this press is allowed to trigger hold-trigger + wheel gestures on the target window.
        wheel_allowed: bool,
    },
    /// Pointer moved.
    Move {
        /// Screen pointer location.
        point: Point2,
        /// Timestamp in milliseconds.
        now_ms: i64,
        /// Whether OS physical trigger button state still reports pressed (false if UP missed via UIPI).
        trigger_physically_down: bool,
    },
    /// Configured gesture trigger button went up.
    TriggerUp {
        /// Screen pointer location.
        point: Point2,
    },
    /// Left button went down (for rocker detection).
    LeftDown {
        /// Screen pointer location.
        point: Point2,
        /// Timestamp in milliseconds.
        now_ms: i64,
        /// Whether trigger button still reports physically down.
        trigger_physically_down: bool,
    },
    /// Left button went up.
    LeftUp(Point2),
    /// Mouse wheel scrolled (`delta > 0` = up/away from user; `±120` = 1 standard notch).
    Wheel {
        /// Raw wheel delta (high-res wheels may emit `15..60` per event).
        delta: i32,
        /// Screen pointer location.
        point: Point2,
        /// Timestamp in milliseconds.
        now_ms: i64,
        /// Whether trigger button still reports physically down.
        trigger_physically_down: bool,
    },
}

/// Deterministic action emitted by [`MouseHookMachine::handle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookDecision {
    /// Pass event untouched to OS (`CallNextHookEx`).
    PassThrough,
    /// Swallow event (`return LRESULT(1)`) without emitting daemon events yet.
    SuppressOnly,
    /// Pass the current event through and cancel the stale capture, including the daemon HUD.
    ResetAndCancel,
    /// Drag threshold exceeded: emit `MouseDown(start)` + `MouseMove(current)` and pass `Move` through.
    StartDrag {
        /// Initial press coordinate.
        start: Point2,
        /// Current coordinate.
        current: Point2,
    },
    /// Active drag move (`>= 4px` from last emitted sample): emit `MouseMove(current)`.
    DragMove {
        /// Current coordinate.
        current: Point2,
    },
    /// User released trigger button before exceeding threshold: swallow raw UP & replay synthetic DOWN+UP.
    ReplayClickAndSuppress {
        /// Button to replay.
        button: MouseButton,
        /// Click coordinate.
        point: Point2,
    },
    /// Emit one synthetic DOWN without UP or cursor warp, pass the current Move through, and let the real UP reach the app.
    ReleaseHeldPress {
        /// Button to press synthetically.
        button: MouseButton,
    },
    /// Gesture drag finished: emit `MouseUp(button, point)` and swallow raw UP (suppress context menu).
    FinishDragAndSuppress {
        /// Button that finished.
        button: MouseButton,
        /// Release coordinate.
        point: Point2,
    },
    /// Triggered rocker back (`Hold Right + Left click`): swallow click and emit `RockerBack`.
    TriggerRockerBackAndSuppress {
        /// Cursor coordinate.
        point: Point2,
    },
    /// Triggered wheel step (`Hold Right + Wheel`): swallow wheel and emit `WheelStep`.
    TriggerWheelStepAndSuppress {
        /// `true` for wheel up, `false` for wheel down.
        up: bool,
        /// Cursor coordinate.
        point: Point2,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    Idle,
    PendingDown {
        start: Point2,
        started_ms: i64,
        threshold_px: i64,
    },
    Dragging {
        started_ms: i64,
        last_emitted: Point2,
    },
    ComboConsumed {
        started_ms: i64,
    },
    HeldPassThrough {
        started_ms: i64,
    },
}

const WHEEL_DETENT: i32 = 120;
const MOVE_COALESCE_LOGICAL_PX: i32 = 4; // >= 4 DIP filters 1kHz–8kHz sensor micro-jitter
const CLICK_JITTER_FLOOR_LOGICAL_PX: i32 = 14;
const UIPI_GRACE_MS: i64 = 40;

impl MouseHookConfig {
    #[cfg(any(windows, test))]
    pub(crate) fn for_press(mut self, smart_passthrough: bool, executable: &str) -> Self {
        if smart_passthrough
            && self.trigger_button == MouseButton::Right
            && self.drag_threshold_px == Self::default().drag_threshold_px
            && crate::window::is_daily_app(executable)
        {
            self.drag_threshold_px = CLICK_JITTER_FLOOR_LOGICAL_PX;
        }
        self
    }
}

#[inline]
const fn scaled_px(logical_px: i32, dpi_scale_pct: u16) -> i64 {
    let pct = if dpi_scale_pct < 100 {
        100
    } else if dpi_scale_pct > 400 {
        400
    } else {
        dpi_scale_pct
    };
    (((logical_px as i64) * (pct as i64)) + 50) / 100
}

/// Finite-state machine separating normal right-clicks (`< threshold`) from mouse gestures (`>= threshold`).
#[derive(Debug, Clone, Default)]
pub struct MouseHookMachine {
    phase: Phase,
    rocker_left_swallow_up: bool,
    wheel_accum: i32,
    active_dpi_pct: u16,
    active_injected_source: bool,
    active_wheel_allowed: bool,
    polled_trigger_down: bool,
}

impl MouseHookMachine {
    /// Creates an idle [`MouseHookMachine`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            phase: Phase::Idle,
            rocker_left_swallow_up: false,
            wheel_accum: 0,
            active_dpi_pct: 100,
            active_injected_source: false,
            active_wheel_allowed: false,
            polled_trigger_down: false,
        }
    }

    /// Resets any in-flight capture/rocker/wheel state cleanly back to [`Phase::Idle`].
    pub fn reset(&mut self) {
        self.rocker_left_swallow_up = false;
        self.end_capture();
    }

    fn end_capture(&mut self) {
        self.phase = Phase::Idle;
        self.wheel_accum = 0;
        self.active_dpi_pct = 100;
        self.active_injected_source = false;
        self.active_wheel_allowed = false;
        self.polled_trigger_down = false;
    }

    /// Returns `true` when trigger button is currently held in a gesture/pending phase.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn needs_left_events(&self) -> bool {
        self.is_active() || self.rocker_left_swallow_up
    }

    pub(crate) fn needs_button_poll(&self, now_ms: i64) -> bool {
        let started_ms = match self.phase {
            Phase::Idle => return false,
            Phase::PendingDown { started_ms, .. }
            | Phase::Dragging { started_ms, .. }
            | Phase::ComboConsumed { started_ms }
            | Phase::HeldPassThrough { started_ms } => started_ms,
        };
        !self.active_injected_source && now_ms.saturating_sub(started_ms) > UIPI_GRACE_MS
    }

    fn is_stale_or_released(
        &self,
        started_ms: i64,
        now_ms: i64,
        trigger_physically_down: bool,
        cfg: MouseHookConfig,
    ) -> bool {
        now_ms.saturating_sub(started_ms) > cfg.watchdog_ms
            || (!trigger_physically_down && self.needs_button_poll(now_ms))
    }

    /// Advances state machine for `ev` under `cfg` and `target_ignored`.
    pub fn handle(
        &mut self,
        ev: HookInput,
        cfg: MouseHookConfig,
        target_ignored: bool,
    ) -> HookDecision {
        if !cfg.enabled || cfg.trigger_button == MouseButton::None {
            let was_active = self.is_active();
            self.reset();
            return if was_active {
                HookDecision::ResetAndCancel
            } else {
                HookDecision::PassThrough
            };
        }

        // A new left press supersedes any missed release from an earlier rocker.
        if matches!(ev, HookInput::LeftDown { .. }) {
            self.rocker_left_swallow_up = false;
        }
        // A swallowed DOWN may never appear in GetAsyncKeyState. During motion only
        // a sampled down-to-up transition can substitute for a missing hook UP.
        // The grace period supplies a synthetic true, so exclude it from this check.
        if let HookInput::Move { now_ms, trigger_physically_down: true, .. } = ev
            && self.needs_button_poll(now_ms)
        {
            self.polled_trigger_down = true;
        }
        match ev {
            HookInput::TriggerDown {
                point,
                now_ms,
                chord_active,
                dpi_scale_pct,
                injected_source,
                desktop_surface,
                wheel_allowed,
            } => {
                // A second DOWN means the previous UP was missed. Pass the entire new
                // click through so its UP cannot complete the abandoned gesture.
                if self.is_active() {
                    self.reset();
                    return HookDecision::ResetAndCancel;
                }
                if target_ignored || chord_active {
                    return HookDecision::PassThrough;
                }
                self.wheel_accum = 0;
                self.active_dpi_pct = dpi_scale_pct.clamp(100, 400);
                self.active_injected_source = injected_source;
                self.active_wheel_allowed = wheel_allowed;
                // Only the press has a window probe. Keep its threshold and DPI for the whole click.
                let mut threshold = cfg.drag_threshold_px.clamp(3, 40);
                if desktop_surface {
                    threshold = threshold.max(CLICK_JITTER_FLOOR_LOGICAL_PX);
                }
                self.phase = Phase::PendingDown {
                    start: point,
                    started_ms: now_ms,
                    threshold_px: scaled_px(threshold, self.active_dpi_pct),
                };
                HookDecision::SuppressOnly
            }
            HookInput::Move {
                point,
                now_ms,
                trigger_physically_down,
            } => match self.phase {
                Phase::PendingDown {
                    start,
                    started_ms,
                    threshold_px,
                } => {
                    let dx = i64::from(point.x - start.x);
                    let dy = i64::from(point.y - start.y);
                    // A negative key poll during jitter cannot replace the matching UP.
                    // Keep the pending click until that event or the watchdog timeout.
                    if dx * dx + dy * dy < threshold_px * threshold_px
                        && now_ms.saturating_sub(started_ms) <= cfg.watchdog_ms
                    {
                        return HookDecision::PassThrough;
                    }
                    if self.is_stale_or_released(
                        started_ms, now_ms, trigger_physically_down || !self.polled_trigger_down, cfg,
                    ) {
                        self.reset();
                        return HookDecision::ResetAndCancel;
                    }
                    if cfg.hold_passthrough_ms > 0
                        && now_ms.saturating_sub(started_ms) >= cfg.hold_passthrough_ms
                    {
                        self.phase = Phase::HeldPassThrough { started_ms };
                        return HookDecision::ReleaseHeldPress {
                            button: cfg.trigger_button,
                        };
                    }
                    self.phase = Phase::Dragging {
                        started_ms,
                        last_emitted: point,
                    };
                    HookDecision::StartDrag {
                        start,
                        current: point,
                    }
                }
                Phase::Dragging {
                    started_ms,
                    last_emitted,
                } => {
                    if self.is_stale_or_released(
                        started_ms, now_ms, trigger_physically_down || !self.polled_trigger_down, cfg,
                    ) {
                        self.reset();
                        return HookDecision::ResetAndCancel;
                    }
                    let dx = i64::from(point.x - last_emitted.x);
                    let dy = i64::from(point.y - last_emitted.y);
                    let min_move = scaled_px(MOVE_COALESCE_LOGICAL_PX, self.active_dpi_pct);
                    if dx * dx + dy * dy >= min_move * min_move {
                        self.phase = Phase::Dragging {
                            started_ms,
                            last_emitted: point,
                        };
                        HookDecision::DragMove { current: point }
                    } else {
                        HookDecision::PassThrough
                    }
                }
                Phase::ComboConsumed { started_ms } => {
                    if self.is_stale_or_released(started_ms, now_ms, trigger_physically_down, cfg) {
                        self.reset();
                        HookDecision::ResetAndCancel
                    } else {
                        HookDecision::PassThrough
                    }
                }
                Phase::HeldPassThrough { started_ms } => {
                    if self.is_stale_or_released(
                        started_ms,
                        now_ms,
                        trigger_physically_down || !self.polled_trigger_down,
                        cfg,
                    ) {
                        self.reset();
                        HookDecision::ResetAndCancel
                    } else {
                        HookDecision::PassThrough
                    }
                }
                Phase::Idle => HookDecision::PassThrough,
            },
            HookInput::TriggerUp { point } => {
                let phase = self.phase;
                // A rocker can release the trigger before the swallowed left button.
                self.end_capture();
                match phase {
                    Phase::Idle | Phase::HeldPassThrough { .. } => HookDecision::PassThrough,
                    Phase::PendingDown { start, .. } => HookDecision::ReplayClickAndSuppress {
                        button: cfg.trigger_button,
                        point: start,
                    },
                    Phase::Dragging { .. } => HookDecision::FinishDragAndSuppress {
                        button: cfg.trigger_button,
                        point,
                    },
                    Phase::ComboConsumed { .. } => HookDecision::SuppressOnly,
                }
            }
            HookInput::LeftDown {
                point,
                now_ms,
                trigger_physically_down,
            } => match self.phase {
                Phase::PendingDown { started_ms, .. }
                | Phase::Dragging { started_ms, .. }
                | Phase::ComboConsumed { started_ms } => {
                    if self.is_stale_or_released(started_ms, now_ms, trigger_physically_down, cfg) {
                        self.reset();
                        return HookDecision::ResetAndCancel;
                    }
                    if cfg.rocker_enabled {
                        self.phase = Phase::ComboConsumed { started_ms };
                        self.rocker_left_swallow_up = true;
                        HookDecision::TriggerRockerBackAndSuppress { point }
                    } else {
                        HookDecision::PassThrough
                    }
                }
                Phase::Idle | Phase::HeldPassThrough { .. } => HookDecision::PassThrough,
            },
            HookInput::LeftUp(_) => {
                if self.rocker_left_swallow_up {
                    self.rocker_left_swallow_up = false;
                    HookDecision::SuppressOnly
                } else {
                    HookDecision::PassThrough
                }
            }
            HookInput::Wheel {
                delta,
                point,
                now_ms,
                trigger_physically_down,
            } => match self.phase {
                Phase::PendingDown { started_ms, .. }
                | Phase::Dragging { started_ms, .. }
                | Phase::ComboConsumed { started_ms } => {
                    if self.is_stale_or_released(started_ms, now_ms, trigger_physically_down, cfg) {
                        self.reset();
                        return HookDecision::ResetAndCancel;
                    }
                    if !cfg.wheel_enabled || !self.active_wheel_allowed || delta == 0 {
                        return HookDecision::PassThrough;
                    }
                    self.wheel_accum += delta;
                    if self.wheel_accum.unsigned_abs() < WHEEL_DETENT as u32 {
                        // A partial detent consumes only the wheel event, not the click or drag.
                        return HookDecision::SuppressOnly;
                    }
                    self.phase = Phase::ComboConsumed { started_ms };
                    let up = self.wheel_accum > 0;
                    self.wheel_accum -= if up { WHEEL_DETENT } else { -WHEEL_DETENT };
                    HookDecision::TriggerWheelStepAndSuppress { up, point }
                }
                Phase::Idle | Phase::HeldPassThrough { .. } => HookDecision::PassThrough,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_app_clicks_use_the_threshold_at_press_and_keep_deliberate_drags() {
        let cfg = MouseHookConfig::default();
        for exe in [
            "Weixin.exe",
            "WeChat.exe",
            "WeChatAppEx.exe",
            "QQ.exe",
            "QQNT.exe",
            "DingTalk.exe",
            "DINGTALKGOV.EXE",
            "WPS.exe",
            "et.exe",
            "wpp.exe",
            "wpspdf.exe",
            "ds-note-rs.exe",
            "navicat.exe",
            "Notepad++.exe",
            "herdr-app.exe",
        ] {
            assert_eq!(cfg.for_press(true, exe).drag_threshold_px, 14, "{exe}");
            assert_eq!(cfg.for_press(false, exe), cfg);
        }
        for exe in [
            "QQBrowser.exe",
            "chrome.exe",
            "notepad.exe",
            "herdr-core.exe",
            "mywps.exe",
            "",
        ] {
            assert_eq!(cfg.for_press(true, exe), cfg);
        }
        for (trigger_button, drag_threshold_px) in [
            (MouseButton::Right, 6),
            (MouseButton::Right, 20),
            (MouseButton::Middle, 8),
            (MouseButton::XButton1, 8),
        ] {
            let custom = MouseHookConfig {
                trigger_button,
                drag_threshold_px,
                ..cfg
            };
            assert_eq!(custom.for_press(true, "wps.exe"), custom);
        }

        // At 150% DPI the boundary is 21 physical pixels, including on a left-hand monitor.
        let start = Point2::new(-400, 120);
        let down = HookInput::TriggerDown {
            point: start,
            now_ms: 100,
            chord_active: false,
            dpi_scale_pct: 150,
            injected_source: false,
            desktop_surface: false,
            wheel_allowed: false,
        };
        let press = cfg.for_press(true, "ds-note-rs.exe");
        let mut machine = MouseHookMachine::new();
        let mut drag = |dx| {
            let point = Point2::new(start.x + dx, start.y);
            let motion = HookInput::Move {
                point,
                now_ms: 150,
                trigger_physically_down: true,
            };
            assert_eq!(
                machine.handle(down, press, false),
                HookDecision::SuppressOnly
            );
            let moved = machine.handle(motion, cfg, false);
            let released = machine.handle(HookInput::TriggerUp { point }, cfg, false);
            (moved, released)
        };
        assert_eq!(
            drag(20),
            (
                HookDecision::PassThrough,
                HookDecision::ReplayClickAndSuppress {
                    button: MouseButton::Right,
                    point: start,
                }
            )
        );
        assert!(matches!(
            drag(21),
            (
                HookDecision::StartDrag { .. },
                HookDecision::FinishDragAndSuppress { .. }
            )
        ));
    }

    #[test]
    fn desktop_click_survives_noise_and_lost_releases() {
        let cfg = MouseHookConfig::default();
        let start = Point2::new(400, 400);
        let jitter = Point2::new(411, 402);
        let down = HookInput::TriggerDown {
            point: start,
            now_ms: 1000,
            chord_active: false,
            dpi_scale_pct: 100,
            injected_source: false,
            desktop_surface: true, wheel_allowed: true,
        };
        let up = HookInput::TriggerUp { point: jitter };
        let wheel = |delta| HookInput::Wheel {
            delta,
            point: start,
            now_ms: 1010,
            trigger_physically_down: true,
        };
        let mut sm = MouseHookMachine::new();
        let mut send = |event| sm.handle(event, cfg, false);

        assert_eq!(send(down), HookDecision::SuppressOnly);
        assert_eq!(
            send(wheel(120)),
            HookDecision::TriggerWheelStepAndSuppress {
                up: true,
                point: start
            }
        );
        assert_eq!(send(up), HookDecision::SuppressOnly);

        assert_eq!(send(down), HookDecision::SuppressOnly);
        assert_eq!(
            send(HookInput::Move {
                point: jitter,
                now_ms: 1001 + cfg.watchdog_ms,
                trigger_physically_down: false,
            }),
            HookDecision::ResetAndCancel
        );
        assert_eq!(send(up), HookDecision::PassThrough);

        // A transient negative key poll during a small move must not orphan the UP.
        assert_eq!(send(down), HookDecision::SuppressOnly);
        let moved = send(HookInput::Move {
            point: jitter,
            now_ms: 1100,
            trigger_physically_down: false,
        });
        let after_jitter = send(up);

        // A fraction of a wheel detent has not triggered a command.
        assert_eq!(send(down), HookDecision::SuppressOnly);
        assert_eq!(send(wheel(30)), HookDecision::SuppressOnly);
        let after_wheel = send(up);

        // If the last UP was lost, let Windows receive both halves of the next click.
        assert_eq!(send(down), HookDecision::SuppressOnly);
        assert_eq!(
            send(wheel(120)),
            HookDecision::TriggerWheelStepAndSuppress {
                up: true,
                point: start
            }
        );
        let next_down = send(HookInput::TriggerDown {
            point: jitter,
            now_ms: 1200,
            chord_active: false,
            dpi_scale_pct: 100,
            injected_source: false,
            desktop_surface: true, wheel_allowed: true,
        });
        let next_up = send(up);

        let replay = HookDecision::ReplayClickAndSuppress {
            button: MouseButton::Right,
            point: start,
        };
        assert_eq!(moved, HookDecision::PassThrough);
        assert_eq!(after_jitter, replay);
        assert_eq!(after_wheel, replay);
        assert_eq!(next_down, HookDecision::ResetAndCancel);
        assert_eq!(next_up, HookDecision::PassThrough);
    }

    #[test]
    fn quick_right_click_replays_while_drag_suppresses_context_menu() {
        let mut sm = MouseHookMachine::new();
        let cfg = MouseHookConfig::default();

        // Short tap (< 8px): holds down silently then replays click on release
        assert_eq!(
            sm.handle(
                HookInput::TriggerDown {
                    point: Point2::new(100, 100),
                    now_ms: 1000,
                    chord_active: false,
                    dpi_scale_pct: 100,
                    injected_source: false,
                    desktop_surface: false, wheel_allowed: true,
                },
                cfg,
                false
            ),
            HookDecision::SuppressOnly
        );
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: Point2::new(103, 102),
                    now_ms: 1015,
                    trigger_physically_down: true,
                },
                cfg,
                false
            ),
            HookDecision::PassThrough
        );
        assert_eq!(
            sm.handle(
                HookInput::TriggerUp {
                    point: Point2::new(103, 102)
                },
                cfg,
                false
            ),
            HookDecision::ReplayClickAndSuppress {
                button: MouseButton::Right,
                point: Point2::new(100, 100)
            }
        );

        // Gesture drag (>= 8px): starts drag then filters <4px jitter, suppresses final right-up
        assert_eq!(
            sm.handle(
                HookInput::TriggerDown {
                    point: Point2::new(200, 200),
                    now_ms: 2000,
                    chord_active: false,
                    dpi_scale_pct: 100,
                    injected_source: false,
                    desktop_surface: false, wheel_allowed: true,
                },
                cfg,
                false
            ),
            HookDecision::SuppressOnly
        );
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: Point2::new(220, 200),
                    now_ms: 2010,
                    trigger_physically_down: true,
                },
                cfg,
                false
            ),
            HookDecision::StartDrag {
                start: Point2::new(200, 200),
                current: Point2::new(220, 200)
            }
        );
        // Micro 2px sensor jitter suppressed cleanly
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: Point2::new(222, 201),
                    now_ms: 2012,
                    trigger_physically_down: true,
                },
                cfg,
                false
            ),
            HookDecision::PassThrough
        );
        // Larger >=4px step emits DragMove
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: Point2::new(235, 200),
                    now_ms: 2016,
                    trigger_physically_down: true,
                },
                cfg,
                false
            ),
            HookDecision::DragMove {
                current: Point2::new(235, 200)
            }
        );
        assert_eq!(
            sm.handle(
                HookInput::TriggerUp {
                    point: Point2::new(260, 200)
                },
                cfg,
                false
            ),
            HookDecision::FinishDragAndSuppress {
                button: MouseButton::Right,
                point: Point2::new(260, 200)
            }
        );
    }

    #[test]
    fn rocker_release_order_and_stale_drag_recovery() {
        let cfg = MouseHookConfig::default();
        let mut sm = MouseHookMachine::new();
        let point = Point2::new(12, 34);
        let down = HookInput::TriggerDown {
            point,
            now_ms: 100,
            chord_active: false,
            dpi_scale_pct: 100,
            injected_source: false,
            desktop_surface: false, wheel_allowed: true,
        };
        let left = HookInput::LeftDown {
            point,
            now_ms: 150,
            trigger_physically_down: true,
        };
        let left_up = HookInput::LeftUp(point);
        let up = HookInput::TriggerUp { point };
        for releases in [[up, left_up], [left_up, up]] {
            assert_eq!(sm.handle(down, cfg, false), HookDecision::SuppressOnly);
            assert!(!sm.needs_button_poll(140));
            assert!(sm.needs_button_poll(141));
            assert_eq!(
                sm.handle(left, cfg, false),
                HookDecision::TriggerRockerBackAndSuppress { point }
            );
            for release in releases {
                assert!(sm.needs_left_events());
                assert_eq!(sm.handle(release, cfg, false), HookDecision::SuppressOnly);
            }
            assert!(!sm.needs_left_events());
            assert_eq!(sm.handle(left_up, cfg, false), HookDecision::PassThrough);
        }

        // A lost left UP must not consume the next ordinary left click.
        sm.handle(down, cfg, false);
        sm.handle(left, cfg, false);
        sm.handle(up, cfg, false);
        assert_eq!(sm.handle(left, cfg, false), HookDecision::PassThrough);
        assert_eq!(sm.handle(left_up, cfg, false), HookDecision::PassThrough);

        for event in [
            HookInput::LeftDown {
                point,
                now_ms: 200,
                trigger_physically_down: false,
            },
            HookInput::Wheel {
                point,
                delta: 120,
                now_ms: 200,
                trigger_physically_down: false,
            },
        ] {
            sm.handle(down, cfg, false);
            let drag = HookInput::Move {
                point: Point2::new(90, 34),
                now_ms: 150,
                trigger_physically_down: true,
            };
            assert!(matches!(
                sm.handle(drag, cfg, false),
                HookDecision::StartDrag { .. }
            ));
            assert_eq!(sm.handle(event, cfg, false), HookDecision::ResetAndCancel);
            assert!(!sm.is_active());
        }
    }

    #[test]
    fn high_res_wheel_accumulator_chords_and_uipi_recovery() {
        let mut sm = MouseHookMachine::new();
        let cfg = MouseHookConfig::default();

        // Modifier/chord held (e.g. Shift+RightClick): passes straight through!
        assert_eq!(
            sm.handle(
                HookInput::TriggerDown {
                    point: Point2::new(10, 10),
                    now_ms: 100,
                    chord_active: true,
                    dpi_scale_pct: 100,
                    injected_source: false,
                    desktop_surface: false, wheel_allowed: true,
                },
                cfg,
                false
            ),
            HookDecision::PassThrough
        );

        // High-res wheel (30 per notch x 4 = 120) triggers once cleanly
        assert_eq!(
            sm.handle(
                HookInput::TriggerDown {
                    point: Point2::new(50, 50),
                    now_ms: 200,
                    chord_active: false,
                    dpi_scale_pct: 100,
                    injected_source: false,
                    desktop_surface: false, wheel_allowed: true,
                },
                cfg,
                false
            ),
            HookDecision::SuppressOnly
        );
        for _ in 0..3 {
            assert_eq!(
                sm.handle(
                    HookInput::Wheel {
                        delta: 30,
                        point: Point2::new(50, 50),
                        now_ms: 210,
                        trigger_physically_down: true,
                    },
                    cfg,
                    false
                ),
                HookDecision::SuppressOnly
            );
        }
        assert_eq!(
            sm.handle(
                HookInput::Wheel {
                    delta: 30,
                    point: Point2::new(50, 50),
                    now_ms: 220,
                    trigger_physically_down: true,
                },
                cfg,
                false
            ),
            HookDecision::TriggerWheelStepAndSuppress {
                up: true,
                point: Point2::new(50, 50)
            }
        );

        // If UIPI drops TriggerUp over an elevated window, physical key-up recovers automatically
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: Point2::new(90, 50),
                    now_ms: 350,
                    trigger_physically_down: false,
                },
                cfg,
                false
            ),
            HookDecision::ResetAndCancel
        );
        // Subsequent Left click in Chrome is NOT mistaken for Rocker Back
        assert_eq!(
            sm.handle(
                HookInput::LeftDown {
                    point: Point2::new(90, 50),
                    now_ms: 360,
                    trigger_physically_down: false,
                },
                cfg,
                false
            ),
            HookDecision::PassThrough
        );
    }

    #[test]
    fn mixed_dpi_scales_drag_and_jitter_thresholds() {
        let mut sm = MouseHookMachine::new();
        let cfg = MouseHookConfig::default();

        // On 200% 4K display, 8 DIP = 16 physical px: 10px jitter stays click, >= 16px starts drag
        assert_eq!(
            sm.handle(
                HookInput::TriggerDown {
                    point: Point2::new(500, 500),
                    now_ms: 1000,
                    chord_active: false,
                    dpi_scale_pct: 200,
                    injected_source: false,
                    desktop_surface: false, wheel_allowed: true,
                },
                cfg,
                false
            ),
            HookDecision::SuppressOnly
        );
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: Point2::new(510, 500),
                    now_ms: 1010,
                    trigger_physically_down: true,
                },
                cfg,
                false
            ),
            HookDecision::PassThrough
        );
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: Point2::new(518, 500),
                    now_ms: 1020,
                    trigger_physically_down: true,
                },
                cfg,
                false
            ),
            HookDecision::StartDrag {
                start: Point2::new(500, 500),
                current: Point2::new(518, 500),
            }
        );
        // < 8px physical (4 DIP * 2) jitter is coalesced
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: Point2::new(523, 500),
                    now_ms: 1024,
                    trigger_physically_down: true,
                },
                cfg,
                false
            ),
            HookDecision::PassThrough
        );
        // >= 8px physical step is emitted
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: Point2::new(528, 500),
                    now_ms: 1028,
                    trigger_physically_down: true,
                },
                cfg,
                false
            ),
            HookDecision::DragMove {
                current: Point2::new(528, 500),
            }
        );
    }

    #[test]
    fn remote_desktop_injected_drag_and_click_replay_work_reliably() {
        let mut sm = MouseHookMachine::new();
        let cfg = MouseHookConfig::default();

        // RDP / RustDesk virtual right-click drag where GetAsyncKeyState returns false after >40ms
        assert_eq!(
            sm.handle(
                HookInput::TriggerDown {
                    point: Point2::new(300, 300),
                    now_ms: 1000,
                    chord_active: false,
                    dpi_scale_pct: 100,
                    injected_source: true,
                    desktop_surface: false, wheel_allowed: true,
                },
                cfg,
                false
            ),
            HookDecision::SuppressOnly
        );
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: Point2::new(350, 300),
                    now_ms: 1120,
                    trigger_physically_down: false,
                },
                cfg,
                false
            ),
            HookDecision::StartDrag {
                start: Point2::new(300, 300),
                current: Point2::new(350, 300),
            }
        );
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: Point2::new(410, 300),
                    now_ms: 1220,
                    trigger_physically_down: false,
                },
                cfg,
                false
            ),
            HookDecision::DragMove {
                current: Point2::new(410, 300),
            }
        );
        assert_eq!(
            sm.handle(
                HookInput::TriggerUp {
                    point: Point2::new(410, 300)
                },
                cfg,
                false
            ),
            HookDecision::FinishDragAndSuppress {
                button: MouseButton::Right,
                point: Point2::new(410, 300),
            }
        );

        // Quick RDP right-click still replays cleanly on release
        assert_eq!(
            sm.handle(
                HookInput::TriggerDown {
                    point: Point2::new(300, 300),
                    now_ms: 2000,
                    chord_active: false,
                    dpi_scale_pct: 100,
                    injected_source: true,
                    desktop_surface: false, wheel_allowed: true,
                },
                cfg,
                false
            ),
            HookDecision::SuppressOnly
        );
        assert_eq!(
            sm.handle(
                HookInput::TriggerUp {
                    point: Point2::new(302, 301)
                },
                cfg,
                false
            ),
            HookDecision::ReplayClickAndSuppress {
                button: MouseButton::Right,
                point: Point2::new(300, 300),
            }
        );
    }

    #[test]
    fn desktop_surface_raises_click_jitter_tolerance_and_keeps_gestures() {
        let mut sm = MouseHookMachine::new();
        let cfg = MouseHookConfig::default();

        // Fast right-click on Desktop with 11px flick stays in PendingDown and replays exact origin
        assert_eq!(
            sm.handle(
                HookInput::TriggerDown {
                    point: Point2::new(400, 400),
                    now_ms: 1000,
                    chord_active: false,
                    dpi_scale_pct: 100,
                    injected_source: false,
                    desktop_surface: true, wheel_allowed: true,
                },
                cfg,
                false
            ),
            HookDecision::SuppressOnly
        );
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: Point2::new(411, 402),
                    now_ms: 1012,
                    trigger_physically_down: true,
                },
                cfg,
                false
            ),
            HookDecision::PassThrough
        );
        assert_eq!(
            sm.handle(
                HookInput::TriggerUp {
                    point: Point2::new(411, 402),
                },
                cfg,
                false
            ),
            HookDecision::ReplayClickAndSuppress {
                button: MouseButton::Right,
                point: Point2::new(400, 400),
            }
        );

        // Deliberate >= 14px drag on Desktop initiates gesture normally
        assert_eq!(
            sm.handle(
                HookInput::TriggerDown {
                    point: Point2::new(400, 400),
                    now_ms: 2000,
                    chord_active: false,
                    dpi_scale_pct: 100,
                    injected_source: false,
                    desktop_surface: true, wheel_allowed: true,
                },
                cfg,
                false
            ),
            HookDecision::SuppressOnly
        );
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: Point2::new(425, 400),
                    now_ms: 2020,
                    trigger_physically_down: true,
                },
                cfg,
                false
            ),
            HookDecision::StartDrag {
                start: Point2::new(400, 400),
                current: Point2::new(425, 400),
            }
        );
        // A grace-period sample cannot establish that Windows saw the swallowed press.
        let motion = |x, now_ms, trigger_physically_down| HookInput::Move {
            point: Point2::new(x, 400),
            now_ms,
            trigger_physically_down,
        };
        assert!(matches!(
            sm.handle(motion(480, 2100, false), cfg, false),
            HookDecision::DragMove { .. }
        ));
        let up = HookInput::TriggerUp { point: Point2::new(480, 400) };
        assert!(matches!(sm.handle(up, cfg, false), HookDecision::FinishDragAndSuppress { .. }));

        let down = HookInput::TriggerDown {
            point: Point2::new(400, 400),
            now_ms: 3000,
            chord_active: false,
            dpi_scale_pct: 100,
            injected_source: false,
            desktop_surface: true, wheel_allowed: true,
        };
        assert_eq!(sm.handle(down, cfg, false), HookDecision::SuppressOnly);
        assert!(matches!(
            sm.handle(motion(460, 3120, false), cfg, false),
            HookDecision::StartDrag { .. }
        ));
        sm.handle(motion(520, 3150, true), cfg, false);
        assert_eq!(sm.handle(motion(580, 3180, false), cfg, false), HookDecision::ResetAndCancel);
    }

    #[test]
    fn hold_still_then_drag_hands_native_press_to_app() {
        let cfg = MouseHookConfig::default();
        let start = Point2::new(300, 300);
        let jitter = Point2::new(303, 301);
        let dragged = Point2::new(330, 300);
        let down = HookInput::TriggerDown {
            point: start,
            now_ms: 1000,
            chord_active: false,
            dpi_scale_pct: 100,
            injected_source: false,
            desktop_surface: false,
            wheel_allowed: true,
        };
        let mut sm = MouseHookMachine::new();
        assert_eq!(sm.handle(down, cfg, false), HookDecision::SuppressOnly);
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: jitter,
                    now_ms: 1300,
                    trigger_physically_down: true,
                },
                cfg,
                false,
            ),
            HookDecision::PassThrough
        );
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: dragged,
                    now_ms: 1700,
                    trigger_physically_down: true,
                },
                cfg,
                false,
            ),
            HookDecision::ReleaseHeldPress {
                button: MouseButton::Right,
            }
        );
        assert_eq!(
            sm.handle(
                HookInput::Wheel {
                    delta: 120,
                    point: dragged,
                    now_ms: 1720,
                    trigger_physically_down: true,
                },
                cfg,
                false,
            ),
            HookDecision::PassThrough
        );
        assert_eq!(
            sm.handle(
                HookInput::LeftDown {
                    point: dragged,
                    now_ms: 1740,
                    trigger_physically_down: true,
                },
                cfg,
                false,
            ),
            HookDecision::PassThrough
        );
        assert_eq!(sm.handle(HookInput::LeftUp(dragged), cfg, false), HookDecision::PassThrough);
        assert_eq!(
            sm.handle(HookInput::TriggerUp { point: dragged }, cfg, false),
            HookDecision::PassThrough
        );
        assert!(!sm.is_active());

        let disabled_cfg = MouseHookConfig {
            hold_passthrough_ms: 0,
            ..cfg
        };
        assert_eq!(sm.handle(down, disabled_cfg, false), HookDecision::SuppressOnly);
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: jitter,
                    now_ms: 1300,
                    trigger_physically_down: true,
                },
                disabled_cfg,
                false,
            ),
            HookDecision::PassThrough
        );
        assert_eq!(
            sm.handle(
                HookInput::Move {
                    point: dragged,
                    now_ms: 1700,
                    trigger_physically_down: true,
                },
                disabled_cfg,
                false,
            ),
            HookDecision::StartDrag {
                start,
                current: dragged,
            }
        );
    }

    #[test]
    fn wheel_gate_follows_target_window() {
        let cfg = MouseHookConfig::default();
        let point = Point2::new(200, 200);
        let mut sm = MouseHookMachine::new();
        assert_eq!(
            sm.handle(
                HookInput::TriggerDown {
                    point,
                    now_ms: 1000,
                    chord_active: false,
                    dpi_scale_pct: 100,
                    injected_source: false,
                    desktop_surface: false,
                    wheel_allowed: false,
                },
                cfg,
                false,
            ),
            HookDecision::SuppressOnly
        );
        assert_eq!(
            sm.handle(
                HookInput::Wheel {
                    delta: 120,
                    point,
                    now_ms: 1050,
                    trigger_physically_down: true,
                },
                cfg,
                false,
            ),
            HookDecision::PassThrough
        );
        assert_eq!(
            sm.handle(HookInput::TriggerUp { point }, cfg, false),
            HookDecision::ReplayClickAndSuppress {
                button: MouseButton::Right,
                point,
            }
        );
    }
}
