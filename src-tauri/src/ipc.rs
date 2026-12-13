use std::{
  fs,
  path::{Path, PathBuf},
  process::Command,
  sync::Arc,
};

use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State, Window};

use crate::{
  face, hub, media, settings,
  state::{CurrentHub, VhaState},
};
use vha_core::JobCtx;

/// Emit the same argument list shape as Electron's `event.sender.send(...)`.
/// The TypeScript bridge spreads this array when it invokes Angular callbacks.
pub(crate) fn emit_to_angular(
  window: &Window,
  channel: &str,
  args: Vec<Value>,
) -> Result<(), String> {
  window
    .emit(channel, Value::Array(args))
    .map_err(|error| error.to_string())
}

/// Tauri adapter for `vha_core::EventSink`: core progress events go
/// through the same `Value::Array(args)` wire shape as before.
struct TauriEventSink(AppHandle);

impl vha_core::EventSink for TauriEventSink {
  fn emit(&self, channel: &str, args: Vec<Value>) {
    let _ = self.0.emit(channel, Value::Array(args));
  }
}

/// Build the `JobCtx` handed to core background jobs: the shared
/// state plus a Tauri-backed event sink for this window's app.
fn job_ctx(window: &Window, state: &Arc<VhaState>) -> JobCtx {
  JobCtx {
    state: state.clone(),
    sink: Arc::new(TauriEventSink(window.app_handle().clone())),
  }
}

/// First `.vha2` path among launch arguments (file association / argv).
pub(crate) fn launch_file_from_args(args: &[String]) -> Option<PathBuf> {
  args.iter().skip(1).find_map(|arg| {
    let path = PathBuf::from(arg);
    let is_hub = path
      .extension()
      .and_then(|ext| ext.to_str())
      .is_some_and(|ext| ext.eq_ignore_ascii_case("vha2"));
    is_hub.then_some(path)
  })
}

/// A hub was requested from outside the running frontend (single-instance
/// second launch, macOS Opened event, .vha2 drag-and-drop handled in the
/// bridge). Deliver it through the Angular save-and-load flow when the
/// frontend is listening; otherwise stash it for the startup pull.
pub(crate) fn handle_external_hub_path(app: &AppHandle, path: PathBuf) {
  let state = app.state::<Arc<VhaState>>();
  if state.frontend_ready() {
    if let Some(window) = app.get_webview_window("main") {
      let _ = window.emit(
        "open-hub-file-from-os",
        Value::Array(vec![Value::String(path.to_string_lossy().to_string())]),
      );
      return;
    }
  }
  state.set_launch_file(path);
}

/// Frontend startup pull for a hub requested before it was listening.
#[tauri::command]
pub fn get_launch_file(state: State<'_, Arc<VhaState>>) -> Option<String> {
  state
    .take_launch_file()
    .map(|path| path.to_string_lossy().to_string())
}


fn required_arg<'a>(args: &'a [Value], index: usize) -> Result<&'a Value, String> {
  args
    .get(index)
    .ok_or_else(|| format!("Missing IPC argument at index {index}"))
}

fn path_arg(args: &[Value], index: usize) -> Result<PathBuf, String> {
  required_arg(args, index)?
    .as_str()
    .filter(|path| !path.is_empty())
    .map(PathBuf::from)
    .ok_or_else(|| format!("IPC argument {index} must be a non-empty path"))
}

fn source_index_arg(args: &[Value], index: usize) -> Result<u64, String> {
  match required_arg(args, index)? {
    Value::Number(number) => number
      .as_u64()
      .ok_or_else(|| "Input source index must be a non-negative integer".to_string()),
    Value::String(number) => number
      .parse()
      .map_err(|_| "Input source index must be a non-negative integer".to_string()),
    _ => Err("Input source index must be a non-negative integer".to_string()),
  }
}

fn default_screenshot_settings() -> Value {
  json!({
    "height": 288,
    "fixed": false,
    "n": 5,
    "clipHeight": 144,
    "clipSnippetLength": 1,
    "clipSnippets": 0
  })
}

fn screenshot_settings_from_wizard(wizard: &Value) -> Value {
  let fixed = wizard
    .get("isFixedNumberOfScreenshots")
    .and_then(Value::as_bool)
    .unwrap_or(false);
  let number_of_screenshots = if fixed { "ssConstant" } else { "ssVariable" };
  let clip_snippets = if wizard
    .get("extractClips")
    .and_then(Value::as_bool)
    .unwrap_or(false)
  {
    wizard.get("clipSnippets").cloned().unwrap_or_else(|| Value::from(0))
  } else {
    Value::from(0)
  };

  json!({
    "clipHeight": wizard.get("clipHeight").cloned().unwrap_or_else(|| Value::from(144)),
    "clipSnippetLength": wizard.get("clipSnippetLength").cloned().unwrap_or_else(|| Value::from(1)),
    "clipSnippets": clip_snippets,
    "fixed": fixed,
    "height": wizard.get("screenshotSizeForImport").cloned().unwrap_or_else(|| Value::from(288)),
    "n": wizard.get(number_of_screenshots).cloned().unwrap_or_else(|| Value::from(5))
  })
}

fn system_locale() -> String {
  sys_locale::get_locale().unwrap_or_else(|| "en".to_string())
}

fn show_error(window: &Window, state: &Arc<VhaState>, content: &str, details: &str) -> Result<(), String> {
  emit_to_angular(
    window,
    "show-msg-dialog",
    vec![
      Value::String(state.system_message("error", "Error")),
      Value::String(content.to_string()),
      Value::String(details.to_string()),
    ],
  )
}

fn with_error_dialog(
  window: &Window,
  state: &Arc<VhaState>,
  content: &str,
  result: Result<(), String>,
) -> Result<(), String> {
  match result {
    Ok(()) => Ok(()),
    Err(error) => {
      show_error(window, state, content, &error)?;
      Err(error)
    }
  }
}

fn finish_import(window: &Window) {
  let _ = emit_to_angular(
    window,
    "import-progress-update",
    vec![Value::from(1), Value::from(1), Value::String("done".to_string())],
  );
}

