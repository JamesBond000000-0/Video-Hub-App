//! Hierarchical bins: the serde model, the `bins.json` store and the
//! pure tree helpers. Storage lives beside `settings.json` in the core
//! config directory (see `bins_path`), is written atomically with a
//! `.bak` of the previous file, and is never overwritten after a failed
//! load (the caller keeps saving blocked in that state).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::playlists::PlaylistItem;

/// One named bin of a tree. `parent_id` points at another bin's `id`
/// (`None` for a root), and `items` are media snapshots captured when
/// they were added, the same shape a playlist row stores.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bin {
    pub id: String,
    pub name: String,
    /// Missing in old JSON is a root.
    #[serde(default)]
    pub parent_id: Option<String>,
    pub items: Vec<PlaylistItem>,
}

/// The whole `bins.json` document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BinsFile {
    pub version: u32,
    pub bins: Vec<Bin>,
}

impl Default for BinsFile {
    fn default() -> Self {
        Self {
            version: 1,
            bins: Vec::new(),
        }
    }
}

/// `bins.json` beside `settings.json` in the resolved settings
/// directory (portable mode included, since the caller passes the same
/// directory `VhaState` used).
pub fn bins_path(settings_dir: &Path) -> PathBuf {
    settings_dir.join("bins.json")
}

/// Append `suffix` to the full file name (`bins.json` + `.bak` ->
/// `bins.json.bak`), unlike `with_extension` which would drop the
/// existing extension.
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Read `bins.json`: a missing file is the empty default, an
/// unreadable or malformed file is an error (the caller must block
/// saving so a malformed file is never overwritten).
pub fn load_bins(path: &Path) -> Result<BinsFile, String> {
    if !path.exists() {
        return Ok(BinsFile::default());
    }
    let text = fs::read_to_string(path)
        .map_err(|error| format!("bins.json を読み込めませんでした: {error}"))?;
    serde_json::from_str(&text)
        .map_err(|error| format!("bins.json を読み込めませんでした: {error}"))
}

/// Save `bins.json` atomically: serialize, write `<name>.tmp`, copy the
/// previous file to `<name>.bak` (when it exists), then rename the temp
/// file over the destination.
pub fn save_bins(path: &Path, data: &BinsFile) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(data)
        .map_err(|error| format!("bins.json を保存できませんでした: {error}"))?;
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    fs::create_dir_all(parent)
        .map_err(|error| format!("bins.json を保存できませんでした: {error}"))?;

    let temp = with_suffix(path, ".tmp");
    let backup = with_suffix(path, ".bak");
    fs::write(&temp, &bytes)
        .map_err(|error| format!("bins.json を保存できませんでした: {error}"))?;
    if path.exists() {
        if let Err(error) = fs::copy(path, &backup) {
            let _ = fs::remove_file(&temp);
            return Err(format!("bins.json を保存できませんでした: {error}"));
        }
    }
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("bins.json を保存できませんでした: {error}"));
    }
    Ok(())
}

/// Indices of the bins whose parent is `parent`, in saved order. A
/// `None` parent selects the roots.
pub fn children(bins: &[Bin], parent: Option<&str>) -> Vec<usize> {
    bins.iter()
        .enumerate()
        .filter(|(_, bin)| bin.parent_id.as_deref() == parent)
        .map(|(index, _)| index)
        .collect()
}

/// Append `index` and its descendants to `out`, each with its depth.
/// `visited` makes the walk terminate on cyclic parent data and keeps
/// every bin from being listed twice.
fn walk_subtree(
    bins: &[Bin],
    index: usize,
    depth: usize,
    visited: &mut [bool],
    out: &mut Vec<(usize, usize)>,
) {
    if visited[index] {
        return;
    }
    visited[index] = true;
    out.push((index, depth));
    for child in children(bins, Some(bins[index].id.as_str())) {
        walk_subtree(bins, child, depth + 1, visited, out);
    }
}

/// Bin indices in tree display order with their depth: every root in
/// saved order followed recursively by its children. A bin whose
/// `parent_id` names no existing bin is treated as a root, and bins that
/// only sit in a parent cycle are listed once as roots of their own
/// group after the real roots, so cyclic data still terminates.
pub fn depth_first(bins: &[Bin]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut visited = vec![false; bins.len()];
    let known: Vec<&str> = bins.iter().map(|bin| bin.id.as_str()).collect();
    for (index, bin) in bins.iter().enumerate() {
        let is_root = match bin.parent_id.as_deref() {
            None => true,
            Some(parent) => !known.contains(&parent),
        };
        if is_root {
            walk_subtree(bins, index, 0, &mut visited, &mut out);
        }
    }
    for index in 0..bins.len() {
        if !visited[index] {
            walk_subtree(bins, index, 0, &mut visited, &mut out);
        }
    }
    out
}

