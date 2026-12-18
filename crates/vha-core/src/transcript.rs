//! Transcript sidecar storage.
//!
//! Transcripts are stored per media file under
//! `<asset_dir>/transcripts/<hash>.json`, next to the other derived
//! artifacts (`faces/`, `thumbnails/`, ...). The hub JSON is never
//! touched. The hash used for a file name is validated/sanitized so a
//! crafted hash cannot escape the transcripts directory.

use std::{
  collections::HashMap,
  fs,
  io::ErrorKind,
  path::{Path, PathBuf},
};

use serde_json::{Map, Value, json};

/// One word with its time span in seconds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Word {
  pub text: String,
  pub start: f64,
  pub end: f64,
}

/// One transcript segment (a cue) with optional word timings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Segment {
  pub start: f64,
  pub end: f64,
  pub text: String,
  pub words: Vec<Word>,
}

/// The JSON document saved for one media file.
#[derive(Clone, Debug, PartialEq)]
pub struct TranscriptFile {
  pub version: u32,
  pub model: String,
  pub language: String,
  pub created_at: u64,
  pub segments: Vec<Segment>,
}

impl Default for TranscriptFile {
  fn default() -> Self {
    Self {
      version: 1,
      model: String::new(),
      language: String::new(),
      created_at: 0,
      segments: Vec::new(),
    }
  }
}

impl TranscriptFile {
  /// All segment text joined with single spaces.
  pub fn full_text(&self) -> String {
    self
      .segments
      .iter()
      .map(|segment| segment.text.trim())
      .filter(|text| !text.is_empty())
      .collect::<Vec<_>>()
      .join(" ")
  }

  fn to_value(&self) -> Value {
    json!({
      "version": self.version,
      "model": self.model,
      "language": self.language,
      "createdAt": self.created_at,
      "segments": self.segments.iter().map(Segment::to_value).collect::<Vec<_>>(),
    })
  }

  fn from_value(value: &Value) -> Result<Self, String> {
    let object = value
      .as_object()
      .ok_or_else(|| "transcript must be a JSON object".to_string())?;
    let segments = match object.get("segments") {
      Some(value) => objects(value, "segments")?
        .into_iter()
        .map(Segment::from_value)
        .collect::<Result<Vec<_>, _>>()?,
      None => Vec::new(),
    };
    Ok(Self {
      version: object
        .get("version")
        .and_then(Value::as_u64)
        .and_then(|version| u32::try_from(version).ok())
        .unwrap_or(1),
      model: string_field(object, "model"),
      language: string_field(object, "language"),
      created_at: object.get("createdAt").and_then(Value::as_u64).unwrap_or(0),
      segments,
    })
  }
}

impl Segment {
  fn to_value(&self) -> Value {
    json!({
      "start": self.start,
      "end": self.end,
      "text": self.text,
      "words": self.words.iter().map(Word::to_value).collect::<Vec<_>>(),
    })
  }

  fn from_value(object: &Map<String, Value>) -> Result<Self, String> {
    let words = match object.get("words") {
      Some(value) => objects(value, "words")?
        .into_iter()
        .map(Word::from_value)
        .collect(),
      None => Vec::new(),
    };
    Ok(Self {
      start: number_field(object, "start"),
      end: number_field(object, "end"),
      text: string_field(object, "text"),
      words,
    })
  }
}

impl Word {
  fn to_value(&self) -> Value {
    json!({ "text": self.text, "start": self.start, "end": self.end })
  }

  fn from_value(object: &Map<String, Value>) -> Self {
    Self {
      text: string_field(object, "text"),
      start: number_field(object, "start"),
      end: number_field(object, "end"),
    }
  }
}

fn string_field(object: &Map<String, Value>, key: &str) -> String {
  object
    .get(key)
    .and_then(Value::as_str)
    .unwrap_or_default()
    .to_string()
}

fn number_field(object: &Map<String, Value>, key: &str) -> f64 {
  object.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Array entries as JSON objects, or an error naming the field.
fn objects<'a>(value: &'a Value, field: &str) -> Result<Vec<&'a Map<String, Value>>, String> {
  value
    .as_array()
    .ok_or_else(|| format!("{field} must be an array"))?
    .iter()
    .map(|item| {
      item
        .as_object()
        .ok_or_else(|| format!("{field} entries must be objects"))
    })
    .collect()
}

