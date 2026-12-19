//! Semantic search: sidecar storage, similarity math, and the ONNX
//! embedding engine.
//!
//! Embeddings are stored per media file under
//! `<asset_dir>/semantic/<hash>.json`, next to the other derived
//! artifacts (`transcripts/`, `faces/`, `thumbnails/`, ...). The hash is
//! sanitized by the same rule as transcript sidecars so a crafted hash
//! cannot escape the semantic directory.
//!
//! The engine runs a text encoder and a vision encoder through the same
//! ONNX Runtime session factory the face engine uses, so the execution
//! provider setting (auto/cuda/directml/coreml/cpu) is shared instead of
//! duplicated.

use std::{
  collections::HashMap,
  fs,
  io::ErrorKind,
  path::{Path, PathBuf},
  sync::{Arc, Mutex, MutexGuard},
  time::{SystemTime, UNIX_EPOCH},
};

use ort::{session::Session, value::Tensor};
use serde_json::{Map, Value, json};
use tokenizers::Tokenizer;

use crate::EventSink;
use crate::face_infer::OrtSessionFactory;
use crate::state::VhaState;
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

// ---------------------------------------------------------------------------
// Embedding engine
// ---------------------------------------------------------------------------

/// Dimension of the sentence embedding the text encoder returns.
pub const EMBEDDING_DIM: usize = 768;
/// Width of one multimodal feature row (image/video/audio soft token).
const FEATURE_DIM: usize = 512;
/// Side of one square vision patch, in pixels.
const VISION_PATCH: u32 = 16;
/// Patch pooling factor of the vision tower: one soft token per 3x3 patches.
const VISION_POOL: u32 = 3;
/// Highest number of soft tokens one image may expand to.
const MAX_SOFT_TOKENS: u32 = 280;
/// The vision preprocessor works in multiples of this side length.
pub const VISION_MULTIPLE: u32 = VISION_POOL * VISION_PATCH;

/// Task prefixes the model was trained with: queries and documents are
/// embedded through different prompts, so both sides must use them.
pub const QUERY_PREFIX: &str = "task: search result | query: ";
pub const DOCUMENT_PREFIX: &str = "title: none | text: ";

/// The exact string embedded for `text`: the query prompt for search
/// queries, the document prompt for everything that is indexed.
pub fn text_for_embedding(text: &str, is_query: bool) -> String {
  let prefix = if is_query { QUERY_PREFIX } else { DOCUMENT_PREFIX };
  format!("{prefix}{text}")
}

/// Aspect-ratio-preserving target size for the vision encoder.
///
/// Both sides come out as positive multiples of `multiple`, sized so the
/// patch count stays within the model's soft-token budget; small images
/// are scaled up to fill that budget exactly like the model's reference
/// preprocessing. `(0, 0)` is returned for a degenerate input.
pub fn resize_dimensions(width: u32, height: u32, multiple: u32) -> (u32, u32) {
  if width == 0 || height == 0 || multiple == 0 {
    return (0, 0);
  }
  let max_patches = MAX_SOFT_TOKENS * VISION_POOL * VISION_POOL;
  let max_side = (max_patches / VISION_POOL / VISION_POOL) * multiple;
  let factor =
    ((max_patches * VISION_PATCH * VISION_PATCH) as f64 / (width as f64 * height as f64)).sqrt();
  let snap = |side: u32| -> u32 {
    ((factor * side as f64) / multiple as f64).floor() as u32 * multiple
  };
  let mut target_width = snap(width);
  let mut target_height = snap(height);
  if target_width == 0 && target_height == 0 {
    return (multiple, multiple);
  }
  // A very wide or tall image can round one side to zero. Keep that side at
  // one multiple and derive the other from the aspect ratio, capped at the
  // widest allowed grid so the product stays within the patch budget.
  let clamp_side = |value: f64| -> u32 {
    let steps = (value / multiple as f64).floor().max(1.0) as u32;
    steps.saturating_mul(multiple).min(max_side)
  };
  if target_height == 0 {
    target_height = multiple;
    target_width = clamp_side((width as f64 / height as f64) * multiple as f64);
  } else if target_width == 0 {
    target_width = multiple;
    target_height = clamp_side((height as f64 / width as f64) * multiple as f64);
  }
  (target_width, target_height)
}

