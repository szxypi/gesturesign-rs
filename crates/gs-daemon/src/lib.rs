//! Safe background gesture recognition daemon orchestration (`#![forbid(unsafe_code)]`).
//!
//! Coordinates stroke capture, watchdog timeouts, touchscreen release tracking,
//! TipTap/edge detection, intent-model veto filtering, action resolution, and
//! multi-monitor hint overlay geometry without containing any `unsafe` code.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod capture;
pub mod service;

pub use capture::{
    CaptureMode, CaptureSession, EdgeClickGate, GestureHintLayout, HintRect, TouchScreenReleaseTracker,
};
pub use service::{
    DaemonEvent, DaemonHealth, DaemonState, RecognitionOutcome, is_browser_executable,
};
