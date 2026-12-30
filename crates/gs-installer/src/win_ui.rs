//! Native GPUI installer wizard UI (zero PowerShell child windows, uses EXE's embedded icon).

use std::path::PathBuf;

/// User choices collected from the interactive install wizard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WizardOptions {
    pub install_dir: String,
    pub desktop_shortcut: bool,
    pub start_menu_shortcut: bool,
    pub launch_after: bool,
}

/// Interactive state machine shared across unit tests and the GPUI window view.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallerStep {
    InstallWizard,
    Installing,
    InstallDone {
        installed_dir: PathBuf,
        exe_path: PathBuf,
    },
    UninstallConfirm,
    Uninstalling,
    UninstallDone {
        self_delete: bool,
        install_dir: PathBuf,
    },
    FatalError {
        title: String,
        message: String,
    },
}

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone)]
pub struct InstallerState {
    pub step: InstallerStep,
    pub install_dir: String,
    pub editing_path: bool,
    pub desktop_shortcut: bool,
    pub start_menu_shortcut: bool,
    pub launch_after: bool,
    pub inline_error: Option<String>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl InstallerState {
    #[must_use]
    pub fn new_install(default_dir: PathBuf) -> Self {
        Self {
            step: InstallerStep::InstallWizard,
            install_dir: default_dir.to_string_lossy().into_owned(),
            editing_path: false,
            desktop_shortcut: true,
            start_menu_shortcut: true,
            launch_after: true,
            inline_error: None,
        }
    }

    #[must_use]
    pub fn new_uninstall(install_dir: PathBuf) -> Self {
        let dir_str = install_dir.to_string_lossy().into_owned();
        Self {
            step: InstallerStep::UninstallConfirm,
            install_dir: dir_str,
            editing_path: false,
            desktop_shortcut: false,
            start_menu_shortcut: false,
            launch_after: false,
            inline_error: None,
        }
    }

    #[must_use]
    pub fn new_error(title: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            step: InstallerStep::FatalError {
                title: title.into(),
                message: message.into(),
            },
            install_dir: String::new(),
            editing_path: false,
            desktop_shortcut: false,
            start_menu_shortcut: false,
            launch_after: false,
            inline_error: None,
        }
    }

    #[must_use]
    pub fn options(&self) -> WizardOptions {
        WizardOptions {
            install_dir: self.install_dir.trim().to_owned(),
            desktop_shortcut: self.desktop_shortcut,
            start_menu_shortcut: self.start_menu_shortcut,
            launch_after: self.launch_after,
        }
    }
}

#[cfg(windows)]
mod native_gpui {
    use super::{InstallerState, InstallerStep, WizardOptions};
    use crate::win_shell::{launch_installed_app, schedule_self_delete};
    use gpui::{
        Animation, AnimationExt, App, Bounds, Context, Entity, FocusHandle, Focusable,
        KeyDownEvent, PathPromptOptions, Render, TitlebarOptions, Window,
        WindowBackgroundAppearance, WindowBounds, WindowOptions, canvas, div, point, prelude::*,
        px, rgb, size,
    };
    use gs_widgets::{FieldStyle, ScrollArea, TextField, focus_target, reveal_focus};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;

    type InstallFn =
        Arc<dyn Fn(WizardOptions) -> Result<(PathBuf, PathBuf, bool), String> + Send + Sync>;
    type UninstallFn = Arc<dyn Fn() -> Result<bool, String> + Send + Sync>;

    pub fn open_install_window(
        default_dir: PathBuf,
        on_install: impl Fn(WizardOptions) -> Result<(PathBuf, PathBuf, bool), String>
        + Send
        + Sync
        + 'static,
    ) {
        let state = InstallerState::new_install(default_dir);
        let title = concat!("GestureSign RS ", env!("CARGO_PKG_VERSION"), " 安装向导");
        launch_gpui_window(title, 580.0, 500.0, state, Some(Arc::new(on_install)), None);
    }

    pub fn open_uninstall_window(
        install_dir: PathBuf,
        on_uninstall: impl Fn() -> Result<bool, String> + Send + Sync + 'static,
    ) {
        let state = InstallerState::new_uninstall(install_dir);
        let title = concat!("GestureSign RS ", env!("CARGO_PKG_VERSION"), " 卸载");
        launch_gpui_window(
            title,
            540.0,
            340.0,
            state,
            None,
            Some(Arc::new(on_uninstall)),
        );
    }

