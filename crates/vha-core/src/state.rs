use std::{
  collections::HashSet,
  path::{Path, PathBuf},
  sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
  },
};

use serde_json::{Value, json};

/// The settings directory: the portable executable dir when set, else
/// the OS config dir under `video-hub-app-2`. Pure so the precedence
/// is testable without touching the process environment.
pub fn settings_dir(
  portable_executable_dir: Option<&Path>,
  config_dir: Option<&Path>,
) -> Option<PathBuf> {
  match portable_executable_dir {
    Some(portable) => Some(portable.to_path_buf()),
    None => config_dir.map(|dir| dir.join("video-hub-app-2")),
  }
}

/// [`settings_dir`] resolved from this process's environment:
/// `PORTABLE_EXECUTABLE_DIR` first, else `dirs::config_dir()`.
pub fn resolved_settings_dir() -> Option<PathBuf> {
  let portable = std::env::var_os("PORTABLE_EXECUTABLE_DIR").map(PathBuf::from);
  let config_dir = dirs::config_dir();
  settings_dir(portable.as_deref(), config_dir.as_deref())
}

#[derive(Clone)]
pub struct CurrentHub {
  pub path: PathBuf,
  pub asset_folder: PathBuf,
  pub input_dirs: Value,
  pub screenshot_settings: Value,
  pub known_paths: HashSet<PathBuf>,
}

pub struct VhaState {
  settings_file: PathBuf,
  face_settings: Mutex<Value>,
  photo_settings: Mutex<Value>,
  model_download_cancel: Arc<AtomicBool>,
  model_download_running: Arc<AtomicBool>,
  /// Serializes every face-store writer (scan passes, attributes,
  /// re-clustering, person edits) so concurrent passes cannot race on
  /// index.json / embeddings.bin. Long passes lock it on their worker
  /// thread; edits lock it on a spawned thread, never on the IPC thread.
  face_work_lock: Arc<Mutex<()>>,
  /// The hub's image elements as known to the backend: seeded from the
  /// hub file on open and updated as the media pipeline discovers
  /// videos. The auto-scan hook scans from this snapshot instead of
  /// re-reading the .vha2 on disk (which only holds saved state, so
  /// freshly imported videos used to be invisible to it).
  media_elements: Mutex<Vec<Value>>,
  face_provider_info: Mutex<Option<Value>>,
  current_hub: Mutex<Option<CurrentHub>>,
  system_messages: Mutex<Value>,
  additional_extensions: Mutex<Vec<String>>,
  frontend_ready: AtomicBool,
  ready_to_quit: AtomicBool,
  /// Hub path requested before the frontend was listening (launch argv,
  /// macOS Opened event, single-instance second launch during startup).
  /// The frontend pulls it via the get_launch_file command at startup.
  launch_file: Mutex<Option<PathBuf>>,
  /// Child-process registry, folder watchers, and the background-work
  /// generation (see `infra`). Shared 1:1 with the `JobCtx` handed to
  /// background jobs, so a generation bump kills exactly the children
  /// those jobs registered. Delegate through the accessors below or
  /// reach the `Arc` via [`VhaState::infra`].
  infra: Arc<crate::infra::Infra>,
}

impl VhaState {
  pub fn new() -> Result<Self, String> {
    let settings_directory = resolved_settings_dir().ok_or_else(|| {
      "Cannot determine the operating system configuration directory".to_string()
    })?;

    // shortcut: crate embeds the repo-layout-relative i18n JSON, revisit when localization moves to shell/resource
    let english: Value = serde_json::from_str(include_str!("../../../i18n/en.json"))
      .map_err(|error| format!("Cannot load English system messages: {error}"))?;
    let system_messages = english
      .get("SYSTEM")
      .cloned()
      .unwrap_or_else(|| Value::Object(serde_json::Map::new()));

    Ok(Self {
      settings_file: settings_directory.join("settings.json"),
      face_settings: Mutex::new(crate::face::default_face_settings()),
      photo_settings: Mutex::new(crate::photo::default_photo_settings()),
      model_download_cancel: Arc::new(AtomicBool::new(false)),
      model_download_running: Arc::new(AtomicBool::new(false)),
      face_work_lock: Arc::new(Mutex::new(())),
      media_elements: Mutex::new(Vec::new()),
      face_provider_info: Mutex::new(None),
      current_hub: Mutex::new(None),
      system_messages: Mutex::new(system_messages),
      additional_extensions: Mutex::new(Vec::new()),
      frontend_ready: AtomicBool::new(false),
      ready_to_quit: AtomicBool::new(false),
      launch_file: Mutex::new(None),
      infra: Arc::new(crate::infra::Infra::new()),
    })
  }

