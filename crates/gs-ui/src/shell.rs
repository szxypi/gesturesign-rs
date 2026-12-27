//! Main GPUI desktop shell: NavigationView, TitleBar, Global Search, and Pie Overlay.

use crate::pages;
use crate::pages::common::{action_btn, badge};
use crate::state::{ActiveTextInput, NavTab, UiState};
use crate::widgets::icons::{IconKind, render_icon};
use crate::widgets::pie_overlay::render_pie_widget;
use crate::theme::GsTheme;
use gpui::{
    AnyElement, Bounds, Context, FocusHandle, Focusable, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, PaintQuad, Pixels, Render, ScrollHandle, Window, canvas, div, point,
    prelude::*, px, size,
};
use gs_win32::is_xbox_fullscreen_active;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActiveScrollbar {
    Sidebar,
    Content,
}

/// Top-level GPUI window root entity.
pub struct GestureSignShell {
    /// Complete mutable application & daemon state.
    pub state: UiState,
    focus_handle: FocusHandle,
    nav_scroll: ScrollHandle,
    content_scroll: ScrollHandle,
    dragging_scroll: Option<ActiveScrollbar>,
}

impl GestureSignShell {
    /// Creates a new [`GestureSignShell`] with initialized focus handle.
    #[must_use]
    pub fn new(state: UiState, cx: &mut Context<Self>) -> Self {
        Self {
            state,
            focus_handle: cx.focus_handle(),
            nav_scroll: ScrollHandle::new(),
            content_scroll: ScrollHandle::new(),
            dragging_scroll: None,
        }
    }

    fn scroll_handle_for(&self, which: ActiveScrollbar) -> &ScrollHandle {
        match which {
            ActiveScrollbar::Sidebar => &self.nav_scroll,
            ActiveScrollbar::Content => &self.content_scroll,
        }
    }

    fn scroll_from_pointer(&self, which: ActiveScrollbar, window_y: f32) {
        let handle = self.scroll_handle_for(which);
        let bounds = handle.bounds();
        let max_scroll = f32::from(handle.max_offset().y);
        let track_top = f32::from(bounds.origin.y) + 6.0;
        let track_h = (f32::from(bounds.size.height) - 12.0).max(1.0);
        if max_scroll <= 0.5 || track_h <= 1.0 {
            return;
        }
        let ratio = ((window_y - track_top) / track_h).clamp(0.0, 1.0);
        let cur_x = handle.offset().x;
        handle.set_offset(point(cur_x, px(-(ratio * max_scroll))));
    }

