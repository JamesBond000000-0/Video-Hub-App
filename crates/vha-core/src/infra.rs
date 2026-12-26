//! Infrastructure owned alongside domain state: the child-process
//! registry, per-source filesystem watchers, and the background-work
//! generation that ties a killed child to the job that spawned it.
//! [`crate::JobCtx`] carries an `Arc<Infra>` shared with
//! [`crate::state::VhaState`], which keeps only an `Arc` handle and
//! delegates; domain state (settings, hub, media elements, locks)
//! stays in `VhaState`.

use std::{
  collections::HashMap,
  path::{Path, PathBuf},
  process::Child,
  sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
  },
  time::Duration,
};

/// Path components lowercased, `.` dropped and `..` resolved, for a
/// case-insensitive comparison (Windows paths are case-insensitive).
fn normalized_components(path: &Path) -> Vec<String> {
  let mut parts = Vec::new();
  for component in path.components() {
    match component {
      std::path::Component::CurDir => {}
      std::path::Component::ParentDir => {
        parts.pop();
      }
      other => parts.push(other.as_os_str().to_string_lossy().to_lowercase()),
    }
  }
  parts
}

/// True when `path` is `root` itself or lies under it, compared after
/// normalization and case folding.
fn path_is_within(path: &Path, root: &Path) -> bool {
  let path = normalized_components(path);
  let root = normalized_components(root);
  !root.is_empty() && path.len() >= root.len() && path[..root.len()] == root[..]
}

pub struct Infra {
  active_children: Mutex<HashMap<u64, Arc<Mutex<Child>>>>,
  next_child_id: AtomicU64,
  background_generation: AtomicU64,
  /// Active per-source folder watchers (source index -> debouncer).
  /// Dropping the debouncer stops watching that source.
  watchers: Mutex<HashMap<u64, notify_debouncer_mini::Debouncer<notify::RecommendedWatcher>>>,
}

impl Infra {
  pub fn new() -> Self {
    Self {
      active_children: Mutex::new(HashMap::new()),
      next_child_id: AtomicU64::new(0),
      background_generation: AtomicU64::new(0),
      watchers: Mutex::new(HashMap::new()),
    }
  }

  /**
   * Start (or restart) continuous watching of one source folder. Filesystem
   * events are debounced (2s quiet period); a settled change invokes
   * `on_change` with the source index and the host decides what a change
   * means (the Tauri shell rescans just this source through the media
   * pipeline, mirroring the Electron chokidar behavior). `asset_folder`
   * is the open hub's generated-media root, snapshotted by the caller at
   * start time: events under it never count as a source change.
   */
  pub fn start_watching(
    &self,
    on_change: Arc<dyn Fn(u64) + Send + Sync>,
    source_index: u64,
    path: &Path,
    asset_folder: Option<PathBuf>,
  ) -> Result<(), String> {
    let source = source_index;
    let mut debouncer = notify_debouncer_mini::new_debouncer(
      Duration::from_secs(2),
      move |result: notify_debouncer_mini::DebounceEventResult| {
        let Ok(events) = result else { return };
        let source_changed = events.iter().any(|event| {
          asset_folder
            .as_deref()
            .map(|folder| !path_is_within(&event.path, folder))
            .unwrap_or(true)
        });
        if source_changed {
          on_change(source);
        }
      },
    )
    .map_err(|error| error.to_string())?;
    debouncer
      .watcher()
      .watch(path, notify::RecursiveMode::Recursive)
    .map_err(|error| error.to_string())?;
    self
      .watchers
      .lock()
      .map_err(|_| "Watcher state is unavailable".to_string())?
      .insert(source_index, debouncer);
    Ok(())
  }

  pub fn stop_watching(&self, source_index: u64) {
    if let Ok(mut watchers) = self.watchers.lock() {
      watchers.remove(&source_index);
    }
  }

  pub fn stop_all_watching(&self) {
    if let Ok(mut watchers) = self.watchers.lock() {
      watchers.clear();
    }
  }