/// Patchify a row-major RGB buffer (`width * height * 3` bytes) for the
/// vision encoder, after the model's reference preprocessing: patches in
/// row-major grid order, pixels inside a patch in row -> column -> RGB
/// order, values scaled to [0, 1] by 1/255 with no mean/std normalization.
/// Position ids are the patch's `(x, y)` grid coordinates.
///
/// Partial patches at the right/bottom edge are dropped; a buffer shorter
/// than `width * height * 3` yields no patches at all.
pub fn pixel_patches(rgb: &[u8], width: u32, height: u32) -> (Vec<f32>, Vec<i64>) {
  let patch = VISION_PATCH;
  let columns = width / patch;
  let rows = height / patch;
  if columns == 0 || rows == 0 || rgb.len() < width as usize * height as usize * 3 {
    return (Vec::new(), Vec::new());
  }
  let count = columns as usize * rows as usize;
  let mut values = Vec::with_capacity(count * (patch * patch * 3) as usize);
  let mut positions = Vec::with_capacity(count * 2);
  let row_bytes = width as usize * 3;
  for patch_y in 0..rows {
    for patch_x in 0..columns {
      positions.push(patch_x as i64);
      positions.push(patch_y as i64);
      for row in 0..patch {
        let y = (patch_y * patch + row) as usize;
        for column in 0..patch {
          let x = (patch_x * patch + column) as usize;
          let offset = y * row_bytes + x * 3;
          for channel in 0..3 {
            values.push(rgb[offset + channel] as f32 / 255.0);
          }
        }
      }
    }
  }
  (values, positions)
}

fn lock_session<'a>(
  session: &'a Mutex<Session>,
  label: &str,
) -> Result<MutexGuard<'a, Session>, String> {
  session
    .lock()
    .map_err(|_| format!("{label} は前回の推論失敗で使用できません"))
}

fn tensor<T: ort::value::PrimitiveTensorElementType + std::fmt::Debug + Clone + 'static>(
  shape: Vec<i64>,
  data: Vec<T>,
) -> Result<Tensor<T>, String> {
  Tensor::from_array((shape, data)).map_err(|error| format!("入力テンソルを作成できません: {error}"))
}

/// Loaded embedding model: a text encoder, a vision encoder, and the
/// tokenizer shared by both.
///
/// Sessions are behind mutexes because ONNX Runtime's `run` needs
/// `&mut self`; the engine itself is `&self` and can be shared behind an
/// `Arc` by search workers.
pub struct SemanticEngine {
  text: Mutex<Session>,
  vision: Mutex<Session>,
  tokenizer: Tokenizer,
}

/// Files [`SemanticEngine::load`] requires in the model directory.
pub const SEMANTIC_MODEL_FILES_REQUIRED: [&str; 6] = [
  "model.onnx",
  "model.onnx_data",
  "vision_encoder.onnx",
  "vision_encoder.onnx_data",
  "tokenizer.json",
  "tokenizer_config.json",
];

impl SemanticEngine {
  /// Load the engine with the automatic execution-provider ladder.
  pub fn load(model_dir: &Path) -> Result<Self, String> {
    Self::load_with_provider(model_dir, "auto")
  }

