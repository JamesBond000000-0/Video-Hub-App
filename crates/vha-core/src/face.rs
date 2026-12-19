//! Face recognition backend, Phase A (see docs/TAURI_FACE_PORT_DESIGN.md):
//! the read-only parts of the Electron implementation in node/face —
//! model-pack table, model placement status, and the face index payload.
//! On-disk formats (faces/index.json v1, embeddings.bin) are unchanged.

use std::{
  collections::{BTreeSet, HashMap, HashSet},
  fs,
  path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

pub struct FacePack {
  pub model_id: &'static str,
  pub det_file: &'static str,
  pub rec_file: &'static str,
}

/// Mirror of FACE_MODEL_PACKS in node/face/face-types.ts.
pub fn pack_info(pack: &str) -> FacePack {
  match pack {
    "light" => FacePack {
      model_id: "buffalo_sc-mbf",
      det_file: "det_500m.onnx",
      rec_file: "w600k_mbf.onnx",
    },
    "lvface" => FacePack {
      model_id: "lvface-t-glint360k",
      det_file: "det_10g.onnx",
      rec_file: "LVFace-T_Glint360K.onnx",
    },
    _ => FacePack {
      model_id: "buffalo_l-r50",
      det_file: "det_10g.onnx",
      rec_file: "w600k_r50.onnx",
    },
  }
}

/// Defaults identical to GLOBALS in node/main-globals.ts.
pub fn default_face_settings() -> Value {
  json!({
    "enabled": false,
    "modelPack": "quality",
    "maxFramesPerVideo": 60,
    "sampleIntervalSec": 30,
    "minFaceSizePx": 40,
    "clusterThreshold": 0.5,
    "autoScanNew": true,
    "attributesEnabled": false,
    "attributeSamplesPerGroup": 5,
    "provider": "auto"
  })
}

/// Fill any missing keys of a saved FaceSettings object with the defaults,
/// the way Electron merges `{ ...GLOBALS.faceSettings, ...saved }`.
pub fn face_settings_with_defaults(saved: Option<&Value>) -> Value {
  let mut settings = default_face_settings();
  if let (Some(target), Some(source)) = (settings.as_object_mut(), saved.and_then(Value::as_object)) {
    for (key, value) in source {
      target.insert(key.clone(), value.clone());
    }
  }
  settings
}

pub fn pack_name(settings: &Value) -> String {
  settings
    .get("modelPack")
    .and_then(Value::as_str)
    .filter(|pack| ["quality", "light", "lvface"].contains(pack))
    .unwrap_or("quality")
    .to_string()
}

/// Mirror of normalizeProviderSetting in node/face/ort-provider.ts.
pub fn normalize_provider(settings: &Value) -> String {
  match settings.get("provider").and_then(Value::as_str) {
    Some(provider @ ("cpu" | "cuda" | "directml" | "coreml" | "auto")) => provider.to_string(),
    _ => "auto".to_string(),
  }
}

/// The face-models root must resolve to the same folder Electron uses
/// (design decision T3): <userData>/face-models, where userData is the OS
/// config directory joined with the product name "Video Hub App 3".
pub fn face_models_root() -> PathBuf {
  dirs::config_dir()
    .unwrap_or_default()
    .join("Video Hub App 3")
    .join("face-models")
}

/// The resolved genderage.onnx path for the current pack (its own copy
/// first, else the quality pack's), when one is placed.
pub fn genderage_model_path(settings: &Value) -> Option<PathBuf> {
  let path = genderage_path(settings, &face_models_root());
  if path.as_os_str().is_empty() {
    None
  } else {
    Some(path)
  }
}

fn genderage_path(settings: &Value, models_root: &Path) -> PathBuf {
  let pack = pack_name(settings);
  let own = models_root.join(&pack).join("genderage.onnx");
  if own.exists() {
    return own;
  }
  if pack != "quality" {
    let borrowed = models_root.join("quality").join("genderage.onnx");
    if borrowed.exists() {
      return borrowed;
    }
  }
  PathBuf::new()
}

/// Mirror of getFaceModelStatus in node/face/main-face.ts. The provider
/// block reports the last engine resolution when a scan or attribute
/// job has run in this process, and "not resolved yet" before that,
/// exactly like Electron before its first worker report.
pub fn model_status(settings: &Value) -> Value {
  model_status_with(settings, &face_models_root(), None)
}

pub fn model_status_with(
  settings: &Value,
  models_root: &Path,
  provider_info: Option<&Value>,
) -> Value {
  let pack = pack_name(settings);
  let info = pack_info(&pack);
  let models_dir = models_root.join(&pack);
  let files: Vec<Value> = [info.det_file, info.rec_file]
    .iter()
    .map(|name| json!({ "name": name, "present": models_dir.join(name).exists() }))
    .collect();
  let ready = files.iter().all(|file| file["present"] == Value::Bool(true));
  let genderage = genderage_path(settings, models_root);
  let genderage_found = !genderage.as_os_str().is_empty();

  json!({
    "pack": pack,
    "modelId": info.model_id,
    "modelsDir": models_dir.to_string_lossy(),
    "files": files,
    "ready": ready,
    "genderagePath": if genderage_found { genderage.to_string_lossy().into_owned() } else { String::new() },
    "genderagePresent": genderage_found,
    "providerInfo": provider_info.cloned().unwrap_or_else(|| json!({
      "requested": normalize_provider(settings),
      "effective": Value::Null,
      "attempts": [],
      "cudaLibsPresent": false,
      "ortBinDir": ""
    }))
  })
}

fn empty_index(model_id: &str, cluster_threshold: f64) -> Value {
  json!({
    "version": 1,
    "modelId": model_id,
    "clusterThreshold": cluster_threshold,
    "videos": {},
    "persons": [],
    "nextPersonSeq": 1
  })
}

/// Mirror of computeFaceStats in node/face/face-types.ts.
fn compute_stats(index: Option<&Value>) -> Value {
  let mut stats = json!({
    "scannedVideos": 0,
    "videosWithFaces": 0,
    "totalFaces": 0,
    "totalGroups": 0,
    "totalPersons": 0
  });
  let Some(index) = index else {
    return stats;
  };
  stats["totalPersons"] = Value::from(
    index
      .get("persons")
      .and_then(Value::as_array)
      .map(|persons| persons.len())
      .unwrap_or(0),
  );
  let excluded = excluded_face_ids(index);
  let mut scanned = 0u64;
  let mut with_faces = 0u64;
  let mut total_faces = 0u64;
  let mut total_groups = 0u64;
  if let Some(videos) = index.get("videos").and_then(Value::as_object) {
    for entry in videos.values() {
      if entry.get("status").and_then(Value::as_str) == Some("error") {
        continue;
      }
      scanned += 1;
      let faces = entry.get("faces").and_then(Value::as_array);
      let live_faces: Vec<&Value> = faces
        .map(|faces| {
          faces
            .iter()
            .filter(|face| {
              !excluded.contains(face.get("faceId").and_then(Value::as_str).unwrap_or_default())
            })
            .collect()
        })
        .unwrap_or_default();
      let face_count = live_faces.len();
      if face_count > 0 {
        with_faces += 1;
        total_faces += face_count as u64;
        let mut groups = BTreeSet::new();
        for face in &live_faces {
          if let Some(group_id) = face.get("groupId").and_then(Value::as_i64) {
            if group_id >= 0 {
              groups.insert(group_id);
            }
          }
        }
        total_groups += groups.len() as u64;
      }
    }
  }
  stats["scannedVideos"] = Value::from(scanned);
  stats["videosWithFaces"] = Value::from(with_faces);
  stats["totalFaces"] = Value::from(total_faces);
  stats["totalGroups"] = Value::from(total_groups);
  stats
}

/// Slim index for the IPC payload: per-video face records (~200 B
/// each) are replaced by per-group summaries, which is all the
/// renderer consumes (persons view + details strip). At 200k faces
/// this shrinks the payload by roughly an order of magnitude and the
/// derived `personsByVideo` map is dropped entirely (the frontend
/// rebuilds it from `persons[].videoHashes`). The on-disk index.json
/// format is unchanged.
fn slim_index(index: &Value) -> Value {
  let mut videos_out = Map::new();
  // One exclusion set for every video: it only depends on the index,
  // not on the entry being slimmed.
  let excluded = excluded_face_ids(index);
  if let Some(videos) = index.get("videos").and_then(Value::as_object) {
    for (hash, entry) in videos {
      // Group summaries in first-appearance order.
      let mut order: Vec<i64> = Vec::new();
      let mut groups: std::collections::HashMap<i64, (String, String, u64, Vec<f64>)> =
        std::collections::HashMap::new();
      if let Some(faces) = entry.get("faces").and_then(Value::as_array) {
        for face in faces {
          if excluded.contains(face.get("faceId").and_then(Value::as_str).unwrap_or_default()) {
            continue;
          }
          let group_id = face.get("groupId").and_then(Value::as_i64).unwrap_or(-1);
          if group_id < 0 {
            continue;
          }
          if !groups.contains_key(&group_id) {
            order.push(group_id);
            groups.insert(group_id, (String::new(), String::new(), 0, Vec::new()));
          }
          let (person_id, representative, count, times) =
            groups.get_mut(&group_id).expect("group summary");
          if person_id.is_empty() {
            if let Some(id) = face.get("personId").and_then(Value::as_str) {
              *person_id = id.to_string();
            }
          }
          if face.get("representative").and_then(Value::as_bool) == Some(true) {
            *representative = face
              .get("faceId")
              .and_then(Value::as_str)
              .unwrap_or_default()
              .to_string();
          }
          *count += 1;
          times.push(face.get("t").and_then(Value::as_f64).unwrap_or(0.0));
        }
      }
      let groups_json: Vec<Value> = order
        .iter()
        .map(|group_id| {
          let (person_id, representative, count, times) =
            groups.get(group_id).expect("group summary");
          json!({
            "groupId": group_id,
            "personId": person_id,
            "representativeFaceId": representative,
            "faceCount": count,
            "times": times,
          })
        })
        .collect();
      let mut slim_entry = json!({
        "status": entry.get("status").cloned().unwrap_or(Value::String("none".into())),
        "scannedAt": entry.get("scannedAt").cloned().unwrap_or(Value::from(0)),
        "frameCount": entry.get("frameCount").cloned().unwrap_or(Value::from(0)),
        "groups": groups_json,
      });
      if let Some(error) = entry.get("error") {
        slim_entry["error"] = error.clone();
      }
      videos_out.insert(hash.clone(), slim_entry);
    }
  }
  json!({
    "version": index.get("version").cloned().unwrap_or(Value::from(1)),
    "modelId": index.get("modelId").cloned().unwrap_or(Value::Null),
    "clusterThreshold": index.get("clusterThreshold").cloned().unwrap_or(json!(0.5)),
    "persons": index.get("persons").cloned().unwrap_or(json!([])),
    "videos": Value::Object(videos_out),
  })
}

/// Face IDs the user marked as false detections (`excludedFaces` in
/// the index). Excluded faces keep their (stale) personId for
/// traceability/restore, but are skipped by clustering items, group
/// summaries, and stats.
pub fn excluded_face_ids(index: &Value) -> HashSet<String> {
  index
    .get("excludedFaces")
    .and_then(Value::as_array)
    .map(|ids| ids.iter().filter_map(Value::as_str).map(str::to_string).collect())
    .unwrap_or_default()
}

/// Toggle one face's exclusion. Returns false when the face does not
/// exist or the state did not change. Pure index manipulation — the
/// caller re-clusters and saves.
pub fn set_face_excluded_in_index(index: &mut Value, face_id: &str, excluded: bool) -> bool {
  let exists = index
    .get("videos")
    .and_then(Value::as_object)
    .map(|videos| {
      videos.values().any(|entry| {
        entry
          .get("faces")
          .and_then(Value::as_array)
          .map(|faces| faces.iter().any(|f| f.get("faceId").and_then(Value::as_str) == Some(face_id)))
          .unwrap_or(false)
      })
    })
    .unwrap_or(false);
  if !exists {
    return false;
  }
  let mut ids: Vec<String> = index
    .get("excludedFaces")
    .and_then(Value::as_array)
    .map(|arr| arr.iter().filter_map(Value::as_str).map(str::to_string).collect())
    .unwrap_or_default();
  let present = ids.iter().any(|id| id == face_id);
  if excluded == present {
    return false;
  }
  if excluded {
    ids.push(face_id.to_string());
  } else {
    ids.retain(|id| id != face_id);
  }
  if ids.is_empty() {
    if let Some(obj) = index.as_object_mut() {
      obj.remove("excludedFaces");
    }
  } else {
    index["excludedFaces"] = Value::Array(ids.into_iter().map(Value::String).collect());
  }
  true
}

/// Every face record belonging to one person, across videos, with its
/// video hash attached. Backs the "detected faces" viewer (the slim
/// payload carries only per-group summaries, so this is fetched on
/// demand when the viewer opens).
pub fn collect_person_faces(index: &Value, person_id: &str) -> Vec<Value> {
  let mut out = Vec::new();
  let Some(videos) = index.get("videos").and_then(Value::as_object) else {
    return out;
  };
  let excluded = excluded_face_ids(index);
  for (hash, entry) in videos {
    let Some(faces) = entry.get("faces").and_then(Value::as_array) else {
      continue;
    };
    for face in faces {
      if face.get("personId").and_then(Value::as_str) == Some(person_id) {
        let mut record = face.clone();
        record["videoHash"] = Value::String(hash.clone());
        let face_id = face.get("faceId").and_then(Value::as_str).unwrap_or_default();
        if excluded.contains(face_id) {
          record["excluded"] = Value::Bool(true);
        }
        out.push(record);
      }
    }
  }
  out
}

/// Mirror of FaceStore.load + payload() for read-only use: builds the
/// `face-index-returning` payload for the hub's faces directory.
pub fn index_payload(faces_dir: &Path, settings: &Value) -> Value {
  load_store(faces_dir, settings).payload()
}

fn load_store(faces_dir: &Path, settings: &Value) -> FaceStore {
  let pack = pack_name(settings);
  let info = pack_info(&pack);
  let cluster_threshold = settings
    .get("clusterThreshold")
    .and_then(Value::as_f64)
    .unwrap_or(0.5);
  FaceStore::load(faces_dir, info.model_id, cluster_threshold)
}

/// The store for the currently open hub (faces in <asset folder>/faces).
pub fn hub_store(asset_folder: &Path, settings: &Value) -> FaceStore {
  load_store(&asset_folder.join("faces"), settings)
}

pub const EMBEDDING_DIM: usize = 512;
pub const EMBEDDING_BYTES: usize = EMBEDDING_DIM * 4;

/// Port of FaceStore (node/face/face-store.ts): persistence and edits for
/// one hub's face index. Scan-time writes (setVideo) arrive with Phase C.
pub struct FaceStore {
  faces_dir: PathBuf,
  index: Value,
  /// Records in embeddings.bin; consumed by the Phase C scan writes.
  #[allow(dead_code)]
  embeddings_stored: u64,
  pub model_mismatch: bool,
}

impl FaceStore {
  pub fn load(faces_dir: &Path, model_id: &str, cluster_threshold: f64) -> FaceStore {
    let mut index = empty_index(model_id, cluster_threshold);
    let mut mismatch = false;
    let index_path = faces_dir.join("index.json");
    if index_path.exists() {
      if let Ok(bytes) = fs::read(&index_path) {
        if let Ok(parsed) = serde_json::from_slice::<Value>(&bytes) {
          let valid = parsed.get("version").and_then(Value::as_u64) == Some(1)
            && parsed.get("videos").map(Value::is_object).unwrap_or(false);
          if valid {
            mismatch = parsed.get("modelId").and_then(Value::as_str) != Some(model_id);
            index = parsed;
          }
        }
      }
    }
    let embeddings_stored = fs::metadata(faces_dir.join("embeddings.bin"))
      .map(|meta| meta.len() / EMBEDDING_BYTES as u64)
      .unwrap_or(0);
    FaceStore {
      faces_dir: faces_dir.to_path_buf(),
      index,
      embeddings_stored,
      model_mismatch: mismatch,
    }
  }

  pub fn has_data(faces_dir: &Path) -> bool {
    faces_dir.join("index.json").exists()
  }

  pub fn store_has_data(&self) -> bool {
    Self::has_data(&self.faces_dir)
  }

  /// The loaded index (getIndex in TS); the Phase C scan flow reads it.
  pub fn index(&self) -> &Value {
    &self.index
  }

  /// The hub's faces directory this store persists to.
  pub fn faces_dir_path(&self) -> &Path {
    &self.faces_dir
  }

  /// One stored embedding (512 float32 at embeddingIdx * 2048). Like
  /// the TS implementation, a missing/truncated file is an error: the
  /// caller (re-clustering) aborts instead of building persons from
  /// zero vectors, which would silently destroy the stored identities.
  pub fn read_embedding(&self, embedding_idx: i64) -> Result<Vec<f32>, String> {
    use std::io::{Read, Seek, SeekFrom};
    if embedding_idx < 0 {
      return Err(format!("Invalid embedding index {embedding_idx}"));
    }
    let path = self.faces_dir.join("embeddings.bin");
    let mut file = fs::File::open(&path)
      .map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    let offset = (embedding_idx as u64)
      .checked_mul(EMBEDDING_BYTES as u64)
      .ok_or_else(|| format!("Embedding index {embedding_idx} is out of range"))?;
    file
      .seek(SeekFrom::Start(offset))
      .map_err(|e| format!("Cannot seek in {}: {e}", path.display()))?;
    let mut buffer = vec![0u8; EMBEDDING_BYTES];
    file
      .read_exact(&mut buffer)
      .map_err(|e| format!("Cannot read embedding {embedding_idx} from {}: {e}", path.display()))?;
    let mut out = vec![0.0f32; EMBEDDING_DIM];
    for i in 0..EMBEDDING_DIM {
      out[i] = f32::from_le_bytes(buffer[i * 4..i * 4 + 4].try_into().expect("4 bytes"));
    }
    Ok(out)
  }

  /// Read several embeddings with one file open (batch matching reads a
  /// whole reference set per run). Duplicate and negative indices are
  /// skipped; a missing/truncated file is an error like `read_embedding`.
  pub fn read_embeddings(&self, indices: &[i64]) -> Result<HashMap<i64, Vec<f32>>, String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut out = HashMap::new();
    if indices.is_empty() {
      return Ok(out);
    }
    let path = self.faces_dir.join("embeddings.bin");
    let mut file =
      fs::File::open(&path).map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    for &embedding_idx in indices {
      if embedding_idx < 0 || out.contains_key(&embedding_idx) {
        continue;
      }
      let offset = (embedding_idx as u64)
        .checked_mul(EMBEDDING_BYTES as u64)
        .ok_or_else(|| format!("Embedding index {embedding_idx} is out of range"))?;
      file
        .seek(SeekFrom::Start(offset))
        .map_err(|e| format!("Cannot seek in {}: {e}", path.display()))?;
      let mut buffer = vec![0u8; EMBEDDING_BYTES];
      file
        .read_exact(&mut buffer)
        .map_err(|e| format!("Cannot read embedding {embedding_idx} from {}: {e}", path.display()))?;
      let mut vector = vec![0.0f32; EMBEDDING_DIM];
      for i in 0..EMBEDDING_DIM {
        vector[i] = f32::from_le_bytes(buffer[i * 4..i * 4 + 4].try_into().expect("4 bytes"));
      }
      out.insert(embedding_idx, vector);
    }
    Ok(out)
  }

  pub fn payload(&self) -> Value {
    let has_videos = self
      .index
      .get("videos")
      .and_then(Value::as_object)
      .map(|videos| !videos.is_empty())
      .unwrap_or(false);
    // "Looks like" chips for unassigned groups. A mismatched index is
    // presented as empty everywhere, and an unreadable embeddings.bin
    // simply yields no chips (the payload must never fail).
    let looks_like = if self.model_mismatch {
      Map::new()
    } else {
      let indices = crate::face_batch::matching_embedding_indices(&self.index);
      let embeddings = self.read_embeddings(&indices).unwrap_or_default();
      crate::face_batch::looks_like_map(
        &self.index,
        &embeddings,
        crate::face_batch::MAX_LOOKS_LIKE,
      )
    };
    json!({
      "index": if Self::has_data(&self.faces_dir) || has_videos {
        slim_index(&self.index)
      } else {
        Value::Null
      },
      "modelMismatch": self.model_mismatch,
      "stats": compute_stats(if self.model_mismatch { None } else { Some(&self.index) }),
      "looksLike": Value::Object(looks_like),
    })
  }

  fn save_index(&self) -> Result<(), String> {
    fs::create_dir_all(&self.faces_dir)
      .map_err(|error| format!("Cannot create {}: {error}", self.faces_dir.display()))?;
    crate::storage::write_json_with_backup(&self.faces_dir.join("index.json"), &self.index)
  }

  fn assert_writable(&self) -> Result<(), String> {
    if self.model_mismatch {
      return Err(
        "face index was built with a different model pack; reset required before writing"
          .to_string(),
      );
    }
    Ok(())
  }

  /// Apply a full re-clustering (applyClustering): rewrite personIds,
  /// persons, threshold, sequence, and the pruned manual-edit pins.
  pub fn apply_clustering(
    &mut self,
    result: &crate::face_cluster::ClusterizeResult,
    threshold: f64,
  ) -> Result<(), String> {
    self.assert_writable()?;
    // Excluded (false-detection) faces keep their stale personId so the
    // detected-faces viewer can still show/restore them; they are
    // skipped by clustering items and summaries regardless.
    let excluded = excluded_face_ids(&self.index);
    if let Some(videos) = self.index.get_mut("videos").and_then(Value::as_object_mut) {
      for entry in videos.values_mut() {
        if let Some(faces) = entry.get_mut("faces").and_then(Value::as_array_mut) {
          for face in faces.iter_mut() {
            let face_id = face
              .get("faceId")
              .and_then(Value::as_str)
              .unwrap_or_default()
              .to_string();
            match result.face_person.get(&face_id) {
              Some(person_id) => {
                face["personId"] = Value::String(person_id.clone());
              }
              None => {
                if !excluded.contains(&face_id) {
                  if let Some(obj) = face.as_object_mut() {
                    obj.remove("personId");
                  }
                }
              }
            }
          }
        }
      }
    }
    self.index["persons"] = Value::Array(result.persons.clone());
    self.index["clusterThreshold"] = json!(threshold);
    self.index["nextPersonSeq"] = json!(result.next_person_seq);
    fn write_back(
      index: &mut Value,
      key: &str,
      value: Value,
      is_empty: bool,
    ) {
      if is_empty {
        if let Some(obj) = index.as_object_mut() {
          obj.remove(key);
        }
      } else {
        index[key] = value;
      }
    }
    write_back(
      &mut self.index,
      "manualGroups",
      Value::Object(result.manual_groups.clone()),
      result.manual_groups.is_empty(),
    );
    write_back(
      &mut self.index,
      "manualUnassigned",
      Value::Array(
        result
          .manual_unassigned
          .iter()
          .map(|key| Value::String(key.clone()))
          .collect(),
      ),
      result.manual_unassigned.is_empty(),
    );
    write_back(
      &mut self.index,
      "manualRepFaces",
      Value::Object(result.manual_rep_faces.clone()),
      result.manual_rep_faces.is_empty(),
    );
    self.save_index()
  }

  /// Re-run clustering over the current index (reclusterNow in the store
  /// uses the stored threshold; the IPC handler passes the settings one,
  /// mirroring reclusterFaces in main-face.ts).
  pub fn recluster(&mut self, threshold: f64) -> Result<(), String> {
    let result = crate::face_cluster::clusterize_index(
      &self.index,
      &|idx| self.read_embedding(idx),
      threshold,
    )?;
    self.apply_clustering(&result, threshold)
  }

  pub fn stored_threshold(&self) -> f64 {
    self
      .index
      .get("clusterThreshold")
      .and_then(Value::as_f64)
      .unwrap_or(0.5)
  }

  /// Remove all attribute aggregates (clearPersonsAttributes).
  pub fn clear_persons_attributes(&mut self) -> Result<(), String> {
    let mut changed = false;
    if let Some(persons) = self.index.get_mut("persons").and_then(Value::as_array_mut) {
      for person in persons.iter_mut() {
        if let Some(obj) = person.as_object_mut() {
          if obj.remove("attributes").is_some() {
            changed = true;
          }
        }
      }
    }
    if changed {
      self.save_index()?;
    }
    Ok(())
  }

  pub fn rename_person(&mut self, person_id: &str, name: &str) -> bool {
    let mut found = false;
    if let Some(persons) = self.index.get_mut("persons").and_then(Value::as_array_mut) {
      for person in persons.iter_mut() {
        if person.get("personId").and_then(Value::as_str) == Some(person_id) {
          person["name"] = Value::String(name.to_string());
          found = true;
          break;
        }
      }
    }
    if found {
      let _ = self.save_index();
    }
    found
  }

  pub fn set_person_hidden(&mut self, person_id: &str, hidden: bool) -> bool {
    let mut found = false;
    if let Some(persons) = self.index.get_mut("persons").and_then(Value::as_array_mut) {
      for person in persons.iter_mut() {
        if person.get("personId").and_then(Value::as_str) == Some(person_id) {
          person["hidden"] = Value::Bool(hidden);
          found = true;
          break;
        }
      }
    }
    if found {
      let _ = self.save_index();
    }
    found
  }

  pub fn merge_persons(&mut self, person_ids: Vec<String>) -> Result<Option<String>, String> {
    self.assert_writable()?;
    let survivor = crate::face_cluster::merge_persons_in_index(&mut self.index, &person_ids);
    match survivor {
      None => Ok(None),
      Some(survivor) => {
        let threshold = self.stored_threshold();
        self.recluster(threshold)?;
        Ok(Some(survivor))
      }
    }
  }

  pub fn split_person(
    &mut self,
    person_id: &str,
    group_keys: Vec<String>,
  ) -> Result<Option<String>, String> {
    self.assert_writable()?;
    let mut seq = self.index.get("nextPersonSeq").and_then(Value::as_i64).unwrap_or(0);
    if seq == 0 {
      seq = 1;
    }
    if let Some(persons) = self.index.get("persons").and_then(Value::as_array) {
      for person in persons {
        let id = person
          .get("personId")
          .and_then(Value::as_str)
          .unwrap_or_default();
        let n = crate::face_cluster::parse_int_prefix(&id.chars().skip(1).collect::<String>());
        if let Some(n) = n {
          seq = seq.max(n + 1);
        }
      }
    }
    let new_person_id = format!("p{seq:06}");
    if !crate::face_cluster::split_person_in_index(
      &mut self.index,
      person_id,
      &group_keys,
      &new_person_id,
    ) {
      return Ok(None);
    }
    self.index["nextPersonSeq"] = json!(seq + 1);
    let threshold = self.stored_threshold();
    self.recluster(threshold)?;
    Ok(Some(new_person_id))
  }

  pub fn move_groups(
    &mut self,
    group_keys: Vec<String>,
    target_person_id: Option<String>,
  ) -> Result<bool, String> {
    self.assert_writable()?;
    if !crate::face_cluster::move_groups_in_index(
      &mut self.index,
      &group_keys,
      target_person_id.as_deref(),
    ) {
      return Ok(false);
    }
    let threshold = self.stored_threshold();
    self.recluster(threshold)?;
    Ok(true)
  }

  /// Batch "learn from cast": pin a representative wherever a person has
  /// none usable, then report (readable references, repaired persons).
  /// Matching derives its references from the index, so the pins are the
  /// only persistent state this step produces.
  pub fn learn_cast_references(&mut self) -> Result<(usize, usize), String> {
    self.assert_writable()?;
    let repaired = crate::face_batch::repair_missing_representatives(&mut self.index);
    if repaired > 0 {
      self.save_index()?;
    }
    let indices = crate::face_batch::person_reference_indices(&self.index);
    let embeddings = self.read_embeddings(&indices)?;
    let learned = crate::face_batch::person_references(&self.index, &embeddings).len();
    Ok((learned, repaired))
  }

  /// Batch "detect and add": pin the planned group assignments, then
  /// re-cluster once so the new owners materialize.
  pub fn assign_groups(&mut self, assignments: &[(String, String)]) -> Result<usize, String> {
    self.assert_writable()?;
    if assignments.is_empty() {
      return Ok(0);
    }
    // One pin operation per target person instead of one per group.
    let mut by_target: Vec<(String, Vec<String>)> = Vec::new();
    for (key, target) in assignments {
      match by_target.iter_mut().find(|(person, _)| person == target) {
        Some((_, keys)) => {
          if !keys.contains(key) {
            keys.push(key.clone());
          }
        }
        None => by_target.push((target.clone(), vec![key.clone()])),
      }
    }
    let mut applied = 0usize;
    for (target, keys) in by_target {
      if crate::face_cluster::move_groups_in_index(&mut self.index, &keys, Some(&target)) {
        applied += keys.len();
      }
    }
    if applied > 0 {
      let threshold = self.stored_threshold();
      self.recluster(threshold)?;
    }
    Ok(applied)
  }

  /// Mark a face as a false detection (or restore it). The face is
  /// excluded from clustering/summaries/stats; on restore it rejoins
  /// clustering. Re-clusters and persists when the state changed.
  pub fn set_face_excluded(&mut self, face_id: &str, excluded: bool) -> Result<bool, String> {
    self.assert_writable()?;
    if !set_face_excluded_in_index(&mut self.index, face_id, excluded) {
      return Ok(false);
    }
    let threshold = self.stored_threshold();
    self.recluster(threshold)?;
    Ok(true)
  }

  pub fn set_person_representative(
    &mut self,
    person_id: &str,
    face_id: &str,
  ) -> Result<bool, String> {
    self.assert_writable()?;
    if !crate::face_cluster::set_person_representative_in_index(
      &mut self.index,
      person_id,
      face_id,
    ) {
      return Ok(false);
    }
    self.save_index()?;
    Ok(true)
  }

  /// True when a non-error entry exists for the hash (isScanned in TS;
  /// errored videos are retried by later scan requests).
  pub fn is_scanned(&self, hash: &str) -> bool {
    self
      .index
      .get("videos")
      .and_then(|videos| videos.get(hash))
      .map(|entry| entry.get("status").and_then(Value::as_str) != Some("error"))
      .unwrap_or(false)
  }

  /// Persist one video's scan result (setVideo in TS): appends the
  /// embeddings to embeddings.bin, assigning each face its index, and
  /// rewrites index.json atomically.
  #[allow(dead_code)] // kept as the single-video API (tests, future callers)
  pub fn set_video(
    &mut self,
    hash: &str,
    status: &str,
    frame_count: i64,
    faces: &[ScannedFace],
    error: Option<&str>,
  ) -> Result<(), String> {
    self.set_video_inner(hash, status, frame_count, faces, error, true)
  }

  /// Like `set_video` but without rewriting index.json: the scan pass
  /// batches persistence (flush every K videos and at pass end)
  /// instead of paying a full serialize+write per video (O(N²) I/O).
  pub fn set_video_deferred(
    &mut self,
    hash: &str,
    status: &str,
    frame_count: i64,
    faces: &[ScannedFace],
    error: Option<&str>,
  ) -> Result<(), String> {
    self.set_video_inner(hash, status, frame_count, faces, error, false)
  }

  /// Deferred variant of `set_video_error` (see `set_video_deferred`).
  pub fn set_video_error_deferred(
    &mut self,
    hash: &str,
    frame_count: i64,
    error: &str,
  ) -> Result<(), String> {
    self.set_video_deferred(hash, "error", frame_count, &[], Some(error))
  }

  /// Persist deferred index changes (see `set_video_deferred`).
  pub fn flush_index(&mut self) -> Result<(), String> {
    self.save_index()
  }

  fn set_video_inner(
    &mut self,
    hash: &str,
    status: &str,
    frame_count: i64,
    faces: &[ScannedFace],
    error: Option<&str>,
    persist: bool,
  ) -> Result<(), String> {
    self.assert_writable()?;
    let mut records = Vec::with_capacity(faces.len());
    if !faces.is_empty() {
      use std::io::{Seek, SeekFrom, Write};
      fs::create_dir_all(&self.faces_dir)
        .map_err(|e| format!("Cannot create {}: {e}", self.faces_dir.display()))?;
      let bin_path = self.faces_dir.join("embeddings.bin");
      // Opened for writing (not append): Windows append handles cannot
      // change the file length, and the torn-tail trim below (and the
      // rollback on error) both need set_len. Writes still land at the
      // end because the handle seeks there first.
      let mut bin = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .open(&bin_path)
        .map_err(|e| format!("Cannot open embeddings.bin: {e}"))?;
      let file_len = bin
        .metadata()
        .map(|meta| meta.len())
        .map_err(|e| format!("Cannot stat embeddings.bin: {e}"))?;
      // A torn tail left by an interrupted append is not a whole
      // record; loading already ignores it, so drop it before writing
      // or every later record would land at a non-multiple offset and
      // be unreadable.
      let original_len = file_len - file_len % EMBEDDING_BYTES as u64;
      if original_len != file_len {
        bin
          .set_len(original_len)
          .map_err(|e| format!("Cannot truncate embeddings.bin: {e}"))?;
      }
      bin
        .seek(SeekFrom::End(0))
        .map_err(|e| format!("Cannot seek embeddings.bin: {e}"))?;
      // Roll back any partially appended tail on error: the caller
      // may continue with this same store, and `embeddings_stored`
      // is not advanced on failure, so leftover bytes would shift
      // the offsets of every later successful append.
      for (offset, face) in faces.iter().enumerate() {
        records.push(json!({
          "faceId": face.face_id,
          "t": face.t,
          "bbox": face.bbox,
          "score": face.score,
          "quality": face.quality,
          "embeddingIdx": self.embeddings_stored + offset as u64,
          "groupId": face.group_id,
          "representative": face.representative
        }));
        let mut bytes = Vec::with_capacity(EMBEDDING_BYTES);
        for value in &face.embedding {
          bytes.extend_from_slice(&value.to_le_bytes());
        }
        if let Err(error) = bin.write_all(&bytes) {
          let _ = bin.set_len(original_len);
          return Err(format!("Cannot append embeddings: {error}"));
        }
      }
      // Durability invariant: embeddings must be synced before any
      // index save can reference them, on both the immediate and the
      // deferred (flush_index) paths, so sync unconditionally here.
      if let Err(error) = bin.sync_all() {
        let _ = bin.set_len(original_len);
        return Err(format!("Cannot sync embeddings.bin: {error}"));
      }
      self.embeddings_stored += faces.len() as u64;
    }
    let mut entry = json!({
      "status": status,
      "scannedAt": now_millis(),
      "frameCount": frame_count,
      "faces": records
    });
    if let Some(error) = error {
      entry["error"] = Value::String(error.to_string());
    }
    // A rescan replaces this video's faces (regenerating the same
    // faceIds), so false-detection exclusions for its previous faces
    // must not carry over to the new records.
    let previous_face_ids: Vec<String> = self
      .index
      .get("videos")
      .and_then(|videos| videos.get(hash))
      .and_then(|entry| entry.get("faces"))
      .and_then(Value::as_array)
      .map(|faces| {
        faces
          .iter()
          .filter_map(|face| face.get("faceId").and_then(Value::as_str).map(str::to_string))
          .collect()
      })
      .unwrap_or_default();
    if !previous_face_ids.is_empty() {
      if let Some(ids) = self.index.get_mut("excludedFaces").and_then(Value::as_array_mut) {
        ids.retain(|id| {
          id.as_str().map(|s| !previous_face_ids.iter().any(|old| old == s)).unwrap_or(true)
        });
        if ids.is_empty() {
          if let Some(obj) = self.index.as_object_mut() {
            obj.remove("excludedFaces");
          }
        }
      }
    }
    if let Some(videos) = self.index.get_mut("videos").and_then(Value::as_object_mut) {
      videos.insert(hash.to_string(), entry);
    }
    if persist {
      self.save_index()
    } else {
      Ok(())
    }
  }

  /// Record a failed scan without embeddings (setVideoError in TS).
  #[allow(dead_code)]
  pub fn set_video_error(
    &mut self,
    hash: &str,
    frame_count: i64,
    error: &str,
  ) -> Result<(), String> {
    self.set_video(hash, "error", frame_count, &[], Some(error))
  }

  /// Store freshly computed attribute aggregates (setPersonsAttributes;
  /// persons not listed keep theirs).
  pub fn set_persons_attributes(
    &mut self,
    results: &[(String, Value)],
  ) -> Result<(), String> {
    let mut changed = false;
    if let Some(persons) = self.index.get_mut("persons").and_then(Value::as_array_mut) {
      for person in persons.iter_mut() {
        let id = person
          .get("personId")
          .and_then(Value::as_str)
          .unwrap_or_default()
          .to_string();
        if let Some((_, attributes)) = results.iter().find(|(pid, _)| *pid == id) {
          person["attributes"] = attributes.clone();
          changed = true;
        }
      }
    }
    if changed {
      self.save_index()?;
    }
    Ok(())
  }

  /// Wipe all face data for a hub (FaceStore.reset in TS; used when the
  /// model pack changed and stored embeddings are incompatible).
  pub fn reset(faces_dir: &Path, model_id: &str, cluster_threshold: f64) -> FaceStore {
    for target in [
      faces_dir.join("index.json"),
      faces_dir.join("embeddings.bin"),
      faces_dir.join("aligned"),
      faces_dir.join("crops"),
    ] {
      let _ = if target.is_dir() {
        fs::remove_dir_all(&target)
      } else {
        fs::remove_file(&target)
      };
    }
    let store = FaceStore {
      faces_dir: faces_dir.to_path_buf(),
      index: empty_index(model_id, cluster_threshold),
      embeddings_stored: 0,
      model_mismatch: false,
    };
    let _ = store.save_index();
    store
  }
}