/// File-name-safe hash: only ASCII alphanumerics, `-` and `_` survive;
/// every other character (path separators, dots, colons, ...) becomes
/// `.`, so traversal sequences cannot name a parent directory.
pub(crate) fn safe_hash(hash: &str) -> String {
  hash
    .chars()
    .map(|c| {
      if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
        c
      } else {
        '.'
      }
    })
    .collect()
}

/// Directory holding the transcript sidecars for `asset_dir`.
pub fn transcripts_dir(asset_dir: &Path) -> PathBuf {
  asset_dir.join("transcripts")
}

/// `<asset_dir>/transcripts/<hash>.json`, with every character of
/// `hash` outside `[A-Za-z0-9_-]` replaced by `.` so path traversal
/// (`../`, `..\`, drive letters, ...) cannot escape the directory.
pub fn transcript_path(asset_dir: &Path, hash: &str) -> PathBuf {
  transcripts_dir(asset_dir).join(format!("{}.json", safe_hash(hash)))
}

/// Load the transcript for `hash`, or `None` when no sidecar exists.
pub fn load_transcript(asset_dir: &Path, hash: &str) -> Result<Option<TranscriptFile>, String> {
  let path = transcript_path(asset_dir, hash);
  let bytes = match fs::read(&path) {
    Ok(bytes) => bytes,
    Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
    Err(error) => return Err(format!("cannot read {}: {error}", path.display())),
  };
  let value: Value = serde_json::from_slice(&bytes)
    .map_err(|error| format!("cannot parse {}: {error}", path.display()))?;
  TranscriptFile::from_value(&value).map(Some)
}

/// Save `data` for `hash` by writing `<hash>.tmp` and renaming it over
/// the destination.
pub fn save_transcript(
  asset_dir: &Path,
  hash: &str,
  data: &TranscriptFile,
) -> Result<(), String> {
  let path = transcript_path(asset_dir, hash);
  let parent = path
    .parent()
    .ok_or_else(|| format!("cannot determine parent of {}", path.display()))?;
  fs::create_dir_all(parent)
    .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
  let tmp = path.with_extension("tmp");
  let bytes = serde_json::to_vec_pretty(&data.to_value())
    .map_err(|error| format!("cannot serialize transcript {hash}: {error}"))?;
  fs::write(&tmp, &bytes).map_err(|error| format!("cannot write {}: {error}", tmp.display()))?;
  fs::rename(&tmp, &path).map_err(|error| {
    let _ = fs::remove_file(&tmp);
    format!("cannot replace {}: {error}", path.display())
  })
}

/// Map every readable transcript sidecar to its lowercased full text.
/// Unreadable/corrupt files are reported on stderr and skipped; a
/// missing transcripts directory yields an empty index.
pub fn build_index(asset_dir: &Path) -> Result<HashMap<String, String>, String> {
  let dir = transcripts_dir(asset_dir);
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
        eprintln!("skipping transcript entry in {}: {error}", dir.display());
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
    match read_transcript(&path) {
      Ok(transcript) => {
        index.insert(hash.to_string(), transcript.full_text().to_lowercase());
      }
      Err(error) => eprintln!("skipping transcript {}: {error}", path.display()),
    }
  }
  Ok(index)
}

