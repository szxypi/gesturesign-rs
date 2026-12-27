//! Fluent-inspired Light, Dark, and High-Contrast color themes for GPUI.

use gpui::{Hsla, Rgba, hsla, rgba};
use gs_core::ThemeMode;

/// Semantic palette consumed by every GPUI view and widget.
#[derive(Debug, Clone, Copy)]
pub struct GsTheme {
    /// Whether this theme is dark.
    pub is_dark: bool,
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

    /// Layered Mica dark palette (high WCAG AA contrast, zero neon glare).
    #[must_use]
    pub fn dark(is_rtl: bool, large_controls: bool) -> Self {
        Self {
            is_dark: true,
            is_rtl,
            large_controls,
            bg: rgba(0x0f13_1aff),
            surface: rgba(0x161c_25ff),
            card: rgba(0x1d24_30ff),
            card_hover: rgba(0x262f_3fff),
            border: rgba(0x2d37_48ff),
            accent: rgba(0x38bd_f8ff),
            accent_soft: rgba(0x38bd_f824),
            text: rgba(0xf4f7_fbff),
            muted: rgba(0xa6b5_c9ff),
            success: rgba(0x34d3_99ff),
            warning: rgba(0xfbbf_24ff),
            danger: rgba(0xf871_71ff),
            stroke: hsla(0.54, 0.92, 0.62, 1.0),
        }
    }

    /// Crisp Fluent light porcelain palette (WCAG AA >= 4.5:1 across all badges & text).
    #[must_use]
    pub fn light(is_rtl: bool, large_controls: bool) -> Self {
        Self {
            is_dark: false,
            is_rtl,
            large_controls,
            bg: rgba(0xf1f5_f9ff),
            surface: rgba(0xe9ef_f6ff),
            card: rgba(0xffff_ffff),
            card_hover: rgba(0xe2e8_f0ff),
            border: rgba(0xcbd5_e1ff),
            accent: rgba(0x0066_b8ff),
            accent_soft: rgba(0x0066_b81c),
            text: rgba(0x0f17_2aff),
            muted: rgba(0x4755_69ff),
            success: rgba(0x0478_57ff),
            warning: rgba(0xb453_09ff),
            danger: rgba(0xb91c_1cff),
            stroke: hsla(0.57, 0.95, 0.44, 1.0),
        }
    }

    /// High-contrast accessibility palette.
    #[must_use]
    pub fn high_contrast(is_rtl: bool, large_controls: bool) -> Self {
        Self {
            is_dark: true,
            is_rtl,
            large_controls,
            bg: rgba(0x0000_00ff),
            surface: rgba(0x0a0a_0eff),
            card: rgba(0x1212_18ff),
            card_hover: rgba(0x2026_34ff),
            border: rgba(0xffff_ffff),
            accent: rgba(0x00ff_ffff),
            accent_soft: rgba(0x00ff_ff33),
            text: rgba(0xffff_ffff),
            muted: rgba(0xfef0_8aff),
            success: rgba(0x4ade_80ff),
            warning: rgba(0xfacc_15ff),
            danger: rgba(0xff4d_4dff),
            stroke: hsla(0.16, 1.0, 0.55, 1.0),
        }
    }

    /// Control vertical padding scaled by accessibility mode.
    #[must_use]
    pub const fn control_pad_y(&self) -> f32 {
        if self.large_controls { 10.0 } else { 7.0 }
    }

    /// Secondary metadata / badge / helper text size (strict 14.0px minimum floor).
    #[must_use]
    pub const fn meta_px(&self) -> f32 {
        if self.large_controls { 15.5 } else { 14.0 }
    }

    /// Standard body, control, and label size (14.5px default / 16.0px large).
    #[must_use]
    pub const fn body_px(&self) -> f32 {
        if self.large_controls { 16.0 } else { 14.5 }
    }

    /// Card and detail panel sub-heading size (16.5px default / 18.5px large).
    #[must_use]
    pub const fn subhead_px(&self) -> f32 {
        if self.large_controls { 18.5 } else { 16.5 }
    }

    /// Page title size (21.0px default / 24.0px large).
    #[must_use]
    pub const fn title_px(&self) -> f32 {
        if self.large_controls { 24.0 } else { 21.0 }
    }
}