/// One face produced by a scan (ScannedFace in face-types.ts), carrying
/// its recognition embedding until the store appends it to
/// embeddings.bin and replaces it with an index.
pub struct ScannedFace {
  pub face_id: String,
  pub t: f64,
  pub bbox: [f64; 4],
  pub score: f64,
  pub quality: f64,
  pub embedding: Vec<f32>,
  pub group_id: i64,
  pub representative: bool,
}

fn now_millis() -> i64 {
  std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .map(|d| d.as_millis() as i64)
    .unwrap_or(0)
}

/// The payload for a hub: faces live in <asset folder>/faces.
pub fn hub_index_payload(asset_folder: &Path, settings: &Value) -> Value {
  index_payload(&asset_folder.join("faces"), settings)
}

/// The payload when no hub is open: no face data, without touching the disk.
pub fn empty_index_payload() -> Value {
  json!({
    "index": Value::Null,
    "modelMismatch": false,
    "stats": compute_stats(None),
    "looksLike": {},
    "personsByVideo": {}
  })
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::sync::atomic::{AtomicU64, Ordering};

  static COUNTER: AtomicU64 = AtomicU64::new(0);

  fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
      "vha-face-test-{}-{}-{tag}",
      std::process::id(),
      COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
  }

  fn settings(pack: &str) -> Value {
    let mut value = default_face_settings();
    value["modelPack"] = Value::String(pack.to_string());
    value
  }

  #[test]
  fn model_status_reports_missing_models() {
    let root = temp_dir("models-empty");
    let status = model_status_with(&settings("quality"), &root, None);
    assert_eq!(status["pack"], "quality");
    assert_eq!(status["modelId"], "buffalo_l-r50");
    assert_eq!(status["ready"], Value::Bool(false));
    assert_eq!(status["files"][0]["name"], "det_10g.onnx");
    assert_eq!(status["files"][1]["name"], "w600k_r50.onnx");
    assert_eq!(status["genderagePresent"], Value::Bool(false));
    assert_eq!(status["providerInfo"]["requested"], "auto");
    assert_eq!(status["providerInfo"]["effective"], Value::Null);
    fs::remove_dir_all(root).ok();
  }

  #[test]
  fn model_status_ready_and_genderage_borrowed_from_quality() {
    let root = temp_dir("models-ready");
    let light = root.join("light");
    fs::create_dir_all(&light).expect("mkdir light");
    fs::write(light.join("det_500m.onnx"), b"x").expect("det");
    fs::write(light.join("w600k_mbf.onnx"), b"x").expect("rec");
    let quality = root.join("quality");
    fs::create_dir_all(&quality).expect("mkdir quality");
    fs::write(quality.join("genderage.onnx"), b"x").expect("genderage");

    let status = model_status_with(&settings("light"), &root, None);
    assert_eq!(status["ready"], Value::Bool(true));
    assert_eq!(status["modelId"], "buffalo_sc-mbf");
    assert_eq!(status["genderagePresent"], Value::Bool(true));
    assert!(status["genderagePath"]
      .as_str()
      .expect("path")
      .replace('\\', "/")
      .ends_with("quality/genderage.onnx"));
    fs::remove_dir_all(root).ok();
  }

  #[test]
  fn deferred_set_video_does_not_touch_disk_until_flush() {
    let dir = temp_dir("faces-deferred");
    let mut store = FaceStore::load(&dir, "buffalo_l-r50", 0.5);
    store
      .set_video_deferred("hashA", "done", 1, &[], None)
      .expect("deferred store");
    assert!(!dir.join("index.json").exists(), "deferred write must not hit disk");
    store.flush_index().expect("flush");
    assert!(dir.join("index.json").exists(), "flush persists the index");
    fs::remove_dir_all(dir).ok();
  }

  #[test]
  fn collect_person_faces_returns_only_that_persons_faces_with_video_hash() {
    let index = sample_index("buffalo_l-r50");
    let faces = collect_person_faces(&index, "p000001");
    assert_eq!(faces.len(), 2);
    assert_eq!(faces[0]["faceId"], "hashA-0000");
    assert_eq!(faces[0]["videoHash"], "hashA");
    assert_eq!(faces[1]["faceId"], "hashA-0001");
    assert!(collect_person_faces(&index, "p999999").is_empty());
  }

  #[test]
  fn excluded_faces_are_skipped_by_slim_stats_and_flagged_in_person_faces() {
    let mut index = sample_index("buffalo_l-r50");
    index["excludedFaces"] = json!(["hashA-0000"]);
    // slim payload: group 0 keeps only the non-excluded face
    let slim = slim_index(&index);
    let groups = &slim["videos"]["hashA"]["groups"];
    assert_eq!(groups[0]["faceCount"], 1);
    assert_eq!(groups[0]["personId"], "p000001");
    // stats: 3 faces - 1 excluded = 2
    let stats = compute_stats(Some(&index));
    assert_eq!(stats["totalFaces"], 2);
    // person faces: both faces listed, the excluded one flagged
    let faces = collect_person_faces(&index, "p000001");
    assert_eq!(faces.len(), 2);
    assert_eq!(faces[0]["excluded"], true);
    assert!(faces[1].get("excluded").is_none());
  }

  #[test]
  fn set_face_excluded_in_index_toggles_and_validates_existence() {
    let mut index = sample_index("buffalo_l-r50");
    assert!(set_face_excluded_in_index(&mut index, "hashA-0000", true));
    assert_eq!(index["excludedFaces"], json!(["hashA-0000"]));
    assert!(!set_face_excluded_in_index(&mut index, "hashA-0000", true), "idempotent");
    assert!(set_face_excluded_in_index(&mut index, "hashA-0000", false));
    assert!(index.get("excludedFaces").is_none(), "empty list is removed");
    assert!(!set_face_excluded_in_index(&mut index, "nope-9999", true));
  }

  #[test]
  fn read_embedding_missing_file_is_an_error() {
    let dir = temp_dir("faces-no-embeddings");
    let store = FaceStore::load(&dir, "buffalo_l-r50", 0.5);
    assert!(store.read_embedding(0).is_err());
    assert!(store.read_embedding(-1).is_err());
    fs::remove_dir_all(dir).ok();
  }

  #[test]
  fn recluster_with_missing_embeddings_preserves_the_index() {
    let dir = temp_dir("faces-recluster-missing-bin");
    let index = json!({
      "version": 1,
      "modelId": "buffalo_l-r50",
      "clusterThreshold": 0.5,
      "nextPersonSeq": 2,
      "videos": {
        "hashA": { "status": "done", "scannedAt": 1, "frameCount": 1, "faces": [
          { "faceId": "hashA-0000", "groupId": 0, "personId": "p000001",
            "embeddingIdx": 0, "quality": 0.9, "representative": true }
        ] }
      },
      "persons": [
        { "personId": "p000001", "name": "Alice",
          "representativeFaceId": "hashA-0000", "videoHashes": ["hashA"],
          "faceCount": 1, "hidden": false }
      ]
    });
    fs::write(dir.join("index.json"), index.to_string()).expect("write index");
    let mut store = FaceStore::load(&dir, "buffalo_l-r50", 0.5);
    // embeddings.bin does not exist: re-clustering must fail, not
    // silently rebuild persons from zero vectors.
    assert!(store.recluster(0.5).is_err());
    let on_disk: Value =
      serde_json::from_str(&fs::read_to_string(dir.join("index.json")).expect("read index"))
        .expect("parse index");
    assert_eq!(on_disk["persons"][0]["name"], "Alice");
    assert_eq!(on_disk["videos"]["hashA"]["faces"][0]["personId"], "p000001");
    fs::remove_dir_all(dir).ok();
  }

  #[test]
  fn appending_embeddings_truncates_a_torn_tail() {
    let dir = temp_dir("faces-torn-tail");
    // Two whole records plus half a record, as an interrupted append
    // would leave them.
    let mut bin = vec![0u8; EMBEDDING_BYTES * 2];
    bin.extend_from_slice(&[1u8; EMBEDDING_BYTES / 2]);
    fs::write(dir.join("embeddings.bin"), &bin).expect("write bin");

    let mut store = FaceStore::load(&dir, "buffalo_l-r50", 0.5);
    let embedding: Vec<f32> = (0..EMBEDDING_DIM).map(|i| i as f32 / 512.0).collect();
    let face = ScannedFace {
      face_id: "h-0000".into(),
      t: 0.0,
      bbox: [0.0; 4],
      score: 0.9,
      quality: 0.9,
      embedding: embedding.clone(),
      group_id: 0,
      representative: true,
    };
    store.set_video("h", "done", 1, &[face], None).expect("set video");

    // The new record sits right after the two whole records and reads
    // back intact; the torn tail is gone.
    assert_eq!(store.read_embedding(2).expect("read appended"), embedding);
    assert_eq!(
      fs::metadata(dir.join("embeddings.bin")).expect("stat").len(),
      (3 * EMBEDDING_BYTES) as u64
    );
    fs::remove_dir_all(dir).ok();
  }

  #[test]
  fn payload_for_hub_without_face_data() {
    let dir = temp_dir("faces-empty");
    let payload = index_payload(&dir, &settings("quality"));
    assert_eq!(payload["index"], Value::Null);
    assert_eq!(payload["modelMismatch"], Value::Bool(false));
    assert_eq!(payload["stats"]["totalPersons"], 0);
    assert!(payload.get("personsByVideo").is_none(), "slim payload drops the derived map");
    fs::remove_dir_all(dir).ok();
  }

  fn sample_index(model_id: &str) -> Value {
    json!({
      "version": 1,
      "modelId": model_id,
      "clusterThreshold": 0.5,
      "videos": {
        "hashA": {
          "status": "done",
          "scannedAt": 1,
          "frameCount": 10,
          "faces": [
            { "faceId": "hashA-0000", "groupId": 0, "personId": "p000001" },
            { "faceId": "hashA-0001", "groupId": 0, "personId": "p000001" },
            { "faceId": "hashA-0002", "groupId": 1 }
          ]
        },
        "hashB": { "status": "error", "scannedAt": 1, "frameCount": 0, "faces": [], "error": "x" },
        "hashC": { "status": "none", "scannedAt": 1, "frameCount": 5, "faces": [] }
      },
      "persons": [
        { "personId": "p000001", "name": "", "representativeFaceId": "hashA-0000",
          "videoHashes": ["hashA"], "faceCount": 2, "hidden": false }
      ],
      "nextPersonSeq": 2
    })
  }

  #[test]
  fn payload_computes_stats_and_slim_groups() {
    let dir = temp_dir("faces-sample");
    fs::write(dir.join("index.json"), sample_index("buffalo_l-r50").to_string())
      .expect("write index");
    let payload = index_payload(&dir, &settings("quality"));
    assert_eq!(payload["modelMismatch"], Value::Bool(false));
    assert_eq!(payload["stats"]["scannedVideos"], 2);
    assert_eq!(payload["stats"]["videosWithFaces"], 1);
    assert_eq!(payload["stats"]["totalFaces"], 3);
    assert_eq!(payload["stats"]["totalGroups"], 2);
    assert_eq!(payload["stats"]["totalPersons"], 1);
    // Slim videos carry group summaries, not face records.
    let groups = &payload["index"]["videos"]["hashA"]["groups"];
    assert_eq!(groups.as_array().map(Vec::len), Some(2));
    assert_eq!(groups[0]["personId"], "p000001");
    assert_eq!(groups[0]["faceCount"], 2);
    assert_eq!(groups[1]["personId"], "");
    assert!(payload["index"]["videos"]["hashA"].get("faces").is_none());
    assert!(payload.get("personsByVideo").is_none());
    fs::remove_dir_all(dir).ok();
  }

  #[test]
  fn payload_flags_model_mismatch_and_suppresses_derived_data() {
    let dir = temp_dir("faces-mismatch");
    fs::write(dir.join("index.json"), sample_index("buffalo_sc-mbf").to_string())
      .expect("write index");
    let payload = index_payload(&dir, &settings("quality"));
    assert_eq!(payload["modelMismatch"], Value::Bool(true));
    assert_eq!(payload["stats"]["totalPersons"], 0);
    assert!(payload.get("personsByVideo").is_none());
    // The stored index itself is still reported, like the Electron store.
    assert_eq!(payload["index"]["modelId"], "buffalo_sc-mbf");
    fs::remove_dir_all(dir).ok();
  }

  #[test]
  fn settings_defaults_fill_missing_keys_and_keep_saved_values() {
    let saved = json!({ "enabled": true, "modelPack": "lvface" });
    let merged = face_settings_with_defaults(Some(&saved));
    assert_eq!(merged["enabled"], Value::Bool(true));
    assert_eq!(merged["modelPack"], "lvface");
    assert_eq!(merged["clusterThreshold"], 0.5);
    assert_eq!(merged["provider"], "auto");
  }

  fn embedding_512(overrides: &[(usize, f32)]) -> Vec<f32> {
    let mut vector = vec![0.0f32; EMBEDDING_DIM];
    for (dim, value) in overrides {
      vector[*dim] = *value;
    }
    vector
  }

  /// A one-video hub where Bob owns group 0 and groups 1/2 are
  /// unassigned: group 1 is close to Bob, group 2 orthogonal to him.
  fn batch_index() -> Value {
    json!({
      "version": 1, "modelId": "buffalo_l-r50", "clusterThreshold": 0.5,
      "videos": {
        "vidA": { "status": "done", "scannedAt": 1, "frameCount": 10, "faces": [
          { "faceId": "a-0", "groupId": 0, "personId": "p000001",
            "embeddingIdx": 0, "quality": 0.9, "representative": true },
          { "faceId": "a-1", "groupId": 1,
            "embeddingIdx": 1, "quality": 0.8, "representative": true },
          { "faceId": "a-2", "groupId": 2,
            "embeddingIdx": 2, "quality": 0.7, "representative": true }
        ]}
      },
      "persons": [
        { "personId": "p000001", "name": "Bob", "representativeFaceId": "a-0",
          "videoHashes": ["vidA"], "faceCount": 1, "hidden": false }
      ],
      "nextPersonSeq": 2
    })
  }

  fn write_batch_hub(dir: &Path) -> FaceStore {
    let mut bin = Vec::new();
    for vector in [
      embedding_512(&[(0, 1.0)]),
      embedding_512(&[(0, 0.9), (1, 0.1)]),
      embedding_512(&[(1, 1.0)]),
    ] {
      for value in &vector {
        bin.extend_from_slice(&value.to_le_bytes());
      }
    }
    fs::write(dir.join("embeddings.bin"), bin).expect("embeddings");
    fs::write(dir.join("index.json"), batch_index().to_string()).expect("index");
    FaceStore::load(dir, "buffalo_l-r50", 0.5)
  }

  #[test]
  fn read_embeddings_reads_a_set_in_one_pass() {
    let dir = temp_dir("faces-read-many");
    let store = write_batch_hub(&dir);
    let read = store.read_embeddings(&[2, 0, 2, -1]).expect("read");
    assert_eq!(read.len(), 2, "duplicates and negatives are skipped");
    assert_eq!(read[&0], embedding_512(&[(0, 1.0)]));
    assert_eq!(read[&2], embedding_512(&[(1, 1.0)]));
    // No indices: no file access at all, even without embeddings.bin.
    let empty_dir = temp_dir("faces-read-many-empty");
    let empty = FaceStore::load(&empty_dir, "buffalo_l-r50", 0.5);
    assert!(empty.read_embeddings(&[]).expect("empty").is_empty());
    assert!(empty.read_embeddings(&[0]).is_err());
    fs::remove_dir_all(dir).ok();
    fs::remove_dir_all(empty_dir).ok();
  }

  #[test]
  fn payload_looks_like_lists_similar_persons_for_unassigned_groups() {
    let dir = temp_dir("faces-looks-like");
    let store = write_batch_hub(&dir);
    let payload = store.payload();
    let candidates = payload["looksLike"]["vidA#1"]
      .as_array()
      .expect("group 1 looks like Bob");
    assert_eq!(candidates[0]["personId"], "p000001");
    // dot([0.9, 0.1], [1, 0]) = 0.9 on the raw (test) vectors.
    assert!((candidates[0]["similarity"].as_f64().unwrap() - 0.9).abs() < 1e-6);
    // Orthogonal group below the floor: no chip.
    assert!(payload["looksLike"].get("vidA#2").is_none());
    // Mismatched store reports no candidates.
    let mismatch = FaceStore::load(&dir, "buffalo_sc-mbf", 0.5);
    assert!(mismatch.model_mismatch);
    assert_eq!(mismatch.payload()["looksLike"], json!({}));
    fs::remove_dir_all(dir).ok();
  }

  #[test]
  fn assign_groups_moves_matched_group_and_keeps_pins() {
    let dir = temp_dir("faces-batch-assign");
    let mut store = write_batch_hub(&dir);
    let applied = store
      .assign_groups(&[("vidA#1".to_string(), "p000001".to_string())])
      .expect("assign");
    assert_eq!(applied, 1);
    // The group's faces now belong to Bob (re-clustered under the pin).
    let faces = collect_person_faces(store.index(), "p000001");
    assert!(faces.iter().any(|face| face["faceId"] == "a-1"));
    assert_eq!(store.index()["manualGroups"]["vidA#1"], "p000001");
    // Idempotent-ish: an unknown group is rejected, nothing applied.
    assert_eq!(
      store
        .assign_groups(&[("missing#0".to_string(), "p000001".to_string())])
        .expect("no-op"),
      0
    );
    fs::remove_dir_all(dir).ok();
  }

  #[test]
  fn learn_cast_references_repairs_and_counts() {
    let dir = temp_dir("faces-batch-learn");
    let mut store = write_batch_hub(&dir);
    // Break the representative: learn must pin the best face again.
    store.index["persons"][0]["representativeFaceId"] = json!("");
    let (learned, repaired) = store.learn_cast_references().expect("learn");
    assert_eq!(repaired, 1);
    assert_eq!(learned, 1);
    assert_eq!(store.index()["persons"][0]["representativeFaceId"], "a-0");
    assert_eq!(store.index()["manualRepFaces"]["p000001"], "a-0");
    // Second run: nothing left to repair, reference still readable.
    let (learned, repaired) = store.learn_cast_references().expect("learn again");
    assert_eq!(repaired, 0);
    assert_eq!(learned, 1);
    fs::remove_dir_all(dir).ok();
  }

  /// The Phase B op sequence, with the same synthetic hub used to
  /// cross-check this port against the TypeScript FaceStore (the final
  /// saved index.json was equal in value to the TS result).
  #[test]
  fn store_clustering_and_edits_match_typescript() {
    fn embedding(overrides: &[(usize, f64)]) -> Vec<f32> {
      let mut v = vec![0.02f64; 512];
      for (dim, value) in overrides {
        v[*dim] = *value;
      }
      let norm = v.iter().map(|x| x * x).sum::<f64>().sqrt();
      v.iter().map(|x| (x / norm) as f32).collect()
    }
    let embeddings = vec![
      embedding(&[(0, 1.0), (1, 0.08)]),
      embedding(&[(0, 1.0), (1, 0.12), (3, 0.05)]),
      embedding(&[(1, 1.0), (0, 0.06)]),
      embedding(&[(0, 1.0), (2, 0.09)]),
      embedding(&[(2, 1.0), (0, 0.04)]),
      embedding(&[(1, 1.0), (2, 0.07)]),
      embedding(&[(0, 1.0), (1, 0.05), (2, 0.03)]),
    ];
    fn face(face_id: &str, emb: usize, group: i64, rep: bool, quality: f64) -> Value {
      json!({
        "faceId": face_id, "t": 1, "bbox": [0.1, 0.1, 0.2, 0.2], "score": 0.99,
        "quality": quality, "embeddingIdx": emb, "groupId": group, "representative": rep
      })
    }
    let root = temp_dir("faces-phase-b");
    let faces_dir = root.join("faces");
    fs::create_dir_all(&faces_dir).expect("faces dir");
    let mut bin = Vec::new();
    for vector in &embeddings {
      for value in vector {
        bin.extend_from_slice(&value.to_le_bytes());
      }
    }
    fs::write(faces_dir.join("embeddings.bin"), bin).expect("embeddings");
    let index = json!({
      "version": 1, "modelId": "buffalo_l-r50", "clusterThreshold": 0.5,
      "videos": {
        "vidA": { "status": "done", "scannedAt": 1, "frameCount": 10, "faces": [
          face("vidA-0000", 0, 0, true, 0.95),
          face("vidA-0001", 1, 0, false, 0.80),
          face("vidA-0002", 2, 1, true, 0.90)
        ]},
        "vidB": { "status": "done", "scannedAt": 1, "frameCount": 8, "faces": [
          face("vidB-0000", 3, 0, true, 0.92),
          face("vidB-0001", 4, 1, true, 0.85)
        ]},
        "vidC": { "status": "done", "scannedAt": 1, "frameCount": 6, "faces": [
          face("vidC-0000", 5, 0, true, 0.88),
          face("vidC-0001", 6, 1, true, 0.86)
        ]}
      },
      "persons": [], "nextPersonSeq": 1
    });
    fs::write(
      faces_dir.join("index.json"),
      serde_json::to_string(&index).expect("serialize"),
    )
    .expect("index");

    let mut store = FaceStore::load(&faces_dir, "buffalo_l-r50", 0.5);
    store.recluster(0.5).expect("recluster");
    let summary = |store: &FaceStore| -> Vec<(String, String, bool, String, i64)> {
      store.payload()["index"]["persons"]
        .as_array()
        .expect("persons")
        .iter()
        .map(|p| {
          (
            p["personId"].as_str().unwrap_or_default().to_string(),
            p["name"].as_str().unwrap_or_default().to_string(),
            p["hidden"].as_bool().unwrap_or(false),
            p["representativeFaceId"]
              .as_str()
              .unwrap_or_default()
              .to_string(),
            p["faceCount"].as_i64().unwrap_or(0),
          )
        })
        .collect()
    };
    assert_eq!(
      summary(&store),
      vec![
        ("p000001".into(), "".into(), false, "vidA-0000".into(), 4),
        ("p000002".into(), "".into(), false, "vidA-0002".into(), 2),
        ("p000003".into(), "".into(), false, "vidB-0001".into(), 1),
      ]
    );

    assert!(store.rename_person("p000001", "Alice"));
    assert!(store.set_person_hidden("p000002", true));
    store.recluster(0.5).expect("recluster after edits");
    // IDs, the name, and the hidden flag survive re-clustering.
    assert_eq!(summary(&store)[0].1, "Alice");
    assert!(summary(&store)[1].2);

    assert_eq!(
      store
        .merge_persons(vec!["p000001".to_string(), "p000003".to_string()])
        .expect("merge"),
      Some("p000001".to_string())
    );
    assert_eq!(
      store
        .split_person("p000002", vec!["vidC#0".to_string()])
        .expect("split"),
      Some("p000004".to_string())
    );
    assert!(
      store
        .move_groups(vec!["vidB#0".to_string()], None)
        .expect("move")
    );
    assert!(
      store
        .set_person_representative("p000001", "vidA-0001")
        .expect("representative")
    );
    assert_eq!(
      summary(&store),
      vec![
        ("p000001".into(), "Alice".into(), false, "vidA-0001".into(), 4),
        ("p000002".into(), "".into(), true, "vidA-0002".into(), 1),
        ("p000004".into(), "".into(), false, "vidC-0000".into(), 1),
      ]
    );
    // Pin state lives in the stored index (the IPC payload is slimmed).
    let index = store.index();
    assert_eq!(index["manualUnassigned"], json!(["vidB#0"]));
    assert_eq!(index["manualRepFaces"]["p000001"], json!("vidA-0001"));
    let vid_b0 = &index["videos"]["vidB"]["faces"][0];
    assert!(vid_b0.get("personId").is_none(), "moved group is unassigned");
    // The slim payload summarizes vidB#0 as an unassigned group.
    let payload = store.payload();
    let slim_groups = &payload["index"]["videos"]["vidB"]["groups"];
    assert_eq!(slim_groups[0]["personId"], "");
    assert_eq!(slim_groups[0]["groupId"], 0);

    // A mismatched store refuses pin edits but still allows renames,
    // exactly like the TS store (assertWritable is not called there).
    let mut mismatched = FaceStore::load(&faces_dir, "buffalo_sc-mbf", 0.5);
    assert!(mismatched.model_mismatch);
    assert!(mismatched
      .merge_persons(vec!["p000001".to_string(), "p000002".to_string()])
      .is_err());
    assert!(mismatched.rename_person("p000001", "Alicia"));
    fs::remove_dir_all(&root).ok();
  }
}