/// Ids of `id` and all of its descendants, parent before child. Each
/// bin is visited once, so cyclic parent data still terminates; an
/// unknown id yields an empty list.
pub fn subtree_ids(bins: &[Bin], id: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(start) = bins.iter().position(|bin| bin.id == id) else {
        return out;
    };
    let mut visited = vec![false; bins.len()];
    let mut stack = vec![start];
    while let Some(index) = stack.pop() {
        if visited[index] {
            continue;
        }
        visited[index] = true;
        out.push(bins[index].id.clone());
        for child in children(bins, Some(bins[index].id.as_str()))
            .into_iter()
            .rev()
        {
            if !visited[child] {
                stack.push(child);
            }
        }
    }
    out
}

/// Whether bin `id` may be moved under `new_parent`: never under
/// itself or one of its own descendants (that would close a cycle), and
/// never under an id that does not exist. `None` (make it a root) is
/// always allowed for an existing bin.
pub fn can_set_parent(bins: &[Bin], id: &str, new_parent: Option<&str>) -> bool {
    if !bins.iter().any(|bin| bin.id == id) {
        return false;
    }
    match new_parent {
        None => true,
        Some(parent) => {
            if !bins.iter().any(|bin| bin.id == parent) {
                return false;
            }
            !subtree_ids(bins, id)
                .iter()
                .any(|candidate| candidate == parent)
        }
    }
}

