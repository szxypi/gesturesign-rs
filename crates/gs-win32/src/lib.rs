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
pub mod display;
pub mod input;
pub mod instance;
pub mod ipc;
pub mod mouse_hook;
pub mod pie;
pub mod trail_overlay;
pub mod window;

pub use actuator::Win32Actuator;
pub use display::{
    DisplayMetrics, ensure_process_dpi_aware, ensure_thread_per_monitor_dpi,
    invalidate_display_cache, monitor_metrics_at, monotonic_ms, refresh_to_hud_interval_ms,
    scale_logical_px,
};
pub use input::{
    RawInputEvent, replay_mouse_click, reset_mouse_hook_state, set_mouse_hook_runtime,
    start_input_hooks, start_input_hooks_notified, stop_input_hooks,
};
pub use instance::{
    SingleInstance, SingleInstanceGuard, acquire_single_instance, forward_to_running_instance,
};
pub use ipc::{
    IPC_PIPE_PATH, IpcCommand, send_ipc_command, send_ipc_command_with_timeout, start_ipc_server,
};
pub use mouse_hook::MouseHookConfig;
pub use trail_overlay::{hide_trail_overlay, update_trail_overlay};
pub use window::{
    HookWindowProbe, activate_visible_app_window, focus_root_window_at_point,
    foreground_window_context, is_desktop_surface, is_protected_shell_surface,
    is_xbox_fullscreen_active, window_context_at_point, window_context_for_hook,
};
