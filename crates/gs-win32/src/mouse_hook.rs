//! Low-level mouse gesture capture state machine:
//! - Click replay vs drag suppression (`< drag_threshold_px` replays synthetic click)
//! - High-resolution mouse wheel detent accumulator (`±120` per step)
//! - Rocker combos (`Hold Trigger + Left Click` -> Back)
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
    /// Minimum Euclidean drag distance (px) before suppressing click replay and starting gesture capture.
    pub drag_threshold_px: i32,
    /// Enable hold-trigger + Left click rocker back gesture.
    pub rocker_enabled: bool,
    /// Enable hold-trigger + mouse wheel step gesture.
    pub wheel_enabled: bool,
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
    /// Capture state became stale or missed UP (UIPI/UAC); reset hook & notify daemon to hide HUD.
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
    },
    Dragging {
        started_ms: i64,
        last_emitted: Point2,
    },
    ComboConsumed {
        started_ms: i64,
    },
}

const WHEEL_DETENT: i32 = 120;
const MOVE_COALESCE_LOGICAL_PX: i32 = 4; // >= 4 DIP filters 1kHz–8kHz sensor micro-jitter
const DESKTOP_DRAG_FLOOR_LOGICAL_PX: i32 = 14; // shields rapid Desktop/icon right-clicks from flick drags
const UIPI_GRACE_MS: i64 = 40;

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
    active_desktop_surface: bool,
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
            active_desktop_surface: false,
        }
    }

    /// Resets any in-flight capture/rocker/wheel state cleanly back to [`Phase::Idle`].
    pub fn reset(&mut self) {
        self.phase = Phase::Idle;
        self.rocker_left_swallow_up = false;
        self.wheel_accum = 0;
        self.active_dpi_pct = 100;
        self.active_injected_source = false;
        self.active_desktop_surface = false;
    }

    /// Returns `true` when trigger button is currently held in a gesture/pending phase.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }

    fn is_stale_or_released(
        &self,
        started_ms: i64,
        now_ms: i64,
        trigger_physically_down: bool,
        cfg: MouseHookConfig,
    ) -> bool {
        let elapsed = now_ms.saturating_sub(started_ms);
        if elapsed > cfg.watchdog_ms {
            return true;
        }
        !self.active_injected_source && !trigger_physically_down && elapsed > UIPI_GRACE_MS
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

        match ev {
            HookInput::TriggerDown {
                point,
                now_ms,
                chord_active,
                dpi_scale_pct,
                injected_source,
                desktop_surface,
            } => {
                if target_ignored || chord_active || self.is_active() {
                    return HookDecision::PassThrough;
                }
                self.wheel_accum = 0;
                self.rocker_left_swallow_up = false;
                self.active_dpi_pct = dpi_scale_pct.clamp(100, 400);
                self.active_injected_source = injected_source;
                self.active_desktop_surface = desktop_surface;
                self.phase = Phase::PendingDown {
                    start: point,
                    started_ms: now_ms,
                };
                HookDecision::SuppressOnly
            }
            HookInput::Move {
                point,
                now_ms,
                trigger_physically_down,
            } => match self.phase {
                Phase::PendingDown { start, started_ms } => {
                    if self.is_stale_or_released(started_ms, now_ms, trigger_physically_down, cfg) {
                        self.reset();
                        return HookDecision::ResetAndCancel;
                    }
                    let dx = i64::from(point.x - start.x);
                    let dy = i64::from(point.y - start.y);
                    let logical_thresh = if self.active_desktop_surface {
                        cfg.drag_threshold_px.clamp(3, 40).max(DESKTOP_DRAG_FLOOR_LOGICAL_PX)
                    } else {
                        cfg.drag_threshold_px.clamp(3, 40)
                    };
                    let thresh = scaled_px(logical_thresh, self.active_dpi_pct);
                    if dx * dx + dy * dy >= thresh * thresh {
                        self.phase = Phase::Dragging {
                            started_ms,
                            last_emitted: point,
                        };
                        HookDecision::StartDrag {
                            start,
                            current: point,
                        }
                    } else {
                        HookDecision::PassThrough
                    }
                }
                Phase::Dragging {
                    started_ms,
                    last_emitted,
                } => {
                    if self.is_stale_or_released(started_ms, now_ms, trigger_physically_down, cfg) {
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
                Phase::Idle => HookDecision::PassThrough,
            },
            HookInput::TriggerUp { point } => {
                let phase = self.phase;
                self.reset();
                match phase {
                    Phase::Idle => HookDecision::PassThrough,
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
                        return HookDecision::PassThrough;
                    }
                    if cfg.rocker_enabled {
                        self.phase = Phase::ComboConsumed { started_ms };
                        self.rocker_left_swallow_up = true;
                        HookDecision::TriggerRockerBackAndSuppress { point }
                    } else {
                        HookDecision::PassThrough
                    }
                }
                Phase::Idle => HookDecision::PassThrough,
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
                        return HookDecision::PassThrough;
                    }
                    if !cfg.wheel_enabled || delta == 0 {
                        return HookDecision::PassThrough;
                    }
                    self.phase = Phase::ComboConsumed { started_ms };
                    self.wheel_accum += delta;
                    if self.wheel_accum >= WHEEL_DETENT {
                        self.wheel_accum -= WHEEL_DETENT;
                        HookDecision::TriggerWheelStepAndSuppress { up: true, point }
                    } else if self.wheel_accum <= -WHEEL_DETENT {
                        self.wheel_accum += WHEEL_DETENT;
                        HookDecision::TriggerWheelStepAndSuppress { up: false, point }
                    } else {
                        // Swallow micro high-res notch until a full 120 detent accumulates
                        HookDecision::SuppressOnly
                    }
                }
                Phase::Idle => HookDecision::PassThrough,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
                    desktop_surface: false,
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
                    desktop_surface: false,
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
                    desktop_surface: false,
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
                    desktop_surface: false,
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
                    desktop_surface: false,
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
                    desktop_surface: false,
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
                    desktop_surface: false,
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
                    desktop_surface: true,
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
                    desktop_surface: true,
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
    }
}
