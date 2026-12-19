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
}