/// A trimmed, non-empty name that does not collide with `existing`:
/// blank input becomes "Bin", duplicates get a " (2)" suffix (then
/// " (3)", ...).
pub fn unique_name(wanted: &str, existing: &[&str]) -> String {
    let trimmed = wanted.trim();
    let base = if trimmed.is_empty() { "Bin" } else { trimmed };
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

/// A fresh bin id: `bn-{nanos}` from the current clock, with a numeric
/// suffix when that id is already taken.
pub fn new_bin_id(existing: &[Bin]) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let base = format!("bn-{nanos}");
    if !existing.iter().any(|bin| bin.id == base) {
        return base;
    }
    let mut number = 2;
    loop {
        let candidate = format!("{base}-{number}");
        if !existing.iter().any(|bin| bin.id == candidate) {
            return candidate;
        }
        number += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("opencode")
            .join(format!("vha-bins-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn item(path: &str) -> PlaylistItem {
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

    fn bin(id: &str, name: &str, parent: Option<&str>) -> Bin {
        Bin {
            id: id.into(),
            name: name.into(),
            parent_id: parent.map(str::to_string),
            items: Vec::new(),
        }
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn bins_path_sits_beside_settings() {
        let dir = PathBuf::from("C:\\config");
        assert_eq!(bins_path(&dir), dir.join("bins.json"));
    }

    #[test]
    fn default_file_is_version_one_and_empty() {
        let file = BinsFile::default();
        assert_eq!(file.version, 1);
        assert!(file.bins.is_empty());
    }

    #[test]
    fn save_roundtrips_japanese_names_and_keeps_a_backup() {
        let dir = temp_dir("save");
        let path = dir.join("bins.json");
        let file = BinsFile {
            version: 1,
            bins: vec![Bin {
                id: "a".into(),
                name: "旅行の動画".into(),
                parent_id: None,
                items: vec![item("C:\\v\\one.mp4")],
            }],
        };
        save_bins(&path, &file).unwrap();
        save_bins(&path, &file).unwrap();
        assert!(path.with_extension("json.bak").exists());
        assert_eq!(load_bins(&path).unwrap(), file);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_missing_is_default_and_malformed_is_err() {
        let dir = temp_dir("load");
        let path = dir.join("bins.json");
        let _ = std::fs::remove_file(&path);
        assert_eq!(load_bins(&path).unwrap(), BinsFile::default());
        std::fs::write(&path, "{not json").unwrap();
        assert!(load_bins(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn serde_uses_camel_case_and_defaults_parent_id() {
        let file = BinsFile {
            version: 1,
            bins: vec![bin("a", "A", Some("root"))],
        };
        let value = serde_json::to_value(&file).unwrap();
        assert_eq!(value["bins"][0]["parentId"], "root");
        assert!(value["bins"][0].get("parent_id").is_none());
        let back: BinsFile = serde_json::from_value(value).unwrap();
        assert_eq!(back, file);

        let without_parent: BinsFile = serde_json::from_value(
            serde_json::json!({"version": 1, "bins": [{"id": "a", "name": "A", "items": []}]}),
        )
        .unwrap();
        assert_eq!(without_parent.bins[0].parent_id, None);
    }

    #[test]
    fn children_match_the_parent_in_saved_order() {
        let bins = vec![
            bin("r1", "R1", None),
            bin("a", "A", Some("r1")),
            bin("r2", "R2", None),
            bin("b", "B", Some("r1")),
        ];
        assert_eq!(children(&bins, None), vec![0, 2]);
        assert_eq!(children(&bins, Some("r1")), vec![1, 3]);
        assert!(children(&bins, Some("missing")).is_empty());
    }

    #[test]
    fn depth_first_walks_roots_children_and_grandchildren() {
        let bins = vec![
            bin("r1", "R1", None),
            bin("r2", "R2", None),
            bin("c1", "C1", Some("r1")),
            bin("g1", "G1", Some("c1")),
            bin("c2", "C2", Some("r2")),
        ];
        assert_eq!(
            depth_first(&bins),
            vec![(0, 0), (2, 1), (3, 2), (1, 0), (4, 1)]
        );
    }

    #[test]
    fn depth_first_treats_orphans_as_roots() {
        let bins = vec![bin("a", "A", Some("gone")), bin("b", "B", None)];
        assert_eq!(depth_first(&bins), vec![(0, 0), (1, 0)]);
    }

    #[test]
    fn depth_first_terminates_on_cyclic_parents() {
        let bins = vec![
            bin("a", "A", Some("b")),
            bin("b", "B", Some("a")),
            bin("c", "C", Some("c")),
            bin("d", "D", None),
        ];
        let order = depth_first(&bins);
        assert_eq!(order.len(), bins.len()); // every bin exactly once
        let mut seen: Vec<usize> = order.iter().map(|&(index, _)| index).collect();
        seen.sort_unstable();
        assert_eq!(seen, vec![0, 1, 2, 3]);
    }

    #[test]
    fn subtree_ids_lists_self_and_descendants() {
        let bins = vec![
            bin("r", "R", None),
            bin("a", "A", Some("r")),
            bin("b", "B", Some("a")),
            bin("x", "X", None),
        ];
        assert_eq!(subtree_ids(&bins, "r"), strings(&["r", "a", "b"]));
        assert_eq!(subtree_ids(&bins, "a"), strings(&["a", "b"]));
        assert_eq!(subtree_ids(&bins, "x"), strings(&["x"]));
        assert!(subtree_ids(&bins, "missing").is_empty());
    }

    #[test]
    fn subtree_ids_terminates_on_a_cycle() {
        let bins = vec![bin("a", "A", Some("b")), bin("b", "B", Some("a"))];
        assert_eq!(subtree_ids(&bins, "a"), strings(&["a", "b"]));
        assert_eq!(subtree_ids(&bins, "b"), strings(&["b", "a"]));
    }

    #[test]
    fn can_set_parent_rejects_self_and_descendants() {
        let bins = vec![
            bin("r", "R", None),
            bin("a", "A", Some("r")),
            bin("b", "B", Some("a")),
            bin("x", "X", None),
        ];
        assert!(!can_set_parent(&bins, "r", Some("r"))); // self
        assert!(!can_set_parent(&bins, "r", Some("b"))); // grandchild
        assert!(!can_set_parent(&bins, "a", Some("b"))); // child
        assert!(can_set_parent(&bins, "b", Some("r"))); // ancestor
        assert!(can_set_parent(&bins, "x", Some("r"))); // unrelated
        assert!(can_set_parent(&bins, "r", None)); // to the root
        assert!(!can_set_parent(&bins, "missing", Some("r")));
        assert!(!can_set_parent(&bins, "r", Some("missing")));
    }

    #[test]
    fn unique_name_trims_and_suffixes() {
        assert_eq!(unique_name("  ", &[]), "Bin");
        assert_eq!(unique_name(" A ", &["A"]), "A (2)");
        assert_eq!(unique_name("A", &["A", "A (2)"]), "A (3)");
        assert_eq!(unique_name("B", &["A"]), "B");
    }

    #[test]
    fn new_bin_id_is_prefixed_and_avoids_existing_ids() {
        let existing = vec![bin("bn-1", "A", None), bin("bn-1-2", "B", None)];
        let id = new_bin_id(&existing);
        assert!(id.starts_with("bn-"));
        assert!(!existing.iter().any(|bin| bin.id == id));
    }
}
