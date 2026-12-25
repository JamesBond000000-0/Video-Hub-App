//! IPC handler cores, extracted from the (now-deleted) Tauri shell's
//! `ipc.rs` (archive ref `archive-pre-evacuation-2026-12-25`): the hub lifecycle (open a hub, create a
//! hub via the import wizard, save the current hub before loading
//! another, and the save half of closing the window) plus the
//! remaining orchestration channels — folder watching, media file
//! operations (rename/delete/thumbnails/playlist), face recognition
//! queries, edits and background passes, and settings updates.
//!
//! Signature note: the plan sketched `(&VhaState, &dyn EventSink,
//! &dyn AssetAccess, args: Vec<Value>)`, but the watcher callback
//! (below) and the `JobCtx` handed to `media::spawn_scan` must own
//! clones of the state and the sink. Handlers therefore take
//! `&Arc<VhaState>` and `&Arc<dyn EventSink>` here; the `&dyn
//! AssetAccess` is never cloned into a callback, so it stays a plain
//! reference. Shells pass `state.inner().clone()` (Tauri `State`) and
//! an `Arc` of their sink adapter.
//!
//! Window dependencies are routed through the traits: emits go to
//! `EventSink`, asset-scope grants to `AssetAccess`, and the one
//! remaining window operation (closing on `close_with_save` success)
//! stays with the shell caller, which may close its window only when
//! this module returns `Ok`. Because `EventSink::emit` returns `()`,
//! emit failures here are best-effort (the Tauri adapter historically
//! swallowed them too via `let _ =` in the media pipeline); error
//! dialogs go through the sink with the same `show-msg-dialog`
//! payload shape the shell used.

use std::{
  fs,
  path::{Path, PathBuf},
  sync::Arc,
};

use serde_json::{Value, json};

use crate::{
  AssetAccess, EventSink, JobCtx, Opener, hub, media, settings,
  state::{CurrentHub, VhaState},
  tools,
};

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

/// `show-msg-dialog` with the same localized title shape as the shell
/// helper: [localized "error" title, content, details].
fn show_error(
  state: &VhaState,
  sink: &Arc<dyn EventSink>,
  content: &str,
  details: &str,
) {
  sink.emit(
    "show-msg-dialog",
    vec![
      Value::String(state.system_message("error", "Error")),
      Value::String(content.to_string()),
      Value::String(details.to_string()),
    ],
  );
}

fn finish_import(sink: &Arc<dyn EventSink>) {
  sink.emit(
    "import-progress-update",
    vec![Value::from(1), Value::from(1), Value::String("done".to_string())],
  );
}

/// Emit the error dialog for `result` when it is `Err` (best-effort
/// through the sink), then return the result unchanged. This is the
/// core counterpart of the shell's `with_error_dialog` dispatch
/// wrapper; emit failures cannot propagate here because
/// `EventSink::emit` returns `()` (accepted Task 5/8 class).
fn with_error_dialog(
  state: &VhaState,
  sink: &Arc<dyn EventSink>,
  content: &str,
  result: Result<(), String>,
) -> Result<(), String> {
  match result {
    Ok(()) => Ok(()),
    Err(error) => {
      show_error(state, sink, content, &error);
      Err(error)
    }
  }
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

fn elements_arg(args: &[Value], index: usize) -> Vec<Value> {
  args
    .get(index)
    .and_then(Value::as_array)
    .cloned()
    .unwrap_or_default()
}

/// First `.vha2` path among launch arguments (file association / argv).
pub fn launch_file_from_args(args: &[String]) -> Option<PathBuf> {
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
/// second launch, macOS Opened event): deliver it through the Angular
/// save-and-load flow when the frontend is listening; otherwise stash
/// it for the startup pull. The Tauri shell wrapper retains the
/// main-window existence check (its AppHandle/window wiring), which
/// this core delivery cannot know.
pub fn handle_external_hub_path(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  path: PathBuf,
) {
  if state.frontend_ready() {
    sink.emit(
      "open-hub-file-from-os",
      vec![Value::String(path.to_string_lossy().to_string())],
    );
  } else {
    state.set_launch_file(path);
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

fn current_hub_from_settings(settings: &Value) -> Option<PathBuf> {
  settings
    .pointer("/appState/currentVhaFile")
    .and_then(Value::as_str)
    .filter(|path| !path.is_empty())
    .map(PathBuf::from)
}

/// Bridge from a folder-watch change to the media pipeline: the
/// debouncer in `crate::state` only reports the changed source index,
/// so the hub check, the generation bump and the scan dispatch live
/// here, building the `JobCtx` the media pipeline runs under. This is
/// the same closure the Tauri shell built before the move.
fn watch_change_callback(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
) -> Arc<dyn Fn(u64) + Send + Sync> {
  let ctx = JobCtx {
    state: state.clone(),
    sink: sink.clone(),
    infra: state.infra(),
  };
  let state = state.clone();
  Arc::new(move |source_index| {
    if state.current_vha_file().ok().flatten().is_some() {
      let generation = state.begin_background_work();
      media::spawn_scan(ctx.clone(), generation, Some(vec![source_index]));
    }
  })
}

fn open_hub(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  assets: &dyn AssetAccess,
  path: PathBuf,
) -> Result<(), String> {
  let loaded = hub::load(&path)?;

  // Only expose this hub's generated media directory, not the whole filesystem
  // or even unrelated siblings in the output directory.
  assets.allow_directory(&loaded.asset_folder)?;

  state.stop_all_watching();
  let generation = state.begin_background_work();
  finish_import(sink);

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

  sink.emit(
    "final-object-returning",
    vec![
      final_object,
      Value::String(path_string),
      Value::String(output_folder),
    ],
  );

  for (source_index, source_path) in connected_sources {
    sink.emit(
      "directory-now-connected",
      vec![Value::from(source_index), Value::String(source_path)],
    );
  }

  // watch=true sources get their initial scan above and continuous native
  // watching from here on (debounced rescans, stoppable per source).
  if !scan_sources.is_empty() {
    media::spawn_scan(
      JobCtx {
        state: state.clone(),
        sink: sink.clone(),
        infra: state.infra(),
      },
      generation,
      Some(scan_sources),
    );
  }
  for (source_index, source_path) in &watch_sources {
    if let Err(error) = state.start_watching(watch_change_callback(state, sink), *source_index, source_path.as_path()) {
      eprintln!("Could not watch source {source_index} ({}): {error}", source_path.display());
    }
  }

  Ok(())
}

fn open_hub_with_feedback_path(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  assets: &dyn AssetAccess,
  path: PathBuf,
) -> Result<(), String> {
  match open_hub(state, sink, assets, path) {
    Ok(()) => Ok(()),
    Err(error) => {
      let content = state.system_message("noSuchFileFound", "Could not open the hub file");
      show_error(state, sink, &content, &error);
      sink.emit("please-open-wizard", Vec::new());
      Err(error)
    }
  }
}

/// `open-file`: open the hub at args[0], with the error dialog and
/// wizard fallback the shell emitted on failure.
pub fn open_hub_with_feedback(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  assets: &dyn AssetAccess,
  args: Vec<Value>,
) -> Result<(), String> {
  let path = path_arg(&args, 0)?;
  open_hub_with_feedback_path(state, sink, assets, path)
}

/// The save half of `close-window`: cancel background work, finish the
/// import progress signal, save settings (args[0]), then save the hub
/// (args[1], when present and non-null) to the current hub path (or
/// the settings-recorded one). On save failure the error dialog is
/// emitted through the sink and `Err` is returned — the caller must
/// keep its window open and must not emit the dialog again. On
/// success `allow_quit` has been set and `Ok` returned, meaning the
/// shell may close its window.
pub fn close_with_save(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  _assets: &dyn AssetAccess,
  args: Vec<Value>,
) -> Result<(), String> {
  state.cancel_background_work();
  finish_import(sink);
  let saved_settings = required_arg(&args, 0)?;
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
      state,
      sink,
      "Changes could not be saved. The app will stay open.",
      &error,
    );
    return Err(error);
  }

  state.allow_quit();
  Ok(())
}

/// `load-this-vha-file`: save the current hub first (when args[1] is a
/// non-null final object), refusing to open the new hub when that
/// save fails, then open args[0] with feedback.
pub fn load_this_vha_file(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  assets: &dyn AssetAccess,
  args: Vec<Value>,
) -> Result<(), String> {
  state.cancel_background_work();
  finish_import(sink);
  let path = path_arg(&args, 0)?;

  if let Some(final_object) = args.get(1).filter(|value| !value.is_null()) {
    let save_result = (|| {
      let current_path = state
        .current_vha_file()?
        .ok_or_else(|| "Cannot determine which hub to save before opening another".to_string())?;
      hub::save(&current_path, final_object)
    })();

    if let Err(error) = save_result {
      show_error(
        state,
        sink,
        "The current hub could not be saved. The other hub was not opened.",
        &error,
      );
      return Err(error);
    }
  }

  open_hub_with_feedback_path(state, sink, assets, path)
}

/// `start-the-import`: create a new hub from the wizard payload
/// (args[0]). Errors propagate to the caller, whose shell wrapper
/// emits the error dialog (as the pre-extraction dispatch did); the
/// hub-already-exists case is handled here with its own dialog and
/// returns `Ok`.
pub fn start_import(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  assets: &dyn AssetAccess,
  args: Vec<Value>,
) -> Result<(), String> {
  let wizard = required_arg(&args, 0)?;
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
      state,
      sink,
      &state.system_message("hubAlreadyExists", "A hub with this name already exists"),
      &state.system_message("pleaseChangeName", "Please choose a different hub name"),
    );
    sink.emit("please-fix-hub-name", Vec::new());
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

  assets.allow_directory(&asset_folder)?;

  state.stop_all_watching();
  let generation = state.begin_background_work();
  finish_import(sink);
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

  sink.emit(
    "final-object-returning",
    vec![
      final_object,
      Value::String(hub_path.to_string_lossy().to_string()),
      Value::String(output_folder.to_string_lossy().to_string()),
    ],
  );
  media::spawn_scan(
    JobCtx {
      state: state.clone(),
      sink: sink.clone(),
      infra: state.infra(),
    },
    generation,
    None,
  );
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
      if let Err(error) = state.start_watching(watch_change_callback(state, sink), *source_index, source_path.as_path()) {
        eprintln!("Could not watch source {source_index} ({}): {error}", source_path.display());
      }
    }
  }
  Ok(())
}

