use std::{
  collections::HashMap,
  fs,
  io::{ErrorKind, Write},
  path::{Path, PathBuf},
};

use atomicwrites::{AtomicFile, OverwriteBehavior};
use serde_json::Value;

pub const IPC_MAP_KEY: &str = "__video_hub_app_ipc_map__";

fn backup_path(path: &Path) -> PathBuf {
  let mut backup = path.as_os_str().to_os_string();
  backup.push(".bak");
  PathBuf::from(backup)
}

/// Write bytes in the destination directory and atomically replace the target.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
  let parent = path
    .parent()
    .ok_or_else(|| format!("Cannot determine parent directory for {}", path.display()))?;
  fs::create_dir_all(parent)
    .map_err(|error| format!("Cannot create {}: {error}", parent.display()))?;

  AtomicFile::new(path, OverwriteBehavior::AllowOverwrite)
    .write(|file| file.write_all(bytes))
    .map_err(|error| format!("Cannot write {}: {error}", path.display()))
}

/// Keep the previous version alongside the destination, then replace it atomically.
pub fn write_json_with_backup(path: &Path, value: &Value) -> Result<(), String> {
  write_json_with_backup_with(path, value, write_atomic)
}

/// Same save, with the replace step injectable for tests. The public
/// wrapper above always passes the real `write_atomic`; only tests
/// substitute a failing replacer (for the main write) to pin the
/// backup-succeeded-then-replace-failed path deterministically.
fn write_json_with_backup_with(
  path: &Path,
  value: &Value,
  replace: impl Fn(&Path, &[u8]) -> Result<(), String>,
) -> Result<(), String> {
  let bytes = serde_json::to_vec(value)
    .map_err(|error| format!("Cannot serialize {}: {error}", path.display()))?;

  if path.exists() {
    let previous = fs::read(path)
      .map_err(|error| format!("Cannot back up {}: {error}", path.display()))?;
    replace(&backup_path(path), &previous)?;
  }

  replace(path, &bytes)
}

/// Per-hash JSON sidecar save (`<dir>/<hash>.json`) via `<hash>.tmp` +
/// rename — the original no-`.bak` dance shared by transcript/semantic.
/// `bytes_source` owns serialization and produces the exact prior
/// `cannot serialize ...` error string. This is deliberately not
/// `write_atomic` (which would add `.bak` semantics).
pub(crate) fn save_sidecar(
  path: &Path,
  bytes_source: impl FnOnce() -> Result<Vec<u8>, String>,
) -> Result<(), String> {
  save_sidecar_with(path, bytes_source, |tmp, dest| fs::rename(tmp, dest))
}

