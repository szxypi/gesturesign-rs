//! Common software preset groups and batch ignored-process helpers.

use gs_core::{AppRule, AppTargetKind, ApplicationManager, MatchUsing};

/// Predefined group of common applications often excluded from gesture recognition.
#[derive(Debug, Clone, Copy)]
pub struct SoftwarePresetGroup {
    /// Group key and display title.
    pub id: &'static str,
    /// Short human-readable summary of covered software.
    pub description: &'static str,
    /// `(DisplayName, ExecutableName)` entries in this group.
    pub processes: &'static [(&'static str, &'static str)],
}

/// Group ID for the built-in non-Chrome browser exclusion preset group.
pub const OTHER_BROWSERS_GROUP_ID: &str = "其他浏览器 (除 Chrome 外)";

/// Group ID for the built-in CAD and 3D modeling software exclusion preset group.
pub const CAD_3D_GROUP_ID: &str = "CAD 与三维建模";

/// Preset groups excluded by default for cross-app mouse compatibility.
pub const DEFAULT_COMPAT_GROUP_IDS: &[&str] =
    &["游戏与启动器", CAD_3D_GROUP_ID, "远程桌面与虚拟机"];

/// Built-in common software groups shown in the Ignored Applications view.
pub const PRESET_GROUPS: &[SoftwarePresetGroup] = &[
    SoftwarePresetGroup {
        id: "Microsoft Office",
        description: "Word / Excel / PowerPoint / Outlook / OneNote",
        processes: &[
            ("Microsoft Word", "winword.exe"),
            ("Microsoft Excel", "excel.exe"),
            ("Microsoft PowerPoint", "powerpnt.exe"),
            ("Microsoft Outlook", "outlook.exe"),
            ("New Outlook", "olk.exe"),
            ("Microsoft OneNote", "onenote.exe"),
        ],
    },
    SoftwarePresetGroup {
        id: "WPS Office",
        description: "WPS 文字 / WPS 表格 / WPS 演示 / WPS PDF",
        processes: &[
            ("WPS 文字", "wps.exe"),
            ("WPS 表格", "et.exe"),
            ("WPS 演示", "wpp.exe"),
            ("WPS PDF", "wpspdf.exe"),
        ],
    },
    SoftwarePresetGroup {
        id: "游戏与启动器",
        description: "Steam / Epic / LOL / CS2 / 原神 / 无畏契约 / Dota 2 / PUBG / 永劫无间 / OW / GTA5 / Apex / 星铁 / Minecraft",
        processes: &[
            ("Steam 客户端", "steam.exe"),
            ("Epic 游戏启动器", "EpicGamesLauncher.exe"),
            ("英雄联盟", "League of Legends.exe"),
            ("反恐精英 2 (CS2)", "cs2.exe"),
            ("原神", "YuanShen.exe"),
            ("无畏契约", "VALORANT-Win64-Shipping.exe"),
            ("Dota 2", "dota2.exe"),
            ("绝地求生 (PUBG)", "TslGame.exe"),
            ("永劫无间", "NarakaBladepoint.exe"),
            ("守望先锋", "Overwatch.exe"),
            ("侠盗猎车手 5 (GTA5)", "GTA5.exe"),
            ("Apex 英雄", "r5apex.exe"),
            ("崩坏：星穹铁道", "StarRail.exe"),
            ("我的世界 (基岩版)", "Minecraft.Windows.exe"),
        ],
    },
    SoftwarePresetGroup {
        id: "设计与开发工具",
        description: "VS Code / Visual Studio / Photoshop / Blender",
        processes: &[
            ("Visual Studio Code", "Code.exe"),
            ("Visual Studio", "devenv.exe"),
            ("Adobe Photoshop", "Photoshop.exe"),
            ("Blender 3D", "blender.exe"),
        ],
    },
    SoftwarePresetGroup {
        id: CAD_3D_GROUP_ID,
        description: "AutoCAD / SolidWorks / 3ds Max / Maya / SketchUp / Rhino / Revit / CATIA / 中望 / 浩辰 / C4D / ZBrush / Unity / UE / Blender",
        processes: &[
            ("AutoCAD", "acad.exe"),
            ("SolidWorks", "SLDWORKS.exe"),
            ("3ds Max", "3dsmax.exe"),
            ("Autodesk Maya", "maya.exe"),
            ("SketchUp", "SketchUp.exe"),
            ("Rhinoceros", "Rhino.exe"),
            ("Autodesk Revit", "Revit.exe"),
            ("CATIA", "CNEXT.exe"),
            ("中望CAD", "ZWCAD.exe"),
            ("浩辰CAD", "gcad.exe"),
            ("Cinema 4D", "Cinema 4D.exe"),
            ("ZBrush", "ZBrush.exe"),
            ("Unity 编辑器", "Unity.exe"),
            ("Unreal 编辑器", "UnrealEditor.exe"),
            ("Blender 3D", "blender.exe"),
        ],
    },
    SoftwarePresetGroup {
        id: "远程桌面与虚拟机",
        description: "MSTSC / VMware / VirtualBox / RustDesk / ToDesk / 向日葵 / AnyDesk / TeamViewer / Parsec / Hyper-V / Horizon / Moonlight",
        processes: &[
            ("微软远程桌面 (MSTSC)", "mstsc.exe"),
            ("VMware Workstation", "vmware.exe"),
            ("VirtualBox 虚拟机", "VirtualBoxVM.exe"),
            ("RustDesk 远程桌面", "rustdesk.exe"),
            ("ToDesk 远程控制", "ToDesk.exe"),
            ("向日葵远程控制", "SunloginClient.exe"),
            ("AnyDesk 远程桌面", "AnyDesk.exe"),
            ("TeamViewer", "TeamViewer.exe"),
            ("Parsec 串流", "parsecd.exe"),
            ("Hyper-V 虚拟机连接", "vmconnect.exe"),
            ("VMware Horizon Client", "vmware-view.exe"),
            ("Moonlight 串流", "Moonlight.exe"),
        ],
    },
    SoftwarePresetGroup {
        id: OTHER_BROWSERS_GROUP_ID,
        description: "默认排除除 Chrome 外自带鼠标手势的浏览器 (Edge / Firefox / 360 / QQ / Opera 等)",
        processes: &[
            ("Microsoft Edge", "msedge.exe"),
            ("Mozilla Firefox", "firefox.exe"),
            ("Opera 浏览器", "opera.exe"),
            ("Vivaldi 浏览器", "vivaldi.exe"),
            ("Brave 浏览器", "brave.exe"),
            ("Arc 浏览器", "arc.exe"),
            ("360 安全浏览器", "360se.exe"),
            ("360 极速浏览器", "360chrome.exe"),
            ("360 极速浏览器 X", "360chromex.exe"),
            ("QQ 浏览器", "qqbrowser.exe"),
            ("搜狗高速浏览器", "sogouexplorer.exe"),
            ("夸克浏览器", "quark.exe"),
            ("UC 浏览器", "ucbrowser.exe"),
            ("猎豹浏览器", "liebao.exe"),
            ("傲游浏览器", "maxthon.exe"),
            ("百分浏览器", "centbrowser.exe"),
            ("2345 加速浏览器", "2345explorer.exe"),
            ("星愿浏览器", "twinkstar.exe"),
            ("Internet Explorer", "iexplore.exe"),
        ],
    },
];

