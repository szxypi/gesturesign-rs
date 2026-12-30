//! Application UI state, persistence, embedded defaults, and daemon synchronization.

use crate::theme::GsTheme;
use gs_core::{
    Action, AppConfig, AppRule, AppTargetKind, ApplicationManager, CommandSpec, Gesture,
    GestureManager, IntentFrame, IntentLabel, IntentModel, IntentPoint, IntentSample, MatchUsing,
    Point2, PointPattern, RadialMenuStore,
};
use gs_daemon::{DaemonState, service::MousePreview};
use gs_i18n::{LocaleInfo, Translator};
use gs_plugins::PluginKind;
use gs_win32::{IpcCommand, send_ipc_command, set_mouse_hook_runtime};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const DEFAULT_MOUSE_GESTURES_JSON: &str = include_str!("../../../assets/defaults/MouseGestures.gest");
const DEFAULT_GESTURES_JSON: &str = include_str!("../../../assets/defaults/Gestures.gest");
const DEFAULT_ACTIONS_JSON: &str = include_str!("../../../assets/defaults/MouseActions.gsa");
const CURRENT_DEFAULTS_VERSION: u32 = 3;

/// Primary navigation sections matching GestureSign V2 WinUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NavTab {
    /// Application-specific & Global actions.
    #[default]
    Actions,
    /// Excluded applications.
    Ignored,
    /// Multi-finger gesture templates & drawing recorder.
    Gestures,
    /// Shared Action Library & presets.
    Library,
    /// Radial Pie Menu editor & global shortcut.
    QuickActions,
    /// TipTap & 4-edge click/swipe bindings.
    TipTapEdges,
    /// Local Intent Learning & AI Veto.
    IntentLearning,
    /// Input, Accessibility, Language, Sync, Diagnostics.
    Options,
    /// Version & architecture overview.
    About,
}

impl NavTab {
    /// Ordered navigation items (Simplified Chinese UI).
    #[must_use]
    pub const fn all() -> &'static [(Self, &'static str, &'static str)] {
        &[
            (Self::Actions, "动作规则", "⚡"),
            (Self::Ignored, "忽略应用", "🚫"),
            (Self::Gestures, "手势库", "✋"),
            (Self::Library, "动作模板", "📚"),
            (Self::QuickActions, "快捷轮盘", "🎯"),
            (Self::TipTapEdges, "点按与边缘", "👆"),
            (Self::IntentLearning, "意图识别", "🧠"),
            (Self::Options, "系统选项", "⚙"),
            (Self::About, "关于", "ℹ"),
        ]
    }
}

/// Recording target on the interactive GPUI gesture canvas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PadMode {
    /// Recording a new/retrained gesture template on the Gestures page.
    #[default]
    GestureTemplate,
    /// Recording a scroll sample for Intent Learning.
    IntentScroll,
    /// Recording an intentional gesture sample for Intent Learning.
    IntentGesture,
}

/// Complete mutable UI model owned by the GPUI shell view.
pub struct UiState {
    /// Shared configuration directory (`~/.GestureSignV2` or OneDrive).
    pub data_dir: PathBuf,
    /// Locales directory path if present on disk.
    pub locales_dir: Option<PathBuf>,
    /// User configuration.
    pub config: AppConfig,
    /// Gesture template manager.
    pub gestures: GestureManager,
    /// Application rules & actions manager.
    pub apps: ApplicationManager,
    /// Radial Pie Menu store.
    pub radial_menus: RadialMenuStore,
    /// Local intent training samples.
    pub intent_samples: Vec<IntentSample>,
    /// Latest trained intent logistic model.
    pub intent_model: Option<IntentModel>,
    /// Active UI translator.
    pub translator: Translator,
    /// Available locales.
    pub available_locales: Vec<LocaleInfo>,
    /// Embedded / synced daemon state for live testing & diagnostics.
    pub daemon: DaemonState,
    /// Active navigation tab.
    pub active_tab: NavTab,
    pub system_dark: bool,
    /// Global search query across actions, gestures, and settings.
    pub search_query: String,
    /// Selected application rule index on Actions page.
    pub selected_app_idx: usize,
    /// Selected action index within selected app rule.
    pub selected_action_idx: usize,
    /// Selected gesture filter (`0` = All, `1..=5` = finger count).
    pub gesture_finger_filter: usize,
    /// Selected gesture index on Gestures page.
    pub selected_gesture_idx: usize,
    /// Selected radial menu index on Quick Actions page.
    pub selected_menu_idx: usize,
    /// Interactive drawing pad strokes (multi-stage supported).
    pub pad_strokes: Vec<Vec<Point2>>,
    /// The last calibration trace never becomes part of a gesture template.
    pub intent_stroke: Vec<Point2>,
    /// Active stroke currently being dragged with pointer.
    pub active_pad_stroke: Vec<Point2>,
    /// Last painted `(origin_x, origin_y, width, height)` of the interactive pad in window px.
    pub pad_bounds: Arc<Mutex<(f32, f32, f32, f32)>>,
    /// Live match preview name while drawing.
    pub pad_preview_match: Option<String>,
    /// Name input buffer for new/renamed gestures or items.
    pub draft_name: String,
    /// Batch process list input buffer on the Ignored Applications page.
    pub batch_ignored_input: String,
    /// What the interactive pad currently feeds.
    pub pad_mode: PadMode,
    /// Whether the standalone native Pie Menu test overlay is currently shown.
    pub show_pie_overlay: bool,
    /// Active status toast message.
    pub status_banner: Option<String>,
    /// Hovered wedge index in PieMenu preview.
    pub hovered_pie_wedge: Option<usize>,
    /// Active text input focus target.
    pub active_input: Option<ActiveTextInput>,
    /// Expanded inline gesture picker / mini drawing canvas inside Action Detail.
    pub action_gesture_picker_open: bool,
    /// Filter inside Action Detail gesture picker (`0` = All, `1` = Mouse/Single-stroke, `2` = Multi-finger).
    pub action_gesture_filter: usize,
    /// Currently expanded command step index inside Action Detail.
    pub selected_cmd_idx: Option<usize>,
    /// Whether the grouped "Add Command" catalog drawer is expanded.
    pub cmd_picker_open: bool,
    /// Scratch shortcut string while editing a HotKey command step.
    pub cmd_hotkey_buf: String,
    /// Window under cursor captured when the active mouse gesture began.
    pub active_mouse_window: Option<gs_core::WindowContext>,
    /// Resolved lazily for the first visible hint of the drag.
    pub mouse_preview: Option<MousePreview>,
}