    pub fn open_error_window(title: &str, message: &str) {
        let state = InstallerState::new_error(title, message);
        launch_gpui_window(title, 520.0, 300.0, state, None, None);
    }

    fn launch_gpui_window(
        title: &str,
        width: f32,
        height: f32,
        state: InstallerState,
        on_install: Option<InstallFn>,
        on_uninstall: Option<UninstallFn>,
    ) {
        let title_owned = title.to_owned();
        let app = gpui_platform::application();
        let mut on_install = Some(on_install);
        let mut on_uninstall = Some(on_uninstall);
        let mut state = Some(state);

        app.run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
            let st = state.take().expect("initial state");
            let inst_cb = on_install.take().flatten();
            let uninst_cb = on_uninstall.take().flatten();
            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(440.), px(260.))),
                    window_background: WindowBackgroundAppearance::Opaque,
                    focus: true,
                    titlebar: Some(TitlebarOptions {
                        title: Some(title_owned.clone().into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |window, cx| {
                    let focus_handle = cx.focus_handle();
                    focus_handle.focus(window, cx);
                    cx.new(|cx| InstallerView {
                        state: st,
                        on_install: inst_cb,
                        on_uninstall: uninst_cb,
                        focus_handle,
                        path: TextField::new(cx, false, |view: &mut InstallerView, value, cx| {
                            view.state.install_dir = value;
                            view.state.inline_error = None;
                            cx.notify();
                        }),
                        body_scroll: ScrollArea::default(),
                    })
                },
            );
            cx.spawn(async move |cx| match opening.await {
                Ok(handle) => {
                    cx.update(|cx| {
                        cx.activate(true);
                        let _ = handle.update(cx, |_, window, _| {
                            window.activate_window();
                        });
                    });
                }
                Err(_) => {
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    }

    struct InstallerView {
        state: InstallerState,
        on_install: Option<InstallFn>,
        on_uninstall: Option<UninstallFn>,
        focus_handle: FocusHandle,
        path: Entity<TextField>,
        body_scroll: ScrollArea,
    }

    impl InstallerView {
        fn trigger_install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            if matches!(
                self.state.step,
                InstallerStep::Installing | InstallerStep::Uninstalling
            ) {
                return;
            }
            let Some(cb) = self.on_install.clone() else {
                return;
            };
            let opts = self.state.options();
            self.state.inline_error = None;
            self.focus_handle.focus(window, cx);
            self.body_scroll.reset();
            self.state.step = InstallerStep::Installing;
            cx.notify();

            cx.spawn(async move |weak, cx| {
                let res = cx
                    .background_executor()
                    .spawn(async move { cb(opts) })
                    .await;
                let _ = weak.update(cx, |view, cx| {
                    view.body_scroll.reset();
                    match res {
                        Ok((dir, exe_path, launched)) => {
                            if launched {
                                cx.quit();
                                return;
                            }
                            view.state.inline_error = None;
                            view.state.step = InstallerStep::InstallDone {
                                installed_dir: dir,
                                exe_path,
                            };
                            cx.notify();
                        }
                        Err(err) => {
                            view.state.step = InstallerStep::InstallWizard;
                            view.state.inline_error = Some(err);
                            cx.notify();
                        }
                    }
                });
            })
            .detach();
        }

        fn trigger_uninstall(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            if matches!(
                self.state.step,
                InstallerStep::Installing | InstallerStep::Uninstalling
            ) {
                return;
            }
            let Some(cb) = self.on_uninstall.clone() else {
                return;
            };
            let dir = PathBuf::from(&self.state.install_dir);
            self.state.inline_error = None;
            self.focus_handle.focus(window, cx);
            self.body_scroll.reset();
            self.state.step = InstallerStep::Uninstalling;
            cx.notify();

            cx.spawn(async move |weak, cx| {
                let res = cx.background_executor().spawn(async move { cb() }).await;
                let _ = weak.update(cx, |view, cx| {
                    view.body_scroll.reset();
                    match res {
                        Ok(self_delete) => {
                            view.state.inline_error = None;
                            view.state.step = InstallerStep::UninstallDone {
                                self_delete,
                                install_dir: dir,
                            };
                            cx.notify();
                        }
                        Err(err) => {
                            view.state.step = InstallerStep::UninstallConfirm;
                            view.state.inline_error = Some(err);
                            cx.notify();
                        }
                    }
                });
            })
            .detach();
        }

        fn handle_key_down(
            &mut self,
            ev: &KeyDownEvent,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            if self.path.read(cx).is_composing() {
                return;
            }
            let stroke = &ev.keystroke;
            match stroke.key.as_str() {
                "pageup" | "pagedown" => {
                    let scroll = &self.body_scroll.handle;
                    let direction = if stroke.key == "pageup" { 1. } else { -1. };
                    let y = scroll.offset().y + scroll.bounds().size.height * 0.9 * direction;
                    scroll.set_offset(point(px(0.), y.clamp(-scroll.max_offset().y, px(0.))));
                }
                _ if matches!(
                    self.state.step,
                    InstallerStep::Installing | InstallerStep::Uninstalling
                ) =>
                {
                    return;
                }
                "tab" => {
                    if stroke.modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    reveal_focus(window, cx);
                }
                "escape" | "enter" if self.path.read(cx).focus_handle(cx).is_focused(window) => {
                    self.focus_handle.focus(window, cx);
                }
                "escape" => cx.quit(),
                "enter"
                    if !ev.is_held
                        && self.focus_handle.is_focused(window)
                        && matches!(self.state.step, InstallerStep::InstallWizard) =>
                {
                    self.trigger_install(window, cx)
                }
                _ => return,
            }
            window.prevent_default();
            cx.stop_propagation();
            cx.notify();
        }
    }

    impl Focusable for InstallerView {
        fn focus_handle(&self, _cx: &App) -> FocusHandle {
            self.focus_handle.clone()
        }
    }

    const INK: u32 = 0x29253f;
    const MUTED: u32 = 0x605e73;
    const ACCENT: u32 = 0x5945b5;
    const BORDER: u32 = 0xdbdae6;
    const DANGER: u32 = 0xae3044;

    fn button(
        id: &'static str,
        label: &'static str,
        fill: Option<u32>,
    ) -> gpui::Stateful<gpui::Div> {
        focus_target(id)
            .role(gpui::Role::Button)
            .aria_label(label)
            .flex_shrink_0()
            .focus_visible(|s| s.border_2().border_color(rgb(INK)))
            .h(px(38.))
            .px(px(20.))
            .rounded(px(7.))
            .border_1()
            .border_color(rgb(fill.unwrap_or(BORDER)))
            .bg(rgb(fill.unwrap_or(0xffffff)))
            .text_color(rgb(if fill.is_some() { 0xffffff } else { INK }))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .cursor_pointer()
            .hover(|s| s.opacity(0.85).border_color(rgb(ACCENT)))
            .flex()
            .items_center()
            .justify_center()
            .child(label)
    }

    fn checkbox_row(
        id: &'static str,
        label: &'static str,
        checked: bool,
    ) -> gpui::Stateful<gpui::Div> {
        focus_target(id)
            .role(gpui::Role::Switch)
            .aria_label(label)
            .flex_shrink_0()
            .aria_toggled(if checked {
                gpui::Toggled::True
            } else {
                gpui::Toggled::False
            })
            .focus_visible(|s| s.border_color(rgb(ACCENT)))
            .flex()
            .items_center()
            .justify_between()
            .py(px(8.))
            .px(px(8.))
            .rounded(px(6.))
            .border_1()
            .border_color(rgb(0xffffff))
            .hover(|s| s.bg(rgb(0xf5f5fa)))
            .cursor_pointer()
            .child(label)
            .child(
                div()
                    .w(px(38.))
                    .h(px(22.))
                    .rounded_full()
                    .bg(rgb(if checked { ACCENT } else { MUTED }))
                    .relative()
                    .child(
                        div()
                            .absolute()
                            .top(px(3.))
                            .left(px(if checked { 19. } else { 3. }))
                            .size(px(16.))
                            .rounded_full()
                            .bg(gpui::white()),
                    ),
            )
    }

    fn progress() -> impl IntoElement {
        div()
            .id("progress-bar")
            .h(px(4.))
            .w_full()
            .flex_shrink_0()
            .role(gpui::Role::ProgressIndicator)
            .aria_label("正在处理")
            .rounded(px(2.))
            .bg(rgb(0xece8ff))
            .relative()
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .w(gpui::relative(0.32))
                    .h_full()
                    .bg(rgb(ACCENT))
                    .rounded(px(2.))
                    .with_animation(
                        "install-progress",
                        Animation::new(Duration::from_millis(1700))
                            .repeat()
                            .with_max_fps(30.),
                        |el, t| {
                            el.left(gpui::relative(
                                0.34 * (1. - (t * std::f32::consts::TAU).cos()),
                            ))
                        },
                    ),
            )
    }

    fn completed_mark() -> impl IntoElement {
        div()
            .size(px(40.))
            .rounded_full()
            .bg(rgb(0xe0f5ec))
            .flex_shrink_0()
            .child(
                canvas(
                    |_, _, _| {},
                    |b, _, w, _| {
                        let mut mark = gpui::PathBuilder::stroke(px(2.5));
                        mark.move_to(b.origin + point(px(10.), px(20.)));
                        mark.line_to(b.origin + point(px(17.), px(27.)));
                        mark.line_to(b.origin + point(px(30.), px(13.)));
                        if let Ok(path) = mark.build() {
                            w.paint_path(path, rgb(0x126d54));
                        }
                    },
                )
                .size_full(),
            )
    }

    impl Render for InstallerView {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let compact = f32::from(window.viewport_size().height) < 396.;
            let tiny = f32::from(window.viewport_size().height) < 330.;
            let editing = matches!(self.state.step, InstallerStep::InstallWizard)
                && self.path.read(cx).focus_handle(cx).is_focused(window);
            if self.state.editing_path != editing {
                self.path.update(cx, |field, _| {
                    if editing {
                        field.begin(self.state.install_dir.clone());
                    } else {
                        field.blur();
                    }
                });
                self.state.editing_path = editing;
            }
            let busy = matches!(
                self.state.step,
                InstallerStep::Installing | InstallerStep::Uninstalling
            );
            let done = matches!(
                self.state.step,
                InstallerStep::InstallDone { .. } | InstallerStep::UninstallDone { .. }
            );
            let status = busy || done;
            let install = matches!(
                self.state.step,
                InstallerStep::Installing | InstallerStep::InstallDone { .. }
            );
            let (title, subtitle) = match &self.state.step {
                InstallerStep::InstallWizard => {
                    ("安装 GestureSign RS", "仅为当前用户安装，无需管理员权限。")
                }
                InstallerStep::Installing => ("正在安装", "正在写入程序文件和快捷方式，请稍候。"),
                InstallerStep::InstallDone { .. } => {
                    ("安装完成", "可以启动 GestureSign RS，查看默认手势和动作。")
                }
                InstallerStep::UninstallConfirm => (
                    "卸载 GestureSign RS？",
                    "将移除程序和快捷方式，保留个人手势与动作配置。",
                ),
                InstallerStep::Uninstalling => {
                    ("正在卸载", "正在停止后台进程并清理安装文件，请稍候。")
                }
                InstallerStep::UninstallDone { .. } => {
                    ("卸载完成", "已移除程序。个人手势与动作配置已保留。")
                }
                InstallerStep::FatalError { title, .. } => (title.as_str(), ""),
            };
            let gutter = if tiny { 20. } else { 28. };
            let mut body = self
                .body_scroll
                .pane("wizard-body")
                .size_full()
                .px(px(gutter))
                .py(px(if compact { 12. } else { 20. }))
                .flex()
                .flex_col()
                .gap(px(if tiny { 8. } else { 12. }));
            if let Some(error) = &self.state.inline_error {
                body = body.child(
                    div()
                        .id("inline-error")
                        .role(gpui::Role::Alert)
                        .flex_shrink_0()
                        .text_color(rgb(DANGER))
                        .child(error.clone()),
                );
            }
            if status {
                body = body
                    .child(div().flex_1().min_h(px(0.)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .flex_shrink_0()
                            .when(done, |el| el.child(completed_mark()))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .text_size(px(22.))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .child(title.to_owned()),
                                    )
                                    .child(div().text_color(rgb(MUTED)).child(subtitle)),
                            ),
                    )
                    .when(busy, |el| el.child(progress()))
                    .when(!tiny, |el| {
                        el.child(
                            div()
                                .mt(px(8.))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(if install {
                                    "安装目录"
                                } else if busy {
                                    "卸载目录"
                                } else {
                                    "默认配置目录"
                                }),
                        )
                    });
            }
            let mut footer = div()
                .flex_shrink_0()
                .border_t_1()
                .border_color(rgb(BORDER))
                .bg(rgb(0xf5f5fa))
                .px(px(28.))
                .py(px(if compact { 10. } else { 16. }))
                .flex()
                .items_center()
                .justify_end()
                .gap(px(12.));
            let close = button("btn-close", "关闭", Some(ACCENT))
                .on_click(cx.listener(|_, _, _, cx| cx.quit()));
            let cancel =
                button("btn-cancel", "取消", None).on_click(cx.listener(|_, _, _, cx| cx.quit()));
            let path = |value: String| {
                div()
                    .flex_shrink_0()
                    .p(px(if tiny { 8. } else { 12. }))
                    .bg(rgb(0xf5f5fa))
                    .rounded(px(8.))
                    .child(value)
            };
            let mut show_footer = true;
            match &self.state.step {
                InstallerStep::InstallWizard => {
                    let dir = &self.state.install_dir;
                    body = body
                        .child(
                            div()
                                .flex_shrink_0()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child("安装目录"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    TextField::input(
                                        &self.path,
                                        "txt-install-dir",
                                        "安装目录",
                                        dir,
                                        rgb(ACCENT),
                                        cx,
                                    )
                                    .flex_1()
                                    .min_w(px(0.))
                                    .min_h(px(38.))
                                    .py(px(8.))
                                    .px(px(12.))
                                    .border_1()
                                    .border_color(rgb(if editing { ACCENT } else { BORDER }))
                                    .rounded(px(7.))
                                    .overflow_hidden()
                                    .child(TextField::content(
                                        &self.path,
                                        dir,
                                        "输入文件夹路径",
                                        editing,
                                        FieldStyle {
                                            height: 14.,
                                            text: rgb(INK),
                                            accent: rgb(ACCENT),
                                            selection: rgb(0xece8ff),
                                        },
                                    )),
                                )
                                .child(button("btn-browse", "浏览", None).on_click(cx.listener(
                                    |_this, _, _, cx| {
                                        let rx = cx.prompt_for_paths(PathPromptOptions {
                                            files: false,
                                            directories: true,
                                            multiple: false,
                                            prompt: Some("选择 GestureSign RS 安装目录".into()),
                                        });
                                        cx.spawn(async move |weak, cx| {
                                            if let Ok(Ok(Some(paths))) = rx.await
                                                && let Some(first) = paths.into_iter().next()
                                            {
                                                let _ = weak.update(cx, |view, cx| {
                                                    view.state.install_dir =
                                                        first.to_string_lossy().into_owned();
                                                    view.state.inline_error = None;
                                                    cx.notify();
                                                });
                                            }
                                        })
                                        .detach();
                                    },
                                ))),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_color(rgb(MUTED))
                                .text_size(px(13.))
                                .child(r"默认配置目录为 %USERPROFILE%\.GestureSignV2"),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .border_t_1()
                                .border_color(rgb(BORDER))
                                .pt(px(8.))
                                .flex()
                                .flex_col()
                                .child(
                                    checkbox_row(
                                        "cb-desktop",
                                        "创建桌面快捷方式",
                                        self.state.desktop_shortcut,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.state.desktop_shortcut =
                                                !this.state.desktop_shortcut;
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(
                                    checkbox_row(
                                        "cb-menu",
                                        "添加到开始菜单",
                                        self.state.start_menu_shortcut,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.state.start_menu_shortcut =
                                                !this.state.start_menu_shortcut;
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(
                                    checkbox_row(
                                        "cb-launch",
                                        "安装完成后启动",
                                        self.state.launch_after,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.state.launch_after = !this.state.launch_after;
                                            cx.notify();
                                        },
                                    )),
                                ),
                        );
                    footer = footer.child(cancel).child(
                        button("btn-install", "立即安装", Some(ACCENT)).on_click(
                            cx.listener(|this, _, window, cx| this.trigger_install(window, cx)),
                        ),
                    );
                }
                InstallerStep::Installing | InstallerStep::Uninstalling => {
                    body = body.child(path(self.state.install_dir.clone()));
                    show_footer = false;
                }
                InstallerStep::InstallDone {
                    installed_dir,
                    exe_path,
                } => {
                    body = body.child(path(installed_dir.display().to_string()));
                    let launch_path = exe_path.clone();
                    footer = footer
                        .child(
                            button("btn-finish-done", "完成", None)
                                .on_click(cx.listener(|_, _, _, cx| cx.quit())),
                        )
                        .child(
                            button("btn-launch-done", "立即启动", Some(ACCENT)).on_click(
                                cx.listener(move |_, _, _, cx| {
                                    let _ = launch_installed_app(&launch_path);
                                    cx.quit();
                                }),
                            ),
                        );
                }
                InstallerStep::UninstallConfirm => {
                    body = body.child(path(self.state.install_dir.clone()));
                    footer = footer.child(cancel).child(
                        button("btn-confirm-uninst", "确认卸载", Some(DANGER)).on_click(
                            cx.listener(|this, _, window, cx| this.trigger_uninstall(window, cx)),
                        ),
                    );
                }
                InstallerStep::UninstallDone {
                    self_delete,
                    install_dir,
                } => {
                    let dir = install_dir.clone();
                    let remove = *self_delete;
                    body = body.child(path(r"%USERPROFILE%\.GestureSignV2".into()));
                    footer =
                        footer.child(button("btn-close-uninst", "关闭", Some(ACCENT)).on_click(
                            cx.listener(move |_, _, _, cx| {
                                if remove {
                                    schedule_self_delete(&dir);
                                }
                                cx.quit();
                            }),
                        ));
                }
                InstallerStep::FatalError { message, .. } => {
                    body = body.child(
                        div()
                            .id("fatal-error")
                            .role(gpui::Role::Alert)
                            .flex_shrink_0()
                            .text_color(rgb(DANGER))
                            .child(message.clone()),
                    );
                    footer = footer.child(close);
                }
            }
            if status {
                body = body.child(div().flex_1().min_h(px(0.)));
            }
            div()
                .track_focus(&self.focus_handle)
                .on_key_down(cx.listener(Self::handle_key_down))
                .font_family("Microsoft YaHei UI")
                .text_size(px(14.))
                .text_color(rgb(INK))
                .size_full()
                .flex()
                .flex_col()
                .bg(gpui::white())
                .child(
                    div()
                        .flex_shrink_0()
                        .px(px(28.))
                        .py(px(if compact { 12. } else { 20. }))
                        .bg(rgb(INK))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(12.))
                                .child(
                                    div()
                                        .min_w(px(0.))
                                        .text_size(px(if status { 18. } else { 22. }))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(gpui::white())
                                        .child(if status {
                                            "GestureSign RS".to_owned()
                                        } else {
                                            title.to_owned()
                                        }),
                                )
                                .child(
                                    div()
                                        .text_color(rgb(0xddd6ff))
                                        .child(concat!("v", env!("CARGO_PKG_VERSION"))),
                                ),
                        )
                        .when(!status && !subtitle.is_empty(), |el| {
                            el.child(div().text_color(rgb(0xe4dff7)).child(subtitle))
                        }),
                )
                .child(
                    div().relative().flex_1().min_h(px(0.)).child(body).child(
                        self.body_scroll
                            .bar("wizard-scrollbar", rgb(MUTED), rgb(ACCENT)),
                    ),
                )
                .when(show_footer, |el| el.child(footer))
        }
    }
}

