//! Persons / face view-model helpers (Phase 3 Slice 2, Task 2):
//! pure conversions from the core slim face-index payload
//! (`{index:{persons[],videos{hash:{groups[]}}}, modelMismatch, stats}`)
//! into view models, orderings, labels, crop-kind selection, and
//! face-settings defaults; plus the Persons screen view (Task 4)
//! consuming them and the detected-faces viewer panel (Task 5).
//! The pure conversions themselves live in `persons_vm` (Phase 5 Task 17) and are re-exported below.

use std::sync::Arc;

use dioxus::prelude::*;
use serde_json::{json, Value};
use vha_core::state::VhaState;

use crate::i18n::{t, t_args};

#[path = "persons_vm.rs"]
mod persons_vm;

use persons_vm::earliest_time_by_person;
pub(crate) use persons_vm::{
    attributes_label, batch_note, crop_kind_for, display_crop_face_ids, format_time, group_key,
    groups_for_person, join_player_args, looks_like_for_group, match_threshold_from_settings,
    person_faces_view, persons_from_payload, scan_settled_note, scan_start_error_note,
    screen_person_ids, seek_args_for_player, sidebar_person_ids, unassigned_groups,
    with_face_defaults, BatchMode, GroupVm, LookAlikeVm, PersonFaceVm, PersonVm,
};

/// `Arc<dyn EventSink>` prop wrapper: Dioxus component props must
/// implement `PartialEq` (memoization compare), which the trait
/// object does not. Equality is pointer identity — the same shared
/// instance across renders compares equal (mirrors
/// `settings::SharedState`).
#[derive(Clone)]
pub(crate) struct SharedSink(pub Arc<dyn vha_core::EventSink>);

impl PartialEq for SharedSink {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for SharedSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SharedSink")
    }
}

/// Whether a click carries Ctrl or Meta (Angular merge-select):
/// Dioxus 0.7.10 desktop events serialize `ctrl_key`/`meta_key`
/// through `SerializedPointInteraction` and `ModifiersInteraction`
/// exposes them here (compile-probed; explicit merge checkboxes
/// also exist in merge mode as the fallback path).
fn ctrl_or_meta(event: &MouseEvent) -> bool {
    let modifiers = event.modifiers();
    modifiers.contains(Modifiers::CONTROL) || modifiers.contains(Modifiers::META)
}

/// `face-rename-person(state, sink, [personId, name])` (handlers.rs).
fn rename_person(state: &Arc<VhaState>, sink: &Arc<dyn vha_core::EventSink>, id: &str, name: &str) {
    let _ = vha_core::handlers::face_rename_person(
        state,
        sink,
        vec![
            Value::String(id.to_string()),
            Value::String(name.to_string()),
        ],
    );
}

/// `face-set-person-hidden(state, sink, [personId, flag])`.
fn set_person_hidden(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    id: &str,
    hidden: bool,
) {
    let _ = vha_core::handlers::face_set_person_hidden(
        state,
        sink,
        vec![Value::String(id.to_string()), Value::Bool(hidden)],
    );
}

/// `face-merge-persons(state, sink, [ids])`.
fn merge_persons(state: &Arc<VhaState>, sink: &Arc<dyn vha_core::EventSink>, ids: &[String]) {
    let _ = vha_core::handlers::face_merge_persons(
        state,
        sink,
        vec![Value::Array(
            ids.iter().cloned().map(Value::String).collect(),
        )],
    );
}

/// `face-split-person(state, sink, [personId, groupKeys])`.
fn split_person(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    id: &str,
    group_keys: &[String],
) {
    let _ = vha_core::handlers::face_split_person(
        state,
        sink,
        vec![
            Value::String(id.to_string()),
            Value::Array(group_keys.iter().cloned().map(Value::String).collect()),
        ],
    );
}

/// `face-move-groups(state, sink, [groupKeys, targetId|null])`:
/// `None` target is the unassigned move (null arg).
fn move_groups(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    group_keys: &[String],
    target: Option<&str>,
) {
    let _ = vha_core::handlers::face_move_groups(
        state,
        sink,
        vec![
            Value::Array(group_keys.iter().cloned().map(Value::String).collect()),
            target
                .map(|t| Value::String(t.to_string()))
                .unwrap_or(Value::Null),
        ],
    );
}

/// `face-set-person-representative(state, sink, [personId, faceId])`.
fn set_person_representative(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    id: &str,
    face_id: &str,
) {
    let _ = vha_core::handlers::face_set_person_representative(
        state,
        sink,
        vec![
            Value::String(id.to_string()),
            Value::String(face_id.to_string()),
        ],
    );
}

/// `face-set-face-excluded(state, sink, [faceId, excluded])`:
/// mark a face as a false detection (`true`) or restore it
/// (`false`); the core worker refreshes both the index and the
/// person-faces list afterwards.
fn set_face_excluded(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    face_id: &str,
    excluded: bool,
) {
    let _ = vha_core::handlers::face_set_face_excluded(
        state,
        sink,
        vec![Value::String(face_id.to_string()), Value::Bool(excluded)],
    );
}

/// `face-batch-learn(state, sink)`: prepare matching references.
fn batch_learn(state: &Arc<VhaState>, sink: &Arc<dyn vha_core::EventSink>) -> Result<(), String> {
    vha_core::handlers::face_batch_learn(state, sink)
}

/// `face-batch-assign(state, sink, [threshold])`: auto-assign matched
/// unassigned groups.
fn batch_assign(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    threshold: f64,
) -> Result<(), String> {
    vha_core::handlers::face_batch_assign(state, sink, vec![json!(threshold)])
}

/// `face-batch-delete-unfaced-thumbnails(state, sink)`: sweep hub
/// thumbnails of videos without faces.
fn batch_delete_unfaced_thumbnails(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
) -> Result<(), String> {
    vha_core::handlers::face_batch_delete_unfaced_thumbnails(state, sink)
}

/// `face-get-person-faces(state, sink, [personId])` for the
/// detected-faces viewer; the reply lands on
/// `face-person-faces-returning` in app.rs.
fn request_person_faces(state: &Arc<VhaState>, sink: &Arc<dyn vha_core::EventSink>, id: &str) {
    let _ =
        vha_core::handlers::face_get_person_faces(state, sink, vec![Value::String(id.to_string())]);
}

/// Scan-family calls all pass `hub_object["images"]` verbatim
/// (spec amendment; the caller supplies that cloned value).
fn scan_now(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    images: &Value,
) -> Result<(), String> {
    vha_core::handlers::face_scan_request(state, sink, vec![images.clone()])
}

/// Note under the Scan now button while a scan runs. Cleared when the
/// next `face-index-returning` bumps `face_index_version`.
const SCAN_PENDING_KEY: &str = "persons.scanPending";

/// Note when the completion signal never arrives (worker died, index
/// request failed): the pending state is released after this timeout.
const SCAN_TIMEOUT_KEY: &str = "persons.scanTimeout";
const SCAN_TIMEOUT_SECS: u64 = 600;

/// Batch counterpart of the scan timeout note.
const BATCH_TIMEOUT_KEY: &str = "persons.batchTimeout";

