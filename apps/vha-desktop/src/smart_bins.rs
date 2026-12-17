//! Smart bins: saved filter snapshots as the serde model, the
//! `smart_bins.json` store and the pure naming helpers. Storage lives
//! beside `settings.json` in the core config directory (see
//! `smart_bins_path`), is written atomically with a `.bak` of the
//! previous file, and is never overwritten after a failed load (the
//! caller keeps saving blocked in that state).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// One numeric range filter: its two slider bounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RangeSnapshot {
    pub left: f64,
    pub right: f64,
}

/// On/off switches of the six range filters. All off by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RangeEnabled {
    pub duration: bool,
    pub size: bool,
    pub times_played: bool,
    pub year: bool,
    pub resolution: bool,
    pub star: bool,
}

/// Every filter the browse grid can apply, captured as plain values so a
/// smart bin can restore the whole filter state. Missing JSON fields fall
/// back to the defaults (empty text, no tags, ranges at 0, all range
/// toggles off).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FilterSnapshot {
    pub search: String,
    pub magic: String,
    pub regex: String,
    pub fuzzy: String,
    pub starts_with: String,
    pub tag_union: Vec<String>,
    pub tag_intersection: Vec<String>,
    pub tag_exclusion: Vec<String>,
    pub folder_union: Vec<String>,
    pub folder_intersection: Vec<String>,
    pub folder_exclusion: Vec<String>,
    pub file_union: Vec<String>,
    pub file_intersection: Vec<String>,
    pub file_exclusion: Vec<String>,
    pub notes_tokens: Vec<String>,
    #[serde(default)]
    pub transcript_tokens: Vec<String>,
    pub duration_range: RangeSnapshot,
    pub size_range: RangeSnapshot,
    pub times_played_range: RangeSnapshot,
    pub year_range: RangeSnapshot,
    pub resolution_range: RangeSnapshot,
    pub star_range: RangeSnapshot,
    pub person: String,
    /// The persisted sort setting string (`appState.currentSort`).
    pub sort_mode: String,
    /// `""` (off), `"length"`, `"size"` or `"hash"`.
    pub duplicate_mode: String,
    pub range_enabled: RangeEnabled,
    pub show_only_favorites: bool,
    pub show_only_playlist: bool,
}

/// One named smart bin. `id` is a uuid-ish string, stable across
/// renames.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartBin {
    pub id: String,
    pub name: String,
    pub pinned: bool,
    pub filter: FilterSnapshot,
}

/// The whole `smart_bins.json` document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartBinsFile {
    pub version: u32,
    pub bins: Vec<SmartBin>,
}

impl Default for SmartBinsFile {
    fn default() -> Self {
        Self {
            version: 1,
            bins: Vec::new(),
        }
    }
}

/// `smart_bins.json` beside `settings.json` in the resolved settings
/// directory (portable mode included, since the caller passes the same
/// directory `VhaState` used).
pub fn smart_bins_path(settings_dir: &Path) -> PathBuf {
    settings_dir.join("smart_bins.json")
}

/// Append `suffix` to the full file name (`smart_bins.json` + `.bak` ->
/// `smart_bins.json.bak`), unlike `with_extension` which would drop the
/// existing extension.
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Read `smart_bins.json`: a missing file is the empty default, an
/// unreadable or malformed file is an error (the caller must block
/// saving so a malformed file is never overwritten).
pub fn load_smart_bins(path: &Path) -> Result<SmartBinsFile, String> {
    if !path.exists() {
        return Ok(SmartBinsFile::default());
    }
    let text = fs::read_to_string(path)
        .map_err(|error| format!("smart_bins.json を読み込めませんでした: {error}"))?;
    serde_json::from_str(&text)
        .map_err(|error| format!("smart_bins.json を読み込めませんでした: {error}"))
}

