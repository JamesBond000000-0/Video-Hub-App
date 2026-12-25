use std::{
  ffi::OsString,
  path::{Path, PathBuf},
  process::Command,
  sync::Arc,
};

use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State, Window};

use crate::{settings, state::VhaState};
use vha_core::{AssetAccess, EventSink, Opener};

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
    if let Err(error) = self.0.emit(channel, Value::Array(args)) {
      eprintln!("Could not emit {channel}: {error}");
    }
  }
}

/// Tauri adapter for `vha_core::AssetAccess`: the error keeps the
/// "Cannot allow hub media access:" prefix the pre-extraction call
/// sites produced, so dialog details are unchanged.
struct TauriAssetAccess(AppHandle);

impl AssetAccess for TauriAssetAccess {
  fn allow_directory(&self, dir: &Path) -> Result<(), String> {
    self
      .0
      .asset_protocol_scope()
      .allow_directory(dir, true)
      .map_err(|error| format!("Cannot allow hub media access: {error}"))
  }
}

/// Tauri adapter for `vha_core::Opener` (Task 26): the same OS
/// actions the desktop shell runs — default-app hand-off,
/// preferred-player spawn, trash move. This shell is scheduled for
/// deletion (Task 32); the impl is intentionally plain.
struct TauriOpener;

impl Opener for TauriOpener {
  fn open_with_default_app(&self, path: &Path) -> Result<(), String> {
    open_with_default_app_command(path)
      .stdin(std::process::Stdio::null())
      .stdout(std::process::Stdio::null())
      .stderr(std::process::Stdio::null())
      .spawn()
      .map(|_| ())
      .map_err(|error| error.to_string())
  }

  fn launch_player(&self, executable: &Path, args: &[OsString]) -> Result<(), String> {
    let mut child = Command::new(executable)
      .args(args)
      .spawn()
      .map_err(|error| error.to_string())?;
    std::thread::spawn(move || {
      let _ = child.wait();
    });
    Ok(())
  }

  fn delete_to_trash(&self, path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|error| error.to_string())
  }
}

/// Windows uses `explorer.exe` directly: through `cmd /c start` the
/// path would be re-parsed by the shell, so `&` would split it into
/// another command. As an argv entry it stays one argument.
fn open_with_default_app_command(path: &Path) -> Command {
  #[cfg(target_os = "windows")]
  {
    let mut command = Command::new("explorer.exe");
    command.arg(path);
    command
  }
  #[cfg(target_os = "macos")]
  {
    let mut command = Command::new("open");
    command.arg(path);
    command
  }
  #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
  {
    let mut command = Command::new("xdg-open");
    command.arg(path);
    command
  }
}

fn core_opener() -> Arc<dyn Opener> {
  Arc::new(TauriOpener)
}

fn core_sink(window: &Window) -> Arc<dyn EventSink> {
  Arc::new(TauriEventSink(window.app_handle().clone()))
}

fn tauri_asset_access(window: &Window) -> TauriAssetAccess {
  TauriAssetAccess(window.app_handle().clone())
}

/// A hub was requested from outside the running frontend (single-instance
/// second launch, macOS Opened event, .vha2 drag-and-drop handled in the
/// bridge). Shell entry wrapper: the core delivery (emit when the
/// frontend is listening, stash for the startup pull otherwise) lives
/// in `vha_core::handlers`; this wrapper retains the main-window
/// existence check the pre-extraction code made before emitting — a
/// ready frontend with no main window falls through to the stash.
pub(crate) fn handle_external_hub_path(app: &AppHandle, path: PathBuf) {
  let state = app.state::<Arc<VhaState>>().inner().clone();
  if state.frontend_ready() && app.get_webview_window("main").is_none() {
    state.set_launch_file(path);
    return;
  }
  let sink: Arc<dyn EventSink> = Arc::new(TauriEventSink(app.clone()));
  vha_core::handlers::handle_external_hub_path(&state, &sink, path);
}

/// Frontend startup pull for a hub requested before it was listening.
#[tauri::command]
pub fn get_launch_file(state: State<'_, Arc<VhaState>>) -> Option<String> {
  state
    .take_launch_file()
    .map(|path| path.to_string_lossy().to_string())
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
          extensions
            .split(',')
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect(),
        )?;
      }

      emit_to_angular(
        window,
        "settings-returning",
        vec![saved_settings, Value::String(locale)],
      )
    }
    Ok(None) => {
      emit_launch_file_if_pending(window, state)?;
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
      emit_launch_file_if_pending(window, state)?;
      emit_to_angular(window, "please-open-wizard", vec![Value::Bool(false)])
    }
  }
}