/// Failsafe for background passes: if no completion event arrives,
/// release the pending state after the timeout with an explanatory note.
fn release_pending_after_timeout(
    mut pending: Signal<bool>,
    mut note: Signal<String>,
    timeout_note: String,
) {
    spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(SCAN_TIMEOUT_SECS)).await;
        if *pending.read() {
            pending.set(false);
            note.set(timeout_note);
        }
    });
}

fn recluster(state: &Arc<VhaState>, sink: &Arc<dyn vha_core::EventSink>, images: &Value) {
    let _ = vha_core::handlers::face_recluster(state, sink, vec![images.clone()]);
}

fn recalculate_attributes(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    images: &Value,
) {
    let _ = vha_core::handlers::face_attributes_request(state, sink, vec![images.clone()]);
}

/// Time-chip playback: find the element by hash in the hub images,
/// resolve its full path, and launch through the existing core open
/// paths carrying the seek args — `open_media_at_timestamp(sink,
/// [player, fullPath, argsString])` for a preferred player (core
/// re-splits the string quote-aware), else `open_media_file(sink,
/// [fullPath])` (the OS default, no seek possible). This is
/// navigation, not a Play: `timesPlayed` is deliberately NOT
/// incremented and the hub object is not saved.
fn play_group_at(
    hub_object: &Value,
    video_hash: &str,
    t_secs: f64,
    preferred_player: &str,
    player_args_template: &str,
    sink: &Arc<dyn vha_core::EventSink>,
    settings: &Value,
) {
    let items = crate::home::map_images(hub_object);
    let Some(item) = items.iter().find(|item| item.hash == video_hash) else {
        return;
    };
    let Some(full_path) = crate::home::full_path_for(hub_object, item) else {
        return;
    };
    let full_path =
        crate::path_resolve::resolve_playback_path(settings, &full_path.to_string_lossy());
    let opener: Arc<dyn vha_core::Opener> = Arc::new(crate::sink::ShellOpener);
    if preferred_player.is_empty() {
        let _ = vha_core::handlers::open_media_file(sink, &opener, vec![Value::String(full_path)]);
    } else {
        let args = join_player_args(&seek_args_for_player(
            preferred_player,
            player_args_template,
            t_secs,
        ));
        let _ = vha_core::handlers::open_media_at_timestamp(
            sink,
            &opener,
            vec![
                Value::String(preferred_player.to_string()),
                Value::String(full_path),
                Value::String(args),
            ],
        );
    }
}

