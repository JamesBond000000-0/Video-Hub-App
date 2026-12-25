use std::sync::{Arc, Mutex};

use dioxus::prelude::*;
use serde_json::{json, Value};
use vha_core::state::VhaState;

use crate::app::ErrorDialog;
use crate::close_state::{save_hub_object, save_settings_edit, CloseSnapshot};
use crate::i18n::t;
use crate::wizard::WizardOptions;

use super::model::{
    face_edit_needs_recluster, face_settings_patch, photo_settings_patch, set_show_persons_sidebar,
    set_tag_toggle_value,
};

/// `Arc` prop wrappers: Dioxus component props must implement
/// `PartialEq` (memoization compare), which `Arc<VhaState>` /
/// `Arc<Mutex<...>>` do not. Equality is pointer identity — the
/// same shared instance across renders compares equal.
#[derive(Clone)]
pub(crate) struct SharedState(pub std::sync::Arc<VhaState>);

impl PartialEq for SharedState {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone)]
pub(crate) struct SharedSnapshot(pub std::sync::Arc<Mutex<CloseSnapshot>>);

impl PartialEq for SharedSnapshot {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Show a save failure in the shell error dialog + status line (the
/// same surface the hub Play save failure uses). The settings
/// Signal and snapshot keep the last-saved values, so controlled
/// inputs visibly revert.
pub(super) fn report_save_failure(
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    context: &str,
    error: &str,
) {
    error_dialog.set(Some(ErrorDialog {
        title: t("common.error"),
        content: t("settings.saveFailed"),
        details: error.to_string(),
    }));
    status_note.set(format!("{context} save failed: {error}"));
}

/// Commit one settings edit through the guarded save-on-change path:
/// persist first, mirror the merged value into the settings Signal
/// on success, then run `on_success` (toggle-off clears and the like)
/// before any failure is reported. The mirror writes only when the
/// merged value differs, so a no-op save still runs `on_success` —
/// exactly as the toggle wrappers did before this consolidation. A
/// failed save (including the load-failed block inside
/// `save_settings_edit`) changes nothing and reports via
/// `report_save_failure` under `context`.
fn commit_edit_then<E, S>(
    snapshot: &SharedSnapshot,
    state: &SharedState,
    settings: &mut Signal<Value>,
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    context: &str,
    edit: E,
    on_success: S,
) where
    E: FnOnce(&mut Value),
    S: FnOnce(),
{
    match save_settings_edit(&snapshot.0, &state.0.settings_file(), edit) {
        Ok(merged) => {
            if *settings.read() != merged {
                settings.set(merged);
            }
            on_success();
        }
        Err(error) => report_save_failure(error_dialog, status_note, context, &error),
    }
}

/// Commit one settings edit through the guarded save-on-change path
/// and mirror the merged value into the settings Signal on success.
/// Used by the plain (non-wizard) fields.
pub(super) fn commit_edit<F>(
    snapshot: &SharedSnapshot,
    state: &SharedState,
    settings: &mut Signal<Value>,
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    edit: F,
) where
    F: FnOnce(&mut Value),
{
    commit_edit_then(
        snapshot,
        state,
        settings,
        error_dialog,
        status_note,
        "settings",
        edit,
        || {},
    );
}

/// Replace the session path mappings (in-memory only, never persisted):
/// write the process-global store the playback launch paths read, then
/// the editor Signal.
pub(super) fn commit_session_mappings(
    mut mappings: Signal<Vec<crate::path_resolve::PathMapping>>,
    next: Vec<crate::path_resolve::PathMapping>,
) {
    crate::path_resolve::set_session_path_mappings(next.clone());
    mappings.set(next);
}

/// Open the async folder picker at most once at a time (guard Signal)
/// and write the chosen folder into `target`; a cancelled dialog
/// changes nothing.
pub(super) fn pick_folder_into(mut target: Signal<String>, mut open: Signal<bool>) {
    if *open.read() {
        return;
    }
    open.set(true);
    spawn(async move {
        let picked = rfd::AsyncFileDialog::new().pick_folder().await;
        open.set(false);
        if let Some(handle) = picked {
            target.set(handle.path().to_string_lossy().to_string());
        }
    });
}

/// Commit one wizard-default edit: persist into
/// `settings.wizardOptions` first, and only on success mirror the
/// same change into the wizard form Signal (so the wizard seeds
/// from edited defaults). The App-level wizard-persistence effect
/// then sees the wizard value already reflected in settings and
/// skips its save via the equality guard.
pub(super) fn commit_wizard_edit<S, W>(
    snapshot: &SharedSnapshot,
    state: &SharedState,
    settings: &mut Signal<Value>,
    wizard: &mut Signal<WizardOptions>,
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    edit_settings: S,
    edit_wizard: W,
) where
    S: FnOnce(&mut Value),
    W: FnOnce(&mut WizardOptions),
{
    commit_edit_then(
        snapshot,
        state,
        settings,
        error_dialog,
        status_note,
        "wizard settings",
        edit_settings,
        || {
            let mut w = wizard.write();
            edit_wizard(&mut w);
        },
    );
}

/// Commit one `showPersonsSidebar` toggle (settings.json path):
/// same save-on-change shape as [`commit_edit`], plus the
/// belt-and-suspenders clear of the App-owned person filter when
/// the toggle goes OFF — the sidebar that normally offers the
/// clear affordance disappears with the gate, so an invisible
/// active filter must not strand the narrowed grid (the Home
/// toolbar clear chip, shown whenever a filter is active, is the
/// second mechanism). The filter clears only on a successful save:
/// a failed save reverts the controlled checkbox to on.
pub(super) fn commit_show_persons_sidebar(
    snapshot: &SharedSnapshot,
    state: &SharedState,
    settings: &mut Signal<Value>,
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    face_person_filter: &mut Signal<String>,
    toggled: bool,
) {
    commit_edit_then(
        snapshot,
        state,
        settings,
        error_dialog,
        status_note,
        "settings",
        |s| set_show_persons_sidebar(s, toggled),
        || {
            if !toggled {
                face_person_filter.set(String::new());
            }
        },
    );
}

/// Commit one tag toggle (Phase 3 Slice 3, Task 4): the same
/// save-on-change shape as [`commit_show_persons_sidebar`]
/// (`buttonSettings.<key>.toggled` via [`set_tag_toggle_value`]),
/// plus — for the three FILTER toggles only — clearing the
/// corresponding App-owned filter set Signal when the toggle goes
/// OFF (Angular parity; the set is already empty while off, and
/// typed rows hide with the toggle). The clear happens only on a
/// successful save: a failed save reverts the controlled checkbox
/// to on, so the set must stay. The manual/auto source toggles pass
/// `None` (source gates only, never clear a set). Chip-click
/// auto-enable needs no extra wiring here: the App autoset callback
/// writes `toggled = true` into this same settings Signal, which
/// these checkboxes read back every render.
pub(super) fn commit_tag_toggle(
    snapshot: &SharedSnapshot,
    state: &SharedState,
    settings: &mut Signal<Value>,
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    key: &str,
    toggled: bool,
    clear_target: Option<&mut Signal<Vec<String>>>,
) {
    commit_edit_then(
        snapshot,
        state,
        settings,
        error_dialog,
        status_note,
        "settings",
        |s| set_tag_toggle_value(s, key, toggled),
        || {
            if !toggled {
                if let Some(target) = clear_target {
                    target.set(Vec::new());
                }
            }
        },
    );
}

/// What a query-toggle commit clears when the toggle goes off
/// (Phase 3 Slice 7, Task 3): nothing, a token-set Signal (the
/// seven folder/file/notes sets), or a search-variant string
/// Signal (`magic`/`fuzzy`/`startsWith` — Angular clears those
/// strings in the toggle gesture, `home.component.ts` lines
/// 1959-1967; note Angular clears on either direction, controller
/// ruling (a) pins the toggle-OFF direction).
#[derive(Clone, Copy)]
pub(super) enum QueryClear {
    None,
    Tokens(Signal<Vec<String>>),
    SearchText(Signal<String>),
}

/// Commit one Slice 7 query/sort toggle: the same save-on-change
/// shape as [`commit_tag_toggle`], plus clearing the mapped
/// token set / search string Signal when the toggle goes OFF.
/// The clear happens only on a successful save (a failed save
/// reverts the controlled checkbox, so the set/string must
/// stay). `regex` passes [`QueryClear::None`]: Angular does not
/// clear the regex string on toggle (no branch for it), unlike
/// magic/fuzzy/startsWith.
pub(super) fn commit_query_toggle(
    snapshot: &SharedSnapshot,
    state: &SharedState,
    settings: &mut Signal<Value>,
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    key: &str,
    toggled: bool,
    clear_target: QueryClear,
) {
    commit_edit_then(
        snapshot,
        state,
        settings,
        error_dialog,
        status_note,
        "settings",
        |s| set_tag_toggle_value(s, key, toggled),
        || {
            if !toggled {
                match clear_target {
                    QueryClear::None => {}
                    QueryClear::Tokens(mut target) => target.set(Vec::new()),
                    QueryClear::SearchText(mut target) => target.set(String::new()),
                }
            }
        },
    );
}

/// Commit one shortcut rebinding (Phase 3 Slice 6, Task 3):
/// the same save-on-change shape as [`commit_tag_toggle`]
/// (`shortcuts::set_key_binding` through `save_settings_edit`,
/// settings Signal mirrored only on success — a failed save
/// leaves the row showing the last-saved key). The helper
/// rejects invalid keys and `q`/`w` without mutating, and
/// `save_settings_edit` skips the write when nothing changed,
/// so an invalid captured key is a silent no-op. BINDING
/// (Task 2 review carry-forward): only actions from
/// `ACTION_DISPLAY_ORDER` may ever reach `set_key_binding` —
/// never `"quit"` (that would delete the `q`/`w` bindings);
/// the guard below enforces it even if a future caller slips.
/// `pub(crate)` since the fix wave: the App root dispatcher's
/// capture branch commits through this same path.
pub(crate) fn commit_shortcut_binding(
    snapshot: &SharedSnapshot,
    state: &SharedState,
    settings: &mut Signal<Value>,
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    key: &str,
    action: &str,
) {
    if !crate::shortcuts::ACTION_DISPLAY_ORDER.contains(&action) {
        return;
    }
    commit_edit_then(
        snapshot,
        state,
        settings,
        error_dialog,
        status_note,
        "settings",
        |s| {
            crate::shortcuts::set_key_binding(s, key, action);
        },
        || {},
    );
}

/// Merge `patch` under `key` into the hub snapshot object and save
/// it immediately (the watch-toggle snapshot pattern): the
/// hub-object Signal updates before the save attempt; on failure the
/// merged object stays in the snapshot dirty for the close-save
/// retry and only `"{label} not saved: {error}"` is noted (the core
/// patch stands). Returns the hub clone it merged into (`None`
/// when no hub is open) so a caller can still derive data — e.g.
/// the face-images list, which the merge does not touch — from it.
/// Callers pass
/// the label each outcome used before this consolidation (`face
/// settings` / `photo settings`).
fn merge_patch_into_hub_and_save(
    snapshot: &SharedSnapshot,
    hub_object: &mut Signal<Option<Value>>,
    status_note: &mut Signal<String>,
    key: &str,
    patch: &Value,
    label: &str,
) -> Option<Value> {
    let mut hub = hub_object.read().clone();
    if let Some(hub_value) = hub.as_mut() {
        if !hub_value.is_object() {
            *hub_value = json!({});
        }
        if let Some(object) = hub_value.as_object_mut() {
            object.insert(key.to_string(), patch.clone());
        }
        let saved_hub = hub_value.clone();
        hub_object.set(Some(saved_hub.clone()));
        if let Err(error) = save_hub_object(&snapshot.0, &saved_hub) {
            status_note.set(format!("{label} not saved: {error}"));
        }
    }
    hub
}

/// Commit one face-settings edit (whole-object patch flow):
/// build `with_face_defaults(current core settings)` with `key`
/// replaced, send it to core `face_settings_updated` FIRST, then
/// merge the same object into the hub object's `faceSettings` and
/// save immediately via `save_hub_object` (the watch-toggle
/// snapshot pattern). Failure handling follows the local
/// conventions: a failed core patch changes nothing (the UI reads
/// core state, so the controlled input reverts) and only notes the
/// status; a failed hub save likewise only notes
/// `face settings not saved: {error}` — the core patch stands
/// (next hub open re-seeds from disk) and the snapshot keeps the
/// merged hub dirty for the close-save retry. A threshold/
/// attributes change while enabled (previous-value snapshot,
/// updated here on every successful core patch) additionally
/// emits `face_recluster` with the hub images verbatim.
pub(super) fn commit_face_edit(
    state: &SharedState,
    snapshot: &SharedSnapshot,
    sink: &Arc<dyn vha_core::EventSink>,
    hub_object: &mut Signal<Option<Value>>,
    status_note: &mut Signal<String>,
    previous: &mut Signal<(f64, bool)>,
    key: &str,
    value: Value,
    model_mismatch: bool,
) {
    let current = state.0.face_settings().unwrap_or_else(|_| Value::Null);
    let patch = face_settings_patch(&current, key, value);
    let (previous_threshold, previous_attributes) = *previous.read();
    if let Err(error) =
        vha_core::handlers::face_settings_updated(&state.0, sink, vec![patch.clone()])
    {
        status_note.set(format!("face settings not saved: {error}"));
        return;
    }
    let needs_recluster = face_edit_needs_recluster(
        previous_threshold,
        previous_attributes,
        &patch,
        model_mismatch,
    );
    let new_threshold = patch
        .get("clusterThreshold")
        .and_then(Value::as_f64)
        .unwrap_or(previous_threshold);
    let new_attributes = patch
        .get("attributesEnabled")
        .and_then(Value::as_bool)
        .unwrap_or(previous_attributes);
    previous.set((new_threshold, new_attributes));

    // Merge the same object into the hub snapshot object + save.
    // The hub-object Signal updates before the save attempt
    // (watch-toggle pattern); on failure the merged object stays
    // in the snapshot dirty for the close-save retry.
    let hub = merge_patch_into_hub_and_save(
        snapshot,
        hub_object,
        status_note,
        "faceSettings",
        &patch,
        "face settings",
    );

    if needs_recluster {
        let images = hub
            .as_ref()
            .and_then(|hub_value| hub_value.get("images"))
            .cloned()
            .unwrap_or_else(|| json!([]));
        let _ = vha_core::handlers::face_recluster(&state.0, sink, vec![images]);
    }
}

/// Commit one photo-settings edit (whole-object patch flow,
/// mirroring [`commit_face_edit`]): build the defaults-filled
/// current settings (`VhaState::photo_settings()`, seeded from the
/// hub object at hub open) with `enabled` replaced, send it to
/// core `photo_settings_updated` FIRST (its args are
/// `(state, [patch])` — no sink), then merge the same object into
/// the hub object's `photoSettings` and save immediately via
/// `save_hub_object`. A failed core patch changes nothing (the UI
/// reads core state, so the controlled checkbox reverts) and a
/// failed hub save leaves the core patch standing; both only note
/// `photo settings not saved: {error}` in the status line (the hub
/// snapshot keeps the merged object dirty for the close-save
/// retry). Toggling never rescans — it applies from the next
/// import.
pub(super) fn commit_photo_edit(
    state: &SharedState,
    snapshot: &SharedSnapshot,
    hub_object: &mut Signal<Option<Value>>,
    status_note: &mut Signal<String>,
    enabled: bool,
) {
    let current = state.0.photo_settings().unwrap_or(Value::Null);
    let patch = photo_settings_patch(&current, enabled);
    if let Err(error) = vha_core::handlers::photo_settings_updated(&state.0, vec![patch.clone()]) {
        status_note.set(format!("photo settings not saved: {error}"));
        return;
    }

    // Merge the same object into the hub snapshot object + save
    // (face-edit pattern): the hub-object Signal updates before
    // the save attempt; on failure the merged object stays in the
    // snapshot dirty for the close-save retry.
    let _ = merge_patch_into_hub_and_save(
        snapshot,
        hub_object,
        status_note,
        "photoSettings",
        &patch,
        "photo settings",
    );
}
