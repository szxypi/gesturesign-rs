//! IPC commands between `gs-ui` Control Panel and `gs-daemon` background service.

use serde::{Deserialize, Serialize};

/// Commands exchanged between the UI and background recognition daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum IpcCommand {
    /// Health ping.
    Ping,
    /// Reload `Actions.gsa`.
    LoadApplications,
    /// Reload `Gestures.gest`.
    LoadGestures,
    /// Reload `GestureSign.rs.json`.
    LoadConfiguration,
    /// Enable recognition.
    EnableRecognition,
    /// Pause recognition.
    DisableRecognition,
    /// Recover stuck input hooks.
    RecoverInput,
    /// Open or focus the GPUI settings window.
    OpenSettings,
    /// Trigger the native radial PieMenu overlay.
    ShowPieMenu,
    /// Gracefully terminate the daemon.
    Exit,
}

/// Sends an IPC command to the running daemon (Win32 Named Pipe on Windows, no-op stub on POSIX).
pub fn send_ipc_command(cmd: &IpcCommand) -> Result<(), String> {
    #[cfg(windows)]
    {
        win_impl::send_pipe(cmd)
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
        Ok(())
    }
}

/// Starts the daemon IPC listener thread delivering commands to `handler`.
pub fn start_ipc_server<F>(handler: F) -> Result<(), String>
where
    F: Fn(IpcCommand) + Send + Sync + 'static,
{
    #[cfg(windows)]
    {
        win_impl::start_pipe_server(handler)
    }
    #[cfg(not(windows))]
    {
        let _ = handler;
        Ok(())
    }
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::io::{Read, Write};
    use std::os::windows::io::FromRawHandle;
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_PIPE_CONNECTED, GENERIC_WRITE, GetLastError, INVALID_HANDLE_VALUE,
    };
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_INBOUND,
    };
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    use windows::core::HSTRING;

    const PIPE_PATH: &str = r"\\.\pipe\GestureSignV2.Rust.IPC";

    pub fn send_pipe(cmd: &IpcCommand) -> Result<(), String> {
        let name = HSTRING::from(PIPE_PATH);
        let handle = unsafe {
            CreateFileW(
                &name,
                GENERIC_WRITE.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                Default::default(),
                None,
            )
        }
        .map_err(|e| format!("IPC pipe connect failed: {e}"))?;
        if handle == INVALID_HANDLE_VALUE {
            return Err("Invalid IPC pipe handle".into());
        }
        let mut file = unsafe { std::fs::File::from_raw_handle(handle.0) };
        let payload = serde_json::to_vec(cmd).map_err(|e| e.to_string())?;
        file.write_all(&payload).map_err(|e| e.to_string())
    }

    pub fn start_pipe_server<F>(handler: F) -> Result<(), String>
    where
        F: Fn(IpcCommand) + Send + Sync + 'static,
    {
        std::thread::Builder::new()
            .name("gs-win32-ipc".into())
            .spawn(move || {
                let name = HSTRING::from(PIPE_PATH);
                loop {
                    let pipe = unsafe {
                        CreateNamedPipeW(
                            &name,
                            PIPE_ACCESS_INBOUND,
                            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                            4,
                            4096,
                            4096,
                            0,
                            None,
                        )
                    };
                    if pipe == INVALID_HANDLE_VALUE {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        continue;
                    }
                    let connected = unsafe { ConnectNamedPipe(pipe, None) }.is_ok()
                        || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
                    if connected {
                        let mut buf = [0_u8; 4096];
                        let mut file = unsafe { std::fs::File::from_raw_handle(pipe.0) };
                        if let Ok(n) = file.read(&mut buf)
                            && n > 0
                            && let Ok(cmd) = serde_json::from_slice::<IpcCommand>(&buf[..n])
                        {
                            handler(cmd);
                        }
                        std::mem::forget(file);
                        let _ = unsafe { DisconnectNamedPipe(pipe) };
                    }
                    let _ = unsafe { CloseHandle(pipe) };
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