/// `start-watching-folder`: record the source folder, start native
/// watching when the watch toggle is on, and kick off a scan of the
/// source. Errors emit the scan error dialog (as the old shell
/// dispatch wrapper did) and propagate.
pub fn start_watching_folder(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  with_error_dialog(
    state,
    sink,
    "Could not scan the selected source folder",
    (|| {
      let source_index = source_index_arg(&args, 0)?;
      let source_path = path_arg(&args, 1)?;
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
        state.start_watching(watch_change_callback(state, sink), source_index, &source_path)?;
      }
      let generation = state.begin_background_work();
      media::spawn_scan(
        JobCtx {
          state: state.clone(),
          sink: sink.clone(),
          infra: state.infra(),
        },
        generation,
        Some(vec![source_index]),
      );
      Ok(())
    })(),
  )
}

/// `stop-watching-folder`: stop native watching for one source and
/// clear its watch flag.
pub fn stop_watching_folder(
  state: &Arc<VhaState>,
  args: Vec<Value>,
) -> Result<(), String> {
  let source_index = source_index_arg(&args, 0)?;
  state.stop_watching(source_index);
  state.set_source_watch(source_index, false)
}

/// `update-source-folder`: record a source folder path (and its watch
/// flag) without starting a scan.
pub fn update_source_folder(
  state: &Arc<VhaState>,
  args: Vec<Value>,
) -> Result<(), String> {
  state.update_source_folder(
    source_index_arg(&args, 0)?,
    path_arg(&args, 1)?,
    args.get(2).and_then(Value::as_bool).unwrap_or(false),
  )
}

/// `add-missing-thumbnails`: generate thumbnails for the given
/// elements (args[0]) in the background. Errors emit the thumbnail
/// error dialog (as the old shell dispatch wrapper did) and propagate.
pub fn add_missing_thumbnails(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  with_error_dialog(
    state,
    sink,
    "Could not generate the missing thumbnails",
    (|| {
      let images = required_arg(&args, 0)?
        .as_array()
        .cloned()
        .ok_or_else(|| "Missing-thumbnail input must be an array".to_string())?;
      let generation = state.begin_background_work();
      media::spawn_missing_thumbnails(
        JobCtx {
          state: state.clone(),
          sink: sink.clone(),
          infra: state.infra(),
        },
        generation,
        images,
      );
      Ok(())
    })(),
  )
}

/// `cancel-current-import`: cancel background work and finish the
/// import progress signal.
pub fn cancel_current_import(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
) -> Result<(), String> {
  state.cancel_background_work();
  finish_import(sink);
  Ok(())
}

/// `system-messages-updated`: store the frontend's localized system
/// message table (args[0]).
pub fn set_system_messages(
  state: &Arc<VhaState>,
  args: Vec<Value>,
) -> Result<(), String> {
  state.set_system_messages(required_arg(&args, 0)?.clone())
}

/// `update-additional-extensions`: store the comma-separated extra
/// media extensions string (args[0]).
pub fn update_additional_extensions(
  state: &Arc<VhaState>,
  args: Vec<Value>,
) -> Result<(), String> {
  let extensions = required_arg(&args, 0)?
    .as_str()
    .ok_or_else(|| "Additional extensions must be a string".to_string())?
    .split(',')
    .map(|item| item.trim().to_string())
    // An empty element would match every file without an extension.
    .filter(|item| !item.is_empty())
    .collect();
  state.set_additional_extensions(extensions)
}

/// `face-get-model-status`: report the face model packs' on-disk
/// status (with the remembered provider resolution).
pub fn face_model_status(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
) -> Result<(), String> {
  let settings = state.face_settings()?;
  let resolution = state.face_provider_info()?;
  sink.emit(
    "face-model-status-returning",
    vec![crate::face::model_status_with(
      &settings,
      &crate::face::face_models_root(),
      resolution.as_ref(),
    )],
  );
  Ok(())
}

/// `face-get-index`: reply with the hub's slim face index payload
/// (or the empty payload when no hub is open).
pub fn face_get_index(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
) -> Result<(), String> {
  let settings = state.face_settings()?;
  let payload = match state.current_hub()? {
    Some(hub) => crate::face::hub_index_payload(&hub.asset_folder, &settings),
    None => crate::face::empty_index_payload(),
  };
  sink.emit("face-index-returning", vec![payload]);
  Ok(())
}

