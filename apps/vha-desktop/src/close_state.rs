//! Close-state snapshot shared with the close-veto handler: the
//! production form of the Task 1 prototype that used to live in
//! `main.rs`. The veto handler (registered in `app.rs`) only ever
//! touches this snapshot, never Dioxus Signals, so every UI mutation
//! site must mirror its change here through the helpers below.
//!
//! Save seams: there is exactly one save function per artifact —
//! `save_settings_edit` (settings.json via core `settings::save`)
//! and `save_hub_object` (.vha2 via core `hub::save`) for the
//! save-on-change paths, and `run_close_save` below for the close
//! paths (OS X veto and tray Quit both funnel into it). The
//! debounced scan flush (`flush_pending_scan_save`) also writes
//! the .vha2 via core `hub::save` under the snapshot lock, but
//! emits no dialog; the close/flush paths remain authoritative.
//! The close
//! save normally delegates to core `handlers::close_with_save`
//! (settings first, then the hub, one error dialog through the
//! sink) built from this snapshot; the single exception is the
//! settings-load-failed case, where the snapshot settings are the
//! `{}` fallback and must never be written (see `run_close_save`).
//!
//! Snapshot-update semantics differ per artifact, deliberately:
//! - Settings: the snapshot (and the UI Signal) update ONLY on a
//!   successful save. A failed edit is dropped (controlled inputs
//!   revert to the last-saved value) so what the user sees is always
//!   what is on disk.
//! - Hub: the mutated hub object is recorded in the snapshot before
//!   the save attempt and `dirty` stays set on failure, so a later
//!   close-save can retry the visible-but-unsaved mutation (the
//!   Task 4 Play-increment semantics, preserved).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

/// Shared close state read by the veto handler. The handler only ever
/// touches this snapshot, never Dioxus Signals.
pub(crate) struct CloseSnapshot {
    pub(crate) dirty: bool,
    pub(crate) last_error: Option<String>,
    /// Last hub object handed to / recorded by the shell (in-memory
    /// truth for the Task 7 close save, including unsaved mutations).
    pub(crate) hub_object: Option<Value>,
    pub(crate) hub_path: Option<PathBuf>,
    /// Settings as last successfully loaded/saved. Edits merge into
    /// this value, so untouched keys survive verbatim.
    pub(crate) settings: Value,
    /// Startup `settings::load` failed: the in-memory settings are
    /// the `{}` fallback and must NEVER be written over the real
    /// (malformed) settings.json. Saving is blocked while set.
    pub(crate) settings_load_failed: bool,
    /// Monotonic generation for debounced scan saves. Bumped on
    /// every hub open and every recorded mutation, so it advances
    /// across hub switches and a token armed for a previous hub
    /// can never match the current pending generation.
    pub(crate) scan_generation: u64,
    /// Generation whose scan accumulation has not yet been
    /// debounce-saved (`None` when nothing is pending). A flush
    /// token must equal this value or it resolves as stale.
    pub(crate) pending_scan_generation: Option<u64>,
}

impl CloseSnapshot {
    pub(crate) fn new(settings: Value, settings_load_failed: bool) -> Self {
        Self {
            dirty: false,
            last_error: None,
            hub_object: None,
            hub_path: None,
            settings,
            settings_load_failed,
            scan_generation: 0,
            pending_scan_generation: None,
        }
    }
}

fn lock_snapshot(
    snapshot: &Arc<Mutex<CloseSnapshot>>,
) -> Result<std::sync::MutexGuard<'_, CloseSnapshot>, String> {
    snapshot
        .lock()
        .map_err(|_| "close snapshot is unavailable".to_string())
}

/// Apply one settings edit to the snapshot's settings and save the
/// merged object through core `settings::save`. The snapshot — and
/// the returned value the caller mirrors into the settings Signal —
/// update ONLY on success; on failure the snapshot keeps the
/// last-saved settings untouched and the file is unchanged (core
/// writes atomically with backup). While `settings_load_failed` is
/// set, saving is blocked outright so the `{}` fallback can never
/// overwrite a malformed-but-real settings.json. A no-op edit
/// (merged == current) skips the write entirely.
pub(crate) fn save_settings_edit<F>(
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    settings_path: &Path,
    edit: F,
) -> Result<Value, String>
where
    F: FnOnce(&mut Value),
{
    let mut snap = lock_snapshot(snapshot)?;
    if snap.settings_load_failed {
        return Err(
            "settings load failed at startup; saving blocked so the malformed settings.json \
             is not overwritten"
                .to_string(),
        );
    }
    let mut merged = snap.settings.clone();
    if !merged.is_object() {
        merged = json!({});
    }
    edit(&mut merged);
    if merged == snap.settings {
        return Ok(snap.settings.clone());
    }
    vha_core::settings::save(settings_path, &merged)?;
    snap.settings = merged.clone();
    snap.last_error = None;
    Ok(merged)
}

/// Record a hub as opened (or created): snapshot mirror of the
/// `final-object-returning` Signals. Does not save anything.
/// The snapshot hub is replaced by the authoritative object, so the
/// dirty flag clears — honest only because switch paths flush the
/// previous hub first (`flush_previous_hub_before_open` in the
/// header open path and the wizard create path, core
/// `load_this_vha_file` semantics): a failed flush aborts the
/// switch before this is ever called, leaving the previous hub,
/// its path, and `dirty=true` intact. Mutations after the open set
/// `dirty` again through `record_hub_mutation` / `save_hub_object`.
/// Opening also advances the scan generation and clears any
/// pending scan token, so a debounced flush armed for the
/// previous hub resolves as stale and can never write the new hub.
pub(crate) fn record_hub_opened(
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    hub_object: Option<Value>,
    hub_path: &str,
) {
    if let Ok(mut snap) = lock_snapshot(snapshot) {
        snap.hub_object = hub_object;
        snap.dirty = false;
        snap.scan_generation += 1;
        snap.pending_scan_generation = None;
        if !hub_path.is_empty() {
            snap.hub_path = Some(PathBuf::from(hub_path));
        }
    }
}

/// True when two hub objects are equal key-for-key except for
/// `images`, which the caller compares separately.
fn same_fields_except_images(a: &Value, b: &Value) -> bool {
    let (Some(a), Some(b)) = (a.as_object(), b.as_object()) else {
        return false;
    };
    a.len() == b.len()
        && a.iter()
            .all(|(key, value)| b.get(key).is_some_and(|other| key == "images" || other == value))
}

