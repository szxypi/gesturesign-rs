//! Semantic colors and typography for the desktop workspace.

use gpui::{Hsla, Rgba};
use gs_core::ThemeMode;

/// Semantic palette consumed by every GPUI view and widget.
#[derive(Debug, Clone, Copy)]
pub struct GsTheme {
    /// Whether this theme is dark.
    pub is_dark: bool,
    /// High contrast overrides all user-selected pie palettes.
    pub high_contrast: bool,
    /// Right-to-left layout flag.
    pub is_rtl: bool,
    /// Accessibility large controls multiplier.
    pub large_controls: bool,
    /// Main window backdrop.
    pub bg: Rgba,
    /// Elevated sidebar / panel surface.
    pub surface: Rgba,
    /// Card surface.
    pub card: Rgba,
    /// Hover / selected item surface.
    pub card_hover: Rgba,
    /// Hairline border.
    pub border: Rgba,
    /// Primary accent color.
    pub accent: Rgba,
    /// Subtle accent tint.
    pub accent_soft: Rgba,
    /// Primary foreground text.
    pub text: Rgba,
    /// Secondary muted text.
    pub muted: Rgba,
    /// Success badge color.
    pub success: Rgba,
    /// Warning badge color.
    pub warning: Rgba,
    /// Danger / error color.
    pub danger: Rgba,
    /// Gesture stroke highlight color.
    pub stroke: Hsla,
}

impl GsTheme {
    /// Builds a [`GsTheme`] for `mode`, `is_rtl`, and `large_controls`.
    #[must_use]
    pub fn from_mode(mode: ThemeMode, is_rtl: bool, large_controls: bool) -> Self {
        match mode {
            ThemeMode::Light | ThemeMode::System => Self::light(is_rtl, large_controls),
            ThemeMode::HighContrast => Self::high_contrast(is_rtl, large_controls),
            ThemeMode::Dark => Self::dark(is_rtl, large_controls),
        }
    }

    #[must_use]
    pub fn dark(is_rtl: bool, large_controls: bool) -> Self {
        Self {
            is_dark: true,
            high_contrast: false,
            is_rtl,
            large_controls,
            bg: gpui::rgb(0x171621),
            surface: gpui::rgb(0x22212f),
            card: gpui::rgb(0x2a2939),
            card_hover: gpui::rgb(0x39374b),
            border: gpui::rgb(0x49475e),
            accent: gpui::rgb(0xc0b3ff),
            accent_soft: gpui::rgb(0x40375e),
            text: gpui::rgb(0xf6f4ff),
            muted: gpui::rgb(0xc2bfd2),
            success: gpui::rgb(0x75dfbd),
            warning: gpui::rgb(0xffcd83),
            danger: gpui::rgb(0xff999f),
            stroke: gpui::rgb(0xc0b3ff).into(),
        }
    }

    #[must_use]
    pub fn light(is_rtl: bool, large_controls: bool) -> Self {
        Self {
            is_dark: false,
            high_contrast: false,
            is_rtl,
            large_controls,
            bg: gpui::rgb(0xf5f5fa),
            surface: gpui::rgb(0xf0eff7),
            card: gpui::rgb(0xffffff),
            card_hover: gpui::rgb(0xe8e6f3),
            border: gpui::rgb(0xdbdae6),
            accent: gpui::rgb(0x5945b5),
            accent_soft: gpui::rgb(0xece8ff),
            text: gpui::rgb(0x242238),
            muted: gpui::rgb(0x605e73),
            success: gpui::rgb(0x126d54),
            warning: gpui::rgb(0x904b07),
            danger: gpui::rgb(0xae3044),
            stroke: gpui::rgb(0x5945b5).into(),
        }
    }

    /// High-contrast accessibility palette.
    #[must_use]
    pub fn high_contrast(is_rtl: bool, large_controls: bool) -> Self {
        Self {
            is_dark: true,
            high_contrast: true,
            is_rtl,
            large_controls,
            bg: gpui::rgb(0x000000),
            surface: gpui::rgb(0x080812),
            card: gpui::rgb(0x090910),
            card_hover: gpui::rgb(0x192337),
            border: gpui::rgb(0xffffff),
            accent: gpui::rgb(0x55f4ff),
            accent_soft: gpui::rgb(0x00353c),
            text: gpui::rgb(0xffffff),
            muted: gpui::rgb(0xfff3ac),
            success: gpui::rgb(0x73f3b7),
            warning: gpui::rgb(0xffd371),
            danger: gpui::rgb(0xff9b9b),
            stroke: gpui::rgb(0x55f4ff).into(),
        }
    }

    pub fn on_accent(self) -> Rgba {
        if self.is_dark { self.bg } else { self.card }
    }

    pub fn rail(self) -> Rgba {
        if self.is_dark {
            self.bg
        } else {
            gpui::rgb(0x29253f)
        }
    }

    pub fn rail_selected(self) -> Rgba {
        if self.is_dark {
            self.accent_soft
        } else {
            gpui::rgb(0x50476f)
        }
    }

    pub fn rail_text(self) -> Rgba {
        if self.is_dark {
            self.text
        } else {
            gpui::rgb(0xe3dff4)
        }
    }

    pub fn rail_accent(self) -> Rgba {
        if self.is_dark {
            self.accent
        } else {
            gpui::rgb(0xc7bbff)
        }
    }

    pub const fn control_pad_y(&self) -> f32 {
        if self.large_controls { 8.0 } else { 6.0 }
    }

    pub const fn meta_px(&self) -> f32 {
        if self.large_controls { 15.0 } else { 14.0 }
    }

    pub const fn body_px(&self) -> f32 {
        if self.large_controls { 16.0 } else { 14.0 }
    }

    pub const fn subhead_px(&self) -> f32 {
        if self.large_controls { 19.0 } else { 17.0 }
    }

    pub const fn title_px(&self) -> f32 {
        if self.large_controls { 26.0 } else { 24.0 }
    }
}
