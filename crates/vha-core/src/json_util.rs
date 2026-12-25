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
/// exists), then rename the temp file over the destination. This is
/// the desktop `json_store` dance verbatim (pretty bytes, suffix-joined
/// `.tmp`/`.bak`, temp cleanup on copy/rename failure); only the
/// localized error text is injected via `format_error(label, error)`,
/// keeping core i18n-free.
/// shortcut: still duplicated by desktop `json_store::save_json_store`, kept only for `extended_properties` (Task 20 moved series/smart_bins/playlists/bins to this dance); consolidate when extended_properties moves to core or the desktop store is deleted.
pub(crate) fn save_json_store_like<T: Serialize>(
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
}
