//! AI tag sidecar storage and nearest-example classification.
//!
//! AI tags are stored per media file under
//! `<asset_dir>/ai-tags/<hash>.json`, next to the other derived
//! artifacts (`transcripts/`, `semantic/`, ...). The hub JSON is never
//! touched. The hash used for a file name is validated/sanitized by the
//! same rule as transcript sidecars so a crafted hash cannot escape the
//! ai-tags directory.
//!
//! Classification is a k-NN over the user's own manual tags: every
//! tagged media file contributes its embedding as an example of that
//! tag, and a new embedding is scored by the cosine to each tag's mean
//! example vector.

use std::{collections::HashMap, fs, io::ErrorKind, path::{Path, PathBuf}};

use serde_json::{Map, Value, json};

use crate::semantic::cosine;
use crate::transcript::safe_hash;

/// One AI-generated tag with its confidence score.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiTag {
  pub name: String,
  pub score: f64,
}

/// The JSON document saved for one media file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AiTagEntry {
  pub model: String,
  pub created_at: u64,
  pub tags: Vec<AiTag>,
  /// Tag names the user removed; they are never re-added by a scan.
  pub dismissed: Vec<String>,
}

impl AiTag {
  fn to_value(&self) -> Value {
    json!({ "name": self.name, "score": self.score })
  }

  fn from_object(object: &Map<String, Value>) -> Option<Self> {
    let name = object.get("name").and_then(Value::as_str)?;
    if name.is_empty() {
      return None;
    }
    Some(Self {
      name: name.to_string(),
      score: object.get("score").and_then(Value::as_f64).unwrap_or(0.0),
    })
  }
}

impl AiTagEntry {
  fn to_value(&self) -> Value {
    json!({
      "model": self.model,
      "createdAt": self.created_at,
      "tags": self.tags.iter().map(AiTag::to_value).collect::<Vec<_>>(),
      "dismissed": self.dismissed,
    })
  }