fn read_transcript(path: &Path) -> Result<TranscriptFile, String> {
  let bytes = fs::read(path).map_err(|error| format!("cannot read: {error}"))?;
  let value: Value =
    serde_json::from_slice(&bytes).map_err(|error| format!("invalid JSON: {error}"))?;
  TranscriptFile::from_value(&value)
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::path::Component;

  fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vha-transcript-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
  }

  fn sample() -> TranscriptFile {
    TranscriptFile {
      version: 1,
      model: "cohere-transcribe-2.0-nano".to_string(),
      language: "ja".to_string(),
      created_at: 1_766_000_000,
      segments: vec![
        Segment {
          start: 0.0,
          end: 1.5,
          text: "こんにちは世界".to_string(),
          words: vec![Word {
            text: "こんにちは".to_string(),
            start: 0.0,
            end: 0.8,
          }],
        },
        Segment {
          start: 1.5,
          end: 3.25,
          text: "二番目のセグメント".to_string(),
          words: Vec::new(),
        },
      ],
    }
  }

  #[test]
  fn save_and_load_round_trip_japanese() {
    let dir = temp_dir("round-trip");
    let data = sample();
    save_transcript(&dir, "abc123", &data).expect("save");
    let loaded = load_transcript(&dir, "abc123").expect("load").expect("some");
    assert_eq!(loaded, data);

    let mut updated = data.clone();
    updated.segments[0].text = "更新後のテキスト".to_string();
    save_transcript(&dir, "abc123", &updated).expect("overwrite");
    assert_eq!(
      load_transcript(&dir, "abc123").expect("load").expect("some"),
      updated
    );
    let names: Vec<String> = fs::read_dir(transcripts_dir(&dir))
      .expect("read transcripts dir")
      .map(|entry| entry.expect("entry").file_name().to_string_lossy().to_string())
      .collect();
    assert_eq!(names, vec!["abc123.json".to_string()], "no .tmp left behind");
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn saved_json_uses_camel_case_keys() {
    let dir = temp_dir("camel-case");
    save_transcript(&dir, "keys", &sample()).expect("save");
    let raw = fs::read_to_string(transcript_path(&dir, "keys")).expect("read raw");
    let value: Value = serde_json::from_str(&raw).expect("parse raw");
    assert!(value.get("createdAt").is_some());
    assert!(value.get("created_at").is_none());
    assert!(value["segments"][0].get("words").is_some());
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn load_missing_hash_returns_none() {
    let dir = temp_dir("missing");
    assert_eq!(load_transcript(&dir, "does-not-exist"), Ok(None));
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn load_broken_json_is_err() {
    let dir = temp_dir("broken-load");
    let path = transcript_path(&dir, "bad");
    fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    fs::write(&path, b"{ not json").expect("write");
    assert!(load_transcript(&dir, "bad").is_err());

    fs::write(&path, b"[1, 2, 3]").expect("write");
    assert!(load_transcript(&dir, "bad").is_err(), "non-object is Err");
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn build_index_skips_broken_files_and_lowercases() {
    let dir = temp_dir("index");
    let good = TranscriptFile {
      segments: vec![
        Segment {
          text: "Hello World".to_string(),
          ..Default::default()
        },
        Segment {
          text: "Second Cue".to_string(),
          ..Default::default()
        },
      ],
      ..Default::default()
    };
    save_transcript(&dir, "good", &good).expect("save good");
    fs::write(transcripts_dir(&dir).join("bad.json"), b"not json").expect("write bad");
    fs::write(transcripts_dir(&dir).join("leftover.tmp"), b"{}").expect("write tmp");

    let index = build_index(&dir).expect("index");
    assert_eq!(index.len(), 1);
    assert_eq!(index.get("good").map(String::as_str), Some("hello world second cue"));
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn build_index_missing_directory_is_empty() {
    let dir = temp_dir("index-missing");
    fs::remove_dir_all(&dir).expect("remove");
    assert!(build_index(&dir).expect("index").is_empty());
  }

  #[test]
  fn transcript_path_neutralizes_traversal() {
    let dir = Path::new("assets");
    let transcripts = transcripts_dir(dir);

    let path = transcript_path(dir, "../../evil");
    assert_eq!(path.parent(), Some(transcripts.as_path()));
    assert_eq!(
      path.file_name().map(|name| name.to_string_lossy().to_string()),
      Some("......evil.json".to_string())
    );

    for hash in ["..", "..\\..\\evil", "a/b", "a:b", "a b", "C:\\temp\\x"] {
      let path = transcript_path(dir, hash);
      assert_eq!(path.parent(), Some(transcripts.as_path()), "hash={hash}");
      assert!(
        !path
          .components()
          .any(|component| matches!(component, Component::ParentDir)),
        "hash={hash} must not keep a parent-dir component"
      );
    }
  }

  #[test]
  fn full_text_joins_segments_with_spaces() {
    assert_eq!(sample().full_text(), "こんにちは世界 二番目のセグメント");
    assert_eq!(TranscriptFile::default().full_text(), "");
  }
}
