//! Main GPUI desktop shell: NavigationView, TitleBar, Global Search, and Pie Overlay.

use crate::pages;
use crate::pages::common::{action_btn, danger_btn};
use crate::state::{ActiveTextInput, NavTab, UiState};
use crate::widgets::icons::{IconKind, render_icon};
use crate::widgets::pie_overlay::render_pie_widget;
use crate::widgets::scroll::{ScrollArea, focus_target, reveal_focus};
use gpui::{
    AnyElement, Context, FocusHandle, Focusable, KeyDownEvent, MouseButton, Render, Window, div,
    prelude::*, px,
};
use gs_win32::is_xbox_fullscreen_active;

mod text_input;

/// Top-level GPUI window root entity.
pub struct GestureSignShell {
    pub state: UiState,
    focus_handle: FocusHandle,
    editor: text_input::Editor,
    pub compact: bool,
    pub wide: bool,
    pub viewport_height: f32,
    pub show_app_editor: bool,
    pub show_ignored_presets: bool,
    pub detail_anchor: gpui::ScrollAnchor,
    nav_scroll: ScrollArea,
    content_scroll: ScrollArea,
    pub action_scroll: ScrollArea,
    pub gesture_scroll: ScrollArea,
    pub pie_scroll: ScrollArea,
    overlay_scroll: ScrollArea,
    overlay_focus: FocusHandle,
    overlay_origin: Option<FocusHandle>,
    pending_confirmation: Option<(gpui::ElementId, String)>,
}

impl GestureSignShell {
    #[must_use]
    pub fn new(state: UiState, cx: &mut Context<Self>) -> Self {
        let content_scroll = ScrollArea::default();
        Self {
            state,
            focus_handle: cx.focus_handle(),
            editor: text_input::Editor::new(cx),
            compact: false,
            wide: true,
            nav_scroll: ScrollArea::default(),
            viewport_height: 800.,
            show_app_editor: false,
            show_ignored_presets: false,
            detail_anchor: gpui::ScrollAnchor::for_handle(content_scroll.handle.clone()),
            content_scroll,
            action_scroll: ScrollArea::default(),
            gesture_scroll: ScrollArea::default(),
            pie_scroll: ScrollArea::default(),
            overlay_scroll: ScrollArea::default(),
            overlay_focus: cx.focus_handle(),
            overlay_origin: None,
            pending_confirmation: None,
        }
    }

