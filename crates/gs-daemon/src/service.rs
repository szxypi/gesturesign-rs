//! Daemon recognition coordinator, intent veto integration, and diagnostics log.

use crate::capture::{CaptureMode, CaptureSession, EdgeClickGate, TouchScreenReleaseTracker};
use gs_core::{
    AppConfig, ApplicationManager, GestureManager, IntentFeatures, IntentFrame, IntentModel,
    IntentPoint, IntentSample, IntentTrace, Point2, TouchPadTipTapRecognizer, WindowContext,
};
pub use gs_core::is_browser_executable;
use gs_plugins::{
    CommandContext, ExecutionReport, HotKeySettings, PlatformActuator, VolumeMethod,
    execute_command_chain,
};
use std::collections::{HashSet, VecDeque};

/// Action bindings for one mouse drag. Rebuild when the target or application rules change.
pub struct MousePreview {
    ignored: bool,
    fullscreen: bool,
    preferred: HashSet<String>,
    actions: Vec<(String, String)>,
}

impl MousePreview {
    /// Resolve the window once, preserving application priority over global bindings.
    #[must_use]
    pub fn new(apps: &ApplicationManager, win: &WindowContext) -> Self {
        let mut indices = Vec::new();
        let ignored = apps.resolve_indices_for_window(win, &mut indices).is_some();
        let mut preferred = HashSet::new();
        let mut actions = Vec::new();
        if !ignored {
            for idx in indices {
                for action in &apps.rules[idx].actions {
                    if !action.is_enabled {
                        continue;
                    }
                    if !action.gesture_name.is_empty() {
                        preferred.insert(action.gesture_name.clone());
                    }
                    actions.push((action.gesture_name.clone(), action.name.clone()));
                }
            }
        }
        Self {
            ignored,
            fullscreen: win.is_fullscreen,
            preferred,
            actions,
        }
    }

    /// Match the current points using live gesture templates and recognition settings.
    #[must_use]
    pub fn recognize(
        &self,
        gestures: &mut GestureManager,
        strokes: &[Vec<Point2>],
        config: &AppConfig,
        mode: CaptureMode,
    ) -> Option<(String, Option<String>)> {
        if self.ignored
            || mode == CaptureMode::UserDisabled
            || ((config.ignore_fullscreen || config.ignore_fullscreen_video) && self.fullscreen)
            || strokes.first().is_none_or(|s| s.len() < 2)
        {
            return None;
        }
        let ordered = config.is_order_by_location;
        let name = if self.preferred.is_empty() {
            gestures
                .match_capture(strokes, None, ordered, true, 0)
                .gesture_name?
        } else {
            gestures.preview_preferred(strokes, &self.preferred, 68.0, ordered)?
        };
        let action = self
            .actions
            .iter()
            .find(|(gesture, _)| gesture.eq_ignore_ascii_case(&name))
            .map(|(_, action)| action.clone());
        Some((name, action))
    }
}

/// Bounded diagnostic log entry emitted by the daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonEvent {
    /// Timestamp in ms.
    pub timestamp_ms: i64,
    /// Human-readable message.
    pub message: String,
}

/// Snapshot of daemon recognition health metrics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonHealth {
    /// Current mode.
    pub mode: CaptureMode,
    /// Number of loaded gestures.
    pub gesture_count: usize,
    /// Number of loaded application rules.
    pub app_rule_count: usize,
    /// Total matched actions executed.
    pub executed_actions: u64,
    /// Total gestures vetoed by local intent model.
    pub vetoed_gestures: u64,
}

/// Outcome of processing a completed multi-stroke gesture.
#[derive(Debug, Clone, PartialEq)]
pub struct RecognitionOutcome {
    /// Matched gesture template name, if any.
    pub gesture_name: Option<String>,
    /// Matched action name, if any.
    pub action_name: Option<String>,
    /// Whether the gesture was suppressed (e.g., ignored app, fullscreen, or AI veto).
    pub suppressed_reason: Option<String>,
    /// Execution report if an action ran.
    pub execution: Option<ExecutionReport>,
}