/// All detected faces of one person (face-get-person-faces): backs
/// the "detected faces" viewer, which needs per-face records the slim
/// index payload no longer carries. Replies on
/// `face-person-faces-returning` with [personId, faces].
pub fn face_get_person_faces(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let person_id = string_arg(&args, 0);
  let faces = match state.current_hub()? {
    Some(hub) => {
      let settings = state.face_settings()?;
      let store = crate::face::hub_store(&hub.asset_folder, &settings);
      crate::face::collect_person_faces(store.index(), &person_id)
    }
    None => Vec::new(),
  };
  sink.emit(
    "face-person-faces-returning",
    vec![Value::String(person_id), Value::Array(faces)],
  );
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

/// Mark/restore a false detection (face-set-face-excluded): toggles
/// the face's exclusion, re-clusters, then refreshes both the index
/// payload and the detected-faces viewer list. Runs on a worker
/// thread under the face-work lock, like the other store writers
/// (re-clustering must not occupy the IPC thread).
pub fn face_set_face_excluded(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let face_id = string_arg(&args, 0);
  let excluded = args.get(1).and_then(Value::as_bool).unwrap_or(true);
  let Some(hub) = state.current_hub()? else {
    return Ok(());
  };
  let settings = state.face_settings()?;
  let lock = state.face_work_lock();
  let sink = sink.clone();
  std::thread::spawn(move || {
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut store = crate::face::hub_store(&hub.asset_folder, &settings);
    let person_id = find_face_person_id(store.index(), &face_id);
    match store.set_face_excluded(&face_id, excluded) {
      Ok(true) => {
        // Index first, person faces second: the index receipt clears
        // the frontend's person-faces cache, so the refreshed list
        // must land after it.
        sink.emit("face-index-returning", vec![store.payload()]);
        if let Some(person_id) = person_id {
          let faces = crate::face::collect_person_faces(store.index(), &person_id);
          sink.emit(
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

/// `face-settings-updated`: apply the settings patch (args[0]), then
/// reply with the refreshed model status.
pub fn face_settings_updated(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let patch = required_arg(&args, 0)?;
  state.update_face_settings(patch)?;
  face_model_status(state, sink)
}

/// `photo-settings-updated`: apply the photo settings patch (args[0]).
pub fn photo_settings_updated(
  state: &Arc<VhaState>,
  args: Vec<Value>,
) -> Result<(), String> {
  let patch = required_arg(&args, 0)?;
  state.update_photo_settings(patch)?;
  Ok(())
}

/// `face-download-models`: download a model pack (args[0]) on a
/// worker thread, emitting `face-download-progress`; a second request
/// while one is running is ignored. The status is refreshed either way.
pub fn face_download_models(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let pack = string_arg(&args, 0);
  if !crate::model_download::is_downloadable_pack(&pack) {
    return Err(format!("Unknown model pack: {pack}"));
  }
  let Some(cancel) = state.begin_model_download() else {
    return Ok(()); // a download is already running; its progress is showing
  };
  let sink = sink.clone();
  let state = state.clone();
  std::thread::spawn(move || {
    let result = crate::model_download::run_download(
      sink.as_ref(),
      &pack,
      &crate::face::face_models_root(),
      &cancel,
    );
    state.finish_model_download();
    if let Err(error) = result {
      let stage = if error == "cancelled" { "cancelled" } else { "error" };
      sink.emit(
        "face-download-progress",
        vec![json!({
          "pack": pack,
          "stage": stage,
          "received": 0,
          "total": 0,
          "message": if stage == "error" { error } else { String::new() },
        })],
      );
    }
    // Refresh the model status either way so the settings view
    // reflects whatever is on disk now.
    if let Ok(settings) = state.face_settings() {
      let resolution = state.face_provider_info().ok().flatten();
      sink.emit(
        "face-model-status-returning",
        vec![crate::face::model_status_with(
          &settings,
          &crate::face::face_models_root(),
          resolution.as_ref(),
        )],
      );
    }
  });
  Ok(())
}

/// `face-download-cancel`: ask the running model download to stop.
pub fn face_download_cancel(state: &Arc<VhaState>) -> Result<(), String> {
  state.cancel_model_download();
  Ok(())
}

/// Run a person edit serialized against every other face-store writer:
/// the edit itself runs on a worker thread holding the face-work lock
/// (queued behind any running scan pass), then the refreshed payload
/// is emitted exactly like the synchronous handlers did.
fn run_face_edit(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  edit: impl FnOnce(&mut crate::face::FaceStore) + Send + 'static,
) -> Result<(), String> {
  let Some(hub) = state.current_hub()? else {
    return Ok(());
  };
  let settings = state.face_settings()?;
  let lock = state.face_work_lock();
  let sink = sink.clone();
  std::thread::spawn(move || {
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut store = crate::face::hub_store(&hub.asset_folder, &settings);
    edit(&mut store);
    sink.emit("face-index-returning", vec![store.payload()]);
  });
  Ok(())
}

/// Mirror of the face-recluster handler in main-face.ts: recluster,
/// then recompute attributes (the elements argument feeds the video
/// path registry), then return the payload. Runs on a worker thread
/// under the face-work lock: the full re-cluster plus per-person frame
/// extraction must not occupy the IPC (main) thread.
pub fn face_recluster(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let Some(hub) = state.current_hub()? else {
    return face_get_index(state, sink);
  };
  let settings = state.face_settings()?;
  let elements = elements_arg(&args, 0);
  let lock = state.face_work_lock();
  let sink = sink.clone();
  let state = state.clone();
  std::thread::spawn(move || {
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut store = crate::face::hub_store(&hub.asset_folder, &settings);
    crate::face_infer::recluster_pass(&settings, &mut store);
    let registry = crate::face_infer::registry_for(&hub.input_dirs, &elements);
    if let Some(info) = crate::face_infer::attributes_pass(&settings, &mut store, &registry) {
      let _ = state.set_face_provider_info(info);
    }
    sink.emit("face-index-returning", vec![store.payload()]);
  });
  Ok(())
}

/// Manual scan from Settings (face-scan-request): scan every element
/// that has no face data yet in the background, then recluster,
/// recompute attributes, and broadcast face-index-updated — the same
/// sequence the Electron face queue drains into.
pub fn face_scan_request(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let Some(hub) = state.current_hub()? else {
    return Ok(());
  };
  let settings = state.face_settings()?;
  let elements = elements_arg(&args, 0);
  let sink = sink.clone();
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
pub fn face_attributes_request(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let Some(hub) = state.current_hub()? else {
    return face_get_index(state, sink);
  };
  let settings = state.face_settings()?;
  let elements = elements_arg(&args, 0);
  let sink = sink.clone();
  let state = state.clone();
  let lock = state.face_work_lock();
  std::thread::spawn(move || {
    let _sleep_guard = crate::sleep::SleepGuard::acquire();
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut store = crate::face::hub_store(&hub.asset_folder, &settings);
    let registry = crate::face_infer::registry_for(&hub.input_dirs, &elements);
    if let Some(info) = crate::face_infer::attributes_pass(&settings, &mut store, &registry) {
      let _ = state.set_face_provider_info(info);
    }
    sink.emit("face-index-returning", vec![store.payload()]);
  });
  Ok(())
}

/// `face-rename-person`: rename a person (args[0] id, args[1] name).
pub fn face_rename_person(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let person_id = string_arg(&args, 0);
  let name = string_arg(&args, 1).trim().to_string();
  run_face_edit(state, sink, move |store| {
    let _ = store.rename_person(&person_id, &name);
  })
}

/// `face-set-person-hidden`: hide/unhide a person (args[0] id, args[1] flag).
pub fn face_set_person_hidden(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let person_id = string_arg(&args, 0);
  let hidden = args.get(1).and_then(Value::as_bool).unwrap_or(false);
  run_face_edit(state, sink, move |store| {
    let _ = store.set_person_hidden(&person_id, hidden);
  })
}

/// `face-merge-persons`: merge the persons in args[0] into one.
pub fn face_merge_persons(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let ids = string_vec_arg(&args, 0);
  run_face_edit(state, sink, move |store| {
    let _ = store.merge_persons(ids);
  })
}

/// `face-split-person`: split a person (args[0]) into the groups
/// named by args[1].
pub fn face_split_person(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let person_id = string_arg(&args, 0);
  let group_keys = string_vec_arg(&args, 1);
  run_face_edit(state, sink, move |store| {
    let _ = store.split_person(&person_id, group_keys);
  })
}

/// `face-move-groups`: move the groups in args[0] to args[1]
/// (null/omitted target = ungroup).
pub fn face_move_groups(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let group_keys = string_vec_arg(&args, 0);
  let target = args
    .get(1)
    .and_then(Value::as_str)
    .map(str::to_string);
  run_face_edit(state, sink, move |store| {
    let _ = store.move_groups(group_keys, target);
  })
}

/// `face-set-person-representative`: set a person's representative
/// face (args[0] person id, args[1] face id).
pub fn face_set_person_representative(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let person_id = string_arg(&args, 0);
  let face_id = string_arg(&args, 1);
  run_face_edit(state, sink, move |store| {
    let _ = store.set_person_representative(&person_id, &face_id);
  })
}

/// `face-batch-learn`: batch mode "learn from cast". Pins a usable
/// representative on persons that have none, then reports how many
/// matching references are readable. Runs on a worker thread under the
/// face-work lock like the other store writers.
pub fn face_batch_learn(state: &Arc<VhaState>, sink: &Arc<dyn EventSink>) -> Result<(), String> {
  let Some(hub) = state.current_hub()? else {
    return Ok(());
  };
  let settings = state.face_settings()?;
  let lock = state.face_work_lock();
  let sink = sink.clone();
  std::thread::spawn(move || {
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut store = crate::face::hub_store(&hub.asset_folder, &settings);
    match store.learn_cast_references() {
      Ok((learned, repaired)) => {
        sink.emit("face-index-returning", vec![store.payload()]);
        sink.emit(
          "face-batch-result",
          vec![json!({ "mode": "learn", "learned": learned, "repaired": repaired })],
        );
      }
      Err(error) => {
        eprintln!("face batch learn failed: {error}");
        sink.emit(
          "face-batch-result",
          vec![json!({ "mode": "learn", "error": error })],
        );
      }
    }
  });
  Ok(())
}

/// `face-batch-assign`: batch mode "detect and add". Matches every
/// unassigned group against the persons' reference embeddings and moves
/// the groups whose best match clears the confidence threshold
/// (args[0], optional, clamped) to that person. One re-cluster at the end.
pub fn face_batch_assign(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let threshold = crate::face_batch::normalize_match_threshold(
    args
      .get(0)
      .and_then(Value::as_f64)
      .unwrap_or(crate::face_batch::DEFAULT_MATCH_THRESHOLD),
  );
  let Some(hub) = state.current_hub()? else {
    return Ok(());
  };
  let settings = state.face_settings()?;
  let lock = state.face_work_lock();
  let sink = sink.clone();
  std::thread::spawn(move || {
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut store = crate::face::hub_store(&hub.asset_folder, &settings);
    let planned = (|| -> Result<(usize, usize), String> {
      let indices = crate::face_batch::matching_embedding_indices(store.index());
      let embeddings = store.read_embeddings(&indices)?;
      let assignments =
        crate::face_batch::plan_assignments(store.index(), &embeddings, threshold);
      let persons = assignments
        .iter()
        .map(|assignment| assignment.person_id.clone())
        .collect::<std::collections::HashSet<_>>()
        .len();
      let pairs: Vec<(String, String)> = assignments
        .into_iter()
        .map(|assignment| (assignment.group_key, assignment.person_id))
        .collect();
      let applied = store.assign_groups(&pairs)?;
      Ok((applied, persons))
    })();
    match planned {
      Ok((assigned, persons)) => {
        sink.emit("face-index-returning", vec![store.payload()]);
        sink.emit(
          "face-batch-result",
          vec![json!({
            "mode": "assign",
            "assigned": assigned,
            "persons": persons,
            "threshold": threshold,
          })],
        );
      }
      Err(error) => {
        eprintln!("face batch assign failed: {error}");
        sink.emit(
          "face-batch-result",
          vec![json!({ "mode": "assign", "error": error })],
        );
      }
    }
  });
  Ok(())
}

/// `face-batch-delete-unfaced-thumbnails`: batch mode "delete thumbnails
/// without faces". Sweeps `<asset folder>/thumbnails/<hash>.jpg` for
/// videos whose scan found no faces. The faces data is never touched.
pub fn face_batch_delete_unfaced_thumbnails(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
) -> Result<(), String> {
  let Some(hub) = state.current_hub()? else {
    return Ok(());
  };
  let settings = state.face_settings()?;
  let lock = state.face_work_lock();
  let sink = sink.clone();
  std::thread::spawn(move || {
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let store = crate::face::hub_store(&hub.asset_folder, &settings);
    let sweep =
      crate::face_batch::delete_unfaced_thumbnails(&hub.asset_folder, store.index());
    sink.emit(
      "face-batch-result",
      vec![json!({
        "mode": "cleanup",
        "targets": sweep.targets,
        "deleted": sweep.deleted,
        "failed": sweep.failed,
      })],
    );
  });
  Ok(())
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
pub fn rename_media_file(
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let source_folder = path_arg(&args, 0)?;
  let rel_path = string_arg(&args, 1);
  let file = string_arg(&args, 2);
  let rename_to = string_arg(&args, 3);
  let index = args.get(4).cloned().unwrap_or(Value::Null);

  let reply = |success: bool, err_msg: Option<&str>| {
    sink.emit(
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
    reply(false, Some("RIGHTCLICK.errorSomeError"));
    return Ok(());
  }

  let original = hub::video_path(&source_folder, &rel_path, &file);
  let renamed = hub::video_path(&source_folder, &rel_path, &rename_to);
  if renamed.exists() {
    reply(false, Some("RIGHTCLICK.errorFileNameExists"));
    return Ok(());
  }
  match fs::rename(&original, &renamed) {
    Ok(()) => reply(true, None),
    Err(error) => {
      let err_msg = if error.kind() == std::io::ErrorKind::NotFound {
        "RIGHTCLICK.errorFileNotFound"
      } else {
        "RIGHTCLICK.errorSomeError"
      };
      eprintln!("rename failed for {}: {error}", original.display());
      reply(false, Some(err_msg));
    }
  }
  Ok(())
}

/// Delete a media file (delete-video-file in main-ipc.ts): to the
/// trash/recycle bin normally, permanent unlink when `dangerous`.
/// Emits `file-deleted` with the element on success.
pub fn delete_media_file(
  sink: &Arc<dyn EventSink>,
  opener: &Arc<dyn Opener>,
  args: Vec<Value>,
) -> Result<(), String> {
  let base_path = path_arg(&args, 0)?;
  let item = required_arg(&args, 1)?.clone();
  let dangerous = args.get(2).and_then(Value::as_bool).unwrap_or(false);
  let partial_path = item.get("partialPath").and_then(Value::as_str).unwrap_or_default();
  let file_name = item.get("fileName").and_then(Value::as_str).unwrap_or_default();
  let target = hub::video_path(&base_path, partial_path, file_name);

  // Dangerous unlink stays plain filesystem work in core; the trash
  // move is the shell's OS action (recycle bin integration).
  let deleted = if dangerous {
    fs::remove_file(&target).map_err(|error| error.to_string())
  } else {
    opener.delete_to_trash(&target)
  };
  match deleted {
    Ok(()) => {
      if !target.exists() {
        sink.emit("file-deleted", vec![item]);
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
pub fn open_media_at_timestamp(
  sink: &Arc<dyn EventSink>,
  opener: &Arc<dyn Opener>,
  args: Vec<Value>,
) -> Result<(), String> {
  let executable = path_arg(&args, 0)?;
  let full_path = path_arg(&args, 1)?;
  let player_args = string_arg(&args, 2);
  if !full_path.exists() {
    sink.emit("file-not-found", Vec::new());
    return Ok(());
  }
  // The player argv is built here (path first, then the split user
  // args); the spawn itself is the shell's OS action.
  let mut argv: Vec<std::ffi::OsString> = vec![full_path.into_os_string()];
  argv.extend(split_player_args(&player_args).into_iter().map(std::ffi::OsString::from));
  if let Err(error) = opener.launch_player(&executable, &argv) {
    eprintln!("cannot start preferred player {}: {error}", executable.display());
    sink.emit("file-not-found", Vec::new());
  }
  Ok(())
}

/// `open-media-file`: open a file with the OS default application
/// (the no-preferred-player branch of the frontend's openVideo).
/// args[0] is the full media path. A missing file emits
/// `file-not-found` like `open_media_at_timestamp` does.
pub fn open_media_file(
  sink: &Arc<dyn EventSink>,
  opener: &Arc<dyn Opener>,
  args: Vec<Value>,
) -> Result<(), String> {
  let full_path = path_arg(&args, 0)?;
  if !full_path.exists() {
    sink.emit("file-not-found", Vec::new());
    return Ok(());
  }
  if let Err(error) = opener.open_with_default_app(&full_path) {
    eprintln!("cannot open {} with default app: {error}", full_path.display());
    sink.emit("file-not-found", Vec::new());
  }
  Ok(())
}

/// `open-media-file` in the Tauri shell: [`open_media_file`] guarded by
/// the hub's media allowlist (known video/photo extensions plus the
/// user's additional ones). The OS opener must never receive arbitrary
/// files from a hub entry, such as a shortcut or script.
pub fn open_media_file_checked(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  opener: &Arc<dyn Opener>,
  args: Vec<Value>,
) -> Result<(), String> {
  let full_path = path_arg(&args, 0)?;
  if !crate::media::is_openable_media_path(state, &full_path) {
    eprintln!("Refusing to open non-media file: {}", full_path.display());
    sink.emit("file-not-found", Vec::new());
    return Ok(());
  }
  open_media_file(sink, opener, args)
}

/// Replace a video's thumbnail with a user-dropped image
/// (replace-thumbnail in main-ipc.ts): letterboxed to the hub's
/// screenshot size via ffmpeg, then `thumbnail-replaced` is emitted.
pub fn replace_thumbnail(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  let incoming = path_arg(&args, 0)?;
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
  let ffmpeg = tools::ffmpeg_path();
  let sink = sink.clone();
  std::thread::spawn(move || {
    // Write to a temp sibling first and rename over the final
    // thumbnail only on ffmpeg success, so a failed conversion
    // cannot clobber a good existing thumbnail.
    let Some(tmp_dir) = target.parent() else {
      eprintln!("thumbnail replacement failed: target has no parent directory");
      return;
    };
    if let Err(error) = fs::create_dir_all(tmp_dir) {
      eprintln!("thumbnail replacement failed: {error}");
      return;
    }
    let tmp_target = tmp_dir.join(format!(".{hash}-replace-{}.jpg", std::process::id()));
    let filter = format!(
      "scale=w={width}:h={height}:force_original_aspect_ratio=decrease,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2"
    );
    // Bounded run (was an unbounded `.status()`): a hung ffmpeg can no
    // longer wedge this thread forever. Failure wording below is the
    // shared runner's, which names the executable and the budget.
    // shortcut: thumbnail conversion is capped at 60s, when a huge dropped image exceeds it (or a user reports it).
    let result = tools::run_tool(
      &ffmpeg,
      vec![
        std::ffi::OsString::from("-y"),
        std::ffi::OsString::from("-i"),
        incoming.clone().into_os_string(),
        std::ffi::OsString::from("-vf"),
        filter.into(),
        tmp_target.clone().into_os_string(),
      ],
      std::time::Duration::from_secs(60),
      false,
      false,
      None,
    )
    .map(|output| output.status);
    // `run_tool` folds spawn/wait/timeout failures into `Err`; the
    // match arms below keep their original per-branch diagnostics.
    match result {
      Ok(status) if status.success() => match fs::rename(&tmp_target, &target) {
        Ok(()) => sink.emit("thumbnail-replaced", Vec::new()),
        Err(error) => {
          let _ = fs::remove_file(&tmp_target);
          eprintln!("thumbnail replacement rename failed: {error}");
        }
      },
      Ok(status) => {
        let _ = fs::remove_file(&tmp_target);
        eprintln!("thumbnail replacement ffmpeg exited with {status}");
      }
      Err(error) => {
        let _ = fs::remove_file(&tmp_target);
        eprintln!("thumbnail replacement failed: {error}");
      }
    }
  });
  Ok(())
}

/// The `.pls` hand-off error wording the old core helper produced;
/// kept here so `create_playlist`'s `?` surfaces the same message now
/// that the spawn itself lives in the shell's `Opener` impl.
fn cannot_open_error(path: &Path, error: &str) -> String {
  format!("Cannot open {}: {error}", path.display())
}

/// Create and play a .pls playlist (please-create-playlist in
/// main-ipc.ts): folders filtered out, written next to the settings
/// file, then opened with the preferred player or the OS default.
pub fn create_playlist(
  state: &Arc<VhaState>,
  opener: &Arc<dyn Opener>,
  args: Vec<Value>,
) -> Result<(), String> {
  let Some(playlist) = args.get(0).and_then(Value::as_array) else {
    return Ok(());
  };
  let sources = args.get(1).cloned().unwrap_or(Value::Null);
  let exec_path = string_arg(&args, 2);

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
    // Fire-and-forget hand-off (spawn failure was silently ignored
    // before): the shell's launch detaches and reaps in the
    // background; a failed spawn is logged nowhere here, as before.
    let player = PathBuf::from(&exec_path);
    let argv = vec![save_path.clone().into_os_string()];
    let _ = opener.launch_player(&player, &argv);
  } else {
    opener
      .open_with_default_app(&save_path)
      .map_err(|error| cannot_open_error(&save_path, &error))?;
  }
  Ok(())
}

/// Delete generated media for videos no longer in the hub
/// (clean-old-thumbnails in main-ipc.ts). Only the generated-media
/// folders are swept, and only files named `<hash>.jpg|.mp4` whose
/// hash is absent from the live element list. Emits
/// `number-of-screenshots-deleted` with the count afterwards.
pub fn clean_old_thumbnails(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  args: Vec<Value>,
) -> Result<(), String> {
  // Without the live element list every generated file would look
  // unreferenced and the sweep would delete all of them: refuse to run.
  let Some(elements) = args.get(0).and_then(Value::as_array) else {
    return Ok(());
  };
  let Some(hub) = state.current_hub()? else {
    sink.emit("number-of-screenshots-deleted", vec![Value::from(0)]);
    return Ok(());
  };
  let mut live: std::collections::HashSet<String> = std::collections::HashSet::new();
  for element in elements {
    if element.get("deleted").and_then(Value::as_bool) == Some(true) {
      continue;
    }
    if let Some(hash) = element.get("hash").and_then(Value::as_str) {
      live.insert(hash.to_string());
    }
  }
  let sink = sink.clone();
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
    sink.emit(
      "number-of-screenshots-deleted",
      vec![Value::from(deleted)],
    );
  });
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::{path::Path, sync::Mutex};

  #[derive(Default)]
  struct RecordingSink {
    events: Mutex<Vec<(String, Vec<Value>)>>,
  }

  impl EventSink for RecordingSink {
    fn emit(&self, channel: &str, args: Vec<Value>) {
      self.events.lock().unwrap().push((channel.to_string(), args));
    }
  }

  #[derive(Default)]
  struct RecordingAssets {
    allowed: Mutex<Vec<PathBuf>>,
  }

  impl AssetAccess for RecordingAssets {
    fn allow_directory(&self, dir: &Path) -> Result<(), String> {
      self.allowed.lock().unwrap().push(dir.to_path_buf());
      Ok(())
    }
  }

  /// Recording `Opener` fake: pins the *intent* the handlers pass to
  /// the shell (default-app path, player argv, trash target) without
  /// spawning anything. `fail` makes every call return that error so
  /// the handler's error→event mapping can be pinned too.
  #[derive(Default)]
  struct RecordingOpener {
    opened: Mutex<Vec<PathBuf>>,
    launched: Mutex<Vec<(PathBuf, Vec<std::ffi::OsString>)>>,
    trashed: Mutex<Vec<PathBuf>>,
    fail: Option<String>,
  }

  impl RecordingOpener {
    fn failing(error: &str) -> Self {
      Self {
        fail: Some(error.to_string()),
        ..Self::default()
      }
    }
    fn fail_as_err(&self) -> Result<(), String> {
      match &self.fail {
        Some(error) => Err(error.clone()),
        None => Ok(()),
      }
    }
  }

  impl Opener for RecordingOpener {
    fn open_with_default_app(&self, path: &Path) -> Result<(), String> {
      self.opened.lock().unwrap().push(path.to_path_buf());
      self.fail_as_err()
    }
    fn launch_player(
      &self,
      executable: &Path,
      args: &[std::ffi::OsString],
    ) -> Result<(), String> {
      self
        .launched
        .lock()
        .unwrap()
        .push((executable.to_path_buf(), args.to_vec()));
      self.fail_as_err()
    }
    fn delete_to_trash(&self, path: &Path) -> Result<(), String> {
      self.trashed.lock().unwrap().push(path.to_path_buf());
      self.fail_as_err()
    }
  }

  fn temp_dir(label: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
      .duration_since(std::time::UNIX_EPOCH)
      .unwrap()
      .as_nanos();
    let dir = std::env::temp_dir().join(format!(
      "vha-handlers-{label}-{}-{nanos}",
      std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
  }

  #[test]
  fn additional_extensions_drop_blank_elements() {
    let state = Arc::new(VhaState::new().expect("state"));
    update_additional_extensions(&state, vec![Value::String(" mp4, ,mkv, ".into())])
      .expect("update extensions");
    assert_eq!(
      state.additional_extensions().expect("extensions"),
      vec!["mp4".to_string(), "mkv".to_string()]
    );
  }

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

  #[test]
  fn open_hub_allows_asset_folder_and_sets_current_hub() {
    let dir = temp_dir("open");
    let hub_path = dir.join("demo.vha2");
    fs::write(
      &hub_path,
      serde_json::to_vec(&json!({
        "version": 3,
        "hubName": "demo",
        "images": [],
        "inputDirs": {}
      }))
      .unwrap(),
    )
    .unwrap();

    let state = Arc::new(VhaState::new().expect("state"));
    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();
    let assets = Arc::new(RecordingAssets::default());

    let result = open_hub_with_feedback(
      &state,
      &sink,
      &*assets,
      vec![Value::String(hub_path.to_string_lossy().to_string())],
    );

    assert_eq!(result, Ok(()));
    assert_eq!(
      assets.allowed.lock().unwrap().as_slice(),
      [dir.join("vha-demo")].as_slice()
    );
    let events = recording.events.lock().unwrap();
    assert_eq!(events[0].0, "import-progress-update");
    assert!(events.iter().any(|(channel, _)| channel == "final-object-returning"));
    let current = state.current_hub().unwrap().expect("current hub");
    assert_eq!(current.path, hub_path);
    drop(events);
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn close_with_save_emits_dialog_and_stays_open_on_save_failure() {
    let state = Arc::new(VhaState::new().expect("state"));
    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();
    let assets = RecordingAssets::default();

    // arg0 is not an object, so the settings save fails before any
    // file is written: the dialog must be emitted through the sink,
    // the error returned, and quit must not be allowed.
    let error = close_with_save(&state, &sink, &assets, vec![Value::from(42), json!({})])
      .unwrap_err();

    assert_eq!(error, "Settings payload must be a JSON object");
    assert!(!state.ready_to_quit());
    let events = recording.events.lock().unwrap();
    assert_eq!(events[0].0, "import-progress-update");
    let dialog = events
      .iter()
      .find(|(channel, _)| channel == "show-msg-dialog")
      .expect("error dialog emitted");
    assert_eq!(
      dialog.1[1],
      Value::String("Changes could not be saved. The app will stay open.".to_string())
    );
    assert_eq!(dialog.1[2], Value::String(error));
  }

  #[test]
  fn close_with_save_requires_settings_argument() {
    let state = Arc::new(VhaState::new().expect("state"));
    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();
    let assets = RecordingAssets::default();

    let error = close_with_save(&state, &sink, &assets, Vec::new()).unwrap_err();

    assert_eq!(error, "Missing IPC argument at index 0");
    assert!(!state.ready_to_quit());
    let events = recording.events.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "import-progress-update");
  }

  struct FailingAssets;

  impl AssetAccess for FailingAssets {
    fn allow_directory(&self, _dir: &Path) -> Result<(), String> {
      Err("asset scope denied (test)".to_string())
    }
  }

  fn write_hub_file(path: &Path, hub_name: &str) {
    fs::write(
      path,
      serde_json::to_vec(&json!({
        "version": 3,
        "hubName": hub_name,
        "images": [],
        "inputDirs": {}
      }))
      .unwrap(),
    )
    .unwrap();
  }

  fn set_previous_hub(state: &VhaState, path: PathBuf, asset_folder: PathBuf) {
    state
      .set_current_hub(CurrentHub {
        path,
        asset_folder,
        input_dirs: json!({}),
        screenshot_settings: json!({}),
        known_paths: Default::default(),
      })
      .unwrap();
  }

  #[test]
  fn close_with_save_allows_quit_and_persists_settings_on_success() {
    let dir = temp_dir("close-ok");
    let previous_portable = std::env::var_os("PORTABLE_EXECUTABLE_DIR");
    // SAFETY: test-only; the variable is restored immediately after
    // construction, and no other test in this binary writes the
    // settings file on a success path while this runs.
    unsafe { std::env::set_var("PORTABLE_EXECUTABLE_DIR", &dir) };
    let state = Arc::new(VhaState::new().expect("state"));
    unsafe {
      match previous_portable {
        Some(value) => std::env::set_var("PORTABLE_EXECUTABLE_DIR", value),
        None => std::env::remove_var("PORTABLE_EXECUTABLE_DIR"),
      }
    }
    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();
    let assets = RecordingAssets::default();

    let result = close_with_save(
      &state,
      &sink,
      &assets,
      vec![json!({ "appState": { "theme": "dark" } })],
    );

    assert_eq!(result, Ok(()));
    assert!(state.ready_to_quit());
    let saved: Value =
      serde_json::from_slice(&fs::read(dir.join("settings.json")).unwrap()).unwrap();
    assert_eq!(saved["appState"]["theme"], Value::String("dark".to_string()));
    let events = recording.events.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "import-progress-update");
    drop(events);
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn load_this_vha_file_refuses_to_open_new_hub_when_saving_current_fails() {
    let dir = temp_dir("load-refusal");
    let previous_path = dir.join("prev.vha2");
    write_hub_file(&previous_path, "prev");
    let new_path = dir.join("next.vha2");
    write_hub_file(&new_path, "next");

    let state = Arc::new(VhaState::new().expect("state"));
    set_previous_hub(&state, previous_path.clone(), dir.join("vha-prev"));
    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();
    let assets = Arc::new(RecordingAssets::default());

    // args[1] is not an object, so hub::save fails before any file
    // is written: the new hub must not be opened.
    let result = load_this_vha_file(
      &state,
      &sink,
      &*assets,
      vec![
        Value::String(new_path.to_string_lossy().to_string()),
        Value::from(42),
      ],
    );

    assert_eq!(result.unwrap_err(), "Hub payload must be a JSON object");
    assert!(assets.allowed.lock().unwrap().is_empty());
    let current = state.current_hub().unwrap().expect("previous hub");
    assert_eq!(current.path, previous_path);
    let events = recording.events.lock().unwrap();
    let dialog = events
      .iter()
      .find(|(channel, _)| channel == "show-msg-dialog")
      .expect("error dialog emitted");
    assert_eq!(
      dialog.1[1],
      Value::String(
        "The current hub could not be saved. The other hub was not opened.".to_string()
      )
    );
    assert!(
      !events
        .iter()
        .any(|(channel, _)| channel == "final-object-returning")
    );
    drop(events);
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn open_hub_asset_failure_leaves_current_hub_unchanged() {
    let dir = temp_dir("open-asset-fails");
    let hub_path = dir.join("demo.vha2");
    write_hub_file(&hub_path, "demo");
    let previous_path = dir.join("prev.vha2");

    let state = Arc::new(VhaState::new().expect("state"));
    set_previous_hub(&state, previous_path.clone(), dir.join("vha-prev"));
    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();

    let result = open_hub_with_feedback(
      &state,
      &sink,
      &FailingAssets,
      vec![Value::String(hub_path.to_string_lossy().to_string())],
    );

    assert_eq!(result.unwrap_err(), "asset scope denied (test)");
    let current = state.current_hub().unwrap().expect("previous hub");
    assert_eq!(current.path, previous_path);
    let events = recording.events.lock().unwrap();
    assert!(events.iter().any(|(channel, _)| channel == "show-msg-dialog"));
    assert!(events.iter().any(|(channel, _)| channel == "please-open-wizard"));
    assert!(
      !events
        .iter()
        .any(|(channel, _)| channel == "final-object-returning")
    );
    drop(events);
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn start_import_refuses_existing_hub_without_allowing_assets_or_setting_hub() {
    let dir = temp_dir("import-exists");
    let hub_path = dir.join("demo.vha2");
    fs::write(&hub_path, b"keep me").unwrap();

    let state = Arc::new(VhaState::new().expect("state"));
    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();
    let assets = Arc::new(RecordingAssets::default());

    let wizard = json!({
      "futureHubName": "demo",
      "selectedOutputFolder": dir.to_string_lossy(),
      "selectedSourceFolder": {}
    });
    let result = start_import(&state, &sink, &*assets, vec![wizard]);

    assert_eq!(result, Ok(()));
    assert!(assets.allowed.lock().unwrap().is_empty());
    assert!(state.current_hub().unwrap().is_none());
    assert_eq!(fs::read(&hub_path).unwrap(), b"keep me");
    let events = recording.events.lock().unwrap();
    assert!(events.iter().any(|(channel, _)| channel == "show-msg-dialog"));
    assert!(events.iter().any(|(channel, _)| channel == "please-fix-hub-name"));
    drop(events);
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn open_media_file_passes_the_path_to_the_opener_as_one_intent() {
    // The path (a literal '&' included) reaches the shell untouched
    // as one path value; per-platform opener selection is the
    // shell impl's job now.
    let dir = temp_dir("open-ok");
    let target = dir.join("a&b.mp4");
    fs::write(&target, b"video").unwrap();

    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();
    let opener = Arc::new(RecordingOpener::default());
    let open: Arc<dyn Opener> = opener.clone();
    let result = open_media_file(
      &sink,
      &open,
      vec![Value::String(target.to_string_lossy().to_string())],
    );

    assert_eq!(result, Ok(()));
    assert_eq!(opener.opened.lock().unwrap().as_slice(), [target].as_slice());
    assert!(recording.events.lock().unwrap().is_empty());
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn open_media_at_timestamp_passes_player_path_and_split_args_to_the_opener() {
    let dir = temp_dir("open-timestamp");
    let target = dir.join("clip.mp4");
    fs::write(&target, b"video").unwrap();
    let player = dir.join("player.exe");

    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();
    let opener = Arc::new(RecordingOpener::default());
    let open: Arc<dyn Opener> = opener.clone();
    let result = open_media_at_timestamp(
      &sink,
      &open,
      vec![
        Value::String(player.to_string_lossy().to_string()),
        Value::String(target.to_string_lossy().to_string()),
        Value::String("--start-time=42 --fullscreen".to_string()),
      ],
    );

    assert_eq!(result, Ok(()));
    let launched = opener.launched.lock().unwrap();
    assert_eq!(launched.len(), 1);
    assert_eq!(launched[0].0, player);
    assert_eq!(
      launched[0].1,
      vec![
        target.clone().into_os_string(),
        std::ffi::OsString::from("--start-time=42"),
        std::ffi::OsString::from("--fullscreen"),
      ]
    );
    drop(launched);
    assert!(recording.events.lock().unwrap().is_empty());
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn opener_failures_map_to_file_not_found_events() {
    let dir = temp_dir("open-fail");
    let target = dir.join("clip.mp4");
    fs::write(&target, b"video").unwrap();
    let player = dir.join("player.exe");

    // Preferred-player spawn failure → file-not-found (unchanged).
    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();
    let opener = Arc::new(RecordingOpener::failing("spawn refused"));
    let open: Arc<dyn Opener> = opener.clone();
    let result = open_media_at_timestamp(
      &sink,
      &open,
      vec![
        Value::String(player.to_string_lossy().to_string()),
        Value::String(target.to_string_lossy().to_string()),
        Value::String(String::new()),
      ],
    );
    assert_eq!(result, Ok(()));
    let events = recording.events.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "file-not-found");
    drop(events);

    // Default-app failure → file-not-found (unchanged).
    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();
    let result = open_media_file(
      &sink,
      &open,
      vec![Value::String(target.to_string_lossy().to_string())],
    );
    assert_eq!(result, Ok(()));
    let events = recording.events.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "file-not-found");
    drop(events);
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn clean_old_thumbnails_without_an_element_list_deletes_nothing() {
    let dir = temp_dir("clean-no-elements");
    let state = Arc::new(VhaState::new().expect("state"));
    set_previous_hub(&state, dir.join("hub.vha2"), dir.join("vha-hub"));
    let thumbs = dir.join("vha-hub").join("thumbnails");
    fs::create_dir_all(&thumbs).unwrap();
    let kept = thumbs.join("abc.jpg");
    fs::write(&kept, b"x").unwrap();
    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();

    clean_old_thumbnails(&state, &sink, vec![Value::String("not a list".into())]).unwrap();

    assert!(kept.exists(), "a missing element list must not sweep the folder");
    assert!(recording.events.lock().unwrap().is_empty());
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn face_batch_cleanup_deletes_only_thumbnails_of_videos_without_faces() {
    let dir = temp_dir("face-batch-cleanup");
    let state = Arc::new(VhaState::new().expect("state"));
    set_previous_hub(&state, dir.join("hub.vha2"), dir.join("vha-hub"));
    let asset = dir.join("vha-hub");
    let thumbs = asset.join("thumbnails");
    let aligned = asset.join("faces").join("aligned");
    fs::create_dir_all(&thumbs).unwrap();
    fs::create_dir_all(&aligned).unwrap();
    fs::write(thumbs.join("noFace.jpg"), b"thumb").unwrap();
    fs::write(thumbs.join("withFace.jpg"), b"thumb").unwrap();
    fs::write(aligned.join("noFace-0001.jpg"), b"face").unwrap();
    let index = json!({
      "version": 1, "modelId": "buffalo_l-r50", "clusterThreshold": 0.5,
      "videos": {
        "noFace": { "status": "none", "faces": [] },
        "withFace": { "status": "done", "faces": [
          { "faceId": "withFace-0001", "groupId": 0, "embeddingIdx": 0 }
        ]}
      },
      "persons": []
    });
    fs::write(asset.join("faces").join("index.json"), index.to_string()).unwrap();

    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();
    face_batch_delete_unfaced_thumbnails(&state, &sink).expect("start");

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
      let done = recording
        .events
        .lock()
        .unwrap()
        .iter()
        .any(|(channel, _)| channel == "face-batch-result");
      if done {
        break;
      }
      assert!(std::time::Instant::now() < deadline, "no batch result event");
      std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!thumbs.join("noFace.jpg").exists(), "no-face thumbnail swept");
    assert!(thumbs.join("withFace.jpg").exists(), "thumbnail with faces kept");
    assert!(
      aligned.join("noFace-0001.jpg").exists(),
      "faces data must never be deleted"
    );
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn start_import_creates_hub_allows_assets_and_sets_current_hub() {
    let dir = temp_dir("import-ok");
    let out_dir = dir.join("out");
    fs::create_dir_all(&out_dir).unwrap();

    let state = Arc::new(VhaState::new().expect("state"));
    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();
    let assets = Arc::new(RecordingAssets::default());

    let wizard = json!({
      "futureHubName": "fresh",
      "selectedOutputFolder": out_dir.to_string_lossy(),
      "selectedSourceFolder": {}
    });
    let result = start_import(&state, &sink, &*assets, vec![wizard]);

    assert_eq!(result, Ok(()));
    assert_eq!(
      assets.allowed.lock().unwrap().as_slice(),
      [out_dir.join("vha-fresh")].as_slice()
    );
    let hub_path = out_dir.join("fresh.vha2");
    let saved: Value = serde_json::from_slice(&fs::read(&hub_path).unwrap()).unwrap();
    assert_eq!(saved["hubName"], Value::String("fresh".to_string()));
    let current = state.current_hub().unwrap().expect("current hub");
    assert_eq!(current.path, hub_path);
    let events = recording.events.lock().unwrap();
    assert!(
      events
        .iter()
        .any(|(channel, _)| channel == "final-object-returning")
    );
    drop(events);
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn split_player_args_splits_on_whitespace_and_honors_quotes() {
    assert_eq!(split_player_args(""), Vec::<String>::new());
    assert_eq!(split_player_args("   "), Vec::<String>::new());
    assert_eq!(
      split_player_args("--start-time=42 --fullscreen"),
      ["--start-time=42", "--fullscreen"]
    );
    assert_eq!(
      split_player_args("--title \"hello world\""),
      ["--title", "hello world"]
    );
    assert_eq!(
      split_player_args("--label 'a b' c"),
      ["--label", "a b", "c"]
    );
    // An unterminated quote keeps the accumulated token.
    assert_eq!(split_player_args("\"unterminated"), ["unterminated"]);
    // Backslash escapes only inside double quotes.
    assert_eq!(
      split_player_args("\"a\\\"b\" c"),
      ["a\"b", "c"]
    );
    assert_eq!(
      split_player_args("a\\b c"),
      ["a\\b", "c"]
    );
  }

  #[test]
  fn rename_to_path_like_name_is_rejected_without_touching_disk() {
    let dir = temp_dir("rename-path");
    let source = dir.join("old.mp4");
    fs::write(&source, b"video").unwrap();

    for rename_to in ["nested/new.mp4", "..", ""] {
      let recording = Arc::new(RecordingSink::default());
      let sink: Arc<dyn EventSink> = recording.clone();
      let result = rename_media_file(
        &sink,
        vec![
          Value::String(dir.to_string_lossy().to_string()),
          Value::String(String::new()),
          Value::String("old.mp4".to_string()),
          Value::String(rename_to.to_string()),
          Value::from(3),
        ],
      );
      assert_eq!(result, Ok(()));
      let events = recording.events.lock().unwrap();
      assert_eq!(events.len(), 1, "rename_to={rename_to:?}");
      assert_eq!(events[0].0, "rename-file-response");
      assert_eq!(events[0].1[0], Value::from(3));
      assert_eq!(events[0].1[1], Value::Bool(false));
      assert_eq!(events[0].1[2], Value::String(rename_to.to_string()));
      assert_eq!(events[0].1[3], Value::String("old.mp4".to_string()));
      assert_eq!(
        events[0].1[4],
        Value::String("RIGHTCLICK.errorSomeError".to_string())
      );
      drop(events);
    }
    assert!(source.exists(), "rejected rename must not move the file");
    assert!(!dir.join("new.mp4").exists());
    assert!(!dir.join("nested").exists());
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn rename_to_plain_name_succeeds() {
    let dir = temp_dir("rename-ok");
    let source = dir.join("old.mp4");
    fs::write(&source, b"video").unwrap();
    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();

    let result = rename_media_file(
      &sink,
      vec![
        Value::String(dir.to_string_lossy().to_string()),
        Value::String(String::new()),
        Value::String("old.mp4".to_string()),
        Value::String("new.mp4".to_string()),
      ],
    );

    assert_eq!(result, Ok(()));
    assert!(!source.exists());
    assert_eq!(fs::read(dir.join("new.mp4")).unwrap(), b"video");
    let events = recording.events.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "rename-file-response");
    assert_eq!(events[0].1[1], Value::Bool(true));
    assert_eq!(events[0].1[2], Value::String("new.mp4".to_string()));
    assert_eq!(events[0].1[3], Value::String("old.mp4".to_string()));
    assert_eq!(events[0].1[4], Value::Null);
    drop(events);
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn open_media_file_checked_refuses_non_media_without_spawning_opener() {
    let dir = temp_dir("open-non-media");
    // Create the file so the refusal is the allowlist branch (~1447),
    // not the missing-file branch in open_media_file.
    let target = dir.join("shortcut.lnk");
    fs::write(&target, b"not a real shortcut").unwrap();

    let state = Arc::new(VhaState::new().expect("state"));
    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();
    let opener = Arc::new(RecordingOpener::default());
    let open: Arc<dyn Opener> = opener.clone();
    let result = open_media_file_checked(
      &state,
      &sink,
      &open,
      vec![Value::String(target.to_string_lossy().to_string())],
    );

    assert_eq!(result, Ok(()));
    assert!(
      opener.opened.lock().unwrap().is_empty(),
      "the refusal must happen before any opener call"
    );
    assert!(target.exists(), "refused file must stay untouched");
    let events = recording.events.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "file-not-found");
    assert!(events[0].1.is_empty());
    drop(events);
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn delete_media_file_missing_target_emits_nothing_in_both_modes() {
    // The trash branch goes through the fake opener, which reports
    // the missing target as an error exactly like the real trash
    // would; the dangerous branch unlinks and fails on the missing
    // temp target. Both modes: no event, nothing removed.
    let dir = temp_dir("delete-missing");
    for dangerous in [false, true] {
      let recording = Arc::new(RecordingSink::default());
      let sink: Arc<dyn EventSink> = recording.clone();
      let opener = Arc::new(RecordingOpener::failing("gone.mp4 does not exist"));
      let open: Arc<dyn Opener> = opener.clone();
      let item = json!({ "partialPath": "", "fileName": "gone.mp4" });
      let result = delete_media_file(
        &sink,
        &open,
        vec![
          Value::String(dir.to_string_lossy().to_string()),
          item,
          Value::Bool(dangerous),
        ],
      );
      assert_eq!(result, Ok(()));
      assert!(recording.events.lock().unwrap().is_empty());
      assert!(!dir.join("gone.mp4").exists());
      if dangerous {
        assert!(opener.trashed.lock().unwrap().is_empty());
      } else {
        assert_eq!(
          opener.trashed.lock().unwrap().as_slice(),
          [dir.join("gone.mp4")].as_slice()
        );
      }
    }
    let _ = fs::remove_dir_all(&dir);
  }

  #[test]
  fn delete_media_file_dangerous_removes_temp_file_and_emits_deleted() {
    // The dangerous branch unlinks the target in core (plain fs);
    // a temp-dir file is the only safe way to cover it. The trash
    // branch never reaches the filesystem here: the fake opener
    // records the intent instead of recycling a real file.
    let dir = temp_dir("delete-dangerous");
    let target = dir.join("gone.mp4");
    fs::write(&target, b"video").unwrap();

    let recording = Arc::new(RecordingSink::default());
    let sink: Arc<dyn EventSink> = recording.clone();
    let opener = Arc::new(RecordingOpener::default());
    let open: Arc<dyn Opener> = opener.clone();
    let item = json!({ "partialPath": "", "fileName": "gone.mp4" });
    let result = delete_media_file(
      &sink,
      &open,
      vec![
        Value::String(dir.to_string_lossy().to_string()),
        item.clone(),
        Value::Bool(true),
      ],
    );

    assert_eq!(result, Ok(()));
    assert!(opener.trashed.lock().unwrap().is_empty());
    assert!(!target.exists());
    let events = recording.events.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "file-deleted");
    assert_eq!(events[0].1[0], item);
    drop(events);
    let _ = fs::remove_dir_all(&dir);
  }
}
