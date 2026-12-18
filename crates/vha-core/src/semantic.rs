//! Semantic search sidecar storage and similarity math.
//!
//! Embeddings are stored per media file under
//! `<asset_dir>/semantic/<hash>.json`, next to the other derived
//! artifacts (`transcripts/`, `faces/`, `thumbnails/`, ...). The hash is
//! sanitized by the same rule as transcript sidecars so a crafted hash
//! cannot escape the semantic directory.

use std::{
  collections::HashMap,
  fs,
  io::ErrorKind,
  path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

use crate::transcript::safe_hash;

/// One stored embedding for a media file.
#[derive(Clone, Debug, PartialEq)]
pub struct SemanticEntry {
  pub model: String,
  pub dim: usize,
  pub vector: Vec<f32>,
  pub created_at: u64,
}

impl SemanticEntry {
  fn to_value(&self) -> Value {
    json!({
      "model": self.model,
      "dim": self.dim,
      "vector": self.vector,
      "createdAt": self.created_at,
    })
  }

  fn from_value(value: &Value) -> Result<Self, String> {
    let object = value
      .as_object()
      .ok_or_else(|| "semantic entry must be a JSON object".to_string())?;
    let vector = object
      .get("vector")
      .and_then(Value::as_array)
      .ok_or_else(|| "semantic entry vector must be an array".to_string())?
      .iter()
      .map(|item| {
        item
          .as_f64()
          .map(|number| number as f32)
          .ok_or_else(|| "semantic entry vector entries must be numbers".to_string())
      })
      .collect::<Result<Vec<_>, _>>()?;
    Ok(Self {
      model: string_field(object, "model"),
      dim: object
        .get("dim")
        .and_then(Value::as_u64)
        .and_then(|dim| usize::try_from(dim).ok())
        .unwrap_or(vector.len()),
      vector,
      created_at: object.get("createdAt").and_then(Value::as_u64).unwrap_or(0),
    })
  }
}

fn string_field(object: &Map<String, Value>, key: &str) -> String {
  object
    .get(key)
    .and_then(Value::as_str)
    .unwrap_or_default()
    .to_string()
}

/// Directory holding the semantic sidecars for `asset_dir`.
pub fn semantic_dir(asset_dir: &Path) -> PathBuf {
  asset_dir.join("semantic")
}

/// `<asset_dir>/semantic/<hash>.json`, with every character of `hash`
/// outside `[A-Za-z0-9_-]` replaced by `.` so path traversal cannot
/// escape the directory.
pub fn entry_path(asset_dir: &Path, hash: &str) -> PathBuf {
  semantic_dir(asset_dir).join(format!("{}.json", safe_hash(hash)))
}

/// Load the embedding for `hash`, or `None` when no sidecar exists.
pub fn load_entry(asset_dir: &Path, hash: &str) -> Result<Option<SemanticEntry>, String> {
  let path = entry_path(asset_dir, hash);
  let bytes = match fs::read(&path) {
    Ok(bytes) => bytes,
    Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
    Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
  };
  let value: Value = serde_json::from_slice(&bytes)
    .map_err(|error| format!("cannot parse {}: {error}", path.display()))?;
  SemanticEntry::from_value(&value).map(Some)
}

/// Save `entry` for `hash` by writing `<hash>.tmp` and renaming it over
/// the destination.
pub fn save_entry(asset_dir: &Path, hash: &str, entry: &SemanticEntry) -> Result<(), String> {
  let path = entry_path(asset_dir, hash);
  let parent = path
    .parent()
    .ok_or_else(|| format!("cannot determine parent of {}", path.display()))?;
  fs::create_dir_all(parent)
    .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
  let tmp = path.with_extension("tmp");
  let bytes = serde_json::to_vec_pretty(&entry.to_value())
    .map_err(|error| format!("cannot serialize semantic entry {hash}: {error}"))?;
  fs::write(&tmp, &bytes).map_err(|error| format!("cannot write {}: {error}", tmp.display()))?;
  fs::rename(&tmp, &path).map_err(|error| {
    let _ = fs::remove_file(&tmp);
    format!("cannot replace {}: {error}", path.display())
  })
}

/// Map every readable semantic sidecar to its entry. Corrupt files are
/// reported on stderr and skipped; a missing directory yields an empty
/// index.
pub fn build_index(asset_dir: &Path) -> Result<HashMap<String, SemanticEntry>, String> {
  let dir = semantic_dir(asset_dir);
  let entries = match fs::read_dir(&dir) {
    Ok(entries) => entries,
    Err(error) if error.kind() == ErrorKind::NotFound => return Ok(HashMap::new()),
    Err(error) => return Err(format!("cannot read {}: {error}", dir.display())),
  };
  let mut index = HashMap::new();
  for entry in entries {
    let path = match entry {
      Ok(entry) => entry.path(),
      Err(error) => {
        eprintln!("skipping semantic entry in {}: {error}", dir.display());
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
    match read_entry(&path) {
      Ok(entry) => {
        index.insert(hash.to_string(), entry);
      }
      Err(error) => eprintln!("skipping semantic entry {}: {error}", path.display()),
    }
  }
  Ok(index)
}

fn read_entry(path: &Path) -> Result<SemanticEntry, String> {
  let bytes = fs::read(path).map_err(|error| format!("cannot read: {error}"))?;
  let value: Value =
    serde_json::from_slice(&bytes).map_err(|error| format!("invalid JSON: {error}"))?;
  SemanticEntry::from_value(&value)
}

/// Scale `vector` to unit L2 length in place and return the original
/// norm. A zero-length or non-finite vector is left unchanged and
/// yields `0`.
pub fn normalize(vector: &mut [f32]) -> f32 {
  let norm = vector
    .iter()
    .map(|value| (*value as f64) * (*value as f64))
    .sum::<f64>()
    .sqrt();
  if norm == 0.0 || !norm.is_finite() {
    return 0.0;
  }
  for value in vector.iter_mut() {
    *value = (*value as f64 / norm) as f32;
  }
  norm as f32
}

/// Keep the first `dim` dimensions (clamped to the vector length) and
/// renormalize the result.
pub fn truncate_mrl(vector: &[f32], dim: usize) -> Vec<f32> {
  let mut truncated = vector[..dim.min(vector.len())].to_vec();
  normalize(&mut truncated);
  truncated
}

/// Cosine similarity between `a` and `b`, computed in `f64`. Mismatched
/// lengths and non-finite inputs yield `0`.
pub fn cosine(a: &[f32], b: &[f32]) -> f64 {
  if a.len() != b.len() {
    return 0.0;
  }
  let (mut dot, mut norm_a, mut norm_b) = (0.0f64, 0.0f64, 0.0f64);
  for (x, y) in a.iter().zip(b) {
    let x = *x as f64;
    let y = *y as f64;
    dot += x * y;
    norm_a += x * x;
    norm_b += y * y;
  }
  let denominator = norm_a.sqrt() * norm_b.sqrt();
  if denominator == 0.0 || !denominator.is_finite() || !dot.is_finite() {
    return 0.0;
  }
  let similarity = dot / denominator;
  if similarity.is_finite() { similarity } else { 0.0 }
}

/// Best `k` entries by descending cosine similarity to `query`. Ties
/// are ordered by hash so the result is deterministic; entries whose
/// vector length differs from the query are skipped.
pub fn top_k(
  query: &[f32],
  index: &HashMap<String, SemanticEntry>,
  k: usize,
) -> Vec<(String, f64)> {
  let mut scored: Vec<(String, f64)> = index
    .iter()
    .filter(|(_, entry)| entry.vector.len() == query.len())
    .map(|(hash, entry)| (hash.clone(), cosine(query, &entry.vector)))
    .collect();
  scored.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
  scored.truncate(k);
  scored
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::path::Component;

  fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vha-semantic-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
  }

  fn entry(vector: Vec<f32>) -> SemanticEntry {
    SemanticEntry {
      model: "test-model".to_string(),
      dim: vector.len(),
      vector,
      created_at: 1_766_000_000,
    }
  }

  fn assert_close(actual: &[f32], expected: &[f32]) {
    assert_eq!(actual.len(), expected.len(), "length");
    for (a, e) in actual.iter().zip(expected) {
      assert!((a - e).abs() < 1e-6, "{actual:?} != {expected:?}");
    }
  }

  #[test]
  fn normalize_scales_to_unit_length() {
    let mut vector = vec![3.0, 4.0];
    assert!((normalize(&mut vector) - 5.0).abs() < 1e-6);
    assert_close(&vector, &[0.6, 0.8]);
  }

  #[test]
  fn normalize_leaves_zero_vector_alone() {
    let mut vector = vec![0.0; 4];
    assert_eq!(normalize(&mut vector), 0.0);
    assert_eq!(vector, vec![0.0; 4]);
  }

  #[test]
  fn normalize_leaves_nan_vector_alone() {
    let mut vector = vec![f32::NAN, 1.0];
    assert_eq!(normalize(&mut vector), 0.0);
    assert!(vector[0].is_nan());
    assert_eq!(vector[1], 1.0);
  }

  #[test]
  fn truncate_mrl_keeps_prefix_and_renormalizes() {
    assert_close(&truncate_mrl(&[3.0, 4.0, 12.0], 2), &[0.6, 0.8]);
  }

  #[test]
  fn truncate_mrl_clamps_dim() {
    assert!(truncate_mrl(&[3.0, 4.0], 0).is_empty());
    assert_close(&truncate_mrl(&[3.0, 4.0], 9), &[0.6, 0.8]);
  }

  #[test]
  fn cosine_handles_geometry() {
    assert!((cosine(&[1.0, 0.0], &[2.0, 0.0]) - 1.0).abs() < 1e-9);
    assert_eq!(cosine(&[1.0, 0.0], &[0.0, 1.0]), 0.0);
    assert!((cosine(&[1.0, 0.0], &[-1.0, 0.0]) + 1.0).abs() < 1e-9);
  }

  #[test]
  fn cosine_rejects_mismatch_and_non_finite() {
    assert_eq!(cosine(&[1.0, 2.0], &[1.0]), 0.0);
    assert_eq!(cosine(&[f32::NAN, 1.0], &[1.0, 1.0]), 0.0);
    assert_eq!(cosine(&[f32::INFINITY], &[1.0]), 0.0);
    assert_eq!(cosine(&[], &[]), 0.0);
  }

  #[test]
  fn top_k_orders_scores_and_breaks_ties_by_hash() {
    let mut index = HashMap::new();
    index.insert("b".to_string(), entry(vec![1.0, 0.0]));
    index.insert("a".to_string(), entry(vec![1.0, 0.0]));
    index.insert("c".to_string(), entry(vec![0.0, 1.0]));
    index.insert("wrong-dim".to_string(), entry(vec![1.0, 0.0, 0.0]));

    let ranked = top_k(&[1.0, 0.0], &index, 10);
    let hashes: Vec<&str> = ranked.iter().map(|(hash, _)| hash.as_str()).collect();
    assert_eq!(hashes, vec!["a", "b", "c"]);
    assert!((ranked[0].1 - 1.0).abs() < 1e-9);
    assert_eq!(ranked[2].1, 0.0);
  }

  #[test]
  fn top_k_truncates_to_k() {
    let mut index = HashMap::new();
    index.insert("a".to_string(), entry(vec![1.0, 0.0]));
    index.insert("b".to_string(), entry(vec![0.5, 0.5]));
    index.insert("c".to_string(), entry(vec![0.0, 1.0]));

    assert_eq!(top_k(&[1.0, 0.0], &index, 2).len(), 2);
    assert!(top_k(&[1.0, 0.0], &index, 0).is_empty());
    assert_eq!(top_k(&[1.0, 0.0], &index, 99).len(), 3);
  }

  #[test]
  fn save_and_load_round_trip_japanese_model() {
    let dir = temp_dir("round-trip");
    let data = SemanticEntry {
      model: "日本語埋め込みモデル".to_string(),
      dim: 3,
      vector: vec![0.25, -0.5, 0.75],
      created_at: 1_766_000_000,
    };
    save_entry(&dir, "abc123", &data).expect("save");
    assert_eq!(load_entry(&dir, "abc123").expect("load"), Some(data));

    let raw = fs::read_to_string(entry_path(&dir, "abc123")).expect("read raw");
    let value: Value = serde_json::from_str(&raw).expect("parse raw");
    assert!(value.get("createdAt").is_some());
    assert!(value.get("created_at").is_none());

    let names: Vec<String> = fs::read_dir(semantic_dir(&dir))
      .expect("read semantic dir")
      .map(|entry| entry.expect("entry").file_name().to_string_lossy().to_string())
      .collect();
    assert_eq!(names, vec!["abc123.json".to_string()], "no .tmp left behind");
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn load_missing_entry_returns_none() {
    let dir = temp_dir("missing");
    assert_eq!(load_entry(&dir, "does-not-exist"), Ok(None));
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn load_broken_json_is_err() {
    let dir = temp_dir("broken-load");
    let path = entry_path(&dir, "bad");
    fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    fs::write(&path, b"{ not json").expect("write");
    assert!(load_entry(&dir, "bad").is_err());

    fs::write(&path, b"[1, 2, 3]").expect("write");
    assert!(load_entry(&dir, "bad").is_err(), "non-object is Err");
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn build_index_skips_broken_files() {
    let dir = temp_dir("index");
    save_entry(&dir, "good", &entry(vec![1.0, 0.0])).expect("save good");
    fs::write(semantic_dir(&dir).join("bad.json"), b"not json").expect("write bad");
    fs::write(semantic_dir(&dir).join("leftover.tmp"), b"{}").expect("write tmp");

    let index = build_index(&dir).expect("index");
    assert_eq!(index.len(), 1);
    assert_eq!(
      index.get("good").map(|entry| entry.vector.clone()),
      Some(vec![1.0, 0.0])
    );
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn build_index_missing_directory_is_empty() {
    let dir = temp_dir("index-missing");
    fs::remove_dir_all(&dir).expect("remove");
    assert!(build_index(&dir).expect("index").is_empty());
  }

  #[test]
  fn entry_path_neutralizes_traversal() {
    let dir = Path::new("assets");
    let semantic = semantic_dir(dir);

    let path = entry_path(dir, "../../evil");
    assert_eq!(path.parent(), Some(semantic.as_path()));

    for hash in ["..", "..\\..\\evil", "a/b", "a:b", "a b", "C:\\temp\\x"] {
      let path = entry_path(dir, hash);
      assert_eq!(path.parent(), Some(semantic.as_path()), "hash={hash}");
      assert!(
        !path
          .components()
          .any(|component| matches!(component, Component::ParentDir)),
        "hash={hash} must not keep a parent-dir component"
      );
    }
  }
}