/// Core stateful gesture recognition & execution coordinator (`#![forbid(unsafe_code)]`).
pub struct DaemonState {
    /// Loaded configuration.
    pub config: AppConfig,
    /// Loaded gesture library.
    pub gestures: GestureManager,
    /// Loaded application & action rules.
    pub apps: ApplicationManager,
    /// Optional trained intent veto model.
    pub intent_model: Option<IntentModel>,
    /// Active pointer capture state.
    pub capture: CaptureSession,
    /// TouchPad TipTap state machine.
    pub tiptap: TouchPadTipTapRecognizer,
    /// Touchscreen release tracker.
    pub touch_tracker: TouchScreenReleaseTracker,
    /// Edge click gate.
    pub edge_gate: EdgeClickGate,
    /// Bounded diagnostic log ring buffer (`<= 256` entries).
    pub logs: VecDeque<DaemonEvent>,
    scratch_rule_indices: Vec<usize>,
    executed_actions: u64,
    vetoed_gestures: u64,
}

impl DaemonState {
    /// Constructs a new [`DaemonState`].
    #[must_use]
    pub fn new(config: AppConfig, gestures: GestureManager, apps: ApplicationManager) -> Self {
        let capture = CaptureSession {
            min_point_distance: config.minimum_point_distance,
            mode: if config.recognition_enabled {
                CaptureMode::Normal
            } else {
                CaptureMode::UserDisabled
            },
            ..Default::default()
        };
        Self {
            config,
            gestures,
            apps,
            intent_model: None,
            capture,
            tiptap: TouchPadTipTapRecognizer::new(),
            touch_tracker: TouchScreenReleaseTracker::default(),
            edge_gate: EdgeClickGate::default(),
            logs: VecDeque::with_capacity(256),
            scratch_rule_indices: Vec::with_capacity(8),
            executed_actions: 0,
            vetoed_gestures: 0,
        }
    }

    /// Appends a bounded diagnostic event (`<= 256` entries).
    pub fn log_event(&mut self, timestamp_ms: i64, message: impl Into<String>) {
        if self.logs.len() >= 256 {
            self.logs.pop_front();
        }
        self.logs.push_back(DaemonEvent {
            timestamp_ms,
            message: message.into(),
        });
    }

    /// Synchronizes runtime config and capture thresholds.
    pub fn apply_config(&mut self, config: AppConfig) {
        self.capture.min_point_distance = config.minimum_point_distance.max(4);
        self.capture.mode = if config.recognition_enabled {
            CaptureMode::Normal
        } else {
            CaptureMode::UserDisabled
        };
        self.config = config;
    }

    /// Previews `(gesture_name, bound_action_name)` while dragging mouse strokes.
    #[must_use]
    pub fn preview_mouse_gesture(
        &mut self,
        strokes: &[Vec<Point2>],
        win: &WindowContext,
    ) -> Option<(String, Option<String>)> {
        MousePreview::new(&self.apps, win).recognize(
            &mut self.gestures,
            strokes,
            &self.config,
            self.capture.mode,
        )
    }

    /// Executes Rocker Back (`Hold Trigger + Left Click` -> `Alt+Left`) unless suppressed/ignored.
    pub fn execute_mouse_rocker_back(
        &mut self,
        win: &WindowContext,
        point: Point2,
        now_ms: u64,
        actuator: &dyn PlatformActuator,
    ) -> Option<String> {
        if !self.config.mouse_rocker_enabled
            || self.capture.mode == CaptureMode::UserDisabled
            || ((self.config.ignore_fullscreen || self.config.ignore_fullscreen_video)
                && win.is_fullscreen)
            || self
                .apps
                .resolve_indices_for_window(win, &mut self.scratch_rule_indices)
                .is_some()
        {
            return None;
        }
        let _ = actuator.focus_window_at((point.x, point.y));
        let res = actuator.send_hotkey(&HotKeySettings {
            alt: true,
            key_codes: vec![0x25], // VK_LEFT
            ..Default::default()
        });
        if res.is_ok() {
            self.executed_actions += 1;
            let msg = "摇杆手势：后退 (Alt+Left)".to_string();
            self.log_event(now_ms as i64, msg.clone());
            Some(msg)
        } else {
            None
        }
    }

