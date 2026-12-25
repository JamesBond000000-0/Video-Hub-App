//! Shared JSON object field accessors.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Map, Value};

pub(crate) fn string_field(object: &Map<String, Value>, key: &str) -> String {
    object
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

pub(crate) fn number_field(object: &Map<String, Value>, key: &str) -> f64 {
    object.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// A trimmed, non-empty name that does not collide with `existing`:
/// blank input becomes `default_name`, duplicates get a " (2)"
/// suffix (then " (3)", ...).
/// Single implementation (Task 20): the desktop duplicate in
/// `helpers::unique_name_with_default` was deleted once series and
/// smart_bins moved here; desktop wrappers delegate to this.
pub(crate) fn unique_name_with_default(
    wanted: &str,
    default_name: &str,
    existing: &[&str],
) -> String {
    let trimmed = wanted.trim();
    let base = if trimmed.is_empty() {
        default_name
    } else {
        trimmed
    };
    if !existing.contains(&base) {
        return base.to_string();
    }
    let mut number = 2;
    loop {
        let candidate = format!("{base} ({number})");
        if !existing.contains(&candidate.as_str()) {
            return candidate;
        }
        number += 1;
    }
}

/// Append `suffix` to the full file name (`bins.json` + `.bak` ->
/// `bins.json.bak`), unlike `with_extension`.
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Save `data` as pretty JSON at `path` atomically: write
/// `<path>.tmp`, copy the previous file to `<path>.bak` (when it
/// exists), then rename the temp file over the destination (temp
/// cleanup on copy/rename failure). Only the localized error text is
/// injected via `format_error(label, error)`, keeping core i18n-free.
pub fn save_json_store_like<T: Serialize>(
    path: &Path,
    data: &T,
    label: &str,
    format_error: impl Fn(&str, &str) -> String,
) -> Result<(), String> {
    let bytes =
        serde_json::to_vec_pretty(data).map_err(|error| format_error(label, &error.to_string()))?;
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent).map_err(|error| format_error(label, &error.to_string()))?;

    let temp = with_suffix(path, ".tmp");
    let backup = with_suffix(path, ".bak");
    fs::write(&temp, &bytes).map_err(|error| format_error(label, &error.to_string()))?;
    if path.exists() {
        if let Err(error) = fs::copy(path, &backup) {
            let _ = fs::remove_file(&temp);
            return Err(format_error(label, &error.to_string()));
        }
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format_error(label, &error.to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn string_field_returns_value_or_empty() {
        let object = json!({ "a": "hello", "b": 1 }).as_object().unwrap().clone();
        assert_eq!(string_field(&object, "a"), "hello");
        assert_eq!(string_field(&object, "b"), "");
        assert_eq!(string_field(&object, "missing"), "");
    }

    #[test]
    fn number_field_returns_value_or_zero() {
        let object = json!({ "a": 2.5, "b": "x" }).as_object().unwrap().clone();
        assert_eq!(number_field(&object, "a"), 2.5);
        assert_eq!(number_field(&object, "b"), 0.0);
        assert_eq!(number_field(&object, "missing"), 0.0);
    }

    fn save_store<T: Serialize>(path: &Path, data: &T) -> Result<(), String> {
        save_json_store_like(path, data, "store.json", |label, error| {
            format!("{label}: {error}")
        })
    }

    #[test]
    fn save_roundtrips_keeps_a_backup_and_leaves_no_temp_file() {
        let dir = std::env::temp_dir().join(format!("vha-json-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("store.json");
        let first = json!({"version": 1, "value": "最初"});
        save_store(&path, &first).unwrap();
        assert!(!dir.join("store.json.tmp").exists());
        assert!(!dir.join("store.json.bak").exists());
        let second = json!({"version": 2, "value": "二回目"});
        save_store(&path, &second).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&text).unwrap(), second);
        let backup = fs::read_to_string(dir.join("store.json.bak")).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&backup).unwrap(), first);
        assert!(!dir.join("store.json.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_fails_and_cleans_temp_when_backup_target_is_blocked() {
        let dir = std::env::temp_dir().join(format!(
            "vha-json-store-{}-backup-blocked",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("store.json");
        let first = json!({"version": 1, "value": "最初"});
        save_store(&path, &first).unwrap();
        // A directory at the .bak path makes the backup copy fail.
        fs::create_dir_all(dir.join("store.json.bak")).unwrap();

        let second = json!({"version": 2, "value": "二回目"});
        let error = save_store(&path, &second).unwrap_err();
        assert!(error.contains("store.json"), "unexpected error: {error}");
        assert!(!dir.join("store.json.tmp").exists());
        assert!(dir.join("store.json.bak").is_dir());
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&text).unwrap(), first);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_with_directory_destination_fails_without_temp_or_partial_write() {
        let dir =
            std::env::temp_dir().join(format!("vha-json-store-{}-dest-dir", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("store.json");
        fs::create_dir_all(&path).unwrap();

        let data = json!({"version": 1, "value": "最初"});
        let error = save_store(&path, &data).unwrap_err();
        assert!(error.contains("store.json"), "unexpected error: {error}");
        assert!(!dir.join("store.json.tmp").exists());
        assert!(path.is_dir());
        assert!(fs::read_dir(&path).unwrap().next().is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_fails_without_creating_destination_when_temp_target_is_blocked() {
        let dir = std::env::temp_dir().join(format!(
            "vha-json-store-{}-temp-blocked",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("store.json");
        // A directory at the .tmp path makes the temp write fail.
        fs::create_dir_all(dir.join("store.json.tmp")).unwrap();

        let data = json!({"version": 1, "value": "最初"});
        let error = save_store(&path, &data).unwrap_err();
        assert!(error.contains("store.json"), "unexpected error: {error}");
        assert!(!path.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    // Renaming over a read-only destination fails on Windows but succeeds
    // on Unix, so the rename-failure branch is pinned on Windows only.
    #[cfg(windows)]
    #[test]
    fn save_over_readonly_destination_fails_and_cleans_temp() {
        let dir = std::env::temp_dir().join(format!(
            "vha-json-store-{}-readonly-dest",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("store.json");
        let first = json!({"version": 1, "value": "最初"});
        save_store(&path, &first).unwrap();

        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&path, perms).unwrap();

        let second = json!({"version": 2, "value": "二回目"});
        let error = save_store(&path, &second).unwrap_err();
        // Reset permissions before asserting so a failed assert cannot
        // leak a read-only file that blocks later cleanup.
        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(false);
        let _ = fs::set_permissions(&path, perms);

        assert!(error.contains("store.json"), "unexpected error: {error}");
        assert!(!dir.join("store.json.tmp").exists());
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&text).unwrap(), first);
        let backup = fs::read_to_string(dir.join("store.json.bak")).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&backup).unwrap(), first);

        let _ = fs::remove_dir_all(&dir);
    }
}
