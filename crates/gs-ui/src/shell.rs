//! Main GPUI desktop shell: NavigationView, TitleBar, Global Search, and Pie Overlay.

use crate::pages;
use crate::pages::common::{action_btn, badge};
use crate::state::{ActiveTextInput, NavTab, UiState};
use crate::widgets::icons::{IconKind, render_icon};
use crate::widgets::pie_overlay::render_pie_widget;
use gpui::{AnyElement, Context, FocusHandle, Focusable, KeyDownEvent, Render, Window, div, prelude::*, px};
use gs_win32::is_xbox_fullscreen_active;

/// Top-level GPUI window root entity.
pub struct GestureSignShell {
    /// Complete mutable application & daemon state.
    pub state: UiState,
    focus_handle: FocusHandle,
}

impl GestureSignShell {
    /// Creates a new [`GestureSignShell`] with initialized focus handle.
    #[must_use]
    pub fn new(state: UiState, cx: &mut Context<Self>) -> Self {
        Self {
            state,
            focus_handle: cx.focus_handle(),
        }
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if ev.keystroke.key == "escape" && self.state.show_pie_overlay {
            self.state.show_pie_overlay = false;
            cx.notify();
            return;
        }
        let Some(target) = self.state.active_input else {
            return;
        };
        let buf = match target {
            ActiveTextInput::Search => &mut self.state.search_query,
            ActiveTextInput::DraftName => &mut self.state.draft_name,
            ActiveTextInput::BatchIgnored => &mut self.state.batch_ignored_input,
        };
        if ev.keystroke.key == "backspace" {
            buf.pop();
            cx.notify();
            return;
        }
        if let Some(ch) = &ev.keystroke.key_char
            && !ev.keystroke.modifiers.control
            && !ev.keystroke.modifiers.alt
        {
            buf.push_str(ch);
            cx.notify();
        }
    }
}

impl Focusable for GestureSignShell {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

fn nav_icon(tab: NavTab) -> IconKind {
    match tab {
        NavTab::Actions => IconKind::Bolt,
        NavTab::Ignored => IconKind::Ban,
        NavTab::Gestures => IconKind::Gesture,
        NavTab::Library => IconKind::Library,
        NavTab::QuickActions => IconKind::Radial,
        NavTab::TipTapEdges => IconKind::Touch,
        NavTab::IntentLearning => IconKind::Spark,
        NavTab::Options => IconKind::Sliders,
        NavTab::About => IconKind::Info,
    }
}

impl Render for GestureSignShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.state.theme();
        let xbox_active = self.state.config.xbox_big_screen_mode && is_xbox_fullscreen_active();

        let mut nav_col = div()
            .id("sidebar-nav")
            .w(px(216.0))
            .flex_shrink_0()
            .h_full()
            .p(px(12.0))
            .bg(theme.surface)
            .border_r_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .gap(px(5.0))
            .overflow_y_scroll();

