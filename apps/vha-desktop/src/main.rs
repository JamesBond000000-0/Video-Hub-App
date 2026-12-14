//! Phase 2 desktop shell: startup wiring (`VhaState` + event bridge
//! channel supplied as LaunchBuilder contexts), the `vha-media`
//! protocol registration (real handler in `protocol.rs`, Task 3), and
//! the App frame in `app.rs`.
//!
//! The close-veto snapshot lives in `close_state.rs`: the veto
//! handler registered in `app.rs` and the tray Quit path both run
//! the shared save-check (`close_state::run_close_save`, backed by
//! core `handlers::close_with_save`) against that snapshot.

mod app;
mod close_state;
mod home;
mod persons;
mod photo_viewer;
mod protocol;
mod query;
mod settings;
mod shortcuts;
mod sink;
mod statistics;
mod tags;
mod wizard;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dioxus::prelude::*;
use vha_core::state::VhaState;

/// Portable layout for a candidate exe directory: portable iff a
/// `portable` marker *file* or an existing `settings.json` sits in it.
fn portable_dir_for(exe_dir: &Path) -> Option<PathBuf> {
    if exe_dir.join("portable").is_file() || exe_dir.join("settings.json").is_file() {
        Some(exe_dir.to_path_buf())
    } else {
        None
    }
}

/// The exe directory when this install is portable (see
/// `portable_dir_for`), else `None`.
fn portable_exe_dir() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    portable_dir_for(&exe_dir)
}

fn main() {
    // Portable detection MUST run before `VhaState::new()`: core reads
    // `PORTABLE_EXECUTABLE_DIR` (state.rs) when resolving the settings
    // directory, so the env var has to be in place first. An explicit
    // value already in the environment is never overridden.
    let portable_dir = portable_exe_dir();
    if let Some(dir) = &portable_dir {
        if std::env::var_os("PORTABLE_EXECUTABLE_DIR").is_none() {
            std::env::set_var("PORTABLE_EXECUTABLE_DIR", dir);
        }
    }
    // Effective portable dir for WebView2 data: the env value when set
    // (explicit or just assigned above), else no portable override.
    let effective_portable_dir = std::env::var_os("PORTABLE_EXECUTABLE_DIR").map(PathBuf::from);

    // Shared core state. Failure before launch is fatal: log and exit
    // nonzero instead of panicking into a blank window.
    let state = match VhaState::new() {
        Ok(state) => Arc::new(state),
        Err(error) => {
            eprintln!("vha-desktop: failed to create VhaState: {error}");
            std::process::exit(1);
        }
    };

    // Event bridge: core threads emit into the unbounded channel; the
    // App's recv loop takes the receiver out of this slot once.
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<sink::EventMessage>();
    let channel_sink = Arc::new(sink::ChannelSink::new(tx));
    let event_sink: Arc<dyn vha_core::EventSink> = channel_sink.clone();
    let rx_slot: sink::EventReceiverSlot = Arc::new(Mutex::new(Some(rx)));

    // No-op asset access is provided for later tasks' handler calls;
    // the media protocol resolves only the open hub itself.
    let asset_access: Arc<dyn vha_core::AssetAccess> =
        Arc::new(sink::NoopAssetAccess);

    // The `vha-media` protocol handler captures its own clone of the
    // shared state and reads the currently open hub at request time.
    let media_state = state.clone();

    let mut desktop_config = dioxus::desktop::Config::new()
        .with_window(
            dioxus::desktop::tao::window::WindowBuilder::new()
                .with_title("Video Hub App 3"),
        )
        .with_custom_protocol("vha-media", protocol::media_handler(media_state));
    // Portable mode only: keep WebView2's profile beside the exe too.
    if let Some(dir) = &effective_portable_dir {
        desktop_config = desktop_config.with_data_directory(dir.join("webview2-data"));
    }

    dioxus::LaunchBuilder::new()
        .with_context(state)
        .with_context(event_sink)
        .with_context(asset_access)
        .with_context(rx_slot)
        .with_cfg(desktop! {
            desktop_config
        })
        .launch(app::App);
}

#[cfg(test)]
mod tests {
    use super::portable_dir_for;
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("opencode")
            .join(format!("vha-desktop-portable-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn portable_marker_file_enables_portable_dir() {
        let dir = temp_dir("marker");
        std::fs::write(dir.join("portable"), b"").unwrap();
        assert_eq!(portable_dir_for(&dir), Some(dir.clone()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_json_enables_portable_dir() {
        let dir = temp_dir("settings");
        std::fs::write(dir.join("settings.json"), b"{}").unwrap();
        assert_eq!(portable_dir_for(&dir), Some(dir.clone()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn neither_marker_nor_settings_is_not_portable() {
        let dir = temp_dir("neither");
        assert_eq!(portable_dir_for(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn portable_directory_is_not_a_marker_file() {
        let dir = temp_dir("markerdir");
        std::fs::create_dir_all(dir.join("portable")).unwrap();
        assert_eq!(portable_dir_for(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
