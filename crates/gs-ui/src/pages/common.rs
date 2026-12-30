//! Shared layout, actions, selection and status controls.

use crate::theme::GsTheme;
use crate::widgets::scroll::focus_target;
use gpui::{AnyElement, BoxShadow, Div, Rgba, Stateful, div, hsla, point, prelude::*, px};

/// Creates a primary elevated surface panel with soft directional shadow and hairline border.
#[must_use]
pub fn card(theme: GsTheme) -> Div {
    let shadow_alpha = if theme.is_dark { 0.18 } else { 0.05 };
    div()
        .p(px(20.0))
        .rounded(px(12.0))
        .bg(theme.card)
        .border_1()
        .border_color(theme.border)
        .shadow(vec![BoxShadow {
            color: hsla(0.61, 0.35, 0.04, shadow_alpha),
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(8.0),
            spread_radius: px(0.0),
            inset: false,
        }])
}

#[must_use]
pub fn action_btn(
    id: impl Into<gpui::ElementId>,
    label: impl Into<String>,
    primary: bool,
    theme: GsTheme,
) -> Stateful<Div> {
    let label = label.into();
    focus_target(id)
        .role(gpui::Role::Button)
        .aria_label(label.clone())
        .focus_visible(|s| {
            s.border_color(theme.text).shadow(vec![BoxShadow {
                color: theme.text.into(),
                offset: point(px(0.), px(0.)),
                blur_radius: px(0.),
                spread_radius: px(1.),
                inset: false,
            }])
        })
        .px(px(12.0))
        .py(px(theme.control_pad_y()))
        .rounded(px(7.0))
        .bg(if primary { theme.accent } else { theme.card })
        .border_1()
        .border_color(if primary { theme.accent } else { theme.border })
        .text_size(px(theme.body_px()))
        .font_weight(if primary {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::MEDIUM
        })
        .text_color(if primary {
            theme.on_accent()
        } else {
            theme.text
        })
        .cursor_pointer()
        .hover(|s| {
            if primary {
                s.opacity(0.90)
            } else {
                s.bg(theme.card_hover).border_color(theme.accent)
            }
        })
        .active(|s| s.opacity(0.78))
        .flex()
        .flex_shrink_0()
        .whitespace_nowrap()
        .items_center()
        .justify_center()
        .child(label)
}

/// A selection within a filter or setting. Reserve solid fills for the main action.
pub fn choice(
    id: impl Into<gpui::ElementId>,
    label: impl Into<String>,
    selected: bool,
    theme: GsTheme,
) -> Stateful<Div> {
    action_btn(id, label, false, theme)
        .aria_toggled(if selected {
            gpui::Toggled::True
        } else {
            gpui::Toggled::False
        })
        .bg(if selected {
            theme.accent_soft
        } else {
            theme.card
        })
        .border_color(if selected { theme.accent } else { theme.border })
        .text_color(if selected { theme.accent } else { theme.text })
}

/// Creates a destructive / danger button with semantic danger tint & clear hover cue.
#[must_use]
pub fn danger_btn(
    id: impl Into<gpui::ElementId>,
    label: impl Into<String>,
    theme: GsTheme,
) -> Stateful<Div> {
    action_btn(id, label, false, theme)
        .text_color(theme.danger)
        .border_color(theme.card)
}

#[must_use]
pub fn badge(text: impl Into<String>, color: Rgba, theme: GsTheme) -> AnyElement {
    div()
        .px(px(6.0))
        .py(px(2.0))
        .rounded(px(5.0))
        .bg(if color == theme.accent {
            theme.accent_soft
        } else {
            theme.surface
        })
        .flex_shrink_0()
        .whitespace_nowrap()
        .text_size(px(theme.meta_px()))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(color)
        .child(text.into())
        .into_any_element()
}

#[must_use]
pub fn toggle_row(
    id: impl Into<gpui::ElementId>,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    enabled: bool,
    theme: GsTheme,
) -> Stateful<Div> {
    let title = title.into();
    let subtitle = subtitle.into();
    let pill_bg = if enabled { theme.accent } else { theme.muted };
    let knob_offset = if enabled { 22.0 } else { 3.0 };
    focus_target(id)
        .role(gpui::Role::Switch)
        .aria_label(title.clone())
        .aria_description(subtitle.clone())
        .aria_toggled(if enabled {
            gpui::Toggled::True
        } else {
            gpui::Toggled::False
        })
        .focus_visible(|s| s.border_color(theme.accent))
        .min_w(px(260.0))
        .px(px(14.0))
        .py(px(12.0))
        .rounded(px(10.0))
        .bg(theme.card)
        .border_1()
        .border_color(theme.border)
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
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(theme.meta_px()))
                        .text_color(theme.muted)
                        .child(subtitle),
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

#[must_use]
pub fn section_header(
    title: impl Into<String>,
    subtitle: impl Into<String>,
    theme: GsTheme,
) -> AnyElement {
    div()
        .min_w(px(0.0))
        .max_w_full()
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