        for (idx, &(tab, label_text, _)) in NavTab::all().iter().enumerate() {
            let active = self.state.active_tab == tab;
            let icon_col = if active { theme.accent } else { theme.muted };
            nav_col = nav_col.child(
                div()
                    .id(("nav-tab", idx))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(9.0))
                    .bg(if active { theme.accent_soft } else { theme.surface })
                    .border_1()
                    .border_color(if active { theme.accent } else { theme.surface })
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.card_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.active_tab = tab;
                        this.state.active_input = None;
                        cx.notify();
                    }))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .text_size(px(theme.body_px()))
                    .font_weight(if active {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::MEDIUM
                    })
                    .text_color(theme.text)
                    .child(render_icon(nav_icon(tab), 17.0, icon_col))
                    .child(label_text),
            );
        }

        let page_body: AnyElement = match self.state.active_tab {
            NavTab::Actions => pages::actions::render(self, cx),
            NavTab::Ignored => pages::ignored::render(self, cx),
            NavTab::Gestures => pages::gestures::render(self, cx),
            NavTab::Library => pages::library::render(self, cx),
            NavTab::QuickActions => pages::quick_actions::render(self, cx),
            NavTab::TipTapEdges => pages::tiptap_edges::render(self, cx),
            NavTab::IntentLearning => pages::intent::render(self, cx),
            NavTab::Options => pages::options::render(self, cx),
            NavTab::About => pages::about::render(self, cx),
        };

        let content_scroll = div()
            .id("main-content-scroll")
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .p(px(20.0))
            .overflow_y_scroll()
            .overflow_hidden()
            .child(page_body);

        let body_row = if theme.is_rtl {
            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .child(content_scroll)
                .child(nav_col)
        } else {
            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .child(nav_col)
                .child(content_scroll)
        };

        let mut search_box = div()
            .id("global-search-box")
            .flex_1()
            .min_w(px(160.0))
            .max_w(px(340.0))
            .px(px(14.0))
            .py(px(7.0))
            .rounded(px(999.0))
            .bg(theme.card)
            .border_1()
            .border_color(if self.state.active_input == Some(ActiveTextInput::Search) {
                theme.accent
            } else {
                theme.border
            })
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.state.active_input = Some(ActiveTextInput::Search);
                cx.notify();
            }))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(render_icon(IconKind::Search, 15.0, theme.muted))
                    .child(
                        div()
                            .text_size(px(theme.body_px()))
                            .text_color(if self.state.search_query.is_empty() {
                                theme.muted
                            } else {
                                theme.text
                            })
                            .child(if self.state.search_query.is_empty() {
                                "搜索动作、手势或应用规则...".to_string()
                            } else {
                                self.state.search_query.clone()
                            }),
                    ),
            );
        if !self.state.search_query.is_empty() {
            search_box = search_box.child(
                div()
                    .id("btn-clear-search")
                    .px(px(6.0))
                    .rounded(px(999.0))
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.muted)
                    .hover(|s| s.text_color(theme.text).bg(theme.card_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.search_query.clear();
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .child("×"),
            );
        }

        let title_bar = div()
            .h(px(60.0))
            .px(px(18.0))
            .bg(theme.surface)
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(10.0))
                    .child(render_icon(IconKind::Gesture, 22.0, theme.accent))
                    .child(
                        div()
                            .text_size(px(theme.subhead_px()))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme.text)
                            .child("GestureSign 手势控制"),
                    )
                    .child(badge("鼠标优先 • Rust + GPUI", theme.accent, theme)),
            )
            .child(search_box)
            .child(
                action_btn(
                    "btn-master-rec",
                    if self.state.config.recognition_enabled {
                        "手势识别：已开启"
                    } else {
                        "手势识别：已暂停"
                    },
                    self.state.config.recognition_enabled,
                    theme,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.config.recognition_enabled =
                        !this.state.config.recognition_enabled;
                    this.state.daemon.capture.mode = if this.state.config.recognition_enabled {
                        gs_daemon::CaptureMode::Normal
                    } else {
                        gs_daemon::CaptureMode::UserDisabled
                    };
                    if let Some(tray) = cx.try_global::<crate::tray::SystemTrayHandle>() {
                        tray.set_recognition_enabled(this.state.config.recognition_enabled);
                    }
                    this.state.sync_config();
                    cx.notify();
                })),
            );

        let mut root = div()
            .id("shell-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if !this.state.active_pad_stroke.is_empty() {
                        this.state.finish_active_pad_stroke();
                        cx.notify();
                    }
                }),
            )
            .size_full()
            .bg(theme.bg)
            .text_color(theme.text)
            .flex()
            .flex_col();

        if !xbox_active {
            root = root.child(title_bar);
        }

        root = root.child(body_row);

        if let Some(msg) = &self.state.status_banner {
            root = root.child(
                div()
                    .h(px(42.0))
                    .px(px(16.0))
                    .bg(theme.surface)
                    .border_t_1()
                    .border_color(theme.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.text)
                    .child(msg.clone())
                    .child(
                        action_btn("btn-clear-toast", "关闭", false, theme).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.state.status_banner = None;
                                cx.notify();
                            }),
                        ),
                    ),
            );
        }

        if self.state.show_pie_overlay
            && let Some(menu) = self.state.radial_menus.menus.get(self.state.selected_menu_idx)
        {
            let pie = render_pie_widget(
                "pie-overlay",
                menu,
                self.state.radial_menus.theme,
                self.state.radial_menus.radius,
                self.state.hovered_pie_wedge,
                theme,
                cx,
            );
            root = root.child(
                div()
                    .id("pie-modal-backdrop")
                    .absolute()
                    .inset_0()
                    .bg(gpui::rgba(0x0000_0094))
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.show_pie_overlay = false;
                        cx.notify();
                    }))
                    .child(pie),
            );
        }

        root
    }
}