/// Bridge from a core folder-watch change to the media pipeline: the
/// debouncer in `vha_core::state` only reports the changed source index,
/// so the hub check, the generation bump and the scan dispatch — formerly
/// the debouncer callback body in `state.rs` — live here, building the
/// `JobCtx` the media pipeline runs under.
fn watch_change_callback(
  window: &Window,
  state: Arc<VhaState>,
) -> Arc<dyn Fn(u64) + Send + Sync> {
  let ctx = job_ctx(window, &state);
  Arc::new(move |source_index| {
    if state.current_vha_file().ok().flatten().is_some() {
      let generation = state.begin_background_work();
      media::spawn_scan(ctx.clone(), generation, Some(vec![source_index]));
    }
  })
}

fn open_hub(window: &Window, state: &Arc<VhaState>, path: PathBuf) -> Result<(), String> {
  let loaded = hub::load(&path)?;

  // Only expose this hub's generated media directory, not the whole filesystem
  // or even unrelated siblings in the output directory.
  window
    .app_handle()
    .asset_protocol_scope()
    .allow_directory(&loaded.asset_folder, true)
    .map_err(|error| format!("Cannot allow hub media access: {error}"))?;

  state.stop_all_watching();
  let generation = state.begin_background_work();
  finish_import(window);

  let path_string = path.to_string_lossy().to_string();
  let output_folder = loaded.output_folder.to_string_lossy().to_string();
  let final_object = loaded.final_object;
  let connected_sources = hub::connected_sources(&final_object);
  let images_empty = final_object
    .get("images")
    .and_then(Value::as_array)
    .map(|images| images.is_empty())
    .unwrap_or(true);
  let screenshot_settings = final_object
    .get("screenshotSettings")
    .cloned()
    .unwrap_or_else(default_screenshot_settings);
  let input_dirs = final_object
    .get("inputDirs")
    .cloned()
    .unwrap_or_else(|| json!({}));
  let known_paths = hub::known_paths(&final_object);

  let scan_sources: Vec<u64> = connected_sources
    .iter()
    .filter(|(source_index, _)| {
      images_empty
        || input_dirs
          .get(source_index.to_string().as_str())
          .and_then(|source| source.get("watch"))
          .and_then(Value::as_bool)
          .unwrap_or(false)
    })
    .map(|(source_index, _)| *source_index)
    .collect();

  let watch_sources: Vec<(u64, PathBuf)> = connected_sources
    .iter()
    .filter(|(source_index, _)| {
      input_dirs
        .get(source_index.to_string().as_str())
        .and_then(|source| source.get("watch"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
    })
    .map(|(source_index, source_path)| (*source_index, PathBuf::from(source_path)))
    .collect();

  state.set_current_hub(CurrentHub {
    path,
    asset_folder: loaded.asset_folder,
    input_dirs,
    screenshot_settings,
    known_paths,
  })?;
  state.set_face_settings_from_final_object(&final_object)?;
  state.set_photo_settings_from_final_object(&final_object)?;
  // Seed the backend element snapshot the face auto-scan works from.
  let media_elements: Vec<Value> = final_object
    .get("images")
    .and_then(Value::as_array)
    .cloned()
    .unwrap_or_default();
  state.set_media_elements(&media_elements)?;

  emit_to_angular(
    window,
    "final-object-returning",
    vec![
      final_object,
      Value::String(path_string),
      Value::String(output_folder),
    ],
  )?;

  for (source_index, source_path) in connected_sources {
    emit_to_angular(
      window,
      "directory-now-connected",
      vec![Value::from(source_index), Value::String(source_path)],
    )?;
  }

  // watch=true sources get their initial scan above and continuous native
  // watching from here on (debounced rescans, stoppable per source).
  if !scan_sources.is_empty() {
    media::spawn_scan(job_ctx(window, state), generation, Some(scan_sources));
  }
  for (source_index, source_path) in &watch_sources {
    if let Err(error) = state.start_watching(watch_change_callback(window, state.clone()), *source_index, source_path.as_path()) {
      eprintln!("Could not watch source {source_index} ({}): {error}", source_path.display());
    }
  }

  Ok(())
}

fn open_hub_with_feedback(window: &Window, state: &Arc<VhaState>, path: PathBuf) -> Result<(), String> {
  match open_hub(window, state, path.clone()) {
    Ok(()) => Ok(()),
    Err(error) => {
      let content = state.system_message("noSuchFileFound", "Could not open the hub file");
      show_error(window, state, &content, &error)?;
      emit_to_angular(window, "please-open-wizard", Vec::new())?;
      Err(error)
    }
  }
}

fn just_started(window: &Window, state: &Arc<VhaState>) -> Result<(), String> {
  state.mark_frontend_ready();
  let locale = system_locale();

  if let Ok(theme) = window.theme() {
    let mode = if matches!(theme, tauri::Theme::Dark) { "dark" } else { "light" };
    emit_to_angular(
      window,
      "os-dark-mode-change",
      vec![Value::String(mode.to_string())],
    )?;
  }

  match settings::load(&state.settings_file()) {
    Ok(Some(saved_settings)) => {
      if let Some(extensions) = saved_settings
        .pointer("/appState/addtionalExtensions")
        .and_then(Value::as_str)
      {
        state.set_additional_extensions(
          extensions.split(',').map(|item| item.trim().to_string()).collect(),
        )?;
      }

      emit_to_angular(
        window,
        "settings-returning",
        vec![saved_settings, Value::String(locale)],
      )
    }
    Ok(None) => {
      emit_to_angular(
        window,
        "set-language-based-off-system-locale",
        vec![Value::String(locale)],
      )?;
      emit_to_angular(window, "please-open-wizard", vec![Value::Bool(true)])
    }
    Err(error) => {
      eprintln!("{error}");
      show_error(window, state, "Could not restore application settings", &error)?;
      emit_to_angular(window, "please-open-wizard", vec![Value::Bool(false)])
    }
  }
}

fn current_hub_from_settings(settings: &Value) -> Option<PathBuf> {
  settings
    .pointer("/appState/currentVhaFile")
    .and_then(Value::as_str)
    .filter(|path| !path.is_empty())
    .map(PathBuf::from)
}

fn close_with_save(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  state.cancel_background_work();
  finish_import(window);
  let saved_settings = required_arg(args, 0)?;
  let final_object = args.get(1);

  let result = (|| {
    settings::save(&state.settings_file(), saved_settings)?;

    if let Some(final_object) = final_object.filter(|value| !value.is_null()) {
      let current_path = state
        .current_vha_file()?
        .or_else(|| current_hub_from_settings(saved_settings))
        .ok_or_else(|| "Cannot determine which hub file to save".to_string())?;
      hub::save(&current_path, final_object)?;
    }

    Ok::<(), String>(())
  })();

  if let Err(error) = result {
    show_error(
      window,
      state,
      "Changes could not be saved. The app will stay open.",
      &error,
    )?;
    return Err(error);
  }

  state.allow_quit();
  window.close().map_err(|error| error.to_string())
}

fn load_this_vha_file(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  state.cancel_background_work();
  finish_import(window);
  let path = path_arg(args, 0)?;

  if let Some(final_object) = args.get(1).filter(|value| !value.is_null()) {
    let save_result = (|| {
      let current_path = state
        .current_vha_file()?
        .ok_or_else(|| "Cannot determine which hub to save before opening another".to_string())?;
      hub::save(&current_path, final_object)
    })();

    if let Err(error) = save_result {
      show_error(
        window,
        state,
        "The current hub could not be saved. The other hub was not opened.",
        &error,
      )?;
      return Err(error);
    }
  }

  open_hub_with_feedback(window, state, path)
}

fn start_import(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let wizard = required_arg(args, 0)?;
  let hub_name = wizard
    .get("futureHubName")
    .and_then(Value::as_str)
    .ok_or_else(|| "The import wizard is missing futureHubName".to_string())?;
  hub::validate_hub_name(hub_name)?;
  let output_folder = wizard
    .get("selectedOutputFolder")
    .and_then(Value::as_str)
    .filter(|path| !path.is_empty())
    .map(PathBuf::from)
    .ok_or_else(|| "The import wizard is missing selectedOutputFolder".to_string())?;
  let hub_path = output_folder.join(format!("{hub_name}.vha2"));

  if hub_path.exists() {
    show_error(
      window,
      state,
      &state.system_message("hubAlreadyExists", "A hub with this name already exists"),
      &state.system_message("pleaseChangeName", "Please choose a different hub name"),
    )?;
    emit_to_angular(window, "please-fix-hub-name", Vec::new())?;
    return Ok(());
  }

  let input_dirs = wizard
    .get("selectedSourceFolder")
    .cloned()
    .filter(Value::is_object)
    .ok_or_else(|| "The import wizard is missing selectedSourceFolder".to_string())?;
  let screenshot_settings = screenshot_settings_from_wizard(wizard);
  let final_object = json!({
    "addTags": [],
    "hubName": hub_name,
    "images": [],
    "inputDirs": input_dirs.clone(),
    "numOfFolders": 0,
    "removeTags": [],
    "screenshotSettings": screenshot_settings.clone(),
    "version": 3
  });

  let asset_folder = output_folder.join(format!("vha-{hub_name}"));
  for folder in ["thumbnails", "filmstrips", "clips"] {
    let path = asset_folder.join(folder);
    fs::create_dir_all(&path)
      .map_err(|error| format!("Cannot create {}: {error}", path.display()))?;
  }
  // Electron creates the initial VHA file before starting extraction. Keep the
  // same recoverability guarantee, but use atomic persistence and backups.
  hub::save(&hub_path, &final_object)?;

  window
    .app_handle()
    .asset_protocol_scope()
    .allow_directory(&asset_folder, true)
    .map_err(|error| format!("Cannot allow hub media access: {error}"))?;

  state.stop_all_watching();
  let generation = state.begin_background_work();
  finish_import(window);
  state.set_current_hub(CurrentHub {
    path: hub_path.clone(),
    asset_folder,
    input_dirs,
    screenshot_settings,
    known_paths: Default::default(),
  })?;
  state.set_face_settings_from_final_object(&final_object)?;
  state.set_photo_settings_from_final_object(&final_object)?;
  state.set_media_elements(&[])?;

  emit_to_angular(
    window,
    "final-object-returning",
    vec![
      final_object,
      Value::String(hub_path.to_string_lossy().to_string()),
      Value::String(output_folder.to_string_lossy().to_string()),
    ],
  )?;
  media::spawn_scan(job_ctx(window, state), generation, None);
  if let Ok(Some(current)) = state.current_hub() {
    let watch_sources: Vec<(u64, PathBuf)> = current
      .input_dirs
      .as_object()
      .map(|sources| {
        sources
          .iter()
          .filter_map(|(key, source)| {
            if !source.get("watch").and_then(Value::as_bool).unwrap_or(false) {
              return None;
            }
            let path = source.get("path").and_then(Value::as_str)?;
            let index = key.parse::<u64>().ok()?;
            Some((index, PathBuf::from(path)))
          })
          .collect()
      })
      .unwrap_or_default();
    for (source_index, source_path) in &watch_sources {
      if let Err(error) = state.start_watching(watch_change_callback(window, state.clone()), *source_index, source_path.as_path()) {
        eprintln!("Could not watch source {source_index} ({}): {error}", source_path.display());
      }
    }
  }
  Ok(())
}

fn start_watching_folder(
  window: &Window,
  state: &Arc<VhaState>,
  args: &[Value],
) -> Result<(), String> {
  let source_index = source_index_arg(args, 0)?;
  let source_path = path_arg(args, 1)?;
  // persistent=true (watch toggle on) also starts continuous watching;
  // persistent=false is a one-off scan (manual rescan / newly added source)
  // and must not clear an existing watch flag or stop an active watcher.
  let persistent = args
    .get(2)
    .and_then(Value::as_bool)
    .unwrap_or(false);
  let effective_watch = persistent || state.source_watch(source_index).unwrap_or(false);
  state.update_source_folder(source_index, source_path.clone(), effective_watch)?;
  if persistent {
    state.start_watching(watch_change_callback(window, state.clone()), source_index, &source_path)?;
  }
  let generation = state.begin_background_work();
  media::spawn_scan(
    job_ctx(window, state),
    generation,
    Some(vec![source_index]),
  );
  Ok(())
}

fn add_missing_thumbnails(
  window: &Window,
  state: &Arc<VhaState>,
  args: &[Value],
) -> Result<(), String> {
  let images = required_arg(args, 0)?
    .as_array()
    .cloned()
    .ok_or_else(|| "Missing-thumbnail input must be an array".to_string())?;
  let generation = state.begin_background_work();
  media::spawn_missing_thumbnails(job_ctx(window, state), generation, images);
  Ok(())
}

fn face_model_status(window: &Window, state: &Arc<VhaState>) -> Result<(), String> {
  let settings = state.face_settings()?;
  let resolution = state.face_provider_info()?;
  emit_to_angular(
    window,
    "face-model-status-returning",
    vec![face::model_status_with(
      &settings,
      &face::face_models_root(),
      resolution.as_ref(),
    )],
  )
}

fn face_get_index(window: &Window, state: &Arc<VhaState>) -> Result<(), String> {
  let settings = state.face_settings()?;
  let payload = match state.current_hub()? {
    Some(hub) => face::hub_index_payload(&hub.asset_folder, &settings),
    None => face::empty_index_payload(),
  };
  emit_to_angular(window, "face-index-returning", vec![payload])
}

/// All detected faces of one person (face-get-person-faces): backs
/// the "detected faces" viewer, which needs per-face records the slim
/// index payload no longer carries. Replies on
/// `face-person-faces-returning` with [personId, faces].
fn face_get_person_faces(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let person_id = string_arg(args, 0);
  let faces = match state.current_hub()? {
    Some(hub) => {
      let settings = state.face_settings()?;
      let store = face::hub_store(&hub.asset_folder, &settings);
      face::collect_person_faces(store.index(), &person_id)
    }
    None => Vec::new(),
  };
  emit_to_angular(
    window,
    "face-person-faces-returning",
    vec![Value::String(person_id), Value::Array(faces)],
  )
}

/// Mark/restore a false detection (face-set-face-excluded): toggles
/// the face's exclusion, re-clusters, then refreshes both the index
/// payload and the detected-faces viewer list. Runs on a worker
/// thread under the face-work lock, like the other store writers
/// (re-clustering must not occupy the IPC thread).
fn face_set_face_excluded(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let face_id = string_arg(args, 0);
  let excluded = args.get(1).and_then(Value::as_bool).unwrap_or(true);
  let Some(hub) = state.current_hub()? else {
    return Ok(());
  };
  let settings = state.face_settings()?;
  let lock = state.face_work_lock();
  let window = window.clone();
  std::thread::spawn(move || {
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut store = face::hub_store(&hub.asset_folder, &settings);
    let person_id = find_face_person_id(store.index(), &face_id);
    match store.set_face_excluded(&face_id, excluded) {
      Ok(true) => {
        // Index first, person faces second: the index receipt clears
        // the frontend's person-faces cache, so the refreshed list
        // must land after it.
        let _ = emit_to_angular(&window, "face-index-returning", vec![store.payload()]);
        if let Some(person_id) = person_id {
          let faces = face::collect_person_faces(store.index(), &person_id);
          let _ = emit_to_angular(
            &window,
            "face-person-faces-returning",
            vec![Value::String(person_id), Value::Array(faces)],
          );
        }
      }
      Ok(false) => {}
      Err(error) => eprintln!("face exclusion failed for {face_id}: {error}"),
    }
  });
  Ok(())
}

/// The person a face currently belongs to (its stored personId, retained
/// for excluded faces so the viewer can refresh/restore them).
fn find_face_person_id(index: &Value, face_id: &str) -> Option<String> {
  let videos = index.get("videos").and_then(Value::as_object)?;
  for entry in videos.values() {
    if let Some(faces) = entry.get("faces").and_then(Value::as_array) {
      for face in faces {
        if face.get("faceId").and_then(Value::as_str) == Some(face_id) {
          return face.get("personId").and_then(Value::as_str).map(str::to_string);
        }
      }
    }
  }
  None
}

fn face_settings_updated(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let patch = required_arg(args, 0)?;
  state.update_face_settings(patch)?;
  face_model_status(window, state)
}

fn photo_settings_updated(_window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let patch = required_arg(args, 0)?;
  state.update_photo_settings(patch)?;
  Ok(())
}

fn face_download_models(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let pack = string_arg(args, 0);
  if !crate::model_download::is_downloadable_pack(&pack) {
    return Err(format!("Unknown model pack: {pack}"));
  }
  let Some(cancel) = state.begin_model_download() else {
    return Ok(()); // a download is already running; its progress is showing
  };
  let app = window.app_handle().clone();
  std::thread::spawn(move || {
    let sink = TauriEventSink(app.clone());
    let result = crate::model_download::run_download(
      &sink,
      &pack,
      &crate::face::face_models_root(),
      &cancel,
    );
    let state = app.state::<Arc<VhaState>>();
    state.finish_model_download();
    if let Err(error) = result {
      let stage = if error == "cancelled" { "cancelled" } else { "error" };
      let _ = app.emit(
        "face-download-progress",
        Value::Array(vec![json!({
          "pack": pack,
          "stage": stage,
          "received": 0,
          "total": 0,
          "message": if stage == "error" { error } else { String::new() },
        })]),
      );
    }
    // Refresh the model status either way so the settings view
    // reflects whatever is on disk now.
    if let Ok(settings) = state.face_settings() {
      let resolution = state.face_provider_info().ok().flatten();
      let _ = app.emit(
        "face-model-status-returning",
        Value::Array(vec![face::model_status_with(
          &settings,
          &crate::face::face_models_root(),
          resolution.as_ref(),
        )]),
      );
    }
  });
  Ok(())
}

fn face_download_cancel(state: &Arc<VhaState>) -> Result<(), String> {
  state.cancel_model_download();
  Ok(())
}

fn string_arg(args: &[Value], index: usize) -> String {
  args
    .get(index)
    .and_then(Value::as_str)
    .unwrap_or_default()
    .to_string()
}

fn string_vec_arg(args: &[Value], index: usize) -> Vec<String> {
  args
    .get(index)
    .and_then(Value::as_array)
    .map(|items| {
      items
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
    })
    .unwrap_or_default()
}

/// Run a person edit serialized against every other face-store writer:
/// the edit itself runs on a worker thread holding the face-work lock
/// (queued behind any running scan pass), then the refreshed payload
/// is emitted exactly like the synchronous handlers did.
fn run_face_edit(
  window: &Window,
  state: &Arc<VhaState>,
  edit: impl FnOnce(&mut face::FaceStore) + Send + 'static,
) -> Result<(), String> {
  let Some(hub) = state.current_hub()? else {
    return Ok(());
  };
  let settings = state.face_settings()?;
  let lock = state.face_work_lock();
  let window = window.clone();
  std::thread::spawn(move || {
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut store = face::hub_store(&hub.asset_folder, &settings);
    edit(&mut store);
    let _ = emit_to_angular(&window, "face-index-returning", vec![store.payload()]);
  });
  Ok(())
}

/// Mirror of the face-recluster handler in main-face.ts: recluster,
/// then recompute attributes (the elements argument feeds the video
/// path registry), then return the payload. Runs on a worker thread
/// under the face-work lock: the full re-cluster plus per-person frame
/// extraction must not occupy the IPC (main) thread.
fn face_recluster(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let Some(hub) = state.current_hub()? else {
    return face_get_index(window, state);
  };
  let settings = state.face_settings()?;
  let elements = elements_arg(args, 0);
  let lock = state.face_work_lock();
  let app = window.app_handle().clone();
  let window = window.clone();
  std::thread::spawn(move || {
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut store = face::hub_store(&hub.asset_folder, &settings);
    crate::face_infer::recluster_pass(&settings, &mut store);
    let registry = crate::face_infer::registry_for(&hub.input_dirs, &elements);
    if let Some(info) = crate::face_infer::attributes_pass(&settings, &mut store, &registry) {
      let _ = app.state::<Arc<VhaState>>().set_face_provider_info(info);
    }
    let _ = emit_to_angular(&window, "face-index-returning", vec![store.payload()]);
  });
  Ok(())
}

fn elements_arg(args: &[Value], index: usize) -> Vec<Value> {
  args
    .get(index)
    .and_then(Value::as_array)
    .cloned()
    .unwrap_or_default()
}

/// Manual scan from Settings (face-scan-request): scan every element
/// that has no face data yet in the background, then recluster,
/// recompute attributes, and broadcast face-index-updated — the same
/// sequence the Electron face queue drains into.
fn face_scan_request(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let Some(hub) = state.current_hub()? else {
    return Ok(());
  };
  let settings = state.face_settings()?;
  let elements = elements_arg(args, 0);
  let sink: Arc<dyn vha_core::EventSink> =
    Arc::new(TauriEventSink(window.app_handle().clone()));
  let state = state.clone();
  let lock = state.face_work_lock();
  std::thread::spawn(move || {
    let _sleep_guard = crate::sleep::SleepGuard::acquire();
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let (provider_info, changed) = crate::face_infer::scan_missing_pass(
      &settings,
      &hub.asset_folder,
      &hub.input_dirs,
      &elements,
      Some(&state),
      Some(sink.as_ref()),
    );
    crate::face_infer::finish_face_pass(
      &state,
      sink.as_ref(),
      &settings,
      &hub.asset_folder,
      &hub.input_dirs,
      &elements,
      provider_info,
      changed,
    );
  });
  Ok(())
}

/// Recompute person attributes (face-attributes-request): re-extract
/// the sample frames for the elements given, aggregate, store, and
/// return the payload.
fn face_attributes_request(
  window: &Window,
  state: &Arc<VhaState>,
  args: &[Value],
) -> Result<(), String> {
  let Some(hub) = state.current_hub()? else {
    return face_get_index(window, state);
  };
  let settings = state.face_settings()?;
  let elements = elements_arg(args, 0);
  let app = window.app_handle().clone();
  let window = window.clone();
  let lock = state.face_work_lock();
  std::thread::spawn(move || {
    let _sleep_guard = crate::sleep::SleepGuard::acquire();
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let state = app.state::<Arc<VhaState>>();
    let mut store = face::hub_store(&hub.asset_folder, &settings);
    let registry = crate::face_infer::registry_for(&hub.input_dirs, &elements);
    if let Some(info) = crate::face_infer::attributes_pass(&settings, &mut store, &registry) {
      let _ = state.set_face_provider_info(info);
    }
    let _ = emit_to_angular(&window, "face-index-returning", vec![store.payload()]);
  });
  Ok(())
}

fn face_rename_person(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let person_id = string_arg(args, 0);
  let name = string_arg(args, 1).trim().to_string();
  run_face_edit(window, state, move |store| {
    let _ = store.rename_person(&person_id, &name);
  })
}

fn face_set_person_hidden(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let person_id = string_arg(args, 0);
  let hidden = args.get(1).and_then(Value::as_bool).unwrap_or(false);
  run_face_edit(window, state, move |store| {
    let _ = store.set_person_hidden(&person_id, hidden);
  })
}

fn face_merge_persons(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let ids = string_vec_arg(args, 0);
  run_face_edit(window, state, move |store| {
    let _ = store.merge_persons(ids);
  })
}

fn face_split_person(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let person_id = string_arg(args, 0);
  let group_keys = string_vec_arg(args, 1);
  run_face_edit(window, state, move |store| {
    let _ = store.split_person(&person_id, group_keys);
  })
}

fn face_move_groups(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let group_keys = string_vec_arg(args, 0);
  let target = args
    .get(1)
    .and_then(Value::as_str)
    .map(str::to_string);
  run_face_edit(window, state, move |store| {
    let _ = store.move_groups(group_keys, target);
  })
}

fn face_set_person_representative(
  window: &Window,
  state: &Arc<VhaState>,
  args: &[Value],
) -> Result<(), String> {
  let person_id = string_arg(args, 0);
  let face_id = string_arg(args, 1);
  run_face_edit(window, state, move |store| {
    let _ = store.set_person_representative(&person_id, &face_id);
  })
}

/// Split a user/player argument string on whitespace, honoring
/// single/double quotes (the frontend builds e.g. `--start-time=42`
/// plus free-form user args). No shell is involved anywhere.
fn split_player_args(args: &str) -> Vec<String> {
  let mut out: Vec<String> = Vec::new();
  let mut current = String::new();
  let mut quote: Option<char> = None;
  let mut escaped = false;
  for character in args.chars() {
    if escaped {
      current.push(character);
      escaped = false;
    } else if character == '\\' && quote == Some('"') {
      escaped = true;
    } else if let Some(active) = quote {
      if character == active {
        quote = None;
      } else {
        current.push(character);
      }
    } else if character == '"' || character == '\'' {
      quote = Some(character);
    } else if character.is_whitespace() {
      if !current.is_empty() {
        out.push(std::mem::take(&mut current));
      }
    } else {
      current.push(character);
    }
  }
  if !current.is_empty() {
    out.push(current);
  }
  out
}

/// Rename a media file on disk (try-to-rename-this-file in
/// main-ipc.ts). Always replies `rename-file-response` with
/// [index, success, renameTo, oldFileName, errMsg?]; the frontend
/// re-enables its rename dialog only on that reply.
fn rename_media_file(window: &Window, args: &[Value]) -> Result<(), String> {
  let source_folder = path_arg(args, 0)?;
  let rel_path = string_arg(args, 1);
  let file = string_arg(args, 2);
  let rename_to = string_arg(args, 3);
  let index = args.get(4).cloned().unwrap_or(Value::Null);

  let reply = |window: &Window, success: bool, err_msg: Option<&str>| {
    let _ = emit_to_angular(
      window,
      "rename-file-response",
      vec![
        index.clone(),
        Value::Bool(success),
        Value::String(rename_to.clone()),
        Value::String(file.clone()),
        err_msg.map(|msg| Value::String(msg.to_string())).unwrap_or(Value::Null),
      ],
    );
  };

  // The new name must be a plain file name, never a path.
  let plain_name = Path::new(&rename_to)
    .file_name()
    .map(|name| name.to_string_lossy().into_owned());
  if plain_name.as_deref() != Some(rename_to.as_str()) || rename_to.is_empty() {
    reply(window, false, Some("RIGHTCLICK.errorSomeError"));
    return Ok(());
  }

  let original = hub::video_path(&source_folder, &rel_path, &file);
  let renamed = hub::video_path(&source_folder, &rel_path, &rename_to);
  if renamed.exists() {
    reply(window, false, Some("RIGHTCLICK.errorFileNameExists"));
    return Ok(());
  }
  match fs::rename(&original, &renamed) {
    Ok(()) => reply(window, true, None),
    Err(error) => {
      let err_msg = if error.kind() == std::io::ErrorKind::NotFound {
        "RIGHTCLICK.errorFileNotFound"
      } else {
        "RIGHTCLICK.errorSomeError"
      };
      eprintln!("rename failed for {}: {error}", original.display());
      reply(window, false, Some(err_msg));
    }
  }
  Ok(())
}

/// Delete a media file (delete-video-file in main-ipc.ts): to the
/// trash/recycle bin normally, permanent unlink when `dangerous`.
/// Emits `file-deleted` with the element on success.
fn delete_media_file(window: &Window, args: &[Value]) -> Result<(), String> {
  let base_path = path_arg(args, 0)?;
  let item = required_arg(args, 1)?.clone();
  let dangerous = args.get(2).and_then(Value::as_bool).unwrap_or(false);
  let partial_path = item.get("partialPath").and_then(Value::as_str).unwrap_or_default();
  let file_name = item.get("fileName").and_then(Value::as_str).unwrap_or_default();
  let target = hub::video_path(&base_path, partial_path, file_name);

  let deleted = if dangerous {
    fs::remove_file(&target)
  } else {
    trash::delete(&target).map_err(|error| std::io::Error::other(error.to_string()))
  };
  match deleted {
    Ok(()) => {
      if !target.exists() {
        let _ = emit_to_angular(window, "file-deleted", vec![item]);
      }
    }
    Err(error) => eprintln!("delete failed for {}: {error}", target.display()),
  }
  Ok(())
}

/// Play a file in the user-configured preferred player at a timestamp
/// (open-media-file-at-timestamp in main-ipc.ts). The player is a
/// local path from the user's own settings; it is spawned directly
/// (argv array, no shell) like the media pipeline spawns ffmpeg.
fn open_media_at_timestamp(window: &Window, args: &[Value]) -> Result<(), String> {
  let executable = path_arg(args, 0)?;
  let full_path = path_arg(args, 1)?;
  let player_args = string_arg(args, 2);
  if !full_path.exists() {
    let _ = emit_to_angular(window, "file-not-found", Vec::new());
    return Ok(());
  }
  let mut command = Command::new(&executable);
  command.arg(&full_path).args(split_player_args(&player_args));
  match command.spawn() {
    Ok(mut child) => {
      // Detached: reaping here would block the IPC thread on playback.
      std::thread::spawn(move || {
        let _ = child.wait();
      });
    }
    Err(error) => {
      eprintln!("cannot start preferred player {}: {error}", executable.display());
      let _ = emit_to_angular(window, "file-not-found", Vec::new());
    }
  }
  Ok(())
}

/// Replace a video's thumbnail with a user-dropped image
/// (replace-thumbnail in main-ipc.ts): letterboxed to the hub's
/// screenshot size via ffmpeg, then `thumbnail-replaced` is emitted.
fn replace_thumbnail(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let incoming = path_arg(args, 0)?;
  let Some(item) = args.get(1) else {
    return Ok(());
  };
  let hash = item.get("hash").and_then(Value::as_str).unwrap_or_default().to_string();
  if crate::face_infer::validate_hash(&hash).is_err() {
    return Ok(());
  }
  let Some(hub) = state.current_hub()? else {
    return Ok(());
  };
  let height = hub
    .screenshot_settings
    .get("height")
    .and_then(Value::as_i64)
    .unwrap_or(288)
    .max(16);
  let width = (height * 16) / 9;
  let target = hub.asset_folder.join("thumbnails").join(format!("{hash}.jpg"));
  let ffmpeg = media::ffmpeg_executable();
  let window = window.clone();
  std::thread::spawn(move || {
    let filter = format!(
      "scale=w={width}:h={height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2"
    );
    let result = Command::new(&ffmpeg)
      .args(["-y", "-i"])
      .arg(&incoming)
      .args(["-vf", &filter])
      .arg(&target)
      .stdin(std::process::Stdio::null())
      .stdout(std::process::Stdio::null())
      .stderr(std::process::Stdio::null())
      .status();
    match result {
      Ok(status) if status.success() => {
        let _ = emit_to_angular(&window, "thumbnail-replaced", Vec::new());
      }
      Ok(status) => eprintln!("thumbnail replacement ffmpeg exited with {status}"),
      Err(error) => eprintln!("thumbnail replacement failed: {error}"),
    }
  });
  Ok(())
}

/// Open a file with the OS default application (playlist hand-off).
fn open_with_default_app(path: &Path) -> Result<(), String> {
  #[cfg(target_os = "windows")]
  let mut command = {
    let mut cmd = Command::new("cmd");
    cmd.args(["/c", "start", ""]).arg(path);
    cmd
  };
  #[cfg(target_os = "macos")]
  let mut command = Command::new("open").arg(path);
  #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
  let mut command = Command::new("xdg-open").arg(path);
  command
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .spawn()
    .map(|_| ())
    .map_err(|error| format!("Cannot open {}: {error}", path.display()))
}

/// Create and play a .pls playlist (please-create-playlist in
/// main-ipc.ts): folders filtered out, written next to the settings
/// file, then opened with the preferred player or the OS default.
fn create_playlist(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let Some(playlist) = args.get(0).and_then(Value::as_array) else {
    return Ok(());
  };
  let sources = args.get(1).cloned().unwrap_or(Value::Null);
  let exec_path = string_arg(args, 2);

  let mut lines: Vec<String> = Vec::new();
  let mut entries: Vec<(String, String)> = Vec::new();
  for element in playlist {
    if element.get("cleanName").and_then(Value::as_str) == Some("*FOLDER*") {
      continue;
    }
    let source_index = element.get("inputSource").and_then(|value| match value {
      Value::Number(number) => number.as_u64().map(|n| n.to_string()),
      Value::String(text) => Some(text.clone()),
      _ => None,
    });
    let Some(source_index) = source_index else { continue };
    let Some(base) = sources
      .get(&source_index)
      .and_then(|source| source.get("path"))
      .and_then(Value::as_str)
    else {
      continue;
    };
    let full = hub::video_path(
      Path::new(base),
      element.get("partialPath").and_then(Value::as_str).unwrap_or_default(),
      element.get("fileName").and_then(Value::as_str).unwrap_or_default(),
    );
    entries.push((
      full.to_string_lossy().into_owned(),
      element.get("cleanName").and_then(Value::as_str).unwrap_or_default().to_string(),
    ));
  }
  if entries.is_empty() {
    return Ok(());
  }
  lines.push("[playlist]".to_string());
  lines.push(format!("NumberOfEntries={}", entries.len()));
  for (i, (full, title)) in entries.iter().enumerate() {
    lines.push(format!("File{}={full}", i + 1));
    lines.push(format!("Title{}={title}", i + 1));
  }
  lines.push(String::new());

  let save_path = state
    .settings_file()
    .parent()
    .map(|dir| dir.join("temp.pls"))
    .unwrap_or_else(|| PathBuf::from("temp.pls"));
  fs::write(&save_path, lines.join("\n"))
    .map_err(|error| format!("Cannot write {}: {error}", save_path.display()))?;

  if !exec_path.is_empty() {
    let player = PathBuf::from(&exec_path);
    std::thread::spawn(move || {
      if let Ok(mut child) = Command::new(&player).arg(&save_path).spawn() {
        let _ = child.wait();
      }
    });
  } else {
    open_with_default_app(&save_path)?;
  }
  let _ = window;
  Ok(())
}

/// Delete generated media for videos no longer in the hub
/// (clean-old-thumbnails in main-ipc.ts). Only the generated-media
/// folders are swept, and only files named `<hash>.jpg|.mp4` whose
/// hash is absent from the live element list. Emits
/// `number-of-screenshots-deleted` with the count afterwards.
fn clean_old_thumbnails(window: &Window, state: &Arc<VhaState>, args: &[Value]) -> Result<(), String> {
  let Some(hub) = state.current_hub()? else {
    let _ = emit_to_angular(window, "number-of-screenshots-deleted", vec![Value::from(0)]);
    return Ok(());
  };
  let mut live: std::collections::HashSet<String> = std::collections::HashSet::new();
  if let Some(elements) = args.get(0).and_then(Value::as_array) {
    for element in elements {
      if element.get("deleted").and_then(Value::as_bool) == Some(true) {
        continue;
      }
      if let Some(hash) = element.get("hash").and_then(Value::as_str) {
        live.insert(hash.to_string());
      }
    }
  }
  let window = window.clone();
  let asset_folder = hub.asset_folder.clone();
  std::thread::spawn(move || {
    let mut deleted: u64 = 0;
    for subdir in ["thumbnails", "filmstrips", "clips", "previews"] {
      let dir = asset_folder.join(subdir);
      let Ok(entries) = fs::read_dir(&dir) else { continue };
      for entry in entries.flatten() {
        let path = entry.path();
        let Some(stem) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
          continue;
        };
        let is_media = path
          .extension()
          .map(|ext| ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("mp4"))
          .unwrap_or(false);
        if is_media && !live.contains(&stem) && fs::remove_file(&path).is_ok() {
          deleted += 1;
        }
      }
    }
    let _ = emit_to_angular(
      &window,
      "number-of-screenshots-deleted",
      vec![Value::from(deleted)],
    );
  });
  Ok(())
}

fn unsupported_channel(window: &Window, state: &Arc<VhaState>, channel: &str) -> Result<(), String> {
  let error = format!("IPC channel '{channel}' has not been ported to the Tauri backend yet");
  show_error(
    window,
    state,
    "This feature has not been ported to the Tauri backend yet.",
    channel,
  )?;
  Err(error)
}

/// Compatibility endpoint used by `window.myElectron.sendToMain` in Angular.
/// Unknown channels fail explicitly instead of silently pretending to succeed.
#[tauri::command]
pub fn ipc_send(
  window: Window,
  state: State<'_, Arc<VhaState>>,
  channel: String,
  args: Vec<Value>,
) -> Result<(), String> {
  match channel.as_str() {
    "minimize-window" => window.minimize().map_err(|error| error.to_string()),
    "maximize-window" => window.maximize().map_err(|error| error.to_string()),
    "un-maximize-window" => window.unmaximize().map_err(|error| error.to_string()),
    "close-window" => close_with_save(&window, &state, &args),
    "just-started" => just_started(&window, &state),
    "load-this-vha-file" => load_this_vha_file(&window, &state, &args),
    "open-file" => open_hub_with_feedback(&window, &state, path_arg(&args, 0)?),
    "start-the-import" => with_error_dialog(
      &window,
      &state,
      "Could not create and import the new hub",
      start_import(&window, &state, &args),
    ),
    "start-watching-folder" => with_error_dialog(
      &window,
      &state,
      "Could not scan the selected source folder",
      start_watching_folder(&window, &state, &args),
    ),
    "stop-watching-folder" => {
      let source_index = source_index_arg(&args, 0)?;
      state.stop_watching(source_index);
      state.set_source_watch(source_index, false)
    }
    "update-source-folder" => state.update_source_folder(
      source_index_arg(&args, 0)?,
      path_arg(&args, 1)?,
      args.get(2).and_then(Value::as_bool).unwrap_or(false),
    ),
    "add-missing-thumbnails" => with_error_dialog(
      &window,
      &state,
      "Could not generate the missing thumbnails",
      add_missing_thumbnails(&window, &state, &args),
    ),
    "cancel-current-import" => {
      state.cancel_background_work();
      finish_import(&window);
      Ok(())
    }
    "system-messages-updated" => {
      state.set_system_messages(required_arg(&args, 0)?.clone())
    }
    "update-additional-extensions" => {
      let extensions = required_arg(&args, 0)?
        .as_str()
        .ok_or_else(|| "Additional extensions must be a string".to_string())?
        .split(',')
        .map(|item| item.trim().to_string())
        .collect();
      state.set_additional_extensions(extensions)
    }
    // Face recognition (docs/TAURI_FACE_PORT_DESIGN.md): Phases A-C —
    // model status / index, clustering and person edits, scanning and
    // attributes.
    "face-get-model-status" => face_model_status(&window, &state),
    "face-get-index" => face_get_index(&window, &state),
    "face-get-person-faces" => face_get_person_faces(&window, &state, &args),
    "face-set-face-excluded" => face_set_face_excluded(&window, &state, &args),
    "face-settings-updated" => face_settings_updated(&window, &state, &args),
    "face-download-models" => face_download_models(&window, &state, &args),
    "face-download-cancel" => face_download_cancel(&state),
    "photo-settings-updated" => photo_settings_updated(&window, &state, &args),
    "face-recluster" => face_recluster(&window, &state, &args),
    "face-scan-request" => face_scan_request(&window, &state, &args),
    "face-attributes-request" => face_attributes_request(&window, &state, &args),
    "face-rename-person" => face_rename_person(&window, &state, &args),
    "face-set-person-hidden" => face_set_person_hidden(&window, &state, &args),
    "face-merge-persons" => face_merge_persons(&window, &state, &args),
    "face-split-person" => face_split_person(&window, &state, &args),
    "face-move-groups" => face_move_groups(&window, &state, &args),
    "face-set-person-representative" => {
      face_set_person_representative(&window, &state, &args)
    }
    // Media operations ported from main-ipc.ts (Electron).
    "try-to-rename-this-file" => rename_media_file(&window, &args),
    "delete-video-file" => delete_media_file(&window, &args),
    "open-media-file-at-timestamp" => open_media_at_timestamp(&window, &args),
    "replace-thumbnail" => replace_thumbnail(&window, &state, &args),
    "please-create-playlist" => create_playlist(&window, &state, &args),
    "clean-old-thumbnails" => clean_old_thumbnails(&window, &state, &args),
    // Dragging a file out to another app uses Electron's native
    // startDrag, which has no Tauri/WebView equivalent; accept the
    // event silently instead of modal-erroring on every dragstart.
    "drag-video-out-of-electron" => Ok(()),
    // Electron cleared the OS jump list (app.clearRecentDocuments);
    // there is no Tauri equivalent. Accept silently.
    "clear-recent-documents" => Ok(()),
    // Touch Bar integration is macOS/Electron-specific. Settings restoration
    // sends these messages even on platforms where there is nothing to update.
    "app-to-touchBar" => Ok(()),
    // No Tauri remote server exists yet, so stopping it is already a no-op.
    // Angular emits this every time a hub is opened.
    "stop-server" => Ok(()),
    _ => unsupported_channel(&window, &state, &channel),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn wizard_settings_match_the_existing_final_object_contract() {
    let fixed = screenshot_settings_from_wizard(&json!({
      "clipHeight": 216,
      "clipSnippetLength": 2,
      "clipSnippets": 8,
      "extractClips": false,
      "isFixedNumberOfScreenshots": true,
      "screenshotSizeForImport": 288,
      "ssConstant": 12,
      "ssVariable": 5
    }));
    assert_eq!(fixed["fixed"], Value::Bool(true));
    assert_eq!(fixed["n"], Value::from(12));
    assert_eq!(fixed["clipSnippets"], Value::from(0));
    assert_eq!(fixed["clipHeight"], Value::from(216));

    let variable = screenshot_settings_from_wizard(&json!({
      "clipSnippets": 8,
      "extractClips": true,
      "isFixedNumberOfScreenshots": false,
      "ssConstant": 12,
      "ssVariable": 5
    }));
    assert_eq!(variable["fixed"], Value::Bool(false));
    assert_eq!(variable["n"], Value::from(5));
    assert_eq!(variable["clipSnippets"], Value::from(8));
  }
}
