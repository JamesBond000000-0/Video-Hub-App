//! RAII sleep prevention for long-running jobs (imports, thumbnail
//! extraction, face scans). Holding a guard keeps the system awake;
//! dropping it restores normal sleep behavior. Best-effort per platform:
//! any failure degrades to a no-op guard rather than erroring the job.

#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::process::{Child, Command, Stdio};

enum SleepInner {
    #[cfg(target_os = "windows")]
    WindowsThread {
        stop: std::sync::mpsc::Sender<()>,
        handle: Option<std::thread::JoinHandle<()>>,
    },
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    Child(Child),
    #[cfg(not(target_os = "windows"))]
    None,
}

/// Keeps the system awake while alive. Create one at the start of a
/// long-running job thread and let it drop when the job thread ends.
pub struct SleepGuard {
    inner: SleepInner,
}

impl SleepGuard {
    pub fn acquire() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self::acquire_windows()
        }
        #[cfg(target_os = "macos")]
        {
            Self::acquire_command(
                Command::new("/usr/bin/caffeinate")
                    .arg("-i")
                    .arg("-w")
                    .arg(std::process::id().to_string()),
            )
        }
        #[cfg(target_os = "linux")]
        {
            Self::acquire_command(
                Command::new("systemd-inhibit")
                    .args([
                        "--what=idle:sleep",
                        "--mode=block",
                        "--who=video-hub-app",
                        "--why=Video Hub App import in progress",
                        "sleep",
                        "infinity",
                    ]),
            )
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        {
            Self { inner: SleepInner::None }
        }
    }

    #[cfg(target_os = "windows")]
    fn acquire_windows() -> Self {
        use windows_sys::Win32::System::Power::SetThreadExecutionState;

        // ES_CONTINUOUS | ES_SYSTEM_REQUIRED: execution state is per-thread,
        // so a dedicated thread holds it for the guard's lifetime.
        const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
        const ES_CONTINUOUS: u32 = 0x8000_0000;

        let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
        let handle = std::thread::spawn(move || {
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
            }
            let _ = stop_rx.recv();
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS);
            }
        });
        Self {
            inner: SleepInner::WindowsThread {
                stop: stop_tx,
                handle: Some(handle),
            },
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn acquire_command(mut command: Command) -> Self {
        let spawned = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match spawned {
            Ok(child) => Self {
                inner: SleepInner::Child(child),
            },
            Err(_) => Self {
                inner: SleepInner::None,
            },
        }
    }
}

impl Drop for SleepGuard {
    fn drop(&mut self) {
        match &mut self.inner {
            #[cfg(target_os = "windows")]
            SleepInner::WindowsThread { stop, handle } => {
                let _ = stop.send(());
                if let Some(handle) = handle.take() {
                    let _ = handle.join();
                }
            }
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            SleepInner::Child(child) => {
                let _ = child.kill();
                let _ = child.wait();
            }
            #[cfg(not(target_os = "windows"))]
            SleepInner::None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SleepGuard;

    #[test]
    fn acquire_and_drop_does_not_deadlock() {
        let guard = SleepGuard::acquire();
        drop(guard);
    }
}