/// Returns the built-in preset group containing all excluded non-Chrome browsers.
#[must_use]
pub fn other_browsers_preset() -> &'static SoftwarePresetGroup {
    PRESET_GROUPS
        .iter()
        .find(|g| g.id == OTHER_BROWSERS_GROUP_ID)
        .expect("other browsers preset group must exist")
}

/// Adds missing default compatibility exclusion rules across games, CAD/3D, and remote desktop groups.
pub fn add_default_compat_ignores(apps: &mut ApplicationManager) -> usize {
    let mut added = 0_usize;
    for group in PRESET_GROUPS {
        if DEFAULT_COMPAT_GROUP_IDS.contains(&group.id) {
            added += add_ignored_batch(apps, group.id, group.processes);
        }
    }
    added
}

/// Normalizes a user-supplied executable token (`winword` -> `winword.exe`).
#[must_use]
pub fn normalize_exe_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_matches(|c| c == '"' || c == '\'');
    if trimmed.is_empty() {
        return None;
    }
    let filename = trimmed
        .rsplit(['\\', '/'])
        .next()
        .map(str::trim)
        .unwrap_or("");
    if filename.is_empty() {
        return None;
    }
    if filename.contains('.') {
        Some(filename.to_string())
    } else {
        Some(format!("{filename}.exe"))
    }
}

fn exe_suffix_count(s: &str) -> usize {
    let bytes = s.as_bytes();
    bytes
        .windows(4)
        .filter(|w| w.eq_ignore_ascii_case(b".exe"))
        .count()
}

/// Parses comma-, semicolon-, pipe-, newline-, or whitespace-delimited process names.
///
/// Preserves multi-word executable filenames like `League of Legends.exe` when
/// separated by `,` / `;` / `|` while also supporting space-separated `.exe` lists
/// such as `winword.exe excel.exe`.
#[must_use]
pub fn parse_process_list(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for chunk in raw.split([',', ';', '|', '\n', '\r', '\t']) {
        let trimmed = chunk.trim();
        if trimmed.is_empty() {
            continue;
        }
        let split_whitespace = trimmed.contains(char::is_whitespace)
            && (exe_suffix_count(trimmed) > 1
                || !trimmed
                    .as_bytes()
                    .last_chunk::<4>()
                    .is_some_and(|s| s.eq_ignore_ascii_case(b".exe"))
                    && !trimmed.contains('.'));
        if split_whitespace {
            for tok in trimmed.split_whitespace() {
                if let Some(norm) = normalize_exe_token(tok) {
                    push_unique_ci(&mut out, norm);
                }
            }
        } else if let Some(norm) = normalize_exe_token(trimmed) {
            push_unique_ci(&mut out, norm);
        }
    }
    out
}

