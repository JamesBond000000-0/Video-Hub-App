//! Shared atomic JSON store for the desktop config files
//! (`bins.json`, `smart_bins.json`, `playlists.json`): pretty JSON, a
//! `.bak` of the previous file and a `.tmp` sibling renamed over the
//! destination, with the store's name in every error message.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::i18n::t_args;

fn save_error(label: &str, error: impl std::fmt::Display) -> String {
    t_args(
        "jsonStore.saveFailed",
        &[("label", label), ("error", &error.to_string())],
    )
}

/// Append `suffix` to the full file name (`bins.json` + `.bak` ->
/// `bins.json.bak`), unlike `with_extension` which would drop the
/// existing extension.
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Save `data` as pretty JSON at `path` atomically. `label` names the
/// store in error messages (for example `"bins.json"`).
pub(crate) fn save_json_store<T: Serialize>(
    path: &Path,
    data: &T,
    label: &str,
) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(data)
        .map_err(|error| save_error(label, error))?;
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent)
        .map_err(|error| save_error(label, error))?;

    let temp = with_suffix(path, ".tmp");
    let backup = with_suffix(path, ".bak");
    fs::write(&temp, &bytes).map_err(|error| save_error(label, error))?;
    if path.exists() {
        if let Err(error) = fs::copy(path, &backup) {
            let _ = fs::remove_file(&temp);
            return Err(save_error(label, error));
        }
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(save_error(label, error));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn save_roundtrips_keeps_a_backup_and_leaves_no_temp_file() {
        let dir = std::env::temp_dir().join(format!("vha-json-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("store.json");
        let first = json!({"version": 1, "value": "最初"});
        save_json_store(&path, &first, "store.json").unwrap();
        assert!(!dir.join("store.json.tmp").exists());
        assert!(!dir.join("store.json.bak").exists());
        let second = json!({"version": 2, "value": "二回目"});
        save_json_store(&path, &second, "store.json").unwrap();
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
        save_json_store(&path, &first, "store.json").unwrap();
        // A directory at the .bak path makes the backup copy fail.
        fs::create_dir_all(dir.join("store.json.bak")).unwrap();

        let second = json!({"version": 2, "value": "二回目"});
        let error = save_json_store(&path, &second, "store.json").unwrap_err();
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
        let error = save_json_store(&path, &data, "store.json").unwrap_err();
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
        let error = save_json_store(&path, &data, "store.json").unwrap_err();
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
        save_json_store(&path, &first, "store.json").unwrap();

        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&path, perms).unwrap();

        let second = json!({"version": 2, "value": "二回目"});
        let error = save_json_store(&path, &second, "store.json").unwrap_err();
        assert!(error.contains("store.json"), "unexpected error: {error}");
        assert!(!dir.join("store.json.tmp").exists());
        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&text).unwrap(), first);
        let backup = fs::read_to_string(dir.join("store.json.bak")).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&backup).unwrap(), first);

        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(false);
        let _ = fs::set_permissions(&path, perms);
        let _ = fs::remove_dir_all(&dir);
    }
}
