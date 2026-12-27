use std::env;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Install,
    Uninstall,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InstallConfig {
    pub mode: Mode,
    pub silent: bool,
    pub install_dir: Option<PathBuf>,
    pub no_shortcuts: bool,
    pub no_registry: bool,
    pub no_launch: bool,
    pub show_help: bool,
}

pub fn parse_args<I, S>(args: I) -> Result<InstallConfig, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut cfg = InstallConfig::default();
    let mut iter = args.into_iter();
    let _program = iter.next();

    while let Some(arg) = iter.next() {
        let s = arg.as_ref();
        match s {
            "--uninstall" => cfg.mode = Mode::Uninstall,
            "--silent" => cfg.silent = true,
            "--no-shortcuts" => cfg.no_shortcuts = true,
            "--no-registry" => cfg.no_registry = true,
            "--no-launch" => cfg.no_launch = true,
            "--help" | "-h" => cfg.show_help = true,
            "--install-dir" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "missing value for --install-dir".to_owned())?;
                let trimmed = val.as_ref().trim();
                if trimmed.is_empty() {
                    return Err("--install-dir cannot be empty".to_owned());
                }
                cfg.install_dir = Some(PathBuf::from(trimmed));
            }
            _ if s.starts_with("--install-dir=") => {
                let val = s.trim_start_matches("--install-dir=").trim();
                if val.is_empty() {
                    return Err("--install-dir cannot be empty".to_owned());
                }
                cfg.install_dir = Some(PathBuf::from(val));
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    if let Some(dir) = &cfg.install_dir {
        validate_install_dir(dir)?;
    }

    Ok(cfg)
}

pub fn default_install_dir() -> PathBuf {
    if let Ok(local) = env::var("LOCALAPPDATA") {
        let trimmed = local.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("GestureSignRS");
        }
    }
    if let Ok(profile) = env::var("USERPROFILE") {
        let trimmed = profile.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed)
                .join("AppData")
                .join("Local")
                .join("GestureSignRS");
        }
    }
    if cfg!(windows) {
        PathBuf::from(r"C:\Users\Public\GestureSignRS")
    } else {
        env::temp_dir().join("GestureSignRS")
    }
}

pub fn validate_install_dir(path: &Path) -> Result<(), String> {
    let raw = path.to_string_lossy();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("install directory cannot be empty".to_owned());
    }
    if trimmed.chars().any(char::is_control) || trimmed.contains('"') {
        return Err(format!(
            "install directory contains invalid characters: {}",
            path.display()
        ));
    }
    if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
        return Err(format!(
            "refusing UNC network install directory: {}",
            path.display()
        ));
    }
    let normalized = trimmed.replace('/', "\\");
    let stripped = normalized.trim_end_matches('\\');
    let lower = stripped.to_ascii_lowercase();
    let is_drive_root = stripped.len() == 2
        && stripped.as_bytes()[0].is_ascii_alphabetic()
        && stripped.as_bytes()[1] == b':';
    if stripped.is_empty()
        || is_drive_root
        || lower.ends_with(":\\windows")
        || lower.ends_with(":\\windows\\system32")
        || lower.ends_with(":\\windows\\syswow64")
    {
        return Err(format!(
            "refusing root or system directory as install target: {}",
            path.display()
        ));
    }
    for segment in raw.split(['\\', '/']) {
        let part = segment.trim().to_ascii_lowercase();
        if part == ".gesturesignv2" {
            return Err(format!(
                "refusing to overwrite user config directory: {}",
                path.display()
            ));
        }
    }
    Ok(())
}

pub(crate) fn absolutize_path(path: &Path) -> Result<PathBuf, String> {
    if !cfg!(windows) && is_windows_absolute_syntax(path) {
        return Ok(path.to_path_buf());
    }
    std::path::absolute(path)
        .map_err(|e| format!("failed resolving path {}: {e}", path.display()))
}

pub fn normalize_install_dir(path: &Path) -> Result<PathBuf, String> {
    validate_install_dir(path)?;
    let abs = absolutize_path(path)?;
    validate_install_dir(&abs)?;
    Ok(abs)
}

fn is_windows_absolute_syntax(path: &Path) -> bool {
    let raw = path.to_string_lossy();
    let bytes = raw.as_bytes();
    raw.starts_with(r"\\")
        || (bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'\\' || bytes[2] == b'/'))
}

pub fn help_text() -> &'static str {
    concat!(
        "GestureSign RS ",
        env!("CARGO_PKG_VERSION"),
        " Setup\n\n\
Usage: gesturesign-rs-setup.exe [OPTIONS]\n\n\
Options:\n  \
  --install-dir <PATH>   Install or uninstall directory (default: %LOCALAPPDATA%\\GestureSignRS)\n  \
  --silent               Run without wizard or confirmation dialogs\n  \
  --no-shortcuts         Skip Desktop and Start Menu shortcuts\n  \
  --no-registry          Skip HKCU Uninstall registry entry\n  \
  --no-launch            Do not launch GestureSign RS after installation\n  \
  --uninstall            Uninstall GestureSign RS (preserves %USERPROFILE%\\.GestureSignV2)\n  \
  -h, --help             Show this help message\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_install_and_uninstall_flags() {
        let cfg = parse_args(["gesturesign-rs-setup.exe"]).expect("defaults");
        assert_eq!(cfg.mode, Mode::Install);
        assert!(!cfg.silent);

        let silent = parse_args([
            "gesturesign-rs-setup.exe",
            "--silent",
            "--install-dir=D:\\Apps\\GestureSignRS",
            "--no-shortcuts",
            "--no-registry",
            "--no-launch",
        ])
        .expect("silent args");
        assert!(silent.silent);
        assert!(silent.no_shortcuts);
        assert_eq!(silent.install_dir, Some(PathBuf::from(r"D:\Apps\GestureSignRS")));

        assert!(validate_install_dir(Path::new(r"C:\")).is_err());
        assert!(validate_install_dir(Path::new(r"C:\Users\u\.GestureSignV2")).is_err());
    }
}