  /// Load the engine with an explicit provider setting (`auto`, `cpu`,
  /// `cuda`, `directml` or `coreml`; the same normalized value the face
  /// engine uses). Missing model files fail before ONNX Runtime is
  /// touched, with a message naming every missing file.
  pub fn load_with_provider(model_dir: &Path, provider: &str) -> Result<Self, String> {
    let missing: Vec<&str> = SEMANTIC_MODEL_FILES_REQUIRED
      .iter()
      .copied()
      .filter(|name| !model_dir.join(name).is_file())
      .collect();
    if !missing.is_empty() {
      return Err(format!(
        "セマンティック検索モデルが見つかりません: {} に {} がありません。設定画面からモデルをダウンロードしてください。",
        model_dir.display(),
        missing.join(", ")
      ));
    }
    let mut factory = OrtSessionFactory::new(provider);
    let text = factory
      .create_session(&model_dir.join("model.onnx"))
      .map_err(|error| format!("テキストエンコーダを読み込めません: {error}"))?;
    let vision = factory
      .create_session(&model_dir.join("vision_encoder.onnx"))
      .map_err(|error| format!("画像エンコーダを読み込めません: {error}"))?;
    let tokenizer = Tokenizer::from_file(model_dir.join("tokenizer.json"))
      .map_err(|error| format!("トークナイザを読み込めません: {error}"))?;
    Ok(Self {
      text: Mutex::new(text),
      vision: Mutex::new(vision),
      tokenizer,
    })
  }

  /// Load the engine with the provider setting stored in the shared face
  /// settings object (`provider`: auto/cpu/cuda/directml/coreml). The
  /// semantic engine reuses that key instead of introducing its own.
  pub fn load_from_settings(
    model_dir: &Path,
    settings: &serde_json::Value,
  ) -> Result<Self, String> {
    Self::load_with_provider(model_dir, &crate::face::normalize_provider(settings))
  }

  /// Embed `text` as a search query or as an indexed document, using the
  /// matching task prefix. Returns a normalized [`EMBEDDING_DIM`] vector.
  pub fn embed_text(&self, text: &str, is_query: bool) -> Result<Vec<f32>, String> {
    self.embed_text_with_features(&text_for_embedding(text, is_query), None)
  }

  /// Embed a JPEG thumbnail through the vision encoder and then the text
  /// encoder's multimodal input. Returns a normalized [`EMBEDDING_DIM`]
  /// vector in the same space as [`Self::embed_text`].
  pub fn embed_thumbnail(&self, jpeg: &[u8]) -> Result<Vec<f32>, String> {
    let decoded = image::load_from_memory(jpeg)
      .map_err(|error| format!("サムネイルをデコードできません: {error}"))?;
    let rgb = decoded.to_rgb8();
    let (width, height) = rgb.dimensions();
    let (target_width, target_height) = resize_dimensions(width, height, VISION_MULTIPLE);
    if target_width == 0 || target_height == 0 {
      return Err("サムネイルのリサイズ寸法を決められません".to_string());
    }
    let resized = image::imageops::resize(
      &rgb,
      target_width,
      target_height,
      image::imageops::FilterType::CatmullRom,
    );
    let (values, positions) = pixel_patches(resized.as_raw(), target_width, target_height);
    let patch_count = positions.len() / 2;
    if patch_count == 0 {
      return Err("サムネイルからパッチを作れません".to_string());
    }

    let pixel_values = tensor(
      vec![1, patch_count as i64, (VISION_PATCH * VISION_PATCH * 3) as i64],
      values,
    )?;
    let position_ids = tensor(vec![1, patch_count as i64, 2], positions)?;
    let features = {
      let mut vision = lock_session(&self.vision, "画像エンコーダ")?;
      let outputs = vision
        .run(ort::inputs![
          "pixel_values" => pixel_values,
          "pixel_position_ids" => position_ids,
        ])
        .map_err(|error| format!("画像推論に失敗しました: {error}"))?;
      let value = outputs
        .get("image_features")
        .ok_or_else(|| "画像エンコーダが image_features を返しませんでした".to_string())?;
      let array = value
        .try_extract_array::<f32>()
        .map_err(|error| format!("画像特徴を読み取れません: {error}"))?;
      let shape = array.shape();
      if shape.len() != 2 || shape[1] != FEATURE_DIM {
        return Err(format!("画像エンコーダの出力形式が不正です: {shape:?}"));
      }
      array.iter().copied().collect::<Vec<f32>>()
    };
    let soft_tokens = features.len() / FEATURE_DIM;
    if soft_tokens == 0 {
      return Err("画像エンコーダがソフトトークンを返しませんでした".to_string());
    }

    let mut text = String::from("<|image>");
    for _ in 0..soft_tokens {
      text.push_str("<|image|>");
    }
    text.push_str("<image|>");
    self.embed_text_with_features(&text, Some(features))
  }

