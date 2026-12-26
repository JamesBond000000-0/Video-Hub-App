use std::{fs, io::ErrorKind, path::Path};

use serde_json::Value;

use crate::storage::{tagged_maps_to_objects, write_json_with_backup};

pub fn load(path: &Path) -> Result<Option<Value>, String> {
  let bytes = match fs::read(path) {
    Ok(bytes) => bytes,
    Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
    Err(error) => return Err(format!("Cannot read {}: {error}", path.display())),
  };

  let settings = serde_json::from_slice(&bytes)
    .map_err(|error| format!("Cannot parse {}: {error}", path.display()))?;
  Ok(Some(settings))
}

pub fn save(path: &Path, settings: &Value) -> Result<(), String> {
  if !settings.is_object() {
    return Err("Settings payload must be a JSON object".to_string());
  }

  let mut settings = settings.clone();
  tagged_maps_to_objects(&mut settings)?;
  write_json_with_backup(path, &settings)
}

#[cfg(test)]
mod tests {
  use super::*;
  use serde_json::json;
  use std::path::PathBuf;

  fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vha-settings-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
  }

  #[test]
  fn save_rejects_non_object_payload() {
    let dir = temp_dir("non-object");
    let path = dir.join("settings.json");

    for payload in [json!(42), json!("text"), json!([1, 2]), Value::Null] {
      assert_eq!(
        save(&path, &payload),
        Err("Settings payload must be a JSON object".to_string())
      );
      assert!(!path.exists(), "no file may be written for a non-object payload");
    }
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn load_missing_file_returns_none() {
    let dir = temp_dir("missing");
    let path = dir.join("settings.json");

    assert_eq!(load(&path), Ok(None));
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn load_malformed_json_returns_err() {
    let dir = temp_dir("malformed");
    let path = dir.join("settings.json");
    fs::write(&path, b"{ not json").expect("write malformed settings");

    let error = load(&path).unwrap_err();
    assert!(
      error.starts_with(&format!("Cannot parse {}: ", path.display())),
      "unexpected error: {error}"
    );
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn save_then_load_roundtrips_object() {
    let dir = temp_dir("roundtrip");
    let path = dir.join("settings.json");
    let settings = json!({
      "appState": { "theme": "dark", "volume": 7 },
      "inputDirs": { "__video_hub_app_ipc_map__": [["0", "C:\\videos"]] }
    });

    save(&path, &settings).expect("save settings");
    // save converts tagged IPC maps to plain objects
    // (storage::tagged_maps_to_objects), so the roundtrip preserves
    // data but not the tagged-map encoding.
    let expected = json!({
      "appState": { "theme": "dark", "volume": 7 },
      "inputDirs": { "0": "C:\\videos" }
    });
    assert_eq!(load(&path), Ok(Some(expected)));
    fs::remove_dir_all(&dir).expect("cleanup");
  }
}