    pub fn new_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_confirmation();
        self.state.search_query.clear();
        self.action_scroll.reset();
        if self.state.create_new_action() {
            self.focus_input(ActiveTextInput::ActionName, window, cx);
        }
    }

    pub fn navigate(&mut self, tab: NavTab) {
        if self.state.active_tab == NavTab::Actions && tab != NavTab::Actions {
            self.state.status_banner = None;
        }
        self.state.active_tab = tab;
        self.state.active_input = None;
        self.cancel_confirmation();
        self.content_scroll.reset();
    }

    pub fn cancel_confirmation(&mut self) {
        if let Some((_, prompt)) = self.pending_confirmation.take()
            && self.state.status_banner.as_ref() == Some(&prompt)
        {
            self.state.status_banner = None;
        }
    }

    pub(crate) fn remove_button(
        &self,
        id: impl Into<gpui::ElementId>,
        label: &str,
        subject: String,
        cx: &Context<Self>,
        remove: impl Fn(&mut Self) + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        self.confirm_button(
            id,
            format!("确定删除{subject}？按 Esc 取消。"),
            |id, armed| {
                danger_btn(
                    id,
                    if armed { "确认删除" } else { label },
                    self.state.theme(),
                )
                .aria_description(subject)
            },
            cx,
            remove,
        )
    }

    /// A second activation confirms the same target. Escape and outside clicks cancel.
    pub(crate) fn confirm_button(
        &self,
        id: impl Into<gpui::ElementId>,
        prompt: String,
        render: impl FnOnce(gpui::ElementId, bool) -> gpui::Stateful<gpui::Div>,
        cx: &Context<Self>,
        apply: impl Fn(&mut Self) + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        let id = id.into();
        let armed = self
            .pending_confirmation
            .as_ref()
            .is_some_and(|(pending, msg)| *pending == id && msg == &prompt)
            && self.state.status_banner.as_ref() == Some(&prompt);
        render(id.clone(), armed)
            .when(armed, |el| {
                el.on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.cancel_confirmation();
                    cx.notify();
                }))
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.cancel_confirmation();
                if armed {
                    apply(this);
                } else {
                    this.pending_confirmation = Some((id.clone(), prompt.clone()));
                    this.state.status_banner = Some(prompt.clone());
                    window.on_next_frame(reveal_focus);
                }
                cx.notify();
            }))
    }

    pub fn open_pie_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self
            .state
            .radial_menus
            .menus
            .get(self.state.selected_menu_idx)
            .is_some_and(|m| !m.items.is_empty())
        {
            self.state.status_banner = Some("请先新增一个轮盘扇区。".into());
            cx.notify();
            return;
        }
        self.overlay_origin = window.focused(cx);
        self.state.show_pie_overlay = true;
        self.state.hovered_pie_wedge = None;
        self.overlay_scroll.reset();
        self.overlay_focus.focus(window, cx);
        cx.notify();
    }

    pub fn close_pie_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.state.show_pie_overlay = false;
        self.state.hovered_pie_wedge = None;
        self.overlay_origin
            .take()
            .as_ref()
            .unwrap_or(&self.focus_handle)
            .focus(window, cx);
        window.on_next_frame(reveal_focus);
        cx.notify();
    }

    fn commit_cmd_text_field(&mut self, target: ActiveTextInput, value: String) {
        use gs_plugins::catalog::{HotKeySettings, parse_settings};
        let Some(cmd) = self.state.selected_command_mut() else {
            return;
        };
        match target {
            ActiveTextInput::CmdName => {
                cmd.name = value;
            }
            ActiveTextInput::CmdHotKey => {
                let mut parsed = HotKeySettings::parse_shortcut(&value);
                parsed.send_by_keybd_event =
                    parse_settings::<HotKeySettings>(cmd).send_by_keybd_event;
                if let Ok(json) = serde_json::to_string(&parsed) {
                    cmd.command_settings = json;
                }
            }
            ActiveTextInput::CmdLaunchPath => {
                let mut s = pages::actions_commands::launch_settings(cmd);
                s.path = value;
                if let Ok(json) = serde_json::to_string(&s) {
                    cmd.command_settings = json;
                }
            }
            ActiveTextInput::CmdLaunchArgs => {
                let mut s = pages::actions_commands::launch_settings(cmd);
                s.arguments = value;
                if let Ok(json) = serde_json::to_string(&s) {
                    cmd.command_settings = json;
                }
            }
            ActiveTextInput::CmdScript => {
                let mut s = pages::actions_commands::script_settings(cmd);
                s.command = value;
                if let Ok(json) = serde_json::to_string(&s) {
                    cmd.command_settings = json;
                }
            }
            ActiveTextInput::CmdScriptArgs => {
                let mut s = pages::actions_commands::script_settings(cmd);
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
            ActiveTextInput::CmdLaunchPath => pages::actions_commands::launch_settings(cmd).path,
            ActiveTextInput::CmdLaunchArgs => {
                pages::actions_commands::launch_settings(cmd).arguments
            }
            ActiveTextInput::CmdScript => pages::actions_commands::script_settings(cmd).command,
            ActiveTextInput::CmdScriptArgs => {
                pages::actions_commands::script_settings(cmd).arguments
            }
            ActiveTextInput::CmdText => cmd.command_settings.clone(),
            _ => return None,
        })
    }

    fn handle_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .state
            .active_input
            .is_some_and(|field| self.editor.is_composing(field, cx))
        {
            // Candidate selection, cancellation and editing belong to the IME.
            return;
        }
        let key = ev.keystroke.key.as_str();
        if key == "tab" {
            self.cancel_confirmation();
            let reverse = ev.keystroke.modifiers.shift;
            if reverse {
                window.focus_prev(cx)
            } else {
                window.focus_next(cx)
            }
            if self.state.show_pie_overlay && !self.overlay_focus.contains_focused(window, cx) {
                if reverse {
                    self.focus_handle.focus(window, cx);
                    window.focus_prev(cx);
                } else {
                    self.overlay_focus.focus(window, cx);
                    window.focus_next(cx);
                }
            }
            reveal_focus(window, cx);
            window.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.state.show_pie_overlay {
            if key == "escape" {
                self.close_pie_preview(window, cx);
            }
            return;
        }
        if ev.keystroke.modifiers.control
            && key.eq_ignore_ascii_case("f")
            && matches!(
                self.state.active_tab,
                NavTab::Actions | NavTab::Gestures | NavTab::Ignored
            )
            && !(self.state.config.xbox_big_screen_mode && is_xbox_fullscreen_active())
        {
            self.focus_input(ActiveTextInput::Search, window, cx);
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.pending_confirmation.is_some() {
            self.cancel_confirmation();
            cx.notify();
            return;
        }
        let Some(target) = self.state.active_input else {
            return;
        };
        if matches!(key, "enter" | "escape") {
            let save = !matches!(
                target,
                ActiveTextInput::Search
                    | ActiveTextInput::DraftName
                    | ActiveTextInput::BatchIgnored
            );
            if save && self.state.sync_apps() {
                let app = self.state.apps.rules.get(self.state.selected_app_idx);
                let message = match app {
                    Some(rule) if !rule.is_enabled => "编辑内容已保存。此应用规则已停用。",
                    Some(rule) if UiState::validate_app_match(rule).is_some() => {
                        "编辑内容已保存。规则未生效，请修正匹配条件。"
                    }
                    _ => "已保存编辑内容",
                };
                self.state.status_banner = Some(message.into());
            }
            if save || key == "escape" {
                self.focus_handle.focus(window, cx);
                self.state.active_input = None;
                cx.notify();
            }
            window.prevent_default();
            cx.stop_propagation();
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_input_focus(window, cx);
        self.state.system_dark = matches!(
            window.appearance(),
            gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark
        );
        let theme = self.state.theme();
        self.viewport_height = f32::from(window.viewport_size().height);
        self.compact = f32::from(window.viewport_size().width)
            < if theme.large_controls { 1080. } else { 960. };
        self.wide = f32::from(window.viewport_size().width) >= 1160.;
        let narrow = f32::from(window.viewport_size().width) < 880.;
        let rail_fg = theme.rail_text();
        let rail_accent = theme.rail_accent();
        let xbox_active = self.state.config.xbox_big_screen_mode && is_xbox_fullscreen_active();

        let mut nav_col = self
            .nav_scroll
            .pane("sidebar-nav")
            .size_full()
            .pl(px(if narrow { 8. } else { 12. }))
            .pr(px(16.))
            .pb(px(12.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .h(px(72.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pl(px(if narrow { 2. } else { 6. }))
                    .text_size(px(if narrow { 15. } else { 17. }))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(gpui::white())
                    .child(render_icon(IconKind::Gesture, 24., rail_accent))
                    .child(if narrow {
                        "GestureSign"
                    } else {
                        "GestureSign RS"
                    }),
            );
        for (idx, &(tab, label, _)) in NavTab::all().iter().enumerate() {
            if idx == 4 || idx == 7 {
                nav_col = nav_col.child(
                    div()
                        .mx(px(8.))
                        .my(px(8.))
                        .h(px(1.))
                        .flex_shrink_0()
                        .bg(theme.rail_selected()),
                );
            }
            let active = self.state.active_tab == tab;
            nav_col = nav_col.child(
                focus_target(("nav-tab", idx))
                    .role(gpui::Role::Button)
                    .aria_label(label)
                    .aria_selected(active)
                    .focus_visible(|s| s.border_color(rail_accent).bg(theme.rail_selected()))
                    .h(px(if theme.large_controls { 48. } else { 42. }))
                    .flex_shrink_0()
                    .px(px(if narrow { 8. } else { 12. }))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(if active && theme.is_dark {
                        theme.accent
                    } else {
                        gpui::transparent_black().into()
                    })
                    .bg(if active {
                        theme.rail_selected()
                    } else {
                        theme.rail()
                    })
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.rail_selected()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.navigate(tab);
                        cx.notify();
                    }))
                    .flex()
                    .items_center()
                    .gap(px(if narrow { 8. } else { 12. }))
                    .text_size(px(theme.body_px()))
                    .font_weight(if active {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::MEDIUM
                    })
                    .text_color(if active {
                        gpui::white().into()
                    } else {
                        rail_fg
                    })
                    .child(render_icon(
                        nav_icon(tab),
                        18.,
                        if active { rail_accent } else { rail_fg },
                    ))
                    .child(label),
            );
        }
        let nav_panel = div()
            .w(px(if narrow { 156. } else { 200. }))
            .flex_shrink_0()
            .h_full()
            .min_h(px(0.))
            .bg(theme.rail())
            .relative()
            .child(nav_col)
            .child(
                self.nav_scroll
                    .bar("nav-scrollbar", theme.rail_text(), theme.rail_accent()),
            );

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

        let content_scroll = self
            .content_scroll
            .pane("main-content-scroll")
            .size_full()
            .p(px(if narrow { 16. } else { 28. }))
            .child(page_body);

        let content_panel = div()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .h_full()
            .relative()
            .child(content_scroll)
            .child(
                self.content_scroll
                    .bar("content-scrollbar", theme.muted, theme.accent),
            );

        let search_hint = match self.state.active_tab {
            NavTab::Actions => Some("搜索应用、动作或手势"),
            NavTab::Ignored => Some("搜索忽略规则"),
            NavTab::Gestures => Some("搜索手势名称"),
            _ => None,
        };
        let enabled = self.state.config.recognition_enabled;
        let title_bar = div()
            .h(px(64.))
            .flex_shrink_0()
            .px(px(if narrow { 16. } else { 28. }))
            .bg(theme.card)
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(if let Some(hint) = search_hint {
                let searching = self.state.active_input == Some(ActiveTextInput::Search);
                self.input_box(
                    "global-search-box",
                    ActiveTextInput::Search,
                    hint,
                    &self.state.search_query,
                    cx,
                )
                .aria_keyshortcuts("Control+F")
                .flex_1()
                .min_w(px(0.))
                .max_w(px(392.))
                .h(px(38.))
                .px(px(12.))
                .rounded(px(8.))
                .bg(if searching { theme.card } else { theme.bg })
                .border_1()
                .border_color(if searching {
                    theme.accent
                } else {
                    theme.border
                })
                .flex()
                .items_center()
                .gap(px(8.))
                .child(render_icon(IconKind::Search, 16., theme.muted))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(theme.body_px()))
                        .text_color(if self.state.search_query.is_empty() {
                            theme.muted
                        } else {
                            theme.text
                        })
                        .child(self.field_text(
                            ActiveTextInput::Search,
                            &self.state.search_query,
                            hint,
                        )),
                )
                .when(!narrow && self.state.search_query.is_empty(), |el| {
                    el.child(
                        div()
                            .text_color(theme.muted)
                            .text_size(px(theme.meta_px()))
                            .child("Ctrl+F"),
                    )
                })
                .when(!self.state.search_query.is_empty(), |el| {
                    el.child(
                        action_btn("btn-clear-search", "清空", false, theme)
                            .px(px(6.))
                            .py(px(2.))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.state.search_query.clear();
                                this.state.active_input = None;
                                this.content_scroll.reset();
                                this.action_scroll.reset();
                                this.gesture_scroll.reset();
                                this.focus_input(ActiveTextInput::Search, w, cx);
                                cx.stop_propagation();
                                cx.notify();
                            })),
                    )
                })
                .into_any_element()
            } else {
                div()
                    .text_color(theme.muted)
                    .text_size(px(theme.body_px()))
                    .child(match self.state.config.mouse_gesture_button {
                        gs_core::MouseButton::Right => "鼠标右键触发",
                        gs_core::MouseButton::Middle => "鼠标中键触发",
                        gs_core::MouseButton::XButton1 => "侧键 1 触发",
                        gs_core::MouseButton::XButton2 => "侧键 2 触发",
                        _ => "鼠标手势",
                    })
                    .into_any_element()
            })
            .child(
                focus_target("btn-master-rec")
                    .role(gpui::Role::Switch)
                    .aria_label("手势识别")
                    .aria_toggled(if enabled {
                        gpui::Toggled::True
                    } else {
                        gpui::Toggled::False
                    })
                    .focus_visible(|s| s.border_color(theme.accent))
                    .border_1()
                    .border_color(theme.card)
                    .rounded(px(8.))
                    .px(px(8.))
                    .py(px(8.))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.bg))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(theme.body_px()))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(if enabled {
                        "手势识别已开启"
                    } else {
                        "手势识别已暂停"
                    })
                    .child(
                        div()
                            .w(px(38.))
                            .h(px(22.))
                            .rounded(px(11.))
                            .relative()
                            .bg(if enabled { theme.success } else { theme.muted })
                            .child(
                                div()
                                    .absolute()
                                    .top(px(3.))
                                    .left(px(if enabled { 19. } else { 3. }))
                                    .size(px(16.))
                                    .rounded_full()
                                    .bg(theme.on_accent()),
                            ),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        let enabled = !this.state.config.recognition_enabled;
                        this.state.config.recognition_enabled = enabled;
                        this.state.daemon.capture.mode = if enabled {
                            gs_daemon::CaptureMode::Normal
                        } else {
                            gs_daemon::CaptureMode::UserDisabled
                        };
                        if let Some(tray) = cx.try_global::<crate::tray::SystemTrayHandle>() {
                            tray.set_recognition_enabled(enabled);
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
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if !this.state.active_pad_stroke.is_empty() {
                        this.state.finish_active_pad_stroke();
                        cx.notify();
                    }
                }),
            )
            .size_full()
            .bg(theme.bg)
            .font_family("Microsoft YaHei UI")
            .text_size(px(theme.body_px()))
            .text_color(theme.text)
            .flex()
            .flex_col();

        let work = div()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .flex()
            .flex_col()
            .when(!xbox_active, |el| el.child(title_bar))
            .child(content_panel);
        let body = div().flex_1().min_h(px(0.)).flex();
        root = root.child(if theme.is_rtl {
            body.child(work).child(nav_panel)
        } else {
            body.child(nav_panel).child(work)
        });

        if let Some(msg) = &self.state.status_banner {
            root = root.child(
                div()
                    .min_h(px(48.0))
                    .flex_shrink_0()
                    .gap(px(12.))
                    .py(px(4.))
                    .px(px(16.0))
                    .bg(theme.surface)
                    .border_t_1()
                    .border_color(theme.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(theme.meta_px()))
                    .text_color(theme.text)
                    .child(
                        div()
                            .id("status-message")
                            .role(gpui::Role::Status)
                            .aria_label(msg.clone())
                            .flex_1()
                            .min_w(px(0.))
                            .max_h(px(68.))
                            .overflow_y_scroll()
                            .child(msg.clone()),
                    )
                    .child(
                        action_btn("btn-clear-toast", "关闭", false, theme).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.cancel_confirmation();
                                this.state.status_banner = None;
                                cx.notify();
                            },
                        )),
                    ),
            );
        }

        if self.state.show_pie_overlay
            && let Some(menu) = self
                .state
                .radial_menus
                .menus
                .get(self.state.selected_menu_idx)
        {
            let pie = render_pie_widget(
                "pie-overlay",
                menu,
                (self.state.radial_menus.theme, theme),
                self.state
                    .radial_menus
                    .radius
                    .max(150.)
                    .min(((self.viewport_height - 156.) / 2.).min(180.)),
                self.state.hovered_pie_wedge,
                &self.overlay_scroll,
                cx,
            );
            root = root.child(
                div()
                    .id("pie-modal-backdrop")
                    .track_focus(&self.overlay_focus)
                    .occlude()
                    .absolute()
                    .inset_0()
                    .bg(gpui::rgba(0x0000_0094))
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(cx.listener(|this, _, window, cx| this.close_pie_preview(window, cx)))
                    .child(pie),
            );
        }

        root
    }
}