    /// Executes `Hold Trigger + Wheel` (switch browser tabs in Chrome/Edge/Firefox; adjust volume globally).
    pub fn execute_mouse_wheel_step(
        &mut self,
        up: bool,
        win: &WindowContext,
        point: Point2,
        now_ms: u64,
        actuator: &dyn PlatformActuator,
    ) -> Option<String> {
        if !self.config.mouse_wheel_tab_switch
            || self.capture.mode == CaptureMode::UserDisabled
            || ((self.config.ignore_fullscreen || self.config.ignore_fullscreen_video)
                && win.is_fullscreen)
            || self
                .apps
                .resolve_indices_for_window(win, &mut self.scratch_rule_indices)
                .is_some()
        {
            return None;
        }
        if is_browser_executable(&win.executable) {
            let _ = actuator.focus_window_at((point.x, point.y));
            let res = actuator.send_hotkey(&HotKeySettings {
                control: true,
                shift: up,
                key_codes: vec![0x09], // VK_TAB
                ..Default::default()
            });
            if res.is_ok() {
                self.executed_actions += 1;
                let msg = if up {
                    "滚轮手势：浏览器上一标签页".to_string()
                } else {
                    "滚轮手势：浏览器下一标签页".to_string()
                };
                self.log_event(now_ms as i64, msg.clone());
                return Some(msg);
            }
            return None;
        }
        if !self.config.mouse_wheel_volume_global {
            return None;
        }
        let method = if up {
            VolumeMethod::VolumeUp
        } else {
            VolumeMethod::VolumeDown
        };
        if actuator.adjust_volume(method, 4).is_ok() {
            self.executed_actions += 1;
            let msg = if up {
                "滚轮手势：音量 +4%".to_string()
            } else {
                "滚轮手势：音量 -4%".to_string()
            };
            self.log_event(now_ms as i64, msg.clone());
            return Some(msg);
        }
        None
    }

    /// Returns current daemon health snapshot.
    #[must_use]
    pub fn health(&self) -> DaemonHealth {
        DaemonHealth {
            mode: self.capture.mode,
            gesture_count: self.gestures.gestures().len(),
            app_rule_count: self.apps.rules.len(),
            executed_actions: self.executed_actions,
            vetoed_gestures: self.vetoed_gestures,
        }
    }

