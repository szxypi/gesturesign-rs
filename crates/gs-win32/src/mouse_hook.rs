//! Low-level mouse gesture capture state machine (click replay vs drag suppression + rocker/wheel).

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
}

impl Default for MouseHookConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            trigger_button: MouseButton::Right,
            drag_threshold_px: 8,
            rocker_enabled: true,
            wheel_enabled: true,
        }
    }
}

/// Low-level mouse input event normalized for [`MouseHookMachine`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookInput {
    /// Configured gesture trigger button went down.
    TriggerDown(Point2),
    /// Pointer moved.
    Move(Point2),
    /// Configured gesture trigger button went up.
    TriggerUp(Point2),
    /// Left button went down (for rocker detection).
    LeftDown(Point2),
    /// Left button went up.
    LeftUp(Point2),
    /// Mouse wheel scrolled (`delta > 0` = up/away from user).
    Wheel {
        /// Raw wheel delta.
        delta: i32,
        /// Screen pointer location.
        point: Point2,
    },
}

/// Deterministic action emitted by [`MouseHookMachine::handle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookDecision {
    /// Pass event untouched to OS (`CallNextHookEx`).
    PassThrough,
    /// Swallow event (`return LRESULT(1)`) without emitting daemon events yet.
    SuppressOnly,
    /// Drag threshold exceeded: emit `MouseDown(start)` + `MouseMove(current)` and pass `Move` through.
    StartDrag {
        /// Initial press coordinate.
        start: Point2,
        /// Current coordinate.
        current: Point2,
    },
    /// Active drag move: emit `MouseMove(current)` and pass `Move` through.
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
    },
    Dragging {
        start: Point2,
    },
    ComboConsumed,
}

/// Finite-state machine separating normal right-clicks (`< threshold`) from mouse gestures (`>= threshold`).
#[derive(Debug, Clone, Default)]
pub struct MouseHookMachine {
    phase: Phase,
    rocker_left_swallow_up: bool,
}

