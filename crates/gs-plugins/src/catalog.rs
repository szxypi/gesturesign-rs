//! Typed definitions and settings schemas for every GestureSign V2 plugin.

pub use crate::settings::{
    BrightnessSettings, DelaySettings, HotKeySettings, LaunchAppSettings, MouseActionKind,
    MouseActionSettings, RunCommandSettings, ScriptEngine, VolumeMethod, VolumeSettings,
    parse_settings,
};

/// Strongly-typed identity of every built-in GestureSign V2 plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PluginKind {
    /// Send a keyboard shortcut (`HotKeyPlugin`).
    HotKey,
    /// Hold or release modifier/key (`KeyDownKeyUpPlugin`).
    KeyDownKeyUp,
    /// Type arbitrary text / keystrokes (`SendKeystrokes`).
    SendKeystrokes,
    /// Synthesize mouse clicks, movement, or wheel (`MouseActionsPlugin`).
    MouseActions,
    /// Launch application (`LaunchApp`).
    LaunchApp,
    /// Open file or URL (`OpenFilePlugin`).
    OpenFile,
    /// Launch default web browser (`DefaultBrowser`).
    DefaultBrowser,
    /// Run shell command or script (`RunCommandPlugin` / PowerShell / BAT / Python / AHK).
    RunCommand,
    /// Adjust system volume (`VolumePlugin`).
    Volume,
    /// Adjust display brightness (`ScreenBrightnessPlugin`).
    ScreenBrightness,
    /// Media transport play/pause/next/prev/forward/backward.
    MediaPlay,
    /// Media pause.
    MediaPause,
    /// Media play/pause toggle.
    MediaPlayPause,
    /// Media next track.
    MediaNext,
    /// Media previous track.
    MediaPrevious,
    /// Media fast forward.
    MediaForward,
    /// Media rewind.
    MediaBackward,
    /// Activate target window (`ActivateWindowPlugin`).
    ActivateWindow,
    /// Minimize window (`Minimize`).
    Minimize,
    /// Maximize or restore window (`MaximizeRestore`).
    MaximizeRestore,
    /// Toggle Always-On-Top (`ToggleWindowTopmost`).
    ToggleWindowTopmost,
    /// Switch to next application (`NextApplication`).
    NextApplication,
    /// Switch to previous application (`PreviousApplication`).
    PreviousApplication,
    /// Smart close tab/window (`SmartClose`).
    SmartClose,
    /// Smart new tab (`SmartNewTab`).
    SmartNewTab,
    /// Delay execution (`Delay`).
    Delay,
    /// Show notification toast (`Notifier`).
    Notifier,
    /// Toggle Windows touch keyboard (`TouchKeyboard`).
    TouchKeyboard,
    /// Temporarily pause gesture recognition (`TemporarilyDisable`).
    TemporarilyDisable,
    /// Toggle gesture recognition (`ToggleDisableGestures`).
    ToggleDisableGestures,
    /// Clipboard pattern match (`ClipboardMatch`).
    ClipboardMatch,
    /// Copy selected text (`TextCopyer`).
    TextCopyer,
    /// Send Win32 window message (`SendMessagePlugin`).
    SendMessage,
    /// Multi-step automation workflow (`StepsPlugin`).
    Steps,
    /// Invoke saved library action (`LibraryActionPlugin`).
    LibraryAction,
    /// Unknown third-party plugin class.
    Unknown,
}

impl PluginKind {
    /// Resolves a legacy C# `PluginClass` string into [`PluginKind`].
    #[must_use]
    pub fn from_class_name(plugin_class: &str) -> Self {
        let short = plugin_class.rsplit('.').next().unwrap_or(plugin_class);
        match short {
            "HotKeyPlugin" => Self::HotKey,
            "KeyDownKeyUpPlugin" => Self::KeyDownKeyUp,
            "SendKeystrokes" => Self::SendKeystrokes,
            "MouseActionsPlugin" => Self::MouseActions,
            "LaunchApp" => Self::LaunchApp,
            "OpenFilePlugin" => Self::OpenFile,
            "DefaultBrowser" => Self::DefaultBrowser,
            "RunCommandPlugin" => Self::RunCommand,
            "VolumePlugin" => Self::Volume,
            "ScreenBrightnessPlugin" => Self::ScreenBrightness,
            "MediaPlay" => Self::MediaPlay,
            "MediaPause" => Self::MediaPause,
            "MediaPlayPause" => Self::MediaPlayPause,
            "MediaNext" => Self::MediaNext,
            "MediaPrevious" => Self::MediaPrevious,
            "MediaForward" => Self::MediaForward,
            "MediaBackward" => Self::MediaBackward,
            "ActivateWindowPlugin" => Self::ActivateWindow,
            "Minimize" => Self::Minimize,
            "MaximizeRestore" => Self::MaximizeRestore,
            "ToggleWindowTopmost" => Self::ToggleWindowTopmost,
            "NextApplication" => Self::NextApplication,
            "PreviousApplication" => Self::PreviousApplication,
            "SmartClose" => Self::SmartClose,
            "SmartNewTab" => Self::SmartNewTab,
            "Delay" => Self::Delay,
            "Notifier" => Self::Notifier,
            "TouchKeyboard" => Self::TouchKeyboard,
            "TemporarilyDisable" => Self::TemporarilyDisable,
            "ToggleDisableGestures" => Self::ToggleDisableGestures,
            "ClipboardMatch" => Self::ClipboardMatch,
            "TextCopyer" => Self::TextCopyer,
            "SendMessagePlugin" => Self::SendMessage,
            "StepsPlugin" => Self::Steps,
            "LibraryActionPlugin" => Self::LibraryAction,
            _ => Self::Unknown,
        }
    }

