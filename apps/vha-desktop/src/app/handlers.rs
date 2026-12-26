//! Event-bridge dispatch split from `app.rs` (Task 24): the old
//! `handle_event` matched every [`CoreEvent`] inline in one ~860-line
//! function with 57 parameters. This module keeps the routing intact:
//! [`handle_event`] is dispatch-only and forwards each variant to a
//! per-domain handler (`handle_*_event`). Each handler takes the same
//! `args` payload plus a small context struct holding only the Signals
//! its arms write (plain structs, following `app/startup.rs`), plus
//! the few non-Signal dependencies (`VhaState`, close snapshot, sink,
//! assets) as explicit parameters where its arms need them.
//!
//! Behavior contract (unchanged from the inline match):
//! - identical per-arm Signal writes, in the identical order;
//! - the final-object-returning arm still runs as one sequenced block
//!   (hub reset cascade + index-thread spawns + sidecar reload + face
//!   re-request + Home navigation) — it was not split further;
//! - unsaved-change surfacing (error dialog + status note) goes
//!   through [`save_hub_mutation`], shared with `open_hub_item` (in
//!   `app/open.rs`) and the tag/meta callbacks in the App body.
//!
//! `Signal` is `Copy` but `set`/`write` take `&mut self`, so handlers
//! copy the fields they write into local `let mut` bindings at entry
//! (the same idiom the pre-split code relied on with `mut` params).
//! Each handler takes `event` and restores the ORIGINAL per-variant
//! match arms in an inner `match event`: exactly the routed variant's
//! arm body runs (arm bodies are never concatenated across variants).

use dioxus::prelude::*;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use vha_core::events::CoreEvent;
use vha_core::semantic::SemanticEntry;
use vha_core::state::VhaState;

use crate::close_state::{
    flush_pending_scan_save, record_hub_mutation, record_hub_opened, save_hub_object,
    save_settings_edit, CloseSnapshot, ScanSaveOutcome,
};
use crate::i18n::{t, t_args};

use super::{
    append_media_element, arg_text, arg_u64, connected_source_set, find_media_index,
    importing_after_progress, initial_ranges, ErrorDialog, Screen, HUB_SAVE_DEBOUNCE,
};

/// Outcome of [`save_hub_mutation`]: which branch the save took, so
/// callers that only note success (the rename reply) can branch on it
/// without re-reading Signals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HubSaveOutcome {
    /// No hub path recorded: snapshot recorded dirty, note shown, no write.
    NoPath,
    /// `save_hub_object` succeeded.
    Saved,
    /// `save_hub_object` failed: error dialog + note shown, snapshot dirty.
    Failed,
}

/// Persist one already-applied hub mutation (the Signal is set by the
/// caller before this runs), with the exact surfacing the inline code
/// repeated for open / rename / tag / meta:
/// - empty hub path: record the mutation in the close snapshot and
///   note `"{label}: no hub path recorded; {noun} not saved"`;
/// - save error: error dialog (`app.saveHubFailed`, details = error)
///   and note `"{label}: save failed ({noun} visible but unsaved): {error}"`
///   (the snapshot stays dirty for close-retry, per `save_hub_object`);
/// - success: no dialog and no note here — the caller notes its own
///   success line, exactly as before.
///
/// Ordering note: callers mutate + set the Signal BEFORE calling, so
/// the increment-before-launchability-check behavior of `open` (play
/// counters bump even when the launch then fails) is preserved; this
/// helper only moves the save+surfacing tail, never the mutation.
pub(crate) fn save_hub_mutation(
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    hub_path: &Signal<String>,
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    updated: &Value,
    label: &str,
    noun: &str,
) -> HubSaveOutcome {
    if hub_path.read().is_empty() {
        record_hub_mutation(snapshot, updated);
        status_note.set(format!("{label}: no hub path recorded; {noun} not saved"));
        return HubSaveOutcome::NoPath;
    }
    match save_hub_object(snapshot, updated) {
        Ok(()) => HubSaveOutcome::Saved,
        Err(error) => {
            error_dialog.set(Some(ErrorDialog {
                title: t("common.error"),
                content: t("app.saveHubFailed"),
                details: error.clone(),
            }));
            status_note.set(format!(
                "{label}: save failed ({noun} visible but unsaved): {error}"
            ));
            HubSaveOutcome::Failed
        }
    }
}

