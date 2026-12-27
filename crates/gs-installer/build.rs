//! Builds the embedded ZIP payload (`gs-ui.exe`, `icon.ico`, `assets/locales/*.json`)
//! and compiles Windows resources/manifest for `gesturesign-rs-setup.exe`.

use std::env;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let payload_path = out_dir.join("payload.zip");

    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        write_synthetic_payload(&payload_path);
        return;
    }

    println!("cargo:rerun-if-env-changed=GS_UI_EXE_PATH");
    let exe_path = env::var_os("GS_UI_EXE_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let target_triple_exe =
                manifest_dir.join("../../target/x86_64-pc-windows-msvc/release/gs-ui.exe");
            if target_triple_exe.is_file() {
                target_triple_exe
            } else {
                manifest_dir.join("../../target/release/gs-ui.exe")
            }
        });
    let ico_path = manifest_dir.join("../../assets/images/icon.ico");
    let locales_dir = manifest_dir.join("../../assets/locales");

    println!("cargo:rerun-if-changed={}", exe_path.display());
    println!("cargo:rerun-if-changed={}", ico_path.display());
    println!("cargo:rerun-if-changed={}", locales_dir.display());

    assert!(
        exe_path.is_file(),
        "missing release binary at {} (build gs-ui for x86_64-pc-windows-msvc --release first)",
        exe_path.display()
    );
    assert!(ico_path.is_file(), "missing icon at {}", ico_path.display());

    let exe_bytes = fs::read(&exe_path).expect("read gs-ui.exe");
    let ico_bytes = fs::read(&ico_path).expect("read icon.ico");
    let mut locales = Vec::new();
    if locales_dir.is_dir()
        && let Ok(entries) = fs::read_dir(&locales_dir)
    {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("json")
                && let Some(name) = path.file_name().and_then(|n| n.to_str())
                && let Ok(data) = fs::read(&path)
            {
                locales.push((format!("assets/locales/{name}"), data));
            }
        }
        locales.sort_by(|a, b| a.0.cmp(&b.0));
    }

    write_payload_zip(&payload_path, &exe_bytes, &ico_bytes, &locales);
    compile_windows_resources(&out_dir, &ico_path);
}

fn write_synthetic_payload(payload_path: &Path) {
    let locales = vec![(
        "assets/locales/zh-CN.json".to_owned(),
        b"{}".to_vec(),
    )];
    write_payload_zip(
        payload_path,
        b"synthetic-gs-ui-exe-for-host-tests",
        b"synthetic-icon-ico-for-host-tests",
        &locales,
    );
}

fn write_payload_zip(
    payload_path: &Path,
    exe_bytes: &[u8],
    ico_bytes: &[u8],
    locales: &[(String, Vec<u8>)],
) {
    let file = File::create(payload_path).expect("create payload.zip");
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    writer
        .start_file("gs-ui.exe", options)
        .expect("start gs-ui.exe zip entry");
    writer.write_all(exe_bytes).expect("write gs-ui.exe");

    writer
        .start_file("icon.ico", options)
        .expect("start icon.ico zip entry");
    writer.write_all(ico_bytes).expect("write icon.ico");

    for (rel_path, bytes) in locales {
        writer
            .start_file(rel_path, options)
            .expect("start locale zip entry");
        writer.write_all(bytes).expect("write locale");
    }

    writer.finish().expect("finish payload.zip");
}

fn compile_windows_resources(out_dir: &Path, ico_path: &Path) {
    // gpui embeds RT_MANIFEST (id 1); embed ONLY 1 ICON and 1 VERSIONINFO to avoid duplicate manifest.
    let rc_path = out_dir.join("gesturesign_rs_setup.rc");
    let res_path = out_dir.join("gesturesign_rs_setup.res");

    let pkg_ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "2.0.0".to_owned());
    let ver_major = env::var("CARGO_PKG_VERSION_MAJOR").unwrap_or_else(|_| "2".to_owned());
    let ver_minor = env::var("CARGO_PKG_VERSION_MINOR").unwrap_or_else(|_| "0".to_owned());
    let ver_patch = env::var("CARGO_PKG_VERSION_PATCH").unwrap_or_else(|_| "0".to_owned());

    let ico_escaped = ico_path.to_string_lossy().replace('\\', "\\\\");
    let rc_content = format!(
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
            VALUE "FileDescription", "GestureSign RS Installer {pkg_ver}"
            VALUE "FileVersion", "{pkg_ver}.0"
            VALUE "InternalName", "gesturesign-rs-setup"
            VALUE "OriginalFilename", "gesturesign-rs-setup.exe"
            VALUE "ProductName", "GestureSign RS Installer {pkg_ver}"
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
    fs::write(&rc_path, rc_content).expect("write rc");

    let rc_tool =
        find_rc_tool().expect("neither /usr/lib/llvm-21/bin/llvm-rc, llvm-rc, nor rc.exe found");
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
    assert!(
        status.success(),
        "Windows resource compilation failed with status {status}"
    );
    println!(
        "cargo:rustc-link-arg-bin=gesturesign-rs-setup={}",
        res_path.display()
    );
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
