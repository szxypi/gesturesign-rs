//! Session-wide single-instance ownership for the desktop app.

use std::time::Duration;

use crate::ipc::IpcCommand;

const INSTANCE_MUTEX_NAME: &str = r"Local\GestureSignRS.Rust.SingleInstance";

#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LockDecision {
    Primary,
    AlreadyRunning,
    FailOpenPrimary,
}

#[cfg(any(windows, test))]
fn classify_mutex_result(succeeded: bool, last_error: u32) -> LockDecision {
    const ERROR_ACCESS_DENIED_CODE: u32 = 5;
    const ERROR_ALREADY_EXISTS_CODE: u32 = 183;
    match (succeeded, last_error) {
        (true, ERROR_ALREADY_EXISTS_CODE) => LockDecision::AlreadyRunning,
        (true, _) => LockDecision::Primary,
        (false, ERROR_ALREADY_EXISTS_CODE) | (false, ERROR_ACCESS_DENIED_CODE) => {
            LockDecision::AlreadyRunning
        }
        (false, _) => LockDecision::FailOpenPrimary,
    }
}

/// Outcome of requesting single-instance ownership in the current Windows user session.
#[derive(Debug)]
pub enum SingleInstance {
    /// This process is the primary instance. Keep the guard alive until the app exits.
    Primary(SingleInstanceGuard),
    /// Another process already holds the single-instance lock in this session.
    AlreadyRunning,
}

/// Owns a named mutex handle identifying the primary app instance.
///
/// Windows destroys the mutex when its last handle closes, so normal exit, panic, or a forced kill
/// never leaves a stale lock behind.
#[derive(Debug)]
pub struct SingleInstanceGuard {
    #[cfg(windows)]
    handle: Option<windows::Win32::Foundation::HANDLE>,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Some(handle) = self.handle.take() {
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(handle) };
        }
    }
}

/// Acquires the session-wide single-instance lock shared by all launches of the app.
#[must_use]
pub fn acquire_single_instance() -> SingleInstance {
    acquire_named_instance(INSTANCE_MUTEX_NAME)
}

/// Delivers `cmd` to the running primary instance, waiting up to `timeout` while its IPC pipe
/// server starts or finishes serving a previous client. Returns `true` once written.
#[must_use]
pub fn forward_to_running_instance(cmd: &IpcCommand, timeout: Duration) -> bool {
    forward_on_pipe(crate::ipc::IPC_PIPE_PATH, cmd, timeout)
}

fn forward_on_pipe(pipe_path: &str, cmd: &IpcCommand, timeout: Duration) -> bool {
    crate::ipc::send_pipe_with_timeout_to(pipe_path, cmd, timeout).is_ok()
}

