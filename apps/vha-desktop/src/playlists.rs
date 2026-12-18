//! Cross-hub playlists: the serde model, the `playlists.json` store and
//! the pure list helpers. Storage lives beside `settings.json` in the
//! core config directory (see `playlists_path`), is written atomically
//! with a `.bak` of the previous file, and is never overwritten after a
//! failed load (the caller keeps saving blocked in that state).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One video/photo in a playlist. Everything needed to render and play
/// the row is captured at add time (`path`, `title`, `kind`, `hash`,
/// `hub_path`, `partial_path`, `file_name`): no foreign hub file is
/// re-read later. Item identity is the absolute `path`
/// (case-insensitive on Windows).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistItem {
    pub hub_path: String,
    pub partial_path: String,
    pub file_name: String,
    pub hash: String,
    pub path: String,
    pub title: String,
    pub kind: String,
    pub added_at: u64,
    /// Clip length in seconds, captured when the item is added.
    /// `None` for items saved before this field existed (old
    /// `playlists.json`) or with no known length.
    #[serde(default)]
    pub duration: Option<f64>,
}

/// One named playlist. `id` is a uuid-ish string, stable across renames.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub pinned: bool,
    pub items: Vec<PlaylistItem>,
}

/// The whole `playlists.json` document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistsFile {
    pub version: u32,
    pub playlists: Vec<Playlist>,
}

impl Default for PlaylistsFile {
    fn default() -> Self {
        Self {
            version: 1,
            playlists: Vec::new(),
        }
    }
}

/// `playlists.json` beside `settings.json` in the resolved settings
/// directory (portable mode included, since the caller passes the same
/// directory `VhaState` used).
pub fn playlists_path(settings_dir: &Path) -> PathBuf {
    settings_dir.join("playlists.json")
}

/// Append `suffix` to the full file name (`playlists.json` +
/// `.bak` -> `playlists.json.bak`), unlike `with_extension` which would
/// drop the existing extension.
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Case-insensitive path comparison (item identity; Windows paths are
/// case-insensitive).
fn same_path(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Read `playlists.json`: a missing file is the empty default, an
/// unreadable or malformed file is an error (the caller must block
/// saving so a malformed file is never overwritten).
pub fn load_playlists(path: &Path) -> Result<PlaylistsFile, String> {
    if !path.exists() {
        return Ok(PlaylistsFile::default());
    }
    let text = fs::read_to_string(path)
        .map_err(|error| format!("playlists.json を読み込めませんでした: {error}"))?;
    serde_json::from_str(&text)
        .map_err(|error| format!("playlists.json を読み込めませんでした: {error}"))
}

/// Save `playlists.json` atomically: serialize, write `<name>.tmp`, copy
/// the previous file to `<name>.bak` (when it exists), then rename the
/// temp file over the destination.
pub fn save_playlists(path: &Path, data: &PlaylistsFile) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(data)
        .map_err(|error| format!("playlists.json を保存できませんでした: {error}"))?;
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent)
        .map_err(|error| format!("playlists.json を保存できませんでした: {error}"))?;

    let temp = with_suffix(path, ".tmp");
    let backup = with_suffix(path, ".bak");
    fs::write(&temp, &bytes)
        .map_err(|error| format!("playlists.json を保存できませんでした: {error}"))?;
    if path.exists() {
        if let Err(error) = fs::copy(path, &backup) {
            let _ = fs::remove_file(&temp);
            return Err(format!("playlists.json を保存できませんでした: {error}"));
        }
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("playlists.json を保存できませんでした: {error}"));
    }
    Ok(())
}

/// Append `item` to the playlist `playlist_id` unless an item with the
/// same path (case-insensitive) is already there. Returns whether an
/// item was added; an unknown playlist id adds nothing.
pub fn add_item(file: &mut PlaylistsFile, playlist_id: &str, item: PlaylistItem) -> bool {
    let Some(playlist) = file
        .playlists
        .iter_mut()
        .find(|playlist| playlist.id == playlist_id)
    else {
        return false;
    };
    if contains_path(&playlist.items, &item.path) {
        return false;
    }
    playlist.items.push(item);
    true
}

/// Whether `items` already holds `path` (case-insensitive, the model's
/// item identity). The context menu's ✓ state and `add_item` share it.
pub fn contains_path(items: &[PlaylistItem], path: &str) -> bool {
    items.iter().any(|item| same_path(&item.path, path))
}