/// Append-only fast path for the recorded hub: when `incoming` differs
/// from `recorded` only by elements appended to `images` (scan
/// accumulation), push those elements onto the recorded array instead
/// of replacing the whole object. Returns false when the values do not
/// have that shape (first record, deletion, in-place edit), leaving
/// `recorded` untouched so the caller can take the full replacement.
fn extend_recorded_images(recorded: &mut Value, incoming: &Value) -> bool {
    let Some(recorded_images) = recorded.get("images").and_then(Value::as_array) else {
        return false;
    };
    let start = recorded_images.len();
    let Some(incoming_images) = incoming.get("images").and_then(Value::as_array) else {
        return false;
    };
    if start > incoming_images.len()
        || !recorded_images.iter().eq(incoming_images.iter().take(start))
        || !same_fields_except_images(recorded, incoming)
    {
        return false;
    }
    if let Some(images) = recorded.get_mut("images").and_then(Value::as_array_mut) {
        images.extend_from_slice(&incoming_images[start..]);
        true
    } else {
        false
    }
}

/// Record an in-memory hub mutation (scan accumulation) in the
/// snapshot. This schedules a debounced save; the caller owns the
/// timer and passes the returned generation as the token to
/// `flush_pending_scan_save`. The close save (Task 7) must also
/// see the accumulated object, not the stale open-time one.
/// Returns 0 when the snapshot lock is unavailable: 0 is never a
/// pending generation (generations increment from 0 before being
/// assigned), so such a token resolves as stale.
pub(crate) fn record_hub_mutation(
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    hub_object: &Value,
) -> u64 {
    let Ok(mut snap) = lock_snapshot(snapshot) else {
        return 0;
    };
    snap.scan_generation += 1;
    let generation = snap.scan_generation;
    snap.pending_scan_generation = Some(generation);
    // Scan accumulation only appends to `images`: clone just the new
    // elements instead of the whole hub on every event. Anything else
    // (first record, deletion, in-place edit) replaces the record.
    if !snap
        .hub_object
        .as_mut()
        .is_some_and(|recorded| extend_recorded_images(recorded, hub_object))
    {
        snap.hub_object = Some(hub_object.clone());
    }
    snap.dirty = true;
    generation
}

/// Save a mutated hub object through core `hub::save`. The snapshot
/// hub is updated before the attempt and `dirty` is set; only a
/// successful save clears `dirty` (and `last_error`). On failure the
/// snapshot keeps the mutated object with `dirty=true` so the close
/// save can retry — matching the shell's visible-but-unsaved
/// increment semantics. Errors when no hub path is recorded.
pub(crate) fn save_hub_object(
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    hub_object: &Value,
) -> Result<(), String> {
    let mut snap = lock_snapshot(snapshot)?;
    let Some(path) = snap.hub_path.clone() else {
        return Err("no hub path recorded; hub change not saved".to_string());
    };
    snap.hub_object = Some(hub_object.clone());
    snap.dirty = true;
    match vha_core::hub::save(&path, hub_object) {
        Ok(()) => {
            snap.dirty = false;
            snap.last_error = None;
            Ok(())
        }
        Err(error) => {
            snap.last_error = Some(error.clone());
            Err(error)
        }
    }
}

/// Outcome of one debounced scan-save flush. `Failed` carries the
/// save error for the caller to surface (status line); this module
/// emits no dialog for a scan flush.
#[derive(Debug, PartialEq)]
pub(crate) enum ScanSaveOutcome {
    /// The persisted hub was written; dirty and pending cleared.
    Saved,
    /// The token is no longer the pending generation (a newer
    /// accumulation, a hub switch, or a close/flush save superseded
    /// it). Nothing was written.
    Stale,
    /// The save could not be performed; `dirty`, the pending
    /// generation, and `last_error` were left for a retry.
    Failed(String),
    /// The token is current but nothing is dirty (another save
    /// path already persisted the hub). Nothing was written.
    NotDirty,
}

/// Debounced scan-save flush: persist the hub recorded by
/// `record_hub_mutation` when `token` is still the pending scan
/// generation. The snapshot lock is held across the save (like the
/// save-on-change helpers and `run_close_save`), so a concurrent
/// UI mutation cannot be lost between the save and the dirty
/// update — it lands as a newer generation instead. Never emits a
/// dialog: surfacing a `Failed` outcome is the caller's status
/// line, while the close/flush paths remain authoritative.
pub(crate) fn flush_pending_scan_save(
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    token: u64,
) -> ScanSaveOutcome {
    let mut snap = match lock_snapshot(snapshot) {
        Ok(guard) => guard,
        Err(error) => return ScanSaveOutcome::Failed(error),
    };
    if snap.pending_scan_generation != Some(token) {
        return ScanSaveOutcome::Stale;
    }
    if !snap.dirty {
        return ScanSaveOutcome::NotDirty;
    }
    let (Some(hub), Some(path)) = (snap.hub_object.clone(), snap.hub_path.clone()) else {
        let error = if snap.hub_object.is_none() {
            "Cannot determine which hub object to save: unsaved changes have no recorded hub \
             object"
                .to_string()
        } else {
            "Cannot determine which hub file to save".to_string()
        };
        snap.last_error = Some(error.clone());
        return ScanSaveOutcome::Failed(error);
    };
    match vha_core::hub::save(&path, &hub) {
        Ok(()) => {
            snap.dirty = false;
            snap.pending_scan_generation = None;
            snap.last_error = None;
            ScanSaveOutcome::Saved
        }
        Err(error) => {
            snap.last_error = Some(error.clone());
            ScanSaveOutcome::Failed(error)
        }
    }
}

/// Emit one error dialog through the sink, replicating core's
/// `show_error` shape ([localized "error" title, content, details]).
/// Used by the shell-side paths that fork part of a core handler's
/// save flow (the load-failed close path and the flush-before-switch
/// gate); the normal close path lets core emit.
fn emit_error_dialog(
    state: &vha_core::state::VhaState,
    sink: &Arc<dyn vha_core::EventSink>,
    content: &str,
    error: &str,
) {
    sink.emit(
        "show-msg-dialog",
        vec![
            Value::String(state.system_message("error", "Error")),
            Value::String(content.to_string()),
            Value::String(error.to_string()),
        ],
    );
}

impl CloseSnapshot {
    /// Flush the previous hub's unsaved mutation to its recorded
    /// path through core `hub::save` (including `prepare_for_save`),
    /// in preparation for switching to another hub. Clean snapshot:
    /// no-op, the file is not rewritten. Dirty: on success `dirty`
    /// and any pending scan generation clear (and `last_error`);
    /// on failure `dirty`, the hub object,
    /// and the hub path are left intact for a retry and the error is
    /// recorded in `last_error` and returned. When dirty but no hub
    /// path/object is recorded there is nothing identifiable to save,
    /// so it fails like core's `load_this_vha_file` ("Cannot determine
    /// which hub to save before opening another") rather than
    /// silently discarding the mutation.
    pub(crate) fn flush_previous_hub(&mut self) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        let result = match (self.hub_object.clone(), self.hub_path.clone()) {
            (Some(hub), Some(path)) => vha_core::hub::save(&path, &hub),
            _ => Err("Cannot determine which hub to save before opening another".to_string()),
        };
        match result {
            Ok(()) => {
                self.dirty = false;
                self.pending_scan_generation = None;
                self.last_error = None;
                Ok(())
            }
            Err(error) => {
                self.last_error = Some(error.clone());
                Err(error)
            }
        }
    }
}

