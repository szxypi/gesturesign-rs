//! IPC commands between `gs-ui` Control Panel and `gs-daemon` background service.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Local named pipe path shared by the single running instance and its clients.
pub const IPC_PIPE_PATH: &str = r"\\.\pipe\GestureSignV2.Rust.IPC";

const DEFAULT_IPC_TIMEOUT: Duration = Duration::from_millis(1000);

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
/// Retries briefly while the server is recreating its single pipe instance or serving a client.
pub fn send_ipc_command(cmd: &IpcCommand) -> Result<(), String> {
    send_ipc_command_with_timeout(cmd, DEFAULT_IPC_TIMEOUT)
}

/// Sends an IPC command to the running daemon, retrying transient pipe-busy / not-yet-created
/// states for up to `timeout`.
pub fn send_ipc_command_with_timeout(cmd: &IpcCommand, timeout: Duration) -> Result<(), String> {
    send_pipe_with_timeout_to(IPC_PIPE_PATH, cmd, timeout)
}

pub(crate) fn send_pipe_with_timeout_to(
    pipe_path: &str,
    cmd: &IpcCommand,
    timeout: Duration,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        win_impl::send_pipe(pipe_path, cmd, timeout)
    }
    #[cfg(not(windows))]
    {
        let _ = (pipe_path, cmd, timeout);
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
        win_impl::start_pipe_server(IPC_PIPE_PATH.to_owned(), handler)
    }
    #[cfg(not(windows))]
    {
        let _ = handler;
        Ok(())
    }
}

#[cfg(all(windows, test))]
pub(crate) fn start_ipc_server_on_pipe<F>(pipe_path: &str, handler: F) -> Result<(), String>
where
    F: Fn(IpcCommand) + Send + Sync + 'static,
{
    win_impl::start_pipe_server(pipe_path.to_owned(), handler)
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::io::{Read, Write};
    use std::os::windows::io::FromRawHandle;
    use std::time::Instant;
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_PIPE_BUSY,
        ERROR_PIPE_CONNECTED, GENERIC_WRITE, GetLastError, INVALID_HANDLE_VALUE,
    };
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_INBOUND,
    };
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT, WaitNamedPipeW,
    };
    use windows::core::HSTRING;

    pub fn send_pipe(pipe_path: &str, cmd: &IpcCommand, timeout: Duration) -> Result<(), String> {
        let payload = serde_json::to_vec(cmd).map_err(|e| e.to_string())?;
        let name = HSTRING::from(pipe_path);
        let deadline = Instant::now() + timeout;
        loop {
            let opened = unsafe {
                CreateFileW(
                    &name,
                    GENERIC_WRITE.0,
                    FILE_SHARE_NONE,
                    None,
                    OPEN_EXISTING,
                    Default::default(),
                    None,
                )
            };
            if let Ok(handle) = opened
                && handle != INVALID_HANDLE_VALUE
            {
                let mut file = unsafe { std::fs::File::from_raw_handle(handle.0) };
                return file.write_all(&payload).map_err(|e| e.to_string());
            }

            let err = unsafe { GetLastError() };
            let remaining = deadline.saturating_duration_since(Instant::now());
            if err == ERROR_PIPE_BUSY {
                if remaining.is_zero() {
                    return Err(format!("IPC pipe busy timeout: {}", pipe_path));
                }
                // Wait for an existing pipe instance to become available (max 200 ms slices).
                let slice_ms = remaining.as_millis().clamp(1, 200) as u32;
                let _ = unsafe { WaitNamedPipeW(&name, slice_ms) };
            } else if err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND {
                // No pipe instance exists right now: either the server thread has not created it
                // yet, or it is between CloseHandle and the next CreateNamedPipeW.
                if remaining.is_zero() {
                    return Err(format!(
                        "IPC pipe not available before timeout: {}",
                        pipe_path
                    ));
                }
                std::thread::sleep(Duration::from_millis(20).min(remaining));
            } else {
                return Err(format!(
                    "IPC pipe connect failed (win32 error {}): {}",
                    err.0, pipe_path
                ));
            }
        }
    }

    pub fn start_pipe_server<F>(pipe_path: String, handler: F) -> Result<(), String>
    where
        F: Fn(IpcCommand) + Send + Sync + 'static,
    {
        std::thread::Builder::new()
            .name("gs-win32-ipc".into())
            .spawn(move || {
                let name = HSTRING::from(pipe_path);
                loop {
                    // One local-only pipe instance: a competing server cannot create a second
                    // instance under the same name, and commands cannot split across servers.
                    let pipe = unsafe {
                        CreateNamedPipeW(
                            &name,
                            PIPE_ACCESS_INBOUND,
                            PIPE_TYPE_BYTE
                                | PIPE_READMODE_BYTE
                                | PIPE_WAIT
                                | PIPE_REJECT_REMOTE_CLIENTS,
                            1,
                            4096,
                            4096,
                            0,
                            None,
                        )
                    };
                    if pipe == INVALID_HANDLE_VALUE {
                        std::thread::sleep(Duration::from_millis(500));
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
