//! App shell frame: header + screen switching, error dialog area, and
//! the event-bridge recv loop that routes core emissions into Signals.
//!
//! Signal writes happen only here (Dioxus runtime: component body,
//! `use_future` tasks, click handlers) — never from core threads or the
//! close-veto handler.
//!
//! The close-veto snapshot lives in `close_state.rs` (settings +
//! hub snapshot with guarded save-on-change helpers). Task 7 wired
//! the production close paths: the fork veto handler runs
//! `close_state::run_close_save` against the snapshot, and tray
//! Quit merely requests the same close (`desktop.close()`), so the
//! veto is the single save-check for both paths. Close failures
//! surface through the core error dialog via the event bridge
//! (no Signal is ever written from the veto handler).

use dioxus::desktop::use_window;
use dioxus::document;
use dioxus::prelude::*;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use vha_core::ai_tags::AiTagEntry;
use vha_core::events::CoreEvent;
use vha_core::semantic::{SemanticEngine, SemanticEntry};
use vha_core::state::VhaState;
use vha_core::tagging::TaggingEngine;

use crate::close_state::{
    CloseSnapshot, ScanSaveOutcome, flush_pending_scan_save, record_hub_mutation,
    record_hub_opened, run_close_save, save_hub_object, save_settings_edit,
};
use crate::i18n::{t, t_args};
use crate::sink::EventReceiverSlot;
use crate::smart_bins::{
    FilterSnapshot, RangeEnabled, RangeSnapshot, SmartBinsFile, load_smart_bins,
};
use crate::tags::{TagMutation, TagSort};

/// Global stylesheet, embedded so it loads in every build (no dx CLI needed).
const APP_CSS: &str = include_str!("../assets/app.css");

/// Quiet period after the last hub mutation (scan accumulation or a
/// file-delete burst) before its debounced save to the .vha2 runs.
/// Close/flush paths remain authoritative; this only bounds the loss
/// window.
const HUB_SAVE_DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(2);

/// Top-level screens switched by the header nav buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Wizard,
    Settings,
    Persons,
    Statistics,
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