  fn embed_text_with_features(
    &self,
    text: &str,
    image_features: Option<Vec<f32>>,
  ) -> Result<Vec<f32>, String> {
    let encoding = self
      .tokenizer
      .encode(text, true)
      .map_err(|error| format!("テキストをトークン化できません: {error}"))?;
    let ids: Vec<i64> = encoding.get_ids().iter().map(|&id| id as i64).collect();
    let mask: Vec<i64> = encoding
      .get_attention_mask()
      .iter()
      .map(|&value| value as i64)
      .collect();
    if ids.is_empty() {
      return Err("テキストが空のトークン列になりました".to_string());
    }
    let features = image_features.unwrap_or_default();
    if features.len() % FEATURE_DIM != 0 {
      return Err(format!(
        "画像特徴の長さ {} が {FEATURE_DIM} の倍数ではありません",
        features.len()
      ));
    }
    let feature_rows = (features.len() / FEATURE_DIM) as i64;

    let input_ids = tensor(vec![1, ids.len() as i64], ids)?;
    let attention_mask = tensor(vec![1, mask.len() as i64], mask)?;
    let image_features = tensor(vec![feature_rows, FEATURE_DIM as i64], features)?;
    let empty_features = || tensor(vec![0, FEATURE_DIM as i64], Vec::<f32>::new());

    let mut text_session = lock_session(&self.text, "テキストエンコーダ")?;
    let outputs = text_session
      .run(ort::inputs![
        "input_ids" => input_ids,
        "attention_mask" => attention_mask,
        "image_features" => image_features,
        "video_features" => empty_features()?,
        "audio_features" => empty_features()?,
      ])
      .map_err(|error| format!("テキスト推論に失敗しました: {error}"))?;
    let value = outputs
      .get("sentence_embedding")
      .ok_or_else(|| "テキストエンコーダが sentence_embedding を返しませんでした".to_string())?;
    let array = value
      .try_extract_array::<f32>()
      .map_err(|error| format!("埋め込みを読み取れません: {error}"))?;
    let shape = array.shape();
    if shape.len() != 2 || shape[0] != 1 || shape[1] != EMBEDDING_DIM {
      return Err(format!("埋め込みの形式が不正です: {shape:?}"));
    }
    let mut embedding: Vec<f32> = array.iter().copied().collect();
    if normalize(&mut embedding) == 0.0 {
      return Err("埋め込みがゼロベクトルになりました".to_string());
    }
    Ok(embedding)
  }
}

// ---------------------------------------------------------------------------
// Index worker
// ---------------------------------------------------------------------------

/// Model name recorded in every embedding sidecar saved by the worker.
pub const EMBEDDING_MODEL_NAME: &str = "embeddinggemma-2";

fn unix_now() -> u64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|elapsed| elapsed.as_secs())
    .unwrap_or(0)
}

