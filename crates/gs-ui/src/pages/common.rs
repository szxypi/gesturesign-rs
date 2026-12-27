//! Shared Fluent-styled GPUI UI primitives with strict `>= 14px` typographic floor.

use crate::theme::GsTheme;
use gpui::{AnyElement, BoxShadow, Div, Rgba, Stateful, div, hsla, point, prelude::*, px};

/// Creates a primary elevated surface panel with soft directional shadow and hairline border.
#[must_use]
pub fn card(theme: GsTheme) -> Div {
    let shadow_alpha = if theme.is_dark { 0.28 } else { 0.07 };
    div()
        .p(px(16.0))
        .rounded(px(12.0))
        .bg(theme.card)
        .border_1()
        .border_color(theme.border)
        .shadow(vec![BoxShadow {
            color: hsla(0.61, 0.35, 0.04, shadow_alpha),
            offset: point(px(0.0), px(4.0)),
            blur_radius: px(14.0),
            spread_radius: px(0.0),
            inset: false,
        }])
}

/// Creates a clickable primary or subtle secondary button (`>= 14.5px` body text).
#[must_use]
pub fn action_btn(
    id: impl Into<gpui::ElementId>,
    label: impl Into<String>,
    primary: bool,
    theme: GsTheme,
) -> Stateful<Div> {
    let bg = if primary { theme.accent_soft } else { theme.surface };
    let border = if primary { theme.accent } else { theme.border };
    div()
        .id(id)
        .px(px(14.0))
        .py(px(theme.control_pad_y()))
        .rounded(px(8.0))
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_size(px(theme.body_px()))
        .font_weight(if primary {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::MEDIUM
        })
        .text_color(theme.text)
        .cursor_pointer()
        .hover(|s| s.bg(theme.card_hover).border_color(theme.accent))
        .active(|s| s.bg(theme.accent_soft))
        .flex()
        .flex_shrink_0()
        .whitespace_nowrap()
        .items_center()
        .justify_center()
        .child(label.into())
}

/// Creates a destructive / danger button with semantic danger tint & clear hover cue.
#[must_use]
pub fn danger_btn(
    id: impl Into<gpui::ElementId>,
    label: impl Into<String>,
    theme: GsTheme,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(px(13.0))
        .py(px(theme.control_pad_y()))
        .rounded(px(8.0))
        .bg(theme.surface)
        .border_1()
        .border_color(theme.danger)
        .text_size(px(theme.body_px()))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme.danger)
        .cursor_pointer()
        .hover(|s| s.bg(theme.card_hover))
        .flex()
        .flex_shrink_0()
        .whitespace_nowrap()
        .items_center()
        .justify_center()
        .child(label.into())
}

/// Creates a status/category pill badge (`>= 14.0px` accessible label).
#[must_use]
pub fn badge(text: impl Into<String>, color: Rgba, theme: GsTheme) -> AnyElement {
    div()
        .px(px(10.0))
        .py(px(3.0))
        .rounded(px(999.0))
        .bg(theme.surface)
        .border_1()
        .border_color(color)
        .flex_shrink_0()
        .whitespace_nowrap()
        .text_size(px(theme.meta_px()))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(color)
        .child(text.into())
        .into_any_element()
}

/// Renders a labeled boolean switch row (`14.5px` title + `14.0px` description).
#[must_use]
pub fn toggle_row(
    id: impl Into<gpui::ElementId>,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    enabled: bool,
    theme: GsTheme,
) -> Stateful<Div> {
    let pill_bg = if enabled { theme.accent } else { theme.border };
    let knob_offset = if enabled { 22.0 } else { 3.0 };
    div()
        .id(id)
        .min_w(px(260.0))
        .px(px(14.0))
        .py(px(12.0))
        .rounded(px(10.0))
        .bg(theme.surface)
        .border_1()
        .border_color(if enabled { theme.accent } else { theme.border })
        .flex()
        .items_center()
        .justify_between()
        .gap(px(14.0))
        .cursor_pointer()
        .hover(|s| s.bg(theme.card_hover))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .text_size(px(theme.body_px()))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text)
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_size(px(theme.meta_px()))
                        .text_color(theme.muted)
                        .child(subtitle.into()),
                ),
        )
        .child(
            div()
                .w(px(44.0))
                .h(px(24.0))
                .rounded(px(12.0))
                .flex_shrink_0()
                .bg(pill_bg)
                .relative()
                .child(
                    div()
                        .absolute()
                        .top(px(3.0))
                        .left(px(knob_offset))
                        .w(px(18.0))
                        .h(px(18.0))
                        .rounded(px(9.0))
                        .bg(if theme.is_dark { theme.bg } else { theme.card }),
                ),
        )
}

/// Section header with clear typographic hierarchy (`21px` title + `14px` subtitle).
#[must_use]
pub fn section_header(
    title: impl Into<String>,
    subtitle: impl Into<String>,
    theme: GsTheme,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .text_size(px(theme.title_px()))
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(theme.text)
                .child(title.into()),
        )
        .child(
            div()
                .text_size(px(theme.meta_px()))
                .text_color(theme.muted)
                .child(subtitle.into()),
        )
        .into_any_element()
}

/// Informative empty state panel teaching next action (`>= 14px` typography).
#[must_use]
pub fn empty_state(
    title: impl Into<String>,
    hint: impl Into<String>,
    theme: GsTheme,
) -> AnyElement {
    div()
        .p(px(20.0))
        .rounded(px(10.0))
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(theme.subhead_px()))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child(title.into()),
        )
        .child(
            div()
                .text_size(px(theme.meta_px()))
                .text_color(theme.muted)
                .child(hint.into()),
        )
        .into_any_element()
}