  pub fn register_child(&self, child: Arc<Mutex<Child>>) -> Result<u64, String> {
    let child_id = self.next_child_id.fetch_add(1, Ordering::AcqRel) + 1;
    self
      .active_children
      .lock()
      .map_err(|_| "Active process state is unavailable".to_string())?
      .insert(child_id, child);
    Ok(child_id)
  }

  pub fn unregister_child(&self, child_id: u64) {
    if let Ok(mut children) = self.active_children.lock() {
      children.remove(&child_id);
    }
  }

  pub fn kill_all_children(&self) {
    let children: Vec<Arc<Mutex<Child>>> = match self.active_children.lock() {
      Ok(children) => children.values().cloned().collect(),
      Err(_) => return,
    };
    for child in children {
      if let Ok(mut child) = child.lock() {
        let _ = child.kill();
      }
    }
  }

  /// Invalidate all previous scan/import jobs, kill their children,
  /// and return the new generation.
  pub fn begin_background_work(&self) -> u64 {
    let generation = self.background_generation.fetch_add(1, Ordering::AcqRel) + 1;
    self.kill_all_children();
    generation
  }

  pub fn cancel_background_work(&self) {
    self.background_generation.fetch_add(1, Ordering::AcqRel);
    self.kill_all_children();
  }

  pub fn background_work_is_current(&self, generation: u64) -> bool {
    self.background_generation.load(Ordering::Acquire) == generation
  }

  /// Snapshot of the current background generation (for long passes
  /// that want to notice cancel/hub-switch between items).
  pub fn background_generation(&self) -> u64 {
    self.background_generation.load(Ordering::Acquire)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use wait_timeout::ChildExt;

  #[test]
  fn path_is_within_folds_case_and_resolves_dots() {
    let root = Path::new("C:/Videos/Hub/vha-Demo");
    assert!(path_is_within(root, root));
    assert!(path_is_within(
      Path::new("c:/videos/hub/VHA-demo/thumbnails/a.jpg"),
      root
    ));
    assert!(path_is_within(
      Path::new("C:/Videos/Hub/other/../vha-Demo/clips/b.mp4"),
      root
    ));
    // A sibling folder that only shares the name prefix is outside.
    assert!(!path_is_within(Path::new("C:/Videos/Hub/vha-Demo2/a.jpg"), root));
    assert!(!path_is_within(Path::new("C:/Videos/Hub"), root));
  }

  #[test]
  fn kill_all_children_terminates_a_registered_child() {
    // A long-lived, harmless child: `ping` counting seconds on
    // Windows, `sleep` elsewhere. Killed well before it finishes.
    #[cfg(windows)]
    let spawned = std::process::Command::new("ping")
      .args(["-n", "30", "127.0.0.1"])
      .stdout(std::process::Stdio::null())
      .stderr(std::process::Stdio::null())
      .spawn();
    #[cfg(not(windows))]
    let spawned = std::process::Command::new("sleep")
      .arg("30")
      .stdout(std::process::Stdio::null())
      .stderr(std::process::Stdio::null())
      .spawn();
    let spawned = spawned.expect("spawn sleeper");
    let child = Arc::new(Mutex::new(spawned));
    let infra = Infra::new();
    let child_id = infra.register_child(child.clone()).expect("register");
    infra.kill_all_children();
    let mut child = child.lock().expect("child lock");
    let status = child
      .wait_timeout(Duration::from_secs(10))
      .expect("wait")
      .expect("registered child must be killed, not left running");
    assert!(!status.success(), "killed sleeper must not exit cleanly");
    drop(child);
    infra.unregister_child(child_id);
  }

  #[test]
  fn begin_and_cancel_invalidate_previous_generations() {
    let infra = Infra::new();
    let generation = infra.begin_background_work();
    assert!(infra.background_work_is_current(generation));
    infra.cancel_background_work();
    assert!(!infra.background_work_is_current(generation));
    let next = infra.begin_background_work();
    assert_eq!(next, generation + 2);
    assert!(infra.background_work_is_current(next));
  }
}