/// Signals for the dialog arms (show-msg-dialog / file-not-found).
/// `Signal` is `Copy`; `set`/`write` take `&mut self`, so handlers make
/// local `let mut` copies of fields (same idiom as the pre-split code).
#[derive(Clone)]
pub(crate) struct DialogCtx {
    pub(crate) error_dialog: Signal<Option<ErrorDialog>>,
    pub(crate) status_note: Signal<String>,
}

/// Signals for the import-lifecycle arms.
#[derive(Clone)]
pub(crate) struct ImportCtx {
    pub(crate) progress_text: Signal<String>,
    pub(crate) importing: Signal<bool>,
    pub(crate) media_epoch: Signal<u64>,
    pub(crate) status_note: Signal<String>,
}

/// Signals for the hub-lifecycle arms. This is the one wide context: the
/// final-object-returning arm resets every hub-scoped Signal, so its
/// field set is genuinely hub-scoped state, not a pass-through bundle.
#[derive(Clone)]
#[allow(dead_code)]
pub(crate) struct HubCtx {
    pub(crate) hub_object: Signal<Option<Value>>,
    pub(crate) hub_path: Signal<String>,
    pub(crate) status_note: Signal<String>,
    pub(crate) settings: Signal<Value>,
    pub(crate) screen: Signal<Screen>,
    pub(crate) face_index: Signal<Value>,
    pub(crate) face_model_status: Signal<Value>,
    pub(crate) face_person_filter: Signal<String>,
    pub(crate) tag_union: Signal<Vec<String>>,
    pub(crate) tag_intersection: Signal<Vec<String>>,
    pub(crate) tag_exclusion: Signal<Vec<String>>,
    pub(crate) batch_mode: Signal<bool>,
    pub(crate) tag_selection: Signal<std::collections::HashSet<usize>>,
    pub(crate) face_faces: Signal<Value>,
    pub(crate) face_faces_person: Signal<String>,
    pub(crate) face_download: Signal<Value>,
    pub(crate) face_batch_result: Signal<Value>,
    pub(crate) face_index_version: Signal<u64>,
    pub(crate) transcription_progress: Signal<Option<crate::home::TranscriptionProgress>>,
    pub(crate) semantic_progress: Signal<Option<crate::home::SemanticProgress>>,
    pub(crate) semantic_index: Signal<Arc<std::collections::HashMap<String, SemanticEntry>>>,
    pub(crate) semantic_query: Signal<String>,
    pub(crate) similar_target: Signal<Option<String>>,
    pub(crate) semantic_embedding: Signal<Option<(String, Arc<Vec<f32>>)>>,
    pub(crate) transcript_index: Signal<Arc<std::collections::HashMap<String, String>>>,
    pub(crate) transcript_tokens: Signal<Vec<String>>,
    pub(crate) extended_properties: Signal<crate::extended_properties::ExtendedPropertiesFile>,
    pub(crate) extended_property_tokens: Signal<Vec<String>>,
    pub(crate) extended_properties_load_failed: Signal<bool>,
    pub(crate) photo_viewer_open: Signal<Option<usize>>,
    pub(crate) folder_union: Signal<Vec<String>>,
    pub(crate) folder_intersection: Signal<Vec<String>>,
    pub(crate) folder_exclusion: Signal<Vec<String>>,
    pub(crate) file_union: Signal<Vec<String>>,
    pub(crate) file_intersection: Signal<Vec<String>>,
    pub(crate) file_exclusion: Signal<Vec<String>>,
    pub(crate) notes_tokens: Signal<Vec<String>>,
    pub(crate) duration_range: Signal<crate::query::RangeState>,
    pub(crate) size_range: Signal<crate::query::RangeState>,
    pub(crate) times_played_range: Signal<crate::query::RangeState>,
    pub(crate) year_range: Signal<crate::query::RangeState>,
    pub(crate) resolution_range: Signal<crate::query::RangeState>,
    pub(crate) star_range: Signal<crate::query::RangeState>,
    pub(crate) connected_sources: Signal<std::collections::HashSet<i64>>,
    pub(crate) folder_path: Signal<String>,
    pub(crate) screenshots_deleted: Signal<Option<u64>>,
}