impl MouseHookMachine {
    /// Creates an idle [`MouseHookMachine`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            phase: Phase::Idle,
            rocker_left_swallow_up: false,
        }
    }

    /// Resets any in-flight capture/rocker state cleanly back to [`Phase::Idle`].
    pub fn reset(&mut self) {
        self.phase = Phase::Idle;
        self.rocker_left_swallow_up = false;
    }

    /// Returns `true` when trigger button is currently held in a gesture/pending phase.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }

    /// Advances state machine for `ev` under `cfg` and `target_ignored`.
    pub fn handle(
        &mut self,
        ev: HookInput,
        cfg: MouseHookConfig,
        target_ignored: bool,
    ) -> HookDecision {
        if !cfg.enabled || cfg.trigger_button == MouseButton::None {
            self.reset();
            return HookDecision::PassThrough;
        }

        match ev {
            HookInput::TriggerDown(pt) => {
                if target_ignored || self.is_active() {
                    return HookDecision::PassThrough;
                }
                self.phase = Phase::PendingDown { start: pt };
                HookDecision::SuppressOnly
            }
            HookInput::Move(pt) => match self.phase {
                Phase::PendingDown { start } => {
                    let dx = i64::from(pt.x - start.x);
                    let dy = i64::from(pt.y - start.y);
                    let thresh = i64::from(cfg.drag_threshold_px.clamp(3, 40));
                    if dx * dx + dy * dy >= thresh * thresh {
                        self.phase = Phase::Dragging { start };
                        HookDecision::StartDrag { start, current: pt }
                    } else {
                        HookDecision::PassThrough
                    }
                }
                Phase::Dragging { .. } => HookDecision::DragMove { current: pt },
                Phase::Idle | Phase::ComboConsumed => HookDecision::PassThrough,
            },
            HookInput::TriggerUp(pt) => match self.phase {
                Phase::Idle => HookDecision::PassThrough,
                Phase::PendingDown { .. } => {
                    self.phase = Phase::Idle;
                    HookDecision::ReplayClickAndSuppress {
                        button: cfg.trigger_button,
                        point: pt,
                    }
                }
                Phase::Dragging { .. } => {
                    self.phase = Phase::Idle;
                    HookDecision::FinishDragAndSuppress {
                        button: cfg.trigger_button,
                        point: pt,
                    }
                }
                Phase::ComboConsumed => {
                    self.phase = Phase::Idle;
                    HookDecision::SuppressOnly
                }
            },
            HookInput::LeftDown(pt) => {
                if cfg.rocker_enabled && matches!(self.phase, Phase::PendingDown { .. } | Phase::Dragging { .. } | Phase::ComboConsumed) {
                    self.phase = Phase::ComboConsumed;
                    self.rocker_left_swallow_up = true;
                    HookDecision::TriggerRockerBackAndSuppress { point: pt }
                } else {
                    HookDecision::PassThrough
                }
            }
            HookInput::LeftUp(_) => {
                if self.rocker_left_swallow_up {
                    self.rocker_left_swallow_up = false;
                    HookDecision::SuppressOnly
                } else {
                    HookDecision::PassThrough
                }
            }
            HookInput::Wheel { delta, point } => {
                if cfg.wheel_enabled
                    && delta != 0
                    && matches!(self.phase, Phase::PendingDown { .. } | Phase::Dragging { .. } | Phase::ComboConsumed)
                {
                    self.phase = Phase::ComboConsumed;
                    HookDecision::TriggerWheelStepAndSuppress {
                        up: delta > 0,
                        point,
                    }
                } else {
                    HookDecision::PassThrough
                }
            }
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
            sm.handle(HookInput::TriggerDown(Point2::new(100, 100)), cfg, false),
            HookDecision::SuppressOnly
        );
        assert_eq!(
            sm.handle(HookInput::Move(Point2::new(103, 102)), cfg, false),
            HookDecision::PassThrough
        );
        assert_eq!(
            sm.handle(HookInput::TriggerUp(Point2::new(103, 102)), cfg, false),
            HookDecision::ReplayClickAndSuppress {
                button: MouseButton::Right,
                point: Point2::new(103, 102)
            }
        );

        // Gesture drag (>= 8px): starts drag then suppresses final right-up (no context menu)
        assert_eq!(
            sm.handle(HookInput::TriggerDown(Point2::new(200, 200)), cfg, false),
            HookDecision::SuppressOnly
        );
        assert_eq!(
            sm.handle(HookInput::Move(Point2::new(220, 200)), cfg, false),
            HookDecision::StartDrag {
                start: Point2::new(200, 200),
                current: Point2::new(220, 200)
            }
        );
        assert_eq!(
            sm.handle(HookInput::TriggerUp(Point2::new(260, 200)), cfg, false),
            HookDecision::FinishDragAndSuppress {
                button: MouseButton::Right,
                point: Point2::new(260, 200)
            }
        );
    }

    #[test]
    fn ignored_apps_pass_through_and_rocker_wheel_combos_consume_up() {
        let mut sm = MouseHookMachine::new();
        let cfg = MouseHookConfig::default();

        // Ignored window passes TriggerDown + TriggerUp directly
        assert_eq!(
            sm.handle(HookInput::TriggerDown(Point2::new(10, 10)), cfg, true),
            HookDecision::PassThrough
        );
        assert_eq!(
            sm.handle(HookInput::TriggerUp(Point2::new(50, 10)), cfg, true),
            HookDecision::PassThrough
        );

        // Hold Right + Wheel + Left click suppresses all release menus/clicks
        assert_eq!(
            sm.handle(HookInput::TriggerDown(Point2::new(50, 50)), cfg, false),
            HookDecision::SuppressOnly
        );
        assert_eq!(
            sm.handle(
                HookInput::Wheel {
                    delta: 120,
                    point: Point2::new(50, 50)
                },
                cfg,
                false
            ),
            HookDecision::TriggerWheelStepAndSuppress {
                up: true,
                point: Point2::new(50, 50)
            }
        );
        assert_eq!(
            sm.handle(HookInput::LeftDown(Point2::new(50, 50)), cfg, false),
            HookDecision::TriggerRockerBackAndSuppress {
                point: Point2::new(50, 50)
            }
        );
        assert_eq!(
            sm.handle(HookInput::LeftUp(Point2::new(50, 50)), cfg, false),
            HookDecision::SuppressOnly
        );
        assert_eq!(
            sm.handle(HookInput::TriggerUp(Point2::new(50, 50)), cfg, false),
            HookDecision::SuppressOnly
        );
    }
}