/// Fill each item's missing `duration` from the open hub's `images`
/// array, matching on the full media path (case-insensitive): the item's
/// captured absolute `path` against `inputDirs[inputSource].path` +
/// `partialPath` + `fileName` for each image. One pass builds the image
/// map, so n items cost n lookups instead of a scan of all images each.
/// Deleted images and durations that are missing, non-numeric,
/// non-finite or not positive are skipped, and an existing duration is
/// never overwritten. A hub without an `images` array fills nothing.
pub fn resolve_durations(items: &mut [PlaylistItem], hub: &Value) {
    let Some(images) = hub.get("images").and_then(Value::as_array) else {
        return;
    };
    let sources = hub.get("inputDirs");
    let mut durations: HashMap<String, f64> = HashMap::new();
    for image in images {
        if image.get("deleted").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(duration) = image
            .get("duration")
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite() && *value > 0.0)
        else {
            continue;
        };
        let source_index = match image.get("inputSource") {
            Some(Value::Number(number)) => number.to_string(),
            Some(Value::String(source)) => source.clone(),
            _ => continue,
        };
        let Some(base) = sources
            .and_then(|sources| sources.get(&source_index))
            .and_then(|source| source.get("path"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let full = vha_core::hub::video_path(
            Path::new(base),
            image.get("partialPath").and_then(Value::as_str).unwrap_or_default(),
            image.get("fileName").and_then(Value::as_str).unwrap_or_default(),
        );
        durations.insert(full.to_string_lossy().to_lowercase(), duration);
    }
    for item in items.iter_mut() {
        if item.duration.is_some() {
            continue;
        }
        if let Some(duration) = durations.get(&item.path.to_lowercase()) {
            item.duration = Some(*duration);
        }
    }
}

/// Copy `source` into `dest_dir` as `<hash>.jpg`: the playlist panel's
/// local thumbnail store. The destination directory is created on
/// demand, and an existing copy is kept (the same hash names the same
/// image). A missing source is an error even when a stale copy
/// already exists, so a caller can tell "nothing to copy" from
/// "already there". Returns the destination path.
pub fn copy_thumbnail(source: &Path, dest_dir: &Path, hash: &str) -> Result<PathBuf, String> {
    if !source.is_file() {
        return Err(format!("サムネイルが見つかりません: {}", source.display()));
    }
    let dest = dest_dir.join(format!("{hash}.jpg"));
    if dest.exists() {
        return Ok(dest);
    }
    fs::create_dir_all(dest_dir)
        .map_err(|error| format!("サムネイルを保存できませんでした: {error}"))?;
    fs::copy(source, &dest).map_err(|error| format!("サムネイルを保存できませんでした: {error}"))?;
    Ok(dest)
}

/// Remove the item at `path` (case-insensitive) from the playlist
/// `playlist_id`. Returns whether an item was removed; the media file
/// itself is never touched.
pub fn remove_item(file: &mut PlaylistsFile, playlist_id: &str, path: &str) -> bool {
    let Some(playlist) = file
        .playlists
        .iter_mut()
        .find(|playlist| playlist.id == playlist_id)
    else {
        return false;
    };
    let Some(index) = playlist
        .items
        .iter()
        .position(|item| same_path(&item.path, path))
    else {
        return false;
    };
    playlist.items.remove(index);
    true
}

/// Swap the item at `index` with its neighbour `delta` places away
/// (`-1` up, `1` down). Returns false when the index or the target is
/// out of range, so the ends clamp instead of wrapping.
pub fn move_item(file: &mut PlaylistsFile, playlist_id: &str, index: usize, delta: isize) -> bool {
    let Some(playlist) = file
        .playlists
        .iter_mut()
        .find(|playlist| playlist.id == playlist_id)
    else {
        return false;
    };
    if index >= playlist.items.len() {
        return false;
    }
    let target = index as isize + delta;
    if target < 0 || target as usize >= playlist.items.len() {
        return false;
    }
    playlist.items.swap(index, target as usize);
    true
}

/// Playlist indices in display order: pinned first, stable within each
/// group (the manual order holds).
pub fn sorted_indices(playlists: &[Playlist]) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..playlists.len()).collect();
    indices.sort_by_key(|&index| !playlists[index].pinned);
    indices
}