/// Signal for the settings-returning arm.
#[derive(Clone)]
pub(crate) struct SettingsCtx {
    pub(crate) settings: Signal<Value>,
}

/// Signals for the face arms (plus the two non-face download routers).
#[derive(Clone)]
pub(crate) struct FaceCtx {
    pub(crate) face_index: Signal<Value>,
    pub(crate) face_model_status: Signal<Value>,
    pub(crate) face_faces: Signal<Value>,
    pub(crate) face_faces_person: Signal<String>,
    pub(crate) face_download: Signal<Value>,
    pub(crate) face_batch_result: Signal<Value>,
    pub(crate) face_index_version: Signal<u64>,
    pub(crate) semantic_download: Signal<Value>,
    pub(crate) asr_download: Signal<Value>,
}

/// Signals for the media-ops arms.
#[derive(Clone)]
pub(crate) struct MediaCtx {
    pub(crate) hub_object: Signal<Option<Value>>,
    pub(crate) hub_path: Signal<String>,
    pub(crate) status_note: Signal<String>,
    pub(crate) error_dialog: Signal<Option<ErrorDialog>>,
    pub(crate) media_epoch: Signal<u64>,
    pub(crate) tag_selection: Signal<std::collections::HashSet<usize>>,
    pub(crate) screenshots_deleted: Signal<Option<u64>>,
}

/// Signals for the transcription arms.
#[derive(Clone)]
pub(crate) struct TranscriptionCtx {
    pub(crate) transcription_progress: Signal<Option<crate::home::TranscriptionProgress>>,
    pub(crate) transcript_version: Signal<u64>,
    pub(crate) transcript_index: Signal<Arc<std::collections::HashMap<String, String>>>,
    pub(crate) hub_object: Signal<Option<Value>>,
    pub(crate) hub_path: Signal<String>,
    pub(crate) status_note: Signal<String>,
}

/// Signals for the semantic arms.
#[derive(Clone)]
pub(crate) struct SemanticCtx {
    pub(crate) semantic_progress: Signal<Option<crate::home::SemanticProgress>>,
    pub(crate) semantic_index: Signal<Arc<std::collections::HashMap<String, SemanticEntry>>>,
    pub(crate) hub_object: Signal<Option<Value>>,
    pub(crate) hub_path: Signal<String>,
    pub(crate) status_note: Signal<String>,
}

