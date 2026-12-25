//! Shared external-tool resolution and execution for the media tools
//! (ffmpeg/ffprobe). One resolution order everywhere: the
//! `VHA_FFMPEG_PATH` / `VHA_FFPROBE_PATH` environment override, then the
//! bundled sidecar next to the app executable (or `../Resources` inside
//! a macOS app bundle), then the bare tool name for `PATH` lookup.
//! One timeout-bounded runner serves every call site; job-bound runs
//! additionally register the child with [`crate::state::VhaState`] so a
//! hub switch / cancel kills it, exactly as the media pipeline always
//! did.

use std::{
  ffi::OsString,
  fmt,
  io::{self, Read},
  path::{Path, PathBuf},
  process::{Child, Command, ExitStatus, Stdio},
  sync::{Arc, Mutex},
  thread,
  time::{Duration, Instant},
};

use wait_timeout::ChildExt;

use crate::state::VhaState;

/// The bundled sidecar file name for `name` (`ffmpeg.exe` on Windows,
/// plain `ffmpeg` elsewhere).
fn tool_file_name(name: &str) -> String {
  if cfg!(windows) {
    format!("{name}.exe")
  } else {
    name.to_string()
  }
}

/// Bundled sidecar lookup relative to an executable directory: the tool
/// next to the app binary first, then `../Resources` (macOS bundle).
/// Pure in `exe_dir` so the precedence is testable without touching the
/// process environment or `current_exe`.
pub(crate) fn bundled_tool_in(exe_dir: &Path, name: &str) -> Option<PathBuf> {
  let file_name = tool_file_name(name);
  for candidate in [
    exe_dir.join(&file_name),
    exe_dir.join("..").join("Resources").join(&file_name),
  ] {
    if candidate.is_file() {
      return Some(candidate);
    }
  }
  None
}

/// A bundled sidecar next to this process's executable (see
/// [`bundled_tool_in`]).
pub fn bundled_tool(name: &str) -> Option<PathBuf> {
  let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
  bundled_tool_in(&exe_dir, name)
}

/// Resolution precedence, pure: environment override, then bundled
/// sidecar, then the bare name (resolved through `PATH` by the OS).
pub(crate) fn resolve_tool_with(
  env_override: Option<PathBuf>,
  bundled: Option<PathBuf>,
  fallback_name: &str,
) -> PathBuf {
  env_override
    .or(bundled)
    .unwrap_or_else(|| PathBuf::from(fallback_name))
}

/// The ffmpeg executable: `VHA_FFMPEG_PATH`, then the bundled sidecar,
/// then `ffmpeg` on `PATH`.
pub fn ffmpeg_path() -> PathBuf {
  resolve_tool_with(
    std::env::var_os("VHA_FFMPEG_PATH").map(PathBuf::from),
    bundled_tool("ffmpeg"),
    "ffmpeg",
  )
}

/// The ffprobe executable: `VHA_FFPROBE_PATH`, then the bundled
/// sidecar, then `ffprobe` on `PATH`.
pub fn ffprobe_path() -> PathBuf {
  resolve_tool_with(
    std::env::var_os("VHA_FFPROBE_PATH").map(PathBuf::from),
    bundled_tool("ffprobe"),
    "ffprobe",
  )
}

/// A finished tool run: exit status plus whatever was captured.
pub struct ToolOutput {
  pub status: ExitStatus,
  pub stdout: Vec<u8>,
  /// Bounded tail of stderr (last ~8-16 KB) when captured, else empty.
  pub stderr_tail: Vec<u8>,
}

/// Why a tool run failed. Callers map these onto their own user-facing
/// wording; the `Display` forms are the media pipeline's long-standing
/// messages.
pub enum ToolError {
  Spawn { executable: PathBuf, source: io::Error },
  Wait { executable: PathBuf, source: String },
  Timeout { executable: PathBuf, timeout: Duration },
  Cancelled,
  ChildStateUnavailable,
  Register(String),
  StdoutJoin,
  StdoutRead(io::Error),
}

impl fmt::Display for ToolError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      ToolError::Spawn { executable, source } => write!(
        f,
        "Could not start {}: {source}. Install it on PATH or set VHA_FFMPEG_PATH / VHA_FFPROBE_PATH.",
        executable.display()
      ),
      ToolError::Wait { executable, source } => {
        write!(f, "Could not wait for {}: {source}", executable.display())
      }
      ToolError::Timeout { executable, timeout } => {
        write!(f, "{} timed out after {timeout:?}", executable.display())
      }
      ToolError::Cancelled => write!(f, "Media job was cancelled"),
      ToolError::ChildStateUnavailable => {
        write!(f, "Child process state is unavailable")
      }
      ToolError::Register(message) => write!(f, "{message}"),
      ToolError::StdoutJoin => write!(f, "Could not join the process output reader"),
      ToolError::StdoutRead(source) => {
        write!(f, "Could not read process output: {source}")
      }
    }
  }
}

