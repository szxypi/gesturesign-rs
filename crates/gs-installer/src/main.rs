#![forbid(unsafe_code)]
#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod cli;
mod extract;
mod win_shell;
mod win_ui;

use std::env;
use std::path::{Path, PathBuf};
use std::process;

use cli::{
    InstallConfig, Mode, default_install_dir, help_text, normalize_install_dir, parse_args,
    validate_install_dir,
};
use extract::{
    APP_EXE_NAME, copy_self_as_uninstaller, extract_payload, file_size_kb, remove_installed_files,
};
use win_ui::WizardOptions;

const PAYLOAD_ZIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.zip"));
const APP_TITLE: &str = concat!("GestureSign RS ", env!("CARGO_PKG_VERSION"));

fn main() {
    let silent = env::args().any(|arg| arg == "--silent");
    let exit_code = match run() {
        Ok(()) => 0,
        Err(msg) => {
            eprintln!("gesturesign-rs-setup error: {msg}");
            if !silent && cfg!(windows) {
                win_ui::run_error_ui(&format!("{APP_TITLE} 错误"), &msg);
            }
            1
        }
    };
    process::exit(exit_code);
}

fn run() -> Result<(), String> {
    let cfg = parse_args(env::args())?;
    if cfg.show_help {
        if !cfg.silent {
            println!("{}", help_text());
        }
        return Ok(());
    }

    match cfg.mode {
        Mode::Install => run_install(&cfg),
        Mode::Uninstall => run_uninstall(&cfg),
    }
}

fn run_install(cfg: &InstallConfig) -> Result<(), String> {
    let default_dir =
        normalize_install_dir(&cfg.install_dir.clone().unwrap_or_else(default_install_dir))?;

    if cfg.silent {
        perform_install(
            &default_dir,
            !cfg.no_shortcuts,
            !cfg.no_shortcuts,
            !cfg.no_registry,
            false,
        )?;
        return Ok(());
    }

    let no_shortcuts = cfg.no_shortcuts;
    let no_registry = cfg.no_registry;
    let no_launch = cfg.no_launch;
    win_ui::run_install_ui(default_dir, move |opts: WizardOptions| {
        let dir = normalize_install_dir(Path::new(&opts.install_dir))?;
        let mk_desktop = opts.desktop_shortcut && !no_shortcuts;
        let mk_menu = opts.start_menu_shortcut && !no_shortcuts;
        let launch_after = opts.launch_after && !no_launch;
        let exe_path = perform_install(&dir, mk_desktop, mk_menu, !no_registry, launch_after)?;
        Ok((dir, exe_path, launch_after))
    });
    Ok(())
}

pub(crate) fn perform_install(
    install_dir: &Path,
    mk_desktop: bool,
    mk_menu: bool,
    write_registry: bool,
    launch_after: bool,
) -> Result<PathBuf, String> {
    let install_dir = normalize_install_dir(install_dir)?;
    win_shell::stop_running_app();

    let report = extract_payload(PAYLOAD_ZIP, &install_dir)?;
    copy_self_as_uninstaller(&install_dir)?;

    if mk_desktop || mk_menu {
        win_shell::create_shortcuts(&install_dir, mk_desktop, mk_menu)?;
    }

    if write_registry {
        let kb = file_size_kb(&report.exe_path);
        win_shell::register_uninstall_entry(&install_dir, kb)?;
    }

    if launch_after {
        win_shell::launch_installed_app(&report.exe_path)?;
    }

    Ok(report.exe_path)
}

fn run_uninstall(cfg: &InstallConfig) -> Result<(), String> {
    let install_dir = resolve_uninstall_dir(cfg.install_dir.clone())?;
    validate_install_dir(&install_dir)?;

    if cfg.silent {
        let self_delete = execute_uninstall(&install_dir, !cfg.no_shortcuts, !cfg.no_registry)?;
        if self_delete {
            win_shell::schedule_self_delete(&install_dir);
        }
        return Ok(());
    }

    let no_shortcuts = cfg.no_shortcuts;
    let no_registry = cfg.no_registry;
    let uninstall_dir = install_dir.clone();
    win_ui::run_uninstall_ui(install_dir, move || {
        let self_delete = execute_uninstall(&uninstall_dir, !no_shortcuts, !no_registry)?;
        Ok(self_delete)
    });
    Ok(())
}

fn execute_uninstall(
    install_dir: &Path,
    remove_shortcuts: bool,
    remove_registry: bool,
) -> Result<bool, String> {
    win_shell::stop_running_app();
    if remove_shortcuts {
        win_shell::remove_shortcuts()?;
    }
    if remove_registry {
        win_shell::remove_uninstall_entry()?;
    }
    remove_installed_files(install_dir)
}

fn resolve_uninstall_dir(explicit: Option<PathBuf>) -> Result<PathBuf, String> {
    let raw = if let Some(dir) = explicit {
        dir
    } else if let Ok(cur) = env::current_exe()
        && let Some(parent) = cur.parent()
        && parent.join(APP_EXE_NAME).exists()
    {
        parent.to_path_buf()
    } else if let Some(reg_dir) = win_shell::query_registered_install_dir() {
        reg_dir
    } else {
        default_install_dir()
    };
    normalize_install_dir(&raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn silent_install_and_remove_roundtrip_with_absolute_dir() {
        let tmp = TempDir::new().expect("temp dir");
        let dir = tmp.path().join("GestureSignRS");
        perform_install(&dir, false, false, false, false).expect("perform_install");
        assert!(dir.join(APP_EXE_NAME).is_file());
        assert!(dir.join(extract::ICON_FILE_NAME).is_file());
        assert!(dir.join(extract::UNINSTALL_EXE_NAME).is_file());
        assert!(dir.join("assets/locales/zh-CN.json").is_file());

        let self_delete = remove_installed_files(&dir).expect("remove_installed_files");
        assert!(!self_delete);
        assert!(!dir.exists());
    }
}
