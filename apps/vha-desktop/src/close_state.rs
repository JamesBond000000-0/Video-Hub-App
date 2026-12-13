//! Close-state snapshot shared with the close-veto handler: the
//! production form of the Task 1 prototype that used to live in
//! `main.rs`. The veto handler (registered in `app.rs`) only ever
//! touches this snapshot, never Dioxus Signals, so every UI mutation
//! site must mirror its change here through the helpers below.
//!
//! Save seam for Task 7: there is exactly one save function per
//! artifact — `save_settings_edit` (settings.json via core
//! `settings::save`) and `save_hub_object` (.vha2 via core
//! `hub::save`). Task 7 replaces the prototype `save_marker` veto
//! save with core `handlers::close_with_save`, driven from this same
//! snapshot; it must not invent a second save path.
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
    /// Prototype veto save directory (Task 1 gate); Task 7 removes
    /// this with `save_marker`.
    pub(crate) save_dir: PathBuf,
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
}

impl CloseSnapshot {
    pub(crate) fn new(settings: Value, settings_load_failed: bool) -> Self {
        Self {
            dirty: false,
            save_dir: good_save_dir(),
            last_error: None,
            hub_object: None,
            hub_path: None,
            settings,
            settings_load_failed,
        }
    }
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
        let _ = std::fs::write(&blocker, b"fork-gate-blocker\n");
    }
}

/// Minimal prototype save (Task 7 replaces this with the core save path):
/// create the directory and write the marker the gate trials check for.
pub(crate) fn save_marker(dir: &Path) -> Result<(), String> {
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
pub(crate) fn record_hub_opened(
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    hub_object: Option<Value>,
    hub_path: &str,
) {
    if let Ok(mut snap) = lock_snapshot(snapshot) {
        snap.hub_object = hub_object;
        if !hub_path.is_empty() {
            snap.hub_path = Some(PathBuf::from(hub_path));
        }
    }
}

/// Record an in-memory hub mutation (scan accumulation) in the
/// snapshot without saving: the close save (Task 7) must see the
/// accumulated object, not the stale open-time one.
pub(crate) fn record_hub_mutation(
    snapshot: &Arc<Mutex<CloseSnapshot>>,
    hub_object: &Value,
) {
    if let Ok(mut snap) = lock_snapshot(snapshot) {
        snap.hub_object = Some(hub_object.clone());
        snap.dirty = true;
    }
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
}
