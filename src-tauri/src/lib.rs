mod ipc;

pub use vha_core::{face, face_cluster, face_infer, hub, media, model_download, photo, settings, sleep, state, storage};

use std::{
  sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
  },
};

use serde_json::Value;
use state::VhaState;
use tauri::{Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
  // Set once Angular has been asked to save before quitting. A second
  // close request (the save failed, or the user insists) must still
  // close the window instead of trapping the user in the app.
  let exit_requested = AtomicBool::new(false);
  let builder = tauri::Builder::default()
    // Must be first: forwards a second instance's argv to this one and
    // exits the second process. A .vha2 argument opens that hub here.
    .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
      if let Some(path) = vha_core::handlers::launch_file_from_args(&argv) {
        ipc::handle_external_hub_path(app, path);
      }
    }))
    .plugin(tauri_plugin_dialog::init())
    .plugin(tauri_plugin_opener::init())
    .plugin(tauri_plugin_window_state::Builder::default().build())
    .invoke_handler(tauri::generate_handler![ipc::ipc_send, ipc::get_launch_file])
    .setup(|app| {
      let state = Arc::new(
        VhaState::new().map_err(|error| -> Box<dyn std::error::Error> { error.into() })?,
      );
      // A .vha2 passed on the command line (file association, manual launch)
      // wins over the hub restored from settings at startup.
      if let Some(path) = vha_core::handlers::launch_file_from_args(&std::env::args().collect::<Vec<_>>()) {
        state.set_launch_file(path);
      }
      app.manage(state);

      // The bundled ONNX Runtime library lives in the resource dir.
      if let Ok(resource_dir) = app.path().resource_dir() {
        face_infer::set_resource_dir_hint(resource_dir);
      }

      if cfg!(debug_assertions) {
        app.handle().plugin(
          tauri_plugin_log::Builder::default()
            .level(log::LevelFilter::Info)
            .build(),
        )?;
      }
      Ok(())
    })
    .on_window_event(move |window, event| match event {
      WindowEvent::CloseRequested { api, .. } => {
        let needs_angular_save = window
          .try_state::<Arc<VhaState>>()
          .map(|state| state.frontend_ready() && !state.ready_to_quit())
          .unwrap_or(false);

        if needs_angular_save {
          if exit_requested.swap(true, Ordering::AcqRel) {
            // Already asked for a save: let this close through even
            // when the save did not finish, so the window cannot get
            // stuck when saving fails.
            return;
          }
          api.prevent_close();
          if let Err(error) = ipc::emit_to_angular(window, "please-shut-down-ASAP", Vec::new()) {
            eprintln!("Could not request application shutdown: {error}");
          }
        }
      }
      WindowEvent::ThemeChanged(theme) => {
        let mode = if matches!(theme, tauri::Theme::Dark) {
          "dark"
        } else {
          "light"
        };
        if let Err(error) = ipc::emit_to_angular(
          window,
          "os-dark-mode-change",
          vec![Value::String(mode.to_string())],
        ) {
          eprintln!("Could not notify theme change: {error}");
        }
      }
      _ => {}
    });
  let app = builder
    .build(tauri::generate_context!())
    .expect("error while building tauri application");
  app.run(|app_handle, event| {
    #[cfg(not(target_os = "macos"))]
    let _ = (&app_handle, &event);
    // macOS delivers file-association opens as file:// URLs.
    #[cfg(target_os = "macos")]
    if let tauri::RunEvent::Opened { urls } = event {
      for url in &urls {
        if let Ok(path) = url.to_file_path() {
          let is_hub = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("vha2"));
          if is_hub {
            ipc::handle_external_hub_path(app_handle, path);
          }
        }
      }
    }
  });
}