/// Deliver a hub requested on the command line (or by the OS) when the
/// settings-restore path could not run: without this the stashed launch
/// file is only pulled by the `settings-returning` handler in the
/// frontend, so a missing/broken settings file silently dropped it.
fn emit_launch_file_if_pending(window: &Window, state: &Arc<VhaState>) -> Result<(), String> {
  match state.take_launch_file() {
    Some(path) => emit_to_angular(
      window,
      "open-hub-file-from-os",
      vec![Value::String(path.to_string_lossy().to_string())],
    ),
    None => Ok(()),
  }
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
    // The core close handler saves and emits any error dialog itself;
    // only on Ok (saved, allow_quit set) may the shell close the window.
    "close-window" => {
      let state_arc = state.inner().clone();
      match vha_core::handlers::close_with_save(
        &state_arc,
        &core_sink(&window),
        &tauri_asset_access(&window),
        args,
      ) {
        Ok(()) => window.close().map_err(|error| error.to_string()),
        Err(error) => Err(error),
      }
    }
    "just-started" => just_started(&window, &state),
    "load-this-vha-file" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::load_this_vha_file(
        &state_arc,
        &core_sink(&window),
        &tauri_asset_access(&window),
        args,
      )
    }
    "open-file" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::open_hub_with_feedback(
        &state_arc,
        &core_sink(&window),
        &tauri_asset_access(&window),
        args,
      )
    }
    "start-the-import" => with_error_dialog(
      &window,
      &state,
      "Could not create and import the new hub",
      {
        let state_arc = state.inner().clone();
        vha_core::handlers::start_import(
          &state_arc,
          &core_sink(&window),
          &tauri_asset_access(&window),
          args,
        )
      },
    ),
    "start-watching-folder" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::start_watching_folder(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
    "stop-watching-folder" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::stop_watching_folder(&state_arc, args)
    }
    "update-source-folder" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::update_source_folder(&state_arc, args)
    }
    "add-missing-thumbnails" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::add_missing_thumbnails(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
    "cancel-current-import" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::cancel_current_import(&state_arc, &core_sink(&window))
    }
    "system-messages-updated" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::set_system_messages(&state_arc, args)
    }
    "update-additional-extensions" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::update_additional_extensions(&state_arc, args)
    }
    // Face recognition (docs/TAURI_FACE_PORT_DESIGN.md): Phases A-C —
    // model status / index, clustering and person edits, scanning and
    // attributes.
    "face-get-model-status" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_model_status(&state_arc, &core_sink(&window))
    }
    "face-get-index" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_get_index(&state_arc, &core_sink(&window))
    }
    "face-get-person-faces" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_get_person_faces(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
    "face-set-face-excluded" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_set_face_excluded(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
    "face-settings-updated" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_settings_updated(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
    "face-download-models" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_download_models(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
    "face-download-cancel" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_download_cancel(&state_arc)
    }
    "photo-settings-updated" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::photo_settings_updated(&state_arc, args)
    }
    "face-recluster" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_recluster(&state_arc, &core_sink(&window), args)
    }
    "face-scan-request" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_scan_request(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
    "face-attributes-request" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_attributes_request(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
    "face-rename-person" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_rename_person(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
    "face-set-person-hidden" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_set_person_hidden(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
    "face-merge-persons" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_merge_persons(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
    "face-split-person" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_split_person(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
    "face-move-groups" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_move_groups(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
    "face-set-person-representative" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::face_set_person_representative(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
    // Media operations ported from main-ipc.ts (Electron).
    "open-media-file" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::open_media_file_checked(
        &state_arc,
        &core_sink(&window),
        &core_opener(),
        args,
      )
    }
    "try-to-rename-this-file" => {
      vha_core::handlers::rename_media_file(&core_sink(&window), args)
    }
    "delete-video-file" => {
      vha_core::handlers::delete_media_file(&core_sink(&window), &core_opener(), args)
    }
    "open-media-file-at-timestamp" => {
      vha_core::handlers::open_media_at_timestamp(&core_sink(&window), &core_opener(), args)
    }
    "replace-thumbnail" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::replace_thumbnail(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
    "please-create-playlist" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::create_playlist(&state_arc, &core_opener(), args)
    }
    "clean-old-thumbnails" => {
      let state_arc = state.inner().clone();
      vha_core::handlers::clean_old_thumbnails(
        &state_arc,
        &core_sink(&window),
        args,
      )
    }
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
