use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::cli::absolutize_path;
use crate::extract::{APP_EXE_NAME, ICON_FILE_NAME, UNINSTALL_EXE_NAME};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const UNINSTALL_REG_KEY: &str =
    r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\GestureSignRS";

fn system32_tool(rel: &str, fallback: &str) -> PathBuf {
    if cfg!(windows) {
        let root = env::var_os("SystemRoot")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| OsString::from(r"C:\Windows"));
        PathBuf::from(root).join("System32").join(rel)
    } else {
        PathBuf::from(fallback)
    }
}

pub(crate) fn powershell_exe() -> PathBuf {
    system32_tool(r"WindowsPowerShell\v1.0\powershell.exe", "powershell.exe")
}

pub(crate) fn taskkill_exe() -> PathBuf {
    system32_tool("taskkill.exe", "taskkill.exe")
}

pub(crate) fn tasklist_exe() -> PathBuf {
    system32_tool("tasklist.exe", "tasklist.exe")
}

fn apply_no_window(cmd: &mut Command) {
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    #[cfg(not(windows))]
    let _ = cmd;
}

fn encode_utf16le_base64(script: &str) -> String {
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    STANDARD.encode(bytes)
}

fn run_powershell(script: &str, envs: &[(&str, &str)]) -> Result<Output, String> {
    let encoded = encode_utf16le_base64(script);
    let mut cmd = Command::new(powershell_exe());
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-WindowStyle",
        "Hidden",
        "-EncodedCommand",
        &encoded,
    ]);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    apply_no_window(&mut cmd);

    cmd.output()
        .map_err(|e| format!("failed to launch powershell.exe: {e}"))
}

fn run_powershell_checked(script: &str, envs: &[(&str, &str)]) -> Result<(), String> {
    let out = run_powershell(script, envs)?;
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let detail = if !stderr.is_empty() { stderr } else { stdout };
    Err(format!("powershell exited with {}: {detail}", out.status))
}

fn is_app_process_running() -> bool {
    let mut cmd = Command::new(tasklist_exe());
    cmd.args([
        "/FI",
        &format!("IMAGENAME eq {APP_EXE_NAME}"),
        "/FO",
        "CSV",
        "/NH",
    ]);
    apply_no_window(&mut cmd);
    let Ok(out) = cmd.output() else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let stdout = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
    stdout.contains(&APP_EXE_NAME.to_ascii_lowercase())
}

