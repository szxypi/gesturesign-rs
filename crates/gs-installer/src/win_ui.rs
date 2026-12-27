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
        AnyElement, App, Bounds, Context, FocusHandle, Focusable, KeyDownEvent, PathPromptOptions,
        Render, TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions,
        div, prelude::*, px, rgb, size,
    };
    use std::path::PathBuf;
    use std::sync::Arc;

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
        launch_gpui_window(
            title,
            580.0,
            470.0,
            state,
            Some(Arc::new(on_install)),
            None,
        );
    }

    pub fn open_uninstall_window(
        install_dir: PathBuf,
        on_uninstall: impl Fn() -> Result<bool, String> + Send + Sync + 'static,
    ) {
        let state = InstallerState::new_uninstall(install_dir);
        let title = concat!("GestureSign RS ", env!("CARGO_PKG_VERSION"), " 卸载");
        launch_gpui_window(title, 500.0, 270.0, state, None, Some(Arc::new(on_uninstall)));
    }

    pub fn open_error_window(title: &str, message: &str) {
        let state = InstallerState::new_error(title, message);
        launch_gpui_window(title, 480.0, 240.0, state, None, None);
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
                    window_background: WindowBackgroundAppearance::Opaque,
                    focus: true,
                    titlebar: Some(TitlebarOptions {
                        title: Some(title_owned.clone().into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |_, cx| {
                    cx.new(|cx| InstallerView {
                        state: st,
                        on_install: inst_cb,
                        on_uninstall: uninst_cb,
                        focus_handle: cx.focus_handle(),
                    })
                },
            );
            cx.spawn(async move |cx| {
                match opening.await {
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
    }

    impl InstallerView {
        fn trigger_install(&mut self, cx: &mut Context<Self>) {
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
            self.state.editing_path = false;
            self.state.step = InstallerStep::Installing;
            cx.notify();

            cx.spawn(async move |weak, cx| {
                let res = cx
                    .background_executor()
                    .spawn(async move { cb(opts) })
                    .await;
                let _ = weak.update(cx, |view, cx| match res {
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
                });
            })
            .detach();
        }

        fn trigger_uninstall(&mut self, cx: &mut Context<Self>) {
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
            self.state.step = InstallerStep::Uninstalling;
            cx.notify();

            cx.spawn(async move |weak, cx| {
                let res = cx.background_executor().spawn(async move { cb() }).await;
                let _ = weak.update(cx, |view, cx| match res {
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
                });
            })
            .detach();
        }

        fn handle_key_down(
            &mut self,
            ev: &KeyDownEvent,
            _window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            if matches!(
                self.state.step,
                InstallerStep::Installing | InstallerStep::Uninstalling
            ) {
                return;
            }
            if ev.keystroke.key == "escape" {
                cx.quit();
                return;
            }
            if !self.state.editing_path {
                if ev.keystroke.key == "enter"
                    && matches!(self.state.step, InstallerStep::InstallWizard)
                {
                    self.trigger_install(cx);
                }
                return;
            }
            if ev.keystroke.key == "backspace" {
                self.state.install_dir.pop();
                cx.notify();
                return;
            }
            if ev.keystroke.key == "enter" {
                self.state.editing_path = false;
                cx.notify();
                return;
            }
            if (ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform)
                && ev.keystroke.key.eq_ignore_ascii_case("v")
                && let Some(item) = cx.read_from_clipboard()
                && let Some(text) = item.text()
            {
                let first_line = text.lines().next().unwrap_or("").trim();
                if !first_line.is_empty() {
                    self.state.install_dir.push_str(first_line);
                    cx.notify();
                }
                return;
            }
            if let Some(ch) = &ev.keystroke.key_char
                && !ev.keystroke.modifiers.control
                && !ev.keystroke.modifiers.alt
            {
                self.state.install_dir.push_str(ch);
                cx.notify();
            }
        }
    }

    impl Focusable for InstallerView {
        fn focus_handle(&self, _cx: &App) -> FocusHandle {
            self.focus_handle.clone()
        }
    }

    impl Render for InstallerView {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let ver = env!("CARGO_PKG_VERSION");
            let root_bg = rgb(0xF4F6F9);
            let card_bg = rgb(0xFFFFFF);
            let border = rgb(0xDFE5EE);
            let muted_bg = rgb(0xF8FAFC);
            let text = rgb(0x1A1F24);
            let muted = rgb(0x5F6976);
            let accent = rgb(0x0067C0);
            let accent_hover = rgb(0x005A9E);
            let danger = rgb(0xC42B1C);
            let danger_hover = rgb(0xA42215);

            let card_body: AnyElement = match &self.state.step {
                InstallerStep::InstallWizard => {
                    let editing = self.state.editing_path;
                    let dir_display = self.state.install_dir.clone();
                    let desktop = self.state.desktop_shortcut;
                    let menu = self.state.start_menu_shortcut;
                    let launch = self.state.launch_after;
                    let err_msg = self.state.inline_error.clone();

                    let mut col = div()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(14.0))
                                .child(
                                    div()
                                        .w(px(44.0))
                                        .h(px(44.0))
                                        .rounded(px(10.0))
                                        .bg(accent)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_color(rgb(0xFFFFFF))
                                        .text_size(px(22.0))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child("G"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(20.0))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(text)
                                                .child(format!("GestureSign RS {ver}")),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(14.0))
                                                .text_color(muted)
                                                .child("Windows 全局鼠标/触屏/触控板手势引擎 (Safe Rust + GPUI)"),
                                        ),
                                ),
                        )
                        .child(div().h(px(1.0)).bg(rgb(0xE5E9F0)))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(text)
                                        .child("安装目录:"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .id("txt-install-dir")
                                                .flex_1()
                                                .h(px(36.0))
                                                .px(px(10.0))
                                                .rounded(px(6.0))
                                                .bg(rgb(0xFFFFFF))
                                                .border_1()
                                                .border_color(if editing { accent } else { rgb(0xC8D1DC) })
                                                .cursor_pointer()
                                                .flex()
                                                .items_center()
                                                .overflow_hidden()
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.state.editing_path = true;
                                                    this.focus_handle.focus(window, cx);
                                                    cx.notify();
                                                }))
                                                .child(
                                                    div()
                                                        .text_size(px(14.0))
                                                        .text_color(text)
                                                        .child(dir_display),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .id("btn-browse")
                                                .h(px(36.0))
                                                .px(px(14.0))
                                                .rounded(px(6.0))
                                                .bg(rgb(0xF6F8FA))
                                                .border_1()
                                                .border_color(rgb(0xC8D1DC))
                                                .cursor_pointer()
                                                .hover(|s| s.bg(rgb(0xEAEFF5)))
                                                .flex()
                                                .items_center()
                                                .text_size(px(14.0))
                                                .text_color(text)
                                                .on_click(cx.listener(|_this, _, _, cx| {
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
                                                }))
                                                .child("浏览..."),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .text_color(muted)
                                        .child("单用户绿色安装（无需管理员权限），手势配置保留在 %USERPROFILE%\\.GestureSignV2。"),
                                ),
                        )
                        .child(
                            div()
                                .p(px(12.0))
                                .rounded(px(8.0))
                                .bg(muted_bg)
                                .border_1()
                                .border_color(rgb(0xE6ECF2))
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(checkbox_row("cb-desktop", "创建桌面快捷方式", desktop).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.state.desktop_shortcut = !this.state.desktop_shortcut;
                                        cx.notify();
                                    }),
                                ))
                                .child(checkbox_row("cb-menu", "创建开始菜单快捷方式", menu).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.state.start_menu_shortcut =
                                            !this.state.start_menu_shortcut;
                                        cx.notify();
                                    }),
                                ))
                                .child(checkbox_row(
                                    "cb-launch",
                                    "安装完成后立即启动 GestureSign RS",
                                    launch,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.launch_after = !this.state.launch_after;
                                    cx.notify();
                                }))),
                        );

                    if let Some(err) = err_msg {
                        col = col.child(
                            div()
                                .p(px(10.0))
                                .rounded(px(6.0))
                                .bg(rgb(0xFDECEA))
                                .border_1()
                                .border_color(danger)
                                .text_size(px(14.0))
                                .text_color(danger)
                                .child(err),
                        );
                    }

                    col.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .id("btn-install")
                                    .h(px(36.0))
                                    .px(px(18.0))
                                    .rounded(px(6.0))
                                    .bg(accent)
                                    .hover(|s| s.bg(accent_hover))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .text_size(px(14.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xFFFFFF))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.trigger_install(cx);
                                    }))
                                    .child("立即安装"),
                            )
                            .child(
                                div()
                                    .id("btn-cancel")
                                    .h(px(36.0))
                                    .px(px(16.0))
                                    .rounded(px(6.0))
                                    .bg(rgb(0xF6F8FA))
                                    .border_1()
                                    .border_color(rgb(0xC8D1DC))
                                    .hover(|s| s.bg(rgb(0xEAEFF5)))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .text_size(px(14.0))
                                    .text_color(text)
                                    .on_click(cx.listener(|_, _, _, cx| cx.quit()))
                                    .child("取消"),
                            ),
                    )
                    .into_any_element()
                }
                InstallerStep::Installing => div()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .text_size(px(20.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(text)
                            .child(format!("正在安装 GestureSign RS {ver}…")),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(muted)
                            .child("正在释放程序文件、配置快捷方式并注册卸载信息，请稍候。"),
                    )
                    .child(
                        div()
                            .h(px(6.0))
                            .w_full()
                            .rounded(px(3.0))
                            .bg(rgb(0xE5E9F0))
                            .child(div().h_full().w(px(220.0)).rounded(px(3.0)).bg(accent)),
                    )
                    .into_any_element(),
                InstallerStep::InstallDone {
                    installed_dir,
                    exe_path,
                } => {
                    let dir_text = installed_dir.display().to_string();
                    let launch_path = exe_path.clone();
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(
                            div()
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(text)
                                .child(format!("GestureSign RS {ver} 安装完成")),
                        )
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(muted)
                                .child(format!("已成功安装到:\n{dir_text}")),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .id("btn-launch-done")
                                        .h(px(36.0))
                                        .px(px(18.0))
                                        .rounded(px(6.0))
                                        .bg(accent)
                                        .hover(|s| s.bg(accent_hover))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(14.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xFFFFFF))
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            let _ = launch_installed_app(&launch_path);
                                            cx.quit();
                                        }))
                                        .child("立即启动"),
                                )
                                .child(
                                    div()
                                        .id("btn-finish-done")
                                        .h(px(36.0))
                                        .px(px(16.0))
                                        .rounded(px(6.0))
                                        .bg(rgb(0xF6F8FA))
                                        .border_1()
                                        .border_color(rgb(0xC8D1DC))
                                        .hover(|s| s.bg(rgb(0xEAEFF5)))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(14.0))
                                        .text_color(text)
                                        .on_click(cx.listener(|_, _, _, cx| cx.quit()))
                                        .child("完成"),
                                ),
                        )
                        .into_any_element()
                }
                InstallerStep::UninstallConfirm => {
                    let dir_text = self.state.install_dir.clone();
                    let err_msg = self.state.inline_error.clone();
                    let mut col = div()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(
                            div()
                                .text_size(px(19.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(text)
                                .child(format!("确定要卸载 GestureSign RS {ver} 吗？")),
                        )
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(muted)
                                .child(format!(
                                    "安装目录: {dir_text}\n%USERPROFILE%\\.GestureSignV2 中的个人手势与动作配置将保留。"
                                )),
                        );
                    if let Some(err) = err_msg {
                        col = col.child(
                            div()
                                .p(px(10.0))
                                .rounded(px(6.0))
                                .bg(rgb(0xFDECEA))
                                .border_1()
                                .border_color(danger)
                                .text_size(px(14.0))
                                .text_color(danger)
                                .child(err),
                        );
                    }
                    col.child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .id("btn-confirm-uninst")
                                    .h(px(36.0))
                                    .px(px(18.0))
                                    .rounded(px(6.0))
                                    .bg(danger)
                                    .hover(|s| s.bg(danger_hover))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .text_size(px(14.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xFFFFFF))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.trigger_uninstall(cx);
                                    }))
                                    .child("确认卸载"),
                            )
                            .child(
                                div()
                                    .id("btn-cancel-uninst")
                                    .h(px(36.0))
                                    .px(px(16.0))
                                    .rounded(px(6.0))
                                    .bg(rgb(0xF6F8FA))
                                    .border_1()
                                    .border_color(rgb(0xC8D1DC))
                                    .hover(|s| s.bg(rgb(0xEAEFF5)))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .text_size(px(14.0))
                                    .text_color(text)
                                    .on_click(cx.listener(|_, _, _, cx| cx.quit()))
                                    .child("取消"),
                            ),
                    )
                    .into_any_element()
                }
                InstallerStep::Uninstalling => div()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .text_size(px(19.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(text)
                            .child(format!("正在卸载 GestureSign RS {ver}…")),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(muted)
                            .child("正在停止后台进程并清理快捷方式与安装文件，请稍候。"),
                    )
                    .into_any_element(),
                InstallerStep::UninstallDone {
                    self_delete,
                    install_dir,
                } => {
                    let do_self_del = *self_delete;
                    let dir = install_dir.clone();
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(
                            div()
                                .text_size(px(19.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(text)
                                .child(format!("GestureSign RS {ver} 卸载完成")),
                        )
                        .child(
                            div()
                                .text_size(px(14.0))
                                .text_color(muted)
                                .child("GestureSign RS 已从计算机中移除，%USERPROFILE%\\.GestureSignV2 中的个人手势与动作配置已保留。"),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .child(
                                    div()
                                        .id("btn-close-uninst")
                                        .h(px(36.0))
                                        .px(px(18.0))
                                        .rounded(px(6.0))
                                        .bg(accent)
                                        .hover(|s| s.bg(accent_hover))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .text_size(px(14.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(0xFFFFFF))
                                        .on_click(cx.listener(move |_, _, _, cx| {
                                            if do_self_del {
                                                schedule_self_delete(&dir);
                                            }
                                            cx.quit();
                                        }))
                                        .child("关闭"),
                                ),
                        )
                        .into_any_element()
                }
                InstallerStep::FatalError { title, message } => div()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .text_size(px(19.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(danger)
                            .child(title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(text)
                            .child(message.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .child(
                                div()
                                    .id("btn-close-err")
                                    .h(px(36.0))
                                    .px(px(18.0))
                                    .rounded(px(6.0))
                                    .bg(accent)
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .text_size(px(14.0))
                                    .text_color(rgb(0xFFFFFF))
                                    .on_click(cx.listener(|_, _, _, cx| cx.quit()))
                                    .child("关闭"),
                            ),
                    )
                    .into_any_element(),
            };

            let _ = window;
            div()
                .track_focus(&self.focus_handle)
                .on_key_down(cx.listener(Self::handle_key_down))
                .size_full()
                .p(px(16.0))
                .bg(root_bg)
                .child(
                    div()
                        .size_full()
                        .p(px(22.0))
                        .rounded(px(10.0))
                        .bg(card_bg)
                        .border_1()
                        .border_color(border)
                        .child(card_body),
                )
        }
    }

    fn checkbox_row(id: &'static str, label: &'static str, checked: bool) -> gpui::Stateful<gpui::Div> {
        let accent = rgb(0x0067C0);
        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(10.0))
            .cursor_pointer()
            .child(
                div()
                    .w(px(18.0))
                    .h(px(18.0))
                    .rounded(px(4.0))
                    .bg(if checked { accent } else { rgb(0xFFFFFF) })
                    .border_1()
                    .border_color(if checked { accent } else { rgb(0x98A2B3) })
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(14.0))
                    .text_color(rgb(0xFFFFFF))
                    .child(if checked { "✓" } else { "" }),
            )
            .child(
                div()
                    .text_size(px(14.0))
                    .text_color(rgb(0x1A1F24))
                    .child(label),
            )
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