fn acquire_named_instance(mutex_name: &str) -> SingleInstance {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{CloseHandle, GetLastError};
        use windows::Win32::System::Threading::CreateMutexW;
        use windows::core::HSTRING;

        let name = HSTRING::from(mutex_name);
        let created = unsafe { CreateMutexW(None, false, &name) };
        let last_error = unsafe { GetLastError() };
        match classify_mutex_result(created.is_ok(), last_error.0) {
            LockDecision::Primary => SingleInstance::Primary(SingleInstanceGuard {
                handle: created.ok(),
            }),
            LockDecision::FailOpenPrimary => {
                SingleInstance::Primary(SingleInstanceGuard { handle: None })
            }
            LockDecision::AlreadyRunning => {
                if let Ok(handle) = created {
                    let _ = unsafe { CloseHandle(handle) };
                }
                SingleInstance::AlreadyRunning
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = mutex_name;
        SingleInstance::Primary(SingleInstanceGuard {})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mutex_result_classification_covers_stale_and_cross_integrity_cases() {
        assert_eq!(classify_mutex_result(true, 0), LockDecision::Primary);
        assert_eq!(
            classify_mutex_result(true, 183),
            LockDecision::AlreadyRunning
        );
        assert_eq!(
            classify_mutex_result(false, 183),
            LockDecision::AlreadyRunning
        );
        assert_eq!(
            classify_mutex_result(false, 5),
            LockDecision::AlreadyRunning
        );
        assert_eq!(
            classify_mutex_result(false, 6),
            LockDecision::FailOpenPrimary
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn non_windows_single_instance_stub_is_primary() {
        assert!(matches!(
            acquire_single_instance(),
            SingleInstance::Primary(_)
        ));
    }
}

#[cfg(all(test, windows))]
mod win_tests {
    use super::*;
    use std::process::{Command, Stdio};
    use std::sync::mpsc;

    const CHILD_MODE_ENV: &str = "GS_SINGLE_INSTANCE_TEST_CHILD";
    const SUFFIX_ENV: &str = "GS_SINGLE_INSTANCE_TEST_SUFFIX";
    const TEST_NAME: &str =
        "instance::win_tests::cross_process_guard_blocks_duplicates_and_forwards_activation";

    #[test]
    fn cross_process_guard_blocks_duplicates_and_forwards_activation() {
        if let Ok(mode) = std::env::var(CHILD_MODE_ENV) {
            run_child_mode(&mode);
            return;
        }
        run_parent_test();
    }

    fn run_child_mode(mode: &str) {
        let suffix = std::env::var(SUFFIX_ENV).expect("test suffix env");
        match mode {
            "expect_running" => {
                assert!(matches!(
                    acquire_named_instance(&mutex_name_for(&suffix)),
                    SingleInstance::AlreadyRunning
                ));
            }
            "forward_open" => {
                assert!(matches!(
                    acquire_named_instance(&mutex_name_for(&suffix)),
                    SingleInstance::AlreadyRunning
                ));
                assert!(forward_on_pipe(
                    &pipe_name_for(&suffix),
                    &IpcCommand::OpenSettings,
                    Duration::from_secs(5),
                ));
            }
            "expect_primary" => {
                let guard = acquire_named_instance(&mutex_name_for(&suffix));
                assert!(matches!(guard, SingleInstance::Primary(_)));
            }
            other => panic!("unexpected child mode: {other}"),
        }
    }

    fn spawn_child(mode: &str, suffix: &str) {
        let exe = std::env::current_exe().expect("current test executable");
        let out = Command::new(exe)
            .args(["--exact", TEST_NAME, "--nocapture"])
            .env(CHILD_MODE_ENV, mode)
            .env(SUFFIX_ENV, suffix)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .expect("spawn child test process");
        assert!(
            out.status.success(),
            "child mode {mode} failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn mutex_name_for(suffix: &str) -> String {
        format!(r"Local\GestureSignRS.Test.{suffix}.SingleInstance")
    }

    fn pipe_name_for(suffix: &str) -> String {
        format!(r"\\.\pipe\GestureSignV2.Rust.Test.{suffix}")
    }

    fn run_parent_test() {
        let suffix = format!("{}", std::process::id());
        let guard = match acquire_named_instance(&mutex_name_for(&suffix)) {
            SingleInstance::Primary(g) => g,
            SingleInstance::AlreadyRunning => panic!("test mutex unexpectedly already held"),
        };

        assert!(matches!(
            acquire_named_instance(&mutex_name_for(&suffix)),
            SingleInstance::AlreadyRunning
        ));
        spawn_child("expect_running", &suffix);

        let (tx, rx) = mpsc::channel::<IpcCommand>();
        crate::ipc::start_ipc_server_on_pipe(&pipe_name_for(&suffix), move |cmd| {
            let _ = tx.send(cmd);
        })
        .expect("start isolated IPC pipe server");

        // Forward while the server thread may still be creating the pipe (startup race).
        spawn_child("forward_open", &suffix);
        let received = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("primary IPC server received forwarded command");
        assert_eq!(received, IpcCommand::OpenSettings);

        drop(guard);
        spawn_child("expect_primary", &suffix);
    }
}