    /// Evaluates a completed gesture capture against `win` and executes any matched action.
    pub fn process_completed_strokes(
        &mut self,
        strokes: &[Vec<Point2>],
        win: &WindowContext,
        trace: Option<&IntentTrace>,
        now_ms: u64,
        actuator: &dyn PlatformActuator,
    ) -> RecognitionOutcome {
        if self.capture.mode == CaptureMode::UserDisabled {
            return RecognitionOutcome {
                gesture_name: None,
                action_name: None,
                suppressed_reason: Some("RecognitionDisabled".into()),
                execution: None,
            };
        }

        if (self.config.ignore_fullscreen || self.config.ignore_fullscreen_video) && win.is_fullscreen
        {
            self.log_event(now_ms as i64, "Suppressed: fullscreen application active");
            return RecognitionOutcome {
                gesture_name: None,
                action_name: None,
                suppressed_reason: Some("FullscreenIgnored".into()),
                execution: None,
            };
        }

        if let Some(ign_idx) = self
            .apps
            .resolve_indices_for_window(win, &mut self.scratch_rule_indices)
        {
            let name = self.apps.rules[ign_idx].name.clone();
            self.log_event(now_ms as i64, format!("Ignored app: {name}"));
            return RecognitionOutcome {
                gesture_name: None,
                action_name: None,
                suppressed_reason: Some(format!("IgnoredApp:{name}")),
                execution: None,
            };
        }

        let has_eligible = self.scratch_rule_indices.iter().any(|&idx| {
            self.apps.rules[idx]
                .actions
                .iter()
                .any(|a| a.is_enabled && !a.gesture_name.is_empty())
        });

        let apps_ref = &self.apps;
        let indices_ref = &self.scratch_rule_indices;
        let m = self.gestures.match_capture_filtered(
            strokes,
            |g_name| {
                !has_eligible
                    || indices_ref.iter().any(|&idx| {
                        apps_ref.rules[idx].actions.iter().any(|a| {
                            a.is_enabled
                                && !a.gesture_name.is_empty()
                                && a.gesture_name == g_name
                        })
                    })
            },
            self.config.is_order_by_location,
            self.capture.mode == CaptureMode::Training,
            now_ms,
        );

        let Some(gesture_name) = m.gesture_name else {
            return RecognitionOutcome {
                gesture_name: None,
                action_name: None,
                suppressed_reason: None,
                execution: None,
            };
        };

        if !self.gestures.preserves_required_retrace(
            &gesture_name,
            strokes,
            self.config.is_order_by_location,
        ) {
            self.log_event(now_ms as i64, format!("Rejected {gesture_name}: missing retrace"));
            return RecognitionOutcome {
                gesture_name: Some(gesture_name),
                action_name: None,
                suppressed_reason: Some("MissingRetrace".into()),
                execution: None,
            };
        }

        if self.config.intent_ai_veto
            && let (Some(model), Some(tr)) = (&self.intent_model, trace)
            && let Some(frames) = tr.finish()
        {
            let sample = IntentSample {
                version: 1,
                id: String::new(),
                session: "runtime".into(),
                label: gs_core::IntentLabel::Unknown,
                frames,
                previous_gap_ms: 5000.0,
                candidate: Some(gesture_name.clone()),
                prediction: None,
                blocked: false,
            };
            if let Ok(feats) = IntentFeatures::extract(&sample)
                && let Ok(score) = model.score(&feats)
                && score < 0.85
            {
                self.vetoed_gestures += 1;
                self.log_event(
                    now_ms as i64,
                    format!("AI vetoed {gesture_name} (score={score:.2})"),
                );
                return RecognitionOutcome {
                    gesture_name: Some(gesture_name),
                    action_name: None,
                    suppressed_reason: Some(format!("AiVeto:{score:.2}")),
                    execution: None,
                };
            }
        }

        let Some(action) = self.scratch_rule_indices.iter().find_map(|&idx| {
            self.apps.rules[idx]
                .actions
                .iter()
                .find(|a| a.is_enabled && a.gesture_name.eq_ignore_ascii_case(&gesture_name))
        }) else {
            return RecognitionOutcome {
                gesture_name: Some(gesture_name),
                action_name: None,
                suppressed_reason: Some("NoBoundAction".into()),
                execution: None,
            };
        };

        let start_point = strokes
            .first()
            .and_then(|s| s.first())
            .map_or((0, 0), |p| (p.x, p.y));
        let is_browser = is_browser_executable(&win.executable);
        let ctx = CommandContext {
            target_window: win.clone(),
            start_point,
            is_browser,
        };
        let action_name = action.name.clone();
        let report = execute_command_chain(action, &ctx, actuator);
        self.executed_actions += 1;
        self.log_event(
            now_ms as i64,
            format!("Executed {} -> {} ({} steps)", gesture_name, action_name, report.executed_steps),
        );
        RecognitionOutcome {
            gesture_name: Some(gesture_name),
            action_name: Some(action_name),
            suppressed_reason: None,
            execution: Some(report),
        }
    }

    /// Helper to construct an [`IntentFrame`] from raw pointer tuples.
    #[must_use]
    pub fn make_intent_frame(ms: f64, contacts: &[(i32, f64, f64)]) -> IntentFrame {
        IntentFrame {
            milliseconds: ms,
            points: contacts
                .iter()
                .map(|&(contact, x, y)| IntentPoint { contact, x, y })
                .collect(),
        }
    }
}
