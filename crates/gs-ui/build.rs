//! Embeds Windows application icon, HiDPI manifest, and version metadata into `gs-ui.exe`.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let ico_path = manifest_dir.join("../../assets/images/icon.ico");
    println!("cargo:rerun-if-changed={}", ico_path.display());
    if !ico_path.is_file() {
        return;
    }

    let pkg_ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "2.0.0".to_owned());
    let ver_major = env::var("CARGO_PKG_VERSION_MAJOR").unwrap_or_else(|_| "2".to_owned());
    let ver_minor = env::var("CARGO_PKG_VERSION_MINOR").unwrap_or_else(|_| "0".to_owned());
    let ver_patch = env::var("CARGO_PKG_VERSION_PATCH").unwrap_or_else(|_| "0".to_owned());

    let rc_path = out_dir.join("gs_ui.rc");
    let res_path = out_dir.join("gs_ui.res");

    let ico_escaped = ico_path.to_string_lossy().replace('\\', "\\\\");
    let rc = format!(
        r#"1 ICON "{ico_escaped}"

1 VERSIONINFO
FILEVERSION {ver_major},{ver_minor},{ver_patch},0
PRODUCTVERSION {ver_major},{ver_minor},{ver_patch},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "GestureSign RS"
            VALUE "FileDescription", "GestureSign RS {pkg_ver}"
            VALUE "FileVersion", "{pkg_ver}.0"
            VALUE "InternalName", "gs-ui"
            VALUE "OriginalFilename", "gs-ui.exe"
            VALUE "ProductName", "GestureSign RS"
            VALUE "ProductVersion", "{pkg_ver}.0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
    );
    fs::write(&rc_path, rc).expect("write gs_ui.rc");

    let Some(rc_tool) = find_rc_tool() else {
        return;
    };
    let status = if rc_tool.contains("llvm-rc") {
        Command::new(&rc_tool)
            .args(["/FO"])
            .arg(&res_path)
            .arg(&rc_path)
            .status()
            .expect("invoke llvm-rc")
    } else {
        Command::new(&rc_tool)
            .args(["/nologo", "/fo"])
            .arg(&res_path)
            .arg(&rc_path)
            .status()
            .expect("invoke rc.exe")
    };
    if status.success() {
        println!("cargo:rustc-link-arg-bin=gs-ui={}", res_path.display());
    }
}

fn find_rc_tool() -> Option<String> {
    let candidates: &[&str] = if cfg!(windows) {
        &["rc.exe", "llvm-rc"]
    } else {
        &["/usr/lib/llvm-21/bin/llvm-rc", "llvm-rc", "rc.exe"]
    };
    for candidate in candidates {
        let probe = if candidate.contains("llvm-rc") { "--help" } else { "/?" };
        if Command::new(candidate)
            .arg(probe)
            .output()
            .map(|o| o.status.success() || !o.stdout.is_empty() || !o.stderr.is_empty())
            .unwrap_or(false)
        {
            return Some((*candidate).to_owned());
        }
    }
    None
}