    /// Canonical legacy C# `PluginClass` identifier for `.gsa` compatibility.
    #[must_use]
    pub const fn legacy_class_name(self) -> &'static str {
        match self {
            Self::HotKey => "GestureSign.CorePlugins.HotKey.HotKeyPlugin",
            Self::KeyDownKeyUp => "GestureSign.CorePlugins.KeyDownKeyUp.KeyDownKeyUpPlugin",
            Self::SendKeystrokes => "GestureSign.CorePlugins.SendKeystrokes.SendKeystrokes",
            Self::MouseActions => "GestureSign.CorePlugins.MouseActions.MouseActionsPlugin",
            Self::LaunchApp => "GestureSign.CorePlugins.LaunchApp.LaunchApp",
            Self::OpenFile => "GestureSign.CorePlugins.OpenFile.OpenFilePlugin",
            Self::DefaultBrowser => "GestureSign.CorePlugins.DefaultBrowser",
            Self::RunCommand => "GestureSign.CorePlugins.RunCommand.RunCommandPlugin",
            Self::Volume => "GestureSign.CorePlugins.Volume.VolumePlugin",
            Self::ScreenBrightness => "GestureSign.CorePlugins.ScreenBrightness.ScreenBrightnessPlugin",
            Self::MediaPlay => "GestureSign.CorePlugins.MediaControl.MediaPlay",
            Self::MediaPause => "GestureSign.CorePlugins.MediaControl.MediaPause",
            Self::MediaPlayPause => "GestureSign.CorePlugins.MediaControl.MediaPlayPause",
            Self::MediaNext => "GestureSign.CorePlugins.MediaControl.MediaNext",
            Self::MediaPrevious => "GestureSign.CorePlugins.MediaControl.MediaPrevious",
            Self::MediaForward => "GestureSign.CorePlugins.MediaControl.MediaForward",
            Self::MediaBackward => "GestureSign.CorePlugins.MediaControl.MediaBackward",
            Self::ActivateWindow => "GestureSign.CorePlugins.ActivateWindow.ActivateWindowPlugin",
            Self::Minimize => "GestureSign.CorePlugins.Minimize",
            Self::MaximizeRestore => "GestureSign.CorePlugins.MaximizeRestore",
            Self::ToggleWindowTopmost => "GestureSign.CorePlugins.ToggleWindowTopmost",
            Self::NextApplication => "GestureSign.CorePlugins.NextApplication",
            Self::PreviousApplication => "GestureSign.CorePlugins.PreviousApplication",
            Self::SmartClose => "GestureSign.CorePlugins.SmartClose",
            Self::SmartNewTab => "GestureSign.CorePlugins.SmartNewTab",
            Self::Delay => "GestureSign.CorePlugins.Delay.Delay",
            Self::Notifier => "GestureSign.CorePlugins.Notifier",
            Self::TouchKeyboard => "GestureSign.CorePlugins.TouchKeyboard.TouchKeyboard",
            Self::TemporarilyDisable => "GestureSign.CorePlugins.TemporarilyDisable",
            Self::ToggleDisableGestures => "GestureSign.CorePlugins.ToggleDisableGestures",
            Self::ClipboardMatch => "GestureSign.ExtraPlugins.ClipboardMatch",
            Self::TextCopyer => "GestureSign.ExtraPlugins.TextCopyer",
            Self::SendMessage => "GestureSign.CorePlugins.SendMessage.SendMessagePlugin",
            Self::Steps => "GestureSign.CorePlugins.Steps.StepsPlugin",
            Self::LibraryAction => "GestureSign.CorePlugins.Library.LibraryActionPlugin",
            Self::Unknown => "Unknown",
        }
    }

    /// Returns all standard plugins offered in the UI command picker.
    #[must_use]
    pub fn all_standard() -> &'static [(Self, &'static str)] {
        &[
            (Self::HotKey, "Send Hotkey"),
            (Self::SendKeystrokes, "Send Keystrokes"),
            (Self::MouseActions, "Mouse Action"),
            (Self::LaunchApp, "Launch Application"),
            (Self::OpenFile, "Open File / URL"),
            (Self::DefaultBrowser, "Default Browser"),
            (Self::RunCommand, "Run Command / Script"),
            (Self::Volume, "Volume Control"),
            (Self::ScreenBrightness, "Brightness Control"),
            (Self::MediaPlayPause, "Media Play / Pause"),
            (Self::MediaNext, "Media Next"),
            (Self::MediaPrevious, "Media Previous"),
            (Self::ActivateWindow, "Activate Window"),
            (Self::Minimize, "Minimize Window"),
            (Self::MaximizeRestore, "Maximize / Restore"),
            (Self::ToggleWindowTopmost, "Toggle Always On Top"),
            (Self::NextApplication, "Next Application"),
            (Self::PreviousApplication, "Previous Application"),
            (Self::SmartClose, "Smart Close"),
            (Self::SmartNewTab, "Smart New Tab"),
            (Self::TouchKeyboard, "Toggle Touch Keyboard"),
            (Self::Delay, "Delay"),
            (Self::Notifier, "Show Notification"),
            (Self::ToggleDisableGestures, "Pause / Resume Recognition"),
        ]
    }
}