pub fn stop_running_app() {
    if !cfg!(windows) || !is_app_process_running() {
        return;
    }

    let mut cmd = Command::new(taskkill_exe());
    cmd.args(["/IM", APP_EXE_NAME]);
    apply_no_window(&mut cmd);
    let _ = cmd.output();

    let deadline = Instant::now() + Duration::from_millis(2000);
    while Instant::now() < deadline {
        if !is_app_process_running() {
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }

    let mut force_cmd = Command::new(taskkill_exe());
    force_cmd.args(["/F", "/IM", APP_EXE_NAME]);
    apply_no_window(&mut force_cmd);
    if let Ok(out) = force_cmd.output()
        && out.status.success()
    {
        thread::sleep(Duration::from_millis(250));
    }
}

const CREATE_SHORTCUTS_PS: &str = r#"
$ErrorActionPreference = 'Stop'
$ws = New-Object -ComObject WScript.Shell
function New-Lnk($path, $target, $arguments, $workDir, $icon, $desc) {
    $s = $ws.CreateShortcut($path)
    $s.TargetPath = $target
    if ($arguments) { $s.Arguments = $arguments }
    $s.WorkingDirectory = $workDir
    $s.IconLocation = "$icon,0"
    $s.Description = $desc
    $s.Save()
}
if ($env:GS_MK_DESKTOP -eq '1') {
    $d = [Environment]::GetFolderPath('Desktop')
    New-Lnk (Join-Path $d 'GestureSign RS.lnk') $env:GS_EXE '' $env:GS_DIR $env:GS_ICON 'GestureSign RS'
}
if ($env:GS_MK_MENU -eq '1') {
    $m = Join-Path ([Environment]::GetFolderPath('Programs')) 'GestureSign RS'
    New-Item -ItemType Directory -Path $m -Force | Out-Null
    New-Lnk (Join-Path $m 'GestureSign RS.lnk') $env:GS_EXE '' $env:GS_DIR $env:GS_ICON 'GestureSign RS'
    New-Lnk (Join-Path $m '卸载 GestureSign RS.lnk') $env:GS_UNINST '--uninstall' $env:GS_DIR $env:GS_ICON '卸载 GestureSign RS'
}
"#;

pub fn create_shortcuts(
    install_dir: &Path,
    desktop: bool,
    start_menu: bool,
) -> Result<(), String> {
    if !desktop && !start_menu {
        return Ok(());
    }
    let install_dir = absolutize_path(install_dir)?;
    let dir_str = install_dir.to_string_lossy().into_owned();
    let exe_str = install_dir.join(APP_EXE_NAME).to_string_lossy().into_owned();
    let icon_str = install_dir
        .join(ICON_FILE_NAME)
        .to_string_lossy()
        .into_owned();
    let uninst_str = install_dir
        .join(UNINSTALL_EXE_NAME)
        .to_string_lossy()
        .into_owned();

    run_powershell_checked(
        CREATE_SHORTCUTS_PS,
        &[
            ("GS_DIR", &dir_str),
            ("GS_EXE", &exe_str),
            ("GS_ICON", &icon_str),
            ("GS_UNINST", &uninst_str),
            ("GS_MK_DESKTOP", if desktop { "1" } else { "0" }),
            ("GS_MK_MENU", if start_menu { "1" } else { "0" }),
        ],
    )
}

pub fn remove_shortcuts() -> Result<(), String> {
    let script = r#"
$ErrorActionPreference = 'Stop'
$desktopLnk = Join-Path ([Environment]::GetFolderPath('Desktop')) 'GestureSign RS.lnk'
if (Test-Path -LiteralPath $desktopLnk) { Remove-Item -LiteralPath $desktopLnk -Force }
$menuDir = Join-Path ([Environment]::GetFolderPath('Programs')) 'GestureSign RS'
if (Test-Path -LiteralPath $menuDir) {
    $dirItem = Get-Item -LiteralPath $menuDir -Force
    if (-not ($dirItem.Attributes -band [System.IO.FileAttributes]::ReparsePoint)) {
        foreach ($name in @('GestureSign RS.lnk', '卸载 GestureSign RS.lnk')) {
            $lnk = Join-Path $menuDir $name
            if (Test-Path -LiteralPath $lnk) { Remove-Item -LiteralPath $lnk -Force }
        }
        $rem = @(Get-ChildItem -LiteralPath $menuDir -Force -ErrorAction SilentlyContinue)
        if ($rem.Count -eq 0) { Remove-Item -LiteralPath $menuDir -Force }
    }
}
"#;
    run_powershell_checked(script, &[])
}

pub fn register_uninstall_entry(install_dir: &Path, estimated_kb: u64) -> Result<(), String> {
    let install_dir = absolutize_path(install_dir)?;
    let dir_str = install_dir.to_string_lossy().into_owned();
    let icon_str = install_dir
        .join(ICON_FILE_NAME)
        .to_string_lossy()
        .into_owned();
    let uninst_exe = install_dir
        .join(UNINSTALL_EXE_NAME)
        .to_string_lossy()
        .into_owned();
    let kb_str = estimated_kb.to_string();

    let script = r#"
$ErrorActionPreference = 'Stop'
$key = $env:GS_REG_KEY
New-Item -Path $key -Force | Out-Null
Set-ItemProperty -Path $key -Name 'DisplayName' -Value 'GestureSign RS'
Set-ItemProperty -Path $key -Name 'DisplayVersion' -Value $env:GS_VER
Set-ItemProperty -Path $key -Name 'Publisher' -Value 'GestureSign RS'
Set-ItemProperty -Path $key -Name 'InstallLocation' -Value $env:GS_DIR
Set-ItemProperty -Path $key -Name 'DisplayIcon' -Value $env:GS_ICON
Set-ItemProperty -Path $key -Name 'UninstallString' -Value "`"$env:GS_UNINST`" --uninstall"
Set-ItemProperty -Path $key -Name 'QuietUninstallString' -Value "`"$env:GS_UNINST`" --uninstall --silent"
New-ItemProperty -Path $key -Name 'NoModify' -PropertyType DWord -Value 1 -Force | Out-Null
New-ItemProperty -Path $key -Name 'NoRepair' -PropertyType DWord -Value 1 -Force | Out-Null
New-ItemProperty -Path $key -Name 'EstimatedSize' -PropertyType DWord -Value ([int]$env:GS_KB) -Force | Out-Null
"#;
    run_powershell_checked(
        script,
        &[
            ("GS_REG_KEY", UNINSTALL_REG_KEY),
            ("GS_VER", env!("CARGO_PKG_VERSION")),
            ("GS_DIR", &dir_str),
            ("GS_ICON", &icon_str),
            ("GS_UNINST", &uninst_exe),
            ("GS_KB", &kb_str),
        ],
    )
}

pub fn remove_uninstall_entry() -> Result<(), String> {
    let script = r#"
if (Test-Path -LiteralPath $env:GS_REG_KEY) {
    Remove-Item -LiteralPath $env:GS_REG_KEY -Recurse -Force
}
"#;
    run_powershell_checked(script, &[("GS_REG_KEY", UNINSTALL_REG_KEY)])
}

pub fn query_registered_install_dir() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let script = r#"
if (Test-Path -LiteralPath $env:GS_REG_KEY) {
    $p = (Get-ItemProperty -LiteralPath $env:GS_REG_KEY -ErrorAction SilentlyContinue).InstallLocation
    if ($p) { [Console]::Out.Write($p) }
}
"#;
    let out = run_powershell(script, &[("GS_REG_KEY", UNINSTALL_REG_KEY)]).ok()?;
    if !out.status.success() {
        return None;
    }
    let val = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if val.is_empty() {
        None
    } else {
        Some(PathBuf::from(val))
    }
}