/// Dialog arms (show-msg-dialog / file-not-found): error-dialog writes.
fn handle_dialog_event(event: CoreEvent, args: Vec<Value>, ctx: &DialogCtx) {
    let mut error_dialog = ctx.error_dialog;
    match event {
        // args: [title, content, details] exactly as core emits them.
        CoreEvent::ShowMsgDialog => {
            error_dialog.set(Some(ErrorDialog {
                title: arg_text(&args, 0),
                content: arg_text(&args, 1),
                details: arg_text(&args, 2),
            }));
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
        // Dispatch invariant: the outer handle_event match routes only
        // this handler's variants here, so this arm is unreachable.
        _ => unreachable!("handle_dialog_event only receives ShowMsgDialog/FileNotFound from handle_event dispatch"),
    }
}

/// Import lifecycle arms (progress stages, please-fix-hub-name reset).
fn handle_import_event(event: CoreEvent, args: Vec<Value>, ctx: &ImportCtx) {
    let mut progress_text = ctx.progress_text;
    let mut importing = ctx.importing;
    let mut media_epoch = ctx.media_epoch;
    let mut status_note = ctx.status_note;
    match event {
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
            let importing_now = *ctx.importing.read();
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
        // Core emits this (no args) when the wizard hub name already
        // exists; its own show-msg-dialog accompanies it. Angular
        // resets importStage='done' (home.component.ts:508-512),
        // re-enabling Create — mirror that here.
        CoreEvent::PleaseFixHubName => {
            importing.set(false);
            status_note.set("hub already exists: please choose a different name".to_string());
        }
        // Dispatch invariant: the outer handle_event match routes only
        // this handler's variants here, so this arm is unreachable.
        _ => unreachable!("handle_import_event only receives ImportProgressUpdate/PleaseFixHubName from handle_event dispatch"),
    }
}

/// Hub lifecycle arms: hub-open reset cascade, wizard fallback, directory notice,
/// scan accumulation, and the warm-open-from-OS flush+open. The inner match restores
/// the original per-variant arms: exactly one body runs per event. The
/// final-object-returning arm stays one sequenced block (hub-scoped resets +
/// index-thread spawns + sidecar reload + face re-request + Home navigation).
fn handle_hub_event(
    event: CoreEvent,
    args: Vec<Value>,
    state: &Arc<VhaState>,
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    sink: &Arc<dyn vha_core::EventSink>,
    assets: &Arc<dyn vha_core::AssetAccess>,
    ctx: &HubCtx,
) {
    let mut hub_object = ctx.hub_object;
    let mut hub_path = ctx.hub_path;
    let mut status_note = ctx.status_note;
    let mut settings = ctx.settings;
    let mut face_index = ctx.face_index;
    let mut face_model_status = ctx.face_model_status;
    let mut face_faces = ctx.face_faces;
    let mut face_faces_person = ctx.face_faces_person;
    let mut face_download = ctx.face_download;
    let mut face_batch_result = ctx.face_batch_result;
    let mut face_person_filter = ctx.face_person_filter;
    let mut tag_union = ctx.tag_union;
    let mut tag_intersection = ctx.tag_intersection;
    let mut tag_exclusion = ctx.tag_exclusion;
    let mut batch_mode = ctx.batch_mode;
    let mut tag_selection = ctx.tag_selection;
    let mut folder_union = ctx.folder_union;
    let mut folder_intersection = ctx.folder_intersection;
    let mut folder_exclusion = ctx.folder_exclusion;
    let mut file_union = ctx.file_union;
    let mut file_intersection = ctx.file_intersection;
    let mut file_exclusion = ctx.file_exclusion;
    let mut notes_tokens = ctx.notes_tokens;
    let mut transcript_tokens = ctx.transcript_tokens;
    let mut transcript_index = ctx.transcript_index;
    let mut semantic_index = ctx.semantic_index;
    let mut extended_property_tokens = ctx.extended_property_tokens;
    let mut extended_properties = ctx.extended_properties;
    let mut extended_properties_load_failed = ctx.extended_properties_load_failed;
    let mut duration_range = ctx.duration_range;
    let mut size_range = ctx.size_range;
    let mut times_played_range = ctx.times_played_range;
    let mut year_range = ctx.year_range;
    let mut resolution_range = ctx.resolution_range;
    let mut star_range = ctx.star_range;
    let mut connected_sources = ctx.connected_sources;
    let mut photo_viewer_open = ctx.photo_viewer_open;
    let mut transcription_progress = ctx.transcription_progress;
    let mut semantic_progress = ctx.semantic_progress;
    let mut semantic_query = ctx.semantic_query;
    let mut similar_target = ctx.similar_target;
    let mut semantic_embedding = ctx.semantic_embedding;
    let mut folder_path = ctx.folder_path;
    let mut screenshots_deleted = ctx.screenshots_deleted;
    let mut face_index_version = ctx.face_index_version;
    let mut screen = ctx.screen;
    match event {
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
            let transcript_index_build = hub_value.as_ref().map(|hub| (path.clone(), hub.clone()));
            // Same owned snapshot for the semantic embedding index.
            let semantic_index_build = hub_value.as_ref().map(|hub| (path.clone(), hub.clone()));
            // Same owned snapshot for the extended-properties sidecar
            // (loaded below, after the hub value moves into its Signal).
            let extended_properties_load =
                hub_value.as_ref().map(|hub| (path.clone(), hub.clone()));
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
                        if *ctx.settings.read() != merged {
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
                        let _ = tx.send(crate::home::transcript_index_for(&index_path, &index_hub));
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
                        let _ = tx.send(crate::home::semantic_index_for(&index_path, &index_hub));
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
                            Err(error) => status_signal
                                .set(t_args("app.semanticIndexLoadFailed", &[("error", &error)])),
                        }
                    });
                }
                None => semantic_index.set(Arc::new(std::collections::HashMap::new())),
            }
            // Extended properties are hub-scoped like the transcript
            // index: the filter tokens clear and the sidecar reloads from
            // the incoming hub's asset folder. A corrupt sidecar leaves an
            // empty in-memory file, sets the load-failed flag that blocks
            // every save (never overwrite the user's data) and says so in
            // the status note.
            extended_property_tokens.set(Vec::new());
            let extended_load =
                extended_properties_load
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
            status_note.set(format!("directory connected: {}", arg_text(&args, 1)));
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
                                status_note_for_save.set(format!("scan results not saved yet: {e}"))
                            }
                            _ => {}
                        }
                    });
                }
            }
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
                if let Err(error) =
                    crate::close_state::flush_previous_hub_before_open(snapshot, state, sink)
                {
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
        // Dispatch invariant: the outer handle_event match routes only
        // this handler's variants here, so this arm is unreachable.
        _ => unreachable!("handle_hub_event only receives FinalObjectReturning/PleaseOpenWizard/DirectoryNowConnected/NewVideoMeta/OpenHubFileFromOs from handle_event dispatch"),
    }
}

