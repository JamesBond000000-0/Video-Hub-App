//! Hub-lifecycle IPC handler cores, extracted from the Tauri shell
//! (`src-tauri/src/ipc.rs`): open a hub, create a hub via the import
//! wizard, save the current hub before loading another, and the save
//! half of closing the window.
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
  path::PathBuf,
  sync::Arc,
};

use serde_json::{Value, json};

use crate::{
  AssetAccess, EventSink, JobCtx, hub, media, settings,
  state::{CurrentHub, VhaState},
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

pub fn screenshot_settings_from_wizard(wizard: &Value) -> Value {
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
}