fn push_unique_ci(out: &mut Vec<String>, item: String) {
    if !out
        .iter()
        .any(|existing| existing.eq_ignore_ascii_case(&item))
    {
        out.push(item);
    }
}

fn exe_tokens_equal(a: &str, b: &str) -> bool {
    let ta = a.trim();
    let tb = b.trim();
    if ta.eq_ignore_ascii_case(tb) {
        return true;
    }
    let na = normalize_exe_token(ta);
    let nb = normalize_exe_token(tb);
    matches!((na, nb), (Some(x), Some(y)) if x.eq_ignore_ascii_case(&y))
}

fn rule_covers_exe(rule: &AppRule, exe: &str) -> bool {
    if rule.kind != AppTargetKind::Ignored
        || rule.is_regex
        || !matches!(rule.match_using, MatchUsing::Executable)
    {
        return false;
    }
    rule.match_string
        .split([';', ',', '|'])
        .any(|part| exe_tokens_equal(part, exe))
}

/// Returns `(present_count, enabled_count)` for a preset software group.
#[must_use]
pub fn preset_group_stats(
    apps: &ApplicationManager,
    preset: &SoftwarePresetGroup,
) -> (usize, usize) {
    let mut present = 0_usize;
    let mut enabled = 0_usize;
    for &(_, exe) in preset.processes {
        let mut found = false;
        let mut active = false;
        for r in &apps.rules {
            if rule_covers_exe(r, exe) {
                found = true;
                if r.is_enabled {
                    active = true;
                }
            }
        }
        if found {
            present += 1;
            if active {
                enabled += 1;
            }
        }
    }
    (present, enabled)
}

/// Batch-adds missing `Ignored` executable rules from `(display_name, executable)` pairs.
pub fn add_ignored_batch(
    apps: &mut ApplicationManager,
    group: &str,
    entries: &[(&str, &str)],
) -> usize {
    let mut added = 0_usize;
    for &(name, exe) in entries {
        let Some(norm_exe) = normalize_exe_token(exe) else {
            continue;
        };
        if apps.rules.iter().any(|r| rule_covers_exe(r, &norm_exe)) {
            continue;
        }
        apps.rules.push(AppRule {
            kind: AppTargetKind::Ignored,
            name: name.to_string(),
            group: group.to_string(),
            match_using: MatchUsing::Executable,
            match_string: norm_exe,
            is_regex: false,
            is_enabled: true,
            limit_number_of_fingers: 1,
            block_touch_input_threshold: 0,
            actions: Vec::new(),
        });
        added += 1;
    }
    added
}

/// Parses raw process text and batch-adds missing `Ignored` executable rules.
pub fn add_ignored_from_input(
    apps: &mut ApplicationManager,
    group: &str,
    raw_input: &str,
) -> usize {
    let parsed = parse_process_list(raw_input);
    let owned: Vec<(String, String)> = parsed
        .into_iter()
        .map(|exe| {
            let label = exe
                .strip_suffix(".exe")
                .or_else(|| exe.strip_suffix(".EXE"))
                .unwrap_or(&exe)
                .to_string();
            (label, exe)
        })
        .collect();
    let refs: Vec<(&str, &str)> = owned
        .iter()
        .map(|(n, e)| (n.as_str(), e.as_str()))
        .collect();
    add_ignored_batch(apps, group, &refs)
}

/// Enables or pauses all `Ignored` rules (scoped to `group` when non-empty).
pub fn set_ignored_enabled(apps: &mut ApplicationManager, group: &str, enabled: bool) -> usize {
    let mut updated = 0_usize;
    for rule in &mut apps.rules {
        if rule.kind == AppTargetKind::Ignored
            && (group.is_empty() || rule.group.eq_ignore_ascii_case(group))
            && rule.is_enabled != enabled
        {
            rule.is_enabled = enabled;
            updated += 1;
        }
    }
    updated
}

/// Remove one ignored rule or all paused ignored rules. The selected app follows its row.
pub fn remove_ignored(
    apps: &mut ApplicationManager,
    selected: &mut usize,
    index: Option<usize>,
) -> usize {
    let mut removed = 0;
    let mut row = 0;
    let current = *selected;
    apps.rules.retain(|r| {
        let remove =
            r.kind == AppTargetKind::Ignored && index.map_or(!r.is_enabled, |idx| idx == row);
        if remove {
            removed += 1;
            if row < current {
                *selected -= 1;
            }
        }
        row += 1;
        !remove
    });
    removed
}