/// The item loop of an index run, separated from the thread and the engine
/// so it can be tested with a fake embedder: `embed` turns one thumbnail's
/// JPEG bytes into a vector. Emits `semantic-progress` before each item,
/// `semantic-done` after its sidecar is saved, and `semantic-error` when it
/// fails (the queue continues). When `generation` is stale (cancel or hub
/// switch) the run stops at the next item boundary with an abort event.
fn run_index_job(
  state: &VhaState,
  sink: &dyn EventSink,
  asset_dir: &Path,
  items: Vec<(String, PathBuf)>,
  generation: u64,
  embed: &mut dyn FnMut(&[u8]) -> Result<Vec<f32>, String>,
) {
  let total = items.len();
  for (done, (hash, thumbnail)) in items.into_iter().enumerate() {
    if !state.background_work_is_current(generation) {
      eprintln!("semantic indexing cancelled (background generation changed)");
      // A terminal event: the progress row belongs to this run, and
      // nothing else would clear it when the run stops early. The empty
      // hash marks a run-level abort (no single item failed).
      sink.emit(
        "semantic-error",
        vec![
          Value::String(String::new()),
          Value::String("セマンティック検索のインデックス作成を中止しました".to_string()),
        ],
      );
      return;
    }
    let file_name = thumbnail
      .file_name()
      .map(|name| name.to_string_lossy().into_owned())
      .unwrap_or_default();
    sink.emit(
      "semantic-progress",
      vec![
        Value::from(done as u64),
        Value::from(total as u64),
        Value::String(file_name),
      ],
    );
    let result = fs::read(&thumbnail)
      .map_err(|error| {
        format!(
          "サムネイルを読み込めません {}: {error}",
          thumbnail.display()
        )
      })
      .and_then(|jpeg| embed(&jpeg))
      .and_then(|vector| {
        let entry = SemanticEntry {
          model: EMBEDDING_MODEL_NAME.to_string(),
          dim: vector.len(),
          vector,
          created_at: unix_now(),
        };
        save_entry(asset_dir, &hash, &entry)
      });
    match result {
      Ok(()) => sink.emit("semantic-done", vec![Value::String(hash)]),
      Err(error) => {
        eprintln!("semantic indexing failed for {hash}: {error}");
        sink.emit(
          "semantic-error",
          vec![Value::String(hash), Value::String(error)],
        );
      }
    }
  }
}