/// Flush-before-switch gate for the shell's hub-switch paths
/// (header open and wizard create), mirroring core
/// `load_this_vha_file`: save the current dirty hub first and
/// refuse the switch when that save fails. On failure exactly one
/// error dialog is emitted through the sink (core's
/// `load_this_vha_file` content string) and the caller must abort
/// the switch without opening/creating or replacing any hub state;
/// the snapshot keeps the dirty previous hub for a retry. On
/// success (including the clean no-op) the caller proceeds as
/// before and `record_hub_opened` then records the new hub clean.
pub(crate) fn flush_previous_hub_before_open(
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    state: &vha_core::state::VhaState,
    sink: &Arc<dyn vha_core::EventSink>,
) -> Result<(), String> {
    let mut snap = match snapshot.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    match snap.flush_previous_hub() {
        Ok(()) => Ok(()),
        Err(error) => {
            emit_error_dialog(
                state,
                sink,
                "The current hub could not be saved. The other hub was not opened.",
                &error,
            );
            Err(error)
        }
    }
}

/// The shared close save-check behind both close paths: the OS X
/// veto handler (fork `handle_close_requested`) and tray Quit
/// (which simply requests the same close, so the veto performs the
/// check — one save path, never two). Returns `true` when the
/// window may close, `false` to veto and stay open.
///
/// - Not dirty: close immediately, nothing is saved or emitted.
/// - Dirty, settings loaded fine: delegate to core
///   `handlers::close_with_save` with `[snapshot settings,
///   snapshot hub object or Null]` — core saves settings first,
///   then the hub (when non-null), emits exactly one error dialog
///   through the sink on failure, and sets `allow_quit` on success.
///   The snapshot settings are the last-saved value (edits save
///   immediately), so re-saving them here is idempotent.
/// - Dirty, settings load failed at startup: core's
///   `close_with_save` saves arg0 unconditionally — `{}`, its
///   non-object fallback, would clobber the real malformed
///   settings.json, and a Null arg0 makes core fail the settings
///   save before ever reaching the hub. So this path saves only
///   the hub, through core `hub::save` to the snapshot-recorded
///   hub path, replicating core's pre-save steps
///   (`cancel_background_work` + the done progress emission) and
///   its single error dialog emission, and sets `allow_quit` on
///   success. The `{}` fallback settings are never written.
///
/// In both branches, `dirty` without a recorded hub object or hub
/// path fails closed (veto): delegating would save settings only
/// and clear `dirty` over unsaved changes (core skips the hub save
/// for a null arg1, and the load-failed path has no object to
/// write). The normal branch vetoes before delegating — settings
/// are not rewritten — emitting exactly one dialog in core's
/// failure shape; the load-failed branch reaches the same shape
/// through its failure arm below.
///
/// On success `dirty` and any pending scan generation clear
/// (and `last_error`); on failure `dirty` stays set and
/// `last_error` records the error so a later
/// close attempt retries the same snapshot contents. The snapshot
/// lock is held across the save (like the save-on-change helpers),
/// so a concurrent UI mutation cannot be lost between the save and
/// the dirty update. A poisoned lock is recovered via `into_inner`
/// — a previous panic while holding it (the fork veto catches
/// handler panics) must not wedge every later close attempt.
pub(crate) fn run_close_save(
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    state: &Arc<vha_core::state::VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    assets: &Arc<dyn vha_core::AssetAccess>,
) -> bool {
    let mut snap = match snapshot.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if !snap.dirty {
        return true;
    }

    if snap.settings_load_failed {
        state.cancel_background_work();
        sink.emit(
            "import-progress-update",
            vec![Value::from(1), Value::from(1), Value::String("done".to_string())],
        );
        let result: Result<(), String> = match (snap.hub_object.clone(), snap.hub_path.clone()) {
            (Some(hub), Some(path)) => vha_core::hub::save(&path, &hub),
            (Some(_), None) => Err("Cannot determine which hub file to save".to_string()),
            // Fail closed while dirty: with no recorded hub object
            // there is nothing identifiable to save, so veto via the
            // same single-dialog failure below rather than reporting
            // success and clearing `dirty` over unsaved changes.
            (None, _) => Err(
                "Cannot determine which hub object to save: unsaved changes have no recorded \
                 hub object"
                    .to_string(),
            ),
        };
        return match result {
            Ok(()) => {
                state.allow_quit();
                snap.dirty = false;
                snap.pending_scan_generation = None;
                snap.last_error = None;
                true
            }
            Err(error) => {
                emit_error_dialog(
                    state,
                    sink,
                    "Changes could not be saved. The app will stay open.",
                    &error,
                );
                snap.last_error = Some(error);
                false
            }
        };
    }

    // Fail closed while dirty: core's `close_with_save` skips the
    // hub save entirely when arg1 is null, so delegating a dirty
    // snapshot with no recorded hub object (or no recorded hub
    // path) would save settings only, report success, and clear
    // `dirty` below — quitting with unsaved changes. Veto before
    // delegating instead, mirroring core's pre-save steps and its
    // single-dialog failure shape, without rewriting settings.
    // `dirty` stays set so a later close attempt retries once a
    // hub object/path is recorded.
    let hub_missing_error: Option<String> = match (&snap.hub_object, &snap.hub_path) {
        (Some(_), Some(_)) => None,
        (None, _) => Some(
            "Cannot determine which hub object to save: unsaved changes have no recorded hub \
             object"
                .to_string(),
        ),
        (Some(_), None) => Some("Cannot determine which hub file to save".to_string()),
    };
    if let Some(error) = hub_missing_error {
        state.cancel_background_work();
        sink.emit(
            "import-progress-update",
            vec![Value::from(1), Value::from(1), Value::String("done".to_string())],
        );
        emit_error_dialog(
            state,
            sink,
            "Changes could not be saved. The app will stay open.",
            &error,
        );
        snap.last_error = Some(error);
        return false;
    }

    let hub_arg = snap
        .hub_object
        .clone()
        .expect("hub object presence checked above");
    let args = vec![snap.settings.clone(), hub_arg];
    match vha_core::handlers::close_with_save(state, sink, assets.as_ref(), args) {
        Ok(()) => {
            snap.dirty = false;
            snap.pending_scan_generation = None;
            snap.last_error = None;
            true
        }
        Err(error) => {
            // Core already emitted the single error dialog through
            // the sink; never emit a second one from here.
            snap.last_error = Some(error);
            false
        }
    }
}

