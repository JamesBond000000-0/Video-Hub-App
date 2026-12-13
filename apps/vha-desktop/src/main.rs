//! Phase 2 Task 2 desktop shell: startup wiring (`VhaState` + event
//! bridge channel supplied as LaunchBuilder contexts), the `vha-media`
//! protocol registration (real handler in `protocol.rs`, Task 3), and
//! the App frame in `app.rs`.
//!
//! The Task 1 close-veto prototype is preserved here/in `app.rs`:
//! `CloseSnapshot` + `save_marker` below are the snapshot/helpers the
//! veto handler registered in `app.rs` uses. Task 6/7 replaces them
//! with real close-state plumbing (`close_state.rs`).

mod app;
mod home;
mod protocol;
mod sink;
mod wizard;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use dioxus::prelude::*;
use vha_core::state::VhaState;

/// Shared close state read by the veto handler. The handler only ever
/// touches this snapshot, never Dioxus Signals.
pub(crate) struct CloseSnapshot {
    pub(crate) dirty: bool,
    pub(crate) save_dir: PathBuf,
    pub(crate) last_error: Option<String>,
}

pub(crate) fn out_root() -> PathBuf {
    std::env::temp_dir().join("opencode").join("fork-gate-out")
}

pub(crate) fn good_save_dir() -> PathBuf {
    out_root()
}

/// Regular file whose presence makes `broken_save_dir()` uncreatable:
/// `create_dir_all` fails when a parent component is an existing file.
fn blocker_file() -> PathBuf {
    out_root().join("fork-gate-blocker")
}

pub(crate) fn broken_save_dir() -> PathBuf {
    blocker_file().join("sub")
}

pub(crate) fn ensure_blocker_file() {
    let root = out_root();
    let _ = std::fs::create_dir_all(&root);
    let blocker = blocker_file();
    if !blocker.exists() {
        let _ = std::fs::write(&blocker, b"fork gate blocker\n");
    }
}

/// Minimal prototype save (Task 7 replaces this with the core save path):
/// create the directory and write the marker the gate trials check for.
pub(crate) fn save_marker(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let dest = dir.join("spike-state.json");
    std::fs::write(&dest, "fork-gate-close-save")
        .map_err(|e| format!("write {}: {e}", dest.display()))
}

pub(crate) fn snapshot_status(snap: &CloseSnapshot) -> String {
    match &snap.last_error {
        Some(e) => format!(
            "dirty={} save_dir={} close error: {e}",
            snap.dirty,
            snap.save_dir.display()
        ),
        None => format!(
            "dirty={} save_dir={}",
            snap.dirty,
            snap.save_dir.display()
        ),
    }
}

fn main() {
    ensure_blocker_file();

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

    dioxus::LaunchBuilder::new()
        .with_context(state)
        .with_context(event_sink)
        .with_context(asset_access)
        .with_context(rx_slot)
        .with_cfg(desktop! {
            dioxus::desktop::Config::new()
                .with_window(
                    dioxus::desktop::tao::window::WindowBuilder::new()
                        .with_title("Video Hub App 3"),
                )
                .with_custom_protocol("vha-media", protocol::media_handler(media_state))
        })
        .launch(app::App);
}