/// Save `smart_bins.json` atomically: serialize, write `<name>.tmp`,
/// copy the previous file to `<name>.bak` (when it exists), then rename
/// the temp file over the destination.
pub fn save_smart_bins(path: &Path, data: &SmartBinsFile) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(data)
        .map_err(|error| format!("smart_bins.json を保存できませんでした: {error}"))?;
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent)
        .map_err(|error| format!("smart_bins.json を保存できませんでした: {error}"))?;

    let temp = with_suffix(path, ".tmp");
    let backup = with_suffix(path, ".bak");
    fs::write(&temp, &bytes)
        .map_err(|error| format!("smart_bins.json を保存できませんでした: {error}"))?;
    if path.exists() {
        if let Err(error) = fs::copy(path, &backup) {
            let _ = fs::remove_file(&temp);
            return Err(format!("smart_bins.json を保存できませんでした: {error}"));
        }
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("smart_bins.json を保存できませんでした: {error}"));
    }
    Ok(())
}

/// A trimmed, non-empty name that does not collide with `existing`:
/// blank input becomes "スマートBin", duplicates get a " (2)" suffix
/// (then " (3)", ...).
pub fn unique_name(wanted: &str, existing: &[&str]) -> String {
    let trimmed = wanted.trim();
    let base = if trimmed.is_empty() {
        "スマートBin"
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

/// `stamp`-based id with a numeric suffix on a collision with an
/// existing id (same-nanosecond creates).
fn fresh_id(stamp: u128, existing: &[SmartBin]) -> String {
    let mut candidate = format!("sb-{stamp}");
    let mut suffix = 2;
    while existing.iter().any(|bin| bin.id == candidate) {
        candidate = format!("sb-{stamp}-{suffix}");
        suffix += 1;
    }
    candidate
}

/// Fresh smart bin id: time-based with a numeric suffix on a collision
/// with an existing id.
pub fn new_bin_id(existing: &[SmartBin]) -> String {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    fresh_id(stamp, existing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("opencode")
            .join(format!("vha-smart-bins-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn bin(id: &str, name: &str) -> SmartBin {
        SmartBin {
            id: id.into(),
            name: name.into(),
            pinned: false,
            filter: FilterSnapshot::default(),
        }
    }

    #[test]
    fn save_keeps_a_backup_and_roundtrips_japanese_search_and_tags() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("smart_bins.json");
        let mut filter = FilterSnapshot::default();
        filter.search = "桜の動画".into();
        filter.tag_union = vec!["旅行".into(), "家族".into()];
        filter.tag_intersection = vec!["日本".into()];
        filter.tag_exclusion = vec!["広告".into()];
        filter.notes_tokens = vec!["メモ".into()];
        filter.transcript_tokens = vec!["会議".into(), "hello".into()];
        filter.duration_range = RangeSnapshot {
            left: 1.5,
            right: 90.0,
        };
        filter.range_enabled.duration = true;
        let file = SmartBinsFile {
            version: 1,
            bins: vec![SmartBin {
                id: "sb-1".into(),
                name: "お気に入り".into(),
                pinned: true,
                filter,
            }],
        };
        save_smart_bins(&path, &file).unwrap();
        save_smart_bins(&path, &file).unwrap();
        assert!(path.with_extension("json.bak").exists());
        let loaded = load_smart_bins(&path).unwrap();
        assert_eq!(loaded, file);
        assert_eq!(loaded.bins[0].filter.search, "桜の動画");
        assert_eq!(loaded.bins[0].filter.tag_union, vec!["旅行", "家族"]);
        assert_eq!(loaded.bins[0].filter.transcript_tokens, vec!["会議", "hello"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_missing_is_default_and_malformed_is_err() {
        let dir = temp_dir("load");
        let path = dir.join("smart_bins.json");
        let _ = std::fs::remove_file(&path);
        let loaded = load_smart_bins(&path).unwrap();
        assert_eq!(loaded.version, 1);
        assert!(loaded.bins.is_empty());
        std::fs::write(&path, "{not json").unwrap();
        assert!(load_smart_bins(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unique_name_trims_and_suffixes() {
        assert_eq!(unique_name("  ", &[]), "スマートBin");
        assert_eq!(unique_name(" A ", &["A"]), "A (2)");
        assert_eq!(unique_name("A", &["A", "A (2)"]), "A (3)");
        assert_eq!(
            unique_name("スマートBin", &["スマートBin"]),
            "スマートBin (2)"
        );
    }

    #[test]
    fn serde_uses_the_spec_camel_case_field_names() {
        let file = SmartBinsFile {
            version: 1,
            bins: vec![SmartBin {
                id: "sb-1".into(),
                name: "A".into(),
                pinned: true,
                filter: FilterSnapshot::default(),
            }],
        };
        let value: Value = serde_json::to_value(&file).unwrap();
        assert_eq!(value["version"], 1);
        let bin = &value["bins"][0];
        assert_eq!(bin["id"], "sb-1");
        assert_eq!(bin["pinned"], true);
        let filter = &bin["filter"];
        for key in [
            "search",
            "magic",
            "regex",
            "fuzzy",
            "startsWith",
            "tagUnion",
            "tagIntersection",
            "tagExclusion",
            "folderUnion",
            "folderIntersection",
            "folderExclusion",
            "fileUnion",
            "fileIntersection",
            "fileExclusion",
            "notesTokens",
            "transcriptTokens",
            "durationRange",
            "sizeRange",
            "timesPlayedRange",
            "yearRange",
            "resolutionRange",
            "starRange",
            "person",
            "sortMode",
            "duplicateMode",
            "rangeEnabled",
            "showOnlyFavorites",
            "showOnlyPlaylist",
        ] {
            assert!(filter.get(key).is_some(), "missing {key}");
        }
        for key in ["duration", "size", "timesPlayed", "year", "resolution", "star"] {
            assert!(
                filter["rangeEnabled"].get(key).is_some(),
                "missing rangeEnabled.{key}"
            );
        }
        let back: SmartBinsFile = serde_json::from_value(value).unwrap();
        assert_eq!(back, file);
    }

    #[test]
    fn filter_snapshot_defaults_missing_fields() {
        let filter: FilterSnapshot = serde_json::from_value(json!({"search": "x"})).unwrap();
        assert_eq!(filter.search, "x");
        assert_eq!(
            filter,
            FilterSnapshot {
                search: "x".into(),
                ..FilterSnapshot::default()
            }
        );
        let empty: FilterSnapshot = serde_json::from_value(json!({})).unwrap();
        assert_eq!(empty, FilterSnapshot::default());
        assert_eq!(
            empty.duration_range,
            RangeSnapshot {
                left: 0.0,
                right: 0.0
            }
        );
    }

    #[test]
    fn transcript_tokens_read_old_json_and_roundtrip() {
        // A smart_bins.json saved before the transcript filter existed
        // reads with an empty token set.
        let old: FilterSnapshot = serde_json::from_value(json!({
            "search": "x",
            "tagUnion": ["a"]
        }))
        .unwrap();
        assert!(old.transcript_tokens.is_empty());
        // The tokens survive serialization verbatim, which is what the
        // apply handler restores into the transcript filter Signal.
        let filter = FilterSnapshot {
            transcript_tokens: vec!["hello".into(), "世界".into()],
            ..FilterSnapshot::default()
        };
        let value = serde_json::to_value(&filter).unwrap();
        assert_eq!(value["transcriptTokens"], json!(["hello", "世界"]));
        let back: FilterSnapshot = serde_json::from_value(value).unwrap();
        assert_eq!(back, filter);
        assert_eq!(back.transcript_tokens, vec!["hello", "世界"]);
    }

    #[test]
    fn new_bin_id_is_prefixed_and_avoids_collisions() {
        let existing = vec![bin("sb-1", "A")];
        let generated = new_bin_id(&existing);
        assert!(generated.starts_with("sb-"));
        assert!(!existing.iter().any(|bin| bin.id == generated));
        assert_eq!(fresh_id(7, &existing), "sb-7");
        assert_eq!(fresh_id(7, &[bin("sb-7", "A")]), "sb-7-2");
        assert_eq!(fresh_id(7, &[bin("sb-7", "A"), bin("sb-7-2", "B")]), "sb-7-3");
    }

    #[test]
    fn smart_bins_path_sits_beside_settings() {
        let dir = PathBuf::from("C:\\config");
        assert_eq!(smart_bins_path(&dir), dir.join("smart_bins.json"));
    }
}