pub fn run_install_ui(
    default_dir: PathBuf,
    on_install: impl Fn(WizardOptions) -> Result<(PathBuf, PathBuf, bool), String>
    + Send
    + Sync
    + 'static,
) {
    #[cfg(windows)]
    native_gpui::open_install_window(default_dir, on_install);
    #[cfg(not(windows))]
    let _ = (default_dir, on_install);
}

pub fn run_uninstall_ui(
    install_dir: PathBuf,
    on_uninstall: impl Fn() -> Result<bool, String> + Send + Sync + 'static,
) {
    #[cfg(windows)]
    native_gpui::open_uninstall_window(install_dir, on_uninstall);
    #[cfg(not(windows))]
    let _ = (install_dir, on_uninstall);
}

pub fn run_error_ui(title: &str, message: &str) {
    #[cfg(windows)]
    native_gpui::open_error_window(title, message);
    #[cfg(not(windows))]
    let _ = (title, message);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_state_defaults_and_options_trim() {
        let mut st = InstallerState::new_install(PathBuf::from(r"C:\Apps\GestureSignRS"));
        st.install_dir = r"  D:\Tools\GestureSignRS  ".to_owned();
        st.launch_after = false;
        let opts = st.options();
        assert_eq!(opts.install_dir, r"D:\Tools\GestureSignRS");
        assert!(opts.desktop_shortcut);
        assert!(opts.start_menu_shortcut);
        assert!(!opts.launch_after);

        let un = InstallerState::new_uninstall(PathBuf::from(r"D:\Tools\GestureSignRS"));
        assert_eq!(un.step, InstallerStep::UninstallConfirm);
        assert_ne!(InstallerStep::Installing, InstallerStep::InstallWizard);
        assert_ne!(InstallerStep::Uninstalling, InstallerStep::UninstallConfirm);
    }
}