    fn render_vertical_scrollbar(
        &self,
        id: &'static str,
        which: ActiveScrollbar,
        theme: GsTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let handle = self.scroll_handle_for(which).clone();
        let active_drag = self.dragging_scroll == Some(which);
        let thumb_color = if active_drag {
            theme.accent
        } else {
            gpui::Rgba {
                a: 0.42,
                ..theme.muted
            }
        };
        let track_color = gpui::Rgba {
            a: 0.08,
            ..theme.muted
        };

        div()
            .id(id)
            .absolute()
            .top(px(6.0))
            .bottom(px(6.0))
            .right(px(3.0))
            .w(px(10.0))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    this.dragging_scroll = Some(which);
                    this.scroll_from_pointer(which, f32::from(ev.position.y));
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    move |_bounds, _window, _cx| {},
                    move |bounds: Bounds<Pixels>, _, window, _cx| {
                        let max_scroll = f32::from(handle.max_offset().y);
                        let viewport_h = f32::from(handle.bounds().size.height);
                        let track_h = f32::from(bounds.size.height);
                        if max_scroll <= 1.0 || viewport_h <= 1.0 || track_h <= 4.0 {
                            return;
                        }
                        let total_h = viewport_h + max_scroll;
                        let thumb_h = ((viewport_h / total_h) * track_h).clamp(28.0, track_h);
                        let scrolled = (-f32::from(handle.offset().y)).clamp(0.0, max_scroll);
                        let thumb_travel = (track_h - thumb_h).max(0.0);
                        let thumb_y =
                            f32::from(bounds.origin.y) + (scrolled / max_scroll) * thumb_travel;
                        let track_x = f32::from(bounds.origin.x) + 2.0;
                        let bar_w = (f32::from(bounds.size.width) - 4.0).max(4.0);

                        let track_bounds = Bounds::new(
                            point(px(track_x), bounds.origin.y),
                            size(px(bar_w), bounds.size.height),
                        );
                        window.paint_quad(PaintQuad {
                            corner_radii: px(bar_w * 0.5).into(),
                            ..gpui::fill(track_bounds, track_color)
                        });

                        let thumb_bounds = Bounds::new(
                            point(px(track_x), px(thumb_y)),
                            size(px(bar_w), px(thumb_h)),
                        );
                        window.paint_quad(PaintQuad {
                            corner_radii: px(bar_w * 0.5).into(),
                            ..gpui::fill(thumb_bounds, thumb_color)
                        });
                    },
                )
                .size_full(),
            )
            .into_any_element()
    }

    fn commit_cmd_text_field(&mut self, target: ActiveTextInput, value: String) {
        use gs_plugins::catalog::{HotKeySettings, LaunchAppSettings, RunCommandSettings, parse_settings};
        let Some(cmd) = self.state.selected_command_mut() else {
            return;
        };
        match target {
            ActiveTextInput::CmdName => {
                cmd.name = value;
            }
            ActiveTextInput::CmdHotKey => {
                let parsed = HotKeySettings::parse_shortcut(&value);
                if let Ok(json) = serde_json::to_string(&parsed) {
                    cmd.command_settings = json;
                }
            }
            ActiveTextInput::CmdLaunchPath => {
                let mut s: LaunchAppSettings = parse_settings(cmd);
                s.path = value;
                if let Ok(json) = serde_json::to_string(&s) {
                    cmd.command_settings = json;
                }
            }
            ActiveTextInput::CmdLaunchArgs => {
                let mut s: LaunchAppSettings = parse_settings(cmd);
                s.arguments = value;
                if let Ok(json) = serde_json::to_string(&s) {
                    cmd.command_settings = json;
                }
            }
            ActiveTextInput::CmdScript => {
                let mut s: RunCommandSettings = parse_settings(cmd);
                s.command = value;
                if let Ok(json) = serde_json::to_string(&s) {
                    cmd.command_settings = json;
                }
            }
            ActiveTextInput::CmdScriptArgs => {
                let mut s: RunCommandSettings = parse_settings(cmd);
                s.arguments = value;
                if let Ok(json) = serde_json::to_string(&s) {
                    cmd.command_settings = json;
                }
            }
            ActiveTextInput::CmdText => {
                cmd.command_settings = value;
            }
            _ => return,
        }
        self.state.save_apps_local();
    }

    fn read_cmd_text_field(&self, target: ActiveTextInput) -> Option<String> {
        use gs_plugins::catalog::{LaunchAppSettings, RunCommandSettings, parse_settings};
        if target == ActiveTextInput::CmdHotKey {
            return Some(self.state.cmd_hotkey_buf.clone());
        }
        let cmd_idx = self.state.selected_cmd_idx?;
        let cmd = self
            .state
            .apps
            .rules
            .get(self.state.selected_app_idx)?
            .actions
            .get(self.state.selected_action_idx)?
            .commands
            .get(cmd_idx)?;
        Some(match target {
            ActiveTextInput::CmdName => cmd.name.clone(),
            ActiveTextInput::CmdLaunchPath => parse_settings::<LaunchAppSettings>(cmd).path,
            ActiveTextInput::CmdLaunchArgs => parse_settings::<LaunchAppSettings>(cmd).arguments,
            ActiveTextInput::CmdScript => parse_settings::<RunCommandSettings>(cmd).command,
            ActiveTextInput::CmdScriptArgs => parse_settings::<RunCommandSettings>(cmd).arguments,
            ActiveTextInput::CmdText => cmd.command_settings.clone(),
            _ => return None,
        })
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if ev.keystroke.key == "escape" && self.state.show_pie_overlay {
            self.state.show_pie_overlay = false;
            cx.notify();
            return;
        }
        if ev.keystroke.key == "escape"
            && (self.state.confirm_delete_app.is_some() || self.state.confirm_delete_action)
        {
            self.state.confirm_delete_app = None;
            self.state.confirm_delete_action = false;
            cx.notify();
            return;
        }
        let Some(target) = self.state.active_input else {
            return;
        };
        let is_cmd_text = matches!(
            target,
            ActiveTextInput::CmdName
                | ActiveTextInput::CmdHotKey
                | ActiveTextInput::CmdLaunchPath
                | ActiveTextInput::CmdLaunchArgs
                | ActiveTextInput::CmdScript
                | ActiveTextInput::CmdScriptArgs
                | ActiveTextInput::CmdText
        );
        let is_app_text = is_cmd_text
            || matches!(
                target,
                ActiveTextInput::AppName | ActiveTextInput::AppMatch | ActiveTextInput::ActionName
            );
        if matches!(ev.keystroke.key.as_str(), "enter" | "escape") {
            if target == ActiveTextInput::CmdHotKey && ev.keystroke.key == "enter" {
                let buf = self.state.cmd_hotkey_buf.clone();
                self.commit_cmd_text_field(target, buf);
            }
            if is_app_text {
                self.state.active_input = None;
                self.state.sync_apps();
                self.state.status_banner = Some("已保存编辑内容".into());
                cx.notify();
                return;
            }
            if ev.keystroke.key == "escape" {
                self.state.active_input = None;
                cx.notify();
                return;
            }
        }

        // Ctrl+V clipboard paste support for all text inputs
        let pasted_text = if ev.keystroke.modifiers.control && ev.keystroke.key.eq_ignore_ascii_case("v") {
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .map(|t| t.replace(['\r', '\n'], " ").trim().to_string())
        } else {
            None
        };

        if is_cmd_text {
            let Some(mut value) = self.read_cmd_text_field(target) else {
                self.state.active_input = None;
                return;
            };
            let mut changed = false;
            if let Some(p) = pasted_text {
                if !p.is_empty() {
                    value.push_str(&p);
                    changed = true;
                }
            } else if ev.keystroke.key == "backspace" {
                changed = value.pop().is_some();
            } else if let Some(ch) = &ev.keystroke.key_char
                && !ev.keystroke.modifiers.control
                && !ev.keystroke.modifiers.alt
                && ch != "\r"
                && ch != "\n"
            {
                value.push_str(ch);
                changed = true;
            }
            if changed {
                if target == ActiveTextInput::CmdHotKey {
                    self.state.cmd_hotkey_buf = value.clone();
                }
                self.commit_cmd_text_field(target, value);
                cx.notify();
            }
            return;
        }

        let selected_app_idx = self.state.selected_app_idx;
        let selected_action_idx = self.state.selected_action_idx;
        let buf: Option<&mut String> = match target {
            ActiveTextInput::Search => Some(&mut self.state.search_query),
            ActiveTextInput::DraftName => Some(&mut self.state.draft_name),
            ActiveTextInput::BatchIgnored => Some(&mut self.state.batch_ignored_input),
            ActiveTextInput::AppName => self
                .state
                .apps
                .rules
                .get_mut(selected_app_idx)
                .map(|r| &mut r.name),
            ActiveTextInput::AppMatch => self
                .state
                .apps
                .rules
                .get_mut(selected_app_idx)
                .map(|r| &mut r.match_string),
            ActiveTextInput::ActionName => self
                .state
                .apps
                .rules
                .get_mut(selected_app_idx)
                .and_then(|r| r.actions.get_mut(selected_action_idx))
                .map(|a| &mut a.name),
            _ => None,
        };
        let Some(buf) = buf else {
            self.state.active_input = None;
            return;
        };
        if let Some(p) = pasted_text {
            if !p.is_empty() {
                buf.push_str(&p);
                if is_app_text {
                    self.state.save_apps_local();
                }
                cx.notify();
            }
            return;
        }
        if ev.keystroke.key == "backspace" {
            buf.pop();
            if is_app_text {
                self.state.save_apps_local();
            }
            cx.notify();
            return;
        }
        if let Some(ch) = &ev.keystroke.key_char
            && !ev.keystroke.modifiers.control
            && !ev.keystroke.modifiers.alt
            && ch != "\r"
            && ch != "\n"
        {
            buf.push_str(ch);
            if is_app_text {
                self.state.save_apps_local();
            }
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
            .w_full()
            .h_full()
            .min_h(px(0.0))
            .p(px(12.0))
            .pr(px(16.0))
            .flex()
            .flex_col()
            .gap(px(5.0))
            .overflow_y_scroll()
            .track_scroll(&self.nav_scroll);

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
                        this.state.confirm_delete_app = None;
                        this.state.confirm_delete_action = false;
                        this.content_scroll.set_offset(point(px(0.0), px(0.0)));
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

        let nav_panel = div()
            .w(px(192.0))
            .flex_shrink_0()
            .h_full()
            .min_h(px(0.0))
            .bg(theme.surface)
            .border_r_1()
            .border_color(theme.border)
            .relative()
            .child(nav_col)
            .child(self.render_vertical_scrollbar("nav-scrollbar", ActiveScrollbar::Sidebar, theme, cx));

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
            .w_full()
            .h_full()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .p(px(20.0))
            .pr(px(24.0))
            .overflow_y_scroll()
            .track_scroll(&self.content_scroll)
            .child(page_body);

        let content_panel = div()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .h_full()
            .relative()
            .child(content_scroll)
            .child(self.render_vertical_scrollbar("content-scrollbar", ActiveScrollbar::Content, theme, cx));

        let body_row = if theme.is_rtl {
            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .child(content_panel)
                .child(nav_panel)
        } else {
            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .child(nav_panel)
                .child(content_panel)
        };

        let mut search_box = div()
            .id("global-search-box")
            .flex_1()
            .min_w(px(120.0))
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
            .min_h(px(60.0))
            .px(px(18.0))
            .py(px(8.0))
            .bg(theme.surface)
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .flex_wrap()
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
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if let Some(which) = this.dragging_scroll {
                    if ev.pressed_button != Some(MouseButton::Left) {
                        this.dragging_scroll = None;
                    } else {
                        this.scroll_from_pointer(which, f32::from(ev.position.y));
                    }
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let mut changed = false;
                    if this.dragging_scroll.take().is_some() {
                        changed = true;
                    }
                    if !this.state.active_pad_stroke.is_empty() {
                        this.state.finish_active_pad_stroke();
                        changed = true;
                    }
                    if changed {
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