pub fn launch_installed_app(exe_path: &Path) -> Result<(), String> {
    let exe_path = absolutize_path(exe_path)?;
    let mut cmd = Command::new(&exe_path);
    if let Some(parent) = exe_path.parent() {
        cmd.current_dir(parent);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("failed to launch {}: {e}", exe_path.display()))
}

const SELF_DELETE_PS: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
try { Set-Location -LiteralPath ([System.IO.Path]::GetTempPath()) } catch {}
$uninst = $env:GS_UNINST
$dir = $env:GS_DIR
for ($i = 0; $i -lt 30; $i++) {
    Start-Sleep -Milliseconds 300
    if ($uninst -and (Test-Path -LiteralPath $uninst)) {
        Remove-Item -LiteralPath $uninst -Force -ErrorAction SilentlyContinue
    }
    if (-not $uninst -or -not (Test-Path -LiteralPath $uninst)) {
        break
    }
}
if ($dir -and (Test-Path -LiteralPath $dir)) {
    $items = @(Get-ChildItem -LiteralPath $dir -Force -ErrorAction SilentlyContinue)
    if ($items.Count -eq 0) {
        Remove-Item -LiteralPath $dir -Force -ErrorAction SilentlyContinue
    }
}
"#;

pub(crate) fn build_self_delete_command(install_dir: &Path) -> Command {
    let abs_dir = absolutize_path(install_dir).unwrap_or_else(|_| install_dir.to_path_buf());
    let uninst = abs_dir.join(UNINSTALL_EXE_NAME);
    let encoded = encode_utf16le_base64(SELF_DELETE_PS);
    let mut cmd = Command::new(powershell_exe());
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-WindowStyle",
        "Hidden",
        "-EncodedCommand",
        &encoded,
    ]);
    cmd.env("GS_UNINST", uninst);
    cmd.env("GS_DIR", abs_dir);
    cmd.current_dir(env::temp_dir());
    apply_no_window(&mut cmd);
    cmd
}

pub fn schedule_self_delete(install_dir: &Path) {
    if !cfg!(windows) {
        return;
    }
    let mut cmd = build_self_delete_command(install_dir);
    let _ = cmd.spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_delete_command_uses_hidden_powershell() {
        let cmd = build_self_delete_command(Path::new(r"C:\Apps\GestureSignRS"));
        let args: Vec<&str> = cmd.get_args().map(|a| a.to_str().expect("utf-8 arg")).collect();
        assert!(args.contains(&"-WindowStyle"));
        assert!(args.contains(&"-EncodedCommand"));
        assert!(!args.contains(&"-STA"));
    }
}