  fn from_value(value: &Value) -> Result<Self, String> {
    let object = value
      .as_object()
      .ok_or_else(|| "AI tag entry must be a JSON object".to_string())?;
    let tags = match object.get("tags") {
      Some(Value::Array(items)) => items
        .iter()
        .filter_map(Value::as_object)
        .filter_map(AiTag::from_object)
        .collect(),
      Some(_) => return Err("tags must be an array".to_string()),
      None => Vec::new(),
    };
    let dismissed = match object.get("dismissed") {
      Some(value) => strings(value, "dismissed")?,
      None => Vec::new(),
    };
    Ok(Self {
      model: string_field(object, "model"),
      created_at: object.get("createdAt").and_then(Value::as_u64).unwrap_or(0),
      tags,
      dismissed,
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

/// String entries of an array, skipping other types.
fn strings(value: &Value, field: &str) -> Result<Vec<String>, String> {
  value
    .as_array()
    .ok_or_else(|| format!("{field} must be an array"))
    .map(|items| {
      items
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
    })
}

/// Directory holding the AI tag sidecars for `asset_dir`.
pub fn ai_tags_dir(asset_dir: &Path) -> PathBuf {
  asset_dir.join("ai-tags")
}

/// `<asset_dir>/ai-tags/<hash>.json`, with every character of `hash`
/// outside `[A-Za-z0-9_-]` replaced by `.` so path traversal cannot
/// escape the directory.
pub fn ai_tag_path(asset_dir: &Path, hash: &str) -> PathBuf {
  ai_tags_dir(asset_dir).join(format!("{}.json", safe_hash(hash)))
}

/// Load the AI tags for `hash`, or `None` when no sidecar exists.
pub fn load_ai_tags(asset_dir: &Path, hash: &str) -> Result<Option<AiTagEntry>, String> {
  let path = ai_tag_path(asset_dir, hash);
  let bytes = match fs::read(&path) {
    Ok(bytes) => bytes,
    Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
    Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
  };
  let value: Value = serde_json::from_slice(&bytes)
    .map_err(|error| format!("cannot parse {}: {error}", path.display()))?;
  AiTagEntry::from_value(&value).map(Some)
}

/// Save `entry` for `hash` by writing `<hash>.tmp` and renaming it over
/// the destination.
pub fn save_ai_tags(asset_dir: &Path, hash: &str, entry: &AiTagEntry) -> Result<(), String> {
  let path = ai_tag_path(asset_dir, hash);
  let parent = path
    .parent()
    .ok_or_else(|| format!("cannot determine parent of {}", path.display()))?;
  fs::create_dir_all(parent)
    .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
  let tmp = path.with_extension("tmp");
  let bytes = serde_json::to_vec_pretty(&entry.to_value())
    .map_err(|error| format!("cannot serialize AI tags {hash}: {error}"))?;
  fs::write(&tmp, &bytes).map_err(|error| format!("cannot write {}: {error}", tmp.display()))?;
  fs::rename(&tmp, &path).map_err(|error| {
    let _ = fs::remove_file(&tmp);
    format!("cannot replace {}: {error}", path.display())
  })
}

/// Map every readable AI tag sidecar to its entry. Corrupt files are
/// reported on stderr and skipped; a missing directory yields an empty
/// index.
pub fn build_ai_tag_index(asset_dir: &Path) -> Result<HashMap<String, AiTagEntry>, String> {
  let dir = ai_tags_dir(asset_dir);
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
        eprintln!("skipping AI tag entry in {}: {error}", dir.display());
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
      Err(error) => eprintln!("skipping AI tag entry {}: {error}", path.display()),
    }
  }
  Ok(index)
}

fn read_entry(path: &Path) -> Result<AiTagEntry, String> {
  let bytes = fs::read(path).map_err(|error| format!("cannot read: {error}"))?;
  let value: Value =
    serde_json::from_slice(&bytes).map_err(|error| format!("invalid JSON: {error}"))?;
  AiTagEntry::from_value(&value)
}

/// Merge freshly classified `incoming` tags into `entry`: dismissed
/// names are dropped, names already present are kept once with the
/// higher score, and new names are appended.
pub fn merge_dismissed(entry: &mut AiTagEntry, incoming: Vec<AiTag>) {
  for tag in incoming {
    if entry.dismissed.contains(&tag.name) {
      continue;
    }
    match entry.tags.iter_mut().find(|existing| existing.name == tag.name) {
      Some(existing) => existing.score = existing.score.max(tag.score),
      None => entry.tags.push(tag),
    }
  }
}

/// Score each tag by the cosine between `embedding` and the mean of its
/// example vectors, keeping scores at or above `threshold`, highest
/// first (ties by tag name, so the order is deterministic).
///
/// Tags without examples are skipped, and so are examples whose length
/// differs from the query: a tag with no usable example never matches.
pub fn classify(
  embedding: &[f32],
  examples: &HashMap<String, Vec<Vec<f32>>>,
  threshold: f64,
) -> Vec<AiTag> {
  let mut scored: Vec<AiTag> = examples
    .iter()
    .filter_map(|(name, vectors)| {
      let usable: Vec<&Vec<f32>> = vectors
        .iter()
        .filter(|vector| vector.len() == embedding.len())
        .collect();
      if usable.is_empty() {
        return None;
      }
      let mut mean = vec![0.0f64; embedding.len()];
      for vector in &usable {
        for (sum, value) in mean.iter_mut().zip(vector.iter()) {
          *sum += *value as f64;
        }
      }
      let count = usable.len() as f64;
      let mean: Vec<f32> = mean.iter().map(|sum| (sum / count) as f32).collect();
      let score = cosine(embedding, &mean);
      (score >= threshold).then(|| AiTag {
        name: name.clone(),
        score,
      })
    })
    .collect();
  scored.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.name.cmp(&b.name)));
  scored
}

