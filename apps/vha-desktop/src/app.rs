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

/// Append one scanned element to the in-memory hub object's
/// `images` (scan-time accumulation; the on-disk .vha2 is written
/// later by core's save path). Re-emissions of the same item are
/// skipped using core's own save-dedupe key
/// `(fileName, partialPath, inputSource)` (hub.rs `prepare_for_save`,
/// with its `string_field`/`input_source_key` normalization) — NOT
/// the content hash, which collides for identical copies in
/// different subfolders/sources. Returns whether it was appended.
fn append_media_element(hub: &mut Value, element: Value) -> bool {
    let Some(images) = hub.get_mut("images").and_then(Value::as_array_mut) else {
        return false;
    };
    fn media_key(item: &Value) -> (String, String, String) {
        let text = |key: &str| {
            item.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let source = match item.get("inputSource") {
            Some(Value::Number(number)) => number.to_string(),
            Some(Value::String(source)) => source.clone(),
            _ => String::new(),
        };
        (text("fileName"), text("partialPath"), source)
    }
    let key = media_key(&element);
    if images.iter().any(|existing| media_key(existing) == key) {
        return false;
    }
    images.push(element);
    true
}

/// Importing-state transition for one `import-progress-update`
/// stage, pinning the lifecycle the bridge drives: a non-empty,
/// non-"done" stage means extraction is running (importing=true);
/// "done" ends it; an empty stage leaves the state unchanged.
/// (The other resets — submit Err, please-fix-hub-name, cancel
/// click — live outside this helper.)
fn importing_after_progress(stage: &str, current: bool) -> bool {
    match stage {
        "done" => false,
        "" => current,
        _ => true,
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
    mut hub_path: Signal<String>,
    mut status_note: Signal<String>,
    mut settings: Signal<Value>,
    mut importing: Signal<bool>,
    mut screen: Signal<Screen>,
    mut media_epoch: Signal<u64>,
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
            // Importing lifecycle is driven by progress stages:
            // non-done stage -> extraction running (importing=true,
            // header cancel visible, wizard Create disabled);
            // "done" -> finished. This replaces the old
            // final-object-returning reset, which fired at scan
            // START (core emits it synchronously inside
            // start_import) and made cancel unreachable during the
            // long extraction. Note core also emits a [1,1,"done"]
            // at import start (finish_import in start_import);
            // the following non-done stage sets importing=true
            // again immediately, so the only window is the brief
            // span before the scan's first progress event (same
            // semantics as Angular's importStage).
            let importing_now = *importing.read();
            importing.set(importing_after_progress(&stage, importing_now));
            // Scan finished ("done" 1/1): thumbnail/filmstrip files
            // now exist, but <img> requests issued when the elements
            // were first appended (before extraction) already
            // failed. Bumping the media epoch remounts the grid
            // media elements so they re-request successfully.
            if stage == "done" {
                let mut epoch = media_epoch.write();
                *epoch += 1;
            }
        }
        // args: [finalObject, pathToFile, outputFolderPath]. Task 4
        // stores the hub file path too (details full path +
        // save-on-open persistence). A successful import lands here
        // too: navigate Home (the grid updates from the hub Signal
        // via Task 4 wiring) — but `importing` is deliberately NOT
        // reset here: core emits this synchronously inside
        // start_import, before the scan/extraction starts. The
        // importing state is driven by import-progress-update
        // stages (done -> false) plus the Err / please-fix-hub-name
        // / cancel resets, so cancel stays reachable (App-level
        // header button) for the whole extraction.
        "final-object-returning" => {
            let path = arg_text(&args, 1);
            hub_object.set(args.into_iter().next());
            if !path.is_empty() {
                hub_path.set(path.clone());
                status_note.set(format!("hub opened: {path}"));
            }
            screen.set(Screen::Home);
        }
        // Core emits this (no args) when the wizard hub name already
        // exists; its own show-msg-dialog accompanies it. Angular
        // resets importStage='done' (home.component.ts:508-512),
        // re-enabling Create — mirror that here.
        "please-fix-hub-name" => {
            importing.set(false);
            status_note.set("hub already exists: please choose a different name".to_string());
        }
        // Fires once per connected source right after
        // `final-object-returning` on hub open. No UI action this
        // task beyond a status note; never an error.
        "directory-now-connected" => {
            status_note.set(format!(
                "directory connected: {}",
                arg_text(&args, 1)
            ));
        }
        // args: [element]. Core's scan pipeline emits one per newly
        // discovered video (media.rs run_scan_pipeline); the .vha2
        // on disk is only written later (on save), so the shell
        // accumulates elements into the in-memory hub object — the
        // grid then grows to the imported count during the scan.
        "new-video-meta" => {
            if let Some(element) = args.into_iter().next() {
                let mut hub_guard = hub_object.write();
                if let Some(hub) = hub_guard.as_mut() {
                    append_media_element(hub, element);
                }
            }
        }
        // Emitted by core open handlers when the media file (or the
        // preferred player) cannot be started.
        "file-not-found" => {
            error_dialog.set(Some(ErrorDialog {
                title: "Error".to_string(),
                content: "ファイルが見つかりませんでした".to_string(),
                details: "The media file could not be found or opened.".to_string(),
            }));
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

/// Open one hub item (double-click / Play button), mirroring the
/// Angular `openVideo` order: increment timesPlayed + lastPlayed in
/// the hub object, persist immediately via core `hub::save`
/// (save-on-change early adoption), then launch. The preferred
/// player branch (settings `preferredVideoPlayer`, timestamp 0 args
/// only from `videoPlayerArgs`) uses core
/// `open_media_at_timestamp`; otherwise the default-app branch uses
/// core `open_media_file`. A save failure surfaces the error dialog
/// for the shell and keeps the visible-but-unsaved increment noted
/// in the status line (no revert, to stay faithful to Angular's
/// dirty-marking visibility).
fn open_hub_item(
    image_index: usize,
    mut hub_object: Signal<Option<Value>>,
    hub_path: Signal<String>,
    settings: Signal<Value>,
    mut error_dialog: Signal<Option<ErrorDialog>>,
    mut status_note: Signal<String>,
    sink: &Arc<dyn vha_core::EventSink>,
) {
    let Some(hub) = hub_object.read().clone() else {
        return;
    };
    let item = crate::home::map_images(&hub)
        .into_iter()
        .find(|item| item.index == image_index);
    let Some(item) = item else { return };
    let full_path = crate::home::full_path_for(&hub, &item);

    // Increment + persist (Angular updateNumberOfTimesPlayed).
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let mut updated = hub.clone();
    if let Some(image) = updated
        .get_mut("images")
        .and_then(Value::as_array_mut)
        .and_then(|images| images.get_mut(image_index))
    {
        let played = image
            .get("timesPlayed")
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as u64
            + 1;
        image["timesPlayed"] = Value::from(played);
        image["lastPlayed"] = Value::from(now_ms);
    }
    hub_object.set(Some(updated.clone()));

    let path_now = hub_path.read().clone();
    if path_now.is_empty() {
        status_note.set("open: no hub path recorded; increment not saved".to_string());
    } else if let Err(error) =
        vha_core::hub::save(std::path::Path::new(&path_now), &updated)
    {
        error_dialog.set(Some(ErrorDialog {
            title: "Error".to_string(),
            content: "ハブへの変更を保存できませんでした".to_string(),
            details: error.clone(),
        }));
        status_note.set(format!(
            "open: save failed (increment visible but unsaved): {error}"
        ));
    }

    // Launch.
    let Some(full_path) = full_path else {
        error_dialog.set(Some(ErrorDialog {
            title: "Error".to_string(),
            content: "再生できませんでした".to_string(),
            details: "inputDirs にこのアイテムのソースが見つかりませんでした。".to_string(),
        }));
        return;
    };
    let settings_now = settings.read().clone();
    let preferred = settings_now
        .pointer("/appState/preferredVideoPlayer")
        .or_else(|| settings_now.get("preferredVideoPlayer"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let full_path_string = full_path.to_string_lossy().to_string();
    let result = if !preferred.is_empty() {
        let player_args = settings_now
            .pointer("/appState/videoPlayerArgs")
            .or_else(|| settings_now.get("videoPlayerArgs"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        vha_core::handlers::open_media_at_timestamp(
            sink,
            vec![
                Value::String(preferred),
                Value::String(full_path_string),
                Value::String(player_args),
            ],
        )
    } else {
        vha_core::handlers::open_media_file(sink, vec![Value::String(full_path_string)])
    };
    if let Err(error) = result {
        status_note.set(format!("open failed: {error}"));
    }
}

#[component]
pub fn App() -> Element {
    // Shared state + event bridge, provided by `main` via LaunchBuilder
    // contexts. The receiver slot is taken once by the recv loop below.
    let state = use_context::<Arc<VhaState>>();
    let rx_slot = use_context::<EventReceiverSlot>();
    let sink = use_context::<Arc<dyn vha_core::EventSink>>();
    let assets = use_context::<Arc<dyn vha_core::AssetAccess>>();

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
    let hub_path = use_signal(String::new);
    let wizard_seed = initial_settings.clone();
    let settings = use_signal(|| initial_settings);
    // Wizard form state, seeded from the restored settings'
    // wizardOptions when present (Angular defaults otherwise).
    // Edits update this Signal here; Task 6 persists them into
    // settings on change (seam: write wizardOptions back here).
    let wizard_options = use_signal(|| crate::wizard::WizardOptions::from_settings(&wizard_seed));
    // True while a wizard submit is in flight. Reset by the bridge
    // on final-object-returning / please-fix-hub-name, by the submit
    // closure on Err, and by the cancel closure.
    let mut importing = use_signal(|| false);
    // True while the header open-hub file dialog is up (the dialog
    // runs async off the UI thread; see the onclick below).
    let mut hub_dialog_open = use_signal(|| false);
    // Bumped when a scan reports "done"; HomeView keys its media
    // elements by this so post-import thumbnails re-request.
    let media_epoch = use_signal(|| 0u64);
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
                        hub_path,
                        status_note,
                        settings,
                        importing,
                        screen,
                        media_epoch,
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

    // Wizard create/cancel callbacks. Submit goes through
    // `wizard::submit_import`, which replicates the Tauri wrapper
    // dialog on Err. The submit sets `importing` optimistically;
    // the bridge then drives it from progress stages (non-done ->
    // true, done -> false) for the whole extraction, while the
    // Err closure and please-fix-hub-name reset it immediately.
    // The same cancel callback backs both the wizard's button and
    // the App-level header button shown whenever importing.
    let state_for_create = state.clone();
    let sink_for_create = sink.clone();
    let assets_for_create = assets.clone();
    let on_create = EventHandler::new(move |_: ()| {
        importing.set(true);
        let wizard_now = wizard_options.read().clone();
        if let Err(error) = crate::wizard::submit_import(
            &state_for_create,
            &sink_for_create,
            assets_for_create.as_ref(),
            &wizard_now,
        ) {
            importing.set(false);
            status_note.set(format!("import failed: {error}"));
        }
    });
    let state_for_cancel = state.clone();
    let sink_for_cancel = sink.clone();
    let on_cancel = EventHandler::new(move |_: ()| {
        importing.set(false);
        match crate::wizard::cancel_import(&state_for_cancel, &sink_for_cancel) {
            Ok(()) => status_note.set("import cancelled".to_string()),
            Err(error) => status_note.set(format!("cancel failed: {error}")),
        }
    });

    // Open-item callback for the Home grid/details Play button.
    let open_sink = sink.clone();
    let on_open_item = EventHandler::new(move |image_index: usize| {
        open_hub_item(
            image_index,
            hub_object,
            hub_path,
            settings,
            error_dialog,
            status_note,
            &open_sink,
        );
    });

    let make_dirty_snapshot = snapshot.clone();
    let break_snapshot = snapshot.clone();
    let fix_snapshot = snapshot.clone();

    let screen_now = *screen.read();
    let error_now = error_dialog.read().clone();
    let progress_now = progress_text.read().clone();
    let status_now = status_note.read().clone();
    let hub_now = hub_object.read().clone();
    let importing_now = *importing.read();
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
                    onclick: move |_| {
                        // The picker MUST run async (rfd spawns its own
                        // thread for AsyncFileDialog): the synchronous
                        // rfd dialog pumps a modal message loop on this
                        // UI thread while Dioxus holds its arena borrow
                        // for this click, so any queued tao thread-event
                        // (e.g. the render wake from screen.set below
                        // when switching Wizard -> Home) dispatches
                        // reentrantly and panics/crashes inside
                        // poll_vdom. Awaiting instead returns from the
                        // handler immediately; the dialog's modal loop
                        // lives on rfd's thread and the main loop keeps
                        // dispatching normally.
                        if *hub_dialog_open.read() {
                            return;
                        }
                        hub_dialog_open.set(true);
                        screen.set(Screen::Home);
                        let state_for_open = state.clone();
                        let sink_for_open = sink.clone();
                        let assets_for_open = assets.clone();
                        spawn(async move {
                            let mut dialog = rfd::AsyncFileDialog::new()
                                .add_filter("Video Hub", &["vha2"]);
                            let hub_dir = std::env::temp_dir().join("dioxus-spike-hub");
                            if hub_dir.is_dir() {
                                dialog = dialog.set_directory(hub_dir);
                            }
                            let picked = dialog.pick_file().await;
                            hub_dialog_open.set(false);
                            if let Some(handle) = picked {
                                let path_string =
                                    handle.path().to_string_lossy().to_string();
                                // Core emits the error dialog itself on
                                // failure (open_hub_with_feedback); the
                                // shell only records the status note, so
                                // no double dialog.
                                if let Err(error) = vha_core::handlers::open_hub_with_feedback(
                                    &state_for_open,
                                    &sink_for_open,
                                    assets_for_open.as_ref(),
                                    vec![Value::String(path_string)],
                                ) {
                                    status_note.set(format!("hub open failed: {error}"));
                                }
                            }
                        });
                    },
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
            if !progress_now.is_empty() || importing_now {
                div { style: "display: flex; align-items: center; gap: 8px;",
                    p { style: "color: #555; margin: 4px 0;", "{progress_now}" }
                    if importing_now {
                        button {
                            onclick: move |_| on_cancel.call(()),
                            style: "padding: 4px 12px;",
                            "取り込みをキャンセル"
                        }
                    }
                }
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
                        div { style: "width: 100%;",
                            crate::home::HomeView { hub_object: hub_now.clone(), on_open: on_open_item, media_epoch: *media_epoch.read() }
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
                        crate::wizard::WizardView {
                            wizard: wizard_options,
                            importing,
                            progress_text: progress_now.clone(),
                            on_create,
                            on_cancel,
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn append_media_element_dedupes_on_core_key_not_hash() {
        // Dedupe key mirrors core prepare_for_save:
        // (fileName, partialPath, inputSource). The content-sample
        // hash is NOT part of the key.
        let mut hub = json!({ "hubName": "demo", "images": [] });
        let element = json!({
            "hash": "abc", "fileName": "a.mp4", "cleanName": "a",
            "partialPath": "", "inputSource": 0
        });
        assert!(append_media_element(&mut hub, element.clone()));
        assert_eq!(hub["images"].as_array().unwrap().len(), 1);
        // Exact re-emission of the same (fileName, partialPath,
        // inputSource) triple -> skipped (restarted scan).
        assert!(!append_media_element(&mut hub, element));
        assert_eq!(hub["images"].as_array().unwrap().len(), 1);
        // Same fileName AND same hash, different partialPath:
        // a distinct item (identical copy in a subfolder) — kept.
        assert!(append_media_element(
            &mut hub,
            json!({ "hash": "abc", "fileName": "a.mp4", "partialPath": "sub", "inputSource": 0 })
        ));
        // Same fileName + partialPath, different inputSource: kept.
        assert!(append_media_element(
            &mut hub,
            json!({ "hash": "abc", "fileName": "a.mp4", "partialPath": "", "inputSource": 1 })
        ));
        // inputSource as string "0" normalizes to number 0's key
        // via core's input_source_key — still deduped.
        assert!(!append_media_element(
            &mut hub,
            json!({ "hash": "zzz", "fileName": "a.mp4", "partialPath": "", "inputSource": "0" })
        ));
        assert_eq!(hub["images"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn importing_after_progress_pins_lifecycle() {
        // Non-done stages (scan/extraction running) -> importing.
        assert!(importing_after_progress("importingMeta", false));
        assert!(importing_after_progress("importingScreenshots", false));
        assert!(importing_after_progress("scanningFaces", true));
        // "done" ends the lifecycle from either state.
        assert!(!importing_after_progress("done", true));
        assert!(!importing_after_progress("done", false));
        // Empty stage leaves the state untouched.
        assert!(importing_after_progress("", true));
        assert!(!importing_after_progress("", false));
    }

    #[test]
    fn append_media_element_noops_without_images_array() {
        let mut hub = json!({ "hubName": "demo" });
        assert!(!append_media_element(&mut hub, json!({ "hash": "x" })));
        let mut hub = json!({ "images": "nope" });
        assert!(!append_media_element(&mut hub, json!({ "hash": "x" })));
    }
}
