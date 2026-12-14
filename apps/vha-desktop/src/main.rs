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

use std::sync::{Arc, Mutex};

use dioxus::prelude::*;
use vha_core::state::VhaState;

fn main() {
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