/// Persons screen (Phase 3 Slice 2, Task 4): person cards with
/// inline rename / hide, per-person groups panel (time-chip seek
/// playback, representative pinning, split/move with two-click
/// arms), unassigned panel, and merge mode. Task 5 adds the
/// detected-faces viewer panel (below the cards): the per-card
/// button sets `face_faces_person`, clears the cached faces and
/// the viewer selection, and requests the faces; the panel grids
/// the aligned crops with badges/rings recomputed from the current
/// slim index on every render (an index receipt never clears the
/// faces cache — spec amendment). Plain click selects a face and
/// pins it as the person's representative when non-excluded;
/// Ctrl/Meta+click toggles multi-selection for the toolbar
/// actions (Mark false detection / Restore / Use as thumbnail).
/// Closing the panel or switching hub/person clears the local
/// viewer selection (hub switch also unmounts this view).
///
/// Two-click arms (merge / group split-move) reset on selection
/// change (every toggle handler clears the arm), on panel close,
/// on screen leave (this component unmounts, dropping its local
/// Signals), and on any new `face_index` payload (the
/// `face_index_version` effect below, bumped by app.rs in the
/// `face-index-returning` arm — merge selection resets there too).
///
/// Model mismatch is read from the RAW payload
/// (`face_index["modelMismatch"] == true`), never inferred from the
/// (mismatch-zeroed) helpers: while mismatched, the scan-family
/// header/empty-state buttons are disabled with an explanatory
/// note, because a core scan on mismatch would reset face data
/// (the UI gate is the protection); likewise the viewer's
/// pin/exclude/restore actions are disabled (core writers no-op
/// on mismatch internally, so selection still works).
#[component]
pub fn PersonsView(
    face_index: Signal<Value>,
    face_person_filter: Signal<String>,
    /// App-owned detected-faces target person id (Task 5 viewer).
    face_faces_person: Signal<String>,
    /// App-owned detected-faces cache (`faces[]` of the last
    /// `face-person-faces-returning`); NOT cleared on index
    /// receipt (spec amendment) — only on viewer (re)open.
    face_faces: Signal<Value>,
    /// Last `face-batch-result` summary (learn / assign / cleanup).
    face_batch_result: Signal<Value>,
    /// Bumped by app.rs on every `face-index-returning` (and hub
    /// open); drives the arm/selection resets above.
    face_index_version: Signal<u64>,
    hub_object: Option<Value>,
    settings: Value,
    state: crate::settings::SharedState,
    sink: SharedSink,
    on_navigate_home: EventHandler<()>,
    on_apply_filter: EventHandler<String>,
    /// Persist the batch matching confidence (appState
    /// `faceMatchThreshold`).
    on_face_match_threshold: EventHandler<f64>,
    /// Open the hub file picker (the same handler as the header's
    /// 「ハブを開く」 button); used by the no-hub empty state.
    on_open_hub: EventHandler<()>,
) -> Element {
    let mut face_faces_person = face_faces_person;
    let mut face_faces = face_faces;
    let mut visible_count = use_signal(|| 200usize);
    let mut editing_person_id = use_signal(String::new);
    let mut editing_name = use_signal(String::new);
    let mut merge_mode = use_signal(|| false);
    let mut merge_selection = use_signal(Vec::<String>::new);
    let mut merge_armed = use_signal(|| false);
    let mut expanded_person_id = use_signal(String::new);
    let mut group_selection = use_signal(Vec::<String>::new);
    let mut move_target = use_signal(String::new);
    let mut group_armed = use_signal(|| false);
    let mut expanded_group_limit = use_signal(|| 100usize);
    let mut unassigned_move_target = use_signal(String::new);
    let mut unassigned_group_limit = use_signal(|| 100usize);
    // Viewer multi-selection (face ids). Local state: resets when
    // the panel closes, when another person's viewer opens, and
    // on unmount (hub switch / screen leave).
    let mut viewer_selection = use_signal(Vec::<String>::new);
    let last_seen_version = use_signal(|| *face_index_version.read());
    // Batch panel: selected mode, the two-click confirm for the
    // destructive cleanup, the pending flag (released by the next
    // face-batch-result or the timeout), and its note.
    let mut batch_mode = use_signal(|| BatchMode::Learn);
    let mut batch_armed = use_signal(|| false);
    let mut batch_pending = use_signal(|| false);
    let mut batch_note_text = use_signal(String::new);
    let last_batch_result = use_signal(|| face_batch_result.read().clone());

    // Payload-change reset: a new face_index bumps the version in
    // app.rs; clear both arms and the merge selection so a stale
    // arm can never execute against a different selection.
    // Scan feedback (persons Scan now): pending while the background
    // pass runs, cleared by the next face_index version bump, which
    // also carries the settled note when nothing was found.
    let mut scan_pending = use_signal(|| false);
    let mut scan_note = use_signal(String::new);
    let mut last_for_effect = last_seen_version;
    let mut merge_selection_for_effect = merge_selection;
    let mut merge_armed_for_effect = merge_armed;
    let mut group_armed_for_effect = group_armed;
    let mut scan_pending_for_effect = scan_pending;
    let mut scan_note_for_effect = scan_note;
    let face_index_for_effect = face_index;
    use_effect(move || {
        let version = *face_index_version.read();
        if version != *last_for_effect.read() {
            last_for_effect.set(version);
            merge_selection_for_effect.set(Vec::new());
            merge_armed_for_effect.set(false);
            group_armed_for_effect.set(false);
            if *scan_pending_for_effect.read() {
                scan_pending_for_effect.set(false);
                let persons = persons_from_payload(&face_index_for_effect.read()).len();
                scan_note_for_effect.set(scan_settled_note(persons).unwrap_or_default());
            }
        }
    });
    // Batch result change: release the pending state, disarm the
    // cleanup confirm, and show the summary note.
    let mut last_batch_for_effect = last_batch_result;
    let mut batch_pending_for_effect = batch_pending;
    let mut batch_armed_for_effect = batch_armed;
    let mut batch_note_for_effect = batch_note_text;
    use_effect(move || {
        let result = face_batch_result.read().clone();
        if result != *last_batch_for_effect.read() {
            last_batch_for_effect.set(result.clone());
            batch_pending_for_effect.set(false);
            batch_armed_for_effect.set(false);
            let note = batch_note(&result);
            if !note.is_empty() {
                batch_note_for_effect.set(note);
            }
        }
    });

    let payload = face_index.read().clone();
    // RAW mismatch flag (binding carry-forward): the helpers below
    // read a mismatch payload as empty, so this must come straight
    // from the payload, never from their emptiness.
    let mismatch = payload.get("modelMismatch").and_then(Value::as_bool) == Some(true);
    let persons_all = persons_from_payload(&payload);
    let ordered_ids = screen_person_ids(&persons_all);
    let ordered_persons: Vec<PersonVm> = ordered_ids
        .iter()
        .filter_map(|id| persons_all.iter().find(|p| &p.person_id == id).cloned())
        .collect();
    let total_persons = ordered_persons.len();
    let display_crops = display_crop_face_ids(&payload);
    let earliest = earliest_time_by_person(&payload);
    let filter_now = face_person_filter.read().clone();
    let faces_person_now = face_faces_person.read().clone();

    let hub_present = hub_object.is_some();
    // Scan-family arg: hub images verbatim ([] when no hub).
    let images_verbatim: Value = hub_object
        .as_ref()
        .and_then(|hub| hub.get("images"))
        .cloned()
        .unwrap_or_else(|| json!([]));
    let face_settings = with_face_defaults(
        hub_object
            .as_ref()
            .and_then(|hub| hub.get("faceSettings"))
            .unwrap_or(&Value::Null),
    );
    let attributes_enabled = face_settings
        .get("attributesEnabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    // Same settings pointers app.rs uses for the preferred player.
    let preferred_player = settings
        .pointer("/appState/preferredVideoPlayer")
        .or_else(|| settings.get("preferredVideoPlayer"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let player_args_template = settings
        .pointer("/appState/videoPlayerArgs")
        .or_else(|| settings.get("videoPlayerArgs"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    // Scan/Recluster (and attributes recalculation) are gated on
    // mismatch in addition to the Angular rules; with no hub open
    // there is nothing to scan either.
    let scan_family_disabled = mismatch || !hub_present;

    let merge_mode_now = *merge_mode.read();
    let merge_armed_now = *merge_armed.read();
    let merge_selection_now = merge_selection.read().clone();
    let group_selection_now = group_selection.read().clone();
    let move_target_now = move_target.read().clone();
    let group_armed_now = *group_armed.read();
    let unassigned_target_now = unassigned_move_target.read().clone();
    let editing_now = editing_person_id.read().clone();
    let editing_name_now = editing_name.read().clone();
    let visible_now = *visible_count.read();
    let expanded_limit_now = *expanded_group_limit.read();
    let unassigned_limit_now = *unassigned_group_limit.read();
    let batch_mode_now = *batch_mode.read();
    let batch_armed_now = *batch_armed.read();
    let batch_pending_now = *batch_pending.read();
    let batch_note_now = batch_note_text.read().clone();
    let match_threshold = match_threshold_from_settings(&settings);

    let visible_persons: Vec<PersonVm> =
        ordered_persons.iter().take(visible_now).cloned().collect();
    let expanded_id_now = expanded_person_id.read().clone();
    let expanded_person: Option<PersonVm> = if expanded_id_now.is_empty() {
        None
    } else {
        ordered_persons
            .iter()
            .find(|p| p.person_id == expanded_id_now)
            .cloned()
    };
    let expanded_groups: Vec<GroupVm> = match &expanded_person {
        Some(person) => groups_for_person(&payload, &person.person_id),
        None => Vec::new(),
    };
    let expanded_groups_total = expanded_groups.len();
    let visible_expanded_groups: Vec<GroupVm> = expanded_groups
        .iter()
        .take(expanded_limit_now)
        .cloned()
        .collect();
    let can_split_selected =
        !group_selection_now.is_empty() && group_selection_now.len() < expanded_groups_total;
    let group_action_possible = !group_selection_now.is_empty()
        && !move_target_now.is_empty()
        && (move_target_now != "__new__" || can_split_selected);
    let unassigned = unassigned_groups(&payload);
    let unassigned_total = unassigned.len();
    let visible_unassigned: Vec<GroupVm> = unassigned
        .iter()
        .take(unassigned_limit_now)
        .cloned()
        .collect();
    let faces_person_name = persons_all
        .iter()
        .find(|p| p.person_id == faces_person_now)
        .map(|p| p.display_name.clone())
        .unwrap_or_else(|| faces_person_now.clone());
    // Detected-faces viewer derivation: the faces list comes from
    // the App-owned cache (survives index receipts untouched),
    // while ★/ring flags are recomputed from the CURRENT slim
    // index payload on every render (spec amendment).
    let faces_now = face_faces.read().clone();
    let viewer_faces: Vec<PersonFaceVm> = if faces_person_now.is_empty() {
        Vec::new()
    } else {
        person_faces_view(&payload, &faces_person_now, &faces_now)
    };
    let viewer_selection_now = viewer_selection.read().clone();
    let selected_viewer_faces: Vec<PersonFaceVm> = viewer_faces
        .iter()
        .filter(|face| viewer_selection_now.contains(&face.face_id))
        .cloned()
        .collect();
    let excludable_count = selected_viewer_faces
        .iter()
        .filter(|face| !face.excluded)
        .count();
    let restorable_count = selected_viewer_faces
        .iter()
        .filter(|face| face.excluded)
        .count();
    // "Use as thumbnail" eligibility (Angular menu rule): exactly
    // one selected face and it is not excluded.
    let thumbnail_face_id: Option<String> =
        if selected_viewer_faces.len() == 1 && !selected_viewer_faces[0].excluded {
            Some(selected_viewer_faces[0].face_id.clone())
        } else {
            None
        };

    let state_arc = state.0.clone();
    let sink_arc = sink.0.clone();

    rsx! {
        div {
            style: "width: 100%; flex: 1; min-height: 0; overflow-y: auto; text-align: left; box-sizing: border-box;",
            onkeydown: move |e: KeyboardEvent| {
                if e.key() == Key::Escape && editing_person_id.read().is_empty() {
                    on_navigate_home.call(());
                }
            },
            onscroll: move |e: ScrollEvent| {
                let remaining = e.scroll_height() as f64 - e.scroll_top() - e.client_height() as f64;
                if remaining < 600.0 && visible_count.read().clone() < total_persons {
                    let mut count = visible_count.write();
                    *count += 200;
                }
            },
            div { style: "display: flex; align-items: center; gap: 8px; flex-wrap: wrap; margin-bottom: 8px;",
                span { class: "title-lg", {t("persons.title")} }
                button {
                    class: "btn",
                    onclick: move |_| on_navigate_home.call(()),
                    {t("persons.backHome")}
                }
                button {
                    class: "btn",
                    disabled: scan_family_disabled,
                    onclick: {
                        let s = state_arc.clone();
                        let k = sink_arc.clone();
                        let images = images_verbatim.clone();
                        move |_| recluster(&s, &k, &images)
                    },
                    {t("persons.recluster")}
                }
                if attributes_enabled {
                    button {
                        class: "btn",
                        disabled: scan_family_disabled,
                        onclick: {
                            let s = state_arc.clone();
                            let k = sink_arc.clone();
                            let images = images_verbatim.clone();
                            move |_| recalculate_attributes(&s, &k, &images)
                        },
                        {t("persons.recalculateAttributes")}
                    }
                }
                if total_persons > 1 {
                    button {
                        class: if merge_mode_now { "btn btn-primary" } else { "btn" },
                        onclick: move |_| {
                            merge_mode.set(!merge_mode_now);
                            merge_selection.set(Vec::new());
                            merge_armed.set(false);
                        },
                        {t("persons.mergeMode")}
                    }
                }
            }
            if mismatch {
                p { class: "meta text-danger",
                    {t("persons.modelMismatch")}
                }
            }
            if hub_present {
                div { class: "panel",
                    div { class: "panel-title", {t("persons.batch.title")} }
                    div { style: "display: flex; align-items: center; gap: 8px; flex-wrap: wrap;",
                        select {
                            class: "field",
                            style: "width: auto;",
                            "aria-label": t("persons.batch.modeAria"),
                            onchange: move |e: FormEvent| {
                                batch_mode.set(BatchMode::from_id(&e.value()));
                                batch_armed.set(false);
                            },
                            for mode in BatchMode::ALL {
                                option {
                                    value: "{mode.id()}",
                                    selected: batch_mode_now == mode,
                                    "{mode.label()}"
                                }
                            }
                        }
                        if batch_mode_now == BatchMode::Assign {
                            label { style: "display: flex; align-items: center; gap: 4px;",
                                {t("persons.batch.threshold")}
                                input {
                                    r#type: "number",
                                    min: "0",
                                    max: "1",
                                    step: "0.05",
                                    class: "field",
                                    style: "width: 90px;",
                                    value: "{match_threshold:.2}",
                                    onkeydown: move |e: KeyboardEvent| e.stop_propagation(),
                                    onchange: move |e: FormEvent| {
                                        if let Ok(value) = e.value().parse::<f64>() {
                                            on_face_match_threshold.call(
                                                vha_core::face_batch::normalize_match_threshold(value),
                                            );
                                        }
                                    },
                                }
                            }
                        }
                        button {
                            class: if batch_armed_now { "btn btn-danger is-armed" } else { "btn" },
                            // Learn/assign write the face index, which a
                            // mismatched index refuses; the cleanup only
                            // reads it.
                            disabled: batch_pending_now
                                || (mismatch && batch_mode_now != BatchMode::Cleanup),
                            onclick: {
                                let s = state_arc.clone();
                                let k = sink_arc.clone();
                                move |_| {
                                    if batch_pending_now {
                                        return;
                                    }
                                    // Destructive cleanup needs the
                                    // second click (the app's confirm
                                    // pattern; no modal infra).
                                    if batch_mode_now == BatchMode::Cleanup && !batch_armed_now {
                                        batch_armed.set(true);
                                        return;
                                    }
                                    batch_armed.set(false);
                                    batch_pending.set(true);
                                    batch_note_text.set(String::new());
                                    let result = match batch_mode_now {
                                        BatchMode::Learn => batch_learn(&s, &k),
                                        BatchMode::Assign => batch_assign(&s, &k, match_threshold),
                                        BatchMode::Cleanup => batch_delete_unfaced_thumbnails(&s, &k),
                                    };
                                    match result {
                                        Ok(()) => release_pending_after_timeout(
                                            batch_pending,
                                            batch_note_text,
                                            t(BATCH_TIMEOUT_KEY),
                                        ),
                                        Err(error) => {
                                            batch_pending.set(false);
                                            batch_note_text.set(t_args(
                                                "persons.batch.startFailed",
                                                &[("error", &error)],
                                            ));
                                        }
                                    }
                                }
                            },
                            {if batch_pending_now {
                                t("persons.batch.running")
                            } else if batch_mode_now == BatchMode::Cleanup {
                                if batch_armed_now { t("persons.batch.confirmDelete") } else { t("persons.batch.delete") }
                            } else {
                                t("persons.batch.run")
                            }}
                        }
                    }
                    p { class: "meta", "{batch_mode_now.help()}" }
                    if !batch_note_now.is_empty() {
                        p { class: "meta", "{batch_note_now}" }
                    }
                }
            }
            if merge_mode_now {
                div { class: "merge-bar",
                    span { {t("persons.mergeHint")} }
                    button {
                        class: if merge_armed_now { "btn btn-danger is-armed" } else { "btn" },
                        disabled: merge_selection_now.len() < 2,
                        onclick: {
                            let s = state_arc.clone();
                            let k = sink_arc.clone();
                            let ids = merge_selection_now.clone();
                            move |_| {
                                if !merge_armed_now {
                                    merge_armed.set(true);
                                    return;
                                }
                                merge_persons(&s, &k, &ids);
                                merge_mode.set(false);
                                merge_selection.set(Vec::new());
                                merge_armed.set(false);
                            }
                        },
                        {if merge_armed_now { t("persons.mergeConfirm") } else { t("persons.merge") }}
                        " ({merge_selection_now.len()})"
                    }
                    button {
                        class: "btn",
                        onclick: move |_| {
                            merge_mode.set(false);
                            merge_selection.set(Vec::new());
                            merge_armed.set(false);
                        },
                        {t("common.cancel")}
                    }
                }
            }
            if ordered_persons.is_empty() {
                div { class: "panel", style: "padding: var(--sp-7); text-align: center;",
                    if !hub_present {
                        div { class: "toolbar-row",
                            p { {t("persons.noHub")} }
                            button {
                                class: "btn",
                                onclick: move |_| on_open_hub.call(()),
                                {t("header.openHub")}
                            }
                        }
                    } else if mismatch {
                        p { {t("persons.emptyMismatch")} }
                    } else {
                        p { {t("persons.empty")} }
                    }
                    button {
                        class: "btn",
                        disabled: scan_family_disabled || *scan_pending.read(),
                        onclick: {
                            let s = state_arc.clone();
                            let k = sink_arc.clone();
                            let images = images_verbatim.clone();
                            move |_| {
                                scan_pending.set(true);
                                scan_note.set(t(SCAN_PENDING_KEY));
                                match scan_now(&s, &k, &images) {
                                    Ok(()) => {
                                        // Failsafe: no completion signal
                                        // (worker died, index request
                                        // failed) means the pending
                                        // state would never clear.
                                        release_pending_after_timeout(
                                            scan_pending,
                                            scan_note,
                                            t(SCAN_TIMEOUT_KEY),
                                        );
                                    }
                                    Err(error) => {
                                        scan_pending.set(false);
                                        scan_note.set(scan_start_error_note(&error));
                                    }
                                }
                            }
                        },
                        {if *scan_pending.read() { t("persons.scanPending") } else { t("persons.scanNow") }}
                    }
                    if !scan_note.read().is_empty() {
                        p { class: "meta", "{scan_note}" }
                    }
                    if mismatch {
                        p { class: "meta text-danger",
                            {t("persons.scanBlockedMismatch")}
                        }
                    }
                }
            } else {
                div { style: "display: grid; grid-template-columns: repeat(auto-fill, minmax(180px, 1fr)); gap: 12px;",
                    for person in visible_persons {
                        {
                            let pid_for_card = person.person_id.clone();
                            let pid_for_checkbox = person.person_id.clone();
                            let pid_for_name = person.person_id.clone();
                            let pid_for_rename_input = person.person_id.clone();
                            let pid_for_rename_blur = person.person_id.clone();
                            let pid_for_hide = person.person_id.clone();
                            let pid_for_groups = person.person_id.clone();
                            let pid_for_faces = person.person_id.clone();
                            // Per-iteration clones: handlers inside
                            // this loop closure must clone from these
                            // locals, never capture the outer Arcs.
                            let state_card = state_arc.clone();
                            let sink_card = sink_arc.clone();
                            let person_name = person.name.clone();
                            let person_name_for_blur = person.name.clone();
                            let display_name = person.display_name.clone();
                            let is_editing = editing_now == person.person_id;
                            let is_expanded = expanded_id_now == person.person_id;
                            let is_merge_selected = merge_selection_now.contains(&person.person_id);
                            let is_filter_active = filter_now == person.person_id;
                            let thumb_url = if person.representative_face_id.is_empty() {
                                None
                            } else {
                                Some(crate::protocol::face_crop_url(
                                    &person.representative_face_id,
                                    crop_kind_for(&person.representative_face_id, &display_crops),
                                ))
                            };
                            let mut card_classes = String::from("person-card");
                            if is_merge_selected || is_filter_active {
                                card_classes.push_str(" is-selected");
                            }
                            if person.hidden {
                                card_classes.push_str(" is-hidden");
                            }
                            let earliest_label = earliest
                                .get(&person.person_id)
                                .map(|secs| t_args("persons.firstSeen", &[("time", &format_time(*secs))]));
                            let videos_count = person.video_hashes.len();
                            let faces_count = person.face_count;
                            let counts_label = t_args(
                                "persons.cardCounts",
                                &[
                                    ("videos", &videos_count.to_string()),
                                    ("faces", &faces_count.to_string()),
                                ],
                            );
                            let attributes_text = person.attributes_label.clone();
                            let hidden_now = person.hidden;
                            // Keyboard path (WCAG 2.1.1): the "filter gallery"
                            // button below applies the same filter as a card
                            // click. The card div keeps its click for pointer
                            // users but carries no button role, so the rename
                            // input and the action buttons inside it stay their
                            // own controls (WCAG 4.1.2).
                            let gallery_pid = person.person_id.clone();
                            rsx! {
                                div {
                                    key: "{person.person_id}",
                                    title: t("persons.cardTitle"),
                                    class: "{card_classes}",
                                    onclick: move |e: MouseEvent| {
                                        if ctrl_or_meta(&e) {
                                            merge_mode.set(true);
                                            let mut selection = merge_selection.write();
                                            if let Some(pos) = selection.iter().position(|id| *id == pid_for_card) {
                                                selection.remove(pos);
                                            } else {
                                                selection.push(pid_for_card.clone());
                                            }
                                            merge_armed.set(false);
                                        } else {
                                            on_apply_filter.call(pid_for_card.clone());
                                        }
                                    },
                                    if merge_mode_now {
                                        label { style: "display: block; margin-bottom: 4px;",
                                            input {
                                                r#type: "checkbox",
                                                checked: is_merge_selected,
                                                onclick: move |e: MouseEvent| {
                                                    e.stop_propagation();
                                                    let mut selection = merge_selection.write();
                                                    if let Some(pos) = selection.iter().position(|id| *id == pid_for_checkbox) {
                                                        selection.remove(pos);
                                                    } else {
                                                        selection.push(pid_for_checkbox.clone());
                                                    }
                                                    merge_armed.set(false);
                                                },
                                            }
                                            " "
                                            {t("persons.selectForMerge")}
                                        }
                                    }
                                    // The image is content; the card's filter action is
                                    // the explicit button in the action row below
                                    // (WCAG 2.1.1 without a duplicate control).
                                    match thumb_url {
                                        Some(url) => rsx! {
                                            img {
                                                src: "{url}",
                                                class: "thumb-lg",
                                            }
                                        },
                                        None => rsx! {
                                            div { class: "thumb-lg" }
                                        },
                                    }
                                    if is_editing {
                                        input {
                                            r#type: "text",
                                            value: "{editing_name_now}",
                                            placeholder: "{display_name}",
                                            class: "field",
                                            style: "margin-top: 6px;",
                                            onclick: move |e: MouseEvent| e.stop_propagation(),
                                            oninput: move |e: FormEvent| editing_name.set(e.value()),
                                            onkeydown: {
                                                let s = state_card.clone();
                                                let k = sink_card.clone();
                                                move |e: KeyboardEvent| {
                                                    // Typing must not reach the root shortcut
                                                    // dispatcher (plain digit/letter chords).
                                                    e.stop_propagation();
                                                    match e.key() {
                                                        Key::Enter => {
                                                            e.stop_propagation();
                                                            if *editing_person_id.read() == pid_for_rename_input {
                                                                editing_person_id.set(String::new());
                                                                let typed = editing_name.read().clone();
                                                                let trimmed = typed.trim();
                                                                if !trimmed.is_empty() && trimmed != person_name {
                                                                    rename_person(&s, &k, &pid_for_rename_input, trimmed);
                                                                }
                                                                editing_name.set(String::new());
                                                            }
                                                        }
                                                        Key::Escape => {
                                                            e.stop_propagation();
                                                            editing_person_id.set(String::new());
                                                            editing_name.set(String::new());
                                                        }
                                                        _ => {}
                                                    }
                                                }
                                            },
                                            onblur: {
                                                let s = state_card.clone();
                                                let k = sink_card.clone();
                                                move |_| {
                                                    if *editing_person_id.read() == pid_for_rename_blur {
                                                        editing_person_id.set(String::new());
                                                        let typed = editing_name.read().clone();
                                                        let trimmed = typed.trim().to_string();
                                                        if !trimmed.is_empty() && trimmed != person_name_for_blur {
                                                            rename_person(&s, &k, &pid_for_rename_blur, &trimmed);
                                                        }
                                                        editing_name.set(String::new());
                                                    }
                                                }
                                            },
                                        }
                                    } else {
                                        div {
                                            style: "font-weight: bold; margin-top: 6px; word-break: break-all;",
                                            title: t("persons.renameTitle"),
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                editing_person_id.set(pid_for_name.clone());
                                                editing_name.set(String::new());
                                            },
                                            "{display_name}"
                                        }
                                    }
                                    div { class: "meta", style: "margin-top: 2px;",
                                        "{counts_label}"
                                    }
                                    if let Some(label) = earliest_label.as_ref() {
                                        div { class: "meta",
                                            "{label}"
                                        }
                                    }
                                    if let Some(label) = attributes_text.as_ref() {
                                        div { class: "meta", "{label}" }
                                    }
                                    div { style: "display: flex; gap: 6px; flex-wrap: wrap; margin-top: 6px;",
                                        // Keyboard path for "filter the gallery by this
                                        // person" (WCAG 2.1.1): the card's own click
                                        // stays pointer-only because the card also
                                        // holds the rename input and these buttons,
                                        // and a button role would flatten them
                                        // (WCAG 4.1.2).
                                        button {
                                            class: "btn",
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                on_apply_filter.call(gallery_pid.clone());
                                            },
                                            {t("persons.filterGallery")}
                                        }
                                        button {
                                            class: "btn",
                                            onclick: {
                                                let s = state_card.clone();
                                                let k = sink_card.clone();
                                                let pid_hide = pid_for_hide.clone();
                                                move |e: MouseEvent| {
                                                    e.stop_propagation();
                                                    set_person_hidden(&s, &k, &pid_hide, !hidden_now);
                                                }
                                            },
                                            {if hidden_now { t("persons.unhide") } else { t("persons.hide") }}
                                        }
                                        button {
                                            class: "btn",
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                if expanded_person_id.read().clone() == pid_for_groups {
                                                    expanded_person_id.set(String::new());
                                                } else {
                                                    expanded_person_id.set(pid_for_groups.clone());
                                                }
                                                // Panel open/close resets the group action.
                                                group_selection.set(Vec::new());
                                                move_target.set(String::new());
                                                group_armed.set(false);
                                                expanded_group_limit.set(100);
                                            },
                                            {if is_expanded { t("persons.closeGroups") } else { t("persons.groups") }}
                                        }
                                        button {
                                            class: "btn",
                                            onclick: {
                                                let s = state_card.clone();
                                                let k = sink_card.clone();
                                                let pid_faces = pid_for_faces.clone();
                                                move |e: MouseEvent| {
                                                    e.stop_propagation();
                                                    // (Re)opening the viewer for a person:
                                                    // drop the previous person's cached
                                                    // faces and any viewer selection, then
                                                    // request this person's faces. (Index
                                                    // receipts never clear the cache —
                                                    // only this explicit reopen does.)
                                                    face_faces_person.set(pid_faces.clone());
                                                    face_faces.set(Value::Null);
                                                    viewer_selection.set(Vec::new());
                                                    request_person_faces(&s, &k, &pid_faces);
                                                }
                                            },
                                            {t("persons.detectedFaces")}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if visible_now < total_persons {
                    p { class: "meta", style: "text-align: center;", "…" }
                }
                if let Some(expanded) = expanded_person.as_ref() {
                    {
                        let expanded_id = expanded.person_id.clone();
                        let expanded_label = expanded.display_name.clone();
                        let expanded_rep = expanded.representative_face_id.clone();
                        let state_panel = state_arc.clone();
                        let sink_panel = sink_arc.clone();
                        rsx! {
                            div { class: "panel",
                                div { class: "panel-title",
                                    {t_args("persons.groupsTitle", &[("name", &expanded_label)])}
                                }
                                for group in visible_expanded_groups {
                                    {
                                        let key = group_key(&group);
                                        let key_for_check = key.clone();
                                        let checked = group_selection_now.contains(&key);
                                        let is_rep = !group.representative_face_id.is_empty()
                                            && group.representative_face_id == expanded_rep;
                                        let thumb_url = if group.representative_face_id.is_empty() {
                                            None
                                        } else {
                                            Some(crate::protocol::face_crop_url(
                                                &group.representative_face_id,
                                                crop_kind_for(&group.representative_face_id, &display_crops),
                                            ))
                                        };
                                        let hash8: String = group.video_hash.chars().take(8).collect();
                                        let first_time = group.times.first().copied().map(format_time);
                                        let chips: Vec<f64> = group.times.iter().take(20).copied().collect();
                                        let overflow = group.times.len().saturating_sub(20);
                                        let group_hash = group.video_hash.clone();
                                        let group_rep = group.representative_face_id.clone();
                                        let faces_n = group.face_count;
                                        let group_row_label = t_args(
                                            "persons.groupRow",
                                            &[("hash", &hash8), ("faces", &faces_n.to_string())],
                                        );
                                        rsx! {
                                            div {
                                                key: "{key}",
                                                class: "group-row",
                                                input {
                                                    r#type: "checkbox",
                                                    checked: checked,
                                                    onclick: move |_| {
                                                        let mut selection = group_selection.write();
                                                        if let Some(pos) = selection.iter().position(|k| *k == key_for_check) {
                                                            selection.remove(pos);
                                                        } else {
                                                            selection.push(key_for_check.clone());
                                                        }
                                                        group_armed.set(false);
                                                    },
                                                }
                                                match thumb_url {
                                                    Some(url) => rsx! {
                                                        img { src: "{url}", class: "thumb-sm" }
                                                    },
                                                    None => rsx! {
                                                        span { class: "thumb-sm" }
                                                    },
                                                }
                                                span {
                                                    "{group_row_label}"
                                                    if let Some(t) = first_time.as_ref() {
                                                        ", {t}"
                                                    }
                                                }
                                                span { class: "tray",
                                                    for chip_time in chips {
                                                        {
                                                            let chip_t = chip_time;
                                                            let chip_hash = group_hash.clone();
                                                            let chip_hub = hub_object.clone();
                                                            let chip_pref = preferred_player.clone();
                                                            let chip_template = player_args_template.clone();
                                                            let chip_sink = sink_arc.clone();
                                                            let chip_settings = settings.clone();
                                                            rsx! {
                                                                button {
                                                                    class: "btn",
                                                                    title: t("persons.playFromHere"),
                                                                    onclick: move |_| {
                                                                        if let Some(hub) = chip_hub.as_ref() {
                                                                            play_group_at(hub, &chip_hash, chip_t, &chip_pref, &chip_template, &chip_sink, &chip_settings);
                                                                        }
                                                                    },
                                                                    "{format_time(chip_t)}"
                                                                }
                                                            }
                                                        }
                                                    }
                                                    if overflow > 0 {
                                                        span { "+{overflow}" }
                                                    }
                                                }
                                                if is_rep {
                                                    strong { {t("persons.representative")} }
                                                } else {
                                                    button {
                                                        class: "btn",
                                                        disabled: group_rep.is_empty(),
                                                        onclick: {
                                                            let s = state_panel.clone();
                                                            let k = sink_panel.clone();
                                                            let eid = expanded_id.clone();
                                                            let rep = group_rep.clone();
                                                            move |_| set_person_representative(&s, &k, &eid, &rep)
                                                        },
                                                        {t("persons.setRepresentative")}
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                if expanded_groups_total > expanded_limit_now {
                                    button {
                                        class: "btn",
                                        onclick: move |_| {
                                            let mut limit = expanded_group_limit.write();
                                            *limit += 100;
                                        },
                                        {t("persons.showMoreGroups")}
                                    }
                                }
                                if !group_selection_now.is_empty() {
                                    div { style: "display: flex; align-items: center; gap: 8px; margin-top: 8px; flex-wrap: wrap;",
                                        label {
                                            {t("persons.moveTarget")} " "
                                            select {
                                                class: "field",
                                                style: "width: auto;",
                                                "aria-label": t("persons.moveTargetAria"),
                                                onchange: move |e: FormEvent| {
                                                    move_target.set(e.value());
                                                    group_armed.set(false);
                                                },
                                                option { value: "", selected: move_target_now.is_empty(), "" }
                                                option { value: "__new__", selected: move_target_now == "__new__", {t("persons.newPersonSplit")} }
                                                option { value: "__none__", selected: move_target_now == "__none__", {t("persons.unassigned")} }
                                                for target in persons_all.iter().filter(|p| p.person_id != expanded_id) {
                                                    option {
                                                        value: "{target.person_id}",
                                                        selected: move_target_now == target.person_id,
                                                        "{target.display_name}"
                                                    }
                                                }
                                            }
                                        }
                                        button {
                                            class: if group_armed_now { "btn btn-danger is-armed" } else { "btn" },
                                            disabled: !group_action_possible,
                                            onclick: {
                                                let s = state_panel.clone();
                                                let k = sink_panel.clone();
                                                let eid = expanded_id.clone();
                                                let keys = group_selection_now.clone();
                                                let target = move_target_now.clone();
                                                move |_| {
                                                    if !group_armed_now {
                                                        group_armed.set(true);
                                                        return;
                                                    }
                                                    if target == "__new__" {
                                                        split_person(&s, &k, &eid, &keys);
                                                    } else if target == "__none__" {
                                                        move_groups(&s, &k, &keys, None);
                                                    } else {
                                                        move_groups(&s, &k, &keys, Some(&target));
                                                    }
                                                    group_selection.set(Vec::new());
                                                    move_target.set(String::new());
                                                    group_armed.set(false);
                                                }
                                            },
                                            {if group_armed_now {
                                                t("persons.confirmMove")
                                            } else if move_target_now == "__new__" {
                                                t("persons.split")
                                            } else {
                                                t("persons.move")
                                            }}
                                        }
                                        if move_target_now == "__new__" && !can_split_selected {
                                            span { class: "meta",
                                                {t("persons.splitHint")}
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if !unassigned.is_empty() {
                    div { class: "panel",
                        div { class: "panel-title",
                            {t("persons.unassignedTitle")}
                        }
                        div { style: "margin-bottom: 8px;",
                            label {
                                {t("persons.moveTarget")} " "
                                select {
                                    class: "field",
                                    style: "width: auto;",
                                    "aria-label": t("persons.unassignedTargetAria"),
                                    onchange: move |e: FormEvent| unassigned_move_target.set(e.value()),
                                    option { value: "", selected: unassigned_target_now.is_empty(), "" }
                                    for target in persons_all.iter() {
                                        option {
                                            value: "{target.person_id}",
                                            selected: unassigned_target_now == target.person_id,
                                            "{target.display_name}"
                                        }
                                    }
                                }
                            }
                        }
                        for group in visible_unassigned {
                            {
                                let key = group_key(&group);
                                let thumb_url = if group.representative_face_id.is_empty() {
                                    None
                                } else {
                                    Some(crate::protocol::face_crop_url(
                                        &group.representative_face_id,
                                        crop_kind_for(&group.representative_face_id, &display_crops),
                                    ))
                                };
                                let hash8: String = group.video_hash.chars().take(8).collect();
                                let first_time = group.times.first().copied().map(format_time);
                                let chips: Vec<f64> = group.times.iter().take(20).copied().collect();
                                let overflow = group.times.len().saturating_sub(20);
                                let group_hash = group.video_hash.clone();
                                let faces_n = group.face_count;
                                let group_row_label = t_args(
                                    "persons.groupRow",
                                    &[("hash", &hash8), ("faces", &faces_n.to_string())],
                                );
                                let look_alikes = looks_like_for_group(&payload, &key, &persons_all);
                                rsx! {
                                    div {
                                        key: "unassigned-{key}",
                                        class: "group-row",
                                        match thumb_url {
                                            Some(url) => rsx! {
                                                img { src: "{url}", class: "thumb-sm" }
                                            },
                                            None => rsx! {
                                                span { class: "thumb-sm" }
                                            },
                                        }
                                        span {
                                            "{group_row_label}"
                                            if let Some(t) = first_time.as_ref() {
                                                ", {t}"
                                            }
                                        }
                                        span { class: "tray",
                                            for chip_time in chips {
                                                {
                                                    let chip_t = chip_time;
                                                    let chip_hash = group_hash.clone();
                                                    let chip_hub = hub_object.clone();
                                                    let chip_pref = preferred_player.clone();
                                                    let chip_template = player_args_template.clone();
                                                    let chip_sink = sink_arc.clone();
                                                    let chip_settings = settings.clone();
                                                    rsx! {
                                                        button {
                                                            class: "btn",
                                                            title: t("persons.playFromHere"),
                                                            onclick: move |_| {
                                                                if let Some(hub) = chip_hub.as_ref() {
                                                                    play_group_at(hub, &chip_hash, chip_t, &chip_pref, &chip_template, &chip_sink, &chip_settings);
                                                                }
                                                            },
                                                            "{format_time(chip_t)}"
                                                        }
                                                    }
                                                }
                                            }
                                            if overflow > 0 {
                                                span { "+{overflow}" }
                                            }
                                        }
                                        button {
                                            class: "btn",
                                            disabled: unassigned_target_now.is_empty(),
                                            onclick: {
                                                let s = state_arc.clone();
                                                let k = sink_arc.clone();
                                                let gkey = key.clone();
                                                let target = unassigned_target_now.clone();
                                                move |_| move_groups(&s, &k, std::slice::from_ref(&gkey), Some(&target))
                                            },
                                            {t("persons.move")}
                                        }
                                        if !look_alikes.is_empty() {
                                            span { class: "tray",
                                                for candidate in look_alikes {
                                                    {
                                                        let s = state_arc.clone();
                                                        let k = sink_arc.clone();
                                                        let gkey = key.clone();
                                                        let target = candidate.person_id.clone();
                                                        let label = t_args("persons.looksLike", &[("name", &candidate.display_name)]);
                                                        let percent = (candidate.similarity * 100.0).round() as i64;
                                                        rsx! {
                                                            button {
                                                                class: "btn",
                                                                title: t_args("persons.similarity", &[("percent", &percent.to_string())]),
                                                                onclick: move |_| move_groups(&s, &k, std::slice::from_ref(&gkey), Some(&target)),
                                                                "{label}"
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if unassigned_total > unassigned_limit_now {
                            button {
                                class: "btn",
                                onclick: move |_| {
                                    let mut limit = unassigned_group_limit.write();
                                    *limit += 100;
                                },
                                {t("persons.showMoreGroups")}
                            }
                        }
                    }
                }
            }
            if !faces_person_now.is_empty() {
                // Detected-faces viewer (Task 5): aligned crops from
                // the cached faces list; ★/ring recomputed from the
                // current slim index above (`viewer_faces`).
                {
                    let viewer_pid = faces_person_now.clone();
                    let state_viewer = state_arc.clone();
                    let sink_viewer = sink_arc.clone();
                    let viewer_title =
                        t_args("persons.viewerTitle", &[("name", &faces_person_name)]);
                    let selected_label = t_args(
                        "persons.selected",
                        &[("count", &selected_viewer_faces.len().to_string())],
                    );
                    rsx! {
                        div { class: "panel",
                            div { style: "display: flex; align-items: center; gap: 8px; flex-wrap: wrap;",
                                strong { "{viewer_title}" }
                                span { class: "meta",
                                    {t("persons.viewerHint")}
                                }
                                button {
                                    class: "btn btn-icon",
                                    "aria-label": t("persons.closeViewerAria"),
                                    title: t("persons.close"),
                                    onclick: move |_| {
                                        face_faces_person.set(String::new());
                                        viewer_selection.set(Vec::new());
                                    },
                                    "×"
                                }
                            }
                            if mismatch {
                                p { class: "meta text-danger",
                                    {t("persons.viewerMismatch")}
                                }
                            }
                            div { style: "display: flex; align-items: center; gap: 8px; flex-wrap: wrap; margin: 8px 0;",
                                span { class: "meta",
                                    "{selected_label}"
                                }
                                button {
                                    class: "btn",
                                    disabled: mismatch || excludable_count == 0,
                                    onclick: {
                                        let s = state_viewer.clone();
                                        let k = sink_viewer.clone();
                                        let ids: Vec<String> = selected_viewer_faces
                                            .iter()
                                            .filter(|f| !f.excluded)
                                            .map(|f| f.face_id.clone())
                                            .collect();
                                        move |_| {
                                            // One core call per selected
                                            // (non-excluded) face, like
                                            // Angular's menu action.
                                            for id in &ids {
                                                set_face_excluded(&s, &k, id, true);
                                            }
                                            viewer_selection.set(Vec::new());
                                        }
                                    },
                                    {t_args("persons.exclude", &[("count", &excludable_count.to_string())])}
                                }
                                button {
                                    class: "btn",
                                    disabled: mismatch || restorable_count == 0,
                                    onclick: {
                                        let s = state_viewer.clone();
                                        let k = sink_viewer.clone();
                                        let ids: Vec<String> = selected_viewer_faces
                                            .iter()
                                            .filter(|f| f.excluded)
                                            .map(|f| f.face_id.clone())
                                            .collect();
                                        move |_| {
                                            for id in &ids {
                                                set_face_excluded(&s, &k, id, false);
                                            }
                                            viewer_selection.set(Vec::new());
                                        }
                                    },
                                    {t_args("persons.restore", &[("count", &restorable_count.to_string())])}
                                }
                                button {
                                    class: "btn",
                                    disabled: mismatch || thumbnail_face_id.is_none(),
                                    onclick: {
                                        let s = state_viewer.clone();
                                        let k = sink_viewer.clone();
                                        let pid_thumb = viewer_pid.clone();
                                        let fid_thumb = thumbnail_face_id.clone();
                                        move |_| {
                                            if let Some(fid) = fid_thumb.as_ref() {
                                                set_person_representative(&s, &k, &pid_thumb, fid);
                                            }
                                        }
                                    },
                                    {t("persons.setThumbnail")}
                                }
                            }
                            if faces_now.is_null() {
                                p { class: "meta", {t("persons.facesLoading")} }
                            } else if viewer_faces.is_empty() {
                                p { class: "meta", {t("persons.facesEmpty")} }
                            } else {
                                div { style: "display: flex; flex-wrap: wrap; gap: 8px;",
                                    for face in viewer_faces {
                                        {
                                            let fid = face.face_id.clone();
                                            let fid_for_pin = face.face_id.clone();
                                            let pid_for_pin = viewer_pid.clone();
                                            let face_excluded = face.excluded;
                                            let face_mismatch = mismatch;
                                            let is_selected = viewer_selection_now.contains(&face.face_id);
                                            let crop_url = crate::protocol::face_crop_url(&face.face_id, true);
                                            let time_label = format_time(face.t);
                                            let is_group_rep = face.is_group_representative;
                                            let mut face_classes = String::from("face-tile");
                                            if face.is_person_representative {
                                                face_classes.push_str(" is-representative");
                                            }
                                            if is_selected {
                                                face_classes.push_str(" is-selected");
                                            }
                                            if face.excluded {
                                                face_classes.push_str(" is-excluded");
                                            }
                                            let state_face = state_viewer.clone();
                                            let sink_face = sink_viewer.clone();
                                            rsx! {
                                                button {
                                                    key: "{fid}",
                                                    title: t("persons.setThumbnail"),
                                                    class: "{face_classes}",
                                                    onclick: {
                                                        let s = state_face.clone();
                                                        let k = sink_face.clone();
                                                        move |e: MouseEvent| {
                                                            if ctrl_or_meta(&e) {
                                                                // Multi-select toggle (no pin).
                                                                let mut selection = viewer_selection.write();
                                                                if let Some(pos) = selection.iter().position(|id| *id == fid) {
                                                                    selection.remove(pos);
                                                                } else {
                                                                    selection.push(fid.clone());
                                                                }
                                                            } else {
                                                                // Plain click: select this face
                                                                // alone and pin it as the person's
                                                                // representative (non-excluded only).
                                                                viewer_selection.set(vec![fid_for_pin.clone()]);
                                                                if !face_excluded && !face_mismatch {
                                                                    set_person_representative(&s, &k, &pid_for_pin, &fid_for_pin);
                                                                }
                                                            }
                                                        }
                                                    },
                                                    img {
                                                        src: "{crop_url}",
                                                        class: "thumb-md",
                                                    }
                                                    if face.excluded {
                                                        span { class: "meta text-danger", style: "display: block;",
                                                            {t("persons.falseDetection")}
                                                        }
                                                    }
                                                    span { class: "meta", style: "display: block;",
                                                        "{time_label}"
                                                        if is_group_rep {
                                                            " ★"
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