/// Identifies which text field receives keyboard typing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTextInput {
    /// Top bar global search box.
    Search,
    /// Draft gesture / action name field.
    DraftName,
    /// Batch process list field on Ignored Applications page.
    BatchIgnored,
    /// Selected User application display name on Actions page.
    AppName,
    /// Selected User application match string on Actions page.
    AppMatch,
    /// Selected Action name in Action Detail panel.
    ActionName,
    /// Selected command step display name.
    CmdName,
    /// Selected HotKey step shortcut expression (`Ctrl+Shift+T`).
    CmdHotKey,
    /// Selected LaunchApp / OpenFile path or URL.
    CmdLaunchPath,
    /// Selected LaunchApp / OpenFile arguments.
    CmdLaunchArgs,
    /// Selected RunCommand script / command line.
    CmdScript,
    /// Selected RunCommand arguments.
    CmdScriptArgs,
    /// Selected SendKeystrokes / Notifier plain text.
    CmdText,
}

fn default_mouse_first_gestures() -> GestureManager {
    let mut merged =
        GestureManager::from_json_str(DEFAULT_MOUSE_GESTURES_JSON).unwrap_or_default();
    if let Ok(touch) = GestureManager::from_json_str(DEFAULT_GESTURES_JSON) {
        for g in touch.gestures() {
            merged.upsert_gesture(g.clone());
        }
    }
    merged
}

