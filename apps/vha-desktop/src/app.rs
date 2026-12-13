//! App shell frame: header + screen switching, error dialog area, and
//! the event-bridge recv loop that routes core emissions into Signals.
//!
//! Signal writes happen only here (Dioxus runtime: component body,
//! `use_future` tasks, click handlers) — never from core threads or the
//! close-veto handler.
//!
//! The Task 1 close-veto prototype (snapshot + `set_on_close_handler` +
//! 200 ms status watcher + dirty/break/fix buttons) is preserved in this
//! file for now; Task 6/7 replaces it with real close-state plumbing
//! (`close_state.rs`) and the watcher with event-driven updates.

use dioxus::desktop::use_window;
use dioxus::prelude::*;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use vha_core::state::VhaState;

use crate::sink::EventReceiverSlot;
use crate::{
    CloseSnapshot, broken_save_dir, ensure_blocker_file, good_save_dir, save_marker,
    snapshot_status,
};

/// Top-level screens switched by the header nav buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Wizard,
    Settings,
}

/// Payload of a `show-msg-dialog` core emission: `[title, content, details]`.
#[derive(Clone, Debug)]
pub struct ErrorDialog {
    pub title: String,
    pub content: String,
    pub details: String,
}

/// Text form of `args[index]`: strings pass through, other values use
/// their JSON spelling, missing args become empty.
fn arg_text(args: &[Value], index: usize) -> String {
    match args.get(index) {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

/// Route one core emission into the shell Signals. Called only from the
/// `use_future` recv loop in the App (Dioxus runtime). Unknown channels
/// are logged and dropped (later tasks extend this routing).
fn handle_event(
    channel: &str,
    args: Vec<Value>,
    mut error_dialog: Signal<Option<ErrorDialog>>,
    mut progress_text: Signal<String>,
    mut hub_object: Signal<Option<Value>>,
    mut settings: Signal<Value>,
) {
    match channel {
        // args: [title, content, details] exactly as core emits them.
        "show-msg-dialog" => {
            error_dialog.set(Some(ErrorDialog {
                title: arg_text(&args, 0),
                content: arg_text(&args, 1),
                details: arg_text(&args, 2),
            }));
        }
        // args: [current, total, stage, ...]
        "import-progress-update" => {
            let current = arg_text(&args, 0);
            let total = arg_text(&args, 1);
            let stage = arg_text(&args, 2);
            progress_text.set(if stage.is_empty() {
                format!("import progress: {current}/{total}")
            } else {
                format!("{stage} {current}/{total}")
            });
        }
        // args: [finalObject, pathToFile, outputFolderPath]; Task 4
        // consumes the stored finalObject Value.
        "final-object-returning" => {
            hub_object.set(args.into_iter().next());
        }
        // args: [settingsObject, locale]; the settings object replaces
        // the startup-loaded settings Signal.
        "settings-returning" => {
            if let Some(value) = args.into_iter().next() {
                settings.set(value);
            }
        }
        other => {
            eprintln!("vha-desktop: unhandled event channel '{other}' (dropped)");
        }
    }
}

#[component]
pub fn App() -> Element {
    // Shared state + event bridge, provided by `main` via LaunchBuilder
    // contexts. The receiver slot is taken once by the recv loop below.
    let state = use_context::<Arc<VhaState>>();
    let rx_slot = use_context::<EventReceiverSlot>();

    // Startup settings load (once): core `settings::load` of the file
    // `VhaState` resolved. Missing file => default empty object; load
    // error => empty object + status note. Task 5 (wizard defaults) and
    // Task 6 (settings editing) consume this Signal.
    let state_for_load = state.clone();
    let initial = use_hook(move || {
        state_for_load.mark_frontend_ready();
        match vha_core::settings::load(&state_for_load.settings_file()) {
            Ok(Some(value)) => (value, None),
            Ok(None) => (serde_json::json!({}), None),
            Err(error) => (
                serde_json::json!({}),
                Some(format!("settings load failed: {error}")),
            ),
        }
    });
    let (initial_settings, initial_note) = initial.clone();

    let mut screen = use_signal(|| Screen::Home);
    let mut error_dialog = use_signal(|| None::<ErrorDialog>);
    let progress_text = use_signal(String::new);
    let hub_object = use_signal(|| None::<Value>);
    let settings = use_signal(|| initial_settings);
    let mut status_note = use_signal(|| initial_note.unwrap_or_default());

    // Event bridge recv loop: drains the channel in emission order and
    // routes each event into Signals. This runs in the Dioxus runtime
    // (use_future), so Signal writes here are safe.
    let event_rx_slot = rx_slot.clone();
    use_future(move || {
        let event_rx_slot = event_rx_slot.clone();
        async move {
            let receiver = event_rx_slot.lock().unwrap().take();
            if let Some(mut rx) = receiver {
                while let Some((channel, args)) = rx.recv().await {
                    handle_event(
                        &channel,
                        args,
                        error_dialog,
                        progress_text,
                        hub_object,
                        settings,
                    );
                }
            }
        }
    });

    // --- Task 1 close-veto prototype (preserved; see module doc) ---
    let snapshot = use_hook(|| {
        Arc::new(Mutex::new(CloseSnapshot {
            dirty: false,
            save_dir: good_save_dir(),
            last_error: None,
        }))
    });
    let desktop = use_window();

    // Register the close-veto handler once. It captures an Arc clone of
    // the snapshot and never touches Dioxus Signals.
    let handler_snapshot = snapshot.clone();
    let desktop_for_handler = desktop.clone();
    use_hook(move || {
        desktop_for_handler.set_on_close_handler(move || {
            let mut snap = handler_snapshot.lock().unwrap();
            if !snap.dirty {
                return true;
            }
            match save_marker(&snap.save_dir) {
                Ok(()) => {
                    snap.dirty = false;
                    snap.last_error = None;
                    true
                }
                Err(e) => {
                    snap.last_error = Some(e);
                    false
                }
            }
        });
    });

    // PROTOTYPE PAINT (Task 6/7 replaces): reflect snapshot close errors
    // in the status Signal via a 200 ms poll. The veto handler above
    // never touches Signals; this watcher only copies the recorded error
    // text into the status note.
    let watcher_snapshot = snapshot.clone();
    use_future(move || {
        let watcher_snapshot = watcher_snapshot.clone();
        async move {
            let mut last_seen: Option<String> = None;
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                let current = watcher_snapshot.lock().unwrap().last_error.clone();
                if current != last_seen {
                    if let Some(e) = &current {
                        status_note.set(format!("close error: {e}"));
                    }
                    last_seen = current;
                }
            }
        }
    });

    let make_dirty_snapshot = snapshot.clone();
    let break_snapshot = snapshot.clone();
    let fix_snapshot = snapshot.clone();

    let screen_now = *screen.read();
    let error_now = error_dialog.read().clone();
    let progress_now = progress_text.read().clone();
    let status_now = status_note.read().clone();
    let hub_loaded = hub_object.read().is_some();
    let settings_now = settings.read().clone();
    let settings_keys = settings_now.as_object().map(|map| map.len());
    let settings_label = match settings_keys {
        Some(count) => format!("settings loaded: {count} keys"),
        None => "settings loaded: (non-object)".to_string(),
    };

    rsx! {
        div { style: "font-family: sans-serif; padding: 12px;",
            header { style: "display: flex; align-items: center; gap: 12px; border-bottom: 1px solid #888; padding-bottom: 8px;",
                span { style: "font-size: 20px; font-weight: bold;", "Video Hub App 3" }
                button {
                    onclick: move |_| screen.set(Screen::Home),
                    "ハブを開く"
                }
                button {
                    onclick: move |_| screen.set(Screen::Wizard),
                    "新規ハブ"
                }
                button {
                    onclick: move |_| screen.set(Screen::Settings),
                    "設定"
                }
            }
            if !progress_now.is_empty() {
                p { style: "color: #555;", "{progress_now}" }
            }
            if let Some(err) = error_now.as_ref() {
                div {
                    style: "border: 1px solid #b00020; background: #fdecea; padding: 12px; margin-top: 12px;",
                    h2 { "{err.title}" }
                    p { "{err.content}" }
                    p { "{err.details}" }
                    button {
                        onclick: move |_| error_dialog.set(None),
                        "OK"
                    }
                }
            }
            main {
                style: "display: flex; flex-direction: column; align-items: center; justify-content: center; padding: 24px; text-align: center;",
                match screen_now {
                    Screen::Home => rsx! {
                        div {
                            p { "ハブ画面（プレースホルダー）" }
                            p { if hub_loaded { "hub loaded" } else { "no hub loaded yet" } }
                            h2 { "close-veto prototype (Task 1, temporary)" }
                            p { "status: {status_now}" }
                            div { style: "display: flex; gap: 8px;",
                                button {
                                    onclick: move |_| {
                                        let mut snap = make_dirty_snapshot.lock().unwrap();
                                        snap.dirty = true;
                                        snap.last_error = None;
                                        status_note.set(snapshot_status(&snap));
                                    },
                                    "Make dirty"
                                }
                                button {
                                    onclick: move |_| {
                                        ensure_blocker_file();
                                        let mut snap = break_snapshot.lock().unwrap();
                                        snap.save_dir = broken_save_dir();
                                        status_note.set(snapshot_status(&snap));
                                    },
                                    "Break save dir"
                                }
                                button {
                                    onclick: move |_| {
                                        let mut snap = fix_snapshot.lock().unwrap();
                                        snap.save_dir = good_save_dir();
                                        status_note.set(snapshot_status(&snap));
                                    },
                                    "Fix save dir"
                                }
                            }
                        }
                    },
                    Screen::Wizard => rsx! {
                        div {
                            p { "新規ハブ画面（プレースホルダー）" }
                        }
                    },
                    Screen::Settings => rsx! {
                        div {
                            p { "設定画面（プレースホルダー）" }
                            p { "{settings_label}" }
                        }
                    },
                }
            }
        }
    }
}
