//! Multi-language UI localization catalog (90 Windows locales + RTL support).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, OnceLock};

const ZH_CN_JSON: &str = include_str!("../../../assets/locales/zh-CN.json");
const EN_US_JSON: &str = include_str!("../../../assets/locales/en-US.json");

static EN_US_CACHE: OnceLock<Arc<HashMap<String, String>>> = OnceLock::new();
static ZH_CN_CACHE: OnceLock<Arc<HashMap<String, String>>> = OnceLock::new();

fn embedded_en_us() -> Arc<HashMap<String, String>> {
    Arc::clone(EN_US_CACHE.get_or_init(|| Arc::new(parse_map(EN_US_JSON))))
}

fn embedded_zh_cn() -> Arc<HashMap<String, String>> {
    Arc::clone(ZH_CN_CACHE.get_or_init(|| Arc::new(parse_map(ZH_CN_JSON))))
}

/// Metadata describing an available UI locale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocaleInfo {
    /// BCP-47 tag (e.g. `zh-CN`, `en-US`, `ar-SA`).
    pub tag: String,
    /// Native / display label.
    pub display_name: String,
    /// Whether this locale uses right-to-left layout (`ar`, `fa`, `he`, `ur`, `ug`).
    pub is_rtl: bool,
}

/// Runtime localization translator with fallback chain:
/// `selected locale -> base language -> en-US -> raw key`.
///
/// # Examples
///
/// ```
/// use gs_i18n::Translator;
///
/// let tr = Translator::for_locale("zh-CN", None);
/// assert_eq!(tr.t("Actions"), "动作");
/// assert_eq!(tr.format1("Add a command to {0}", "Chrome"), "添加命令到Chrome");
/// assert!(!tr.is_rtl());
///
/// let ar = Translator::for_locale("ar-SA", None);
/// assert!(ar.is_rtl());
/// ```
#[derive(Debug, Clone)]
pub struct Translator {
    locale: String,
    is_rtl: bool,
    primary: Arc<HashMap<String, String>>,
    fallback: Arc<HashMap<String, String>>,
}

impl Translator {
    /// Builds a translator for `locale`, optionally loading extra `.json` files from `locales_dir`.
    #[must_use]
    pub fn for_locale(locale: &str, locales_dir: Option<&Path>) -> Self {
        let fallback = embedded_en_us();
        let primary = if locale.eq_ignore_ascii_case("zh-CN") {
            embedded_zh_cn()
        } else if locale.eq_ignore_ascii_case("en-US") {
            Arc::clone(&fallback)
        } else if let Some(dir) = locales_dir {
            load_locale_file(dir, locale)
                .map(Arc::new)
                .unwrap_or_else(|| Arc::clone(&fallback))
        } else {
            Arc::clone(&fallback)
        };

        Self {
            locale: locale.to_string(),
            is_rtl: is_rtl_locale(locale),
            primary,
            fallback,
        }
    }

    /// Active BCP-47 locale tag.
    #[must_use]
    pub fn locale(&self) -> &str {
        &self.locale
    }

    /// True if active locale requires right-to-left layout.
    #[must_use]
    pub const fn is_rtl(&self) -> bool {
        self.is_rtl
    }

    /// Looks up a localized string, falling back to `en-US` and then `key`.
    #[must_use]
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.primary
            .get(key)
            .or_else(|| self.fallback.get(key))
            .map_or(key, String::as_str)
    }

    /// Formats a `{0}` placeholder template.
    #[must_use]
    pub fn format1(&self, key: &str, arg0: &str) -> String {
        self.t(key).replace("{0}", arg0)
    }

    /// Formats a `{0}`, `{1}` placeholder template.
    #[must_use]
    pub fn format2(&self, key: &str, arg0: &str, arg1: &str) -> String {
        self.t(key).replace("{0}", arg0).replace("{1}", arg1)
    }

    /// Lists available locales from `locales_dir` (or built-in defaults if directory unavailable).
    #[must_use]
    pub fn available_locales(locales_dir: Option<&Path>) -> Vec<LocaleInfo> {
        let mut tags = Vec::new();
        if let Some(dir) = locales_dir
            && let Ok(entries) = fs::read_dir(dir)
        {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("json")
                    && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                {
                    tags.push(stem.to_string());
                }
            }
        }
        if tags.is_empty() {
            tags = vec!["zh-CN".into(), "en-US".into(), "ja-JP".into(), "ar-SA".into()];
        }
        tags.sort();
        tags.dedup();
        tags.into_iter()
            .map(|tag| LocaleInfo {
                is_rtl: is_rtl_locale(&tag),
                display_name: locale_display_name(&tag),
                tag,
            })
            .collect()
    }
}