/// A trimmed, non-empty name that does not collide with `existing`:
/// blank input becomes "プレイリスト", duplicates get a " (2)" suffix
/// (then " (3)", ...).
pub fn unique_name(wanted: &str, existing: &[&str]) -> String {
    let trimmed = wanted.trim();
    let base = if trimmed.is_empty() {
        "プレイリスト"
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

/// Contents of a `.pls` playlist for `paths`, in order: the
/// `[playlist]` header, the entry count, one `FileN=` line per path
/// (1-based, the order preserved) and `Version=2`, joined with CRLF.
/// The caller writes the result as UTF-8; paths are embedded verbatim,
/// so non-ASCII (e.g. Japanese) file names survive the round trip.
pub fn pls_contents(paths: &[String]) -> String {
    let mut lines = vec![
        "[playlist]".to_string(),
        format!("NumberOfEntries={}", paths.len()),
    ];
    for (index, path) in paths.iter().enumerate() {
        lines.push(format!("File{}={}", index + 1, path));
    }
    lines.push("Version=2".to_string());
    lines.join("\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("opencode")
            .join(format!("vha-playlists-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn item_with_path(path: &str) -> PlaylistItem {
        PlaylistItem {
            hub_path: "h".into(),
            partial_path: "v".into(),
            file_name: "x.mp4".into(),
            hash: "k".into(),
            path: path.into(),
            title: path.into(),
            kind: "video".into(),
            added_at: 0,
            duration: None,
        }
    }

    /// A root-folder item (`partialPath` empty) with a chosen file
    /// name and duration, for the hub-duration resolution tests.
    fn item(file_name: &str, path: &str, duration: Option<f64>) -> PlaylistItem {
        PlaylistItem {
            partial_path: String::new(),
            file_name: file_name.into(),
            path: path.into(),
            duration,
            ..item_with_path(path)
        }
    }

    fn paths(file: &PlaylistsFile) -> Vec<&str> {
        file.playlists[0]
            .items
            .iter()
            .map(|item| item.path.as_str())
            .collect()
    }

    #[test]
    fn add_dedupes_by_path_case_insensitive() {
        let mut f = PlaylistsFile::default();
        let p = Playlist {
            id: "a".into(),
            name: "A".into(),
            pinned: false,
            items: vec![],
        };
        f.playlists.push(p);
        let item = |path: &str| PlaylistItem {
            hub_path: "h".into(),
            partial_path: "v".into(),
            file_name: "x.mp4".into(),
            hash: "k".into(),
            path: path.into(),
            title: "x".into(),
            kind: "video".into(),
            added_at: 0,
            duration: None,
        };
        assert!(add_item(&mut f, "a", item("C:\\v\\x.mp4")));
        assert!(!add_item(&mut f, "a", item("c:\\v\\X.MP4"))); // same file, different case
        assert_eq!(f.playlists[0].items.len(), 1);
    }

    #[test]
    fn add_to_unknown_playlist_is_rejected() {
        let mut f = PlaylistsFile::default();
        assert!(!add_item(&mut f, "missing", item_with_path("1")));
        assert!(f.playlists.is_empty());
    }

    #[test]
    fn move_item_clamps_at_the_ends() {
        let mut f = PlaylistsFile::default();
        f.playlists.push(Playlist {
            id: "a".into(),
            name: "A".into(),
            pinned: false,
            items: vec![],
        });
        for n in ["1", "2", "3"] {
            add_item(&mut f, "a", item_with_path(n));
        }
        assert!(!move_item(&mut f, "a", 0, -1));
        assert!(move_item(&mut f, "a", 2, -1));
        assert_eq!(paths(&f), vec!["1", "3", "2"]);
        assert!(!move_item(&mut f, "a", 2, 1));
    }

    #[test]
    fn remove_matches_the_path_case_insensitively() {
        let mut f = PlaylistsFile::default();
        f.playlists.push(Playlist {
            id: "a".into(),
            name: "A".into(),
            pinned: false,
            items: vec![],
        });
        for n in ["C:\\v\\one.mp4", "C:\\v\\two.mp4"] {
            add_item(&mut f, "a", item_with_path(n));
        }
        assert!(remove_item(&mut f, "a", "c:\\v\\ONE.MP4"));
        assert_eq!(paths(&f), vec!["C:\\v\\two.mp4"]);
        assert!(!remove_item(&mut f, "a", "C:\\v\\missing.mp4"));
        assert!(!remove_item(&mut f, "missing", "C:\\v\\two.mp4"));
    }

    #[test]
    fn sorted_indices_pins_first_stably() {
        let a = Playlist {
            id: "a".into(),
            name: "a".into(),
            pinned: false,
            items: vec![],
        };
        let b = Playlist {
            id: "b".into(),
            name: "b".into(),
            pinned: true,
            items: vec![],
        };
        let c = Playlist {
            id: "c".into(),
            name: "c".into(),
            pinned: false,
            items: vec![],
        };
        assert_eq!(
            sorted_indices(&[a.clone(), b.clone(), c.clone()]),
            vec![1, 0, 2]
        );
    }

    #[test]
    fn unique_name_trims_and_suffixes() {
        assert_eq!(unique_name("  ", &[]), "プレイリスト");
        assert_eq!(unique_name(" A ", &["A"]), "A (2)");
        assert_eq!(unique_name("A", &["A", "A (2)"]), "A (3)");
    }

    #[test]
    fn load_missing_is_default_and_malformed_is_err() {
        let dir = temp_dir("load");
        let path = dir.join("playlists.json");
        let _ = std::fs::remove_file(&path);
        assert_eq!(load_playlists(&path).unwrap().playlists.len(), 0);
        std::fs::write(&path, "{not json").unwrap();
        assert!(load_playlists(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_keeps_a_backup_and_roundtrips() {
        let dir = temp_dir("save");
        let path = dir.join("playlists.json");
        let mut f = PlaylistsFile::default();
        f.playlists.push(Playlist {
            id: "a".into(),
            name: "A".into(),
            pinned: true,
            items: vec![],
        });
        save_playlists(&path, &f).unwrap();
        save_playlists(&path, &f).unwrap();
        assert!(path.with_extension("json.bak").exists());
        assert_eq!(load_playlists(&path).unwrap().playlists[0].name, "A");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn serde_uses_the_spec_camel_case_field_names() {
        let file = PlaylistsFile {
            version: 1,
            playlists: vec![Playlist {
                id: "a".into(),
                name: "A".into(),
                pinned: true,
                items: vec![item_with_path("p")],
            }],
        };
        let value: Value = serde_json::to_value(&file).unwrap();
        assert_eq!(value["version"], 1);
        let item = &value["playlists"][0]["items"][0];
        for key in [
            "hubPath",
            "partialPath",
            "fileName",
            "hash",
            "path",
            "title",
            "kind",
            "addedAt",
            "duration",
        ] {
            assert!(item.get(key).is_some(), "missing {key}");
        }
        assert_eq!(value["playlists"][0]["pinned"], true);
        let back: PlaylistsFile = serde_json::from_value(value).unwrap();
        assert_eq!(back, file);
    }

    #[test]
    fn old_json_without_duration_still_loads() {
        let value = json!({
            "version": 1,
            "playlists": [{
                "id": "a",
                "name": "A",
                "pinned": false,
                "items": [{
                    "hubPath": "h",
                    "partialPath": "v",
                    "fileName": "x.mp4",
                    "hash": "k",
                    "path": "C:\\v\\x.mp4",
                    "title": "x",
                    "kind": "video",
                    "addedAt": 0
                }]
            }]
        });
        let file: PlaylistsFile = serde_json::from_value(value).unwrap();
        assert_eq!(file.playlists[0].items[0].duration, None);
    }

    #[test]
    fn duration_null_is_none_and_a_wrong_type_is_an_error() {
        let mut value = serde_json::to_value(item_with_path("p")).unwrap();
        value["duration"] = Value::Null;
        let item: PlaylistItem = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(item.duration, None);
        value["duration"] = json!("long");
        assert!(serde_json::from_value::<PlaylistItem>(value).is_err());
    }

    #[test]
    fn resolve_fills_missing_durations_from_the_hub() {
        let mut items = vec![
            item("a.mp4", "C:\\media\\a.mp4", None),
            item("b.mp4", "C:\\media\\b.mp4", None),
            item("c.mp4", "C:\\media\\c.mp4", Some(9.0)),
        ];
        let hub = json!({
            "inputDirs": { "0": { "path": "C:\\media" } },
            "images": [
                {"fileName": "a.mp4", "partialPath": "", "inputSource": 0, "duration": 4.0},
                {"fileName": "b.mp4", "partialPath": "", "inputSource": 0, "deleted": true, "duration": 7.0},
            ]
        });
        resolve_durations(&mut items, &hub);
        assert_eq!(items[0].duration, Some(4.0));
        assert_eq!(items[1].duration, None); // deleted or unmatched: not filled
        assert_eq!(items[2].duration, Some(9.0)); // an existing value is kept
    }

    #[test]
    fn resolve_matches_the_full_path_case_insensitively_and_per_source() {
        let mut items = vec![
            item("same.mp4", "c:\\MEDIA\\sub\\same.mp4", None),
            item("same.mp4", "D:\\other\\same.mp4", None),
        ];
        let hub = json!({
            "inputDirs": {
                "0": { "path": "C:\\media" },
                "1": { "path": "D:\\other" }
            },
            "images": [
                {"fileName": "same.mp4", "partialPath": "sub", "inputSource": 0, "duration": 3.0},
                {"fileName": "same.mp4", "partialPath": "", "inputSource": 1, "duration": 8.0},
                {"fileName": "same.mp4", "partialPath": "", "inputSource": 0, "duration": 0}
            ]
        });
        resolve_durations(&mut items, &hub);
        // The same file name in two sources resolves to each source's path.
        assert_eq!(items[0].duration, Some(3.0));
        assert_eq!(items[1].duration, Some(8.0));
    }

    #[test]
    fn resolve_ignores_non_positive_and_mismatched_durations() {
        let mut items = vec![
            item("a.mp4", "C:\\media\\a.mp4", None),
            item("d.mp4", "C:\\media\\other\\d.mp4", None),
        ];
        let hub = json!({
            "inputDirs": { "0": { "path": "C:\\media" } },
            "images": [
                {"fileName": "a.mp4", "partialPath": "", "inputSource": 0, "duration": 0},
                {"fileName": "d.mp4", "partialPath": "elsewhere", "inputSource": 0, "duration": 5.0},
            ]
        });
        resolve_durations(&mut items, &hub);
        assert_eq!(items[0].duration, None); // zero is no length
        assert_eq!(items[1].duration, None); // the full path must match
        resolve_durations(&mut items, &json!({}));
        assert_eq!(items[0].duration, None); // a hub without images fills nothing
    }

    #[test]
    fn contains_path_matches_case_insensitively() {
        let items = vec![item_with_path("C:\\v\\One.mp4")];
        assert!(contains_path(&items, "c:\\v\\one.MP4"));
        assert!(!contains_path(&items, "C:\\v\\two.mp4"));
        assert!(!contains_path(&[], "C:\\v\\one.mp4"));
    }

    #[test]
    fn copy_thumbnail_writes_under_the_dest_dir() {
        let dir = std::env::temp_dir().join("vha-playlist-thumb");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("s.jpg");
        std::fs::write(&src, b"x").unwrap();
        let dest = dir.join("out");
        let p = copy_thumbnail(&src, &dest, "abc").unwrap();
        assert_eq!(p, dest.join("abc.jpg"));
        assert!(p.exists());
        assert!(copy_thumbnail(&dir.join("missing.jpg"), &dest, "abc").is_err());
    }

    #[test]
    fn playlists_path_sits_beside_settings() {
        let dir = PathBuf::from("C:\\config");
        assert_eq!(playlists_path(&dir), dir.join("playlists.json"));
    }

    #[test]
    fn pls_contents_keeps_japanese_paths_in_order() {
        let s = pls_contents(&["C:\\動画\\あ.mp4".to_string(), "D:\\b.mp4".to_string()]);
        assert!(s.starts_with("[playlist]"));
        assert!(s.contains("NumberOfEntries=2"));
        assert!(s.contains("File1=C:\\動画\\あ.mp4"));
        assert!(s.contains("File2=D:\\b.mp4"));
        assert!(s.contains("Version=2"));
    }

    #[test]
    fn pls_contents_is_crlf_in_header_file_version_order() {
        let s = pls_contents(&["a".to_string()]);
        assert_eq!(s, "[playlist]\r\nNumberOfEntries=1\r\nFile1=a\r\nVersion=2");
        assert_eq!(
            pls_contents(&[]),
            "[playlist]\r\nNumberOfEntries=0\r\nVersion=2"
        );
    }
}