/// Unsigned integer form of `args[index]` (numbers and numeric
/// strings), 0 when missing or not a number.
fn arg_u64(args: &[Value], index: usize) -> u64 {
    match args.get(index) {
        Some(Value::Number(number)) => number.as_u64().unwrap_or(0),
        Some(Value::String(text)) => text.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// Core's identity key for a hub element:
/// `(fileName, partialPath, inputSource)` (hub.rs `prepare_for_save`,
/// with its `string_field`/`input_source_key` normalization) — NOT the
/// content hash, which collides for identical copies in different
/// subfolders/sources.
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

/// Index of the first hub image that is not deleted yet and has the
/// same [`media_key`] as `item` (the element a `file-deleted` event
/// refers to). Matching the source too keeps same-name files from
/// another input directory intact.
fn find_media_index(images: &[Value], item: &Value) -> Option<usize> {
    let key = media_key(item);
    images.iter().position(|image| {
        image.get("deleted").and_then(Value::as_bool) != Some(true) && media_key(image) == key
    })
}

/// Append one scanned element to the in-memory hub object's
/// `images` (scan-time accumulation; the on-disk .vha2 is written
/// later by core's save path). Re-emissions of the same item are
/// skipped using [`media_key`]. Returns whether it was appended.
fn append_media_element(hub: &mut Value, element: Value) -> bool {
    let Some(images) = hub.get_mut("images").and_then(Value::as_array_mut) else {
        return false;
    };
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

/// Previous-screen memory update for entering Settings: record the
/// screen being left, unless Settings is already current (clicking
/// the header Settings button while on Settings keeps the memory).
fn previous_after_entering_settings(
    current: Screen,
    previous: Option<Screen>,
) -> Option<Screen> {
    if current == Screen::Settings {
        previous
    } else {
        Some(current)
    }
}

/// `toggleSettings` shortcut transition (Angular parity): from
/// Settings return to the remembered previous screen (default Home;
/// a remembered Settings is discarded), from anywhere else enter
/// Settings recording the current screen, and on the Wizard screen
/// do nothing at all.
fn toggle_settings_transition(
    current: Screen,
    previous: Option<Screen>,
) -> (Screen, Option<Screen>) {
    match current {
        Screen::Wizard => (current, previous),
        Screen::Settings => {
            let previous = previous.filter(|screen| *screen != Screen::Settings);
            (previous.unwrap_or(Screen::Home), previous)
        }
        other => (
            Screen::Settings,
            previous_after_entering_settings(other, previous),
        ),
    }
}

/// Next value of the `showMoreInfo` shortcut toggle: the inverse of
/// the current `buttonSettings.showMoreInfo.toggled` (default true,
/// the same default as the Full-view title gate read in the App body).
fn show_more_info_next(settings: &Value) -> bool {
    !crate::settings::get_tag_toggle(settings, "showMoreInfo", true)
}

/// Next toggle values for the `toggleMinimalMode` shortcut, the
/// composite Angular applies: flip `hideTop`, `hideSidebar`, the
/// ribbon visibility and `showMoreInfo`, and force the tag tray
/// off. `hideRibbon` is the shell's buttonSettings stand-in for
/// Angular `appState.menuHidden` (the same "hide the toolbar row"
/// meaning, kept on the uniform toggle write path). Every read uses
/// the same defaults as the App body, so absent keys start from the
/// visible/normal state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MinimalModeNext {
    hide_top: bool,
    hide_sidebar: bool,
    hide_ribbon: bool,
    show_more_info: bool,
    show_tag_tray: bool,
}

fn minimal_mode_transition(settings: &Value) -> MinimalModeNext {
    MinimalModeNext {
        hide_top: !crate::settings::get_tag_toggle(settings, "hideTop", false),
        hide_sidebar: !crate::settings::get_tag_toggle(settings, "hideSidebar", false),
        hide_ribbon: !crate::settings::get_tag_toggle(settings, "hideRibbon", false),
        show_more_info: show_more_info_next(settings),
        show_tag_tray: false,
    }
}

/// Persist a list of `buttonSettings.<key>.toggled` values in ONE
/// guarded settings edit and mirror the merged settings into the
/// Signal on success. A failed save keeps the old values and is a
/// status note only (the same contract as the other App-side
/// toggles). `save_settings_edit` skips the write when nothing
/// changed, so idempotent requests (e.g. focusOnFile's "enable if
/// off") cost no save.
fn persist_toggle_edits(
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    settings_file: &std::path::Path,
    mut settings: Signal<Value>,
    mut status_note: Signal<String>,
    failure_note: &str,
    edits: &[(&str, bool)],
) {
    match save_settings_edit(snapshot, settings_file, |s| {
        for (key, next) in edits {
            crate::settings::set_tag_toggle_value(s, key, *next);
        }
    }) {
        Ok(merged) => {
            if *settings.read() != merged {
                settings.set(merged);
            }
        }
        Err(error) => status_note.set(format!("{failure_note}: {error}")),
    }
}

/// Whether a keydown is a pure modifier press (Control/Meta/Shift/
/// Alt alone, no other key). An armed shortcut capture must NOT be
/// consumed by one — the modifier press that belongs to the real
/// capture chord is still coming.
fn is_pure_modifier_key(key: &Key) -> bool {
    matches!(key, Key::Control | Key::Meta | Key::Shift | Key::Alt)
}

/// Time-nanos seed for Random-sort reseeding: used for the initial
/// `sort_shuffle_seed` and on every `shuffleGalleryNow` press (the
/// toolbar select in home.rs uses its own equivalent).
fn shuffle_seed_from_time() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

/// Env-gated root-dispatcher trace (fix wave, P2 investigation):
/// when `VHA_KEY_TRACE` names a file, every keydown reaching the
/// root handler appends one decision line there (key, modifiers,
/// composing, capture state, resolution). This separates "the
/// webview never delivered the chord to the page" from "the page
/// handler saw it but did not act" in GUI probes. Inert (one
/// OnceLock env read) when the variable is unset.
static KEY_TRACE_PATH: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

fn trace_root_keydown(line: String) {
    let path = KEY_TRACE_PATH.get_or_init(|| {
        std::env::var("VHA_KEY_TRACE").ok().filter(|value| !value.is_empty())
    });
    if let Some(path) = path {
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(file, "{line}");
        }
    }
}

/// Route one core emission into the shell Signals. Called only from the
/// `use_future` recv loop in the App (Dioxus runtime), which logs and
/// drops channels that [`CoreEvent::from_channel`] does not know.
#[allow(clippy::too_many_arguments)]
fn handle_event(
    event: CoreEvent,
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
    state: &Arc<VhaState>,
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    sink: &Arc<dyn vha_core::EventSink>,
    assets: &Arc<dyn vha_core::AssetAccess>,
    mut face_index: Signal<Value>,
    mut face_model_status: Signal<Value>,
    mut face_person_filter: Signal<String>,
    mut tag_union: Signal<Vec<String>>,
    mut tag_intersection: Signal<Vec<String>>,
    mut tag_exclusion: Signal<Vec<String>>,
    mut batch_mode: Signal<bool>,
    mut tag_selection: Signal<std::collections::HashSet<usize>>,
    mut face_faces: Signal<Value>,
    mut face_faces_person: Signal<String>,
    mut face_download: Signal<Value>,
    mut face_batch_result: Signal<Value>,
    mut face_index_version: Signal<u64>,
    mut transcription_progress: Signal<Option<crate::home::TranscriptionProgress>>,
    mut semantic_progress: Signal<Option<crate::home::SemanticProgress>>,
    mut tagging_progress: Signal<Option<crate::home::SemanticProgress>>,
    mut semantic_index: Signal<Arc<std::collections::HashMap<String, SemanticEntry>>>,
    mut ai_tag_index: Signal<Arc<std::collections::HashMap<String, AiTagEntry>>>,
    mut ai_tag_tokens: Signal<Vec<String>>,
    mut semantic_query: Signal<String>,
    mut similar_target: Signal<Option<String>>,
    mut semantic_embedding: Signal<Option<(String, Arc<Vec<f32>>)>>,
    mut semantic_download: Signal<Value>,
    mut tagging_download: Signal<Value>,
    mut transcript_version: Signal<u64>,
    mut transcript_index: Signal<Arc<std::collections::HashMap<String, String>>>,
    mut transcript_tokens: Signal<Vec<String>>,
    mut extended_properties: Signal<crate::extended_properties::ExtendedPropertiesFile>,
    mut extended_property_tokens: Signal<Vec<String>>,
    mut extended_properties_load_failed: Signal<bool>,
    mut asr_download: Signal<Value>,
    mut photo_viewer_open: Signal<Option<usize>>,
    mut folder_union: Signal<Vec<String>>,
    mut folder_intersection: Signal<Vec<String>>,
    mut folder_exclusion: Signal<Vec<String>>,
    mut file_union: Signal<Vec<String>>,
    mut file_intersection: Signal<Vec<String>>,
    mut file_exclusion: Signal<Vec<String>>,
    mut notes_tokens: Signal<Vec<String>>,
    mut duration_range: Signal<crate::query::RangeState>,
    mut size_range: Signal<crate::query::RangeState>,
    mut times_played_range: Signal<crate::query::RangeState>,
    mut year_range: Signal<crate::query::RangeState>,
    mut resolution_range: Signal<crate::query::RangeState>,
    mut star_range: Signal<crate::query::RangeState>,
    mut connected_sources: Signal<std::collections::HashSet<i64>>,
    mut folder_path: Signal<String>,
    mut screenshots_deleted: Signal<Option<u64>>,
) {
    match event {
        // args: [title, content, details] exactly as core emits them.
        CoreEvent::ShowMsgDialog => {
            error_dialog.set(Some(ErrorDialog {
                title: arg_text(&args, 0),
                content: arg_text(&args, 1),
                details: arg_text(&args, 2),
            }));
        }
        // args: [current, total, stage, ...]
        CoreEvent::ImportProgressUpdate => {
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
        CoreEvent::FinalObjectReturning => {
            let path = arg_text(&args, 1);
            let hub_value = args.into_iter().next();
            let hub_name = hub_value
                .as_ref()
                .and_then(|hub| hub.get("hubName"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            record_hub_opened(snapshot, hub_value.clone(), &path);
            // Query-pipeline hub-scoped state (Task 2): range bounds
            // reset to the Angular pipe-field inits (ruling (d):
            // NOT data-derived) and the connected source set for
            // hide-offline computed from the hub value before it
            // moves into the Signal. A missing hub value yields the
            // empty set.
            let new_ranges = initial_ranges();
            let new_connected = match hub_value.as_ref() {
                Some(hub) => connected_source_set(hub),
                None => std::collections::HashSet::new(),
            };
            // Transcript search index for the incoming hub, built off
            // the UI thread (reading every sidecar can be slow on a big
            // hub) from owned copies taken before the hub value moves
            // into its Signal. `None` means no hub object at all.
            let transcript_index_build = hub_value
                .as_ref()
                .map(|hub| (path.clone(), hub.clone()));
            // Same owned snapshot for the semantic embedding index.
            let semantic_index_build = hub_value
                .as_ref()
                .map(|hub| (path.clone(), hub.clone()));
            // And for the AI tag sidecar index.
            let ai_tag_index_build = hub_value
                .as_ref()
                .map(|hub| (path.clone(), hub.clone()));
            // Same owned snapshot for the extended-properties sidecar
            // (loaded below, after the hub value moves into its Signal).
            let extended_properties_load = hub_value
                .as_ref()
                .map(|hub| (path.clone(), hub.clone()));
            hub_object.set(hub_value);
            if !path.is_empty() {
                hub_path.set(path.clone());
                status_note.set(format!("hub opened: {path}"));
                // appState hub-pointer upkeep (save-on-change):
                // record currentVhaFile/hubName in settings.json the
                // moment a hub opens/creates, exactly like Angular
                // (home.component.ts:779-783). Core's close-save
                // falls back to currentVhaFile when its in-memory
                // current hub is unset. Idempotent: the guarded
                // helper skips the write when nothing changed, and
                // a blocked/failed save only notes the status —
                // opening the hub itself already succeeded. This is
                // local routing only; core never emits a
                // settings-returning for this write, so no loop.
                match save_settings_edit(snapshot, &state.settings_file(), |s| {
                    crate::settings::merge_hub_pointer(s, &path, &hub_name)
                }) {
                    Ok(merged) => {
                        if *settings.read() != merged {
                            settings.set(merged);
                        }
                    }
                    Err(error) => {
                        status_note.set(format!(
                            "hub opened: {path} (settings hub pointer not saved: {error})"
                        ));
                    }
                }
            }
            // Face state is hub-scoped: clear every face Signal (and
            // the App-owned person filter) so a stale payload from
            // the previous hub can never resurrect its persons, then
            // request the new hub's index + model status through the
            // sink (loopback; dispatched to the core handlers by the
            // face-get-* arms below, mirroring Tauri's ipc.rs
            // channel mapping). The replies arrive afterwards on
            // face-index-returning / face-model-status-returning and
            // repopulate the Signals.
            face_index.set(Value::Null);
            face_model_status.set(Value::Null);
            face_faces.set(Value::Null);
            face_faces_person.set(String::new());
            face_download.set(Value::Null);
            face_batch_result.set(Value::Null);
            face_person_filter.set(String::new());
            // Tag filter/batch state is hub-scoped too: clear the
            // three filter sets, batch mode, and the batch selection
            // alongside the person filter (recorded deviation:
            // Angular keeps tag filters across hub open; the Dioxus
            // shell clears them like the person filter).
            tag_union.set(Vec::new());
            tag_intersection.set(Vec::new());
            tag_exclusion.set(Vec::new());
            batch_mode.set(false);
            tag_selection.set(std::collections::HashSet::new());
            // Query token sets are hub-scoped too (cleared like the
            // tag sets); the six range bounds re-initialize to the
            // pipe-field inits (computed above) and the
            // connected-source set refreshes for hide-offline. The
            // search-variant strings (magic/regex/fuzzy/startsWith)
            // deliberately survive a hub switch, like the main
            // search query.
            folder_union.set(Vec::new());
            folder_intersection.set(Vec::new());
            folder_exclusion.set(Vec::new());
            file_union.set(Vec::new());
            file_intersection.set(Vec::new());
            file_exclusion.set(Vec::new());
            notes_tokens.set(Vec::new());
            // Transcript state is hub-scoped too: the filter tokens clear
            // and the search index rebuilds from the new hub's sidecars on
            // a background thread. A failed index load leaves an empty
            // index and says so in the status note (replacing the "hub
            // opened" line on purpose); a build whose hub was replaced
            // meanwhile is dropped by the path check.
            transcript_tokens.set(Vec::new());
            match transcript_index_build {
                Some((index_path, index_hub)) => {
                    transcript_index.set(Arc::new(std::collections::HashMap::new()));
                    let path_for_task = index_path.clone();
                    let (tx, rx) = tokio::sync::oneshot::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(crate::home::transcript_index_for(
                            &index_path,
                            &index_hub,
                        ));
                    });
                    let mut index_signal = transcript_index;
                    let mut status_signal = status_note;
                    let hub_path_signal = hub_path;
                    spawn(async move {
                        let Ok(result) = rx.await else { return };
                        if *hub_path_signal.read() != path_for_task {
                            return;
                        }
                        match result {
                            Ok(index) => index_signal.set(Arc::new(index)),
                            Err(error) => status_signal.set(t_args(
                                "app.transcriptIndexLoadFailed",
                                &[("error", &error)],
                            )),
                        }
                    });
                }
                None => transcript_index.set(Arc::new(std::collections::HashMap::new())),
            }
            // Semantic embedding index for the incoming hub, built off
            // the UI thread exactly like the transcript index above
            // (reading every sidecar can be slow on a big hub). A build
            // whose hub was replaced meanwhile is dropped by the path
            // check; a failed build leaves an empty index and says so.
            match semantic_index_build {
                Some((index_path, index_hub)) => {
                    semantic_index.set(Arc::new(std::collections::HashMap::new()));
                    let path_for_task = index_path.clone();
                    let (tx, rx) = tokio::sync::oneshot::channel();
                    std::thread::spawn(move || {
                        let _ = tx.send(crate::home::semantic_index_for(
                            &index_path,
                            &index_hub,
                        ));
                    });
                    let mut index_signal = semantic_index;
                    let mut status_signal = status_note;
                    let hub_path_signal = hub_path;
                    spawn(async move {
                        let Ok(result) = rx.await else { return };
                        if *hub_path_signal.read() != path_for_task {
                            return;
                        }
                        match result {
                            Ok(index) => index_signal.set(Arc::new(index)),
                            Err(error) => status_signal.set(t_args(
                                "app.semanticIndexLoadFailed",
                                &[("error", &error)],
                            )),
                        }
                    });
                }
                None => semantic_index.set(Arc::new(std::collections::HashMap::new())),
            }
            // AI tag sidecar index for the incoming hub, built off the UI
            // thread like the two indexes above. The AI tag name filter is
            // hub-scoped and clears with the switch; a failed build leaves
            // an empty index and says so.
            ai_tag_tokens.set(Vec::new());
            match ai_tag_index_build {
                Some((index_path, index_hub)) => {
                    ai_tag_index.set(Arc::new(std::collections::HashMap::new()));
                    let path_for_task = index_path.clone();
                    let (tx, rx) = tokio::sync::oneshot::channel();
                    std::thread::spawn(move || {
                        let result = match crate::home::hub_asset_folder(&index_path, &index_hub) {
                            Some(asset_folder) => vha_core::ai_tags::build_ai_tag_index(&asset_folder),
                            None => Ok(std::collections::HashMap::new()),
                        };
                        let _ = tx.send(result);
                    });
                    let mut index_signal = ai_tag_index;
                    let mut status_signal = status_note;
                    let hub_path_signal = hub_path;
                    spawn(async move {
                        let Ok(result) = rx.await else { return };
                        if *hub_path_signal.read() != path_for_task {
                            return;
                        }
                        match result {
                            Ok(index) => index_signal.set(Arc::new(index)),
                            Err(error) => status_signal.set(t_args(
                                "app.aiTagIndexLoadFailed",
                                &[("error", &error)],
                            )),
                        }
                    });
                }
                None => ai_tag_index.set(Arc::new(std::collections::HashMap::new())),
            }
            // Extended properties are hub-scoped like the transcript
            // index: the filter tokens clear and the sidecar reloads from
            // the incoming hub's asset folder. A corrupt sidecar leaves an
            // empty in-memory file, sets the load-failed flag that blocks
            // every save (never overwrite the user's data) and says so in
            // the status note.
            extended_property_tokens.set(Vec::new());
            let extended_load = extended_properties_load
                .as_ref()
                .and_then(|(load_path, load_hub)| {
                    crate::home::hub_asset_folder(load_path, load_hub)
                        .map(|asset_folder| crate::extended_properties::load(&asset_folder))
                });
            match extended_load {
                Some(Ok(file)) => {
                    extended_properties.set(file);
                    extended_properties_load_failed.set(false);
                }
                Some(Err(error)) => {
                    extended_properties
                        .set(crate::extended_properties::ExtendedPropertiesFile::default());
                    extended_properties_load_failed.set(true);
                    status_note.set(t_args(
                        "app.extendedPropsLoadFailed",
                        &[("error", &error.to_string())],
                    ));
                }
                None => {
                    extended_properties
                        .set(crate::extended_properties::ExtendedPropertiesFile::default());
                    extended_properties_load_failed.set(false);
                }
            }
            duration_range.set(new_ranges[0]);
            size_range.set(new_ranges[1]);
            times_played_range.set(new_ranges[2]);
            year_range.set(new_ranges[3]);
            resolution_range.set(new_ranges[4]);
            star_range.set(new_ranges[5]);
            connected_sources.set(new_connected);
            // Photo viewer state is hub-scoped too: a position from
            // the previous hub must never resolve against the new
            // hub's photos (Task 2 render validation is the second
            // belt; this clear is the first).
            photo_viewer_open.set(None);
            // A running transcription belongs to the previous hub:
            // the worker stops on the generation change, and its
            // progress row must not survive the switch.
            transcription_progress.set(None);
            // Same for a semantic index run, and the query state
            // (text, similar target, cached embedding) is hub-scoped.
            semantic_progress.set(None);
            tagging_progress.set(None);
            semantic_query.set(String::new());
            similar_target.set(None);
            semantic_embedding.set(None);
            // Folder navigation path is hub-scoped too (Slice 8):
            // a stale prefix from the previous hub would filter the
            // new grid to an empty folder view. Cleared here on
            // every hub open/create; also cleared when showFolders
            // toggles off (home.rs toolbar handler).
            folder_path.set(String::new());
            // The thumbnail-cleanup count is hub-scoped too: it
            // reports deletions of the previous hub's generated
            // media, so a newly opened hub starts without a stale
            // number (the notice's screen lifetime is handled by the
            // App effect that clears it when Statistics is left).
            screenshots_deleted.set(None);
            // Bump the payload version so any mounted Persons view
            // resets its two-click arms against the cleared index.
            let mut version = face_index_version.write();
            *version += 1;
            sink.emit("face-get-index", vec![]);
            sink.emit("face-get-model-status", vec![]);
            screen.set(Screen::Home);
        }
        // Core emits this (no args) when the wizard hub name already
        // exists; its own show-msg-dialog accompanies it. Angular
        // resets importStage='done' (home.component.ts:508-512),
        // re-enabling Create — mirror that here.
        CoreEvent::PleaseFixHubName => {
            importing.set(false);
            status_note.set("hub already exists: please choose a different name".to_string());
        }
        // Core emits this (no args) when a hub open failed and it
        // already showed the error dialog (open_hub_with_feedback_path
        // sends show-msg-dialog right before this). The shell only
        // follows the wizard fallback so the user can create or pick
        // another hub; an extra dialog here would stack a second one
        // on top of core's.
        CoreEvent::PleaseOpenWizard => {
            screen.set(Screen::Wizard);
        }
        // Fires once per connected source right after
        // `final-object-returning` on hub open. No UI action this
        // task beyond a status note; never an error.
        CoreEvent::DirectoryNowConnected => {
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
        CoreEvent::NewVideoMeta => {
            if let Some(element) = args.into_iter().next() {
                let mut token = None;
                {
                    let mut hub_guard = hub_object.write();
                    if let Some(hub) = hub_guard.as_mut() {
                        if append_media_element(hub, element) {
                            // Mirror the accumulation into the close
                            // snapshot (debounced save scheduled ~2s
                            // after the last accumulation; close/flush
                            // remain authoritative) so Task 7's
                            // close-save sees every scanned element.
                            token = Some(record_hub_mutation(snapshot, hub));
                        }
                    }
                }
                if let Some(token) = token {
                    let snapshot_for_save = snapshot.clone();
                    let mut status_note_for_save = status_note;
                    spawn(async move {
                        tokio::time::sleep(HUB_SAVE_DEBOUNCE).await;
                        match flush_pending_scan_save(&snapshot_for_save, token) {
                            ScanSaveOutcome::Failed(e) => {
                                status_note_for_save
                                    .set(format!("scan results not saved yet: {e}"))
                            }
                            _ => {}
                        }
                    });
                }
            }
        }
        // Emitted by core open handlers when the media file (or the
        // preferred player) cannot be started.
        CoreEvent::FileNotFound => {
            error_dialog.set(Some(ErrorDialog {
                title: t("common.error"),
                content: t("app.fileNotFound"),
                details: "The media file could not be found or opened.".to_string(),
            }));
        }
        // args: [settingsObject, locale]; the settings object replaces
        // the startup-loaded settings Signal (and its snapshot mirror).
        // Nothing in core emits this for the shell's own local saves,
        // so there is no save loop.
        CoreEvent::SettingsReturning => {
            if let Some(value) = args.into_iter().next() {
                if let Ok(mut snap) = snapshot.lock() {
                    snap.settings = value.clone();
                }
                settings.set(value);
            }
        }
        // args: [payload]; the last slim face-index payload wins.
        // The detected-faces viewer cache (face_faces) is
        // deliberately NOT cleared here (spec amendment): indices
        // refresh it via face-person-faces-returning, which core
        // emits after the index (e.g. face-set-face-excluded).
        CoreEvent::FaceIndexReturning => {
            face_index.set(args.into_iter().next().unwrap_or(Value::Null));
            // Payload-version bump (Persons two-click arm resets key
            // off this; see persons.rs PersonsView).
            let mut version = face_index_version.write();
            *version += 1;
        }
        // args: [summary]; one batch mode finished (learn / assign /
        // cleanup). The Persons view shows the counts and clears its
        // pending state.
        CoreEvent::FaceBatchResult => {
            face_batch_result.set(args.into_iter().next().unwrap_or(Value::Null));
        }
        // args: [status]
        CoreEvent::FaceModelStatusReturning => {
            face_model_status.set(args.into_iter().next().unwrap_or(Value::Null));
        }
        // args: [personId, faces[]]
        CoreEvent::FacePersonFacesReturning => {
            let person_id = arg_text(&args, 0);
            let faces = args.into_iter().nth(1).unwrap_or(Value::Null);
            face_faces_person.set(person_id);
            face_faces.set(faces);
        }
        // args: [progress]
        CoreEvent::FaceDownloadProgress => {
            let payload = args.into_iter().next().unwrap_or(Value::Null);
            // Face packs, the speech model and the semantic embedding
            // model share this channel; each non-face pack feeds its own
            // settings section.
            if crate::settings::is_asr_download(&payload) {
                asr_download.set(payload);
            } else if crate::settings::is_semantic_download(&payload) {
                semantic_download.set(payload);
            } else if crate::settings::is_tagging_download(&payload) {
                tagging_download.set(payload);
            } else {
                face_download.set(payload);
            }
        }
        // args: [done, total, fileName]; the item at `done` is starting.
        CoreEvent::TranscriptionProgress => {
            let progress = transcription_progress.read().clone();
            transcription_progress.set(crate::home::transcription_event_applied(
                &progress,
                &crate::home::TranscriptionEvent::Started {
                    done: arg_u64(&args, 0),
                    total: arg_u64(&args, 1),
                    file_name: arg_text(&args, 2),
                },
            ));
        }
        // args: [hash]; one queued video finished and its sidecar is
        // saved. Bumping the version reloads the details-pane viewer,
        // and the hash's search-index entry refreshes so the transcript
        // filter and Magic search see the new text without a reopen.
        CoreEvent::TranscriptionDone => {
            {
                let mut version = transcript_version.write();
                *version += 1;
            }
            let hash = arg_text(&args, 0);
            if !hash.is_empty() {
                let hub_now = hub_object.read().clone();
                if let Some(hub) = hub_now {
                    let hub_path_now = hub_path.read().clone();
                    let mut index = transcript_index.write();
                    crate::home::refresh_transcript_index(
                        Arc::make_mut(&mut index),
                        &hub_path_now,
                        &hub,
                        &hash,
                    );
                }
            }
            let progress = transcription_progress.read().clone();
            let next = crate::home::transcription_event_applied(
                &progress,
                &crate::home::TranscriptionEvent::ItemDone,
            );
            if next.is_none() && progress.is_some() {
                status_note.set(t("app.transcriptionDone"));
            }
            transcription_progress.set(next);
        }
        // args: [hash, message]; the queue continues with the next
        // video, so only the row/status are updated. An empty hash is a
        // run-level abort (cancel or hub switch): no video owns it, so
        // the progress row is cleared instead of stepped.
        CoreEvent::TranscriptionError => {
            let hash = arg_text(&args, 0);
            let message = arg_text(&args, 1);
            if hash.is_empty() {
                status_note.set(message);
            } else {
                status_note.set(t_args(
                    "app.transcriptionFailed",
                    &[("hash", &hash), ("message", &message)],
                ));
            }
            let progress = transcription_progress.read().clone();
            transcription_progress.set(crate::home::transcription_event_applied(
                &progress,
                &crate::home::TranscriptionEvent::Error { hash },
            ));
        }
        // args: [done, total, fileName]; the item at `done` is starting.
        CoreEvent::SemanticProgress => {
            let progress = semantic_progress.read().clone();
            semantic_progress.set(crate::home::semantic_event_applied(
                &progress,
                &crate::home::SemanticEvent::Started {
                    done: arg_u64(&args, 0),
                    total: arg_u64(&args, 1),
                    file_name: arg_text(&args, 2),
                },
            ));
        }
        // args: [hash]; one thumbnail's embedding was saved.
        CoreEvent::SemanticDone => {
            let hash = arg_text(&args, 0);
            if !hash.is_empty() {
                let hub_now = hub_object.read().clone();
                if let Some(hub) = hub_now {
                    let hub_path_now = hub_path.read().clone();
                    let mut index = semantic_index.write();
                    crate::home::refresh_semantic_index(
                        Arc::make_mut(&mut index),
                        &hub_path_now,
                        &hub,
                        &hash,
                    );
                }
            }
            let progress = semantic_progress.read().clone();
            let next = crate::home::semantic_event_applied(
                &progress,
                &crate::home::SemanticEvent::ItemDone,
            );
            if next.is_none() && progress.is_some() {
                status_note.set(t("app.semanticDone"));
            }
            semantic_progress.set(next);
        }
        // args: [hash, message]; the queue continues with the next
        // item, so only the row/status are updated. An empty hash is a
        // run-level abort (cancel or hub switch): no item owns it, so
        // the progress row is cleared instead of stepped.
        CoreEvent::SemanticError => {
            let hash = arg_text(&args, 0);
            let message = arg_text(&args, 1);
            if hash.is_empty() {
                status_note.set(message);
            } else {
                status_note.set(t_args(
                    "app.semanticFailed",
                    &[("hash", &hash), ("message", &message)],
                ));
            }
            let progress = semantic_progress.read().clone();
            semantic_progress.set(crate::home::semantic_event_applied(
                &progress,
                &crate::home::SemanticEvent::Error { hash },
            ));
        }
        // args: [done, total, fileName]; the item at `done` is starting.
        // The tagging row shares the queue-progress shape with the
        // semantic row; its own UI and label arrive with the tagging
        // slice.
        CoreEvent::TaggingProgress => {
            let progress = tagging_progress.read().clone();
            tagging_progress.set(crate::home::semantic_event_applied(
                &progress,
                &crate::home::SemanticEvent::Started {
                    done: arg_u64(&args, 0),
                    total: arg_u64(&args, 1),
                    file_name: arg_text(&args, 2),
                },
            ));
        }
        // args: [hash]; one thumbnail's AI tags were saved. The hash's index
        // entry reloads so the chips update without a hub reopen.
        CoreEvent::TaggingDone => {
            let hash = arg_text(&args, 0);
            if !hash.is_empty() {
                let hub_now = hub_object.read().clone();
                if let Some(hub) = hub_now {
                    let hub_path_now = hub_path.read().clone();
                    let mut index = ai_tag_index.write();
                    crate::home::refresh_ai_tag_index(
                        Arc::make_mut(&mut index),
                        &hub_path_now,
                        &hub,
                        &hash,
                    );
                }
            }
            let progress = tagging_progress.read().clone();
            tagging_progress.set(crate::home::semantic_event_applied(
                &progress,
                &crate::home::SemanticEvent::ItemDone,
            ));
        }
        // args: [hash, message]; an item error only steps the row (the
        // tagging UI slice surfaces its message). An empty hash is a
        // run-level abort (cancel or hub switch): no item owns the row,
        // so it is cleared and the message shown.
        CoreEvent::TaggingError => {
            let hash = arg_text(&args, 0);
            if hash.is_empty() {
                status_note.set(arg_text(&args, 1));
            }
            let progress = tagging_progress.read().clone();
            tagging_progress.set(crate::home::semantic_event_applied(
                &progress,
                &crate::home::SemanticEvent::Error { hash },
            ));
        }
        // Core notifies a completed scan (face_infer worker) with no
        // args; re-request the index through the sink like Angular's
        // FaceService handler.
        CoreEvent::FaceIndexUpdated => {
            sink.emit("face-get-index", vec![]);
        }
        // Sink loopback dispatch for face requests: the desktop has
        // no IPC dispatcher distinct from this recv loop (unlike
        // Tauri's ipc_send), so UI-side requests emitted through the
        // sink land here and are forwarded to the core handlers
        // with the same (state, sink) shape — verified in
        // handlers.rs: face_get_index(state, sink) and
        // face_model_status(state, sink) take no args. Their replies
        // re-enter above as *-returning channels. Errors here only
        // mean no reply is queued; the cleared/previous Signals
        // stand.
        CoreEvent::FaceGetIndex => {
            let _ = vha_core::handlers::face_get_index(state, sink);
        }
        CoreEvent::FaceGetModelStatus => {
            let _ = vha_core::handlers::face_model_status(state, sink);
        }
        // Warm open (Phase 4 Task 3): core `handle_external_hub_path`
        // emits this channel (args: [path]) when the frontend is
        // ready — the single-instance pipe thread calls it directly
        // (see `single_instance.rs`). The channel was designed for
        // the Angular listener (`loadThisVhaFile`, a save-and-load
        // flow) and this bridge previously dropped it as unhandled,
        // so simply routing the pipe here opened nothing. The open
        // therefore happens directly in this bridge context: flush
        // the previous (possibly dirty) hub first, exactly like the
        // header open button, then core `open_hub_with_feedback`
        // (its error dialog arrives back through this loop; the
        // shell only records the status note). The not-ready branch
        // never reaches here: core stashes the path and the
        // cold-open future pulls it at startup.
        CoreEvent::OpenHubFileFromOs => {
            let path = arg_text(&args, 0);
            if !path.is_empty() {
                if let Err(error) = crate::close_state::flush_previous_hub_before_open(
                    snapshot, state, sink,
                ) {
                    status_note.set(format!(
                        "hub open aborted: previous hub could not be saved: {error}"
                    ));
                } else if let Err(error) = vha_core::handlers::open_hub_with_feedback(
                    state,
                    sink,
                    &**assets,
                    vec![Value::String(path)],
                ) {
                    status_note.set(format!("hub open failed: {error}"));
                }
            }
        }
        // Core `rename_media_file` reply (handlers.rs): args
        // [index, success, renameTo, oldFileName, errMsg?] where
        // errMsg is null on success. The handler is called
        // handler-direct from the metadata callback below; its emit
        // travels the loopback ChannelSink back into this recv loop,
        // which is the only path that updates the hub element. On
        // success the element's fileName/cleanName update (only when
        // the stored fileName still equals oldFileName, Angular
        // `replaceFileNameInFinalArray`) and the hub saves once; on
        // failure the element is untouched and the error note carries
        // the core errMsg (a RIGHTCLICK.* localization key).
        CoreEvent::RenameFileResponse => {
            let image_index = match args.get(0) {
                Some(Value::Number(number)) => {
                    number.as_u64().map(|value| value as usize)
                }
                Some(Value::String(text)) => text.trim().parse::<usize>().ok(),
                _ => None,
            };
            let success = args.get(1).and_then(Value::as_bool).unwrap_or(false);
            let rename_to = arg_text(&args, 2);
            let old_file_name = arg_text(&args, 3);
            let err_msg = args
                .get(4)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            if success {
                if let Some(image_index) = image_index {
                    let mut updated = hub_object.read().clone();
                    let applied = updated.as_mut().is_some_and(|hub| {
                        crate::home::apply_rename_success(
                            hub,
                            image_index,
                            &rename_to,
                            &old_file_name,
                        )
                    });
                    if applied {
                        let updated = updated.expect("applied implies a hub value");
                        hub_object.set(Some(updated.clone()));
                        if hub_path.read().is_empty() {
                            record_hub_mutation(snapshot, &updated);
                            status_note.set(
                                "rename: no hub path recorded; change not saved"
                                    .to_string(),
                            );
                        } else if let Err(error) = save_hub_object(snapshot, &updated)
                        {
                            error_dialog.set(Some(ErrorDialog {
                                title: t("common.error"),
                                content: t("app.saveHubFailed"),
                                details: error.clone(),
                            }));
                            status_note.set(format!(
                                "rename: save failed (change visible but unsaved): {error}"
                            ));
                        } else {
                            status_note.set(format!(
                                "renamed: {old_file_name} -> {rename_to}"
                            ));
                        }
                    }
                }
            } else if err_msg.is_empty() {
                status_note.set(format!("rename failed: {old_file_name}"));
            } else {
                status_note.set(format!("rename failed: {err_msg}"));
            }
        }
        // Core `delete_media_file` success (handlers.rs emits the
        // element): flag it `deleted: true` in place (never splice -
        // every index-based state stays valid; `map_images` filters
        // it), drop it from the batch selection, and save the hub so
        // the removal survives a restart (`hub::save` drops deleted
        // elements from disk).
        CoreEvent::FileDeleted => {
            if let Some(item) = args.into_iter().next() {
                let file_name = item
                    .get("fileName")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let mut updated = hub_object.read().clone();
                let marked = updated.as_mut().and_then(|hub| {
                    let images = hub.get("images")?.as_array()?;
                    let index = find_media_index(images, &item)?;
                    crate::home::mark_deleted(hub, index).then_some(index)
                });
                if let Some(index) = marked {
                    tag_selection.write().remove(&index);
                    let updated = updated.expect("marked implies a hub value");
                    hub_object.set(Some(updated.clone()));
                    if hub_path.read().is_empty() {
                        record_hub_mutation(snapshot, &updated);
                        status_note
                            .set("delete: no hub path recorded; change not saved".to_string());
                    } else {
                        // Core emits one file-deleted per file, so a
                        // multi-file delete would save the whole hub
                        // once per file. Mirror the mutated hub into
                        // the close snapshot like a scan accumulation
                        // and let one debounced flush cover the burst:
                        // same hub path, same `hub::save`, one write.
                        // Close/flush paths stay authoritative. On a
                        // failed flush the snapshot keeps this hub
                        // object with dirty=true, so the close save
                        // retries the same visible-but-unsaved change
                        // (identical contract to a failed
                        // `save_hub_object`) and the error is shown
                        // when the flush runs, not per event.
                        let token = record_hub_mutation(snapshot, &updated);
                        let snapshot_for_save = snapshot.clone();
                        let mut status_note_for_save = status_note;
                        let mut error_dialog_for_save = error_dialog;
                        spawn(async move {
                            tokio::time::sleep(HUB_SAVE_DEBOUNCE).await;
                            if let ScanSaveOutcome::Failed(error) =
                                flush_pending_scan_save(&snapshot_for_save, token)
                            {
                                error_dialog_for_save.set(Some(ErrorDialog {
                                    title: t("common.error"),
                                    content: t("app.saveHubFailed"),
                                    details: error.clone(),
                                }));
                                status_note_for_save.set(format!(
                                    "delete: save failed (change visible but unsaved): {error}"
                                ));
                            }
                        });
                        // The in-memory grid already dropped the item,
                        // so the confirmation shows immediately; a
                        // flush failure replaces it with the error
                        // note above. A failed trash in the same
                        // confirmation may already have set an
                        // actionable error note; the success event for
                        // a sibling item must not overwrite it.
                        let keep_error =
                            status_note.read().starts_with(&t("home.delete.failedPrefix"));
                        if !keep_error {
                            status_note.set(format!("deleted: {file_name}"));
                        }
                    }
                }
            }
        }
        // Core `replace_thumbnail` completion (handlers.rs emits
        // with no args from its worker thread through the sink):
        // bump the media epoch so thumbnails re-request with the
        // replaced pixels. No hub JSON changes for this action.
        CoreEvent::ThumbnailReplaced => {
            let mut epoch = media_epoch.write();
            *epoch += 1;
            status_note.set("thumbnail replaced".to_string());
        }
        // args: [count]. Core's old-thumbnail sweep
        // (`clean_old_thumbnails`) emits how many generated media
        // files it deleted because their hash is no longer in the
        // hub. Statistics shows it as a notice; the value is kept
        // until the user has seen it (the App-side screen effect
        // clears it when Statistics is left) or the hub changes,
        // because the sweep runs in the background and may finish on
        // another screen - clearing immediately would hide the
        // number before anyone reads it.
        CoreEvent::NumberOfScreenshotsDeleted => {
            if let Some(count) = args.first().and_then(Value::as_u64) {
                screenshots_deleted.set(Some(count));
            }
        }
        // Scan bookkeeping with no shell-side action yet: kept as
        // explicit no-ops (with the old dropped-channel log) so the
        // exhaustive match stays the single list of routed channels.
        CoreEvent::StartedWatchingThisDir | CoreEvent::AllFilesFoundInDir => {
            eprintln!(
                "vha-desktop: unhandled event channel '{}' (dropped)",
                event.channel_name()
            );
        }
    }
}

/// Position of one hub `images` index within the photo list
/// (`home::photo_indices`), or None when the index is not a
/// (non-deleted) photo. This is the value `open_hub_item`'s photo
/// branch stores in `photo_viewer_open` (Task 2 renders the
/// overlay from it).
fn photo_viewer_position(images: &Value, image_index: usize) -> Option<usize> {
    crate::home::photo_indices(images)
        .iter()
        .position(|&index| index == image_index)
}

/// Initial range-filter bounds, in the order
/// `[duration, size, timesPlayed, year, resolution, star]`.
/// Controller ruling (d) (Task 3): first-enable bounds are the
/// Angular pipe-field inits, NOT data-derived bounds (Task 2's
/// hub-data init is reverted): duration `{0, ∞}`, size `{0, ∞}`,
/// timesPlayed `{-1, ∞}`, year `{0, ∞}`, resolution `{0, 4}`,
/// star `{0, 6}` (Angular `home.component.ts` field inits;
/// timesPlayed's `-1` lets zero-play items pass the strict
/// `v > left` test on first enable). Called on hub open
/// (`final-object-returning`), at App init, and by
/// `clearAllFilters`. The Task 1 `duration_bounds` outlier-cutoff
/// helper is retained in `query.rs` but no longer used here.
fn initial_ranges() -> [crate::query::RangeState; 6] {
    use crate::query::RangeState;
    [
        RangeState {
            left: 0.0,
            right: f64::INFINITY,
        },
        RangeState {
            left: 0.0,
            right: f64::INFINITY,
        },
        RangeState {
            left: -1.0,
            right: f64::INFINITY,
        },
        RangeState {
            left: 0.0,
            right: f64::INFINITY,
        },
        RangeState {
            left: 0.0,
            right: 4.0,
        },
        RangeState {
            left: 0.0,
            right: 6.0,
        },
    ]
}

/// Initial `show_folders` Signal value from the startup settings:
/// `buttonSettings.showFolders.toggled`, default false when
/// absent/non-bool (Angular `settings-buttons.ts` default).
fn initial_show_folders(settings: &Value) -> bool {
    crate::settings::get_tag_toggle(settings, "showFolders", false)
}

/// JSON-safe stored range bound: serde_json writes non-finite floats
/// as `null`, which no longer loads back as a number, so a smart bin
/// clamps the open-ended `±∞` pipe-field bounds to the largest finite
/// f64 on save.
fn clamp_range_bound(value: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(f64::MIN, f64::MAX)
    }
}

/// Stored form of one range filter (`RangeState` -> `RangeSnapshot`),
/// clamped so the JSON round trip survives (see
/// [`clamp_range_bound`]).
fn range_snapshot(range: crate::query::RangeState) -> RangeSnapshot {
    RangeSnapshot {
        left: clamp_range_bound(range.left),
        right: clamp_range_bound(range.right),
    }
}

/// In-memory form of one stored range: the clamped maximum maps back
/// to `∞` (and the minimum to `-∞`), so an open-ended saved range
/// stays open-ended. A NaN bound (only possible from a hand-built
/// snapshot) reads as 0.
fn range_state(snapshot: RangeSnapshot) -> crate::query::RangeState {
    fn restore(value: f64) -> f64 {
        if value == f64::MAX {
            f64::INFINITY
        } else if value == f64::MIN {
            f64::NEG_INFINITY
        } else if value.is_nan() {
            0.0
        } else {
            value
        }
    }
    crate::query::RangeState {
        left: restore(snapshot.left),
        right: restore(snapshot.right),
    }
}

/// Setting string of a duplicate mode for a smart bin (the panel always
/// has one of the three modes selected, so `""` is never produced).
fn dup_mode_setting(mode: crate::query::DupMode) -> &'static str {
    match mode {
        crate::query::DupMode::Length => "length",
        crate::query::DupMode::Size => "size",
        crate::query::DupMode::Hash => "hash",
    }
}

/// Duplicate mode from a stored smart bin string; empty or unknown
/// values fall back to the length mode (the panel default).
fn dup_mode_from_setting(value: &str) -> crate::query::DupMode {
    match value {
        "size" => crate::query::DupMode::Size,
        "hash" => crate::query::DupMode::Hash,
        _ => crate::query::DupMode::Length,
    }
}

/// The `buttonSettings` toggles a smart bin restores, as `(key, value)`
/// pairs for one guarded settings edit: the two only-views plus the six
/// range filters.
fn smart_bin_settings_toggles(filter: &FilterSnapshot) -> [(&'static str, bool); 8] {
    [
        ("showOnlyFavorites", filter.show_only_favorites),
        ("showOnlyPlaylist", filter.show_only_playlist),
        ("durationFilter", filter.range_enabled.duration),
        ("sizeFilter", filter.range_enabled.size),
        ("timesPlayedFilter", filter.range_enabled.times_played),
        ("yearFilter", filter.range_enabled.year),
        ("resolutionFilter", filter.range_enabled.resolution),
        ("starFilter", filter.range_enabled.star),
    ]
}

/// Start a transcription run and mirror it in the header: the progress
/// row appears as soon as the job is queued (the `transcription-*`
/// events update it later), or the status note carries the failure.
fn start_transcription_run(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    engine: &Arc<Mutex<vha_core::transcription::TranscriptionEngine>>,
    model_dir: &std::path::Path,
    language: &str,
    paths: Vec<(String, std::path::PathBuf)>,
    progress: &mut Signal<Option<crate::home::TranscriptionProgress>>,
    status: &mut Signal<String>,
) {
    let total = paths.len() as u64;
    match vha_core::transcription::start_transcription_job(
        state, sink, engine, model_dir, language, paths,
    ) {
        Ok(()) => {
            status.set(t("app.transcriptionStarted"));
            progress.set(Some(crate::home::TranscriptionProgress {
                done: 0,
                total,
                file_name: String::new(),
            }));
        }
        Err(error) => status.set(t_args(
            "app.transcriptionStartFailed",
            &[("error", &error)],
        )),
    }
}

/// Start a semantic index run and mirror it in the header: the progress
/// row appears as soon as the job is queued (the `semantic-*` events
/// update it later), or the status note carries the failure.
fn start_semantic_run(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    engine: &Arc<Mutex<SemanticEngine>>,
    asset_dir: std::path::PathBuf,
    queue: Vec<(String, std::path::PathBuf)>,
    progress: &mut Signal<Option<crate::home::SemanticProgress>>,
    status: &mut Signal<String>,
) {
    let total = queue.len() as u64;
    match vha_core::semantic::start_semantic_index_job(state, sink, engine, asset_dir, queue) {
        Ok(()) => {
            status.set(t("app.semanticStarted"));
            progress.set(Some(crate::home::SemanticProgress {
                done: 0,
                total,
                file_name: String::new(),
            }));
        }
        Err(error) => status.set(t_args("app.semanticStartFailed", &[("error", &error)])),
    }
}

/// Start loading the semantic embedding engine off the UI thread and run
/// `on_ready` in the UI task once it is cached. The model files are
/// checked first: a missing model is a clear status note, never a load
/// attempt. Returns false when no load was started.
fn start_semantic_engine_load(
    cache: Arc<Mutex<Option<Arc<Mutex<SemanticEngine>>>>>,
    mut loading: Signal<crate::home::EngineLoadState>,
    settings: Signal<Value>,
    mut status: Signal<String>,
    on_ready: impl FnOnce(Arc<Mutex<SemanticEngine>>) + 'static,
) -> bool {
    let model_dir = match vha_core::model_download::semantic_model_dir() {
        Ok(dir) => dir,
        Err(error) => {
            status.set(t_args(
                "app.semanticModelDirUnknown",
                &[("error", &error.to_string())],
            ));
            return false;
        }
    };
    let missing: Vec<&str> = vha_core::model_download::semantic_model_files()
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| !vha_core::model_download::model_file_ready(&model_dir.join(name)))
        .collect();
    if !missing.is_empty() {
        status.set(t_args(
            "app.semanticModelMissing",
            &[("files", &missing.join("、"))],
        ));
        return false;
    }
    let (next_state, click) = crate::home::engine_click(*loading.read());
    if click == crate::home::EngineClick::AlreadyLoading {
        status.set(t("app.semanticLoadingModel"));
        return false;
    }
    loading.set(next_state);
    status.set(t("app.semanticLoadingModelShort"));
    let provider_settings = settings.read().clone();
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let result = SemanticEngine::load_from_settings(&model_dir, &provider_settings);
        let _ = tx.send(result);
    });
    spawn(async move {
        let loaded = match rx.await {
            Ok(Ok(engine)) => Some(engine),
            Ok(Err(error)) => {
                status.set(t_args("app.semanticError", &[("error", &error)]));
                None
            }
            Err(_) => {
                status.set(
                    t("app.semanticLoadResultMissing"),
                );
                None
            }
        };
        let Some(loaded) = loaded else {
            loading.set(crate::home::engine_load_finished(
                crate::home::EngineLoadState::Loading,
                false,
            ));
            return;
        };
        let engine = Arc::new(Mutex::new(loaded));
        match cache.lock() {
            Ok(mut slot) => *slot = Some(engine.clone()),
            Err(_) => {
                status.set(t("app.semanticEngineUnavailable"));
                loading.set(crate::home::engine_load_finished(
                    crate::home::EngineLoadState::Loading,
                    false,
                ));
                return;
            }
        }
        loading.set(crate::home::engine_load_finished(
            crate::home::EngineLoadState::Loading,
            true,
        ));
        on_ready(engine);
    });
    true
}