  pub fn settings_file(&self) -> PathBuf {
    self.settings_file.clone()
  }

  /// The infrastructure struct this state shares with every `JobCtx`
  /// built from it (child registry, watchers, background generation).
  pub fn infra(&self) -> Arc<crate::infra::Infra> {
    self.infra.clone()
  }

  /// The face settings of the open hub (Electron's GLOBALS.faceSettings):
  /// read from the hub's FinalObject on open, partially merged on
  /// `face-settings-updated`.
  pub fn face_settings(&self) -> Result<Value, String> {
    Ok(
      self
        .face_settings
        .lock()
        .map_err(|_| "Face settings state is unavailable".to_string())?
        .clone(),
    )
  }

  pub fn set_face_settings_from_final_object(&self, final_object: &Value) -> Result<(), String> {
    *self
      .face_settings
      .lock()
      .map_err(|_| "Face settings state is unavailable".to_string())? =
      crate::face::face_settings_with_defaults(final_object.get("faceSettings"));
    Ok(())
  }

  /// The photo settings of the open hub: read from the hub's
  /// FinalObject on open, partially merged on `photo-settings-updated`.
  pub fn photo_settings(&self) -> Result<Value, String> {
    Ok(
      self
        .photo_settings
        .lock()
        .map_err(|_| "Photo settings state is unavailable".to_string())?
        .clone(),
    )
  }

  pub fn set_photo_settings_from_final_object(&self, final_object: &Value) -> Result<(), String> {
    *self
      .photo_settings
      .lock()
      .map_err(|_| "Photo settings state is unavailable".to_string())? =
      crate::photo::photo_settings_with_defaults(final_object.get("photoSettings"));
    Ok(())
  }

  pub fn update_photo_settings(&self, patch: &Value) -> Result<Value, String> {
    let mut current = self
      .photo_settings
      .lock()
      .map_err(|_| "Photo settings state is unavailable".to_string())?;
    if let (Some(target), Some(source)) = (current.as_object_mut(), patch.as_object()) {
      for (key, value) in source {
        target.insert(key.clone(), value.clone());
      }
    }
    Ok(current.clone())
  }

  /// The provider resolution reported by the most recent face engine
  /// run in this process (Electron reports the worker's resolution in
  /// the model status the same way).
  pub fn face_provider_info(&self) -> Result<Option<Value>, String> {
    Ok(
      self
        .face_provider_info
        .lock()
        .map_err(|_| "Face provider state is unavailable".to_string())?
        .clone(),
    )
  }

  pub fn set_face_provider_info(&self, info: Value) -> Result<(), String> {
    *self
      .face_provider_info
      .lock()
      .map_err(|_| "Face provider state is unavailable".to_string())? = Some(info);
    Ok(())
  }

  pub fn update_face_settings(&self, patch: &Value) -> Result<Value, String> {
    let mut current = self
      .face_settings
      .lock()
      .map_err(|_| "Face settings state is unavailable".to_string())?;
    if let (Some(target), Some(source)) = (current.as_object_mut(), patch.as_object()) {
      for (key, value) in source {
        target.insert(key.clone(), value.clone());
      }
    }
    let merged = current.clone();
    drop(current);
    // A provider/pack change invalidates the stored resolution: the
    // settings UI must not keep showing the previous provider.
    let invalidates = patch
      .as_object()
      .map(|source| source.contains_key("provider") || source.contains_key("modelPack"))
      .unwrap_or(false);
    if invalidates {
      if let Ok(mut info) = self.face_provider_info.lock() {
        *info = None;
      }
    }
    Ok(merged)
  }

  /// Start bookkeeping for a model download. Returns the cancel flag
  /// to hand to the download, or None when one is already running.
  pub fn begin_model_download(&self) -> Option<Arc<AtomicBool>> {
    if self
      .model_download_running
      .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
      .is_err()
    {
      return None;
    }
    self.model_download_cancel.store(false, Ordering::Relaxed);
    Some(self.model_download_cancel.clone())
  }

  pub fn cancel_model_download(&self) {
    self.model_download_cancel.store(true, Ordering::Relaxed);
  }

  pub fn finish_model_download(&self) {
    self.model_download_running.store(false, Ordering::Relaxed);
  }

  /// Whether a model download currently holds the single-flight slot
  /// (`begin_model_download` would return None).
  pub fn model_download_in_progress(&self) -> bool {
    self.model_download_running.load(Ordering::Relaxed)
  }

  /// The lock serializing all face-store writes (see the field doc).
  /// Clone it into worker threads and lock it there.
  pub fn face_work_lock(&self) -> Arc<Mutex<()>> {
    self.face_work_lock.clone()
  }