/// Run the queue `(hash, thumbnail full path)` on a worker thread, one
/// thumbnail at a time, saving each embedding and emitting:
///
/// - `semantic-progress [done, total, fileName]` before each item,
/// - `semantic-done [hash]` after it is saved,
/// - `semantic-error [hash, message]` when it fails (the queue continues
///   with the next item).
///
/// The job stops between items when the background generation changes.
pub fn start_semantic_index_job(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  engine: &Arc<Mutex<SemanticEngine>>,
  asset_dir: PathBuf,
  items: Vec<(String, PathBuf)>,
) -> Result<(), String> {
  let generation = state.background_generation();
  let state = Arc::clone(state);
  let sink = Arc::clone(sink);
  let engine = Arc::clone(engine);
  std::thread::spawn(move || {
    let _sleep_guard = crate::sleep::SleepGuard::acquire();
    let mut embed = |jpeg: &[u8]| -> Result<Vec<f32>, String> {
      let engine = engine
        .lock()
        .map_err(|_| "セマンティック検索エンジンの状態が不正です".to_string())?;
      engine.embed_thumbnail(jpeg)
    };
    run_index_job(
      &state,
      sink.as_ref(),
      &asset_dir,
      items,
      generation,
      &mut embed,
    );
  });
  Ok(())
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

  #[test]
  fn text_for_embedding_applies_task_prefixes() {
    assert_eq!(
      text_for_embedding("赤い丸", true),
      format!("{QUERY_PREFIX}赤い丸")
    );
    assert_eq!(
      text_for_embedding("赤い丸", false),
      format!("{DOCUMENT_PREFIX}赤い丸")
    );
    assert_eq!(text_for_embedding("", true), QUERY_PREFIX);
    assert_eq!(text_for_embedding("", false), DOCUMENT_PREFIX);
  }

  #[test]
  fn resize_dimensions_matches_reference_for_square() {
    // 512x512 fills the patch budget: 48x48 patches = 256 soft tokens.
    assert_eq!(resize_dimensions(512, 512, VISION_MULTIPLE), (768, 768));
  }

  #[test]
  fn resize_dimensions_is_multiple_and_within_budget() {
    let max_patches = MAX_SOFT_TOKENS * VISION_POOL * VISION_POOL;
    for (width, height) in [(1920, 1080), (1080, 1920), (4000, 3000), (100, 100), (1, 1)] {
      let (target_width, target_height) = resize_dimensions(width, height, VISION_MULTIPLE);
      assert!(target_width > 0 && target_height > 0, "{width}x{height}");
      assert_eq!(target_width % VISION_MULTIPLE, 0, "{width}x{height}");
      assert_eq!(target_height % VISION_MULTIPLE, 0, "{width}x{height}");
      let patches = (target_width / VISION_PATCH) * (target_height / VISION_PATCH);
      assert!(patches <= max_patches, "{width}x{height} -> {patches} patches");
      assert!(patches >= 1, "{width}x{height}");
    }
  }

  #[test]
  fn resize_dimensions_keeps_aspect_ratio() {
    let (wide, tall) = resize_dimensions(1000, 500, VISION_MULTIPLE);
    let (tall_w, tall_h) = resize_dimensions(500, 1000, VISION_MULTIPLE);
    assert!((wide as f64 / tall as f64 - 2.0).abs() < 0.1, "{wide}x{tall}");
    assert_eq!((wide, tall), (tall_h, tall_w), "rotation swaps the sides");
  }

  #[test]
  fn resize_dimensions_survives_extreme_aspect_ratios() {
    for (width, height) in [(100_000, 2), (2, 100_000)] {
      let (target_width, target_height) = resize_dimensions(width, height, VISION_MULTIPLE);
      assert!(target_width > 0 && target_height > 0, "{width}x{height}");
      assert_eq!(target_width % VISION_MULTIPLE, 0);
      assert_eq!(target_height % VISION_MULTIPLE, 0);
    }
  }

  #[test]
  fn resize_dimensions_rejects_degenerate_input() {
    assert_eq!(resize_dimensions(0, 10, VISION_MULTIPLE), (0, 0));
    assert_eq!(resize_dimensions(10, 0, VISION_MULTIPLE), (0, 0));
    assert_eq!(resize_dimensions(10, 10, 0), (0, 0));
  }

  /// Builds a `width * height` RGB buffer whose R channel is `f(x, y)`.
  fn rgb_with_red(width: u32, height: u32, f: impl Fn(u32, u32) -> u8) -> Vec<u8> {
    let mut rgb = vec![0u8; (width * height * 3) as usize];
    for y in 0..height {
      for x in 0..width {
        let offset = ((y * width + x) * 3) as usize;
        rgb[offset] = f(x, y);
        rgb[offset + 1] = y as u8;
        rgb[offset + 2] = 128;
      }
    }
    rgb
  }

  #[test]
  fn pixel_patches_scale_channels_and_order_pixels() {
    let rgb = rgb_with_red(VISION_PATCH, VISION_PATCH, |x, _| x as u8);
    let (values, positions) = pixel_patches(&rgb, VISION_PATCH, VISION_PATCH);
    assert_eq!(positions, vec![0, 0]);
    // First pixel (0, 0): RGB = (0, 0, 128); next pixel (1, 0): R = 1.
    assert_eq!(values.len(), (VISION_PATCH * VISION_PATCH * 3) as usize);
    assert_eq!(values[0], 0.0);
    assert_eq!(values[1], 0.0);
    assert!((values[2] - 128.0 / 255.0).abs() < 1e-6);
    assert!((values[3] - 1.0 / 255.0).abs() < 1e-6);
    // Row-major inside the patch: pixel (0, 1) starts at 16 pixels * 3.
    assert!((values[16 * 3] - 0.0).abs() < 1e-6);
    assert!((values[16 * 3 + 1] - 1.0 / 255.0).abs() < 1e-6);
  }

  #[test]
  fn pixel_patches_orders_patches_row_major_with_xy_positions() {
    // 2x2 patch grid: each patch's first pixel encodes its column in R.
    let width = VISION_PATCH * 2;
    let height = VISION_PATCH * 2;
    let rgb = rgb_with_red(width, height, |x, _| (x / VISION_PATCH) as u8);
    let (values, positions) = pixel_patches(&rgb, width, height);
    assert_eq!(positions, vec![0, 0, 1, 0, 0, 1, 1, 1]);
    let per_patch = (VISION_PATCH * VISION_PATCH * 3) as usize;
    assert_eq!(values.len(), per_patch * 4);
    for (patch, expected_red) in [0.0, 1.0, 0.0, 1.0].iter().enumerate() {
      assert!((values[patch * per_patch] - expected_red / 255.0).abs() < 1e-6);
    }
  }

  #[test]
  fn pixel_patches_rejects_short_buffer() {
    let (values, positions) = pixel_patches(&[0u8; 10], VISION_PATCH, VISION_PATCH);
    assert!(values.is_empty());
    assert!(positions.is_empty());
  }

  #[test]
  fn engine_load_reports_every_missing_file() {
    let dir = temp_dir("engine-missing");
    let error = match SemanticEngine::load(&dir) {
      Ok(_) => panic!("missing files must fail"),
      Err(error) => error,
    };
    assert!(error.contains("モデルが見つかりません"), "{error}");
    for name in SEMANTIC_MODEL_FILES_REQUIRED {
      assert!(error.contains(name), "{error} should name {name}");
    }
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  // -- index worker ---------------------------------------------------------

  #[derive(Default)]
  struct RecordingSink {
    events: Mutex<Vec<(String, Vec<Value>)>>,
  }

  impl crate::EventSink for RecordingSink {
    fn emit(&self, channel: &str, args: Vec<Value>) {
      self
        .events
        .lock()
        .expect("recorded events")
        .push((channel.to_string(), args));
    }
  }

  fn event_names(sink: &RecordingSink) -> Vec<String> {
    sink
      .events
      .lock()
      .expect("events")
      .iter()
      .map(|(channel, _)| channel.clone())
      .collect()
  }

  #[test]
  fn index_job_saves_sidecars_and_reports_progress_done_and_errors() {
    let dir = temp_dir("index-job");
    let thumbnail = dir.join("thumb.jpg");
    fs::write(&thumbnail, b"jpeg").expect("write thumbnail");
    let state = VhaState::new().expect("state");
    let sink = RecordingSink::default();
    let items = vec![
      ("good".to_string(), thumbnail),
      ("missing".to_string(), dir.join("missing.jpg")),
    ];
    let generation = state.background_generation();
    let mut embed = |jpeg: &[u8]| {
      assert_eq!(jpeg, b"jpeg");
      Ok(vec![0.5, 0.25])
    };
    run_index_job(&state, &sink, &dir, items, generation, &mut embed);

    assert_eq!(
      event_names(&sink),
      vec![
        "semantic-progress",
        "semantic-done",
        "semantic-progress",
        "semantic-error",
      ]
    );
    let events = sink.events.lock().expect("events");
    assert_eq!(
      events[0].1,
      vec![
        Value::from(0u64),
        Value::from(2u64),
        Value::String("thumb.jpg".into())
      ]
    );
    assert_eq!(events[1].1, vec![Value::String("good".into())]);
    assert_eq!(events[2].1[0], Value::from(1u64));
    assert_eq!(events[2].1[1], Value::from(2u64));
    assert_eq!(events[3].1[0], Value::String("missing".into()));
    assert!(
      events[3].1[1]
        .as_str()
        .is_some_and(|message| message.contains("missing.jpg"))
    );
    drop(events);

    let entry = load_entry(&dir, "good").expect("load").expect("saved");
    assert_eq!(entry.model, EMBEDDING_MODEL_NAME);
    assert_eq!(entry.dim, 2);
    assert_eq!(entry.vector, vec![0.5, 0.25]);
    assert!(entry.created_at > 0);
    assert!(load_entry(&dir, "missing").expect("load").is_none());
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn index_job_aborts_with_empty_hash_when_generation_changed() {
    let dir = temp_dir("index-job-cancel");
    let state = VhaState::new().expect("state");
    let sink = RecordingSink::default();
    let generation = state.background_generation();
    state.cancel_background_work();
    let mut embed = |_: &[u8]| -> Result<Vec<f32>, String> {
      panic!("no thumbnail may be embedded after a cancel");
    };
    run_index_job(
      &state,
      &sink,
      &dir,
      vec![("a".to_string(), dir.join("thumb.jpg"))],
      generation,
      &mut embed,
    );
    let events = sink.events.lock().expect("events");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "semantic-error");
    assert_eq!(events[0].1[0], Value::String(String::new()));
    assert!(
      events[0].1[1]
        .as_str()
        .is_some_and(|message| !message.is_empty())
    );
    assert!(!semantic_dir(&dir).exists(), "nothing may be saved");
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  /// Real inference probe against the downloaded model. Ignored by
  /// default: it needs the ~1.8 GB model and the ONNX Runtime library.
  /// Run with:
  /// cargo test --manifest-path crates/vha-core/Cargo.toml semantic_engine_real_model_probe -- --ignored --nocapture
  #[test]
  #[ignore]
  fn semantic_engine_real_model_probe() {
    let Ok(dir) = crate::model_download::semantic_model_dir() else {
      return;
    };
    if !dir.is_dir() {
      eprintln!("skipping: {} does not exist", dir.display());
      return;
    }
    let engine = SemanticEngine::load(&dir).expect("load semantic model");

    let query = engine.embed_text("赤い丸の画像", true).expect("query");
    let red = engine
      .embed_text("a red circle on a white background", false)
      .expect("red document");
    let dog = engine.embed_text("a photo of a dog", false).expect("dog document");
    for vector in [&query, &red, &dog] {
      assert_eq!(vector.len(), EMBEDDING_DIM);
      let norm: f32 = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
      assert!((norm - 1.0).abs() < 1e-4, "embedding should be normalized: {norm}");
    }
    let red_similarity = cosine(&query, &red);
    let dog_similarity = cosine(&query, &dog);
    eprintln!("query similarities: red={red_similarity:.4} dog={dog_similarity:.4}");
    assert!(
      red_similarity > dog_similarity,
      "the red circle text should rank above the dog text"
    );

    // A drawn red circle on white, encoded as JPEG, should land closer to
    // the red-circle text than to the dog text.
    let mut canvas = image::RgbImage::from_pixel(512, 512, image::Rgb([255, 255, 255]));
    for y in 0..512 {
      for x in 0..512 {
        let dx = x as f64 - 256.0;
        let dy = y as f64 - 256.0;
        if (dx * dx + dy * dy).sqrt() <= 160.0 {
          canvas.put_pixel(x, y, image::Rgb([200, 30, 30]));
        }
      }
    }
    let mut jpeg: Vec<u8> = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 90)
      .encode_image(&canvas)
      .expect("encode JPEG");
    let image_vector = engine.embed_thumbnail(&jpeg).expect("thumbnail");
    assert_eq!(image_vector.len(), EMBEDDING_DIM);
    let image_red = cosine(&image_vector, &red);
    let image_dog = cosine(&image_vector, &dog);
    eprintln!("thumbnail similarities: red={image_red:.4} dog={image_dog:.4}");
    assert!(
      image_red > image_dog,
      "the red circle thumbnail should rank above the dog text"
    );
  }
}