fn kill_and_wait(child: &Arc<Mutex<Child>>) {
  if let Ok(mut child) = child.lock() {
    let _ = child.kill();
    let _ = child.wait();
  }
}

/// Drain stderr to a bounded tail (keep the last ~8 KB once past 16 KB)
/// so a chatty tool cannot grow memory without bound. Runs on its own
/// thread while the child runs: reading only after exit deadlocks once
/// the child fills the OS pipe buffer (~64 KB).
fn spawn_stderr_reader(
  mut pipe: impl Read + Send + 'static,
) -> thread::JoinHandle<Vec<u8>> {
  thread::spawn(move || {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
      match pipe.read(&mut chunk) {
        Ok(0) | Err(_) => break,
        Ok(n) => {
          buf.extend_from_slice(&chunk[..n]);
          if buf.len() > 16_384 {
            buf.drain(..buf.len() - 8_192);
          }
        }
      }
    }
    buf
  })
}

/// Run `executable` with `args`, giving up after `timeout`.
///
/// stdin and (unless captured) stdout/stderr go to null. When `job` is
/// `Some((state, generation))` the run is tied to a background job: a
/// stale generation fails before spawn and mid-run, and the child is
/// registered with the state (so `begin_background_work` /
/// `cancel_background_work` kill it) for the duration of the run.
pub fn run_tool(
  executable: &Path,
  args: Vec<OsString>,
  timeout: Duration,
  capture_stdout: bool,
  capture_stderr_tail: bool,
  job: Option<(&VhaState, u64)>,
) -> Result<ToolOutput, ToolError> {
  let is_current = |state: &VhaState, generation: u64| {
    state.background_work_is_current(generation)
  };
  if let Some((state, generation)) = job {
    if !is_current(state, generation) {
      return Err(ToolError::Cancelled);
    }
  }

  let mut command = Command::new(executable);
  command.args(args).stdin(Stdio::null());
  command.stdout(if capture_stdout {
    Stdio::piped()
  } else {
    Stdio::null()
  });
  command.stderr(if capture_stderr_tail {
    Stdio::piped()
  } else {
    Stdio::null()
  });
  let mut spawned = command.spawn().map_err(|source| ToolError::Spawn {
    executable: executable.to_path_buf(),
    source,
  })?;

  let stdout_reader = if capture_stdout {
    spawned.stdout.take().map(|mut stdout| {
      thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).map(|_| bytes)
      })
    })
  } else {
    None
  };
  let stderr_reader = if capture_stderr_tail {
    spawned.stderr.take().map(spawn_stderr_reader)
  } else {
    None
  };

  let child = Arc::new(Mutex::new(spawned));
  let child_id = match job {
    Some((state, generation)) => {
      if !is_current(state, generation) {
        kill_and_wait(&child);
        return Err(ToolError::Cancelled);
      }
      match state.register_child(child.clone()) {
        Ok(child_id) => Some(child_id),
        Err(message) => {
          kill_and_wait(&child);
          return Err(ToolError::Register(message));
        }
      }
    }
    None => None,
  };

  let outcome = (|| -> Result<ToolOutput, ToolError> {
    let started = Instant::now();
    let result = loop {
      if let Some((state, generation)) = job {
        if !is_current(state, generation) {
          kill_and_wait(&child);
          break Err(ToolError::Cancelled);
        }
      }

      let wait_result = child
        .lock()
        .map_err(|_| ToolError::ChildStateUnavailable)
        .and_then(|mut child| {
          child
            .wait_timeout(Duration::from_millis(100))
            .map_err(|error| ToolError::Wait {
              executable: executable.to_path_buf(),
              source: error.to_string(),
            })
        });
      match wait_result {
        Ok(Some(status)) => break Ok(status),
        Ok(None) => {}
        Err(error) => {
          kill_and_wait(&child);
          // Dropping the readers below closes their pipes; the wait
          // failure is reported, not masked by a reader-join error.
          let _ = stdout_reader;
          let _ = stderr_reader;
          break Err(error);
        }
      }

      if started.elapsed() >= timeout {
        kill_and_wait(&child);
        break Err(ToolError::Timeout {
          executable: executable.to_path_buf(),
          timeout,
        });
      }
    };

    // Join the readers before propagating the outcome, mirroring the
    // media pipeline: a reader-join failure wins over the run outcome.
    let stdout = match stdout_reader {
      Some(reader) => reader
        .join()
        .map_err(|_| ToolError::StdoutJoin)?
        .map_err(ToolError::StdoutRead)?,
      None => Vec::new(),
    };
    let stderr_tail = match stderr_reader {
      Some(reader) => reader.join().unwrap_or_default(),
      None => Vec::new(),
    };

    Ok(ToolOutput {
      status: result?,
      stdout,
      stderr_tail,
    })
  })();

  if let (Some((state, _)), Some(child_id)) = (job, child_id) {
    state.unregister_child(child_id);
  }
  outcome
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::sync::Arc;

  use crate::EventSink;

  #[derive(Default)]
  struct NoopSink;

  impl EventSink for NoopSink {
    fn emit(&self, _channel: &str, _args: Vec<serde_json::Value>) {}
  }

  fn temp_dir(label: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
      .duration_since(std::time::UNIX_EPOCH)
      .unwrap()
      .as_nanos();
    let dir = std::env::temp_dir().join(format!(
      "vha-tools-{label}-{}-{nanos}",
      std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
  }

  fn touch(path: &Path) {
    if let Some(parent) = path.parent() {
      std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, b"fake").unwrap();
  }

  #[test]
  fn env_override_wins_over_bundled_and_fallback() {
    let resolved = resolve_tool_with(
      Some(PathBuf::from("/env/ffmpeg")),
      Some(PathBuf::from("/bundled/ffmpeg")),
      "ffmpeg",
    );
    assert_eq!(resolved, PathBuf::from("/env/ffmpeg"));
  }

  #[test]
  fn bundled_wins_over_path_name_fallback() {
    let resolved = resolve_tool_with(
      None,
      Some(PathBuf::from("/bundled/ffmpeg")),
      "ffmpeg",
    );
    assert_eq!(resolved, PathBuf::from("/bundled/ffmpeg"));
  }

  #[test]
  fn bare_name_fallback_when_nothing_resolves() {
    let resolved = resolve_tool_with(None, None, "ffmpeg");
    assert_eq!(resolved, PathBuf::from("ffmpeg"));
  }

  // Each bundled test gets its own parent (`root/app`) so the
  // `../Resources` candidate stays inside that test's temp tree and
  // parallel tests cannot see each other's sidecars.
  fn exe_dir_in(root: &Path) -> PathBuf {
    let dir = root.join("app");
    std::fs::create_dir_all(&dir).unwrap();
    dir
  }

  #[test]
  fn bundled_tool_in_prefers_exe_dir_over_resources() {
    let root = temp_dir("bundled-preference");
    let dir = exe_dir_in(&root);
    let next_to_exe = dir.join(tool_file_name("ffmpeg"));
    let in_resources = dir.join("..").join("Resources").join(tool_file_name("ffmpeg"));
    touch(&next_to_exe);
    touch(&in_resources);
    assert_eq!(bundled_tool_in(&dir, "ffmpeg"), Some(next_to_exe));
    let _ = std::fs::remove_dir_all(&root);
  }

  #[test]
  fn bundled_tool_in_falls_back_to_resources() {
    let root = temp_dir("bundled-resources");
    let dir = exe_dir_in(&root);
    let in_resources = dir.join("..").join("Resources").join(tool_file_name("ffmpeg"));
    touch(&in_resources);
    assert_eq!(bundled_tool_in(&dir, "ffmpeg"), Some(in_resources));
    let _ = std::fs::remove_dir_all(&root);
  }

  #[test]
  fn bundled_tool_in_none_when_absent() {
    let root = temp_dir("bundled-absent");
    let dir = exe_dir_in(&root);
    assert_eq!(bundled_tool_in(&dir, "ffmpeg"), None);
    let _ = std::fs::remove_dir_all(&root);
  }

  #[test]
  fn spawn_failure_maps_to_could_not_start() {
    let missing = PathBuf::from("vha-nonexistent-tool-for-tests-9f3b");
    let error = run_tool(
      &missing,
      Vec::new(),
      Duration::from_secs(5),
      false,
      false,
      None,
    )
    .err()
    .expect("spawn of a missing executable must fail");
    match &error {
      ToolError::Spawn { executable, .. } => assert_eq!(executable, &missing),
      other => panic!("expected Spawn, got {other}"),
    }
    assert!(
      error.to_string().contains("Could not start"),
      "unexpected message: {error}"
    );
  }

  #[test]
  fn stale_generation_cancels_before_spawn() {
    let state = Arc::new(VhaState::new().expect("state"));
    let _sink: Arc<dyn EventSink> = Arc::new(NoopSink);
    let stale = state.background_generation() + 999;
    let error = run_tool(
      Path::new("ffmpeg"),
      Vec::new(),
      Duration::from_secs(5),
      false,
      false,
      Some((&state, stale)),
    )
    .err()
    .expect("a stale generation must cancel");
    assert!(matches!(error, ToolError::Cancelled));
    assert_eq!(error.to_string(), "Media job was cancelled");
  }

  #[test]
  fn timeout_error_message_names_executable_and_budget() {
    let error = ToolError::Timeout {
      executable: PathBuf::from("ffmpeg"),
      timeout: Duration::from_secs(60),
    };
    assert_eq!(error.to_string(), "ffmpeg timed out after 60s");
  }
}