fn is_degenerate_collinear_retrace(gesture: &Gesture) -> bool {
    let Some(pat) = gesture.point_patterns.first() else {
        return false;
    };
    let Some(stroke) = pat.points.first() else {
        return false;
    };
    if stroke.len() < 3 {
        return false;
    }
    let (mut min_x, mut max_x) = (i32::MAX, i32::MIN);
    let (mut min_y, mut max_y) = (i32::MAX, i32::MIN);
    for p in stroke {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    (max_x - min_x) == 0 || (max_y - min_y) == 0
}

fn merge_missing_mouse_gesture(
    gestures: &mut GestureManager,
    mouse_defs: &GestureManager,
    name: &str,
    replace_collinear: bool,
) -> bool {
    let existing = gestures.gestures().iter().find(|g| g.name == name);
    let needs_update = match existing {
        None => true,
        Some(g) => replace_collinear && is_degenerate_collinear_retrace(g),
    };
    if needs_update && let Some(template) = mouse_defs.gestures().iter().find(|g| g.name == name) {
        gestures.upsert_gesture(template.clone());
        return true;
    }
    false
}

fn merge_pending_defaults(
    gestures: &mut GestureManager,
    apps: &mut ApplicationManager,
    from_version: u32,
) -> (bool, bool) {
    let mut gest_changed = false;
    let mut apps_changed = false;
    let mouse_defs = GestureManager::from_json_str(DEFAULT_MOUSE_GESTURES_JSON).ok();

    if from_version < 1 {
        if let Some(defs) = &mouse_defs {
            for name in ["上下滑", "下上滑", "左右滑", "右左滑"] {
                gest_changed |= merge_missing_mouse_gesture(gestures, defs, name, true);
            }
        }
        if let Some(global) = apps.rules.iter_mut().find(|r| r.kind == AppTargetKind::Global) {
            let already_bound = global
                .actions
                .iter()
                .any(|a| a.name == "返回桌面 (Win+D)" || a.gesture_name == "左右滑");
            if !already_bound {
                global.actions.push(Action {
                    name: "返回桌面 (Win+D)".into(),
                    gesture_name: "左右滑".into(),
                    condition: String::new(),
                    is_enabled: true,
                    activate_window: None,
                    commands: vec![CommandSpec {
                        name: "返回桌面 (Win+D)".into(),
                        plugin_class: PluginKind::HotKey.legacy_class_name().into(),
                        plugin_filename: "GestureSign.CorePlugins.dll".into(),
                        command_settings:
                            r#"{"Windows": true, "Control": false, "Shift": false, "Alt": false, "KeyCode": [68], "SendByKeybdEvent": false}"#
                                .into(),
                        is_enabled: true,
                    }],
                    continuous_gesture: None,
                    ignored_devices: 0,
                });
                apps_changed = true;
            }
        }
    }

    if from_version < 2 {
        if let Some(defs) = &mouse_defs {
            gest_changed |= merge_missing_mouse_gesture(gestures, defs, "G形", false);
        }
        if let Some(global) = apps.rules.iter_mut().find(|r| r.kind == AppTargetKind::Global) {
            let already_bound = global
                .actions
                .iter()
                .any(|a| a.name == "打开或切换 Chrome 浏览器" || a.gesture_name == "G形");
            if !already_bound {
                global.actions.push(Action {
                    name: "打开或切换 Chrome 浏览器".into(),
                    gesture_name: "G形".into(),
                    condition: String::new(),
                    is_enabled: true,
                    activate_window: None,
                    commands: vec![CommandSpec {
                        name: "打开或切换 Chrome 浏览器".into(),
                        plugin_class: PluginKind::LaunchApp.legacy_class_name().into(),
                        plugin_filename: "GestureSign.CorePlugins.dll".into(),
                        command_settings:
                            r#"{"Path": "chrome.exe", "Arguments": "", "ActivateIfRunning": true}"#
                                .into(),
                        is_enabled: true,
                    }],
                    continuous_gesture: None,
                    ignored_devices: 0,
                });
                apps_changed = true;
            }
        }
        let non_chrome_browsers = crate::pages::ignored_presets::other_browsers_preset();
        if crate::pages::ignored_presets::add_ignored_batch(
            apps,
            non_chrome_browsers.id,
            non_chrome_browsers.processes,
        ) > 0
        {
            apps_changed = true;
        }
        let before_len = apps.rules.len();
        apps.rules.retain(|r| {
            !(r.kind == AppTargetKind::User
                && r.name == "Edge / Firefox / Chromium 浏览器"
                && r.match_string == "msedge.exe|firefox.exe|brave.exe|vivaldi.exe|opera.exe|arc.exe")
        });
        if apps.rules.len() != before_len {
            apps_changed = true;
        }
    }

    if from_version < 3
        && crate::pages::ignored_presets::add_default_compat_ignores(apps) > 0
    {
        apps_changed = true;
    }

    (gest_changed, apps_changed)
}

impl UiState {
    /// Loads configuration, defaults, gestures, apps, radial menus, and locales.
    #[must_use]
    pub fn load() -> Self {
        let initial_cfg = AppConfig::default();
        let data_dir = AppConfig::resolve_data_dir(initial_cfg.data_location);
        let cfg_path = data_dir.join("GestureSign.rs.json");
        let cfg_on_disk = cfg_path.exists();
        let mut config = AppConfig::load_or_default(&cfg_path).unwrap_or(initial_cfg);
        let data_dir = AppConfig::resolve_data_dir(config.data_location);

        let gestures_path = data_dir.join("Gestures.gest");
        let gest_on_disk = gestures_path.exists();
        let mut gestures = if gest_on_disk {
            GestureManager::load_from_file(&gestures_path)
                .unwrap_or_else(|_| default_mouse_first_gestures())
        } else {
            default_mouse_first_gestures()
        };

        let actions_path = data_dir.join("Actions.gsa");
        let apps_on_disk = actions_path.exists();
        let mut apps = if apps_on_disk {
            ApplicationManager::load_from_file(&actions_path).unwrap_or_else(|_| {
                ApplicationManager::from_json_str(DEFAULT_ACTIONS_JSON).unwrap_or_default()
            })
        } else {
            ApplicationManager::from_json_str(DEFAULT_ACTIONS_JSON).unwrap_or_default()
        };
        if !apps_on_disk {
            crate::pages::ignored_presets::add_default_compat_ignores(&mut apps);
        }

        if (cfg_on_disk || apps_on_disk) && config.defaults_version < CURRENT_DEFAULTS_VERSION {
            let (g_changed, a_changed) =
                merge_pending_defaults(&mut gestures, &mut apps, config.defaults_version);
            config.defaults_version = CURRENT_DEFAULTS_VERSION;
            if g_changed && gest_on_disk && let Ok(gj) = gestures.to_json_string() {
                let _ = std::fs::write(&gestures_path, gj);
            }
            if a_changed && apps_on_disk && let Ok(aj) = apps.to_json_string() {
                let _ = std::fs::write(&actions_path, aj);
            }
            let _ = config.save_atomic(&data_dir.join("GestureSign.rs.json"));
        }

        let radial_menus = RadialMenuStore::load_or_default(&data_dir.join("RadialMenus.json"))
            .unwrap_or_default();

        let exe_locales = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("assets").join("locales")));
        let locales_dir = [
            Some(PathBuf::from("assets/locales")),
            exe_locales,
            Some(PathBuf::from("Languages/UI")),
        ]
        .into_iter()
        .flatten()
        .find(|p| p.exists());

        let translator = Translator::for_locale(&config.language, locales_dir.as_deref());
        let available_locales = Translator::available_locales(locales_dir.as_deref());
        let daemon = DaemonState::new(config.clone(), gestures.clone(), apps.clone());
        set_mouse_hook_runtime(&config, &apps);

        Self {
            data_dir,
            locales_dir,
            config,
            gestures,
            apps,
            radial_menus,
            intent_samples: Vec::new(),
            intent_model: None,
            translator,
            available_locales,
            daemon,
            active_tab: NavTab::Actions,
            system_dark: false,
            search_query: String::new(),
            selected_app_idx: 0,
            selected_action_idx: 0,
            gesture_finger_filter: 0,
            selected_gesture_idx: 0,
            selected_menu_idx: 0,
            pad_strokes: Vec::new(),
            intent_stroke: Vec::new(),
            active_pad_stroke: Vec::new(),
            pad_bounds: Arc::new(Mutex::new((0.0, 0.0, 310.0, 220.0))),
            pad_preview_match: None,
            draft_name: String::new(),
            batch_ignored_input: String::new(),
            pad_mode: PadMode::GestureTemplate,
            show_pie_overlay: false,
            status_banner: None,
            hovered_pie_wedge: None,
            active_input: None,
            action_gesture_picker_open: false,
            action_gesture_filter: 1,
            selected_cmd_idx: None,
            cmd_picker_open: false,
            cmd_hotkey_buf: String::new(),
            active_mouse_window: None,
            mouse_preview: None,
        }
    }

    /// Computes active [`GsTheme`] respecting accessibility & RTL settings.
    #[must_use]
    pub fn theme(&self) -> GsTheme {
        GsTheme::from_mode(
            if self.system_dark && self.config.theme_mode == gs_core::ThemeMode::System {
                gs_core::ThemeMode::Dark
            } else {
                self.config.theme_mode
            },
            self.translator.is_rtl(),
            self.config.accessibility_large_controls,
        )
    }

    /// Saves only `GestureSign.rs.json` and syncs config to daemon (avoids full 4-file flush).
    pub fn sync_config(&mut self) {
        self.data_dir = AppConfig::resolve_data_dir(self.config.data_location);
        let _ = self.config.save_atomic(&self.data_dir.join("GestureSign.rs.json"));
        self.daemon.apply_config(self.config.clone());
        set_mouse_hook_runtime(&self.config, &self.apps);
        let _ = send_ipc_command(&IpcCommand::LoadConfiguration);
        self.status_banner = Some("设置已保存".into());
    }

    /// Saves only `Gestures.gest` and syncs gestures to daemon.
    pub fn sync_gestures(&mut self) {
        self.data_dir = AppConfig::resolve_data_dir(self.config.data_location);
        if let Ok(gest_json) = self.gestures.to_json_string() {
            let _ = std::fs::create_dir_all(&self.data_dir);
            let _ = std::fs::write(self.data_dir.join("Gestures.gest"), gest_json);
        }
        self.daemon.gestures = self.gestures.clone();
        let _ = send_ipc_command(&IpcCommand::LoadGestures);
    }

    /// Updates the local runtime and reports whether the change reached Actions.gsa.
    pub fn save_apps_local(&mut self) -> bool {
        self.data_dir = AppConfig::resolve_data_dir(self.config.data_location);
        let saved = self.apps.to_json_string().is_ok_and(|json| {
            std::fs::create_dir_all(&self.data_dir)
                .and_then(|()| std::fs::write(self.data_dir.join("Actions.gsa"), json))
                .is_ok()
        });
        self.refresh_app_rules();
        saved
    }

    /// Wheel and rocker events may still need the captured window after cancellation.
    pub fn cancel_mouse_capture(&mut self) {
        self.mouse_preview = None;
        self.daemon.capture.cancel();
    }

    fn refresh_app_rules(&mut self) {
        self.mouse_preview = None;
        self.daemon.apps = self.apps.clone();
        set_mouse_hook_runtime(&self.config, &self.apps);
    }

    /// Saves only `Actions.gsa` and syncs application rules to daemon.
    pub fn sync_apps(&mut self) -> bool {
        let saved = self.save_apps_local();
        if saved {
            let _ = send_ipc_command(&IpcCommand::LoadApplications);
        } else {
            self.status_banner = Some("无法保存应用规则。请检查配置目录的写入权限后重试。".into());
        }
        saved
    }

    /// Switches selected app rule and clears transient editing/confirmation state.
    pub fn select_app(&mut self, idx: usize) {
        self.status_banner = None;
        self.selected_app_idx = idx;
        self.selected_action_idx = 0;
        self.selected_cmd_idx = None;
        self.action_gesture_picker_open = false;
        self.cmd_picker_open = false;
        self.pad_strokes.clear();
        self.active_pad_stroke.clear();
        self.pad_preview_match = None;
        self.draft_name.clear();
        self.cmd_hotkey_buf.clear();
        if self.active_input != Some(ActiveTextInput::Search) {
            self.active_input = None;
        }
    }

    /// Switches selected action within the current app and clears transient editing state.
    pub fn select_action(&mut self, action_idx: usize) {
        self.selected_action_idx = action_idx;
        self.selected_cmd_idx = None;
        self.action_gesture_picker_open = false;
        self.cmd_picker_open = false;
        self.pad_strokes.clear();
        self.active_pad_stroke.clear();
        self.pad_preview_match = None;
        self.draft_name.clear();
        self.cmd_hotkey_buf.clear();
        if self.active_input != Some(ActiveTextInput::Search) {
            self.active_input = None;
        }
    }

    /// Returns the first single-stroke mouse gesture not yet used by an enabled action in `app_idx`.
    #[must_use]
    pub fn first_unbound_mouse_gesture(&self, app_idx: usize) -> String {
        let used: std::collections::HashSet<&str> = self
            .apps
            .rules
            .get(app_idx)
            .map(|r| {
                r.actions
                    .iter()
                    .filter(|a| a.is_enabled && !a.gesture_name.is_empty())
                    .map(|a| a.gesture_name.as_str())
                    .collect()
            })
            .unwrap_or_default();
        self.gestures
            .gestures()
            .iter()
            .find(|g| {
                g.point_patterns
                    .first()
                    .is_some_and(|p| p.points.len() == 1)
                    && !used.contains(g.name.as_str())
            })
            .or_else(|| {
                self.gestures.gestures().iter().find(|g| {
                    g.point_patterns
                        .first()
                        .is_some_and(|p| p.points.len() == 1)
                })
            })
            .or_else(|| self.gestures.gestures().first())
            .map_or_else(String::new, |g| g.name.clone())
    }

    /// Returns names of other enabled actions in the same app that share the same gesture.
    #[must_use]
    pub fn action_gesture_conflicts(&self, app_idx: usize, action_idx: usize) -> Vec<String> {
        let Some(app) = self.apps.rules.get(app_idx) else {
            return Vec::new();
        };
        let Some(act) = app.actions.get(action_idx) else {
            return Vec::new();
        };
        if !act.is_enabled || act.gesture_name.trim().is_empty() {
            return Vec::new();
        }
        app.actions
            .iter()
            .enumerate()
            .filter(|(i, other)| {
                *i != action_idx
                    && other.is_enabled
                    && other.gesture_name.eq_ignore_ascii_case(&act.gesture_name)
            })
            .map(|(_, other)| other.name.clone())
            .collect()
    }

    /// If `app_idx` is a `User` app, returns the name of the enabled Global action overridden by `gesture_name`.
    #[must_use]
    pub fn global_override_name(&self, app_idx: usize, gesture_name: &str) -> Option<String> {
        if gesture_name.trim().is_empty() {
            return None;
        }
        let app = self.apps.rules.get(app_idx)?;
        if app.kind != AppTargetKind::User {
            return None;
        }
        self.apps
            .rules
            .iter()
            .filter(|r| r.kind == AppTargetKind::Global)
            .flat_map(|r| r.actions.iter())
            .find(|a| a.is_enabled && a.gesture_name.eq_ignore_ascii_case(gesture_name))
            .map(|a| a.name.clone())
    }

    /// Returns a validation error message if a User app rule's match pattern is empty or invalid regex.
    #[must_use]
    pub fn validate_app_match(rule: &AppRule) -> Option<&'static str> {
        if rule.match_using == MatchUsing::All {
            return None;
        }
        rule.validate_match_pattern().map(|_| {
            if rule.match_string.trim().is_empty() {
                "请填写匹配目标，例如进程名或窗口标题。"
            } else {
                "正则表达式无效。请检查括号和转义符，或关闭“正则匹配”。"
            }
        })
    }

    /// Creates a new action in the currently selected app using an unbound mouse gesture.
    pub fn create_new_action(&mut self) -> bool {
        let app_idx = self.selected_app_idx;
        let default_gest = self.first_unbound_mouse_gesture(app_idx);
        let Some(app) = self.apps.rules.get_mut(app_idx) else {
            return false;
        };
        app.actions.insert(
            0,
            Action {
                name: "新建动作".into(),
                gesture_name: default_gest,
                condition: String::new(),
                is_enabled: true,
                activate_window: None,
                commands: vec![CommandSpec {
                    name: "复制 (Ctrl+C)".into(),
                    plugin_class: PluginKind::HotKey.legacy_class_name().into(),
                    plugin_filename: "GestureSign.CorePlugins.dll".into(),
                    command_settings: r#"{"Control":true,"KeyCode":[67]}"#.into(),
                    is_enabled: true,
                }],
                continuous_gesture: None,
                ignored_devices: 0,
            },
        );
        self.selected_action_idx = 0;
        self.selected_cmd_idx = Some(0);
        self.action_gesture_picker_open = true;
        self.cmd_picker_open = false;
        self.pad_strokes.clear();
        self.active_pad_stroke.clear();
        self.pad_preview_match = None;
        self.draft_name.clear();
        self.cmd_hotkey_buf.clear();
        self.sync_apps();
        self.status_banner = Some("已新建动作。请确认名称、手势和执行命令。".into());
        true
    }

    /// Duplicates the selected action right below itself with a free gesture to prevent silent conflict.
    pub fn duplicate_selected_action(&mut self) -> bool {
        let app_idx = self.selected_app_idx;
        let act_idx = self.selected_action_idx;
        let unbound = self.first_unbound_mouse_gesture(app_idx);
        let Some(app) = self.apps.rules.get_mut(app_idx) else {
            return false;
        };
        let Some(orig) = app.actions.get(act_idx).cloned() else {
            return false;
        };
        let mut copy = orig;
        copy.name = format!("{} (副本)", copy.name);
        copy.gesture_name = unbound;
        let new_idx = act_idx + 1;
        app.actions.insert(new_idx, copy);
        self.selected_action_idx = new_idx;
        self.selected_cmd_idx = app
            .actions
            .get(new_idx)
            .and_then(|a| (!a.commands.is_empty()).then_some(0));
        self.action_gesture_picker_open = true;
        self.sync_apps();
        self.status_banner = Some("已复制动作，请确认或更换绑定的手势".into());
        true
    }

    /// Moves the selected action up (`up=true`) or down (`up=false`) to adjust match priority.
    pub fn move_selected_action(&mut self, up: bool) -> bool {
        let Some(app) = self.apps.rules.get_mut(self.selected_app_idx) else {
            return false;
        };
        let idx = self.selected_action_idx;
        if up {
            if idx == 0 || idx >= app.actions.len() {
                return false;
            }
            app.actions.swap(idx, idx - 1);
            self.selected_action_idx = idx - 1;
        } else {
            if idx + 1 >= app.actions.len() {
                return false;
            }
            app.actions.swap(idx, idx + 1);
            self.selected_action_idx = idx + 1;
        }
        self.sync_apps();
        true
    }

    /// Deletes the currently selected action and safely clamps selection indices.
    pub fn delete_selected_action(&mut self) -> bool {
        let Some(app) = self.apps.rules.get_mut(self.selected_app_idx) else {
            return false;
        };
        if self.selected_action_idx >= app.actions.len() {
            return false;
        }
        let removed_name = app.actions.remove(self.selected_action_idx).name;
        self.selected_action_idx = self
            .selected_action_idx
            .min(app.actions.len().saturating_sub(1));
        self.selected_cmd_idx = None;
        self.action_gesture_picker_open = false;
        self.cmd_picker_open = false;
        self.active_input = None;
        self.cmd_hotkey_buf.clear();
        self.sync_apps();
        self.status_banner = Some(format!("已删除动作「{removed_name}」"));
        true
    }

    /// Returns a mutable reference to the currently selected command step, if any.
    pub fn selected_command_mut(&mut self) -> Option<&mut CommandSpec> {
        let cmd_idx = self.selected_cmd_idx?;
        self.apps
            .rules
            .get_mut(self.selected_app_idx)?
            .actions
            .get_mut(self.selected_action_idx)?
            .commands
            .get_mut(cmd_idx)
    }

    /// Appends a new customizable `User` application profile, selects it, and returns its index.
    pub fn add_user_app(&mut self) -> usize {
        let user_count = self
            .apps
            .rules
            .iter()
            .filter(|r| r.kind == AppTargetKind::User)
            .count()
            + 1;
        let idx = self.apps.rules.len();
        self.apps.rules.push(AppRule {
            kind: AppTargetKind::User,
            name: format!("自定义应用 {user_count}"),
            group: String::new(),
            match_using: MatchUsing::Executable,
            match_string: "notepad.exe".into(),
            is_regex: false,
            is_enabled: true,
            limit_number_of_fingers: 1,
            block_touch_input_threshold: 0,
            actions: Vec::new(),
        });
        self.select_app(idx);
        self.sync_apps();
        self.status_banner =
            Some("已新增应用规则。请填写目标应用的进程名，或更改匹配方式。".into());
        idx
    }

    /// Deletes a `User` application rule at `idx`, clamping selection and protecting `Global` rules.
    pub fn delete_app_rule(&mut self, idx: usize) -> bool {
        let Some(rule) = self.apps.rules.get(idx) else {
            return false;
        };
        if rule.kind != AppTargetKind::User {
            self.status_banner = Some("系统全局默认规则不支持删除".into());
            return false;
        }
        let removed_name = self.apps.rules.remove(idx).name;
        if self.apps.rules.is_empty() {
            self.selected_app_idx = 0;
        } else if self.selected_app_idx == idx {
            self.selected_app_idx = idx.min(self.apps.rules.len() - 1);
        } else if self.selected_app_idx > idx {
            self.selected_app_idx -= 1;
        }
        if self
            .apps
            .rules
            .get(self.selected_app_idx)
            .is_some_and(|r| r.kind == AppTargetKind::Ignored)
        {
            self.selected_app_idx = self
                .apps
                .rules
                .iter()
                .position(|r| r.kind == AppTargetKind::Global)
                .unwrap_or(0);
        }
        self.selected_action_idx = 0;
        self.selected_cmd_idx = None;
        self.action_gesture_picker_open = false;
        self.cmd_picker_open = false;
        if self.active_input != Some(ActiveTextInput::Search) {
            self.active_input = None;
        }
        self.cmd_hotkey_buf.clear();
        self.sync_apps();
        self.status_banner = Some(format!("已删除应用规则「{removed_name}」"));
        true
    }

    /// Binds `gesture_name` to the currently selected action and persists `Actions.gsa`.
    pub fn bind_selected_action_gesture(&mut self, gesture_name: &str) -> bool {
        let Some(app) = self.apps.rules.get_mut(self.selected_app_idx) else {
            return false;
        };
        let Some(act) = app.actions.get_mut(self.selected_action_idx) else {
            return false;
        };
        act.gesture_name = gesture_name.to_string();
        let act_name = act.name.clone();
        self.action_gesture_picker_open = false;
        self.sync_apps();
        self.status_banner = if gesture_name.is_empty() {
            Some(format!("已解绑动作「{act_name}」的手势"))
        } else {
            Some(format!("已将动作「{act_name}」绑定到手势「{gesture_name}」"))
        };
        true
    }

    /// Saves only `RadialMenus.json`.
    pub fn sync_radial_menus(&mut self) {
        self.data_dir = AppConfig::resolve_data_dir(self.config.data_location);
        let _ = self
            .radial_menus
            .save_atomic(&self.data_dir.join("RadialMenus.json"));
    }

    /// Persists config, gestures, actions, and radial menus atomically and notifies the daemon.
    pub fn persist_all(&mut self) {
        self.sync_config();
        self.sync_gestures();
        self.sync_apps();
        self.sync_radial_menus();
        self.status_banner = Some("配置已保存并同步到后台引擎".into());
    }

    /// Saves the current pad drawing as a gesture template and returns its name.
    pub fn save_pad_as_gesture(&mut self) -> Option<String> {
        if self.pad_strokes.is_empty() {
            self.status_banner = Some("请先在画板中绘制手势轨迹".into());
            return None;
        }
        let name = if self.draft_name.trim().is_empty() {
            let gestures = self.gestures.gestures();
            let mut index = gestures.len() + 1;
            loop {
                let candidate = format!("自定义手势_{index}");
                if !gestures.iter().any(|g| g.name == candidate) {
                    break candidate;
                }
                index += 1;
            }
        } else {
            self.draft_name.trim().to_string()
        };
        let gesture = Gesture {
            name: name.clone(),
            point_patterns: vec![PointPattern::new(self.pad_strokes.clone(), false)],
        };
        self.gestures.upsert_gesture(gesture);
        self.pad_strokes.clear();
        self.active_pad_stroke.clear();
        self.pad_preview_match = None;
        self.draft_name.clear();
        self.sync_gestures();
        self.status_banner = Some(format!("已保存手势模板「{name}」"));
        Some(name)
    }

    /// Saves the current drawing pad stroke as a gesture template and binds it to the selected action.
    pub fn save_pad_and_bind_to_selected_action(&mut self) -> Option<String> {
        let name = self.save_pad_as_gesture()?;
        self.bind_selected_action_gesture(&name);
        Some(name)
    }

    /// Converts window-relative pointer coordinates to local coordinates inside the active pad.
    #[must_use]
    pub fn window_to_pad_point(&self, win_x: f32, win_y: f32) -> Point2 {
        let (ox, oy, w, h) = self
            .pad_bounds
            .lock()
            .map_or((0.0, 0.0, 310.0, 220.0), |g| *g);
        let lx = (win_x - ox).clamp(0.0, w.max(1.0));
        let ly = (win_y - oy).clamp(0.0, h.max(1.0));
        Point2::new(lx.round() as i32, ly.round() as i32)
    }

    /// Finalizes `active_pad_stroke` into either a Gesture template preview or an Intent trace sample.
    pub fn finish_active_pad_stroke(&mut self) {
        let stroke = std::mem::take(&mut self.active_pad_stroke);
        if stroke.is_empty() {
            return;
        }
        match self.pad_mode {
            PadMode::GestureTemplate => {
                self.pad_strokes.push(stroke);
                let m = self.gestures.match_capture(
                    &self.pad_strokes,
                    None,
                    self.config.is_order_by_location,
                    true,
                    0,
                );
                self.pad_preview_match = m.gesture_name;
            }
            PadMode::IntentScroll | PadMode::IntentGesture => {
                if stroke.len() >= 6 {
                    let label = if self.pad_mode == PadMode::IntentScroll {
                        IntentLabel::Scroll
                    } else {
                        IntentLabel::Gesture
                    };
                    let idx = self.intent_samples.len();
                    let frames = stroke
                        .iter()
                        .enumerate()
                        .map(|(f, p)| IntentFrame {
                            milliseconds: (f as f64) * 16.0,
                            points: vec![IntentPoint {
                                contact: 1,
                                x: f64::from(p.x),
                                y: f64::from(p.y),
                            }],
                        })
                        .collect();
                    self.intent_samples.push(IntentSample {
                        version: 1,
                        id: format!("live{idx:028x}"),
                        session: format!("live_{}", idx % 6),
                        label,
                        frames,
                        previous_gap_ms: 800.0,
                        candidate: None,
                        prediction: None,
                        blocked: false,
                    });
                    self.intent_stroke = stroke;
                    let label_zh = if label == IntentLabel::Scroll { "滚动" } else { "手势" };
                    self.status_banner = Some(format!("已录制{label_zh}样本"));
                } else {
                    self.status_banner =
                        Some("轨迹太短。请按住鼠标左键，拖动一段距离后松开。".into());
                }
            }
        }
    }

    /// Reloads persisted config, gestures, and applications from `data_dir` into UI and daemon.
    pub fn reload_from_disk(&mut self) {
        self.data_dir = AppConfig::resolve_data_dir(self.config.data_location);
        if let Ok(cfg) = AppConfig::load_or_default(&self.data_dir.join("GestureSign.rs.json")) {
            self.config = cfg;
        }
        let gp = self.data_dir.join("Gestures.gest");
        if gp.exists()
            && let Ok(gm) = GestureManager::load_from_file(&gp)
        {
            self.gestures = gm;
        }
        let ap = self.data_dir.join("Actions.gsa");
        if ap.exists()
            && let Ok(am) = ApplicationManager::load_from_file(&ap)
        {
            self.apps = am;
            if self
                .apps
                .rules
                .get(self.selected_app_idx)
                .is_none_or(|r| r.kind == AppTargetKind::Ignored)
            {
                self.select_app(
                    self.apps
                        .rules
                        .iter()
                        .position(|r| r.kind != AppTargetKind::Ignored)
                        .unwrap_or(0),
                );
            }
        }
        self.daemon.apply_config(self.config.clone());
        self.daemon.gestures = self.gestures.clone();
        self.refresh_app_rules();
    }

    /// Switches active language and rebuilds [`Translator`].
    pub fn set_language(&mut self, tag: &str) {
        self.config.language = tag.to_string();
        self.translator = Translator::for_locale(tag, self.locales_dir.as_deref());
        self.sync_config();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gs_core::ThemeMode;

    #[test]
    fn mouse_preview_refreshes_bindings_during_a_drag() {
        let mut state = UiState::load();
        let window = gs_core::WindowContext {
            executable: "chrome.exe".into(),
            ..Default::default()
        };
        let points = state
            .gestures
            .gestures()
            .iter()
            .find(|g| g.name == "L形")
            .unwrap()
            .point_patterns[0]
            .points
            .clone();
        let preview_action = |state: &mut UiState| {
            let daemon = &mut state.daemon;
            state
                .mouse_preview
                .get_or_insert_with(|| MousePreview::new(&daemon.apps, &window))
                .recognize(
                    &mut daemon.gestures,
                    &points,
                    &daemon.config,
                    daemon.capture.mode,
                )
                .and_then(|(_, action)| action)
        };
        assert_eq!(
            preview_action(&mut state).as_deref(),
            Some("关闭当前标签页")
        );
        let chrome = state
            .apps
            .rules
            .iter_mut()
            .find(|r| r.kind == AppTargetKind::User && r.matches_window(&window))
            .unwrap();
        chrome.is_enabled = false;
        state.refresh_app_rules();
        assert_eq!(preview_action(&mut state).as_deref(), Some("复制 (Ctrl+C)"));
        state.cancel_mouse_capture();
        assert!(state.mouse_preview.is_none());
    }

    #[test]
    fn ui_state_defaults_theme_and_empty_pad_guard() {
        let mut state = UiState::load();
        assert_eq!(NavTab::all().len(), 9);
        assert!(state.gestures.gestures().len() >= 40);
        assert!(state.gestures.gestures().iter().any(|g| g.name == "L形" && g.point_patterns[0].points.len() == 1));
        assert!(state.gestures.gestures().iter().any(|g| g.name == "G形" && g.point_patterns[0].points.len() == 1));
        assert!(state.apps.rules.iter().any(|r| r.name == "Google Chrome 浏览器"));
        assert!(state.apps.rules.iter().any(|r| {
            r.kind == AppTargetKind::Global
                && r.actions
                    .iter()
                    .any(|a| a.name == "返回桌面 (Win+D)" && a.gesture_name == "左右滑")
                && r.actions
                    .iter()
                    .any(|a| a.name == "打开或切换 Chrome 浏览器" && a.gesture_name == "G形")
        }));
        assert!(!state.apps.is_window_ignored(&gs_core::WindowContext {
            executable: "chrome.exe".into(),
            ..Default::default()
        }));
        assert!(!state.apps.is_window_ignored(&gs_core::WindowContext {
            executable: "msedgewebview2.exe".into(),
            ..Default::default()
        }));
        for other_browser in ["msedge.exe", "firefox.exe", "360se.exe", "qqbrowser.exe", "opera.exe"] {
            assert!(
                state.apps.is_window_ignored(&gs_core::WindowContext {
                    executable: other_browser.into(),
                    ..Default::default()
                }),
                "{other_browser} should be excluded by default"
            );
        }
        assert!(!state.radial_menus.menus.is_empty());

        // Mouse-first & Light theme defaults
        let cfg = AppConfig::default();
        assert_eq!(cfg.theme_mode, ThemeMode::Light);
        assert_eq!(cfg.mouse_gesture_button, gs_core::MouseButton::Right);
        assert!(!cfg.tip_tap_enabled);
        assert!(!cfg.edge_interactions_enabled);
        assert!(!GsTheme::from_mode(ThemeMode::Light, false, false).is_dark);
        assert!(!GsTheme::from_mode(ThemeMode::System, false, false).is_dark);

        // Accessibility large controls & theme mode + strict >= 14px minimum typography check
        for mode in [ThemeMode::System, ThemeMode::Dark, ThemeMode::Light, ThemeMode::HighContrast] {
            for large in [false, true] {
                let t = GsTheme::from_mode(mode, false, large);
                assert!(t.meta_px() >= 14.0);
                assert!(t.body_px() >= 14.0);
                assert!(t.subhead_px() >= t.body_px());
                assert!(t.title_px() >= t.subhead_px());
            }
        }
        state.config.theme_mode = ThemeMode::Dark;
        state.config.accessibility_large_controls = true;
        let dark_large = state.theme();
        assert!(dark_large.is_dark && dark_large.large_controls);
        state.config.accessibility_large_controls = false;
        let dark_std = state.theme();
        assert!(dark_std.is_dark && !dark_std.large_controls);

        // Guard prevents persisting empty drawing pad
        state.pad_strokes.clear();
        state.save_pad_as_gesture();
        assert_eq!(state.status_banner.as_deref(), Some("请先在画板中绘制手势轨迹"));

        // Pad local coordinate mapping & clamping prevents off-screen offset bug
        *state.pad_bounds.lock().unwrap() = (700.0, 200.0, 310.0, 220.0);
        assert_eq!(state.window_to_pad_point(800.0, 300.0), Point2::new(100, 100));
        assert_eq!(state.window_to_pad_point(200.0, 900.0), Point2::new(0, 220));

        // Intent Scroll trace completion through unified finish_active_pad_stroke
        let draft = vec![vec![Point2::new(20, 15), Point2::new(30, 15)]];
        state.pad_strokes = draft.clone();
        state.pad_mode = PadMode::IntentScroll;
        state.active_pad_stroke = (0..8).map(|i| Point2::new(50, i * 20)).collect();
        state.finish_active_pad_stroke();
        assert_eq!(state.intent_stroke.len(), 8);
        assert_eq!(state.pad_strokes, draft);
        assert_eq!(state.intent_samples.len(), 1);
        assert_eq!(state.intent_samples[0].label, IntentLabel::Scroll);
    }

    #[test]
    fn ignored_presets_and_batch_process_disabling() {
        use crate::pages::ignored_presets::{
            PRESET_GROUPS, add_ignored_batch, add_ignored_from_input, parse_process_list,
            preset_group_stats, remove_ignored, set_ignored_enabled,
        };
        use gs_core::{ApplicationManager, WindowContext};

        let mut apps = ApplicationManager::default();
        let office = &PRESET_GROUPS[0];
        assert_eq!(office.id, "Microsoft Office");

        // Parse mixed delimiters, space-separated .exe, paths, missing .exe, and multi-word exe
        let parsed = parse_process_list(
            "WINWORD.EXE; excel, C:\\Apps\\powerpnt.exe | onenote.exe olk.exe\nLeague of Legends.exe, WINWORD",
        );
        assert_eq!(
            parsed,
            vec![
                "WINWORD.EXE",
                "excel.exe",
                "powerpnt.exe",
                "onenote.exe",
                "olk.exe",
                "League of Legends.exe"
            ]
        );

        // One-click preset group add & deduplication
        let added = add_ignored_batch(&mut apps, office.id, office.processes);
        assert_eq!(added, office.processes.len());
        assert_eq!(add_ignored_batch(&mut apps, office.id, office.processes), 0);
        assert_eq!(preset_group_stats(&apps, office), (office.processes.len(), office.processes.len()));
        assert!(apps.is_window_ignored(&WindowContext {
            executable: "EXCEL.EXE".into(),
            ..Default::default()
        }));

        // Batch add custom list skips already-ignored WinWord and adds notepad++.exe
        let custom_added = add_ignored_from_input(&mut apps, "自定义批量", "winword.exe; notepad++");
        assert_eq!(custom_added, 1);

        // Pause Office group, keep custom rule active, then clear paused
        assert_eq!(set_ignored_enabled(&mut apps, "Microsoft Office", false), office.processes.len());
        assert!(!apps.is_window_ignored(&WindowContext {
            executable: "WINWORD.EXE".into(),
            ..Default::default()
        }));
        assert!(apps.is_window_ignored(&WindowContext {
            executable: "notepad++.exe".into(),
            ..Default::default()
        }));
        let mut selected = apps.rules.len();
        let mut user = apps.rules[selected - 1].clone();
        user.kind = AppTargetKind::User;
        user.name = "选中的应用".into();
        apps.rules.push(user);
        assert_eq!(
            remove_ignored(&mut apps, &mut selected, None),
            office.processes.len()
        );
        assert_eq!(apps.rules[selected].name, "选中的应用");
        let preceding = selected - 1;
        assert_eq!(remove_ignored(&mut apps, &mut selected, Some(preceding)), 1);
        assert_eq!(apps.rules[selected].name, "选中的应用");
        let protected = selected;
        assert_eq!(remove_ignored(&mut apps, &mut selected, Some(protected)), 0);
        assert_eq!(preset_group_stats(&apps, office), (0, 0));
    }

    #[test]
    fn merge_defaults_upgrades_collinear_retrace_templates_and_keeps_custom_ones() {
        let legacy_lr = Gesture {
            name: "左右滑".into(),
            point_patterns: vec![PointPattern::new(
                vec![vec![Point2::new(200, 100), Point2::new(20, 100), Point2::new(200, 100)]],
                false,
            )],
        };
        let custom_rl = Gesture {
            name: "右左滑".into(),
            point_patterns: vec![PointPattern::new(
                vec![vec![Point2::new(20, 100), Point2::new(200, 140), Point2::new(20, 180)]],
                false,
            )],
        };
        let mut gm = GestureManager::new(vec![legacy_lr, custom_rl]);
        let mut am = ApplicationManager::default();
        let (gest_changed, apps_changed) = merge_pending_defaults(&mut gm, &mut am, 0);
        assert!(gest_changed);
        assert!(apps_changed);

        let upgraded_lr = gm.gestures().iter().find(|g| g.name == "左右滑").unwrap();
        assert!(!is_degenerate_collinear_retrace(upgraded_lr));

        let preserved_rl = gm.gestures().iter().find(|g| g.name == "右左滑").unwrap();
        assert_eq!(preserved_rl.point_patterns[0].points[0].last(), Some(&Point2::new(20, 180)));

        assert!(gm.gestures().iter().any(|g| g.name == "G形"));
        assert!(!am.is_window_ignored(&gs_core::WindowContext {
            executable: "chrome.exe".into(),
            ..Default::default()
        }));
        assert!(am.is_window_ignored(&gs_core::WindowContext {
            executable: "msedge.exe".into(),
            ..Default::default()
        }));
        assert!(am.is_window_ignored(&gs_core::WindowContext {
            executable: "firefox.exe".into(),
            ..Default::default()
        }));
    }

    #[test]
    fn merge_defaults_v3_adds_compat_ignores_idempotently() {
        let mut gm = GestureManager::new(vec![]);
        let mut am = ApplicationManager::default();

        let (_, apps_changed) = merge_pending_defaults(&mut gm, &mut am, 2);
        assert!(apps_changed);
        for exe in ["acad.exe", "mstsc.exe"] {
            assert!(
                am.rules.iter().any(|r| {
                    r.kind == AppTargetKind::Ignored
                        && r.is_enabled
                        && r.match_string.eq_ignore_ascii_case(exe)
                }),
                "missing default ignored rule for {exe}"
            );
        }

        let (_, second_changed) = merge_pending_defaults(&mut gm, &mut am, 2);
        assert!(!second_changed);
    }

    #[test]
    fn add_and_delete_user_app_and_bind_action_gesture() {
        let mut state = UiState::load();
        let initial_len = state.apps.rules.len();

        // Protecting Global rule from deletion
        assert!(!state.delete_app_rule(0));
        assert_eq!(state.apps.rules.len(), initial_len);

        // Adding a User app selects it and allows editing & deleting
        let added_idx = state.add_user_app();
        assert_eq!(added_idx, initial_len);
        assert_eq!(state.selected_app_idx, added_idx);
        assert_eq!(state.apps.rules[added_idx].kind, AppTargetKind::User);

        // Add a new action inside the new app, bind an existing template, then bind a newly drawn gesture
        state.apps.rules[added_idx].actions.push(Action {
            name: "新建动作".into(),
            gesture_name: "上滑".into(),
            condition: String::new(),
            is_enabled: true,
            activate_window: None,
            commands: Vec::new(),
            continuous_gesture: None,
            ignored_devices: 0,
        });
        state.selected_action_idx = 0;

        assert!(state.bind_selected_action_gesture("G形"));
        assert_eq!(state.apps.rules[added_idx].actions[0].gesture_name, "G形");

        state.pad_strokes = vec![vec![
            Point2::new(20, 20),
            Point2::new(120, 20),
            Point2::new(120, 120),
        ]];
        state.draft_name = "手势_动作测试".into();
        let saved = state.save_pad_and_bind_to_selected_action();
        assert_eq!(saved.as_deref(), Some("手势_动作测试"));
        assert_eq!(
            state.apps.rules[added_idx].actions[0].gesture_name,
            "手势_动作测试"
        );
        assert!(
            state
                .gestures
                .gestures()
                .iter()
                .any(|g| g.name == "手势_动作测试")
        );

        // A gap in automatic names must not overwrite a later template.
        let mut existing = state.gestures.gestures()[0].clone();
        let suffix = state.gestures.gestures().len() + 2;
        existing.name = format!("自定义手势_{suffix}");
        state.gestures.upsert_gesture(existing);
        let count = state.gestures.gestures().len();
        state.pad_strokes = vec![vec![Point2::new(0, 0), Point2::new(20, 20)]];
        let generated = state.save_pad_as_gesture().expect("saved template");
        assert_ne!(generated, format!("自定义手势_{suffix}"));
        assert_eq!(state.gestures.gestures().len(), count + 1);

        // Deleting the added User app removes it cleanly & clamps selected_app_idx
        assert!(state.delete_app_rule(added_idx));
        assert_eq!(state.apps.rules.len(), initial_len);
        assert!(state.selected_app_idx < state.apps.rules.len());
    }

    #[test]
    fn action_helpers_conflict_override_validation_and_reorder() {
        let mut state = UiState::load();
        let app_idx = state.add_user_app();
        assert!(UiState::validate_app_match(&state.apps.rules[app_idx]).is_none());

        state.apps.rules[app_idx].match_string.clear();
        assert!(UiState::validate_app_match(&state.apps.rules[app_idx]).is_some());

        state.apps.rules[app_idx].match_string = "[invalid".into();
        state.apps.rules[app_idx].is_regex = true;
        let warning = UiState::validate_app_match(&state.apps.rules[app_idx]).unwrap();
        assert!(warning.contains("关闭“正则匹配”"));
        assert!(!warning.contains("regex parse error"));

        state.apps.rules[app_idx].match_string = r"chrome\.exe".into();
        assert!(UiState::validate_app_match(&state.apps.rules[app_idx]).is_none());

        // New action picks an unbound gesture and duplicating it avoids immediate conflict
        assert!(state.create_new_action());
        let first_gest = state.apps.rules[app_idx].actions[0].gesture_name.clone();
        assert!(!first_gest.is_empty());
        assert!(state.duplicate_selected_action());
        assert_eq!(state.apps.rules[app_idx].actions.len(), 2);
        let second_gest = state.apps.rules[app_idx].actions[1].gesture_name.clone();
        assert_ne!(first_gest, second_gest);
        assert!(state.action_gesture_conflicts(app_idx, 0).is_empty());

        // Force conflict & verify detection
        state.apps.rules[app_idx].actions[1].gesture_name = first_gest.clone();
        assert_eq!(state.action_gesture_conflicts(app_idx, 0).len(), 1);
        assert_eq!(state.action_gesture_conflicts(app_idx, 1).len(), 1);

        // Global override detection on User app
        assert!(state.global_override_name(app_idx, "L形").is_some());

        // Legacy commands store the target itself instead of a JSON object.
        let mut command = state.apps.rules[app_idx].actions[0].commands[0].clone();
        command.command_settings = r"C:\Program Files\Example\app.exe".into();
        assert_eq!(
            crate::pages::actions_commands::launch_settings(&command).path,
            command.command_settings
        );
        command.command_settings = "echo test".into();
        assert_eq!(
            crate::pages::actions_commands::script_settings(&command).command,
            "echo test"
        );
        command.command_settings = r#"{"Path":"example.exe","Arguments":"--open"}"#.into();
        let launch = crate::pages::actions_commands::launch_settings(&command);
        assert_eq!(
            (launch.path.as_str(), launch.arguments.as_str()),
            ("example.exe", "--open")
        );

        // Reorder & safe delete
        state.selected_action_idx = 1;
        assert!(state.move_selected_action(true));
        assert_eq!(state.selected_action_idx, 0);
        assert!(state.delete_selected_action());
        assert_eq!(state.apps.rules[app_idx].actions.len(), 1);

        assert!(state.delete_app_rule(app_idx));
    }
}
