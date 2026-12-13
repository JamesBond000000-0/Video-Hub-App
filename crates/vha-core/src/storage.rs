use std::{
  fs,
  io::Write,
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