/// Checks whether a BCP-47 tag belongs to an RTL script (`ar`, `fa`, `he`, `ur`, `ug`).
#[must_use]
pub fn is_rtl_locale(tag: &str) -> bool {
    let lower = tag.to_ascii_lowercase();
    let lang = lower.split('-').next().unwrap_or("");
    matches!(lang, "ar" | "fa" | "he" | "iw" | "ur" | "ug")
}

fn load_locale_file(dir: &Path, locale: &str) -> Option<HashMap<String, String>> {
    let exact = dir.join(format!("{locale}.json"));
    if let Ok(raw) = fs::read_to_string(exact) {
        return Some(parse_map(&raw));
    }
    let prefix = locale.split('-').next()?;
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if let Some(stem) = p.file_stem().and_then(|s| s.to_str())
            && stem.split('-').next().is_some_and(|l| l.eq_ignore_ascii_case(prefix))
            && let Ok(raw) = fs::read_to_string(&p)
        {
            return Some(parse_map(&raw));
        }
    }
    None
}

fn parse_map(raw: &str) -> HashMap<String, String> {
    serde_json::from_str(raw.trim_start_matches('\u{feff}')).unwrap_or_default()
}

fn locale_display_name(tag: &str) -> String {
    match tag {
        "zh-CN" => "简体中文 (zh-CN)".into(),
        "zh-TW" => "繁體中文 (zh-TW)".into(),
        "en-US" => "English (en-US)".into(),
        "en-GB" => "English (en-GB)".into(),
        "ja-JP" => "日本語 (ja-JP)".into(),
        "ko-KR" => "한국어 (ko-KR)".into(),
        "ar-SA" => "العربية (ar-SA) [RTL]".into(),
        "fa-IR" => "فارسی (fa-IR) [RTL]".into(),
        "he-IL" => "עברית (he-IL) [RTL]".into(),
        "ur-PK" => "اردو (ur-PK) [RTL]".into(),
        "ug-CN" => "ئۇيغۇرچە (ug-CN) [RTL]".into(),
        _ => tag.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translator_fallbacks_and_rtl() {
        let zh = Translator::for_locale("zh-CN", None);
        assert_eq!(zh.locale(), "zh-CN");
        assert!(!zh.is_rtl());
        assert_eq!(zh.t("Actions"), "动作");
        assert_eq!(zh.format1("Add a command to {0}", "Edge"), "添加命令到Edge");
        assert_eq!(zh.format2("Pair {0} -> {1}", "A", "B"), "Pair A -> B");
        assert_eq!(zh.t("NonExistentKey_XYZ"), "NonExistentKey_XYZ");

        let ar = Translator::for_locale("ar-SA", None);
        assert!(ar.is_rtl());
        assert!(is_rtl_locale("fa-IR"));
        assert!(is_rtl_locale("he-IL"));
        assert!(is_rtl_locale("ur-PK"));
        assert!(is_rtl_locale("ug-CN"));
        assert!(!is_rtl_locale("ja-JP"));

        let locales = Translator::available_locales(None);
        assert!(locales.len() >= 4);
    }

    #[test]
    fn translator_loads_locales_dir_on_disk() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/locales");
        let ja = Translator::for_locale("ja-JP", Some(&dir));
        assert!(!ja.is_rtl());
        assert_ne!(ja.t("Actions"), "Actions");

        // Base language fallback when region tag (e.g. fr-CA) falls back to fr-FR on disk
        let fr_ca = Translator::for_locale("fr-CA", Some(&dir));
        assert_eq!(fr_ca.t("About"), "À propos");

        // Validate every single one of the 90 locale JSON files on disk parses cleanly
        let locales = Translator::available_locales(Some(&dir));
        assert_eq!(locales.len(), 90);
        for info in &locales {
            let path = dir.join(format!("{}.json", info.tag));
            let raw = fs::read_to_string(&path).expect("read locale json");
            let parsed: HashMap<String, String> =
                serde_json::from_str(raw.trim_start_matches('\u{feff}'))
                    .unwrap_or_else(|e| panic!("invalid locale {}: {e}", info.tag));
            assert!(!parsed.is_empty(), "empty locale {}", info.tag);
            let tr = Translator::for_locale(&info.tag, Some(&dir));
            assert!(!tr.t("Actions").is_empty(), "empty translation in {}", info.tag);
        }
    }
}