/// Settings arm (settings-returning snapshot mirror).
fn handle_settings_event(
    event: CoreEvent,
    args: Vec<Value>,
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    ctx: &SettingsCtx,
) {
    let mut settings = ctx.settings;
    match event {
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
        // Dispatch invariant: the outer handle_event match routes only
        // this handler's variants here, so this arm is unreachable.
        _ => unreachable!(
            "handle_settings_event only receives SettingsReturning from handle_event dispatch"
        ),
    }
}

/// Face arms: index/batch/status payloads, the shared download-progress router,
/// the scan-finished re-request and the two sink loopback forwards.
fn handle_face_event(
    event: CoreEvent,
    args: Vec<Value>,
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    ctx: &FaceCtx,
) {
    let mut face_index = ctx.face_index;
    let mut face_index_version = ctx.face_index_version;
    let mut face_batch_result = ctx.face_batch_result;
    let mut face_model_status = ctx.face_model_status;
    let mut face_faces_person = ctx.face_faces_person;
    let mut face_faces = ctx.face_faces;
    let mut asr_download = ctx.asr_download;
    let mut semantic_download = ctx.semantic_download;
    let mut face_download = ctx.face_download;
    match event {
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
            } else {
                face_download.set(payload);
            }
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
        // Dispatch invariant: the outer handle_event match routes only
        // this handler's variants here, so this arm is unreachable.
        _ => unreachable!(
            "handle_face_event only receives its 8 face variants from handle_event dispatch"
        ),
    }
}