/// Start loading the AI tagging engine off the UI thread and run
/// `on_ready` in the UI task once it is cached. The model files of the
/// selected model are checked first: a missing model is a clear status
/// note, never a load attempt. Returns false when no load was started.
fn start_tagging_engine_load(
    cache: Arc<Mutex<Option<(String, Arc<Mutex<TaggingEngine>>)>>>,
    mut loading: Signal<crate::home::EngineLoadState>,
    settings: Signal<Value>,
    mut status: Signal<String>,
    on_ready: impl FnOnce(Arc<Mutex<TaggingEngine>>) + 'static,
) -> bool {
    let settings_now = settings.read().clone();
    let model = crate::settings::tagging_model(&settings_now);
    let (model_dir, files): (std::path::PathBuf, &[(&str, &str)]) =
        if vha_core::tagging::normalize_model_name(&model) == vha_core::tagging::GEMMA_MODEL_NAME {
            match vha_core::model_download::semantic_model_dir() {
                Ok(dir) => (dir, vha_core::model_download::semantic_model_files()),
                Err(error) => {
                    status.set(t_args(
                        "app.taggingModelDirUnknown",
                        &[("error", &error.to_string())],
                    ));
                    return false;
                }
            }
        } else {
            match vha_core::model_download::tagging_model_dir() {
                Ok(dir) => (dir, vha_core::model_download::tagging_model_files()),
                Err(error) => {
                    status.set(t_args(
                        "app.taggingModelDirUnknown",
                        &[("error", &error.to_string())],
                    ));
                    return false;
                }
            }
        };
    let missing: Vec<&str> = files
        .iter()
        .map(|(name, _)| *name)
        .filter(|name| !vha_core::model_download::model_file_ready(&model_dir.join(name)))
        .collect();
    if !missing.is_empty() {
        status.set(t_args(
            "app.taggingModelMissing",
            &[("files", &missing.join("、"))],
        ));
        return false;
    }
    let (next_state, click) = crate::home::engine_click(*loading.read());
    if click == crate::home::EngineClick::AlreadyLoading {
        status.set(t("app.taggingLoadingModel"));
        return false;
    }
    loading.set(next_state);
    status.set(t("app.taggingLoadingModelShort"));
    let (tx, rx) = tokio::sync::oneshot::channel();
    let model_for_load = model.clone();
    std::thread::spawn(move || {
        let result = TaggingEngine::load_from_settings(&model_for_load, &settings_now);
        let _ = tx.send(result);
    });
    spawn(async move {
        let loaded = match rx.await {
            Ok(Ok(engine)) => Some(engine),
            Ok(Err(error)) => {
                status.set(t_args("app.taggingError", &[("error", &error)]));
                None
            }
            Err(_) => {
                status.set(t("app.taggingLoadResultMissing"));
                None
            }
        };
        let Some(loaded) = loaded else {
            loading.set(crate::home::engine_load_finished(
                crate::home::EngineLoadState::Loading,
                false,
            ));
            return;
        };
        let engine = Arc::new(Mutex::new(loaded));
        match cache.lock() {
            Ok(mut slot) => *slot = Some((model, engine.clone())),
            Err(_) => {
                status.set(t("app.taggingEngineUnavailable"));
                loading.set(crate::home::engine_load_finished(
                    crate::home::EngineLoadState::Loading,
                    false,
                ));
                return;
            }
        }
        loading.set(crate::home::engine_load_finished(
            crate::home::EngineLoadState::Loading,
            true,
        ));
        on_ready(engine);
    });
    true
}

/// Embed the registered example images `(tag, jpeg path)` with the tagging
/// engine. Runs on a worker thread; individual failures are skipped (an
/// example is best-effort, a broken file must not abort the run).
fn embed_example_images(
    engine: &Arc<Mutex<TaggingEngine>>,
    images: Vec<(String, std::path::PathBuf)>,
) -> Vec<(String, Vec<f32>)> {
    let Ok(engine) = engine.lock() else {
        return Vec::new();
    };
    let mut embedded = Vec::new();
    for (tag, path) in images {
        let result = std::fs::read(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))
            .and_then(|jpeg| engine.embed_thumbnail(&jpeg));
        match result {
            Ok(vector) => embedded.push((tag, vector)),
            Err(error) => eprintln!("AI tag example skipped: {error}"),
        }
    }
    embedded
}

/// Prepare the example set (manual-tag examples plus embeddings of the
/// registered example images) and start the tagging queue. The progress row
/// appears once the queue is actually started; the `generation` check drops
/// a run cancelled while examples were prepared.
#[allow(clippy::too_many_arguments)]
fn start_tagging_run(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    engine: &Arc<Mutex<TaggingEngine>>,
    asset_dir: std::path::PathBuf,
    queue: Vec<(String, std::path::PathBuf)>,
    mut examples: std::collections::HashMap<String, Vec<Vec<f32>>>,
    example_images: Vec<(String, std::path::PathBuf)>,
    threshold: f64,
    generation: u64,
    progress: &mut Signal<Option<crate::home::SemanticProgress>>,
    status: &mut Signal<String>,
) {
    let total = queue.len() as u64;
    let state_for_run = state.clone();
    let sink_for_run = sink.clone();
    let engine_for_examples = engine.clone();
    let engine_for_run = engine.clone();
    let mut progress = *progress;
    let mut status = *status;
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let embedded = embed_example_images(&engine_for_examples, example_images);
        let _ = tx.send(embedded);
    });
    spawn(async move {
        let embedded = rx.await.unwrap_or_default();
        crate::home::merge_example_embeddings(&mut examples, embedded);
        if !state_for_run.background_work_is_current(generation) {
            status.set(t("app.taggingTargetChanged"));
            return;
        }
        match vha_core::tagging::start_tagging_job(
            &state_for_run,
            &sink_for_run,
            &engine_for_run,
            asset_dir,
            queue,
            examples,
            threshold,
        ) {
            Ok(()) => {
                progress.set(Some(crate::home::SemanticProgress {
                    done: 0,
                    total,
                    file_name: String::new(),
                }));
                status.set(t("app.taggingStarted"));
            }
            Err(error) => {
                progress.set(None);
                status.set(t_args("app.taggingStartFailed", &[("error", &error)]));
            }
        }
    });
}


/// Embed one search query on a worker thread and cache it under its
/// text. Inference never runs on the UI thread; the cache key lets the
/// Home stage ignore a result from an older keystroke.
async fn embed_semantic_query(
    engine: Arc<Mutex<SemanticEngine>>,
    text: String,
    mut embedding: Signal<Option<(String, Arc<Vec<f32>>)>>,
    mut status: Signal<String>,
) {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let embed_text = text.clone();
    std::thread::spawn(move || {
        let result = match engine.lock() {
            Ok(engine) => engine.embed_text(&embed_text, true),
            Err(_) => Err(t("app.semanticEngineInvalid")),
        };
        let _ = tx.send(result);
    });
    match rx.await {
        Ok(Ok(vector)) => embedding.set(Some((text, Arc::new(vector)))),
        Ok(Err(error)) => status.set(t_args("app.semanticError", &[("error", &error)])),
        Err(_) => {
            status.set(t("app.semanticEmbedMissing"))
        }
    }
}

/// Connected input-source numbers of a hub object for the
/// hide-offline stage: core `hub::connected_sources` returns
/// `(index: u64, path: String)` for each `inputDirs` entry whose
/// path is an existing directory (verified
/// `crates/vha-core/src/hub.rs:429-446`); only the indices are kept,
/// as `i64` per the Task 2 Signal pin. Empty when the hub object
/// has no usable `inputDirs`.
fn connected_source_set(hub: &Value) -> std::collections::HashSet<i64> {
    vha_core::hub::connected_sources(hub)
        .into_iter()
        .map(|(index, _path)| index as i64)
        .collect()
}

/// Where an open request seeks in the media.
#[derive(Clone, Copy, Debug, PartialEq)]
enum OpenSeek {
    /// The clicked thumbnail position (time derived from thumb/screens).
    Thumb(Option<usize>),
    /// An exact time in seconds (transcript timestamp click).
    Seconds(f64),
}

/// Seconds an open seeks to: the thumbnail position derives the time
/// exactly as before; an explicit timestamp passes through with
/// negative/non-finite values clamped to 0.
fn seek_seconds_for_open(seek: OpenSeek, duration: f64, screens: u64) -> f64 {
    match seek {
        OpenSeek::Thumb(thumb) => crate::home::seek_time_for_thumb(duration, screens, thumb),
        OpenSeek::Seconds(seconds) => {
            if seconds.is_finite() && seconds > 0.0 {
                seconds
            } else {
                0.0
            }
        }
    }
}

/// Args string for a preferred-player hub launch (Slice 12):
/// when `open_at_timestamp` is on, the seek token for `t_secs`
/// plus the template tokens via the persons helpers (Angular
/// `getVideoPlayerArgs`); when off, the template verbatim.
fn preferred_player_args(
    player: &str,
    template: &str,
    t_secs: f64,
    open_at_timestamp: bool,
) -> String {
    if open_at_timestamp {
        crate::persons::join_player_args(&crate::persons::seek_args_for_player(
            player, template, t_secs,
        ))
    } else {
        template.to_string()
    }
}

