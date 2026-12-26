//! Desktop shim for playlists: the model and pure list operations live
//! in `vha_core::playlists`; this module only keeps the path used by
//! existing call sites (`crate::playlists::...`) and the localized
//! wrappers core cannot own (i18n error text, the localized default
//! playlist name and the thumbnail copy with its localized errors).

use std::fs;
use std::path::{Path, PathBuf};

use crate::i18n::{t, t_args};

pub use vha_core::playlists::{
    Playlist, PlaylistItem, PlaylistsFile, add_item, contains_path, move_item, playlists_path,
    pls_contents, remove_item, resolve_durations, sorted_indices,
};

/// Save `playlists.json` atomically (pretty JSON, `.bak` of the
/// previous file, `.tmp` renamed over the destination).
pub fn save_playlists(path: &Path, data: &PlaylistsFile) -> Result<(), String> {
    vha_core::playlists::save_playlists(path, data, |label, error| {
        t_args(
            "jsonStore.saveFailed",
            &[("label", label), ("error", error)],
        )
    })
}

/// Read `playlists.json`: a missing file is the empty default, an
/// unreadable or malformed file is an error (the caller must block
/// saving so a malformed file is never overwritten).
pub fn load_playlists(path: &Path) -> Result<PlaylistsFile, String> {
    vha_core::playlists::load_playlists(path)
        .map_err(|error| t_args("home.playlists.readFailed", &[("error", &error)]))
}

/// Copy `source` into `dest_dir` as `<hash>.jpg`: the playlist panel's
/// local thumbnail store. The destination directory is created on
/// demand, and an existing copy is kept (the same hash names the same
/// image). A missing source is an error even when a stale copy
/// already exists, so a caller can tell "nothing to copy" from
/// "already there". Returns the destination path.
pub fn copy_thumbnail(source: &Path, dest_dir: &Path, hash: &str) -> Result<PathBuf, String> {
    if !source.is_file() {
        return Err(t_args(
            "home.playlists.thumbnailMissing",
            &[("path", &source.display().to_string())],
        ));
    }
    let dest = dest_dir.join(format!("{hash}.jpg"));
    if dest.exists() {
        return Ok(dest);
    }
    fs::create_dir_all(dest_dir).map_err(|error| {
        t_args(
            "home.playlists.thumbnailSaveFailed",
            &[("error", &error.to_string())],
        )
    })?;
    fs::copy(source, &dest).map_err(|error| {
        t_args(
            "home.playlists.thumbnailSaveFailed",
            &[("error", &error.to_string())],
        )
    })?;
    Ok(dest)
}

/// A trimmed, non-empty name that does not collide with `existing`:
/// blank input becomes the localized default playlist name, duplicates
/// get a " (2)" suffix (then " (3)", ...).
pub fn unique_name(wanted: &str, existing: &[&str]) -> String {
    vha_core::playlists::unique_name_with_default(
        wanted,
        &t("home.playlists.defaultName"),
        existing,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
