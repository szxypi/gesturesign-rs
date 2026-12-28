//! Core gesture recognition, configuration, TipTap/edge state machines,
//! local intent learning, and radial PieMenu layout for GestureSign V2.
//!
//! All modules in `gs-core` enforce `#![forbid(unsafe_code)]`, use explicit
//! domain errors, and avoid hot-loop heap allocations during gesture matching.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod app;
pub mod config;
pub mod gesture;
mod gesture_io;
mod gesture_matcher;
pub mod intent;
mod intent_model;
pub mod piemenu;
pub mod point_pattern;
pub mod prng;
mod template_bank;
pub mod tiptap;
mod turn_evidence;

pub use app::{
    Action, AppRule, AppTargetKind, ApplicationManager, CommandSpec, ContinuousGesture,
    DeviceFlags, MatchUsing, MouseButton, WindowContext, is_browser_executable,
};
pub use config::{AppConfig, DataLocation, ThemeMode};
pub use gesture::{Gesture, GestureMatch, GestureManager, PointPattern};
pub use intent::{
    IntentControl, IntentFeatures, IntentFrame, IntentLabel, IntentMode, IntentPoint,
    IntentPrediction, IntentPreferences, IntentSample, IntentTrace,
};
pub use intent_model::IntentModel;
pub use piemenu::{PieItem, PieItemKind, PieLayout, PieMenu, PieTheme, RadialMenuStore};
pub use point_pattern::{
    Point2, PointF, PointPatternAnalyzer, PointPatternError, PointPatternMatch, PointsPatternSet,
};
pub use prng::XorShift64;
pub use template_bank::{MatchWorkspace, TemplateBank};
pub use tiptap::{
    EdgeInteractionRecognizer, EdgeSide, EdgeTriggerKind, TipTapContact, TipTapResult,
    TouchPadTipTapRecognizer,
};
pub use turn_evidence::TemplateTurnEvidence;
