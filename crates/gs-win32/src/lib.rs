//! Isolated Win32 FFI adapter for GestureSign V2.
//!
//! All `unsafe` Win32 ABI boundaries (`WH_MOUSE_LL`, `GetRawInputData`,
//! `SendInput`, CoreAudio COM, `Shell_NotifyIconW`, Named Pipes) are confined
//! to this crate so every domain, daemon, and UI crate can enforce
//! `#![forbid(unsafe_code)]`.

#![warn(missing_docs)]

pub mod actuator;
#[cfg(windows)]
mod actuator_win;
pub mod input;
pub mod ipc;
pub mod window;

pub use actuator::Win32Actuator;
pub use input::{
    RawInputEvent, start_input_hooks, start_input_hooks_notified, stop_input_hooks,
};
pub use ipc::{IpcCommand, send_ipc_command, start_ipc_server};
pub use window::{foreground_window_context, is_xbox_fullscreen_active, window_context_at_point};