  /// Replace the backend's known hub elements (hub open).
  pub fn set_media_elements(&self, elements: &[Value]) -> Result<(), String> {
    *self
      .media_elements
      .lock()
      .map_err(|_| "Media element state is unavailable".to_string())? = elements.to_vec();
    Ok(())
  }

  /// Record one newly discovered/exported element (upsert by hash) so
  /// the face auto-scan sees imports before the hub file is next saved.
  pub fn record_media_element(&self, element: Value) -> Result<(), String> {
    let mut elements = self
      .media_elements
      .lock()
      .map_err(|_| "Media element state is unavailable".to_string())?;
    let hash = element.get("hash").and_then(Value::as_str).map(str::to_string);
    if let Some(hash) = hash {
      if let Some(existing) = elements
        .iter_mut()
        .find(|e| e.get("hash").and_then(Value::as_str) == Some(hash.as_str()))
      {
        *existing = element;
        return Ok(());
      }
    }
    elements.push(element);
    Ok(())
  }

  /// Snapshot of the backend's known hub elements.
  pub fn media_elements(&self) -> Result<Vec<Value>, String> {
    Ok(
      self
        .media_elements
        .lock()
        .map_err(|_| "Media element state is unavailable".to_string())?
        .clone(),
    )
  }

  pub fn set_current_hub(&self, hub: CurrentHub) -> Result<(), String> {
    *self
      .current_hub
      .lock()
      .map_err(|_| "Current hub state is unavailable".to_string())? = Some(hub);
    Ok(())
  }

  pub fn current_hub(&self) -> Result<Option<CurrentHub>, String> {
    Ok(
      self
        .current_hub
        .lock()
        .map_err(|_| "Current hub state is unavailable".to_string())?
        .clone(),
    )
  }

  pub fn current_vha_file(&self) -> Result<Option<PathBuf>, String> {
    Ok(self.current_hub()?.map(|hub| hub.path))
  }

  pub fn update_source_folder(
    &self,
    source_index: u64,
    path: PathBuf,
    watch: bool,
  ) -> Result<(), String> {
    let mut current = self
      .current_hub
      .lock()
      .map_err(|_| "Current hub state is unavailable".to_string())?;
    let hub = current
      .as_mut()
      .ok_or_else(|| "No hub is currently open".to_string())?;
    let sources = hub
      .input_dirs
      .as_object_mut()
      .ok_or_else(|| "Current hub inputDirs must be an object".to_string())?;
    sources.insert(
      source_index.to_string(),
      json!({ "path": path.to_string_lossy(), "watch": watch }),
    );
    Ok(())
  }

  pub fn set_source_watch(&self, source_index: u64, watch: bool) -> Result<(), String> {
    let mut current = self
      .current_hub
      .lock()
      .map_err(|_| "Current hub state is unavailable".to_string())?;
    let hub = current
      .as_mut()
      .ok_or_else(|| "No hub is currently open".to_string())?;
    let source = hub
      .input_dirs
      .as_object_mut()
      .and_then(|sources| sources.get_mut(&source_index.to_string()))
      .and_then(Value::as_object_mut)
      .ok_or_else(|| format!("Unknown input source {source_index}"))?;
    source.insert("watch".to_string(), Value::Bool(watch));
    Ok(())
  }

  /// Current watch flag for one source of the open hub, if any.
  pub fn source_watch(&self, source_index: u64) -> Option<bool> {
    let current = self.current_hub.lock().ok()?;
    let hub = current.as_ref()?;
    hub.input_dirs
      .get(source_index.to_string().as_str())
      .and_then(|source| source.get("watch"))
      .and_then(Value::as_bool)
  }

  pub fn set_launch_file(&self, path: PathBuf) {
    if let Ok(mut launch_file) = self.launch_file.lock() {
      *launch_file = Some(path);
    }
  }

  pub fn take_launch_file(&self) -> Option<PathBuf> {
    self.launch_file.lock().ok().and_then(|mut launch| launch.take())
  }

  /// Delegate to [`crate::infra::Infra::start_watching`]; the hub's
  /// asset folder (snapshotted here under the hub lock, released
  /// before the call) is passed so hub-generated media inside a
  /// watched source never triggers a rescan.
  pub fn start_watching(
    &self,
    on_change: Arc<dyn Fn(u64) + Send + Sync>,
    source_index: u64,
    path: &std::path::Path,
  ) -> Result<(), String> {
    let asset_folder = self
      .current_hub
      .lock()
      .ok()
      .and_then(|current| current.as_ref().map(|hub| hub.asset_folder.clone()));
    self
      .infra
      .start_watching(on_change, source_index, path, asset_folder)
  }

  pub fn stop_watching(&self, source_index: u64) {
    self.infra.stop_watching(source_index);
  }

