//! Typed command catalog, JSON settings parser, condition evaluator, and
//! platform-agnostic command execution for GestureSign V2 plugins.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod catalog;
pub mod executor;
pub mod settings;

pub use catalog::PluginKind;
pub use executor::{CommandContext, ExecutionReport, PlatformActuator, execute_command_chain};
pub use settings::{
    BrightnessSettings, DelaySettings, HotKeySettings, LaunchAppSettings, MouseActionKind,
    MouseActionSettings, RunCommandSettings, ScriptEngine, VolumeMethod, VolumeSettings,
};