/// Set `inputDirs[<index>].watch` on a hub object (Tier B watch
/// toggle merge). Returns false when the entry does not exist.
pub(crate) fn set_input_dir_watch(hub: &mut Value, index: u64, watch: bool) -> bool {
    let Some(entry) = hub
        .get_mut("inputDirs")
        .and_then(Value::as_object_mut)
        .and_then(|dirs| dirs.get_mut(&index.to_string()))
        .and_then(Value::as_object_mut)
    else {
        return false;
    };
    entry.insert("watch".to_string(), Value::Bool(watch));
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("opencode")
            .join(format!("vha-desktop-close-state-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn snapshot_with(settings: Value, load_failed: bool) -> Arc<Mutex<CloseSnapshot>> {
        Arc::new(Mutex::new(CloseSnapshot::new(settings, load_failed)))
    }

    #[test]
    fn settings_edit_merges_saves_and_updates_snapshot_on_success() {
        let dir = temp_dir("save-ok");
        let path = dir.join("settings.json");
        let base = json!({
            "appState": { "language": "ja", "currentSort": "default" },
            "shortcuts": { "d": "darkMode" },
            "untouched": { "nested": [1, 2, { "x": true }] }
        });
        std::fs::write(&path, base.to_string()).unwrap();
        let snap = snapshot_with(base.clone(), false);

        let merged = save_settings_edit(&snap, &path, |s| {
            s["appState"]["language"] = json!("en");
        })
        .expect("save");

        assert_eq!(merged["appState"]["language"], json!("en"));
        // Untouched keys preserved verbatim in snapshot, return, disk.
        let on_disk: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(on_disk["untouched"], base["untouched"]);
        assert_eq!(on_disk["shortcuts"], base["shortcuts"]);
        assert_eq!(on_disk["appState"]["currentSort"], json!("default"));
        assert_eq!(snap.lock().unwrap().settings, merged);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_edit_blocked_when_load_failed_and_file_untouched() {
        // Load-failure guard: the {} fallback must never be written
        // over a malformed-but-real settings.json.
        let dir = temp_dir("load-failed");
        let path = dir.join("settings.json");
        let original = b"{ malformed json".to_vec();
        std::fs::write(&path, &original).unwrap();
        let snap = snapshot_with(json!({}), true);

        let result = save_settings_edit(&snap, &path, |s| {
            s["appState"] = json!({ "language": "en" });
        });
        assert!(result.is_err(), "expected blocked save, got {result:?}");
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert_eq!(snap.lock().unwrap().settings, json!({}));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_edit_failure_leaves_snapshot_settings_unchanged() {
        let dir = temp_dir("save-fails");
        // A regular file as a path component makes the write fail.
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, b"x").unwrap();
        let path = blocker.join("settings.json");
        let base = json!({ "appState": { "language": "ja" } });
        let snap = snapshot_with(base.clone(), false);

        let result = save_settings_edit(&snap, &path, |s| {
            s["appState"]["language"] = json!("en");
        });
        assert!(result.is_err());
        assert_eq!(snap.lock().unwrap().settings, base);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_noop_edit_skips_write() {
        let dir = temp_dir("noop");
        let path = dir.join("settings.json");
        let base = json!({ "appState": { "language": "ja" } });
        std::fs::write(&path, base.to_string()).unwrap();
        let before = std::fs::read(&path).unwrap();
        let snap = snapshot_with(base.clone(), false);

        let merged = save_settings_edit(&snap, &path, |s| {
            s["appState"]["language"] = json!("ja");
        })
        .expect("noop edit");
        assert_eq!(merged, base);
        assert_eq!(std::fs::read(&path).unwrap(), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn sample_hub() -> Value {
        json!({
            "hubName": "demo",
            "inputDirs": { "0": { "path": "C:\\videos", "watch": false } },
            "images": [
                { "fileName": "a.mp4", "partialPath": "", "inputSource": 0, "timesPlayed": 1 }
            ]
        })
    }

    #[test]
    fn save_hub_object_writes_and_clears_dirty() {
        let dir = temp_dir("hub-ok");
        let path = dir.join("demo.vha2");
        let snap = snapshot_with(json!({}), false);
        record_hub_opened(&snap, Some(sample_hub()), path.to_string_lossy().as_ref());

        save_hub_object(&snap, &sample_hub()).expect("hub save");
        let on_disk: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(on_disk["hubName"], json!("demo"));
        let guard = snap.lock().unwrap();
        assert!(!guard.dirty);
        assert_eq!(guard.hub_object, Some(sample_hub()));
        assert_eq!(guard.hub_path, Some(path.clone()));
        drop(guard);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_hub_object_failure_keeps_mutation_and_dirty() {
        let dir = temp_dir("hub-fails");
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, b"x").unwrap();
        let path = blocker.join("demo.vha2");
        let snap = snapshot_with(json!({}), false);
        record_hub_opened(&snap, Some(sample_hub()), path.to_string_lossy().as_ref());

        let mut mutated = sample_hub();
        mutated["images"][0]["timesPlayed"] = json!(2);
        let result = save_hub_object(&snap, &mutated);
        assert!(result.is_err());
        let guard = snap.lock().unwrap();
        assert!(guard.dirty);
        assert_eq!(guard.hub_object, Some(mutated));
        assert!(guard.last_error.is_some());
        drop(guard);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_input_dir_watch_toggles_only_existing_entry() {
        let mut hub = sample_hub();
        assert!(set_input_dir_watch(&mut hub, 0, true));
        assert_eq!(hub["inputDirs"]["0"]["watch"], json!(true));
        assert_eq!(hub["inputDirs"]["0"]["path"], json!("C:\\videos"));
        assert!(!set_input_dir_watch(&mut hub, 9, true));
    }

    #[test]
    fn opened_hub_clears_previous_dirty_flag() {
        // Opening a hub replaces the snapshot hub with the
        // authoritative object: a previous hub's unsaved flag must
        // not carry over (the close save would otherwise write the
        // new hub on a clean close). Crucially the clear is honest
        // only because the switch path flushed the previous hub
        // first — assert the previous hub's mutation reached DISK
        // (timesPlayed 2), not just that the flag cleared.
        let dir = temp_dir("reopen-clears-dirty");
        let path_a = dir.join("a.vha2");
        std::fs::write(&path_a, sample_hub().to_string()).unwrap();
        let snap = snapshot_with(json!({}), false);
        record_hub_opened(&snap, Some(sample_hub()), path_a.to_string_lossy().as_ref());
        record_hub_mutation(&snap, &mutated_hub());
        assert!(snap.lock().unwrap().dirty);
        snap.lock().unwrap().flush_previous_hub().expect("flush previous hub");
        let on_disk: Value = serde_json::from_slice(&std::fs::read(&path_a).unwrap()).unwrap();
        assert_eq!(
            on_disk["images"][0]["timesPlayed"],
            json!(2),
            "previous hub mutation must be persisted before the switch"
        );
        let mut other = sample_hub();
        other["hubName"] = json!("other");
        record_hub_opened(&snap, Some(other.clone()), dir.join("b.vha2").to_string_lossy().as_ref());
        let guard = snap.lock().unwrap();
        assert!(!guard.dirty);
        assert_eq!(guard.hub_object, Some(other));
        drop(guard);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- run_close_save (Task 7) ---

    #[derive(Default)]
    struct RecordingSink {
        events: Mutex<Vec<(String, Vec<Value>)>>,
    }

    impl vha_core::EventSink for RecordingSink {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.events.lock().unwrap().push((channel.to_string(), args));
        }
    }

    struct OkAssets;

    impl vha_core::AssetAccess for OkAssets {
        fn allow_directory(&self, _dir: &Path) -> Result<(), String> {
            Ok(())
        }
    }

    /// Serializes the env-dependent VhaState constructions below:
    /// `PORTABLE_EXECUTABLE_DIR` is process-global, so the
    /// set-var + construct + restore sequence (and the rest of each
    /// test) must not interleave with another test doing the same.
    static PORTABLE_ENV_LOCK: Mutex<()> = Mutex::new(());

    fn portable_state_guard() -> std::sync::MutexGuard<'static, ()> {
        match PORTABLE_ENV_LOCK.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn portable_state(dir: &Path) -> Arc<vha_core::state::VhaState> {
        let previous = std::env::var_os("PORTABLE_EXECUTABLE_DIR");
        std::env::set_var("PORTABLE_EXECUTABLE_DIR", dir);
        let state = vha_core::state::VhaState::new().expect("state");
        match previous {
            Some(value) => std::env::set_var("PORTABLE_EXECUTABLE_DIR", value),
            None => std::env::remove_var("PORTABLE_EXECUTABLE_DIR"),
        }
        Arc::new(state)
    }

    fn recording() -> (Arc<RecordingSink>, Arc<dyn vha_core::EventSink>) {
        let recording = Arc::new(RecordingSink::default());
        let sink: Arc<dyn vha_core::EventSink> = recording.clone();
        (recording, sink)
    }

    fn dialogs(recording: &RecordingSink) -> Vec<Vec<Value>> {
        recording
            .events
            .lock()
            .unwrap()
            .iter()
            .filter(|(channel, _)| channel == "show-msg-dialog")
            .map(|(_, args)| args.clone())
            .collect()
    }

    fn mutated_hub() -> Value {
        let mut hub = sample_hub();
        hub["images"][0]["timesPlayed"] = json!(2);
        hub
    }

    #[test]
    fn close_save_clean_proceeds_without_saving_or_emitting() {
        let _lock = portable_state_guard();
        let dir = temp_dir("close-clean");
        let state = portable_state(&dir);
        let (rec, sink) = recording();
        let assets: Arc<dyn vha_core::AssetAccess> = Arc::new(OkAssets);
        let snap = snapshot_with(json!({ "appState": { "language": "ja" } }), false);
        assert!(run_close_save(&snap, &state, &sink, &assets));
        assert!(!state.settings_file().exists(), "clean close must not write settings");
        assert!(rec.events.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn close_save_dirty_saves_settings_then_hub_and_clears_dirty() {
        let _lock = portable_state_guard();
        let dir = temp_dir("close-ok");
        let state = portable_state(&dir);
        let (_rec, sink) = recording();
        let assets: Arc<dyn vha_core::AssetAccess> = Arc::new(OkAssets);
        let hub_dir = dir.join("hub");
        std::fs::create_dir_all(&hub_dir).unwrap();
        let hub_path = hub_dir.join("demo.vha2");
        std::fs::write(&hub_path, sample_hub().to_string()).unwrap();
        let settings = json!({
            "appState": {
                "language": "ja",
                "currentVhaFile": hub_path.to_string_lossy().to_string()
            }
        });
        let snap = snapshot_with(settings.clone(), false);
        record_hub_opened(&snap, Some(sample_hub()), hub_path.to_string_lossy().as_ref());
        record_hub_mutation(&snap, &mutated_hub());
        assert!(snap.lock().unwrap().dirty);

        assert!(run_close_save(&snap, &state, &sink, &assets));

        let saved_settings: Value =
            serde_json::from_slice(&std::fs::read(state.settings_file()).unwrap()).unwrap();
        assert_eq!(saved_settings, settings);
        let saved_hub: Value = serde_json::from_slice(&std::fs::read(&hub_path).unwrap()).unwrap();
        assert_eq!(saved_hub["images"][0]["timesPlayed"], json!(2));
        let guard = snap.lock().unwrap();
        assert!(!guard.dirty);
        assert!(guard.last_error.is_none());
        drop(guard);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn close_save_dirty_hub_failure_keeps_dirty_and_emits_one_dialog() {
        let _lock = portable_state_guard();
        let dir = temp_dir("close-hub-fails");
        let state = portable_state(&dir);
        let (rec, sink) = recording();
        let assets: Arc<dyn vha_core::AssetAccess> = Arc::new(OkAssets);
        // A regular file as a path component makes the hub write fail.
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, b"x").unwrap();
        let hub_path = blocker.join("demo.vha2");
        let settings = json!({
            "appState": { "currentVhaFile": hub_path.to_string_lossy().to_string() }
        });
        let snap = snapshot_with(settings, false);
        record_hub_opened(&snap, Some(sample_hub()), hub_path.to_string_lossy().as_ref());
        record_hub_mutation(&snap, &mutated_hub());

        assert!(!run_close_save(&snap, &state, &sink, &assets));

        let guard = snap.lock().unwrap();
        assert!(guard.dirty);
        assert!(guard.last_error.is_some());
        drop(guard);
        let dialogs = dialogs(&rec);
        assert_eq!(dialogs.len(), 1, "exactly one dialog: {dialogs:?}");
        assert_eq!(
            dialogs[0][1],
            Value::String("Changes could not be saved. The app will stay open.".to_string())
        );
        assert!(!state.ready_to_quit());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn close_save_load_failed_never_writes_settings_and_saves_hub_only() {
        let _lock = portable_state_guard();
        let dir = temp_dir("close-load-failed-ok");
        let state = portable_state(&dir);
        let (rec, sink) = recording();
        let assets: Arc<dyn vha_core::AssetAccess> = Arc::new(OkAssets);
        // The real (malformed) settings.json must survive byte-identical.
        let original = b"{ malformed json".to_vec();
        std::fs::write(state.settings_file(), &original).unwrap();
        let hub_path = dir.join("demo.vha2");
        std::fs::write(&hub_path, sample_hub().to_string()).unwrap();
        let snap = snapshot_with(json!({}), true);
        record_hub_opened(&snap, Some(sample_hub()), hub_path.to_string_lossy().as_ref());
        record_hub_mutation(&snap, &mutated_hub());

        assert!(run_close_save(&snap, &state, &sink, &assets));

        assert_eq!(std::fs::read(state.settings_file()).unwrap(), original);
        let saved_hub: Value = serde_json::from_slice(&std::fs::read(&hub_path).unwrap()).unwrap();
        assert_eq!(saved_hub["images"][0]["timesPlayed"], json!(2));
        assert!(dialogs(&rec).is_empty());
        assert!(state.ready_to_quit());
        assert!(!snap.lock().unwrap().dirty);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn close_save_load_failed_hub_failure_emits_one_dialog_and_keeps_settings() {
        let _lock = portable_state_guard();
        let dir = temp_dir("close-load-failed-fails");
        let state = portable_state(&dir);
        let (rec, sink) = recording();
        let assets: Arc<dyn vha_core::AssetAccess> = Arc::new(OkAssets);
        let original = b"{ malformed json".to_vec();
        std::fs::write(state.settings_file(), &original).unwrap();
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, b"x").unwrap();
        let hub_path = blocker.join("demo.vha2");
        let snap = snapshot_with(json!({}), true);
        record_hub_opened(&snap, Some(sample_hub()), hub_path.to_string_lossy().as_ref());
        record_hub_mutation(&snap, &mutated_hub());

        assert!(!run_close_save(&snap, &state, &sink, &assets));

        assert_eq!(std::fs::read(state.settings_file()).unwrap(), original);
        let guard = snap.lock().unwrap();
        assert!(guard.dirty);
        assert!(guard.last_error.is_some());
        drop(guard);
        let dialogs = dialogs(&rec);
        assert_eq!(dialogs.len(), 1, "exactly one dialog: {dialogs:?}");
        assert_eq!(
            dialogs[0][1],
            Value::String("Changes could not be saved. The app will stay open.".to_string())
        );
        assert!(!state.ready_to_quit());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- close_save fail-closed while dirty without hub ---
    // Dirty with no recorded hub object/path must veto in BOTH
    // branches: never a settings-only save that clears `dirty`
    // over unsaved changes, and never a rewritten settings file.

    #[test]
    fn close_save_dirty_without_hub_object_vetoes_without_rewriting_settings() {
        let _lock = portable_state_guard();
        let dir = temp_dir("close-no-hub-object");
        let state = portable_state(&dir);
        let (rec, sink) = recording();
        let assets: Arc<dyn vha_core::AssetAccess> = Arc::new(OkAssets);
        // Distinctive spacing: any core rewrite would normalize
        // these bytes, so byte equality proves no write happened.
        let original = b"{ \"appState\" : { \"language\" : \"ja\" } }".to_vec();
        std::fs::write(state.settings_file(), &original).unwrap();
        let hub_path = dir.join("demo.vha2");
        let snap = snapshot_with(json!({ "appState": { "language": "ja" } }), false);
        {
            let mut guard = snap.lock().unwrap();
            guard.dirty = true;
            guard.hub_path = Some(hub_path.clone());
        }

        assert!(!run_close_save(&snap, &state, &sink, &assets));

        assert_eq!(std::fs::read(state.settings_file()).unwrap(), original);
        assert!(
            !hub_path.exists(),
            "no hub file may be written without a hub object"
        );
        let guard = snap.lock().unwrap();
        assert!(guard.dirty, "dirty must be retained on veto");
        assert!(guard.hub_object.is_none());
        let error = guard.last_error.clone().expect("last_error recorded");
        drop(guard);
        let dialogs = dialogs(&rec);
        assert_eq!(dialogs.len(), 1, "exactly one dialog: {dialogs:?}");
        assert_eq!(
            dialogs[0][1],
            Value::String("Changes could not be saved. The app will stay open.".to_string())
        );
        assert_eq!(dialogs[0][2], Value::String(error));
        assert!(!state.ready_to_quit());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn close_save_dirty_without_hub_path_vetoes_without_rewriting_settings() {
        let _lock = portable_state_guard();
        let dir = temp_dir("close-no-hub-path");
        let state = portable_state(&dir);
        let (rec, sink) = recording();
        let assets: Arc<dyn vha_core::AssetAccess> = Arc::new(OkAssets);
        let original = b"{ \"appState\" : { \"language\" : \"ja\" } }".to_vec();
        std::fs::write(state.settings_file(), &original).unwrap();
        let snap = snapshot_with(json!({ "appState": { "language": "ja" } }), false);
        // Object recorded + dirty, but no path ever recorded.
        record_hub_mutation(&snap, &mutated_hub());
        assert!(snap.lock().unwrap().hub_path.is_none());

        assert!(!run_close_save(&snap, &state, &sink, &assets));

        assert_eq!(std::fs::read(state.settings_file()).unwrap(), original);
        let guard = snap.lock().unwrap();
        assert!(guard.dirty, "dirty must be retained on veto");
        assert_eq!(guard.hub_object, Some(mutated_hub()));
        let error = guard.last_error.clone().expect("last_error recorded");
        drop(guard);
        let dialogs = dialogs(&rec);
        assert_eq!(dialogs.len(), 1, "exactly one dialog: {dialogs:?}");
        assert_eq!(
            dialogs[0][1],
            Value::String("Changes could not be saved. The app will stay open.".to_string())
        );
        assert_eq!(dialogs[0][2], Value::String(error));
        assert!(!state.ready_to_quit());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn close_save_load_failed_without_hub_object_vetoes_and_keeps_settings() {
        let _lock = portable_state_guard();
        let dir = temp_dir("close-load-failed-no-hub-object");
        let state = portable_state(&dir);
        let (rec, sink) = recording();
        let assets: Arc<dyn vha_core::AssetAccess> = Arc::new(OkAssets);
        let original = b"{ malformed json".to_vec();
        std::fs::write(state.settings_file(), &original).unwrap();
        let hub_path = dir.join("demo.vha2");
        let snap = snapshot_with(json!({}), true);
        {
            let mut guard = snap.lock().unwrap();
            guard.dirty = true;
            guard.hub_path = Some(hub_path.clone());
        }

        assert!(!run_close_save(&snap, &state, &sink, &assets));

        assert_eq!(std::fs::read(state.settings_file()).unwrap(), original);
        assert!(
            !hub_path.exists(),
            "no hub file may be written without a hub object"
        );
        let guard = snap.lock().unwrap();
        assert!(guard.dirty, "dirty must be retained on veto");
        assert!(guard.hub_object.is_none());
        let error = guard.last_error.clone().expect("last_error recorded");
        drop(guard);
        let dialogs = dialogs(&rec);
        assert_eq!(dialogs.len(), 1, "exactly one dialog: {dialogs:?}");
        assert_eq!(
            dialogs[0][1],
            Value::String("Changes could not be saved. The app will stay open.".to_string())
        );
        assert_eq!(dialogs[0][2], Value::String(error));
        assert!(!state.ready_to_quit());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn close_save_load_failed_without_hub_path_vetoes_and_keeps_settings() {
        let _lock = portable_state_guard();
        let dir = temp_dir("close-load-failed-no-hub-path");
        let state = portable_state(&dir);
        let (rec, sink) = recording();
        let assets: Arc<dyn vha_core::AssetAccess> = Arc::new(OkAssets);
        let original = b"{ malformed json".to_vec();
        std::fs::write(state.settings_file(), &original).unwrap();
        let snap = snapshot_with(json!({}), true);
        // Object recorded + dirty, but no path ever recorded.
        record_hub_mutation(&snap, &mutated_hub());
        assert!(snap.lock().unwrap().hub_path.is_none());

        assert!(!run_close_save(&snap, &state, &sink, &assets));

        assert_eq!(std::fs::read(state.settings_file()).unwrap(), original);
        let guard = snap.lock().unwrap();
        assert!(guard.dirty, "dirty must be retained on veto");
        assert_eq!(guard.hub_object, Some(mutated_hub()));
        let error = guard.last_error.clone().expect("last_error recorded");
        drop(guard);
        let dialogs = dialogs(&rec);
        assert_eq!(dialogs.len(), 1, "exactly one dialog: {dialogs:?}");
        assert_eq!(
            dialogs[0][1],
            Value::String("Changes could not be saved. The app will stay open.".to_string())
        );
        assert_eq!(dialogs[0][2], Value::String(error));
        assert!(!state.ready_to_quit());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- flush_previous_hub_before_open (Task 7 fix round 1) ---
    // Switching hubs must flush the previous dirty hub first
    // (core load_this_vha_file semantics) instead of silently
    // discarding its unsaved mutations.

    #[test]
    fn flush_before_switch_persists_previous_hub_mutation() {
        let _lock = portable_state_guard();
        let dir = temp_dir("flush-ok");
        let state = portable_state(&dir);
        let (rec, sink) = recording();
        let hub_path = dir.join("demo.vha2");
        std::fs::write(&hub_path, sample_hub().to_string()).unwrap();
        let snap = snapshot_with(json!({}), false);
        record_hub_opened(&snap, Some(sample_hub()), hub_path.to_string_lossy().as_ref());
        record_hub_mutation(&snap, &mutated_hub());
        assert!(snap.lock().unwrap().dirty);

        flush_previous_hub_before_open(&snap, &state, &sink).expect("flush");

        // (a) previous hub file on disk contains the mutation.
        let on_disk: Value = serde_json::from_slice(&std::fs::read(&hub_path).unwrap()).unwrap();
        assert_eq!(on_disk["images"][0]["timesPlayed"], json!(2));
        assert!(dialogs(&rec).is_empty());
        assert!(!snap.lock().unwrap().dirty);

        // Then the switch records the new hub clean.
        let mut other = sample_hub();
        other["hubName"] = json!("other");
        record_hub_opened(&snap, Some(other.clone()), dir.join("other.vha2").to_string_lossy().as_ref());
        let guard = snap.lock().unwrap();
        assert!(!guard.dirty);
        assert_eq!(guard.hub_object, Some(other));
        drop(guard);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn flush_before_switch_failure_keeps_dirty_hub_and_emits_one_dialog() {
        let _lock = portable_state_guard();
        let dir = temp_dir("flush-fails");
        let state = portable_state(&dir);
        let (rec, sink) = recording();
        // A regular file as a path component makes the hub write fail.
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, b"x").unwrap();
        let hub_path = blocker.join("demo.vha2");
        let snap = snapshot_with(json!({}), false);
        record_hub_opened(&snap, Some(sample_hub()), hub_path.to_string_lossy().as_ref());
        record_hub_mutation(&snap, &mutated_hub());

        let error = flush_previous_hub_before_open(&snap, &state, &sink).unwrap_err();

        // (b) dirty stays, previous object/path intact in snapshot.
        let guard = snap.lock().unwrap();
        assert!(guard.dirty);
        assert_eq!(guard.hub_object, Some(mutated_hub()));
        assert_eq!(guard.hub_path, Some(hub_path.clone()));
        assert_eq!(guard.last_error, Some(error.clone()));
        drop(guard);
        let dialogs = dialogs(&rec);
        assert_eq!(dialogs.len(), 1, "exactly one dialog: {dialogs:?}");
        assert_eq!(
            dialogs[0][1],
            Value::String(
                "The current hub could not be saved. The other hub was not opened.".to_string()
            )
        );
        assert_eq!(dialogs[0][2], Value::String(error));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn flush_before_switch_clean_does_not_rewrite_previous_hub() {
        let _lock = portable_state_guard();
        let dir = temp_dir("flush-clean");
        let state = portable_state(&dir);
        let (rec, sink) = recording();
        let hub_path = dir.join("demo.vha2");
        // sample_hub lacks prepare_for_save's numOfFolders insert, so
        // any rewrite would change the bytes — byte equality proves
        // no write happened.
        std::fs::write(&hub_path, sample_hub().to_string()).unwrap();
        let before = std::fs::read(&hub_path).unwrap();
        let snap = snapshot_with(json!({}), false);
        record_hub_opened(&snap, Some(sample_hub()), hub_path.to_string_lossy().as_ref());
        assert!(!snap.lock().unwrap().dirty);

        flush_previous_hub_before_open(&snap, &state, &sink).expect("clean flush is a no-op");

        // (c) previous hub file untouched.
        assert_eq!(std::fs::read(&hub_path).unwrap(), before);
        assert!(dialogs(&rec).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- debounced scan save (Phase 3 Slice 1) ---
    // Scan accumulation records a mutation and returns its
    // generation as a timer token; the debounced flush writes only
    // when that token is still the pending generation, and never
    // emits a dialog (surfacing is the status line's job).

    #[test]
    fn scan_save_flush_persists_and_clears_dirty() {
        let dir = temp_dir("scan-save-ok");
        let path = dir.join("demo.vha2");
        let snap = snapshot_with(json!({}), false);
        record_hub_opened(&snap, Some(sample_hub()), path.to_string_lossy().as_ref());

        let token = record_hub_mutation(&snap, &mutated_hub());
        {
            let guard = snap.lock().unwrap();
            assert!(guard.dirty);
            assert_eq!(guard.pending_scan_generation, Some(token));
        }

        assert_eq!(
            flush_pending_scan_save(&snap, token),
            ScanSaveOutcome::Saved
        );

        let on_disk: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(on_disk["images"][0]["timesPlayed"], json!(2));
        let guard = snap.lock().unwrap();
        assert!(!guard.dirty);
        assert_eq!(guard.pending_scan_generation, None);
        assert!(guard.last_error.is_none());
        drop(guard);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_save_stale_token_is_noop_and_never_writes() {
        let dir = temp_dir("scan-save-stale");
        let path = dir.join("demo.vha2");
        let snap = snapshot_with(json!({}), false);
        record_hub_opened(&snap, Some(sample_hub()), path.to_string_lossy().as_ref());

        let token1 = record_hub_mutation(&snap, &mutated_hub());
        let mut later = mutated_hub();
        later["images"][0]["timesPlayed"] = json!(3);
        let token2 = record_hub_mutation(&snap, &later);
        assert_ne!(token1, token2);

        assert_eq!(
            flush_pending_scan_save(&snap, token1),
            ScanSaveOutcome::Stale
        );
        assert!(!path.exists(), "stale flush must never write the hub file");
        {
            let guard = snap.lock().unwrap();
            assert!(guard.dirty);
            assert_eq!(guard.pending_scan_generation, Some(token2));
        }

        assert_eq!(
            flush_pending_scan_save(&snap, token2),
            ScanSaveOutcome::Saved
        );
        let on_disk: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(on_disk["images"][0]["timesPlayed"], json!(3));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_save_failure_keeps_dirty_and_pending_without_dialog() {
        let dir = temp_dir("scan-save-fails");
        // A regular file as a path component makes the hub write fail.
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, b"x").unwrap();
        let path = blocker.join("demo.vha2");
        let snap = snapshot_with(json!({}), false);
        record_hub_opened(&snap, Some(sample_hub()), path.to_string_lossy().as_ref());
        let token = record_hub_mutation(&snap, &mutated_hub());

        let outcome = flush_pending_scan_save(&snap, token);

        match &outcome {
            ScanSaveOutcome::Failed(error) => {
                let guard = snap.lock().unwrap();
                assert!(guard.dirty);
                assert_eq!(guard.pending_scan_generation, Some(token));
                assert_eq!(guard.last_error, Some(error.clone()));
            }
            other => panic!("expected Failed, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hub_switch_invalidates_pending_scan_token() {
        let dir = temp_dir("scan-save-switch");
        let path_a = dir.join("a.vha2");
        let path_b = dir.join("b.vha2");
        std::fs::write(&path_a, sample_hub().to_string()).unwrap();
        // Distinctive bytes: any rewrite of B would change them.
        let b_original = b"{ \"hubName\" : \"b\" }".to_vec();
        std::fs::write(&path_b, &b_original).unwrap();
        let snap = snapshot_with(json!({}), false);
        record_hub_opened(&snap, Some(sample_hub()), path_a.to_string_lossy().as_ref());
        let token = record_hub_mutation(&snap, &mutated_hub());

        // The switch gate flushes A first: A still saves as before.
        snap.lock().unwrap().flush_previous_hub().expect("flush A");
        let on_disk_a: Value =
            serde_json::from_slice(&std::fs::read(&path_a).unwrap()).unwrap();
        assert_eq!(on_disk_a["images"][0]["timesPlayed"], json!(2));

        let mut other = sample_hub();
        other["hubName"] = json!("b");
        record_hub_opened(&snap, Some(other), path_b.to_string_lossy().as_ref());

        assert_eq!(
            flush_pending_scan_save(&snap, token),
            ScanSaveOutcome::Stale
        );
        assert_eq!(
            std::fs::read(&path_b).unwrap(),
            b_original,
            "stale token must not create or overwrite B's file"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- append-only hub record (deep-clone reduction) ---
    // Scan accumulation appends to `images`; the snapshot must follow
    // by pushing only the new elements, never losing the earlier ones.

    #[test]
    fn recorded_hub_extends_only_appended_images() {
        let mut recorded = sample_hub();
        let mut incoming = sample_hub();
        incoming["images"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "fileName": "b.mp4", "partialPath": "", "inputSource": 0 }));

        assert!(extend_recorded_images(&mut recorded, &incoming));
        // Exactly the incoming hub: old element untouched, new one added,
        // every non-image field kept.
        assert_eq!(recorded, incoming);
        assert_eq!(recorded["hubName"], json!("demo"));
        assert_eq!(recorded["images"][0]["timesPlayed"], json!(1));
    }

    #[test]
    fn recorded_hub_rejects_non_append_changes() {
        let base = sample_hub();
        let mut recorded = base.clone();
        // An unchanged record needs no replacement either (empty tail).
        assert!(extend_recorded_images(&mut recorded, &base));
        assert_eq!(recorded, base);

        // In-place edit: same length, one element differs.
        let mut edited = sample_hub();
        edited["images"][0]["timesPlayed"] = json!(2);
        assert!(!extend_recorded_images(&mut recorded, &edited));
        assert_eq!(recorded, base);

        // Deletion: fewer images.
        let mut deleted = sample_hub();
        deleted["images"] = json!([]);
        assert!(!extend_recorded_images(&mut recorded, &deleted));
        assert_eq!(recorded, base);

        // Reordered: same length, prefix differs.
        let mut reordered = sample_hub();
        reordered["images"]
            .as_array_mut()
            .unwrap()
            .insert(0, json!({ "fileName": "z.mp4", "partialPath": "", "inputSource": 0 }));
        assert!(!extend_recorded_images(&mut recorded, &reordered));
        assert_eq!(recorded, base);

        // Appended images but another hub field changed too: the other
        // field must not be silently dropped from the record.
        let mut other = sample_hub();
        other["hubName"] = json!("other");
        other["images"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "fileName": "b.mp4", "partialPath": "", "inputSource": 0 }));
        assert!(!extend_recorded_images(&mut recorded, &other));
        assert_eq!(recorded, base);
    }

    #[test]
    fn record_hub_mutation_first_clones_then_appends() {
        let snap = snapshot_with(json!({}), false);
        record_hub_mutation(&snap, &sample_hub());

        let mut incoming = sample_hub();
        incoming["images"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "fileName": "b.mp4", "partialPath": "", "inputSource": 0 }));
        record_hub_mutation(&snap, &incoming);

        let guard = snap.lock().unwrap();
        assert_eq!(guard.hub_object, Some(incoming));
        assert!(guard.dirty);
    }
}