  pub fn stop_all_watching(&self) {
    self.infra.stop_all_watching();
  }

  pub fn add_known_path(&self, path: PathBuf) -> Result<(), String> {
    let mut current = self
      .current_hub
      .lock()
      .map_err(|_| "Current hub state is unavailable".to_string())?;
    if let Some(hub) = current.as_mut() {
      hub.known_paths.insert(path);
    }
    Ok(())
  }

  pub fn set_system_messages(&self, messages: Value) -> Result<(), String> {
    *self
      .system_messages
      .lock()
      .map_err(|_| "System message state is unavailable".to_string())? = messages;
    Ok(())
  }

  pub fn system_message(&self, key: &str, fallback: &str) -> String {
    self
      .system_messages
      .lock()
      .ok()
      .and_then(|messages| messages.get(key).and_then(Value::as_str).map(str::to_string))
      .unwrap_or_else(|| fallback.to_string())
  }

  pub fn set_additional_extensions(&self, extensions: Vec<String>) -> Result<(), String> {
    *self
      .additional_extensions
      .lock()
      .map_err(|_| "Additional extension state is unavailable".to_string())? = extensions;
    Ok(())
  }

  pub fn additional_extensions(&self) -> Result<Vec<String>, String> {
    Ok(
      self
        .additional_extensions
        .lock()
        .map_err(|_| "Additional extension state is unavailable".to_string())?
        .clone(),
    )
  }

  /// Delegate to [`crate::infra::Infra::register_child`]. Kept on
  /// `VhaState` so existing callers/tests are unchanged; new code
  /// should go through `JobCtx::infra` / [`VhaState::infra`].
  pub fn register_child(
    &self,
    child: Arc<Mutex<std::process::Child>>,
  ) -> Result<u64, String> {
    self.infra.register_child(child)
  }

  pub fn unregister_child(&self, child_id: u64) {
    self.infra.unregister_child(child_id);
  }

  /// Invalidate all previous scan/import jobs and return the new generation.
  pub fn begin_background_work(&self) -> u64 {
    self.infra.begin_background_work()
  }

  pub fn cancel_background_work(&self) {
    self.infra.cancel_background_work();
  }

  pub fn background_work_is_current(&self, generation: u64) -> bool {
    self.infra.background_work_is_current(generation)
  }

  /// Snapshot of the current background generation (for long passes
  /// that want to notice cancel/hub-switch between items).
  pub fn background_generation(&self) -> u64 {
    self.infra.background_generation()
  }

  pub fn mark_frontend_ready(&self) {
    self.frontend_ready.store(true, Ordering::Release);
  }

  pub fn frontend_ready(&self) -> bool {
    self.frontend_ready.load(Ordering::Acquire)
  }

  pub fn allow_quit(&self) {
    self.cancel_background_work();
    self.ready_to_quit.store(true, Ordering::Release);
  }

  pub fn ready_to_quit(&self) -> bool {
    self.ready_to_quit.load(Ordering::Acquire)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn model_download_slot_reports_and_excludes_a_second_begin() {
    let state = VhaState::new().expect("state");
    assert!(!state.model_download_in_progress());
    let cancel = state.begin_model_download().expect("first begin");
    assert!(state.model_download_in_progress());
    assert!(
      state.begin_model_download().is_none(),
      "a second begin must be refused while one runs"
    );
    state.finish_model_download();
    assert!(!state.model_download_in_progress());
    assert!(state.begin_model_download().is_some());
    drop(cancel);
  }

  #[test]
  fn face_work_lock_excludes_concurrent_holders() {
    let state = VhaState::new().expect("state");
    let lock = state.face_work_lock();
    let _guard = lock.lock().expect("first holder");
    assert!(lock.try_lock().is_err(), "second holder must be excluded");
    drop(_guard);
    assert!(lock.try_lock().is_ok(), "lock frees after the holder drops");
  }

  #[test]
  fn settings_dir_portable_env_wins_over_config_dir() {
    let portable = std::path::Path::new(r"C:\portable");
    let config = std::path::Path::new(r"C:\Users\x\AppData\Roaming");
    assert_eq!(
      settings_dir(Some(portable), Some(config)),
      Some(PathBuf::from(r"C:\portable"))
    );
  }

  #[test]
  fn settings_dir_falls_back_to_config_dir_video_hub_app_2() {
    let config = std::path::Path::new(r"C:\Users\x\AppData\Roaming");
    assert_eq!(
      settings_dir(None, Some(config)),
      Some(config.join("video-hub-app-2"))
    );
  }

  #[test]
  fn settings_dir_without_either_source_is_none() {
    assert_eq!(settings_dir(None, None), None);
  }
}