/// Same save, with the rename step injectable for tests to pin
/// cleanup-on-rename-failure deterministically.
fn save_sidecar_with(
  path: &Path,
  bytes_source: impl FnOnce() -> Result<Vec<u8>, String>,
  rename: impl Fn(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), String> {
  let parent = path
    .parent()
    .ok_or_else(|| format!("cannot determine parent of {}", path.display()))?;
  fs::create_dir_all(parent)
    .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
  let tmp = path.with_extension("tmp");
  let bytes = bytes_source()?;
  fs::write(&tmp, &bytes).map_err(|error| format!("cannot write {}: {error}", tmp.display()))?;
  rename(&tmp, path).map_err(|error| {
    let _ = fs::remove_file(&tmp);
    format!("cannot replace {}: {error}", path.display())
  })
}

/// Per-hash JSON sidecar load: `<dir>/<hash>.json` → typed value via
/// `from_value`, or `None` when absent. Read/parse errors mirror the
/// originals (`cannot read <path>: ...` / `cannot parse <path>: ...`);
/// `from_value` domain errors pass through unchanged.
pub(crate) fn load_sidecar<T>(
  path: &Path,
  from_value: impl FnOnce(&Value) -> Result<T, String>,
) -> Result<Option<T>, String> {
  let bytes = match fs::read(path) {
    Ok(bytes) => bytes,
    Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
    Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
  };
  let value: Value = serde_json::from_slice(&bytes)
    .map_err(|error| format!("cannot parse {}: {error}", path.display()))?;
  from_value(&value).map(Some)
}

/// Per-file JSON sidecar read for index building: read/parse errors keep
/// the prior `cannot read: ...` / `invalid JSON: ...` surface;
/// `from_value` domain errors pass through unchanged.
pub(crate) fn read_sidecar<T>(
  path: &Path,
  from_value: impl FnOnce(&Value) -> Result<T, String>,
) -> Result<T, String> {
  let bytes = fs::read(path).map_err(|error| format!("cannot read: {error}"))?;
  let value: Value =
    serde_json::from_slice(&bytes).map_err(|error| format!("invalid JSON: {error}"))?;
  from_value(&value)
}

/// Enumerate `<dir>/*.json` sidecars as `hash -> value`, skipping
/// unreadable entries/files with stderr notes `skipping <dir_label> in ...`
/// and `skipping <file_label> ...`. The two labels are separate because
/// the originals differ structurally (transcript: `"transcript entry"` /
/// `"transcript"`; semantic: `"semantic entry"` / `"semantic entry"`).
/// A missing directory yields an empty index.
pub(crate) fn build_sidecar_index<T>(
  dir: &Path,
  dir_label: &str,
  file_label: &str,
  read_one: impl Fn(&Path) -> Result<T, String>,
) -> Result<HashMap<String, T>, String> {
  let entries = match fs::read_dir(dir) {
    Ok(entries) => entries,
    Err(error) if error.kind() == ErrorKind::NotFound => return Ok(HashMap::new()),
    Err(error) => return Err(format!("cannot read {}: {error}", dir.display())),
  };
  let mut index = HashMap::new();
  for entry in entries {
    let path = match entry {
      Ok(entry) => entry.path(),
      Err(error) => {
        eprintln!("skipping {dir_label} in {}: {error}", dir.display());
        continue;
      }
    };
    if !path.is_file() {
      continue;
    }
    let Some(hash) = path
      .file_name()
      .and_then(|name| name.to_str())
      .and_then(|name| name.strip_suffix(".json"))
    else {
      continue;
    };
    match read_one(&path) {
      Ok(value) => {
        index.insert(hash.to_string(), value);
      }
      Err(error) => eprintln!("skipping {file_label} {}: {error}", path.display()),
    }
  }
  Ok(index)
}

/// Convert Maps tagged by the TypeScript IPC bridge into JSON objects for storage.
/// Existing VHA files and settings use plain objects when written by Electron.
pub fn tagged_maps_to_objects(value: &mut Value) -> Result<(), String> {
  match value {
    Value::Array(items) => {
      for item in items {
        tagged_maps_to_objects(item)?;
      }
    }
    Value::Object(object) => {
      if object.len() == 1 && object.contains_key(IPC_MAP_KEY) {
        let entries = object
          .remove(IPC_MAP_KEY)
          .and_then(|value| value.as_array().cloned())
          .ok_or_else(|| "Invalid tagged Map in IPC data".to_string())?;

        let mut converted = serde_json::Map::new();
        for entry in entries {
          let pair = entry
            .as_array()
            .filter(|pair| pair.len() == 2)
            .ok_or_else(|| "Invalid tagged Map entry in IPC data".to_string())?;
          let key = pair[0]
            .as_str()
            .ok_or_else(|| "Only string Map keys can be saved as JSON".to_string())?
            .to_string();
          let mut entry_value = pair[1].clone();
          tagged_maps_to_objects(&mut entry_value)?;
          converted.insert(key, entry_value);
        }
        *value = Value::Object(converted);
        return Ok(());
      }

      for entry_value in object.values_mut() {
        tagged_maps_to_objects(entry_value)?;
      }
    }
    _ => {}
  }

  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;
  use serde_json::json;

  fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vha-storage-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
  }

  #[test]
  fn destination_directory_is_not_modified_and_no_backup_is_created() {
    let dir = temp_dir("dest-dir");
    let dest = dir.join("index.json");
    fs::create_dir_all(&dest).expect("create destination dir");
    fs::write(dest.join("sentinel.txt"), b"keep").expect("write sentinel");

    assert!(write_atomic(&dest, b"new").is_err());
    assert!(write_json_with_backup(&dest, &json!({"v": 3})).is_err());

    assert!(dest.is_dir());
    assert_eq!(fs::read(dest.join("sentinel.txt")).expect("read sentinel"), b"keep");
    assert!(!backup_path(&dest).exists(), "no .bak may be created");
    let mut names: Vec<String> = fs::read_dir(&dir)
      .expect("read temp dir")
      .map(|entry| entry.expect("dir entry").file_name().to_string_lossy().to_string())
      .collect();
    names.sort();
    assert_eq!(names, vec!["index.json".to_string()], "no .atomicwrite remnants");
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn backup_succeeds_main_replace_fails_destination_unchanged_backup_updated() {
    let dir = temp_dir("replace-fails");
    let dest = dir.join("index.json");
    let v1 = json!({"version": 1});
    let v2 = json!({"version": 2});
    write_json_with_backup(&dest, &v1).expect("save v1");
    write_json_with_backup(&dest, &v2).expect("save v2");
    let v2_bytes = serde_json::to_vec(&v2).expect("serialize v2");
    assert_eq!(fs::read(&dest).expect("read dest"), v2_bytes);
    assert_eq!(
      fs::read(backup_path(&dest)).expect("read bak"),
      serde_json::to_vec(&v1).expect("serialize v1")
    );

    let dest_for_replace = dest.clone();
    let result = write_json_with_backup_with(&dest, &json!({"version": 3}), |path, bytes| {
      if path == dest_for_replace.as_path() {
        Err("injected replace failure".to_string())
      } else {
        write_atomic(path, bytes)
      }
    });

    assert!(result.is_err());
    assert_eq!(
      fs::read(&dest).expect("read dest"),
      v2_bytes,
      "destination must stay at v2 when the main replace fails"
    );
    assert_eq!(
      fs::read(backup_path(&dest)).expect("read bak"),
      v2_bytes,
      "backup must already hold v2 (backup succeeded before the failed replace)"
    );
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn read_failure_returns_early_and_leaves_backup_untouched() {
    let dir = temp_dir("read-fails");
    let dest = dir.join("index.json");
    let v1 = json!({"version": 1});
    let v2 = json!({"version": 2});
    write_json_with_backup(&dest, &v1).expect("save v1");
    write_json_with_backup(&dest, &v2).expect("save v2");
    let v1_bytes = serde_json::to_vec(&v1).expect("serialize v1");

    fs::remove_file(&dest).expect("remove dest");
    fs::create_dir_all(&dest).expect("replace dest with dir");
    fs::write(dest.join("sentinel.txt"), b"keep").expect("write sentinel");

    // The destination is a directory, so fs::read fails and the save
    // returns before touching .bak or attempting the replace. This pins
    // the early-return path only; it is not a replace-failure proof.
    assert!(write_json_with_backup(&dest, &json!({"version": 3})).is_err());
    assert_eq!(fs::read(backup_path(&dest)).expect("read bak"), v1_bytes);
    assert!(dest.is_dir());
    assert_eq!(fs::read(dest.join("sentinel.txt")).expect("read sentinel"), b"keep");
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn backup_path_directory_aborts_before_touching_destination() {
    let dir = temp_dir("bak-dir");
    let dest = dir.join("index.json");
    let v1 = json!({"version": 1});
    write_json_with_backup(&dest, &v1).expect("save v1");
    let v1_bytes = serde_json::to_vec(&v1).expect("serialize v1");

    let bak = backup_path(&dest);
    fs::create_dir_all(&bak).expect("create bak dir");

    assert!(write_json_with_backup(&dest, &json!({"version": 2})).is_err());
    assert_eq!(
      fs::read(&dest).expect("read dest"),
      v1_bytes,
      "destination must be untouched when the backup write fails"
    );
    assert!(bak.is_dir());
    assert_eq!(fs::read_dir(&bak).expect("read bak dir").count(), 0);
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn first_save_creates_no_backup_and_second_save_keeps_previous() {
    let dir = temp_dir("baseline");
    let dest = dir.join("index.json");
    let v1 = json!({"version": 1});
    let v2 = json!({"version": 2});

    write_json_with_backup(&dest, &v1).expect("first save");
    assert_eq!(
      fs::read(&dest).expect("read dest"),
      serde_json::to_vec(&v1).expect("serialize v1")
    );
    assert!(!backup_path(&dest).exists(), "first save creates no .bak");

    write_json_with_backup(&dest, &v2).expect("second save");
    assert_eq!(
      fs::read(&dest).expect("read dest"),
      serde_json::to_vec(&v2).expect("serialize v2")
    );
    assert_eq!(
      fs::read(backup_path(&dest)).expect("read bak"),
      serde_json::to_vec(&v1).expect("serialize v1")
    );
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn sidecar_save_rename_failure_removes_tmp_and_keeps_destination() {
    let dir = temp_dir("sidecar-rename-fails");
    let dest = dir.join("abc123.json");
    fs::write(&dest, b"old").expect("write old dest");

    let result = save_sidecar_with(&dest, || Ok::<_, String>(b"new".to_vec()), |_, _| {
      Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "injected"))
    });

    let error = result.expect_err("rename failure must error");
    assert!(error.starts_with("cannot replace "), "{error}");
    assert!(error.contains(&dest.display().to_string()), "{error}");
    assert_eq!(fs::read(&dest).expect("read dest"), b"old", "dest unchanged");
    assert!(!dir.join("abc123.tmp").exists(), "tmp removed on failure");
    assert!(!backup_path(&dest).exists(), "sidecar save creates no .bak");
    let names: Vec<String> = fs::read_dir(&dir)
      .expect("read dir")
      .map(|entry| entry.expect("entry").file_name().to_string_lossy().to_string())
      .collect();
    assert_eq!(names, vec!["abc123.json".to_string()], "no remnants");
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn converts_tagged_shortcut_maps_to_plain_objects() {
    let mut value = json!({
      "shortcuts": {
        "__video_hub_app_ipc_map__": [["q", "quit"], ["d", "darkMode"]]
      }
    });

    tagged_maps_to_objects(&mut value).unwrap();

    assert_eq!(value["shortcuts"]["q"], "quit");
    assert_eq!(value["shortcuts"]["d"], "darkMode");
  }
}