/// Media-ops arms: rename reply (immediate save via save_hub_mutation),
/// file-deleted (debounced save), thumbnail-replaced epoch bump and the
/// screenshot-sweep counter.
fn handle_media_event(
    event: CoreEvent,
    args: Vec<Value>,
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    ctx: &MediaCtx,
) {
    let mut hub_object = ctx.hub_object;
    let mut status_note = ctx.status_note;
    let mut tag_selection = ctx.tag_selection;
    let mut media_epoch = ctx.media_epoch;
    let mut screenshots_deleted = ctx.screenshots_deleted;
    let mut error_dialog = ctx.error_dialog;
    match event {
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
                Some(Value::Number(number)) => number.as_u64().map(|value| value as usize),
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
                    let mut updated = ctx.hub_object.read().clone();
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
                        if matches!(
                            save_hub_mutation(
                                snapshot,
                                &ctx.hub_path,
                                &mut error_dialog,
                                &mut status_note,
                                &updated,
                                "rename",
                                "change"
                            ),
                            HubSaveOutcome::Saved
                        ) {
                            status_note.set(format!("renamed: {old_file_name} -> {rename_to}"));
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
                let mut updated = ctx.hub_object.read().clone();
                let marked = updated.as_mut().and_then(|hub| {
                    let images = hub.get("images")?.as_array()?;
                    let index = find_media_index(images, &item)?;
                    crate::home::mark_deleted(hub, index).then_some(index)
                });
                if let Some(index) = marked {
                    tag_selection.write().remove(&index);
                    let updated = updated.expect("marked implies a hub value");
                    hub_object.set(Some(updated.clone()));
                    if ctx.hub_path.read().is_empty() {
                        record_hub_mutation(snapshot, &updated);
                        status_note.set("delete: no hub path recorded; change not saved".to_string());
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
                        let keep_error = status_note
                            .read()
                            .starts_with(&t("home.delete.failedPrefix"));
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
        // Dispatch invariant: the outer handle_event match routes only
        // this handler's variants here, so this arm is unreachable.
        _ => unreachable!("handle_media_event only receives RenameFileResponse/FileDeleted/ThumbnailReplaced/NumberOfScreenshotsDeleted from handle_event dispatch"),
    }
}

/// Transcription arms: queue progress, per-item sidecar/index refresh, run-level errors.
fn handle_transcription_event(event: CoreEvent, args: Vec<Value>, ctx: &TranscriptionCtx) {
    let mut transcription_progress = ctx.transcription_progress;
    let mut transcript_version = ctx.transcript_version;
    let mut transcript_index = ctx.transcript_index;
    let mut status_note = ctx.status_note;
    match event {
        // args: [done, total, fileName]; the item at `done` is starting.
        CoreEvent::TranscriptionProgress => {
            let progress = ctx.transcription_progress.read().clone();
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
                let hub_now = ctx.hub_object.read().clone();
                if let Some(hub) = hub_now {
                    let hub_path_now = ctx.hub_path.read().clone();
                    let mut index = transcript_index.write();
                    crate::home::refresh_transcript_index(
                        Arc::make_mut(&mut index),
                        &hub_path_now,
                        &hub,
                        &hash,
                    );
                }
            }
            let progress = ctx.transcription_progress.read().clone();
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
            let progress = ctx.transcription_progress.read().clone();
            transcription_progress.set(crate::home::transcription_event_applied(
                &progress,
                &crate::home::TranscriptionEvent::Error { hash },
            ));
        }
        // Dispatch invariant: the outer handle_event match routes only
        // this handler's variants here, so this arm is unreachable.
        _ => unreachable!("handle_transcription_event only receives TranscriptionProgress/TranscriptionDone/TranscriptionError from handle_event dispatch"),
    }
}

/// Semantic arms: index-queue progress, per-item index refresh, run-level errors.
fn handle_semantic_event(event: CoreEvent, args: Vec<Value>, ctx: &SemanticCtx) {
    let mut semantic_progress = ctx.semantic_progress;
    let mut semantic_index = ctx.semantic_index;
    let mut status_note = ctx.status_note;
    match event {
        // args: [done, total, fileName]; the item at `done` is starting.
        CoreEvent::SemanticProgress => {
            let progress = ctx.semantic_progress.read().clone();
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
                let hub_now = ctx.hub_object.read().clone();
                if let Some(hub) = hub_now {
                    let hub_path_now = ctx.hub_path.read().clone();
                    let mut index = semantic_index.write();
                    crate::home::refresh_semantic_index(
                        Arc::make_mut(&mut index),
                        &hub_path_now,
                        &hub,
                        &hash,
                    );
                }
            }
            let progress = ctx.semantic_progress.read().clone();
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
            let progress = ctx.semantic_progress.read().clone();
            semantic_progress.set(crate::home::semantic_event_applied(
                &progress,
                &crate::home::SemanticEvent::Error { hash },
            ));
        }
        // Dispatch invariant: the outer handle_event match routes only
        // this handler's variants here, so this arm is unreachable.
        _ => unreachable!("handle_semantic_event only receives SemanticProgress/SemanticDone/SemanticError from handle_event dispatch"),
    }
}

/// Context for the explicit no-op scan arm (it writes no Signal).
#[derive(Clone)]
pub(crate) struct NoopCtx {}

/// Explicit no-op scan bookkeeping arm: logged and dropped, exactly as before.
fn handle_scan_noop_event(event: CoreEvent, args: Vec<Value>, ctx: &NoopCtx) {
    match event {
        // Scan bookkeeping with no shell-side action yet: kept as
        // explicit no-ops (with the old dropped-channel log) so the
        // exhaustive match stays the single list of routed channels.
        CoreEvent::StartedWatchingThisDir | CoreEvent::AllFilesFoundInDir => {
            eprintln!(
                "vha-desktop: unhandled event channel '{}' (dropped)",
                event.channel_name()
            );
        }
        // Dispatch invariant: the outer handle_event match routes only
        // this handler's variants here, so this arm is unreachable.
        _ => unreachable!("handle_scan_noop_event only receives StartedWatchingThisDir/AllFilesFoundInDir from handle_event dispatch"),
    }
}

/// Route one core emission into the shell Signals. Called only from the
/// `use_future` recv loop in the App (Dioxus runtime), which logs and
/// drops channels that [`CoreEvent::from_channel`] does not know.
///
/// Dispatch-only since Task 24: every arm forwards to its per-domain
/// handler with the same Signal values the inline match captured.
/// The unwritten-per-domain Signals are simply not passed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_event(
    event: CoreEvent,
    args: Vec<Value>,
    dialog: DialogCtx,
    import: ImportCtx,
    hub: HubCtx,
    settings_ctx: SettingsCtx,
    face: FaceCtx,
    media: MediaCtx,
    transcription: TranscriptionCtx,
    semantic: SemanticCtx,
    state: &Arc<VhaState>,
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    sink: &Arc<dyn vha_core::EventSink>,
    assets: &Arc<dyn vha_core::AssetAccess>,
) {
    match event {
        CoreEvent::ShowMsgDialog | CoreEvent::FileNotFound => {
            handle_dialog_event(event, args, &dialog);
        }
        CoreEvent::ImportProgressUpdate | CoreEvent::PleaseFixHubName => {
            handle_import_event(event, args, &import);
        }
        CoreEvent::FinalObjectReturning
        | CoreEvent::PleaseOpenWizard
        | CoreEvent::DirectoryNowConnected
        | CoreEvent::NewVideoMeta
        | CoreEvent::OpenHubFileFromOs => {
            handle_hub_event(event, args, state, snapshot, sink, assets, &hub);
        }
        CoreEvent::SettingsReturning => {
            handle_settings_event(event, args, snapshot, &settings_ctx);
        }
        CoreEvent::FaceIndexReturning
        | CoreEvent::FaceBatchResult
        | CoreEvent::FaceModelStatusReturning
        | CoreEvent::FacePersonFacesReturning
        | CoreEvent::FaceDownloadProgress
        | CoreEvent::FaceIndexUpdated
        | CoreEvent::FaceGetIndex
        | CoreEvent::FaceGetModelStatus => {
            handle_face_event(event, args, state, sink, &face);
        }
        CoreEvent::TranscriptionProgress
        | CoreEvent::TranscriptionDone
        | CoreEvent::TranscriptionError => {
            handle_transcription_event(event, args, &transcription);
        }
        CoreEvent::SemanticProgress | CoreEvent::SemanticDone | CoreEvent::SemanticError => {
            handle_semantic_event(event, args, &semantic);
        }
        CoreEvent::RenameFileResponse
        | CoreEvent::FileDeleted
        | CoreEvent::ThumbnailReplaced
        | CoreEvent::NumberOfScreenshotsDeleted => {
            handle_media_event(event, args, snapshot, &media);
        }
        // Explicit no-ops (no catch-all): logged and dropped, as before.
        CoreEvent::StartedWatchingThisDir | CoreEvent::AllFilesFoundInDir => {
            handle_scan_noop_event(event, args, &NoopCtx {});
        }
    }
}