/// Collect example embeddings for each manual tag: every non-deleted
/// image with a stored embedding contributes that embedding to each of
/// its tags. Tag entries may be strings or `{name}`/`{tag}` objects; a
/// tag repeated on one image counts once.
pub fn examples_from_manual_tags(
  images: &[Value],
  embeddings: &HashMap<String, Vec<f32>>,
) -> HashMap<String, Vec<Vec<f32>>> {
  let mut examples: HashMap<String, Vec<Vec<f32>>> = HashMap::new();
  for image in images {
    let Some(object) = image.as_object() else {
      continue;
    };
    if object.get("deleted").and_then(Value::as_bool) == Some(true) {
      continue;
    }
    let Some(hash) = object.get("hash").and_then(Value::as_str) else {
      continue;
    };
    let Some(embedding) = embeddings.get(hash) else {
      continue;
    };
    let mut names: Vec<&str> = Vec::new();
    if let Some(tags) = object.get("tags").and_then(Value::as_array) {
      for tag in tags {
        let name = match tag {
          Value::String(text) => Some(text.as_str()),
          Value::Object(tag) => tag
            .get("name")
            .or_else(|| tag.get("tag"))
            .and_then(Value::as_str),
          _ => None,
        };
        if let Some(name) = name.filter(|name| !name.is_empty()) {
          if !names.contains(&name) {
            names.push(name);
          }
        }
      }
    }
    for name in names {
      examples
        .entry(name.to_string())
        .or_default()
        .push(embedding.clone());
    }
  }
  examples
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::path::Component;

  fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vha-ai-tags-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
  }

  fn sample() -> AiTagEntry {
    AiTagEntry {
      model: "テストモデル".to_string(),
      created_at: 1_766_000_000,
      tags: vec![
        AiTag { name: "海".to_string(), score: 0.875 },
        AiTag { name: "夕日".to_string(), score: 0.5 },
      ],
      dismissed: vec!["山".to_string()],
    }
  }

  #[test]
  fn save_and_load_round_trip_japanese() {
    let dir = temp_dir("round-trip");
    let data = sample();
    save_ai_tags(&dir, "abc123", &data).expect("save");
    assert_eq!(load_ai_tags(&dir, "abc123").expect("load"), Some(data.clone()));

    let mut updated = data;
    updated.tags[0].score = 0.9;
    save_ai_tags(&dir, "abc123", &updated).expect("overwrite");
    assert_eq!(load_ai_tags(&dir, "abc123").expect("load"), Some(updated));
    let names: Vec<String> = fs::read_dir(ai_tags_dir(&dir))
      .expect("read ai-tags dir")
      .map(|entry| entry.expect("entry").file_name().to_string_lossy().to_string())
      .collect();
    assert_eq!(names, vec!["abc123.json".to_string()], "no .tmp left behind");
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn saved_json_uses_camel_case_keys() {
    let dir = temp_dir("camel-case");
    save_ai_tags(&dir, "keys", &sample()).expect("save");
    let raw = fs::read_to_string(ai_tag_path(&dir, "keys")).expect("read raw");
    let value: Value = serde_json::from_str(&raw).expect("parse raw");
    assert!(value.get("createdAt").is_some());
    assert!(value.get("created_at").is_none());
    assert!(value["tags"][0].get("name").is_some());
    assert!(value["tags"][0].get("score").is_some());
    assert!(value.get("dismissed").is_some());
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn load_missing_hash_returns_none() {
    let dir = temp_dir("missing");
    assert_eq!(load_ai_tags(&dir, "does-not-exist"), Ok(None));
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn load_broken_json_is_err() {
    let dir = temp_dir("broken-load");
    let path = ai_tag_path(&dir, "bad");
    fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    fs::write(&path, b"{ not json").expect("write");
    assert!(load_ai_tags(&dir, "bad").is_err());

    fs::write(&path, b"[1, 2, 3]").expect("write");
    assert!(load_ai_tags(&dir, "bad").is_err(), "non-object is Err");

    fs::write(&path, br#"{ "tags": 5 }"#).expect("write");
    assert!(load_ai_tags(&dir, "bad").is_err(), "non-array tags is Err");
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn load_wrong_typed_fields_does_not_panic() {
    let dir = temp_dir("wrong-types");
    let path = ai_tag_path(&dir, "odd");
    fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    fs::write(
      &path,
      br#"{
        "model": 7,
        "createdAt": "yesterday",
        "tags": [null, 3, {"name": 1}, {"name": "ok", "score": "high"}],
        "dismissed": ["kept", 9, null]
      }"#,
    )
    .expect("write");
    let entry = load_ai_tags(&dir, "odd").expect("load").expect("some");
    assert_eq!(entry.model, "");
    assert_eq!(entry.created_at, 0);
    assert_eq!(
      entry.tags,
      vec![AiTag { name: "ok".to_string(), score: 0.0 }]
    );
    assert_eq!(entry.dismissed, vec!["kept".to_string()]);
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn build_ai_tag_index_skips_broken_files() {
    let dir = temp_dir("index");
    save_ai_tags(&dir, "good", &sample()).expect("save good");
    fs::write(ai_tags_dir(&dir).join("bad.json"), b"not json").expect("write bad");
    fs::write(ai_tags_dir(&dir).join("leftover.tmp"), b"{}").expect("write tmp");

    let index = build_ai_tag_index(&dir).expect("index");
    assert_eq!(index.len(), 1);
    assert_eq!(index.get("good"), Some(&sample()));
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn build_ai_tag_index_missing_directory_is_empty() {
    let dir = temp_dir("index-missing");
    fs::remove_dir_all(&dir).expect("remove");
    assert!(build_ai_tag_index(&dir).expect("index").is_empty());
  }

  #[test]
  fn ai_tag_path_neutralizes_traversal() {
    let dir = Path::new("assets");
    let ai_tags = ai_tags_dir(dir);

    let path = ai_tag_path(dir, "../../evil");
    assert_eq!(path.parent(), Some(ai_tags.as_path()));
    assert_eq!(
      path.file_name().map(|name| name.to_string_lossy().to_string()),
      Some("......evil.json".to_string())
    );

    for hash in ["..", "..\\..\\evil", "a/b", "a:b", "a b", "C:\\temp\\x"] {
      let path = ai_tag_path(dir, hash);
      assert_eq!(path.parent(), Some(ai_tags.as_path()), "hash={hash}");
      assert!(
        !path
          .components()
          .any(|component| matches!(component, Component::ParentDir)),
        "hash={hash} must not keep a parent-dir component"
      );
    }
  }

  #[test]
  fn dismissed_survives_round_trip_and_is_not_re_added() {
    let dir = temp_dir("dismissed");
    let entry = AiTagEntry {
      tags: vec![AiTag { name: "cat".to_string(), score: 0.4 }],
      dismissed: vec!["dog".to_string()],
      ..Default::default()
    };
    save_ai_tags(&dir, "h", &entry).expect("save");
    let mut loaded = load_ai_tags(&dir, "h").expect("load").expect("some");
    assert_eq!(loaded.dismissed, vec!["dog".to_string()]);

    merge_dismissed(
      &mut loaded,
      vec![
        AiTag { name: "dog".to_string(), score: 0.9 },
        AiTag { name: "bird".to_string(), score: 0.3 },
      ],
    );
    save_ai_tags(&dir, "h", &loaded).expect("save merged");
    let reloaded = load_ai_tags(&dir, "h").expect("load").expect("some");
    let names: Vec<&str> = reloaded.tags.iter().map(|tag| tag.name.as_str()).collect();
    assert_eq!(names, vec!["cat", "bird"]);
    assert_eq!(reloaded.dismissed, vec!["dog".to_string()]);
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn merge_dismissed_unions_and_keeps_max_score() {
    let mut entry = AiTagEntry {
      tags: vec![AiTag { name: "cat".to_string(), score: 0.4 }],
      dismissed: vec!["dog".to_string()],
      ..Default::default()
    };
    merge_dismissed(
      &mut entry,
      vec![
        AiTag { name: "cat".to_string(), score: 0.6 },
        AiTag { name: "bird".to_string(), score: 0.3 },
        AiTag { name: "dog".to_string(), score: 0.9 },
      ],
    );
    assert_eq!(
      entry.tags,
      vec![
        AiTag { name: "cat".to_string(), score: 0.6 },
        AiTag { name: "bird".to_string(), score: 0.3 },
      ]
    );

    merge_dismissed(&mut entry, vec![AiTag { name: "cat".to_string(), score: 0.2 }]);
    assert_eq!(entry.tags[0].score, 0.6, "a lower score never replaces the max");
  }

  #[test]
  fn classify_applies_threshold_and_sorts_by_score_then_name() {
    let mut examples = HashMap::new();
    examples.insert("a".to_string(), vec![vec![1.0, 0.0]]);
    examples.insert("b".to_string(), vec![vec![0.6, 0.8]]);
    examples.insert("b2".to_string(), vec![vec![0.6, 0.8]]);
    examples.insert("c".to_string(), vec![vec![1.0, 0.0], vec![0.0, 1.0]]);
    examples.insert("d".to_string(), Vec::new());
    examples.insert("e".to_string(), vec![vec![0.0, 1.0]]);

    let ranked = classify(&[1.0, 0.0], &examples, 0.5);
    let names: Vec<&str> = ranked.iter().map(|tag| tag.name.as_str()).collect();
    assert_eq!(names, vec!["a", "c", "b", "b2"]);
    assert!((ranked[0].score - 1.0).abs() < 1e-9);
    assert!((ranked[1].score - 0.5f64.sqrt()).abs() < 1e-9);
    assert!((ranked[2].score - 0.6).abs() < 1e-6);

    let all = classify(&[1.0, 0.0], &examples, 0.0);
    assert_eq!(all.len(), 5, "d has no examples and is never scored");
    assert_eq!(all.last().map(|tag| tag.name.as_str()), Some("e"));

    assert!(classify(&[1.0, 0.0], &examples, 1.1).is_empty());
    assert!(classify(&[1.0, 0.0], &HashMap::new(), 0.0).is_empty());
  }

  #[test]
  fn classify_averages_examples_and_skips_other_dimensions() {
    let mut examples = HashMap::new();
    examples.insert(
      "mean".to_string(),
      vec![vec![1.0, 0.0], vec![0.0, 1.0]],
    );
    examples.insert("mixed".to_string(), vec![vec![0.0, 1.0], vec![0.0, 1.0, 0.0]]);
    examples.insert("wrong-dim".to_string(), vec![vec![1.0, 0.0, 0.0]]);

    let ranked = classify(&[1.0, 0.0], &examples, 0.0);
    let names: Vec<&str> = ranked.iter().map(|tag| tag.name.as_str()).collect();
    assert_eq!(names, vec!["mean", "mixed"]);
    assert!((ranked[0].score - 0.5f64.sqrt()).abs() < 1e-6);
    assert_eq!(ranked[1].score, 0.0);
  }

  #[test]
  fn classify_survives_empty_and_non_finite_input() {
    let mut examples = HashMap::new();
    examples.insert("empty-example".to_string(), vec![Vec::new()]);
    examples.insert("nan".to_string(), vec![vec![f32::NAN, 1.0]]);

    assert!(classify(&[], &examples, 0.1).is_empty());
    let scored = classify(&[], &examples, 0.0);
    assert_eq!(scored.len(), 1);
    assert_eq!(scored[0].name, "empty-example");
    assert_eq!(scored[0].score, 0.0);

    let scored = classify(&[1.0, 0.0], &examples, 0.0);
    assert_eq!(scored.len(), 1, "a NaN example scores 0 but is not dropped");
    assert_eq!(scored[0].name, "nan");
    assert_eq!(scored[0].score, 0.0);
  }

  #[test]
  fn examples_from_manual_tags_collects_per_tag_embeddings() {
    let images = vec![
      json!({ "hash": "h1", "tags": ["cat", { "name": "dog" }] }),
      json!({ "hash": "h2", "tags": [{ "tag": "cat" }, "cat"] }),
      json!({ "hash": "h3", "tags": ["cat"], "deleted": true }),
      json!({ "hash": "missing", "tags": ["cat"] }),
      json!({ "tags": ["cat"] }),
      json!({ "hash": "h4", "tags": "cat" }),
      json!({ "hash": "h5", "tags": [null, 3, { "name": 7 }, ""] }),
    ];
    let mut embeddings = HashMap::new();
    embeddings.insert("h1".to_string(), vec![1.0, 0.0]);
    embeddings.insert("h2".to_string(), vec![0.5, 0.5]);
    embeddings.insert("h3".to_string(), vec![9.0, 9.0]);
    embeddings.insert("h4".to_string(), vec![0.0, 1.0]);
    embeddings.insert("h5".to_string(), vec![0.0, 1.0]);

    let examples = examples_from_manual_tags(&images, &embeddings);
    assert_eq!(examples.len(), 2);
    assert_eq!(
      examples.get("cat"),
      Some(&vec![vec![1.0, 0.0], vec![0.5, 0.5]])
    );
    assert_eq!(examples.get("dog"), Some(&vec![vec![1.0, 0.0]]));
  }
}