/// The configured preferred video player: settings
/// `appState.preferredVideoPlayer` with the root-level fallback,
/// "" when unset. Shared by `open_hub_item` (seek args) and
/// [`launch_media_path`] (which branch to take).
fn preferred_video_player(settings: &Value) -> String {
    settings
        .pointer("/appState/preferredVideoPlayer")
        .or_else(|| settings.get("preferredVideoPlayer"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The configured preferred-player args template
/// (`appState.videoPlayerArgs`, root fallback), "" when unset.
fn video_player_args_template(settings: &Value) -> String {
    settings
        .pointer("/appState/videoPlayerArgs")
        .or_else(|| settings.get("videoPlayerArgs"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// Sink for [`launch_media_path`]: core's open handlers report a
/// missing media file or an unstartable player only through a
/// `file-not-found` emission, and the helper's signature carries no
/// sink, so the emission is recorded here and surfaced as its `Err`
/// (the callers show that in the status note / error dialog).
#[derive(Default)]
struct LaunchSink {
    failed: std::sync::atomic::AtomicBool,
}

impl vha_core::EventSink for LaunchSink {
    fn emit(&self, channel: &str, _args: Vec<Value>) {
        if channel == "file-not-found" {
            self.failed.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

/// Launch one absolute media path (or a playlist file) through the
/// preferred player when `appState.preferredVideoPlayer` is set,
/// else the OS default handler. `args_template` is the already
/// resolved player-args string (the hub path includes the seek token).
/// Launch-only: no play counter, hub or settings mutation here; the
/// hub play counter stays in `open_hub_item`.
pub(crate) fn launch_media_path(
    settings: &Value,
    path: &str,
    args_template: &str,
) -> Result<(), String> {
    let sink_state = Arc::new(LaunchSink::default());
    let sink: Arc<dyn vha_core::EventSink> = sink_state.clone();
    let preferred = preferred_video_player(settings);
    let result = if preferred.is_empty() {
        vha_core::handlers::open_media_file(&sink, vec![Value::String(path.to_string())])
    } else {
        vha_core::handlers::open_media_at_timestamp(
            &sink,
            vec![
                Value::String(preferred),
                Value::String(path.to_string()),
                Value::String(args_template.to_string()),
            ],
        )
    };
    result?;
    if sink_state
        .failed
        .load(std::sync::atomic::Ordering::SeqCst)
    {
        return Err(t("app.fileNotFound"));
    }
    Ok(())
}

/// Open one hub item (double-click / Play button). Photos are
/// routed FIRST to the photo viewer (no increment, no save, no
/// player — see the branch inside); videos mirror the
/// Angular `openVideo` order: increment timesPlayed + lastPlayed in
/// the hub object, persist immediately via core `hub::save`
/// (save-on-change early adoption), then launch. The preferred
/// player branch (settings `preferredVideoPlayer`) seeks to the
/// clicked thumbnail position (`thumb`, Slice 12) when the
/// `openAtTimestamp` toggle is on — args via
/// [`preferred_player_args`]; toggle off ⇒ `videoPlayerArgs`
/// template verbatim — and uses core
/// `open_media_at_timestamp`; otherwise the default-app branch uses
/// core `open_media_file`. A save failure surfaces the error dialog
/// for the shell and keeps the visible-but-unsaved increment noted
/// in the status line (no revert, to stay faithful to Angular's
/// dirty-marking visibility).
#[allow(clippy::too_many_arguments)]
fn open_hub_item(
    image_index: usize,
    seek: OpenSeek,
    mut hub_object: Signal<Option<Value>>,
    hub_path: Signal<String>,
    settings: Signal<Value>,
    mut error_dialog: Signal<Option<ErrorDialog>>,
    mut status_note: Signal<String>,
    mut photo_viewer_open: Signal<Option<usize>>,
    snapshot: &Arc<Mutex<CloseSnapshot>>,
) {
    let Some(hub) = hub_object.read().clone() else {
        return;
    };
    let item = crate::home::map_images(&hub)
        .into_iter()
        .find(|item| item.index == image_index);
    let Some(item) = item else { return };

    // Photo branch FIRST (before any increment/save/launch):
    // photos open the viewer — the Signal holds the index into
    // `photo_indices` over the current hub object — and return
    // without touching timesPlayed/lastPlayed and without
    // launching any player (preferred or default-app). A photo
    // that somehow has no viewer position still never increments.
    if item.is_photo {
        let images = hub.get("images").cloned().unwrap_or(Value::Null);
        if let Some(position) = photo_viewer_position(&images, image_index) {
            photo_viewer_open.set(Some(position));
        }
        return;
    }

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
        record_hub_mutation(snapshot, &updated);
        status_note.set("open: no hub path recorded; increment not saved".to_string());
    } else if let Err(error) = save_hub_object(snapshot, &updated) {
        // The helper already recorded the mutated hub in the
        // snapshot with dirty=true, so the visible-but-unsaved
        // increment stays retryable at close (Task 7).
        error_dialog.set(Some(ErrorDialog {
            title: t("common.error"),
            content: t("app.saveHubFailed"),
            details: error.clone(),
        }));
        status_note.set(format!(
            "open: save failed (increment visible but unsaved): {error}"
        ));
    }

    // Launch through the shared absolute-path helper (preferred
    // player when configured, else the OS handler). Playlist
    // playback uses the same helper; only the args differ.
    let Some(full_path) = full_path else {
        error_dialog.set(Some(ErrorDialog {
            title: t("common.error"),
            content: t("app.playFailed"),
            details: t("app.itemSourceMissing"),
        }));
        return;
    };
    let settings_now = settings.read().clone();
    let preferred = preferred_video_player(&settings_now);
    let template = video_player_args_template(&settings_now);
    let t_secs = seek_seconds_for_open(seek, item.duration, item.screens);
    // A transcript timestamp always seeks; the thumbnail path keeps
    // the openAtTimestamp toggle gate.
    let open_at_timestamp = matches!(seek, OpenSeek::Seconds(_))
        || crate::settings::get_tag_toggle(&settings_now, "openAtTimestamp", false);
    let player_args = preferred_player_args(&preferred, &template, t_secs, open_at_timestamp);
    // Special folders / session mappings apply only when the recorded
    // path is missing (resolve_playback_path returns it unchanged
    // otherwise), so a moved library can still play.
    let full_path_string = crate::path_resolve::resolve_playback_path(
        &settings_now,
        &full_path.to_string_lossy(),
    );
    if let Err(error) = launch_media_path(&settings_now, &full_path_string, &player_args) {
        error_dialog.set(Some(ErrorDialog {
            title: t("common.error"),
            content: t("app.fileNotFound"),
            details: error.clone(),
        }));
        status_note.set(format!("open failed: {error}"));
    }
}

/// The settings directory `VhaState` resolved (core's
/// `vha_core::state::resolved_settings_dir`): the portable override
/// first, else the OS config dir under `video-hub-app-2`.
fn settings_directory() -> Result<std::path::PathBuf, String> {
    vha_core::state::resolved_settings_dir()
        .ok_or_else(|| t("app.settingsDirUnknown"))
}

/// `playlists.json` path beside `settings.json` (the same directory
/// resolution as `VhaState::new`). Shared by the startup load below and
/// the save path in `home.rs`, so both always hit the same file.
pub(crate) fn playlists_config_path() -> Result<std::path::PathBuf, String> {
    Ok(crate::playlists::playlists_path(&settings_directory()?))
}

/// `smart_bins.json` path beside `settings.json` (same directory
/// resolution as the playlists store).
pub(crate) fn smart_bins_config_path() -> Result<std::path::PathBuf, String> {
    Ok(crate::smart_bins::smart_bins_path(&settings_directory()?))
}

/// `bins.json` path beside `settings.json` (same directory
/// resolution as the playlists store).
pub(crate) fn bins_config_path() -> Result<std::path::PathBuf, String> {
    Ok(crate::bins::bins_path(&settings_directory()?))
}

/// Play a whole playlist: collect the video paths that still exist
/// (photos and missing files are skipped), write them as a UTF-8
/// `playlist-play.pls` beside `playlists.json`, and hand that file to
/// the external player through [`launch_media_path`] (launch-only: no
/// play counters, no hub save). `Ok(None)` is a clean launch;
/// `Ok(Some(note))` is a successful launch that skipped items (the
/// note counts every skipped item - photos and missing files - so it
/// covers all of them); `Err` is a real failure (nothing playable,
/// .pls write or launch failure).
pub(crate) fn play_playlist(
    playlist: &crate::playlists::Playlist,
    settings: &Value,
) -> Result<Option<String>, String> {
    let paths: Vec<String> = playlist
        .items
        .iter()
        .filter(|item| item.kind == "video")
        .map(|item| crate::path_resolve::resolve_playback_path(settings, &item.path))
        .filter(|path| std::path::Path::new(path).exists())
        .collect();
    if paths.is_empty() {
        return Err(t("app.noPlayableVideos"));
    }
    let skipped = playlist.items.len() - paths.len();
    let config = playlists_config_path()?;
    let pls_path = config.with_file_name("playlist-play.pls");
    std::fs::write(&pls_path, crate::playlists::pls_contents(&paths))
        .map_err(|error| {
            t_args(
                "app.playlistWriteFailed",
                &[("error", &error.to_string())],
            )
        })?;
    let template = video_player_args_template(settings);
    launch_media_path(settings, &pls_path.to_string_lossy(), &template)?;
    if skipped > 0 {
        return Ok(Some(t_args(
            "app.skipped",
            &[("count", &skipped.to_string())],
        )));
    }
    Ok(None)
}

/// Launch one playlist item (the detail row click): a video through
/// [`launch_media_path`] with the settings' player-args template
/// (preferred player when configured, else the OS handler); a photo
/// always takes the OS handler, since the preferred player is a video
/// player - empty settings select that branch. Launch-only like ▶: no
/// play counters and no hub save.
pub(crate) fn launch_playlist_item(
    item: &crate::playlists::PlaylistItem,
    settings: &Value,
) -> Result<(), String> {
    // Path resolution reads the real settings for both kinds (special
    // folders are about locations, not players) ...
    let resolved = crate::path_resolve::resolve_playback_path(settings, &item.path);
    // ... while a photo still takes the OS handler: the preferred
    // player is a video player, so empty settings select that branch.
    let no_player = Value::Null;
    let settings = if item.kind == "photo" {
        &no_player
    } else {
        settings
    };
    let template = video_player_args_template(settings);
    launch_media_path(settings, &resolved, &template)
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
    // error => empty object + status note + the load-failed flag that
    // blocks every later settings save (the fallback must never
    // overwrite a malformed-but-real settings.json).
    let state_for_load = state.clone();
    let initial = use_hook(move || {
        state_for_load.mark_frontend_ready();
        let loaded = match vha_core::settings::load(&state_for_load.settings_file()) {
            Ok(Some(value)) => (value, None, false, None),
            Ok(None) => (serde_json::json!({}), None, false, None),
            Err(error) => (
                serde_json::json!({}),
                Some(format!("settings load failed: {error}")),
                true,
                Some(error),
            ),
        };
        // Select the UI language once at startup; the settings screen
        // re-initializes it right after a language change is saved.
        crate::i18n::init(&crate::settings::language(&loaded.0));
        loaded
    });
    let (initial_settings, initial_note, initial_load_failed, initial_load_error) =
        initial.clone();

    let mut screen = use_signal(|| Screen::Home);
    let mut error_dialog = use_signal(|| None::<ErrorDialog>);
    let progress_text = use_signal(String::new);
    let hub_object = use_signal(|| None::<Value>);
    let hub_path = use_signal(String::new);
    let wizard_seed = initial_settings.clone();
    let settings = use_signal(|| initial_settings.clone());
    let settings_load_failed = use_signal(|| initial_load_failed);
    let settings_load_error =
        use_signal(|| initial_load_error.clone().unwrap_or_default());
    // Startup playlists load (once): `playlists.json` beside
    // `settings.json` (the same directory resolution as `VhaState`).
    // A failed load keeps the default and sets the load-failed flag
    // that blocks every later save (a malformed file is never
    // overwritten); the panel shows the error.
    let initial_playlists = use_hook(|| match playlists_config_path() {
        Ok(path) => match crate::playlists::load_playlists(&path) {
            Ok(file) => (file, false),
            Err(_) => (crate::playlists::PlaylistsFile::default(), true),
        },
        Err(_) => (crate::playlists::PlaylistsFile::default(), true),
    });
    let playlists = use_signal(|| initial_playlists.0.clone());
    let playlists_load_failed = use_signal(|| initial_playlists.1);
    // Top-bar playlist panel visibility (toggled in home.rs) and the
    // playlist shown in its detail view (None = the playlist list).
    let playlist_panel_open = use_signal(|| false);
    let open_playlist = use_signal(|| None::<String>);
    // Startup smart-bins load (once): `smart_bins.json` beside
    // `settings.json`, same failure contract as the playlists load
    // (default kept + load-failed flag blocks every later save so a
    // malformed file is never overwritten; the panel shows the error).
    let initial_smart_bins = use_hook(|| match smart_bins_config_path() {
        Ok(path) => match load_smart_bins(&path) {
            Ok(file) => (file, false),
            Err(_) => (SmartBinsFile::default(), true),
        },
        Err(_) => (SmartBinsFile::default(), true),
    });
    let smart_bins = use_signal(|| initial_smart_bins.0.clone());
    let smart_bins_load_failed = use_signal(|| initial_smart_bins.1);
    // Smart Bins panel visibility (toggled in home.rs).
    let smart_bins_panel_open = use_signal(|| false);
    // Startup bins load (once): `bins.json` beside `settings.json`,
    // same failure contract as the playlists load (default kept +
    // load-failed flag blocks every later save so a malformed file
    // is never overwritten; the panel shows the error).
    let initial_bins = use_hook(|| match bins_config_path() {
        Ok(path) => match crate::bins::load_bins(&path) {
            Ok(file) => (file, false),
            Err(_) => (crate::bins::BinsFile::default(), true),
        },
        Err(_) => (crate::bins::BinsFile::default(), true),
    });
    let bins = use_signal(|| initial_bins.0.clone());
    let bins_load_failed = use_signal(|| initial_bins.1);
    // Close snapshot, created before the event loop so bridge
    // routing can mirror hub/settings changes into it. Seeded with
    // the startup-loaded settings + load-failed flag.
    let snapshot = use_hook(|| {
        Arc::new(Mutex::new(CloseSnapshot::new(
            initial_settings.clone(),
            initial_load_failed,
        )))
    });
    // Wizard form state, seeded from the restored settings'
    // wizardOptions when present (Angular defaults otherwise).
    // Edits update this Signal; the persistence effect below writes
    // them back into settings.wizardOptions on change.
    let initial_wizard = crate::wizard::WizardOptions::from_settings(&wizard_seed);
    let wizard_options = use_signal(|| initial_wizard.clone());
    // Last wizard value known to be reflected in settings; the
    // persistence effect compares against it so startup (seeded ==
    // persisted) performs no write and settings-screen edits (which
    // persist first, then mirror into this Signal) do not double-save.
    let last_wizard_persisted = use_signal(|| initial_wizard.clone());
    // True while a wizard submit is in flight. Reset by the bridge
    // on final-object-returning / please-fix-hub-name, by the submit
    // closure on Err, and by the cancel closure.
    let mut importing = use_signal(|| false);
    // True while the header open-hub file dialog is up (the dialog
    // runs async off the UI thread; see the onclick below).
    let mut hub_dialog_open = use_signal(|| false);
    // Same open-guard for the metadata thumbnail-replace picker
    // (Phase 3 Slice 9, Task 1): a second gesture while the dialog
    // is up is dropped instead of stacking dialogs.
    let thumb_dialog_open = use_signal(|| false);
    // Bumped when a scan reports "done"; HomeView keys its media
    // elements by this so post-import thumbnails re-request.
    let media_epoch = use_signal(|| 0u64);
    // Face Signals (Phase 3 Slice 2): last core payloads, owned by
    // the App shell and routed only here in handle_event.
    // face_index / face_model_status / face_download start Null
    // (unknown until the first reply); face_person_filter is the
    // App-owned Home/Persons filter (empty = no filter, survives
    // screen switches, cleared on hub open); face_faces +
    // face_faces_person are the detected-faces viewer cache.
    let face_index = use_signal(|| Value::Null);
    let face_model_status = use_signal(|| Value::Null);
    let face_person_filter = use_signal(String::new);
    // Tag Signals (Phase 3 Slice 3, Task 2): the three filter sets,
    // batch mode, and the batch selection (hub `images` indices,
    // gaps included — shell memory only, never persisted; core
    // strips `selected` on save). All five are App-owned and
    // cleared in the `final-object-returning` arm above, alongside
    // `face_person_filter`.
    let tag_union = use_signal(Vec::<String>::new);
    let tag_intersection = use_signal(Vec::<String>::new);
    let tag_exclusion = use_signal(Vec::<String>::new);
    let batch_mode = use_signal(|| false);
    let tag_selection = use_signal(std::collections::HashSet::<usize>::new);
    // Query pipeline Signals (Phase 3 Slice 7, Task 2), all
    // App-owned so the pipeline (HomeView), the root
    // `clearAllFilters` dispatcher, and hub-open init can share
    // them; Task 3's controls write them. `sort_mode` initializes
    // from the startup settings' `appState.currentSort` (Angular
    // restore parity) and persists back through the effect below;
    // `sort_shuffle_seed` seeds Random (Task 3 reseeds on
    // (re)selection; initialized from time-nanos here). The seven
    // token sets clear on hub open (handle_event arm); the six
    // range bounds initialize to the pipe-field inits there
    // (ruling (d)). `connected_sources` holds
    // core-connected `inputDirs` indices (i64 per the Task 2 pin).
    // Search-variant strings (ruling (a): magic is a SEPARATE
    // App-owned string applied as its own pipeline stage, Angular
    // parity — Task 2's main-search semantics switch is reverted,
    // so `search_query` always uses the slice-3 fields): magic,
    // regex/fuzzy/startsWith each get their own App-owned string
    // plus the regex compile-error flag HomeView's effect syncs.
    let initial_sort =
        crate::query::SortMode::from_setting(&crate::settings::app_state_str(
            &initial_settings,
            "currentSort",
        ));
    let sort_mode = use_signal(|| initial_sort);
    let last_sort_persisted = use_signal(|| initial_sort);
    let sort_shuffle_seed = use_signal(shuffle_seed_from_time);
    let folder_union = use_signal(Vec::<String>::new);
    let folder_intersection = use_signal(Vec::<String>::new);
    let folder_exclusion = use_signal(Vec::<String>::new);
    let file_union = use_signal(Vec::<String>::new);
    let file_intersection = use_signal(Vec::<String>::new);
    let file_exclusion = use_signal(Vec::<String>::new);
    let notes_tokens = use_signal(Vec::<String>::new);
    let pipe_ranges = initial_ranges();
    let duration_range = use_signal(|| pipe_ranges[0]);
    let size_range = use_signal(|| pipe_ranges[1]);
    let times_played_range = use_signal(|| pipe_ranges[2]);
    let year_range = use_signal(|| pipe_ranges[3]);
    let resolution_range = use_signal(|| pipe_ranges[4]);
    let star_range = use_signal(|| pipe_ranges[5]);
    let connected_sources = use_signal(std::collections::HashSet::<i64>::new);
    let magic_string = use_signal(String::new);
    let regex_query = use_signal(String::new);
    let fuzzy_query = use_signal(String::new);
    let starts_with_query = use_signal(String::new);
    let regex_error = use_signal(|| false);
    // Duplicates panel (Task 3): the toolbar panel's visibility and the
    // grouping mode it shows. The mode is App-owned so a Smart Bin
    // captures/restores it with the rest of the filter state; it is a
    // display mode for the panel, independent of the duplicate filter
    // checkboxes above.
    let duplicate_panel_open = use_signal(|| false);
    let duplicate_mode = use_signal(|| crate::query::DupMode::Length);
    // Photo viewer state (Phase 3 Slice 5, Task 1): Some(position
    // into `home::photo_indices` over the current hub) while the
    // viewer is open. Set only by `open_hub_item`'s photo branch;
    // the PhotoViewer overlay renders from this Signal (cleared
    // on hub switch in `handle_event`, validated at render).
    let photo_viewer_open = use_signal(|| None::<usize>);
    // Folder-view state (Phase 3 Slice 8, Task 2), App-owned:
    // `folder_path` is the navigation prefix (`""` = root; cleared
    // on hub open in the bridge arm above and when showFolders
    // toggles off in the Home toolbar handler); `show_folders`
    // initializes from the startup settings (default false) and
    // persists back through the effect below (same shape as
    // `sort_mode`).
    let initial_show = initial_show_folders(&initial_settings);
    let show_folders = use_signal(|| initial_show);
    let last_show_folders_persisted = use_signal(|| initial_show);
    let folder_path = use_signal(String::new);
    // Last thumbnail-cleanup count from core (None = no notice).
    // Hub-scoped like `folder_path`: shown on Statistics, kept until
    // the screen is left after a visit (the effect below), and reset
    // on hub open (handle_event's final-object-returning arm).
    let screenshots_deleted = use_signal(|| None::<u64>);
    let face_faces = use_signal(|| Value::Null);
    let face_faces_person = use_signal(String::new);
    let face_download = use_signal(|| Value::Null);
    // Last batch-mode summary (learn / assign / cleanup); shown by the
    // Persons view, cleared on hub open.
    let face_batch_result = use_signal(|| Value::Null);
    // Bumped on every face-index-returning receipt (and hub open);
    // PersonsView keys its two-click-arm resets off this version.
    let face_index_version = use_signal(|| 0u64);
    // Transcription Signals (Task 5): the running job's progress row
    // (None = no job), the viewer reload counter bumped by every saved
    // transcript, and the speech-model download payload (routed from
    // `face-download-progress` events whose pack is "asr").
    let transcription_progress = use_signal(|| None::<crate::home::TranscriptionProgress>);
    // Semantic index progress row (None = no run); the worker lives in
    // core.
    let semantic_progress = use_signal(|| None::<crate::home::SemanticProgress>);
    // AI tagging progress row (None = no run), the same queue shape as
    // the semantic row until the tagging UI slice gives it its own
    // label and controls.
    let tagging_progress = use_signal(|| None::<crate::home::SemanticProgress>);
    // Semantic search state (Slice 4): the hub's embedding index (Arc,
    // like `transcript_index`), the text query and its debounced cached
    // embedding, the similar-to target set from the context menu, and
    // the embedding model's download payload. The query embedding cache
    // is keyed by the text it was computed from, so a stale result from
    // an older keystroke never filters.
    let semantic_index = use_signal(|| {
        Arc::new(std::collections::HashMap::<String, SemanticEntry>::new())
    });
    let semantic_query = use_signal(String::new);
    let similar_target = use_signal(|| None::<String>);
    let semantic_embedding = use_signal(|| None::<(String, Arc<Vec<f32>>)>);
    // Engine-cache lifecycle while the first semantic model load runs on
    // a background thread; shared by the index run and query embedding.
    let semantic_loading = use_signal(crate::home::EngineLoadState::default);
    let semantic_download = use_signal(|| Value::Null);
    // AI tagging state: the sidecar index for the open hub (Arc-shared like
    // the semantic index), the AI tag name filter, the engine-cache
    // lifecycle, and the tagging model's download payload.
    let ai_tag_index = use_signal(|| {
        Arc::new(std::collections::HashMap::<String, AiTagEntry>::new())
    });
    let ai_tag_tokens = use_signal(Vec::<String>::new);
    let tagging_loading = use_signal(crate::home::EngineLoadState::default);
    let tagging_download = use_signal(|| Value::Null);
    // Engine-cache lifecycle while the first-run speech model load
    // runs on a background thread; `Loading` turns a second click into
    // a note instead of a parallel load.
    let transcription_loading = use_signal(crate::home::EngineLoadState::default);
    let transcript_version = use_signal(|| 0u64);
    // Transcript search index + filter tokens (Task 6): the index maps
    // hash -> lowercased full text for the open hub (rebuilt on hub open,
    // refreshed per finished transcription), and the token set backs the
    // Home transcript filter row (hub-scoped like the other token sets).
    // The map sits behind an Arc so handing it to the Home view clones a
    // pointer instead of every transcript.
    let transcript_index =
        use_signal(|| Arc::new(std::collections::HashMap::<String, String>::new()));
    let transcript_tokens = use_signal(Vec::<String>::new);
    // Extended-properties sidecar for the open hub (hash -> key/value),
    // its filter tokens and the load-failed flag that blocks saves over a
    // corrupt file. Hub-scoped: reloaded or cleared on every hub open.
    let extended_properties =
        use_signal(crate::extended_properties::ExtendedPropertiesFile::default);
    let extended_property_tokens = use_signal(Vec::<String>::new);
    let extended_properties_load_failed = use_signal(|| false);
    let asr_download = use_signal(|| Value::Null);
    // Lazily loaded ASR engine shared by every transcription run:
    // loading the weights is expensive, so the first run creates it and
    // later runs reuse it (the worker serializes access through the
    // inner mutex).
    let transcription_engine = use_hook(|| {
        Arc::new(Mutex::new(
            None::<Arc<Mutex<vha_core::transcription::TranscriptionEngine>>>,
        ))
    });
    // Lazily loaded semantic embedding engine, shared by the index run
    // and query embedding. Same slot pattern as the transcription engine:
    // the first use loads it on a background thread, later uses reuse it
    // (the engine serializes inference through its inner mutexes).
    let semantic_engine = use_hook(|| {
        Arc::new(Mutex::new(None::<Arc<Mutex<SemanticEngine>>>))
    });
    // Lazily loaded AI tagging engine (DINO encoder or the semantic engine
    // for the Gemma model), same slot pattern as the two above. The slot
    // remembers which model it holds so a model switch in Settings reloads
    // instead of silently reusing the old engine.
    let tagging_engine = use_hook(|| {
        Arc::new(Mutex::new(
            None::<(String, Arc<Mutex<TaggingEngine>>)>,
        ))
    });
    let mut status_note = use_signal(|| initial_note.unwrap_or_default());
    // Shortcut-dispatch state (Phase 3 Slice 6, Task 2), App-owned
    // so the root keydown dispatcher can write it from anywhere:
    // the screen remembered when Settings was entered (for
    // `toggleSettings`; see `toggle_settings_transition`), the
    // Home grid view mode and search query (lifted from
    // HomeView-local Signals — they now also survive screen
    // switches instead of resetting when HomeView unmounts, the
    // accepted cost of the lift the dispatcher requires).
    let mut previous_screen = use_signal(|| None::<Screen>);
    let view_mode = use_signal(|| crate::home::ViewMode::Thumbnail);
    let search_query = use_signal(String::new);
    // Tile-grid zoom (makeLarger/makeSmaller), App-owned so the root
    // dispatcher can step it; Home threads it into the grid geometry.
    // In-memory only, like Angular's imgs-per-row.
    let tile_width = use_signal(|| crate::home::TILE_W);
    // One-shot focus request for the Home search inputs
    // (focusOnFile/focusOnMagic): the named input takes focus once
    // mounted, then Home clears it. A string id keeps the request
    // shared across every TagFilterRow without new prop plumbing per row.
    let focus_request = use_signal(|| None::<&'static str>);
    // `prefers-reduced-motion` (UI review HIGH): evaluated once at
    // startup through `document::eval` (desktop webview supports it,
    // third_party/dioxus-desktop/src/document.rs); autoplaying hover
    // and folder preview videos render their poster when it is set.
    // Failure keeps the default (motion allowed) and is silent: the
    // preference is advisory and the read is best-effort.
    let mut reduced_motion = use_signal(|| false);
    use_future(move || async move {
        let result = document::eval(
            "return window.matchMedia('(prefers-reduced-motion: reduce)').matches;",
        )
        .await;
        if let Ok(value) = result {
            if let Some(matches) = value.as_bool() {
                reduced_motion.set(matches);
            }
        }
    });
    // Armed editor capture (fix wave, P3/P4): the action whose
    // Settings chip was clicked, App-owned so the ROOT dispatcher
    // consumes the capture keypress before every other gate (the
    // section-local handler this replaced never saw Ctrl-modified
    // or non-character keys in the real webview — Task 4 probes
    // P3/P4). Editor chips set it; the dispatcher clears it.
    let shortcut_capture = use_signal(|| None::<&'static str>);
    // Root element handle for the screen-change refocus effect
    // (fix wave, P1): captured once via `onmounted`, focused again
    // whenever the screen changes so keydowns keep reaching the
    // root dispatcher after the previously focused element (e.g.
    // the search input) unmounts.
    let root_mounted = use_signal(|| None::<std::rc::Rc<MountedData>>);

    // Event bridge recv loop: drains the channel in emission order and
    // routes each event into Signals. This runs in the Dioxus runtime
    // (use_future), so Signal writes here are safe.
    let event_rx_slot = rx_slot.clone();
    let state_for_events = state.clone();
    let snapshot_for_events = snapshot.clone();
    let sink_for_events = sink.clone();
    let assets_for_events = assets.clone();
    use_future(move || {
        let event_rx_slot = event_rx_slot.clone();
        let state_for_events = state_for_events.clone();
        let snapshot_for_events = snapshot_for_events.clone();
        let sink_for_events = sink_for_events.clone();
        let assets_for_events = assets_for_events.clone();
        async move {
            let receiver = event_rx_slot.lock().unwrap().take();
            if let Some(mut rx) = receiver {
                while let Some((channel, args)) = rx.recv().await {
                    let Some(event) = CoreEvent::from_channel(&channel) else {
                        eprintln!(
                            "vha-desktop: unhandled event channel '{channel}' (dropped)"
                        );
                        continue;
                    };
                    handle_event(
                        event,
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
                        &state_for_events,
                        &snapshot_for_events,
                        &sink_for_events,
                        &assets_for_events,
                        face_index,
                        face_model_status,
                        face_person_filter,
                        tag_union,
                        tag_intersection,
                        tag_exclusion,
                        batch_mode,
                        tag_selection,
                        face_faces,
                        face_faces_person,
                        face_download,
                        face_batch_result,
                        face_index_version,
                        transcription_progress,
                        semantic_progress,
                        tagging_progress,
                        semantic_index,
                        ai_tag_index,
                        ai_tag_tokens,
                        semantic_query,
                        similar_target,
                        semantic_embedding,
                        semantic_download,
                        tagging_download,
                        transcript_version,
                        transcript_index,
                        transcript_tokens,
                        extended_properties,
                        extended_property_tokens,
                        extended_properties_load_failed,
                        asr_download,
                        photo_viewer_open,
                        folder_union,
                        folder_intersection,
                        folder_exclusion,
                        file_union,
                        file_intersection,
                        file_exclusion,
                        notes_tokens,
                        duration_range,
                        size_range,
                        times_played_range,
                        year_range,
                        resolution_range,
                        star_range,
                        connected_sources,
                        folder_path,
                        screenshots_deleted,
                    );
                }
            }
        }
    });

    // Cold-open startup branch (Phase 4 Task 2): a `.vha2` launch
    // file stashed by `main` from argv (file association) opens
    // here, after the UI is up, INSTEAD of the settings-restored
    // hub. There is no settings-restored hub open in this shell
    // today (the Angular parity point would be its
    // `openRestoredHubOrWizard` in the settings-returning handler,
    // which the Dioxus bridge does not replicate), so this branch
    // is the whole startup-open behavior: no stash => startup
    // state unchanged (empty Home, wizard via header nav). The
    // pull mirrors the Tauri frontend's `get_launch_file` +
    // `loadThisVhaFile` at startup: take the stash once, then open
    // through core `open_hub_with_feedback` (its error dialog +
    // wizard fallback emissions arrive through the event bridge
    // above; at startup there is no previous hub to flush, unlike
    // the header open button's flush-before-switch). The recv
    // loop is already spawned, and the channel is unbounded, so
    // even an early emission here is queued, never lost.
    let state_for_launch = state.clone();
    let sink_for_launch = sink.clone();
    let assets_for_launch = assets.clone();
    let mut status_for_launch = status_note;
    use_future(move || {
        let state_for_launch = state_for_launch.clone();
        let sink_for_launch = sink_for_launch.clone();
        let assets_for_launch = assets_for_launch.clone();
        async move {
            if let Some(path) = state_for_launch.take_launch_file() {
                if let Err(error) = vha_core::handlers::open_hub_with_feedback(
                    &state_for_launch,
                    &sink_for_launch,
                    assets_for_launch.as_ref(),
                    vec![Value::String(path.to_string_lossy().to_string())],
                ) {
                    // Core emits the error dialog itself on failure;
                    // the shell only records the status note.
                    status_for_launch.set(format!("hub open failed: {error}"));
                }
            }
        }
    });

    // Wizard -> settings persistence (Task 6 seam): any change to
    // the wizard form Signal is merged into settings.wizardOptions
    // and saved immediately, even before a hub is created (Angular
    // persists wizardOptions in settings.json). The equality guards
    // (vs `last_wizard_persisted` and inside `save_settings_edit`)
    // make startup and settings-screen-originated wizard writes
    // no-ops, so there is exactly one save per change and no loop.
    let state_for_wizard_save = state.clone();
    let snapshot_for_wizard_save = snapshot.clone();
    let wizard_for_effect = wizard_options;
    let mut last_for_effect = last_wizard_persisted;
    let mut settings_for_effect = settings;
    let mut status_for_effect = status_note;
    use_effect(move || {
        let wizard_now = wizard_for_effect.read().clone();
        if wizard_now == *last_for_effect.read() {
            return;
        }
        match save_settings_edit(
            &snapshot_for_wizard_save,
            &state_for_wizard_save.settings_file(),
            |s| crate::settings::merge_wizard_options(s, &wizard_now),
        ) {
            Ok(merged) => {
                last_for_effect.set(wizard_now);
                if *settings_for_effect.read() != merged {
                    settings_for_effect.set(merged);
                }
            }
            Err(error) => {
                status_for_effect.set(format!("wizard settings not saved: {error}"));
            }
        }
    });

    // Sort-mode persistence (Task 2 seam): any change to the
    // `sort_mode` Signal is written to `appState.currentSort`
    // through the guarded settings commit path (Task 3's dropdown
    // only sets the Signal). Same equality-guard shape as the
    // wizard effect above: startup (seeded == persisted) performs
    // no write, and the mirrored settings Signal re-runs the
    // effect as a no-op. Failure is a status note only.
    let state_for_sort_save = state.clone();
    let snapshot_for_sort_save = snapshot.clone();
    let sort_for_effect = sort_mode;
    let mut last_sort_for_effect = last_sort_persisted;
    let mut settings_for_sort_effect = settings;
    let mut status_for_sort_effect = status_note;
    use_effect(move || {
        let mode_now = *sort_for_effect.read();
        if mode_now == *last_sort_for_effect.read() {
            return;
        }
        match save_settings_edit(
            &snapshot_for_sort_save,
            &state_for_sort_save.settings_file(),
            |s| crate::settings::set_app_state_str(s, "currentSort", mode_now.to_setting()),
        ) {
            Ok(merged) => {
                last_sort_for_effect.set(mode_now);
                if *settings_for_sort_effect.read() != merged {
                    settings_for_sort_effect.set(merged);
                }
            }
            Err(error) => {
                status_for_sort_effect.set(format!("sort setting not saved: {error}"));
            }
        }
    });

    // Show-folders persistence (Task 2 seam): any change to the
    // `show_folders` Signal (the Home toolbar toggle is the only
    // writer) is written to `buttonSettings.showFolders.toggled`
    // through the guarded settings commit path. Same
    // equality-guard shape as the sort effect above: startup
    // (seeded == persisted) performs no write, and the mirrored
    // settings Signal re-runs the effect as a no-op. The nav-path
    // clear on toggle-off lives in the toolbar handler itself
    // (home.rs `folder_path_after_show_folders_toggle`), so it
    // applies immediately even if this save fails. Failure is a
    // status note only.
    let state_for_folders_save = state.clone();
    let snapshot_for_folders_save = snapshot.clone();
    let show_for_folders_effect = show_folders;
    let mut last_folders_for_effect = last_show_folders_persisted;
    let mut settings_for_folders_effect = settings;
    let mut status_for_folders_effect = status_note;
    use_effect(move || {
        let show_now = *show_for_folders_effect.read();
        if show_now == *last_folders_for_effect.read() {
            return;
        }
        match save_settings_edit(
            &snapshot_for_folders_save,
            &state_for_folders_save.settings_file(),
            |s| crate::settings::set_tag_toggle_value(s, "showFolders", show_now),
        ) {
            Ok(merged) => {
                last_folders_for_effect.set(show_now);
                if *settings_for_folders_effect.read() != merged {
                    settings_for_folders_effect.set(merged);
                }
            }
            Err(error) => {
                status_for_folders_effect
                    .set(format!("show folders setting not saved: {error}"));
            }
        }
    });

    // Photo viewer position validation (Phase 3 Slice 5, Task 2):
    // a position that no longer resolves against the current hub
    // (hub switched without the final-object-returning clear, hub
    // closed, or photos removed) is cleared here; the render arm
    // below additionally renders nothing for such a position.
    // Reading both Signals subscribes this effect to hub switches
    // and viewer navigation; clearing to None re-runs it as a no-op.
    let mut photo_open_for_effect = photo_viewer_open;
    let hub_for_photo_effect = hub_object;
    use_effect(move || {
        let open_snapshot = *photo_open_for_effect.read();
        if let Some(pos) = open_snapshot {
            let hub_snapshot = hub_for_photo_effect.read().clone();
            if crate::photo_viewer::validated_photo_position(hub_snapshot.as_ref(), pos).is_none()
            {
                photo_open_for_effect.set(None);
            }
        }
    });

    // Root refocus on screen change (fix wave, P1): a screen switch
    // unmounts whatever held DOM focus (e.g. the Home search input
    // under Settings), dropping focus to the webview body where
    // keydowns never reach the root dispatcher. Refocusing the
    // (always-mounted) root container on an actual screen change
    // restores the keyboard path; the last-screen guard keeps
    // unrelated renders (typing, hover, effect re-runs from the
    // mounted-element write) from stealing focus. The spawn result
    // is ignored: the fork's interpreter `setFocus` returns
    // `undefined`, which can surface as an Err even though the
    // focus side effect already ran.
    let screen_for_focus = screen;
    let root_for_focus = root_mounted;
    let mut last_focus_screen = use_signal(|| Screen::Home);
    use_effect(move || {
        let current = *screen_for_focus.read();
        if *last_focus_screen.read() == current {
            return;
        }
        last_focus_screen.set(current);
        if let Some(root_element) = root_for_focus.read().clone() {
            spawn(async move {
                let _ = root_element.set_focus(true).await;
            });
        }
    });

    // Thumbnail-cleanup notice lifetime: the count can arrive on any
    // screen (the sweep runs in the background), so it is kept until
    // Statistics has been visited and left - the next visit starts
    // clean instead of repeating a stale number. A hub switch clears
    // it too (handle_event's final-object-returning arm). Not an
    // auto-hide timer: a fixed delay would drop the notice while the
    // user is not looking at the screen.
    let screen_for_deleted_notice = screen;
    let mut deleted_notice = screenshots_deleted;
    let mut last_deleted_notice_screen = use_signal(|| *screen.read());
    use_effect(move || {
        let current = *screen_for_deleted_notice.read();
        let previous = *last_deleted_notice_screen.read();
        if previous == current {
            return;
        }
        last_deleted_notice_screen.set(current);
        if previous == Screen::Statistics {
            deleted_notice.set(None);
        }
    });

    // --- Production close paths (Task 7) ---
    //
    // One save-check for both exits: the fork veto handler runs
    // `run_close_save` against the snapshot, and tray Quit below
    // only calls `desktop.close()`, which the fork dispatches
    // through the same `handle_close_requested` consultation — so
    // the save logic exists exactly once and a failed save keeps
    // the window open (with core's error dialog arriving through
    // the event bridge) on either path. The handler captures Arc
    // clones only (snapshot/state/sink/assets), never Signals.
    //
    // Window-state sidecar (Phase 4 Task 4): on the allow path of
    // this same handler (capture BEFORE the close completes, while
    // the tao window handle is still live) the current geometry is
    // persisted beside `settings.json`. A save failure is noted on
    // stderr only and never vetoes the close — the handler stays
    // Signal-free (a fork panic would veto the close), and the
    // window is closing anyway, so a status note could never be
    // seen. Tray Quit reaches this handler too (it only requests
    // the close), so the sidecar has exactly this one save point.
    let desktop = use_window();

    let handler_snapshot = snapshot.clone();
    let handler_state = state.clone();
    let handler_sink = sink.clone();
    let handler_assets = assets.clone();
    let desktop_for_handler = desktop.clone();
    use_hook(move || {
        let handler_snapshot = handler_snapshot.clone();
        let handler_state = handler_state.clone();
        let handler_sink = handler_sink.clone();
        let handler_assets = handler_assets.clone();
        let desktop_for_save = desktop_for_handler.clone();
        desktop_for_handler.set_on_close_handler(move || {
            let proceed = run_close_save(
                &handler_snapshot,
                &handler_state,
                &handler_sink,
                &handler_assets,
            );
            if proceed {
                if let Err(error) =
                    crate::window_state::save_from_window(&desktop_for_save.window)
                {
                    eprintln!("vha-desktop: failed to save window state: {error}");
                }
            }
            proceed
        });
    });

    // Window-geometry trace (fix wave): mount and settled snapshots
    // when VHA_WINDOW_TRACE names a file; inert otherwise. The
    // mount snapshot runs after the fork has built the window (and
    // attached its surfaces), the settled one ~2s later.
    let desktop_for_trace = desktop.clone();
    use_hook(move || {
        crate::window_state::trace_window_stage("mount", &desktop_for_trace.window);
    });
    let desktop_for_settled = desktop.clone();
    use_hook(move || {
        let desktop_for_settled = desktop_for_settled.clone();
        spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            crate::window_state::trace_window_stage("settled", &desktop_for_settled.window);
        });
    });

    // Tray icon: created once via use_hook and retained in the hook
    // value (dropping the TrayIcon handle removes the icon). Quit is
    // a normal MenuItem with the namespaced id "vha.quit" — never
    // the predefined quit item, which would bypass the veto
    // consultation entirely. Tray menu events arrive through
    // `use_muda_event_handler` (proven routing on dioxus-desktop
    // 0.7.10); `use_tray_menu_event_handler` is dead there — the
    // menubar receiver wins muda's write-once global handler cell,
    // so tray clicks surface as MudaMenuEvent user events.
    let _tray = use_hook(|| {
        use dioxus::desktop::trayicon::menu::{Menu, MenuItem};
        let menu = Menu::new();
        let quit = MenuItem::with_id("vha.quit", "Quit", true, None);
        menu.append(&quit).unwrap();
        dioxus::desktop::trayicon::init_tray_icon(menu, crate::tray_icon())
    });
    let tray_desktop = desktop.clone();
    dioxus::desktop::use_muda_event_handler(move |ev| {
        if ev.id().0 == "vha.quit" {
            // Show + focus first so a vetoed close (save failure)
            // leaves the window visible with the error dialog in
            // front; on success the close proceeds through the
            // same veto consultation as the OS X path.
            tray_desktop.set_visible(true);
            tray_desktop.set_focus();
            tray_desktop.close();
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
    let snapshot_for_create = snapshot.clone();
    let on_create = EventHandler::new(move |_: ()| {
        // Flush-before-switch (same gate as header open): creating
        // a new hub replaces the current one, so a dirty previous
        // hub is saved first and the create is refused (one dialog
        // via the sink from the helper) when that save fails.
        if let Err(error) = crate::close_state::flush_previous_hub_before_open(
            &snapshot_for_create,
            &state_for_create,
            &sink_for_create,
        ) {
            status_note.set(format!(
                "create aborted: previous hub could not be saved: {error}"
            ));
            return;
        }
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
    let open_snapshot = snapshot.clone();
    let on_open_item = EventHandler::new(move |(image_index, thumb): (usize, Option<usize>)| {
        open_hub_item(
            image_index,
            OpenSeek::Thumb(thumb),
            hub_object,
            hub_path,
            settings,
            error_dialog,
            status_note,
            photo_viewer_open,
            &open_snapshot,
        );
    });

    // Open-at-time callback for the transcript viewer: same open path
    // and play counter as the thumbnail open, seeking to the clicked
    // segment's start regardless of the openAtTimestamp toggle.
    let open_at_snapshot = snapshot.clone();
    let on_open_at = EventHandler::new(move |(image_index, seconds): (usize, f64)| {
        open_hub_item(
            image_index,
            OpenSeek::Seconds(seconds),
            hub_object,
            hub_path,
            settings,
            error_dialog,
            status_note,
            photo_viewer_open,
            &open_at_snapshot,
        );
    });

    // Transcription start (Home toolbar): the model, the enabled
    // setting and the saved language are validated synchronously so
    // every click ends in either a queued job or a clear status note
    // (never a crash). The first run loads the model on a background
    // thread (the status shows "読み込み中…") and starts the queue once
    // it is ready; later runs reuse the cached engine.
    let state_for_transcribe = state.clone();
    let sink_for_transcribe = sink.clone();
    let engine_for_transcribe = transcription_engine.clone();
    let settings_for_transcribe = settings;
    let mut loading_for_transcribe = transcription_loading;
    let mut progress_for_transcribe = transcription_progress;
    let mut status_for_transcribe = status_note;
    let on_transcribe = EventHandler::new(move |paths: Vec<(String, std::path::PathBuf)>| {
        if paths.is_empty() {
            status_for_transcribe.set(t("app.transcribeNoTargets"));
            return;
        }
        let cached = match engine_for_transcribe.lock() {
            Ok(cache) => cache.as_ref().cloned(),
            Err(_) => {
                status_for_transcribe
                    .set(t("app.transcribeEngineUnavailable"));
                return;
            }
        };
        let engine_state =
            if *loading_for_transcribe.read() == crate::home::EngineLoadState::Loading {
                crate::home::EngineLoadState::Loading
            } else if cached.is_some() {
                crate::home::EngineLoadState::Ready
            } else {
                crate::home::EngineLoadState::Idle
            };
        let (next_state, click) = crate::home::engine_click(engine_state);
        if click == crate::home::EngineClick::AlreadyLoading {
            status_for_transcribe.set(t("app.transcribeLoadingModel"));
            return;
        }
        if progress_for_transcribe.read().is_some() {
            status_for_transcribe
                .set(t("app.transcribeRunning"));
            return;
        }
        if !crate::settings::transcription_enabled(&settings_for_transcribe.read()) {
            status_for_transcribe.set(
                t("app.transcribeDisabled"),
            );
            return;
        }
        let model_dir = match vha_core::model_download::asr_model_dir() {
            Ok(dir) => dir,
            Err(error) => {
                status_for_transcribe
                    .set(t_args("app.transcribeModelDirUnknown", &[("error", &error.to_string())]));
                return;
            }
        };
        let missing: Vec<&str> = vha_core::model_download::asr_model_files()
            .iter()
            .map(|(name, _)| *name)
            .filter(|name| !model_dir.join(name).is_file())
            .collect();
        if !missing.is_empty() {
            status_for_transcribe.set(t_args(
                "app.transcribeModelMissing",
                &[("files", &missing.join("、"))],
            ));
            return;
        }
        let language = crate::settings::transcription_language(&settings_for_transcribe.read());
        let Some(engine) = cached else {
            // First run: load the weights off the UI thread and start
            // the queued job from the async completion. The loading state
            // turns a second click into a note instead of a parallel load.
            loading_for_transcribe.set(next_state);
            status_for_transcribe.set(t("app.transcribeLoadingModelShort"));
            let generation = vha_core::transcription::transcribe_cancel_flag(&state_for_transcribe);
            let (tx, rx) = tokio::sync::oneshot::channel();
            let model_dir_for_load = model_dir.clone();
            std::thread::spawn(move || {
                let result =
                    vha_core::transcription::TranscriptionEngine::load(&model_dir_for_load);
                let _ = tx.send(result);
            });
            let cache_for_load = engine_for_transcribe.clone();
            let state_for_load = state_for_transcribe.clone();
            let sink_for_load = sink_for_transcribe.clone();
            let mut progress_for_load = progress_for_transcribe;
            let mut status_for_load = status_for_transcribe;
            spawn(async move {
                let result = rx.await;
                let loaded = match result {
                    Ok(Ok(loaded)) => Some(loaded),
                    Ok(Err(error)) => {
                        status_for_load.set(t_args("app.transcribeError", &[("error", &error)]));
                        None
                    }
                    Err(_) => {
                        status_for_load
                            .set(t("app.transcribeLoadResultMissing"));
                        None
                    }
                };
                let Some(loaded) = loaded else {
                    loading_for_transcribe.set(crate::home::engine_load_finished(
                        crate::home::EngineLoadState::Loading,
                        false,
                    ));
                    return;
                };
                let engine = match cache_for_load.lock() {
                    Ok(mut cache) => {
                        let engine = Arc::new(Mutex::new(loaded));
                        *cache = Some(engine.clone());
                        engine
                    }
                    Err(_) => {
                        status_for_load
                            .set(t("app.transcribeEngineUnavailable"));
                        loading_for_transcribe.set(crate::home::engine_load_finished(
                            crate::home::EngineLoadState::Loading,
                            false,
                        ));
                        return;
                    }
                };
                loading_for_transcribe.set(crate::home::engine_load_finished(
                    crate::home::EngineLoadState::Loading,
                    true,
                ));
                // A hub switch or cancel during the load invalidates the
                // queued paths: drop the run instead of transcribing them
                // into the new hub.
                if !state_for_load.background_work_is_current(generation) {
                    status_for_load
                        .set(t("app.transcribeTargetChanged"));
                    return;
                }
                start_transcription_run(
                    &state_for_load,
                    &sink_for_load,
                    &engine,
                    &model_dir,
                    &language,
                    paths,
                    &mut progress_for_load,
                    &mut status_for_load,
                );
            });
            return;
        };
        start_transcription_run(
            &state_for_transcribe,
            &sink_for_transcribe,
            &engine,
            &model_dir,
            &language,
            paths,
            &mut progress_for_transcribe,
            &mut status_for_transcribe,
        );
    });

    // Transcription cancel (App progress row, same pattern as the
    // import cancel): invalidate the worker's background generation so
    // it stops at the next item boundary, and clear the row.
    let state_for_transcribe_cancel = state.clone();
    let mut progress_for_transcribe_cancel = transcription_progress;
    let mut status_for_transcribe_cancel = status_note;
    let on_transcribe_cancel = EventHandler::new(move |_: ()| {
        state_for_transcribe_cancel.cancel_background_work();
        progress_for_transcribe_cancel.set(None);
        status_for_transcribe_cancel.set(t("app.transcribeCancelled"));
    });

    // Semantic index start (Home toolbar): target, enabled setting and the
    // model files are validated synchronously so every click ends in a
    // queued job or a clear status note (never a crash). The engine starts
    // from the cache, else a background load starts it (same
    // EngineLoadState pattern as transcription).
    let state_for_semantic = state.clone();
    let sink_for_semantic = sink.clone();
    let engine_for_semantic = semantic_engine.clone();
    let settings_for_semantic = settings;
    let hub_object_for_semantic = hub_object;
    let hub_path_for_semantic = hub_path;
    let loading_for_semantic = semantic_loading;
    let mut progress_for_semantic = semantic_progress;
    let mut status_for_semantic = status_note;
    let on_semantic_index = EventHandler::new(move |queue: Vec<(String, std::path::PathBuf)>| {
        if queue.is_empty() {
            status_for_semantic.set(
                t("app.semanticNoTargets"),
            );
            return;
        }
        if progress_for_semantic.read().is_some() {
            status_for_semantic
                .set(t("app.semanticRunning"));
            return;
        }
        if !crate::settings::semantic_enabled(&settings_for_semantic.read()) {
            status_for_semantic.set(
                t("app.semanticDisabled"),
            );
            return;
        }
        let asset_dir = match hub_object_for_semantic.read().clone() {
            Some(hub) => crate::home::hub_asset_folder(&hub_path_for_semantic.read(), &hub),
            None => None,
        };
        let Some(asset_dir) = asset_dir else {
            status_for_semantic
                .set(t("app.semanticHubFolderUnknown"));
            return;
        };
        let cached = engine_for_semantic
            .lock()
            .ok()
            .and_then(|cache| cache.as_ref().cloned());
        if let Some(engine) = cached {
            start_semantic_run(
                &state_for_semantic,
                &sink_for_semantic,
                &engine,
                asset_dir,
                queue,
                &mut progress_for_semantic,
                &mut status_for_semantic,
            );
            return;
        }
        // First run: load the engine off the UI thread and start the
        // queued job from the async completion. A hub switch or cancel
        // during the load invalidates the queue (the generation check), so
        // it never embeds the previous hub's thumbnails into the next hub.
        let generation = state_for_semantic.background_generation();
        let state_ready = state_for_semantic.clone();
        let sink_ready = sink_for_semantic.clone();
        let mut progress_ready = progress_for_semantic;
        let mut status_ready = status_for_semantic;
        let _ = start_semantic_engine_load(
            engine_for_semantic.clone(),
            loading_for_semantic,
            settings_for_semantic,
            status_for_semantic,
            move |engine| {
                if !state_ready.background_work_is_current(generation) {
                    status_ready.set(
                        t("app.semanticTargetChanged"),
                    );
                    return;
                }
                start_semantic_run(
                    &state_ready,
                    &sink_ready,
                    &engine,
                    asset_dir,
                    queue,
                    &mut progress_ready,
                    &mut status_ready,
                );
            },
        );
    });

    // Semantic query embedding (Home filter row): debounced so only the
    // last keystroke runs inference. The result is cached under its text;
    // the Home stage ignores a cache whose text no longer matches. When no
    // engine is cached yet, the same background load as the index run
    // starts and embeds the text that is still current afterwards.
    const SEMANTIC_QUERY_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(300);
    let engine_for_query = semantic_engine.clone();
    let settings_for_query = settings;
    let loading_for_query = semantic_loading;
    let mut embedding_for_query = semantic_embedding;
    let status_for_query = status_note;
    let query_for_debounce = semantic_query;
    let on_semantic_query = EventHandler::new(move |text: String| {
        // The handler is FnMut: each call takes its own handle before
        // the task owns it.
        let engine_for_task = engine_for_query.clone();
        spawn(async move {
            tokio::time::sleep(SEMANTIC_QUERY_DEBOUNCE).await;
            if *query_for_debounce.read() != text {
                return;
            }
            if text.trim().is_empty() {
                embedding_for_query.set(None);
                return;
            }
            let cached = engine_for_task
                .lock()
                .ok()
                .and_then(|cache| cache.as_ref().cloned());
            if let Some(engine) = cached {
                embed_semantic_query(engine, text, embedding_for_query, status_for_query).await;
                return;
            }
            let embedding_ready = embedding_for_query;
            let status_ready = status_for_query;
            let query_ready = query_for_debounce;
            let _ = start_semantic_engine_load(
                engine_for_task,
                loading_for_query,
                settings_for_query,
                status_for_query,
                move |engine| {
                    spawn(async move {
                        let text_now = query_ready.read().clone();
                        if text_now.trim().is_empty() {
                            return;
                        }
                        embed_semantic_query(engine, text_now, embedding_ready, status_ready)
                            .await;
                    });
                },
            );
        });
    });

    // Semantic index cancel (App progress row): same pattern as the
    // transcription cancel.
    let state_for_semantic_cancel = state.clone();
    let mut progress_for_semantic_cancel = semantic_progress;
    let mut status_for_semantic_cancel = status_note;
    let on_semantic_cancel = EventHandler::new(move |_: ()| {
        state_for_semantic_cancel.cancel_background_work();
        progress_for_semantic_cancel.set(None);
        status_for_semantic_cancel.set(t("app.semanticCancelled"));
    });

    // AI tagging start (Home toolbar): the queue comes from the filtered
    // items, the example set from manual-tagged videos' saved embeddings
    // plus the registered example images (embedded once the engine is
    // ready). The engine loads off the UI thread on first use (same
    // EngineLoadState pattern as semantic/transcription), and a hub switch
    // or cancel while loading/preparing drops the queued run.
    let state_for_tagging = state.clone();
    let sink_for_tagging = sink.clone();
    let engine_for_tagging = tagging_engine.clone();
    let settings_for_tagging = settings;
    let hub_object_for_tagging = hub_object;
    let hub_path_for_tagging = hub_path;
    let semantic_index_for_tagging = semantic_index;
    let loading_for_tagging = tagging_loading;
    let mut progress_for_tagging = tagging_progress;
    let mut status_for_tagging = status_note;
    let on_tagging_run = EventHandler::new(move |queue: Vec<(String, std::path::PathBuf)>| {
        if queue.is_empty() {
            status_for_tagging.set(t("app.taggingNoTargets"));
            return;
        }
        if progress_for_tagging.read().is_some() {
            status_for_tagging.set(t("app.taggingRunning"));
            return;
        }
        let hub_now = hub_object_for_tagging.read().clone().unwrap_or(Value::Null);
        let Some(asset_dir) =
            crate::home::hub_asset_folder(&hub_path_for_tagging.read(), &hub_now)
        else {
            status_for_tagging.set(t("app.taggingHubFolderUnknown"));
            return;
        };
        let settings_now = settings_for_tagging.read().clone();
        let threshold = crate::settings::tagging_threshold(&settings_now);
        let images = hub_now
            .get("images")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let examples = crate::home::manual_examples(images, &semantic_index_for_tagging.read());
        let example_images = crate::home::collect_example_images(&asset_dir);
        let generation = state_for_tagging.background_generation();
        let model = crate::settings::tagging_model(&settings_now);
        let cached = engine_for_tagging.lock().ok().and_then(|mut cache| {
            match cache.as_ref() {
                Some((cached_model, engine)) if cached_model == &model => Some(engine.clone()),
                // A model switch in Settings invalidates the cached engine.
                Some(_) => {
                    *cache = None;
                    None
                }
                None => None,
            }
        });
        if let Some(engine) = cached {
            start_tagging_run(
                &state_for_tagging,
                &sink_for_tagging,
                &engine,
                asset_dir,
                queue,
                examples,
                example_images,
                threshold,
                generation,
                &mut progress_for_tagging,
                &mut status_for_tagging,
            );
            return;
        }
        let state_ready = state_for_tagging.clone();
        let sink_ready = sink_for_tagging.clone();
        let mut progress_ready = progress_for_tagging;
        let mut status_ready = status_for_tagging;
        let _ = start_tagging_engine_load(
            engine_for_tagging.clone(),
            loading_for_tagging,
            settings_for_tagging,
            status_for_tagging,
            move |engine| {
                if !state_ready.background_work_is_current(generation) {
                    status_ready.set(t("app.taggingTargetChanged"));
                    return;
                }
                start_tagging_run(
                    &state_ready,
                    &sink_ready,
                    &engine,
                    asset_dir,
                    queue,
                    examples,
                    example_images,
                    threshold,
                    generation,
                    &mut progress_ready,
                    &mut status_ready,
                );
            },
        );
    });

    // AI tagging cancel: invalidate the background generation (the worker
    // stops at the next item boundary) and clear the progress row.
    let state_for_tagging_cancel = state.clone();
    let mut progress_for_tagging_cancel = tagging_progress;
    let mut status_for_tagging_cancel = status_note;
    let on_tagging_cancel = EventHandler::new(move |_: ()| {
        state_for_tagging_cancel.cancel_background_work();
        progress_for_tagging_cancel.set(None);
        status_for_tagging_cancel.set(t("app.taggingCancelled"));
    });


    // Tag mutation callback (Phase 3 Slice 3, Task 2): clone the hub
    // Signal value, apply the Task 1 helper per index (AddTag /
    // RemoveTag skip duplicates silently per item), set the Signal
    // optimistically, then save once per gesture through
    // `save_hub_object`. No-op detection compares the hub value
    // before/after rather than trusting helper return values: the
    // helpers normalize object-form tags in place even when they
    // return false (duplicate add / miss remove), so a false helper
    // can still have changed the hub — that change must save; only
    // a truly unchanged hub (including a SetColor no-op) skips the
    // save. Save failure follows `on_open`'s surface: error dialog
    // + status note, the Signal keeps the optimistic value, and
    // `save_hub_object` keeps the snapshot dirty for close-retry.
    let mut hub_for_tag_mutate = hub_object;
    let hub_path_for_tag_mutate = hub_path;
    let mut error_dialog_for_tag_mutate = error_dialog;
    let mut status_for_tag_mutate = status_note;
    let snapshot_for_tag_mutate = snapshot.clone();
    let on_tag_mutate = EventHandler::new(move |mutation: TagMutation| {
        let Some(mut updated) = hub_for_tag_mutate.read().clone() else {
            return;
        };
        let before = updated.clone();
        match &mutation {
            TagMutation::AddTag { indices, tag } => {
                for &index in indices {
                    crate::tags::add_manual_tag(&mut updated, index, tag);
                }
            }
            TagMutation::RemoveTag { indices, tag } => {
                for &index in indices {
                    crate::tags::remove_manual_tag(&mut updated, index, tag);
                }
            }
            TagMutation::SetColor { tag, color } => {
                crate::tags::set_tag_color(&mut updated, tag, color.as_deref());
            }
        }
        if updated == before {
            return;
        }
        hub_for_tag_mutate.set(Some(updated.clone()));
        if hub_path_for_tag_mutate.read().is_empty() {
            record_hub_mutation(&snapshot_for_tag_mutate, &updated);
            status_for_tag_mutate
                .set("tag: no hub path recorded; change not saved".to_string());
        } else if let Err(error) = save_hub_object(&snapshot_for_tag_mutate, &updated) {
            error_dialog_for_tag_mutate.set(Some(ErrorDialog {
                title: t("common.error"),
                content: t("app.saveHubFailed"),
                details: error.clone(),
            }));
            status_for_tag_mutate.set(format!(
                "tag: save failed (change visible but unsaved): {error}"
            ));
        }
    });

    // AI tag chip actions (details pane / rows): the sidecar half is the
    // pure `apply_ai_tag_action` + one atomic save; a promotion also flows
    // through the tag mutation callback above so the hub gets the manual
    // tag and saves once. The index updates in place on success so the
    // chips change without a hub reopen.
    let mut ai_index_for_action = ai_tag_index;
    let hub_path_for_action = hub_path;
    let hub_for_action = hub_object;
    let mut status_for_action = status_note;
    let on_tag_mutate_for_action = on_tag_mutate;
    let on_ai_tag_action = EventHandler::new(move |action: crate::home::AiTagAction| {
        let hub_now = hub_for_action.read().clone().unwrap_or(Value::Null);
        let Some(asset_dir) = crate::home::hub_asset_folder(&hub_path_for_action.read(), &hub_now)
        else {
            status_for_action.set(t("app.aiActionHubFolderUnknown"));
            return;
        };
        match &action {
            crate::home::AiTagAction::Dismiss { hash, tag }
            | crate::home::AiTagAction::PromoteToManual { hash, tag, .. } => {
                {
                    let mut index = ai_index_for_action.write();
                    let map = Arc::make_mut(&mut index);
                    let mut entry = map.get(hash).cloned().unwrap_or_default();
                    if !crate::home::apply_ai_tag_action(&mut entry, &action) {
                        return;
                    }
                    match vha_core::ai_tags::save_ai_tags(&asset_dir, hash, &entry) {
                        Ok(()) => {
                            map.insert(hash.clone(), entry);
                        }
                        Err(error) => {
                            status_for_action.set(t_args(
                                "app.aiTagSaveFailed",
                                &[("error", &error)],
                            ));
                            return;
                        }
                    }
                }
                if let crate::home::AiTagAction::PromoteToManual { index, tag, .. } = &action {
                    // Set the success note first: a hub-save failure from the
                    // mutation handler below must win over it.
                    status_for_action.set(t_args("app.aiTagPromoted", &[("tag", tag)]));
                    on_tag_mutate_for_action.call(TagMutation::AddTag {
                        indices: vec![*index],
                        tag: tag.clone(),
                    });
                } else {
                    status_for_action.set(t_args("app.aiTagDismissed", &[("tag", tag)]));
                }
            }
            crate::home::AiTagAction::RegisterExample { hash, tag } => {
                let source = asset_dir.join("thumbnails").join(format!("{hash}.jpg"));
                if !source.is_file() {
                    status_for_action.set(t("app.aiExampleThumbnailMissing"));
                    return;
                }
                let target = crate::home::example_target_path(&asset_dir, tag, hash);
                let result = target
                    .parent()
                    .map(std::fs::create_dir_all)
                    .unwrap_or(Ok(()))
                    .and_then(|_| std::fs::copy(&source, &target).map(|_| ()));
                match result {
                    Ok(()) => {
                        status_for_action.set(t_args("app.aiExampleRegistered", &[("tag", tag)]))
                    }
                    Err(error) => status_for_action.set(t_args(
                        "app.aiExampleCopyFailed",
                        &[("error", &error.to_string())],
                    )),
                }
            }
        }
    });

    // Metadata mutation callback (Phase 3 Slice 9, Task 1): the
    // JSON variants (stars/year/notes/defaultScreen) clone the hub
    // Signal value, apply the `home.rs` pure helper, and save once
    // per gesture through `save_hub_object` — the same shape as the
    // tag callback above (before/after no-op detection, optimistic
    // Signal kept on save failure with the snapshot dirty for
    // close-retry). `Rename` goes handler-direct to core
    // `rename_media_file` (verified handlers.rs signature:
    // `(sink, args)` with args [sourceFolder, partialPath,
    // fileName, newFileName, index]; the reply emit loops back
    // through the ChannelSink into the `rename-file-response` arm
    // above, which owns the element update + save). The source
    // folder is `inputDirs[inputSource].path` read from the hub
    // object — the same base `home::full_path_for` joins. A
    // same-name or empty target never reaches core (Angular
    // tryRenamingFile guard). `ReplaceThumbnail` spawns the async
    // rfd picker (open-hub pattern: never a sync dialog on the UI
    // thread) and, on a pick, calls core `replace_thumbnail`
    // handler-direct (verified signature: `(state, sink, args)`
    // with args [pickedPath, itemJson]; core reads `item.hash`,
    // converts on its worker thread, and emits
    // `thumbnail-replaced`, whose arm bumps `media_epoch`).
    let mut hub_for_meta_mutate = hub_object;
    let hub_path_for_meta_mutate = hub_path;
    let mut error_dialog_for_meta_mutate = error_dialog;
    let mut status_for_meta_mutate = status_note;
    let snapshot_for_meta_mutate = snapshot.clone();
    let sink_for_meta_mutate = sink.clone();
    let state_for_meta_mutate = state.clone();
    let mut thumb_dialog_open_for_meta = thumb_dialog_open;
    let on_meta_mutate = EventHandler::new(move |mutation: crate::home::MetaMutation| {
        use crate::home::MetaMutation;
        match &mutation {
            MetaMutation::Rename {
                index,
                new_file_name,
            } => {
                let index = *index;
                let new_file_name = new_file_name.clone();
                let Some(hub) = hub_for_meta_mutate.read().clone() else {
                    return;
                };
                let Some(item) = crate::home::map_images(&hub)
                    .into_iter()
                    .find(|item| item.index == index)
                else {
                    return;
                };
                if new_file_name.is_empty() || new_file_name == item.file_name {
                    return;
                }
                let source_folder = hub
                    .get("inputDirs")
                    .and_then(|dirs| dirs.get(item.input_source.to_string().as_str()))
                    .and_then(|source| source.get("path"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if source_folder.is_empty() {
                    status_for_meta_mutate
                        .set("rename failed: source folder not found".to_string());
                    return;
                }
                let result = vha_core::handlers::rename_media_file(
                    &sink_for_meta_mutate,
                    vec![
                        Value::String(source_folder),
                        Value::String(item.partial_path.clone()),
                        Value::String(item.file_name.clone()),
                        Value::String(new_file_name),
                        Value::from(index as u64),
                    ],
                );
                if let Err(error) = result {
                    status_for_meta_mutate.set(format!("rename failed: {error}"));
                }
                return;
            }
            MetaMutation::ReplaceThumbnail { index } => {
                let index = *index;
                if *thumb_dialog_open_for_meta.read() {
                    return;
                }
                let Some(hub) = hub_for_meta_mutate.read().clone() else {
                    return;
                };
                let Some(item_json) = hub
                    .get("images")
                    .and_then(Value::as_array)
                    .and_then(|images| images.get(index))
                    .cloned()
                else {
                    return;
                };
                thumb_dialog_open_for_meta.set(true);
                let state_for_thumb = state_for_meta_mutate.clone();
                let sink_for_thumb = sink_for_meta_mutate.clone();
                let mut thumb_open = thumb_dialog_open_for_meta;
                let mut status_for_thumb = status_for_meta_mutate;
                spawn(async move {
                    let dialog = rfd::AsyncFileDialog::new()
                        .add_filter(
                            "Images",
                            &["jpg", "jpeg", "png", "gif", "bmp", "webp"],
                        );
                    let picked = dialog.pick_file().await;
                    thumb_open.set(false);
                    if let Some(handle) = picked {
                        let picked_path =
                            handle.path().to_string_lossy().to_string();
                        if let Err(error) = vha_core::handlers::replace_thumbnail(
                            &state_for_thumb,
                            &sink_for_thumb,
                            vec![Value::String(picked_path), item_json],
                        ) {
                            status_for_thumb
                                .set(format!("thumbnail replace failed: {error}"));
                        }
                    }
                });
                return;
            }
            MetaMutation::SetStars { .. }
            | MetaMutation::SetStarsMany { .. }
            | MetaMutation::SetYear { .. }
            | MetaMutation::SetNotes { .. }
            | MetaMutation::SetDefaultScreen { .. }
            | MetaMutation::MergeDuplicates { .. } => {}
        }
        let Some(mut updated) = hub_for_meta_mutate.read().clone() else {
            return;
        };
        let before = updated.clone();
        match mutation {
            MetaMutation::SetStars { index, stars } => {
                crate::home::set_stars(&mut updated, index, stars);
            }
            MetaMutation::SetStarsMany { indices, stars } => {
                crate::home::set_stars_many(&mut updated, &indices, stars);
            }
            MetaMutation::SetYear { index, year } => {
                crate::home::set_year(&mut updated, index, year);
            }
            MetaMutation::SetNotes { index, notes } => {
                crate::home::set_notes(&mut updated, index, &notes);
            }
            MetaMutation::SetDefaultScreen {
                index,
                thumb_index,
            } => {
                crate::home::set_default_screen(&mut updated, index, thumb_index);
            }
            // Duplicate consolidation (Task 3): the pure merge folds the
            // other copies' tags/stars/play count/notes into the keeper;
            // the common save below persists the hub once. The summary
            // note is set before the save so a failure note overwrites it.
            MetaMutation::MergeDuplicates { keeper, others } => {
                let summary = crate::duplicates::merge_metadata(&mut updated, keeper, &others);
                status_for_meta_mutate.set(if summary.merged == 0 {
                    t("app.noDuplicatesToMerge")
                } else {
                    t_args(
                        "app.duplicatesMerged",
                        &[
                            ("merged", &summary.merged.to_string()),
                            ("tags", &summary.tags_added.to_string()),
                        ],
                    )
                });
            }
            MetaMutation::Rename { .. } | MetaMutation::ReplaceThumbnail { .. } => {
                return;
            }
        }
        if updated == before {
            return;
        }
        hub_for_meta_mutate.set(Some(updated.clone()));
        if hub_path_for_meta_mutate.read().is_empty() {
            record_hub_mutation(&snapshot_for_meta_mutate, &updated);
            status_for_meta_mutate
                .set("meta: no hub path recorded; change not saved".to_string());
        } else if let Err(error) = save_hub_object(&snapshot_for_meta_mutate, &updated) {
            error_dialog_for_meta_mutate.set(Some(ErrorDialog {
                title: t("common.error"),
                content: t("app.saveHubFailed"),
                details: error.clone(),
            }));
            status_for_meta_mutate.set(format!(
                "meta: save failed (change visible but unsaved): {error}"
            ));
        }
    });

    // Extended-properties edit callback: the details-pane editor emits
    // one (hash, key, Some(value) | None) gesture; apply it to the
    // sidecar Signal, then save the whole file once through the shared
    // atomic JSON store. A sidecar that failed to load is never
    // overwritten (the flag from the hub-open arm blocks every save);
    // a failed save leaves the Signal untouched and notes the error.
    let mut extended_for_set = extended_properties;
    let extended_load_failed_for_set = extended_properties_load_failed;
    let hub_path_for_extended = hub_path;
    let hub_for_extended = hub_object;
    let mut status_for_extended = status_note;
    let on_extended_properties_set =
        EventHandler::new(move |(hash, key, value): (String, String, Option<String>)| {
            if *extended_load_failed_for_set.read() {
                status_for_extended
                    .set(t("app.extendedPropsLoadFailedSave"));
                return;
            }
            let hub_now = hub_for_extended.read().clone().unwrap_or(Value::Null);
            let Some(asset_folder) =
                crate::home::hub_asset_folder(&hub_path_for_extended.read(), &hub_now)
            else {
                status_for_extended
                    .set(t("app.extendedPropsHubFolderUnknown"));
                return;
            };
            let mut file = extended_for_set.read().clone();
            let mut properties = file.for_hash(&hash).cloned().unwrap_or_default();
            match value {
                Some(value) => {
                    properties.insert(key, value);
                }
                None => {
                    properties.remove(&key);
                }
            }
            file.set_for_hash(&hash, properties);
            if file == *extended_for_set.read() {
                return;
            }
            match crate::extended_properties::save(&asset_folder, &file) {
                Ok(()) => extended_for_set.set(file),
                Err(error) => status_for_extended.set(t_args(
                    "app.extendedPropsSaveFailed",
                    &[("error", &error.to_string())],
                )),
            }
        });

    // Tag-filter auto-enable callback (Task 2): persist
    // `buttonSettings.<tagUnion|tagIntersection|tagExclusion>.toggled
    // = true` through `save_settings_edit` (merge-preserving; the
    // guarded helper skips the write when already on) and mirror
    // the merged settings into the Signal on success. Failure is a
    // status note only — no error dialog — because the chip click in
    // Home (Task 3) still adds the tag to the in-memory filter set
    // upstream regardless of this persist result.
    let mut settings_for_autoset = settings;
    let mut status_for_autoset = status_note;
    let snapshot_for_autoset = snapshot.clone();
    let state_for_autoset = state.clone();
    let on_tag_filter_autoset = EventHandler::new(move |sort: TagSort| {
        let key = match sort {
            TagSort::Union => "tagUnion",
            TagSort::Intersection => "tagIntersection",
            TagSort::Exclusion => "tagExclusion",
        };
        match save_settings_edit(&snapshot_for_autoset, &state_for_autoset.settings_file(), |s| {
            crate::settings::set_tag_toggle_value(s, key, true)
        }) {
            Ok(merged) => {
                if *settings_for_autoset.read() != merged {
                    settings_for_autoset.set(merged);
                }
            }
            Err(error) => {
                status_for_autoset.set(format!("tag filter setting not saved: {error}"));
            }
        }
    });

    // Home query-toggle callback (Phase 3 Slice 7, Task 3): the
    // Home filters panel's only-views / duplicate / hide-offline
    // checkboxes bind directly to their `buttonSettings` toggles,
    // persisted through the same guarded settings write (mirror
    // into the settings Signal only on success, so a failed save
    // reverts the controlled checkbox; failure is a status note).
    let mut settings_for_query_toggle = settings;
    let mut status_for_query_toggle = status_note;
    let snapshot_for_query_toggle = snapshot.clone();
    let state_for_query_toggle = state.clone();
    let on_query_toggle = EventHandler::new(move |arg: (&'static str, bool)| {
        let (key, toggled) = arg;
        match save_settings_edit(
            &snapshot_for_query_toggle,
            &state_for_query_toggle.settings_file(),
            |s| crate::settings::set_tag_toggle_value(s, key, toggled),
        ) {
            Ok(merged) => {
                if *settings_for_query_toggle.read() != merged {
                    settings_for_query_toggle.set(merged);
                }
            }
            Err(error) => {
                status_for_query_toggle.set(format!("filter setting not saved: {error}"));
            }
        }
    });

    // Smart Bin capture (Task 3): the panel's save button asks for the
    // filter state at click time. A Callback (not a per-render snapshot)
    // keeps the App body from subscribing to every filter Signal, so
    // typing in a search box does not re-render the whole shell. Defined
    // with the settings-toggle reads below, which it captures.

    // Smart Bin apply (Task 3): restores every query-pipeline Signal
    // exactly like the `clearAllFilters` arm, then writes the eight
    // `buttonSettings` toggles the snapshot carries (the two
    // only-views and the six range filters) through the guarded
    // settings path. The in-memory restore stands regardless of a
    // failed write (status note only), same as clear.
    let snapshot_for_bin_apply = snapshot.clone();
    let state_for_bin_apply = state.clone();
    let mut settings_for_bin_apply = settings;
    let mut status_for_bin_apply = status_note;
    let mut search_for_bin_apply = search_query;
    let mut person_for_bin_apply = face_person_filter;
    let mut tag_union_for_bin_apply = tag_union;
    let mut tag_intersection_for_bin_apply = tag_intersection;
    let mut tag_exclusion_for_bin_apply = tag_exclusion;
    let mut folder_union_for_bin_apply = folder_union;
    let mut folder_intersection_for_bin_apply = folder_intersection;
    let mut folder_exclusion_for_bin_apply = folder_exclusion;
    let mut file_union_for_bin_apply = file_union;
    let mut file_intersection_for_bin_apply = file_intersection;
    let mut file_exclusion_for_bin_apply = file_exclusion;
    let mut notes_for_bin_apply = notes_tokens;
    let mut transcript_tokens_for_bin_apply = transcript_tokens;
    let mut magic_for_bin_apply = magic_string;
    let mut regex_for_bin_apply = regex_query;
    let mut fuzzy_for_bin_apply = fuzzy_query;
    let mut starts_with_for_bin_apply = starts_with_query;
    let mut regex_error_for_bin_apply = regex_error;
    let mut duration_range_for_bin_apply = duration_range;
    let mut size_range_for_bin_apply = size_range;
    let mut times_range_for_bin_apply = times_played_range;
    let mut year_range_for_bin_apply = year_range;
    let mut resolution_range_for_bin_apply = resolution_range;
    let mut star_range_for_bin_apply = star_range;
    let mut sort_mode_for_bin_apply = sort_mode;
    let mut duplicate_mode_for_bin_apply = duplicate_mode;
    let on_apply_smart_bin = EventHandler::new(move |filter: FilterSnapshot| {
        let toggles = smart_bin_settings_toggles(&filter);
        search_for_bin_apply.set(filter.search);
        person_for_bin_apply.set(filter.person);
        tag_union_for_bin_apply.set(filter.tag_union);
        tag_intersection_for_bin_apply.set(filter.tag_intersection);
        tag_exclusion_for_bin_apply.set(filter.tag_exclusion);
        folder_union_for_bin_apply.set(filter.folder_union);
        folder_intersection_for_bin_apply.set(filter.folder_intersection);
        folder_exclusion_for_bin_apply.set(filter.folder_exclusion);
        file_union_for_bin_apply.set(filter.file_union);
        file_intersection_for_bin_apply.set(filter.file_intersection);
        file_exclusion_for_bin_apply.set(filter.file_exclusion);
        notes_for_bin_apply.set(filter.notes_tokens);
        transcript_tokens_for_bin_apply.set(filter.transcript_tokens);
        magic_for_bin_apply.set(filter.magic);
        regex_for_bin_apply.set(filter.regex);
        fuzzy_for_bin_apply.set(filter.fuzzy);
        starts_with_for_bin_apply.set(filter.starts_with);
        regex_error_for_bin_apply.set(false);
        duration_range_for_bin_apply.set(range_state(filter.duration_range));
        size_range_for_bin_apply.set(range_state(filter.size_range));
        times_range_for_bin_apply.set(range_state(filter.times_played_range));
        year_range_for_bin_apply.set(range_state(filter.year_range));
        resolution_range_for_bin_apply.set(range_state(filter.resolution_range));
        star_range_for_bin_apply.set(range_state(filter.star_range));
        sort_mode_for_bin_apply.set(crate::query::SortMode::from_setting(&filter.sort_mode));
        duplicate_mode_for_bin_apply.set(dup_mode_from_setting(&filter.duplicate_mode));
        match save_settings_edit(
            &snapshot_for_bin_apply,
            &state_for_bin_apply.settings_file(),
            |s| {
                for (key, on) in toggles {
                    crate::settings::set_tag_toggle_value(s, key, on);
                }
            },
        ) {
            Ok(merged) => {
                if *settings_for_bin_apply.read() != merged {
                    settings_for_bin_apply.set(merged);
                }
            }
            Err(error) => {
                status_for_bin_apply.set(t_args(
                    "app.smartBinToggleSaveFailed",
                    &[("error", &error.to_string())],
                ));
            }
        }
    });

    // Home sidebar "view all" callback: navigate to the Persons
    // screen (Task 3 placeholder; Task 4 fills the real screen).
    let on_view_persons = EventHandler::new(move |_: ()| {
        screen.set(Screen::Persons);
    });

    // Persons screen callbacks: Esc/back navigates Home; a plain
    // card click applies the person filter and navigates Home.
    let on_navigate_home = EventHandler::new(move |_: ()| {
        screen.set(Screen::Home);
    });
    let mut face_person_filter_for_apply = face_person_filter;
    let on_apply_filter = EventHandler::new(move |person_id: String| {
        face_person_filter_for_apply.set(person_id);
        screen.set(Screen::Home);
    });

    // Persist the batch matching confidence into appState
    // (settings.json) through the guarded settings write; a failed save
    // keeps the old value and is a status note.
    let snapshot_for_threshold = snapshot.clone();
    let state_for_threshold = state.clone();
    let on_face_match_threshold = EventHandler::new(move |value: f64| {
        let mut settings = settings;
        match save_settings_edit(
            &snapshot_for_threshold,
            &state_for_threshold.settings_file(),
            |s| crate::settings::set_app_state_f64(s, "faceMatchThreshold", value),
        ) {
            Ok(merged) => {
                if *settings.read() != merged {
                    settings.set(merged);
                }
            }
            Err(error) => status_note.set(t_args("app.faceThresholdSaveFailed", &[("error", &error)])),
        }
    });

    // Open-hub handler shared by the header button and the no-hub
    // empty states on the Home and Persons screens.
    // The picker MUST run async (rfd spawns its own thread for
    // AsyncFileDialog): the synchronous rfd dialog pumps a modal
    // message loop on this UI thread while Dioxus holds its arena
    // borrow for this click, so any queued tao thread-event (e.g. the
    // render wake from screen.set below when switching Wizard ->
    // Home) dispatches reentrantly and panics/crashes inside
    // poll_vdom. Awaiting instead returns from the handler
    // immediately; the dialog's modal loop lives on rfd's thread and
    // the main loop keeps dispatching normally.
    let state_for_open_hub = state.clone();
    let sink_for_open_hub = sink.clone();
    let assets_for_open_hub = assets.clone();
    let snapshot_for_open_hub = snapshot.clone();
    let on_open_hub = EventHandler::new(move |_: ()| {
        if *hub_dialog_open.read() {
            return;
        }
        hub_dialog_open.set(true);
        screen.set(Screen::Home);
        let state_for_open = state_for_open_hub.clone();
        let sink_for_open = sink_for_open_hub.clone();
        let assets_for_open = assets_for_open_hub.clone();
        let snapshot_for_open = snapshot_for_open_hub.clone();
        spawn(async move {
            let dialog = rfd::AsyncFileDialog::new()
                .add_filter("Video Hub", &["vha2"]);
            let picked = dialog.pick_file().await;
            hub_dialog_open.set(false);
            if let Some(handle) = picked {
                let path_string = handle.path().to_string_lossy().to_string();
                // Flush-before-switch (core
                // load_this_vha_file semantics): a dirty
                // previous hub is saved first; on failure
                // the helper emits exactly one dialog via
                // the sink and the open is refused — the
                // previous hub, its path, and dirty=true
                // all stay intact for a retry.
                if let Err(error) =
                    crate::close_state::flush_previous_hub_before_open(
                        &snapshot_for_open,
                        &state_for_open,
                        &sink_for_open,
                    )
                {
                    status_note.set(format!(
                        "hub open aborted: previous hub could not be saved: {error}"
                    ));
                } else if let Err(error) =
                    vha_core::handlers::open_hub_with_feedback(
                        &state_for_open,
                        &sink_for_open,
                        assets_for_open.as_ref(),
                        vec![Value::String(path_string)],
                    )
                {
                    // Core emits the error dialog itself on
                    // failure (open_hub_with_feedback); the
                    // shell only records the status note, so
                    // no double dialog.
                    status_note.set(format!("hub open failed: {error}"));
                }
            }
        });
    });

    let screen_now = *screen.read();
    let photo_viewer_open_now = *photo_viewer_open.read();
    let error_now = error_dialog.read().clone();
    let progress_now = progress_text.read().clone();
    let status_now = status_note.read().clone();
    // The hub value is cloned only where the render consumes it: the
    // Home and Persons screens, and the photo viewer overlay. Other
    // screens take the Signal itself and read it in their own views.
    let hub_now = if matches!(screen_now, Screen::Home | Screen::Persons)
        || photo_viewer_open_now.is_some()
    {
        hub_object.read().clone()
    } else {
        None
    };
    let importing_now = *importing.read();
    let transcription_progress_now = transcription_progress.read().clone();
    let semantic_progress_now = semantic_progress.read().clone();
    let tagging_progress_now = tagging_progress.read().clone();
    let settings_now = settings.read().clone();
    // Shell theme from buttonSettings.darkMode.toggled: flips the
    // whole window immediately when the settings toggle saves.
    let dark_now = crate::settings::is_dark_mode(&settings_now);
    // Home persons-sidebar gate
    // (`buttonSettings.showPersonsSidebar.toggled`, default true
    // when absent — same pointer shape as `is_dark_mode`).
    let show_persons_sidebar = settings_now
        .pointer("/buttonSettings/showPersonsSidebar/toggled")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    // Tag toggle gates (Phase 3 Slice 3, Task 2), read from the
    // settings Signal with the `settings-buttons.ts` defaults and
    // passed to HomeView for Tasks 3–4 to consume:
    // manualTags/autoFileTags default on, the rest default off.
    let manual_tags_on = crate::settings::get_tag_toggle(&settings_now, "manualTags", true);
    let auto_file_on = crate::settings::get_tag_toggle(&settings_now, "autoFileTags", true);
    let auto_folder_on = crate::settings::get_tag_toggle(&settings_now, "autoFolderTags", false);
    let ai_tags_on = crate::settings::get_tag_toggle(&settings_now, "aiTags", true);
    let union_on = crate::settings::get_tag_toggle(&settings_now, "tagUnion", false);
    let intersection_on =
        crate::settings::get_tag_toggle(&settings_now, "tagIntersection", false);
    let exclusion_on = crate::settings::get_tag_toggle(&settings_now, "tagExclusion", false);
    // Query-pipeline toggles (Phase 3 Slice 7, Task 2), read from
    // the settings Signal with the `settings-buttons.ts` defaults
    // and passed to HomeView for the pipeline (Task 3 renders the
    // controls): only-views / hide-offline / search variants /
    // duplicates / ranges off except `magic` and `fuzzy` (on).
    let playlist_only_on = crate::settings::get_tag_toggle(&settings_now, "showOnlyPlaylist", false);
    let favorites_only_on =
        crate::settings::get_tag_toggle(&settings_now, "showOnlyFavorites", false);
    let hide_offline_on = crate::settings::get_tag_toggle(&settings_now, "hideOffline", false);
    let magic_on = crate::settings::get_tag_toggle(&settings_now, "magic", true);
    let semantic_on = crate::settings::semantic_enabled(&settings_now);
    let regex_on = crate::settings::get_tag_toggle(&settings_now, "regex", false);
    let fuzzy_on = crate::settings::get_tag_toggle(&settings_now, "fuzzy", true);
    let starts_with_on = crate::settings::get_tag_toggle(&settings_now, "startsWith", false);
    let dup_length_on = crate::settings::get_tag_toggle(&settings_now, "duplicateLength", false);
    let dup_size_on = crate::settings::get_tag_toggle(&settings_now, "duplicateSize", false);
    let dup_hash_on = crate::settings::get_tag_toggle(&settings_now, "duplicateHash", false);
    let duration_filter_on = crate::settings::get_tag_toggle(&settings_now, "durationFilter", false);
    let size_filter_on = crate::settings::get_tag_toggle(&settings_now, "sizeFilter", false);
    let times_played_filter_on =
        crate::settings::get_tag_toggle(&settings_now, "timesPlayedFilter", false);
    let year_filter_on = crate::settings::get_tag_toggle(&settings_now, "yearFilter", false);
    let resolution_filter_on =
        crate::settings::get_tag_toggle(&settings_now, "resolutionFilter", false);
    let star_filter_on = crate::settings::get_tag_toggle(&settings_now, "starFilter", false);
    // Token-set / sort gates for the Task 3 Home controls, read
    // with the `settings-buttons.ts` defaults (folder/file
    // intersection on, the other token sets + videoNotes off).
    // There is no `sortOptionHash` key in Angular, so `Hash` has
    // no dropdown entry. (`sortOptionFolderSize` is read below:
    // its gated dropdown entries landed with the folder-view
    // slice, Phase 3 Slice 8 fix wave.)
    let folder_union_on = crate::settings::get_tag_toggle(&settings_now, "folderUnion", false);
    let folder_intersection_on =
        crate::settings::get_tag_toggle(&settings_now, "folderIntersection", true);
    let folder_exclusion_on =
        crate::settings::get_tag_toggle(&settings_now, "folderExclusion", false);
    let file_union_on = crate::settings::get_tag_toggle(&settings_now, "fileUnion", false);
    let file_intersection_on =
        crate::settings::get_tag_toggle(&settings_now, "fileIntersection", true);
    let file_exclusion_on = crate::settings::get_tag_toggle(&settings_now, "exclude", false);
    let notes_on = crate::settings::get_tag_toggle(&settings_now, "videoNotes", false);
    let sort_order_on = crate::settings::get_tag_toggle(&settings_now, "sortOrder", true);
    let sort_opt_alphabetical =
        crate::settings::get_tag_toggle(&settings_now, "sortOptionAlphabetical", true);
    let sort_opt_alphabetical2 =
        crate::settings::get_tag_toggle(&settings_now, "sortOptionAlphabetical2", false);
    let sort_opt_aspect_ratio =
        crate::settings::get_tag_toggle(&settings_now, "sortOptionAspectRatio", false);
    let sort_opt_folder_size =
        crate::settings::get_tag_toggle(&settings_now, "sortOptionFolderSize", false);
    let sort_opt_created = crate::settings::get_tag_toggle(&settings_now, "sortOptionCreated", false);
    let sort_opt_fps = crate::settings::get_tag_toggle(&settings_now, "sortOptionFps", false);
    let sort_opt_last_played =
        crate::settings::get_tag_toggle(&settings_now, "sortOptionLastPlayed", false);
    let sort_opt_modified =
        crate::settings::get_tag_toggle(&settings_now, "sortOptionModified", true);
    let sort_opt_playlist =
        crate::settings::get_tag_toggle(&settings_now, "sortOptionPlaylist", false);
    let sort_opt_size = crate::settings::get_tag_toggle(&settings_now, "sortOptionSize", true);
    let sort_opt_star = crate::settings::get_tag_toggle(&settings_now, "sortOptionStar", false);
    let sort_opt_tags = crate::settings::get_tag_toggle(&settings_now, "sortOptionTags", false);
    let sort_opt_time = crate::settings::get_tag_toggle(&settings_now, "sortOptionTime", true);
    let sort_opt_times_played =
        crate::settings::get_tag_toggle(&settings_now, "sortOptionTimesPlayed", false);
    let sort_opt_year = crate::settings::get_tag_toggle(&settings_now, "sortOptionYear", false);
    // Folder-view preview randomization (Slice 8, Task 2; the
    // Settings-screen toggle row landed in Task 3):
    // `buttonSettings.randomizeFoldersScreenshots.toggled`,
    // default true (settings-buttons.ts). Read here in App (the
    // settings Signal lives here) and passed to HomeView as a bool
    // prop, like every other toggle above — HomeView never reads
    // settings itself.
    let randomize_folders_screenshots =
        crate::settings::get_tag_toggle(&settings_now, "randomizeFoldersScreenshots", true);
    // Meta-row visibility gates (Phase 3 Slice 9, Task 2), read from
    // the settings Signal with the `settings-buttons.ts` defaults
    // and passed to HomeView for the details pane: duration/size/
    // resolution/timesPlayed/year default on, bitrate/fps off,
    // showVideoNotes off (the Settings rows are Task 3; the reads
    // land now so the editor rows gate correctly).
    let meta_show_duration_on =
        crate::settings::get_tag_toggle(&settings_now, "metaShowDuration", true);
    let meta_show_size_on = crate::settings::get_tag_toggle(&settings_now, "metaShowSize", true);
    let meta_show_resolution_on =
        crate::settings::get_tag_toggle(&settings_now, "metaShowResolution", true);
    let meta_show_bitrate_on =
        crate::settings::get_tag_toggle(&settings_now, "metaShowBitrate", false);
    let meta_show_fps_on = crate::settings::get_tag_toggle(&settings_now, "metaShowFps", false);
    let meta_show_times_played_on =
        crate::settings::get_tag_toggle(&settings_now, "metaShowTimesPlayed", true);
    let meta_show_year_on = crate::settings::get_tag_toggle(&settings_now, "metaShowYear", true);
    let show_video_notes_on =
        crate::settings::get_tag_toggle(&settings_now, "showVideoNotes", false);
    // Full-view title gate (Slice 10, Task 2; Angular `showMeta` =
    // `buttonSettings.showMoreInfo.toggled`, default true). Same
    // one-read-per-render bool threading as the metaShow* gates.
    let show_more_info_on =
        crate::settings::get_tag_toggle(&settings_now, "showMoreInfo", true);
    // Filmstrip pan gate (Slice 12; `buttonSettings.hoverScrub.
    // toggled`, default true). Same threading: read here from
    // the settings Signal each render and passed to HomeView,
    // which gates ONLY the Filmstrip background-pan rendering
    // (off keeps the static `<img>`). (`openAtTimestamp` needs
    // no threading here: `open_hub_item` already reads it from
    // the settings Signal for the seek gating, Slice 12 Task 1.)
    let hover_scrub_on = crate::settings::get_tag_toggle(&settings_now, "hoverScrub", true);
    // Shortcut-driven display toggles (dispatcher writes them; the
    // same defaults as the Angular buttons table): sidebar/ribbon/
    // top-bar visibility, auto-tag captions, the bottom tag tray and
    // the compact tile density. `hideTop` is consumed right here in
    // the shell (header), the rest are threaded into HomeView.
    let hide_sidebar_on = crate::settings::get_tag_toggle(&settings_now, "hideSidebar", false);
    let hide_top_on = crate::settings::get_tag_toggle(&settings_now, "hideTop", false);
    let hide_ribbon_on = crate::settings::get_tag_toggle(&settings_now, "hideRibbon", false);
    let show_tags_on = crate::settings::get_tag_toggle(&settings_now, "showTags", false);
    let show_tag_tray_on = crate::settings::get_tag_toggle(&settings_now, "showTagTray", false);
    let compact_view_on = crate::settings::get_tag_toggle(&settings_now, "compactView", false);

    // Smart Bin capture (Task 3): the panel's save button asks for the
    // filter state at click time. A Callback (not a per-render snapshot)
    // keeps the App body from subscribing to every filter Signal, so
    // typing in a search box does not re-render the whole shell.
    let current_filter = Callback::new(move |_: ()| FilterSnapshot {
        search: search_query.read().clone(),
        magic: magic_string.read().clone(),
        regex: regex_query.read().clone(),
        fuzzy: fuzzy_query.read().clone(),
        starts_with: starts_with_query.read().clone(),
        tag_union: tag_union.read().clone(),
        tag_intersection: tag_intersection.read().clone(),
        tag_exclusion: tag_exclusion.read().clone(),
        folder_union: folder_union.read().clone(),
        folder_intersection: folder_intersection.read().clone(),
        folder_exclusion: folder_exclusion.read().clone(),
        file_union: file_union.read().clone(),
        file_intersection: file_intersection.read().clone(),
        file_exclusion: file_exclusion.read().clone(),
        notes_tokens: notes_tokens.read().clone(),
        transcript_tokens: transcript_tokens.read().clone(),
        duration_range: range_snapshot(*duration_range.read()),
        size_range: range_snapshot(*size_range.read()),
        times_played_range: range_snapshot(*times_played_range.read()),
        year_range: range_snapshot(*year_range.read()),
        resolution_range: range_snapshot(*resolution_range.read()),
        star_range: range_snapshot(*star_range.read()),
        person: face_person_filter.read().clone(),
        sort_mode: sort_mode.read().to_setting().to_string(),
        duplicate_mode: dup_mode_setting(*duplicate_mode.read()).to_string(),
        range_enabled: RangeEnabled {
            duration: duration_filter_on,
            size: size_filter_on,
            times_played: times_played_filter_on,
            year: year_filter_on,
            resolution: resolution_filter_on,
            star: star_filter_on,
        },
        show_only_favorites: favorites_only_on,
        show_only_playlist: playlist_only_on,
    });

    // Root shortcut dispatcher captures (Task 2; capture plumbing
    // extended in the fix wave): Signal handles are Copy, so these
    // shadow copies feed the `onkeydown` closure below without
    // disturbing the other handlers using the same Signals.
    // Capture coordination is ROOT-FIRST (fix wave, P3/P4): the
    // App-owned `shortcut_capture` Signal is checked here before
    // every other gate — the earlier section-handler design
    // (Task 3) never saw Ctrl-modified or non-character keys in
    // the real webview, so the editor section handler was removed
    // and chips only arm this Signal.
    let mut screen_for_dispatch = screen;
    let mut previous_for_dispatch = previous_screen;
    let mut view_mode_for_dispatch = view_mode;
    // Zoom + focus request captures for makeLarger/makeSmaller and
    // focusOnFile/focusOnMagic (Signal handles are Copy).
    let mut tile_width_for_dispatch = tile_width;
    let mut focus_request_for_dispatch = focus_request;
    // Random-sort captures for `shuffleGalleryNow`: the same two
    // Signals the Home toolbar's sort select writes (home.rs).
    let mut sort_mode_for_dispatch = sort_mode;
    let mut sort_seed_for_dispatch = sort_shuffle_seed;
    let mut settings_for_dispatch = settings;
    let mut status_for_dispatch = status_note;
    let mut error_dialog_for_dispatch = error_dialog;
    let mut search_for_dispatch = search_query;
    let mut person_for_dispatch = face_person_filter;
    let mut tag_union_for_dispatch = tag_union;
    let mut tag_intersection_for_dispatch = tag_intersection;
    let mut tag_exclusion_for_dispatch = tag_exclusion;
    // Query-pipeline captures for `clearAllFilters`: the seven
    // token sets, the four search-variant strings (+ regex error
    // flag), and the six range bounds. Signals are Copy handles.
    let mut folder_union_for_dispatch = folder_union;
    let mut folder_intersection_for_dispatch = folder_intersection;
    let mut folder_exclusion_for_dispatch = folder_exclusion;
    let mut file_union_for_dispatch = file_union;
    let mut file_intersection_for_dispatch = file_intersection;
    let mut file_exclusion_for_dispatch = file_exclusion;
    let mut notes_for_dispatch = notes_tokens;
    let mut transcript_tokens_for_dispatch = transcript_tokens;
    let mut magic_for_dispatch = magic_string;
    let mut regex_for_dispatch = regex_query;
    let mut fuzzy_for_dispatch = fuzzy_query;
    let mut starts_with_for_dispatch = starts_with_query;
    // Semantic query state (text, similar target, cached embedding) is a
    // search variant too: clearAllFilters drops all three.
    let mut semantic_query_for_dispatch = semantic_query;
    let mut similar_for_dispatch = similar_target;
    let mut semantic_embedding_for_dispatch = semantic_embedding;
    let mut regex_error_for_dispatch = regex_error;
    let mut duration_range_for_dispatch = duration_range;
    let mut size_range_for_dispatch = size_range;
    let mut times_range_for_dispatch = times_played_range;
    let mut year_range_for_dispatch = year_range;
    let mut resolution_range_for_dispatch = resolution_range;
    let mut star_range_for_dispatch = star_range;
    let mut shortcut_capture_for_dispatch = shortcut_capture;
    let settings_load_failed_for_dispatch = settings_load_failed;
    let snapshot_for_dispatch = snapshot.clone();
    let state_for_dispatch = state.clone();
    let snapshot_wrapper_for_dispatch =
        crate::settings::SharedSnapshot(snapshot.clone());
    let state_wrapper_for_dispatch = crate::settings::SharedState(state.clone());
    let desktop_for_dispatch = desktop.clone();
    let mut root_mounted_for_dispatch = root_mounted;

    rsx! {
        document::Style { "{APP_CSS}" }
        div {
            class: "app",
            lang: "ja",
            "data-theme": if dark_now { "dark" } else { "light" },
            tabindex: "0",
            autofocus: true,
            onmounted: move |e: MountedEvent| {
                root_mounted_for_dispatch.set(Some(e.data()));
            },
            onkeydown: move |e: KeyboardEvent| {
                let modifiers = e.modifiers();
                let ctrl_or_meta = modifiers.contains(Modifiers::CONTROL)
                    || modifiers.contains(Modifiers::META);
                let trace_prefix = format!(
                    "key={:?} ctrl={} meta={} shift={} alt={} composing={}",
                    e.key(),
                    modifiers.contains(Modifiers::CONTROL),
                    modifiers.contains(Modifiers::META),
                    modifiers.contains(Modifiers::SHIFT),
                    modifiers.contains(Modifiers::ALT),
                    e.is_composing(),
                );
                // Capture consumption FIRST (fix wave, P3/P4): an
                // armed editor capture consumes the next keydown
                // before the character/modifier gates below — a
                // Ctrl+letter chord binds instead of firing its
                // shortcut, and Space/Enter/Esc cancel instead of
                // leaking through (or re-arming via the focused
                // chip's button activation, which prevent_default
                // on this keydown suppresses). Pure modifier
                // presses never consume: the chord's real key is
                // still coming. Character keys commit through the
                // editor's existing settings commit path; every
                // other key (incl. Space, whose text the commit
                // helper rejects) simply cancels.
                let capture_action = *shortcut_capture_for_dispatch.read();
                if let Some(capture_action) = capture_action {
                    if is_pure_modifier_key(&e.key()) {
                        trace_root_keydown(format!(
                            "{trace_prefix} capture={capture_action} -> pure-modifier-skip"
                        ));
                        return;
                    }
                    e.prevent_default();
                    e.stop_propagation();
                    shortcut_capture_for_dispatch.set(None);
                    trace_root_keydown(format!(
                        "{trace_prefix} capture={capture_action} -> capture-consume"
                    ));
                    if *settings_load_failed_for_dispatch.read() {
                        return;
                    }
                    if let Some(key_text) =
                        crate::settings::shortcut_capture_key(&e.key())
                    {
                        crate::settings::commit_shortcut_binding(
                            &snapshot_wrapper_for_dispatch,
                            &state_wrapper_for_dispatch,
                            &mut settings_for_dispatch,
                            &mut error_dialog_for_dispatch,
                            &mut status_for_dispatch,
                            &key_text,
                            capture_action,
                        );
                    }
                    return;
                }
                // Only character keys can resolve to a shortcut;
                // plain Esc/Enter/Tab (and every other non-character
                // key) return here untouched so the element handlers
                // that own them keep working exactly as before.
                let Key::Character(key_char) = e.key() else {
                    trace_root_keydown(format!(
                        "{trace_prefix} capture=none -> ignored-non-character"
                    ));
                    return;
                };
                let map = crate::shortcuts::shortcuts_map(&settings_for_dispatch.read());
                // `resolve_shortcut` owns the modifier, composing,
                // and single-[0-9a-z]-char gates (uppercase never
                // matches); unresolved keys are inert here.
                let Some(action) = crate::shortcuts::resolve_shortcut(
                    &key_char,
                    ctrl_or_meta,
                    e.is_composing(),
                    &map,
                ) else {
                    trace_root_keydown(format!(
                        "{trace_prefix} capture=none -> ignored-unresolved"
                    ));
                    return;
                };
                // Resolved chord (fix wave, P2): suppress the
                // webview's own default handling for the chord so
                // browser accelerators/zoom cannot also act on it.
                e.prevent_default();
                trace_root_keydown(format!(
                    "{trace_prefix} capture=none -> resolved action={action}"
                ));
                match action.as_str() {
                    "showThumbnails" => {
                        view_mode_for_dispatch.set(crate::home::ViewMode::Thumbnail)
                    }
                    "showFilmstrip" => {
                        view_mode_for_dispatch.set(crate::home::ViewMode::Filmstrip)
                    }
                    "showClips" => {
                        view_mode_for_dispatch.set(crate::home::ViewMode::Clips)
                    }
                    "showFiles" => {
                        view_mode_for_dispatch.set(crate::home::ViewMode::Files)
                    }
                    "showFullView" => {
                        view_mode_for_dispatch.set(crate::home::ViewMode::Full)
                    }
                    "showDetails" => {
                        view_mode_for_dispatch.set(crate::home::ViewMode::Details)
                    }
                    "showDetails2" => {
                        view_mode_for_dispatch.set(crate::home::ViewMode::Details2)
                    }
                    "darkMode" => {
                        // Same write path as the Settings dark-mode
                        // toggle: `set_dark_mode` via the guarded
                        // `save_settings_edit`, mirrored into the
                        // settings Signal only on success (failure
                        // is a status note, per the other App-side
                        // settings writes).
                        let next =
                            !crate::settings::is_dark_mode(&settings_for_dispatch.read());
                        match save_settings_edit(
                            &snapshot_for_dispatch,
                            &state_for_dispatch.settings_file(),
                            |s| crate::settings::set_dark_mode(s, next),
                        ) {
                            Ok(merged) => {
                                if *settings_for_dispatch.read() != merged {
                                    settings_for_dispatch.set(merged);
                                }
                            }
                            Err(error) => {
                                status_for_dispatch
                                    .set(format!("dark mode setting not saved: {error}"));
                            }
                        }
                    }
                    "toggleSettings" => {
                        let current = *screen_for_dispatch.read();
                        let previous = *previous_for_dispatch.read();
                        let (target, next_previous) =
                            toggle_settings_transition(current, previous);
                        previous_for_dispatch.set(next_previous);
                        screen_for_dispatch.set(target);
                    }
                    "startWizard" => screen_for_dispatch.set(Screen::Wizard),
                    // Same path as the toolbar sort select: switch to
                    // Random and reseed, which the App sort-persistence
                    // effect writes to appState.currentSort. The reseed
                    // runs even when Random is already active, so a
                    // second press reshuffles (setting the equal mode
                    // alone would not re-run the pipeline).
                    "shuffleGalleryNow" => {
                        sort_mode_for_dispatch.set(crate::query::SortMode::Random);
                        sort_seed_for_dispatch.set(shuffle_seed_from_time());
                    }
                    "clearAllFilters" => {
                        search_for_dispatch.set(String::new());
                        person_for_dispatch.set(String::new());
                        tag_union_for_dispatch.set(Vec::new());
                        tag_intersection_for_dispatch.set(Vec::new());
                        tag_exclusion_for_dispatch.set(Vec::new());
                        // Query pipeline: token sets and the four
                        // search-variant strings (magic/regex/fuzzy/
                        // startsWith) clear unconditionally in
                        // memory; range bounds reset to the
                        // pipe-field inits (ruling (d)).
                        folder_union_for_dispatch.set(Vec::new());
                        folder_intersection_for_dispatch.set(Vec::new());
                        folder_exclusion_for_dispatch.set(Vec::new());
                        file_union_for_dispatch.set(Vec::new());
                        file_intersection_for_dispatch.set(Vec::new());
                        file_exclusion_for_dispatch.set(Vec::new());
                        notes_for_dispatch.set(Vec::new());
                        transcript_tokens_for_dispatch.set(Vec::new());
                        magic_for_dispatch.set(String::new());
                        regex_for_dispatch.set(String::new());
                        fuzzy_for_dispatch.set(String::new());
                        starts_with_for_dispatch.set(String::new());
                        semantic_query_for_dispatch.set(String::new());
                        similar_for_dispatch.set(None);
                        semantic_embedding_for_dispatch.set(None);
                        regex_error_for_dispatch.set(false);
                        let reset_ranges = initial_ranges();
                        duration_range_for_dispatch.set(reset_ranges[0]);
                        size_range_for_dispatch.set(reset_ranges[1]);
                        times_range_for_dispatch.set(reset_ranges[2]);
                        year_range_for_dispatch.set(reset_ranges[3]);
                        resolution_range_for_dispatch.set(reset_ranges[4]);
                        star_range_for_dispatch.set(reset_ranges[5]);
                        // Ruling (c): also untoggle showOnlyFavorites,
                        // showOnlyPlaylist, and the six range toggles
                        // through the settings write path (one
                        // sibling-preserving edit setting all eight
                        // false). The in-memory clears above stand
                        // regardless; a failed write is a status
                        // note. (Angular's clearAllFilters resets
                        // range bounds to {0, ∞} for every range;
                        // per ruling (d) our reset uses the
                        // pipe-field inits instead.)
                        match save_settings_edit(
                            &snapshot_for_dispatch,
                            &state_for_dispatch.settings_file(),
                            |s| {
                                for key in [
                                    "showOnlyFavorites",
                                    "showOnlyPlaylist",
                                    "durationFilter",
                                    "sizeFilter",
                                    "timesPlayedFilter",
                                    "yearFilter",
                                    "resolutionFilter",
                                    "starFilter",
                                ] {
                                    crate::settings::set_tag_toggle_value(s, key, false);
                                }
                            },
                        ) {
                            Ok(merged) => {
                                if *settings_for_dispatch.read() != merged {
                                    settings_for_dispatch.set(merged);
                                }
                            }
                            Err(error) => {
                                status_for_dispatch.set(format!(
                                    "clearAllFilters: settings toggles not saved (filters cleared in memory): {error}"
                                ));
                            }
                        }
                    }
                    // Flip the Full-view title gate through the same
                    // guarded settings write as the other App-side
                    // toggles: persist the inverse of the current
                    // value (default true), then mirror the merged
                    // settings into the Signal on success; a failed
                    // save keeps the old value and is a status note.
                    "showMoreInfo" => {
                        let next = show_more_info_next(&settings_for_dispatch.read());
                        match save_settings_edit(
                            &snapshot_for_dispatch,
                            &state_for_dispatch.settings_file(),
                            |s| crate::settings::set_tag_toggle_value(s, "showMoreInfo", next),
                        ) {
                            Ok(merged) => {
                                if *settings_for_dispatch.read() != merged {
                                    settings_for_dispatch.set(merged);
                                }
                            }
                            Err(error) => {
                                status_for_dispatch.set(format!(
                                    "showMoreInfo setting not saved: {error}"
                                ));
                            }
                        }
                    }
                    // Sidebar visibility toggle (the persons side rail
                    // on Home): flip `buttonSettings.hideSidebar`.
                    "hideSidebar" => {
                        let next = !crate::settings::get_tag_toggle(
                            &settings_for_dispatch.read(),
                            "hideSidebar",
                            false,
                        );
                        persist_toggle_edits(
                            &snapshot_for_dispatch,
                            &state_for_dispatch.settings_file(),
                            settings_for_dispatch,
                            status_for_dispatch,
                            "sidebar setting not saved",
                            &[("hideSidebar", next)],
                        );
                        // Focus may sit on a sidebar row the toggle just
                        // hid: refocus the root so the dispatcher keeps
                        // receiving keydowns (same rationale as the
                        // screen-change refocus effect).
                        if let Some(root_element) = root_mounted_for_dispatch.read().clone() {
                            spawn(async move {
                                let _ = root_element.set_focus(true).await;
                            });
                        }
                    }
                    // File search: ensure the file-intersection filter row
                    // is enabled and the sidebar visible, then ask Home to
                    // focus its input (the request is one-shot and waits
                    // for the input to mount).
                    "focusOnFile" => {
                        persist_toggle_edits(
                            &snapshot_for_dispatch,
                            &state_for_dispatch.settings_file(),
                            settings_for_dispatch,
                            status_for_dispatch,
                            "file search filter setting not saved",
                            &[("fileIntersection", true), ("hideSidebar", false)],
                        );
                        focus_request_for_dispatch.set(Some("fileIntersection"));
                    }
                    // Magic search: same shape, enabling the magic input.
                    "focusOnMagic" => {
                        persist_toggle_edits(
                            &snapshot_for_dispatch,
                            &state_for_dispatch.settings_file(),
                            settings_for_dispatch,
                            status_for_dispatch,
                            "magic search filter setting not saved",
                            &[("magic", true), ("hideSidebar", false)],
                        );
                        focus_request_for_dispatch.set(Some("magic"));
                    }
                    // Fuzzy search: the same shape for the fuzzy input.
                    "fuzzySearch" => {
                        persist_toggle_edits(
                            &snapshot_for_dispatch,
                            &state_for_dispatch.settings_file(),
                            settings_for_dispatch,
                            status_for_dispatch,
                            "fuzzy search filter setting not saved",
                            &[("fuzzy", true), ("hideSidebar", false)],
                        );
                        focus_request_for_dispatch.set(Some("fuzzy"));
                    }
                    // Minimal mode: the five-way composite (see
                    // `minimal_mode_transition`), persisted in one edit.
                    "toggleMinimalMode" => {
                        let next = minimal_mode_transition(&settings_for_dispatch.read());
                        persist_toggle_edits(
                            &snapshot_for_dispatch,
                            &state_for_dispatch.settings_file(),
                            settings_for_dispatch,
                            status_for_dispatch,
                            "minimal mode settings not saved",
                            &[
                                ("hideTop", next.hide_top),
                                ("hideSidebar", next.hide_sidebar),
                                ("showTagTray", next.show_tag_tray),
                                ("hideRibbon", next.hide_ribbon),
                                ("showMoreInfo", next.show_more_info),
                            ],
                        );
                        // The header/ribbon/sidebar may have held focus
                        // and just been hidden: keep keydowns reaching the
                        // root dispatcher (the escape hatch for minimal
                        // mode).
                        if let Some(root_element) = root_mounted_for_dispatch.read().clone() {
                            spawn(async move {
                                let _ = root_element.set_focus(true).await;
                            });
                        }
                    }
                    // Compact tile density toggle.
                    "compactView" => {
                        let next = !crate::settings::get_tag_toggle(
                            &settings_for_dispatch.read(),
                            "compactView",
                            false,
                        );
                        persist_toggle_edits(
                            &snapshot_for_dispatch,
                            &state_for_dispatch.settings_file(),
                            settings_for_dispatch,
                            status_for_dispatch,
                            "compact view setting not saved",
                            &[("compactView", next)],
                        );
                    }
                    // `showAutoTags` is the `showTags` toggle: tag names
                    // under the thumbnail captions.
                    "showAutoTags" => {
                        let next = !crate::settings::get_tag_toggle(
                            &settings_for_dispatch.read(),
                            "showTags",
                            false,
                        );
                        persist_toggle_edits(
                            &snapshot_for_dispatch,
                            &state_for_dispatch.settings_file(),
                            settings_for_dispatch,
                            status_for_dispatch,
                            "show tags setting not saved",
                            &[("showTags", next)],
                        );
                    }
                    // Zoom: step the in-memory tile width, clamped by
                    // `next_tile_width` (no settings write; Angular keeps
                    // imgs-per-row in memory too).
                    "makeLarger" => {
                        let next = crate::home::next_tile_width(
                            *tile_width_for_dispatch.read(),
                            true,
                        );
                        tile_width_for_dispatch.set(next);
                    }
                    "makeSmaller" => {
                        let next = crate::home::next_tile_width(
                            *tile_width_for_dispatch.read(),
                            false,
                        );
                        tile_width_for_dispatch.set(next);
                    }
                    // Bottom tag tray toggle.
                    "showTagTray" => {
                        let next = !crate::settings::get_tag_toggle(
                            &settings_for_dispatch.read(),
                            "showTagTray",
                            false,
                        );
                        persist_toggle_edits(
                            &snapshot_for_dispatch,
                            &state_for_dispatch.settings_file(),
                            settings_for_dispatch,
                            status_for_dispatch,
                            "tag tray setting not saved",
                            &[("showTagTray", next)],
                        );
                    }
                    // Same close path as tray Quit: show + focus
                    // first so a vetoed close (save failure) leaves
                    // the window visible with the error dialog in
                    // front, then request the veto-consulted close.
                    "quit" => {
                        desktop_for_dispatch.set_visible(true);
                        desktop_for_dispatch.set_focus();
                        desktop_for_dispatch.close();
                    }
                    // Guard for hand-edited shortcut maps naming an
                    // action the shell does not know: all 23
                    // display-order actions plus quit have an arm
                    // above, so this is only reachable for unknown
                    // names.
                    _ => {}
                }
            },
            // `hideTop` (toggleMinimalMode): the nav header hides, the
            // root keydown dispatcher keeps working (it is on the
            // always-mounted root). The visible branch spells out
            // `display` because the renderer's style diff restores
            // properties the new style string omits: an empty style
            // would leave `display:none` in place forever.
            header {
                class: "app-header",
                style: if hide_top_on { "display:none;" } else { "display:flex;" },
                span { class: "title-lg", "Video Hub App 3" }
                button {
                    class: "btn btn-ghost",
                    onclick: move |_| on_open_hub.call(()),
                    {crate::i18n::t("header.openHub")}
                }
                button {
                    class: "btn btn-ghost",
                    onclick: move |_| screen.set(Screen::Wizard),
                    {crate::i18n::t("header.newHub")}
                }
                button {
                    class: "btn btn-ghost",
                    onclick: move |_| {
                        // Entering Settings records the screen being
                        // left, so `toggleSettings` returns there.
                        let current = *screen.read();
                        let previous = *previous_screen.read();
                        previous_screen.set(previous_after_entering_settings(
                            current, previous,
                        ));
                        screen.set(Screen::Settings);
                    },
                    {crate::i18n::t("header.settings")}
                }
                button {
                    class: "btn btn-ghost",
                    onclick: move |_| screen.set(Screen::Persons),
                    {crate::i18n::t("header.persons")}
                }
                button {
                    class: "btn btn-ghost",
                    onclick: move |_| screen.set(Screen::Statistics),
                    {crate::i18n::t("header.statistics")}
                }
            }
            if !progress_now.is_empty() || importing_now {
                div { class: "toolbar-row",
                    p { class: "meta", "{progress_now}" }
                    if importing_now {
                        button {
                            class: "btn",
                            onclick: move |_| on_cancel.call(()),
                            {t("app.importCancel")}
                        }
                    }
                }
            }
            if let Some(progress) = transcription_progress_now.clone() {
                div { class: "toolbar-row",
                    p { class: "meta", "{crate::home::transcription_progress_text(&progress)}" }
                    button {
                        class: "btn",
                        onclick: move |_| on_transcribe_cancel.call(()),
                        {t("app.transcriptionCancel")}
                    }
                }
            }
            if let Some(progress) = semantic_progress_now.clone() {
                div { class: "toolbar-row",
                    p { class: "meta", "{crate::home::semantic_progress_text(&progress)}" }
                    button {
                        class: "btn",
                        onclick: move |_| on_semantic_cancel.call(()),
                        {t("app.semanticCancel")}
                    }
                }
            }
            if let Some(progress) = tagging_progress_now.clone() {
                div { class: "toolbar-row",
                    p { class: "meta", "{crate::home::tagging_progress_text(&progress)}" }
                    button {
                        class: "btn",
                        onclick: move |_| on_tagging_cancel.call(()),
                        {t("app.taggingCancel")}
                    }
                }
            }
            if let Some(err) = error_now.as_ref() {
                div {
                    class: "error-box",
                    h2 { "{err.title}" }
                    p { "{err.content}" }
                    p { "{err.details}" }
                    button {
                        onclick: move |_| error_dialog.set(None),
                        {t("app.close")}
                    }
                }
            }
            main {
                class: if matches!(screen_now, Screen::Persons) { "main-fill" } else { "" },
                style: "display: flex; flex-direction: column; align-items: center; justify-content: center; min-height: 0; padding: 24px;",
                match screen_now {
                    Screen::Home => rsx! {
                        div { style: "width: 100%;",
                            crate::home::HomeView {
                                hub_object: hub_now.clone(),
                                hub_path,
                                filters: crate::home::FilterProps {
                                    search_query,
                                    duplicate_mode,
                                    tag_union,
                                    tag_intersection,
                                    tag_exclusion,
                                    union_on,
                                    intersection_on,
                                    exclusion_on,
                                    ai_tags_on,
                                    ai_tag_tokens,
                                    sort_mode,
                                    sort_shuffle_seed,
                                    folder_union,
                                    folder_intersection,
                                    folder_exclusion,
                                    file_union,
                                    file_intersection,
                                    file_exclusion,
                                    notes_tokens,
                                    duration_range,
                                    size_range,
                                    times_played_range,
                                    year_range,
                                    resolution_range,
                                    star_range,
                                    connected_sources,
                                    regex_query,
                                    fuzzy_query,
                                    starts_with_query,
                                    regex_error,
                                    magic_string,
                                    semantic_on,
                                    semantic_query,
                                    similar_target,
                                    semantic_embedding,
                                    on_semantic_query,
                                    on_query_toggle,
                                    playlist_only_on,
                                    favorites_only_on,
                                    hide_offline_on,
                                    magic_on,
                                    regex_on,
                                    fuzzy_on,
                                    starts_with_on,
                                    dup_length_on,
                                    dup_size_on,
                                    dup_hash_on,
                                    duration_filter_on,
                                    size_filter_on,
                                    times_played_filter_on,
                                    year_filter_on,
                                    resolution_filter_on,
                                    star_filter_on,
                                    folder_union_on,
                                    folder_intersection_on,
                                    folder_exclusion_on,
                                    file_union_on,
                                    file_intersection_on,
                                    file_exclusion_on,
                                    notes_on,
                                    sort_order_on,
                                    sort_opt_alphabetical,
                                    sort_opt_alphabetical2,
                                    sort_opt_aspect_ratio,
                                    sort_opt_folder_size,
                                    sort_opt_created,
                                    sort_opt_fps,
                                    sort_opt_last_played,
                                    sort_opt_modified,
                                    sort_opt_playlist,
                                    sort_opt_size,
                                    sort_opt_star,
                                    sort_opt_tags,
                                    sort_opt_time,
                                    sort_opt_times_played,
                                    sort_opt_year,
                                },
                                display: crate::home::DisplayProps {
                                    view_mode,
                                    show_persons_sidebar,
                                    reduced_motion_on: *reduced_motion.read(),
                                    show_folders,
                                    randomize_folders_screenshots,
                                    meta_show_duration_on,
                                    meta_show_size_on,
                                    meta_show_resolution_on,
                                    meta_show_bitrate_on,
                                    meta_show_fps_on,
                                    meta_show_times_played_on,
                                    meta_show_year_on,
                                    show_video_notes_on,
                                    show_more_info_on,
                                    hover_scrub_on,
                                    hide_sidebar_on,
                                    hide_ribbon_on,
                                    show_tags_on,
                                    show_tag_tray_on,
                                    compact_view_on,
                                    tile_width,
                                    focus_request,
                                },
                                on_open: on_open_item,
                                on_open_at,
                                on_transcribe,
                                transcript_version,
                                transcript_index,
                                transcript_tokens,
                                semantic_index,
                                on_semantic_index,
                                extended_properties,
                                extended_property_tokens,
                                on_extended_properties_set,
                                media_epoch: *media_epoch.read(),
                                face_index,
                                person_filter: face_person_filter,
                                on_view_persons,
                                on_open_hub,
                                playlists,
                                playlists_load_failed,
                                playlist_panel_open,
                                open_playlist,
                                bins,
                                bins_load_failed,
                                smart_bins,
                                smart_bins_load_failed,
                                smart_bins_panel_open,
                                current_filter,
                                on_apply_smart_bin,
                                duplicate_panel_open,
                                settings,
                                batch_mode,
                                tag_selection,
                                on_tag_mutate,
                                on_meta_mutate,
                                on_tag_filter_autoset,
                                ai_tag_index,
                                on_ai_tag_action,
                                on_tagging_run,
                                manual_tags_on,
                                auto_file_on,
                                auto_folder_on,
                                folder_path,
                                status_note,
                            }
                            p { "status: {status_now}" }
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
                    Screen::Persons => rsx! {
                        crate::persons::PersonsView {
                            face_index,
                            face_person_filter,
                            face_faces_person,
                            face_faces,
                            face_batch_result,
                            face_index_version,
                            hub_object: hub_now.clone(),
                            settings: settings_now.clone(),
                            state: crate::settings::SharedState(state.clone()),
                            sink: crate::persons::SharedSink(sink.clone()),
                            on_navigate_home,
                            on_apply_filter,
                            on_face_match_threshold,
                            on_open_hub,
                        }
                    },
                    Screen::Statistics => rsx! {
                        crate::statistics::StatisticsView {
                            hub_object,
                            hub_path,
                            screenshots_deleted,
                        }
                    },
                    Screen::Settings => rsx! {
                        crate::settings::SettingsView {
                            settings,
                            wizard: wizard_options,
                            hub_object,
                            face_model_status,
                            face_download,
                            asr_download,
                            semantic_download,
                            tagging_download,
                            face_index,
                            face_person_filter,
                            tag_union,
                            tag_intersection,
                            tag_exclusion,
                            folder_union,
                            folder_intersection,
                            folder_exclusion,
                            file_union,
                            file_intersection,
                            file_exclusion,
                            notes_tokens,
                            magic_string,
                            fuzzy_query,
                            starts_with_query,
                            shortcut_capture,
                            load_failed: *settings_load_failed.read(),
                            load_error: settings_load_error.read().clone(),
                            state: crate::settings::SharedState(state.clone()),
                            snapshot: crate::settings::SharedSnapshot(snapshot.clone()),
                            error_dialog,
                            status_note,
                        }
                    },
                }
            }
            // Photo viewer overlay (Phase 3 Slice 5, Task 2):
            // rendered only when the Signal position still
            // resolves against a freshly computed
            // `photo_indices(hub["images"])` — no hub or an
            // out-of-range position renders nothing (and the
            // validation effect above clears the Signal). The
            // component re-resolves the item the same way.
            if let Some(photo_pos) = photo_viewer_open_now {
                if crate::photo_viewer::validated_photo_position(
                    hub_now.as_ref(),
                    photo_pos,
                )
                .is_some()
                {
                    crate::photo_viewer::PhotoViewer {
                        hub_object: hub_now.clone(),
                        photo_viewer_open,
                        settings: settings_now.clone(),
                    }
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
    fn file_deleted_matches_the_same_source_only() {
        // Same fileName and partialPath in two input sources: the event
        // must mark the one it came from, not the first name match.
        let mut hub = json!({ "images": [
            { "fileName": "a.mp4", "partialPath": "", "inputSource": 0 },
            { "fileName": "a.mp4", "partialPath": "", "inputSource": 1 }
        ] });
        let event = json!({ "fileName": "a.mp4", "partialPath": "", "inputSource": 1 });
        let index = find_media_index(hub["images"].as_array().unwrap(), &event)
            .expect("the source-1 item matches");
        assert_eq!(index, 1);
        assert!(crate::home::mark_deleted(&mut hub, index));
        assert_eq!(hub["images"][0].get("deleted"), None);
        assert_eq!(hub["images"][1]["deleted"], true);

        // A string source normalizes to the number's key.
        let event = json!({ "fileName": "a.mp4", "partialPath": "", "inputSource": "0" });
        assert_eq!(
            find_media_index(hub["images"].as_array().unwrap(), &event),
            Some(0)
        );
        // Already-deleted entries are not matched again.
        let images = vec![
            json!({ "fileName": "a.mp4", "partialPath": "", "inputSource": 0, "deleted": true }),
            json!({ "fileName": "a.mp4", "partialPath": "", "inputSource": 0 }),
        ];
        let event = json!({ "fileName": "a.mp4", "partialPath": "", "inputSource": 0 });
        assert_eq!(find_media_index(&images, &event), Some(1));
        // A different name or partial path matches nothing.
        let event = json!({ "fileName": "b.mp4", "partialPath": "", "inputSource": 0 });
        assert_eq!(find_media_index(&images, &event), None);
        let event = json!({ "fileName": "a.mp4", "partialPath": "sub", "inputSource": 0 });
        assert_eq!(find_media_index(&images, &event), None);
    }

    #[test]
    fn preferred_player_args_gating_matrix() {
        // Toggle ON: seek token + template (persons helpers).
        assert_eq!(
            preferred_player_args("vlc.exe", "--fullscreen", 50.0, true),
            "--start-time=50 --fullscreen"
        );
        // Toggle ON at t=0 still emits the zero seek token (Angular
        // getVideoPlayerArgs emits whenever the toggle is on).
        assert_eq!(preferred_player_args("vlc.exe", "", 0.0, true), "--start-time=0");
        // Toggle OFF: template verbatim (spacing preserved).
        assert_eq!(
            preferred_player_args("vlc.exe", "--fullscreen  --x", 50.0, false),
            "--fullscreen  --x"
        );
        assert_eq!(preferred_player_args("vlc.exe", "", 50.0, false), "");
        // Unknown player: no seek token either way; ON rejoins the
        // template tokens, OFF keeps it verbatim.
        assert_eq!(preferred_player_args("wmplayer.exe", "--x", 50.0, true), "--x");
        assert_eq!(
            preferred_player_args("wmplayer.exe", "--x  --y", 50.0, false),
            "--x  --y"
        );
    }

    #[test]
    fn seek_seconds_for_open_matrix() {
        // Thumbnail opens keep the existing thumb/screens derivation.
        assert_eq!(
            seek_seconds_for_open(OpenSeek::Thumb(None), 110.0, 10),
            crate::home::seek_time_for_thumb(110.0, 10, None)
        );
        assert_eq!(
            seek_seconds_for_open(OpenSeek::Thumb(Some(4)), 110.0, 10),
            crate::home::seek_time_for_thumb(110.0, 10, Some(4))
        );
        // Transcript timestamps pass through untouched...
        assert_eq!(seek_seconds_for_open(OpenSeek::Seconds(12.5), 110.0, 10), 12.5);
        assert_eq!(seek_seconds_for_open(OpenSeek::Seconds(0.0), 110.0, 10), 0.0);
        // ... while negative / non-finite values clamp to the start.
        assert_eq!(seek_seconds_for_open(OpenSeek::Seconds(-3.0), 110.0, 10), 0.0);
        assert_eq!(
            seek_seconds_for_open(OpenSeek::Seconds(f64::NAN), 110.0, 10),
            0.0
        );
        assert_eq!(
            seek_seconds_for_open(OpenSeek::Seconds(f64::INFINITY), 110.0, 10),
            0.0
        );
    }

    #[test]
    fn arg_u64_parses_numbers_strings_and_missing() {
        let args = vec![json!(3), json!("7"), json!("x"), Value::Null];
        assert_eq!(arg_u64(&args, 0), 3);
        assert_eq!(arg_u64(&args, 1), 7);
        assert_eq!(arg_u64(&args, 2), 0);
        assert_eq!(arg_u64(&args, 3), 0);
        assert_eq!(arg_u64(&args, 9), 0);
    }

    #[test]
    fn open_at_timestamp_defaults_false_from_settings() {
        // Absent key reads the default (false) via the shared helper.
        assert!(!crate::settings::get_tag_toggle(
            &json!({}),
            "openAtTimestamp",
            false
        ));
        let on = json!({ "buttonSettings": { "openAtTimestamp": { "toggled": true } } });
        assert!(crate::settings::get_tag_toggle(&on, "openAtTimestamp", false));
    }

    #[test]
    fn show_more_info_next_inverts_current_toggle() {
        // Absent key: default true -> next false.
        assert!(!show_more_info_next(&json!({})));
        // Non-bool toggled also falls back to the default.
        assert!(!show_more_info_next(
            &json!({ "buttonSettings": { "showMoreInfo": { "toggled": "yes" } } })
        ));
        // Explicit values invert.
        assert!(!show_more_info_next(
            &json!({ "buttonSettings": { "showMoreInfo": { "toggled": true } } })
        ));
        assert!(show_more_info_next(
            &json!({ "buttonSettings": { "showMoreInfo": { "toggled": false } } })
        ));
    }

    #[test]
    fn minimal_mode_transition_flips_five_toggles() {
        // Absent settings: defaults (hideTop/hideSidebar/hideRibbon
        // false, showMoreInfo true) flip; the tag tray is always
        // forced off.
        assert_eq!(
            minimal_mode_transition(&json!({})),
            MinimalModeNext {
                hide_top: true,
                hide_sidebar: true,
                hide_ribbon: true,
                show_more_info: false,
                show_tag_tray: false,
            }
        );
        // Non-bool values fall back to the defaults, exactly like the
        // App-body reads.
        assert_eq!(
            minimal_mode_transition(&json!({ "buttonSettings": {
                "hideTop": { "toggled": "yes" },
                "showMoreInfo": { "toggled": 1 }
            }})),
            MinimalModeNext {
                hide_top: true,
                hide_sidebar: true,
                hide_ribbon: true,
                show_more_info: false,
                show_tag_tray: false,
            }
        );
        // Explicit values invert, and an already-on tray is turned off.
        let settings = json!({ "buttonSettings": {
            "hideTop": { "toggled": true },
            "hideSidebar": { "toggled": true },
            "hideRibbon": { "toggled": true },
            "showMoreInfo": { "toggled": false },
            "showTagTray": { "toggled": true }
        }});
        assert_eq!(
            minimal_mode_transition(&settings),
            MinimalModeNext {
                hide_top: false,
                hide_sidebar: false,
                hide_ribbon: false,
                show_more_info: true,
                show_tag_tray: false,
            }
        );
    }

    #[test]
    fn minimal_mode_transition_round_trips_visibility() {
        // Apply the transition to a settings object (the dispatcher's
        // one-edit write), then apply it again: the four visibility
        // toggles return to their starting values and the tray stays
        // off.
        fn apply(settings: &mut Value, next: MinimalModeNext) {
            for (key, value) in [
                ("hideTop", next.hide_top),
                ("hideSidebar", next.hide_sidebar),
                ("hideRibbon", next.hide_ribbon),
                ("showMoreInfo", next.show_more_info),
                ("showTagTray", next.show_tag_tray),
            ] {
                crate::settings::set_tag_toggle_value(settings, key, value);
            }
        }
        let mut settings = json!({});
        let first = minimal_mode_transition(&settings);
        apply(&mut settings, first);
        assert!(crate::settings::get_tag_toggle(&settings, "hideTop", false));
        assert!(crate::settings::get_tag_toggle(&settings, "hideSidebar", false));
        assert!(crate::settings::get_tag_toggle(&settings, "hideRibbon", false));
        assert!(!crate::settings::get_tag_toggle(&settings, "showMoreInfo", true));
        let second = minimal_mode_transition(&settings);
        apply(&mut settings, second);
        assert!(!crate::settings::get_tag_toggle(&settings, "hideTop", false));
        assert!(!crate::settings::get_tag_toggle(&settings, "hideSidebar", false));
        assert!(!crate::settings::get_tag_toggle(&settings, "hideRibbon", false));
        assert!(crate::settings::get_tag_toggle(&settings, "showMoreInfo", true));
        assert!(!crate::settings::get_tag_toggle(&settings, "showTagTray", false));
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
    fn toggle_settings_enters_and_records_current_screen() {
        assert_eq!(
            toggle_settings_transition(Screen::Home, None),
            (Screen::Settings, Some(Screen::Home))
        );
        assert_eq!(
            toggle_settings_transition(Screen::Persons, None),
            (Screen::Settings, Some(Screen::Persons))
        );
        // Entering overwrites a stale memory with the screen left.
        assert_eq!(
            toggle_settings_transition(Screen::Statistics, Some(Screen::Home)),
            (Screen::Settings, Some(Screen::Statistics))
        );
    }

    #[test]
    fn toggle_settings_from_settings_returns_to_previous_or_home() {
        assert_eq!(
            toggle_settings_transition(Screen::Settings, Some(Screen::Persons)),
            (Screen::Persons, Some(Screen::Persons))
        );
        // No memory yet: default Home.
        assert_eq!(
            toggle_settings_transition(Screen::Settings, None),
            (Screen::Home, None)
        );
        // A poisoned Settings memory is discarded to Home.
        assert_eq!(
            toggle_settings_transition(Screen::Settings, Some(Screen::Settings)),
            (Screen::Home, None)
        );
    }

    #[test]
    fn toggle_settings_suppressed_on_wizard() {
        assert_eq!(
            toggle_settings_transition(Screen::Wizard, Some(Screen::Home)),
            (Screen::Wizard, Some(Screen::Home))
        );
        assert_eq!(
            toggle_settings_transition(Screen::Wizard, None),
            (Screen::Wizard, None)
        );
    }

    #[test]
    fn entering_settings_records_left_screen_unless_already_there() {
        assert_eq!(
            previous_after_entering_settings(Screen::Home, None),
            Some(Screen::Home)
        );
        // Header entry from Wizard records Wizard (suppression is a
        // shortcut-toggle rule, not a nav rule).
        assert_eq!(
            previous_after_entering_settings(Screen::Wizard, Some(Screen::Home)),
            Some(Screen::Wizard)
        );
        // Clicking 設定 while on Settings keeps the memory intact.
        assert_eq!(
            previous_after_entering_settings(Screen::Settings, Some(Screen::Persons)),
            Some(Screen::Persons)
        );
    }

    #[test]
    fn pure_modifier_keys_do_not_consume_capture() {
        for key in [Key::Control, Key::Meta, Key::Shift, Key::Alt] {
            assert!(is_pure_modifier_key(&key), "{key:?}");
        }
        for key in [
            Key::Character("d".to_string()),
            Key::Character(" ".to_string()),
            Key::Enter,
            Key::Escape,
            Key::Tab,
        ] {
            assert!(!is_pure_modifier_key(&key), "{key:?}");
        }
    }

    #[test]
    fn initial_ranges_are_angular_pipe_field_inits() {
        // Ruling (d): data-independent pipe-field inits —
        // duration/size/year {0, ∞}, timesPlayed {-1, ∞},
        // resolution {0, 4}, star {0, 6}.
        let ranges = initial_ranges();
        assert_eq!(ranges[0].left, 0.0);
        assert!(ranges[0].right.is_infinite());
        assert_eq!(ranges[1].left, 0.0);
        assert!(ranges[1].right.is_infinite());
        assert_eq!(ranges[2].left, -1.0);
        assert!(ranges[2].right.is_infinite());
        assert_eq!(ranges[3].left, 0.0);
        assert!(ranges[3].right.is_infinite());
        assert_eq!(
            ranges[4],
            crate::query::RangeState {
                left: 0.0,
                right: 4.0
            }
        );
        assert_eq!(
            ranges[5],
            crate::query::RangeState {
                left: 0.0,
                right: 6.0
            }
        );
        // Pure constants: a second call equals the first.
        assert_eq!(initial_ranges(), ranges);
    }

    #[test]
    fn range_snapshot_clamps_infinite_bounds_and_roundtrips() {
        // The pipe-field inits are open-ended (∞): serde_json writes
        // non-finite floats as null, which no longer loads as a
        // number, so the stored snapshot must stay finite.
        let init = crate::query::RangeState {
            left: -1.0,
            right: f64::INFINITY,
        };
        let stored = range_snapshot(init);
        assert!(stored.right.is_finite());
        let text = serde_json::to_string(&stored).unwrap();
        let back: RangeSnapshot = serde_json::from_str(&text).unwrap();
        assert_eq!(back, stored);
        let restored = range_state(back);
        assert_eq!(restored.left, -1.0);
        assert!(restored.right.is_infinite());
        assert!(restored.right > 0.0);
        // Finite bounds pass through unchanged.
        let finite = crate::query::RangeState {
            left: 1.5,
            right: 90.0,
        };
        assert_eq!(range_state(range_snapshot(finite)), finite);
        // The negative sentinel maps back to -∞, and a NaN bound
        // (only possible from a hand-built snapshot) reads as 0.
        assert_eq!(range_state(range_snapshot(init)).left, -1.0);
        let negative = range_snapshot(crate::query::RangeState {
            left: f64::NEG_INFINITY,
            right: 1.0,
        });
        assert!(range_state(negative).left.is_infinite());
        assert!(range_state(negative).left < 0.0);
        assert_eq!(
            range_state(RangeSnapshot {
                left: f64::NAN,
                right: 5.0
            })
            .left,
            0.0
        );
    }

    #[test]
    fn dup_mode_setting_roundtrips_and_defaults_to_length() {
        use crate::query::DupMode;
        for mode in [DupMode::Length, DupMode::Size, DupMode::Hash] {
            assert_eq!(dup_mode_from_setting(dup_mode_setting(mode)), mode);
        }
        assert_eq!(dup_mode_from_setting(""), DupMode::Length);
        assert_eq!(dup_mode_from_setting("unknown"), DupMode::Length);
        // The sort string reuses the existing setting conversion.
        use crate::query::SortMode;
        for mode in [SortMode::Default, SortMode::StarDesc, SortMode::Random] {
            assert_eq!(SortMode::from_setting(mode.to_setting()), mode);
        }
    }

    #[test]
    fn smart_bin_settings_toggles_cover_the_eight_restored_keys() {
        let filter = FilterSnapshot {
            range_enabled: RangeEnabled {
                duration: true,
                size: false,
                times_played: true,
                year: false,
                resolution: true,
                star: false,
            },
            show_only_favorites: true,
            show_only_playlist: false,
            ..FilterSnapshot::default()
        };
        let map: std::collections::HashMap<&str, bool> =
            smart_bin_settings_toggles(&filter).into_iter().collect();
        assert_eq!(map.len(), 8);
        assert_eq!(map["showOnlyFavorites"], true);
        assert_eq!(map["showOnlyPlaylist"], false);
        assert_eq!(map["durationFilter"], true);
        assert_eq!(map["sizeFilter"], false);
        assert_eq!(map["timesPlayedFilter"], true);
        assert_eq!(map["yearFilter"], false);
        assert_eq!(map["resolutionFilter"], true);
        assert_eq!(map["starFilter"], false);
    }

    #[test]
    fn connected_source_set_keeps_only_existing_dirs() {
        let existing = std::env::temp_dir();
        let missing = existing.join("vha-no-such-dir-7f3a9c1e");
        let hub = json!({
            "inputDirs": {
                "0": { "path": existing.to_string_lossy() },
                "2": { "path": missing.to_string_lossy() },
                "junk": { "path": existing.to_string_lossy() }
            }
        });
        let set = connected_source_set(&hub);
        assert!(set.contains(&0));
        assert!(!set.contains(&2));
        assert_eq!(set.len(), 1);
        assert!(connected_source_set(&json!({})).is_empty());
    }

    #[test]
    fn append_media_element_noops_without_images_array() {
        let mut hub = json!({ "hubName": "demo" });
        assert!(!append_media_element(&mut hub, json!({ "hash": "x" })));
        let mut hub = json!({ "images": "nope" });
        assert!(!append_media_element(&mut hub, json!({ "hash": "x" })));
    }

    #[test]
    fn photo_viewer_position_maps_hub_index_into_photo_list() {
        // `open_hub_item`'s photo branch sets `photo_viewer_open` to
        // the position within `photo_indices`, not the raw hub index:
        // videos and deleted photos do not occupy viewer slots.
        let images = json!([
            { "kind": "video", "hash": "v0" },
            { "kind": "photo", "hash": "p1" },
            { "kind": "photo", "deleted": true, "hash": "p2" },
            { "kind": "photo", "hash": "p3" }
        ]);
        assert_eq!(photo_viewer_position(&images, 1), Some(0));
        assert_eq!(photo_viewer_position(&images, 3), Some(1));
        // Non-photos (and deleted photos) have no viewer position.
        assert_eq!(photo_viewer_position(&images, 0), None);
        assert_eq!(photo_viewer_position(&images, 2), None);
        assert_eq!(photo_viewer_position(&images, 99), None);
    }

    #[test]
    fn initial_show_folders_defaults_false_and_reads_settings() {
        // Absent key (fresh settings) defaults false.
        assert!(!initial_show_folders(&json!({})));
        assert!(!initial_show_folders(&json!({ "buttonSettings": {} })));
        // Persisted on/off round-trips.
        assert!(initial_show_folders(
            &json!({ "buttonSettings": { "showFolders": { "toggled": true } } })
        ));
        assert!(!initial_show_folders(
            &json!({ "buttonSettings": { "showFolders": { "toggled": false } } })
        ));
        // Non-bool toggled values fall back to the default (false).
        assert!(!initial_show_folders(
            &json!({ "buttonSettings": { "showFolders": { "toggled": "yes" } } })
        ));
    }

    #[test]
    fn play_playlist_fails_before_launching_when_nothing_is_playable() {
        // A photo-only playlist has no playable video, so the call
        // fails before any .pls write or player launch - a pure unit
        // test of the Err shape (the Ok(None)/Ok(Some(note)) shapes
        // need a real launch and are covered by the gate instead).
        let playlist = crate::playlists::Playlist {
            id: "a".into(),
            name: "A".into(),
            pinned: false,
            items: vec![crate::playlists::PlaylistItem {
                hub_path: "h".into(),
                partial_path: String::new(),
                file_name: "p.jpg".into(),
                hash: "k".into(),
                path: "C:\\no-such-dir\\p.jpg".into(),
                title: "p.jpg".into(),
                kind: "photo".into(),
                added_at: 0,
                duration: None,
            }],
        };
        assert_eq!(
            play_playlist(&playlist, &json!({})).unwrap_err(),
            "再生できる動画がありません"
        );
    }
}
