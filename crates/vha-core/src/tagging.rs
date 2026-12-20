//! AI tagging embedding engine: a DINOv3 vision encoder for thumbnails,
//! or the existing semantic embedding engine.
//!
//! The DINO engine runs its ONNX graph through the same session factory
//! the face and semantic engines use, so the execution provider setting
//! is shared instead of duplicated. [`preprocess_dino`] is the pure
//! preprocessing step: aspect-preserving resize to 256, center crop to
//! 224, ImageNet mean/std normalization, channels-first layout.

use std::{
  collections::HashMap,
  fs,
  path::{Path, PathBuf},
  sync::{Arc, Mutex, MutexGuard},
};

use ort::{session::Session, value::Tensor};
use serde_json::Value;

use crate::{
  EventSink,
  ai_tags,
  face_infer::OrtSessionFactory,
  state::VhaState,
};

/// Side of the square input the DINO vision encoder expects.
pub const DINO_INPUT_SIZE: u32 = 224;
/// Shortest side a thumbnail is resized to before the center crop.
pub const DINO_RESIZE_SIZE: u32 = 256;
/// Dimension of the CLS embedding the DINO encoder returns.
pub const DINO_EMBEDDING_DIM: usize = 384;
/// ImageNet channel means the encoder's inputs are normalized with.
const IMAGENET_MEAN: [f32; 3] = [0.485, 0.456, 0.406];
/// ImageNet channel standard deviations for normalization.
const IMAGENET_STD: [f32; 3] = [0.229, 0.224, 0.225];

/// Canonical name of the DINO tagging model.
pub const DINO_MODEL_NAME: &str = "dinov3-vits16";
/// Canonical name of the semantic embedding model reused for tagging.
pub const GEMMA_MODEL_NAME: &str = crate::semantic::EMBEDDING_MODEL_NAME;

/// Resolve `model` to one of the canonical model names. Unknown and
/// empty values fall back to the DINO default.
pub fn normalize_model_name(model: &str) -> &'static str {
  match model.trim().to_ascii_lowercase().as_str() {
    "gemma" | "embeddinggemma" | "embeddinggemma-2" => GEMMA_MODEL_NAME,
    // The DINO encoder is the default, so anything unrecognized uses it.
    _ => DINO_MODEL_NAME,
  }
}

/// Resize `rgb` so its shortest side is [`DINO_RESIZE_SIZE`], center crop
/// the [`DINO_INPUT_SIZE`] square, and normalize it into a channels-first
/// `[3, 224, 224]` tensor. Returns an empty vector for a degenerate size
/// or a buffer shorter than `width * height * 3`.
pub fn preprocess_dino(rgb: &[u8], width: u32, height: u32) -> Vec<f32> {
  if width == 0 || height == 0 {
    return Vec::new();
  }
  let len = width as usize * height as usize * 3;
  if rgb.len() < len {
    return Vec::new();
  }
  let Some(source) = image::RgbImage::from_raw(width, height, rgb[..len].to_vec()) else {
    return Vec::new();
  };
  let scale = DINO_RESIZE_SIZE as f64 / width.min(height) as f64;
  let resized_width = ((width as f64 * scale).round() as u32).max(DINO_RESIZE_SIZE);
  let resized_height = ((height as f64 * scale).round() as u32).max(DINO_RESIZE_SIZE);
  let resized = image::imageops::resize(
    &source,
    resized_width,
    resized_height,
    image::imageops::FilterType::Triangle,
  );
  let offset_x = (resized_width - DINO_INPUT_SIZE) / 2;
  let offset_y = (resized_height - DINO_INPUT_SIZE) / 2;

  let side = DINO_INPUT_SIZE as usize;
  let plane = side * side;
  let mut values = vec![0f32; plane * 3];
  for y in 0..DINO_INPUT_SIZE {
    for x in 0..DINO_INPUT_SIZE {
      let pixel = resized.get_pixel(offset_x + x, offset_y + y);
      let index = y as usize * side + x as usize;
      for channel in 0..3 {
        let value = pixel[channel] as f32 / 255.0;
        values[channel * plane + index] =
          (value - IMAGENET_MEAN[channel]) / IMAGENET_STD[channel];
      }
    }
  }
  values
}

fn lock_session(session: &Mutex<Session>) -> Result<MutexGuard<'_, Session>, String> {
  session
    .lock()
    .map_err(|_| "AI タグ付けモデルは前回の推論失敗で使用できません".to_string())
}

/// Loaded DINO tagging engine: one vision encoder session.
pub struct TaggingDinoEngine {
  session: Mutex<Session>,
}

/// Files [`TaggingDinoEngine::load`] requires in the model directory.
pub const TAGGING_DINO_MODEL_FILES_REQUIRED: [&str; 2] = ["model.onnx", "model.onnx_data"];

impl TaggingDinoEngine {
  /// Load the engine with the automatic execution-provider ladder.
  pub fn load(model_dir: &Path) -> Result<Self, String> {
    Self::load_with_provider(model_dir, "auto")
  }

  /// Load the engine with an explicit provider setting (`auto`, `cpu`,
  /// `cuda`, `directml` or `coreml`; the same normalized value the face
  /// engine uses). Missing model files fail before ONNX Runtime is
  /// touched, with a message naming every missing file.
  pub fn load_with_provider(model_dir: &Path, provider: &str) -> Result<Self, String> {
    let missing: Vec<&str> = TAGGING_DINO_MODEL_FILES_REQUIRED
      .iter()
      .copied()
      .filter(|name| !model_dir.join(name).is_file())
      .collect();
    if !missing.is_empty() {
      return Err(format!(
        "AI タグ付けモデルが見つかりません: {} に {} がありません。設定画面からモデルをダウンロードしてください。",
        model_dir.display(),
        missing.join(", ")
      ));
    }
    let mut factory = OrtSessionFactory::new(provider);
    let session = factory
      .create_session(&model_dir.join("model.onnx"))
      .map_err(|error| format!("AI タグ付けモデルを読み込めません: {error}"))?;
    Ok(Self {
      session: Mutex::new(session),
    })
  }

  /// Embed a JPEG thumbnail as a normalized [`DINO_EMBEDDING_DIM`] CLS
  /// vector.
  pub fn embed_thumbnail(&self, jpeg: &[u8]) -> Result<Vec<f32>, String> {
    let decoded = image::load_from_memory(jpeg)
      .map_err(|error| format!("サムネイルをデコードできません: {error}"))?;
    let rgb = decoded.to_rgb8();
    let (width, height) = rgb.dimensions();
    let values = preprocess_dino(rgb.as_raw(), width, height);
    if values.is_empty() {
      return Err("サムネイルの前処理結果が空です".to_string());
    }
    let input = Tensor::from_array((
      vec![1i64, 3, DINO_INPUT_SIZE as i64, DINO_INPUT_SIZE as i64],
      values,
    ))
    .map_err(|error| format!("入力テンソルを作成できません: {error}"))?;
    let mut session = lock_session(&self.session)?;
    let outputs = session
      .run(ort::inputs!["pixel_values" => input])
      .map_err(|error| format!("AI タグ付けの推論に失敗しました: {error}"))?;
    let value = outputs
      .get("pooler_output")
      .or_else(|| outputs.get("last_hidden_state"))
      .ok_or_else(|| "AI タグ付けモデルが埋め込みを返しませんでした".to_string())?;
    let array = value
      .try_extract_array::<f32>()
      .map_err(|error| format!("画像埋め込みを読み取れません: {error}"))?;
    let flat: Vec<f32> = array.iter().copied().collect();
    if flat.len() < DINO_EMBEDDING_DIM {
      return Err(format!("画像埋め込みの次元が不正です: {}", flat.len()));
    }
    let mut embedding = flat[..DINO_EMBEDDING_DIM].to_vec();
    if crate::semantic::normalize(&mut embedding) == 0.0 {
      return Err("画像埋め込みがゼロベクトルになりました".to_string());
    }
    Ok(embedding)
  }
}

/// The embedding engine used for AI tagging.
pub enum TaggingEngine {
  /// DINOv3 vision encoder (default, fast).
  Dino(TaggingDinoEngine),
  /// The semantic embedding engine (multilingual zero-shot).
  Gemma(crate::semantic::SemanticEngine),
}

impl TaggingEngine {
  /// Load the engine selected by `model` (see [`normalize_model_name`]),
  /// reusing the shared provider setting for ONNX Runtime.
  pub fn load_from_settings(model: &str, settings: &Value) -> Result<Self, String> {
    if normalize_model_name(model) == GEMMA_MODEL_NAME {
      let dir = crate::model_download::semantic_model_dir()?;
      Ok(Self::Gemma(
        crate::semantic::SemanticEngine::load_from_settings(&dir, settings)?,
      ))
    } else {
      let dir = crate::model_download::tagging_model_dir()?;
      Ok(Self::Dino(TaggingDinoEngine::load_with_provider(
        &dir,
        &crate::face::normalize_provider(settings),
      )?))
    }
  }

  /// Embed a JPEG thumbnail with the selected engine.
  pub fn embed_thumbnail(&self, jpeg: &[u8]) -> Result<Vec<f32>, String> {
    match self {
      Self::Dino(engine) => engine.embed_thumbnail(jpeg),
      Self::Gemma(engine) => engine.embed_thumbnail(jpeg),
    }
  }

  /// Canonical name of the loaded model, recorded in saved AI tags.
  pub fn model_name(&self) -> &'static str {
    match self {
      Self::Dino(_) => DINO_MODEL_NAME,
      Self::Gemma(_) => GEMMA_MODEL_NAME,
    }
  }
}

// ---------------------------------------------------------------------------
// Batch worker
// ---------------------------------------------------------------------------

fn unix_now() -> u64 {
  std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .map(|elapsed| elapsed.as_secs())
    .unwrap_or(0)
}

/// The item loop of a tagging run, separated from the thread and the
/// engine so it can be tested with a fake embedder: `embed` turns one
/// thumbnail's JPEG bytes into a vector. Emits `tagging-progress` before
/// each item, `tagging-done` after its AI tags are saved, and
/// `tagging-error` when it fails (the queue continues). When `generation`
/// is stale (cancel or hub switch) the run stops at the next item
/// boundary with an abort event.
#[allow(clippy::too_many_arguments)]
fn run_tagging_job(
  state: &VhaState,
  sink: &dyn EventSink,
  asset_dir: &Path,
  items: Vec<(String, PathBuf)>,
  model: &str,
  examples: &HashMap<String, Vec<Vec<f32>>>,
  threshold: f64,
  generation: u64,
  embed: &mut dyn FnMut(&[u8]) -> Result<Vec<f32>, String>,
) {
  let total = items.len();
  for (done, (hash, thumbnail)) in items.into_iter().enumerate() {
    if !state.background_work_is_current(generation) {
      eprintln!("AI tagging cancelled (background generation changed)");
      // A terminal event: the progress row belongs to this run, and
      // nothing else would clear it when the run stops early. The empty
      // hash marks a run-level abort (no single item failed).
      sink.emit(
        "tagging-error",
        vec![
          Value::String(String::new()),
          Value::String("AI タグ付けを中止しました".to_string()),
        ],
      );
      return;
    }
    let file_name = thumbnail
      .file_name()
      .map(|name| name.to_string_lossy().into_owned())
      .unwrap_or_default();
    sink.emit(
      "tagging-progress",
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
      .and_then(|embedding| {
        let classified = ai_tags::classify(&embedding, examples, threshold);
        let mut entry = ai_tags::load_ai_tags(asset_dir, &hash)?.unwrap_or_default();
        ai_tags::merge_dismissed(&mut entry, classified);
        entry.model = model.to_string();
        entry.created_at = unix_now();
        ai_tags::save_ai_tags(asset_dir, &hash, &entry)
      });
    match result {
      Ok(()) => sink.emit("tagging-done", vec![Value::String(hash)]),
      Err(error) => {
        eprintln!("AI tagging failed for {hash}: {error}");
        sink.emit(
          "tagging-error",
          vec![Value::String(hash), Value::String(error)],
        );
      }
    }
  }
}

/// Run the queue `(hash, thumbnail full path)` on a worker thread, one
/// thumbnail at a time, classifying each embedding against `examples` and
/// saving the merged AI tags. Emits:
///
/// - `tagging-progress [done, total, fileName]` before each item,
/// - `tagging-done [hash]` after its tags are saved,
/// - `tagging-error [hash, message]` when it fails (the queue continues
///   with the next item).
///
/// The job stops between items when the background generation changes.
pub fn start_tagging_job(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  engine: &Arc<Mutex<TaggingEngine>>,
  asset_dir: PathBuf,
  items: Vec<(String, PathBuf)>,
  examples: HashMap<String, Vec<Vec<f32>>>,
  threshold: f64,
) -> Result<(), String> {
  let generation = state.background_generation();
  let model = {
    let engine = engine
      .lock()
      .map_err(|_| "AI タグ付けエンジンの状態が不正です".to_string())?;
    engine.model_name().to_string()
  };
  let state = Arc::clone(state);
  let sink = Arc::clone(sink);
  let engine = Arc::clone(engine);
  std::thread::spawn(move || {
    let _sleep_guard = crate::sleep::SleepGuard::acquire();
    let mut embed = |jpeg: &[u8]| -> Result<Vec<f32>, String> {
      let engine = engine
        .lock()
        .map_err(|_| "AI タグ付けエンジンの状態が不正です".to_string())?;
      engine.embed_thumbnail(jpeg)
    };
    run_tagging_job(
      &state,
      sink.as_ref(),
      &asset_dir,
      items,
      &model,
      &examples,
      threshold,
      generation,
      &mut embed,
    );
  });
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::path::PathBuf;

  fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vha-tagging-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
  }

  fn solid(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
    color.repeat((width * height) as usize)
  }

  fn plane() -> usize {
    (DINO_INPUT_SIZE * DINO_INPUT_SIZE) as usize
  }

  #[test]
  fn normalize_model_name_selects_gemma_and_falls_back_to_dino() {
    assert_eq!(normalize_model_name("gemma"), GEMMA_MODEL_NAME);
    assert_eq!(normalize_model_name(" EmbeddingGemma-2 "), GEMMA_MODEL_NAME);
    assert_eq!(normalize_model_name("embeddinggemma"), GEMMA_MODEL_NAME);
    assert_eq!(normalize_model_name("dinov3-vits16"), DINO_MODEL_NAME);
    assert_eq!(normalize_model_name("unknown"), DINO_MODEL_NAME);
    assert_eq!(normalize_model_name(""), DINO_MODEL_NAME);
  }

  #[test]
  fn preprocess_dino_returns_normalized_channels_first_tensor() {
    let values = preprocess_dino(&solid(10, 10, [128, 128, 128]), 10, 10);
    assert_eq!(values.len(), plane() * 3);
    for channel in 0..3 {
      let expected = (128.0f32 / 255.0 - IMAGENET_MEAN[channel]) / IMAGENET_STD[channel];
      for index in 0..plane() {
        assert!(
          (values[channel * plane() + index] - expected).abs() < 1e-6,
          "channel {channel} index {index}"
        );
      }
    }
    // A mid gray stays inside the normalized range the encoder expects.
    assert!(values.iter().all(|value| value.is_finite() && value.abs() < 4.0));
  }

  #[test]
  fn preprocess_dino_maps_black_and_white_to_imagenet_range() {
    let black = preprocess_dino(&solid(8, 8, [0, 0, 0]), 8, 8);
    let white = preprocess_dino(&solid(8, 8, [255, 255, 255]), 8, 8);
    for channel in 0..3 {
      let lowest = -IMAGENET_MEAN[channel] / IMAGENET_STD[channel];
      let highest = (1.0 - IMAGENET_MEAN[channel]) / IMAGENET_STD[channel];
      assert!((black[channel * plane()] - lowest).abs() < 1e-5, "channel {channel}");
      assert!((white[channel * plane()] - highest).abs() < 1e-5, "channel {channel}");
    }
  }

  #[test]
  fn preprocess_dino_center_crops_the_resized_image() {
    // 512x256 keeps its size through the shortest-side resize, so the
    // center crop is exactly x 144..368, y 16..240. Paint that region
    // red and the border black: the cropped tensor must contain only red.
    let (width, height) = (512u32, 256u32);
    let mut rgb = vec![0u8; (width * height * 3) as usize];
    let (left, top) = ((width - DINO_INPUT_SIZE) / 2, (height - DINO_INPUT_SIZE) / 2);
    for y in top..top + DINO_INPUT_SIZE {
      for x in left..left + DINO_INPUT_SIZE {
        let offset = ((y * width + x) * 3) as usize;
        rgb[offset..offset + 3].copy_from_slice(&[200, 30, 30]);
      }
    }
    let values = preprocess_dino(&rgb, width, height);
    assert_eq!(values.len(), plane() * 3);
    for channel in 0..3 {
      let expected = ([200.0f32, 30.0, 30.0][channel] / 255.0 - IMAGENET_MEAN[channel])
        / IMAGENET_STD[channel];
      for index in 0..plane() {
        assert!(
          (values[channel * plane() + index] - expected).abs() < 1e-5,
          "channel {channel} index {index} is outside the center crop"
        );
      }
    }
  }

  #[test]
  fn preprocess_dino_rejects_degenerate_input() {
    assert!(preprocess_dino(&[], 0, 10).is_empty());
    assert!(preprocess_dino(&[], 10, 0).is_empty());
    assert!(preprocess_dino(&[0u8; 10], 10, 10).is_empty());
  }

  #[test]
  fn dino_engine_load_reports_every_missing_file() {
    let dir = temp_dir("dino-missing");
    let error = match TaggingDinoEngine::load(&dir) {
      Ok(_) => panic!("missing files must fail"),
      Err(error) => error,
    };
    assert!(error.contains("モデルが見つかりません"), "{error}");
    for name in TAGGING_DINO_MODEL_FILES_REQUIRED {
      assert!(error.contains(name), "{error} should name {name}");
    }
    std::fs::remove_dir_all(&dir).expect("cleanup");
  }

  fn jpeg(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
    let canvas = image::RgbImage::from_pixel(width, height, image::Rgb(color));
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90)
      .encode_image(&canvas)
      .expect("encode JPEG");
    bytes
  }

  /// Real inference probe against a downloaded DINO model. Ignored by
  /// default: it needs the model and the ONNX Runtime library. Set
  /// MODEL_DIR to a model folder to use it, or leave it unset to use the
  /// standard tagging model folder. Run with:
  /// cargo test --manifest-path crates/vha-core/Cargo.toml tagging_dino_real_model_probe -- --ignored --nocapture
  #[test]
  #[ignore]
  fn tagging_dino_real_model_probe() {
    let dir = match std::env::var_os("MODEL_DIR") {
      Some(dir) => PathBuf::from(dir),
      None => match crate::model_download::tagging_model_dir() {
        Ok(dir) => dir,
        Err(error) => {
          eprintln!("skipping: {error}");
          return;
        }
      },
    };
    if !dir.is_dir() {
      eprintln!("skipping: {} does not exist", dir.display());
      return;
    }
    let engine = TaggingDinoEngine::load(&dir).expect("load DINO model");

    let red = engine
      .embed_thumbnail(&jpeg(320, 180, [200, 30, 30]))
      .expect("red thumbnail");
    let red_again = engine
      .embed_thumbnail(&jpeg(320, 180, [200, 30, 30]))
      .expect("red thumbnail again");
    let blue = engine
      .embed_thumbnail(&jpeg(320, 180, [30, 30, 200]))
      .expect("blue thumbnail");
    for vector in [&red, &red_again, &blue] {
      assert_eq!(vector.len(), DINO_EMBEDDING_DIM);
      let norm: f32 = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
      assert!((norm - 1.0).abs() < 1e-4, "embedding should be normalized: {norm}");
    }
    let same = crate::semantic::cosine(&red, &red_again);
    let different = crate::semantic::cosine(&red, &blue);
    eprintln!("thumbnail cosine: same={same:.4} different={different:.4}");
    assert!(
      same > different,
      "the same image should rank above a different one"
    );
  }

  // -- batch worker ---------------------------------------------------------

  #[derive(Default)]
  struct RecordingSink {
    events: Mutex<Vec<(String, Vec<Value>)>>,
  }

  impl EventSink for RecordingSink {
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

  fn upload(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, bytes).expect("write thumbnail");
    path
  }

  fn seeded_entry(tags: Vec<ai_tags::AiTag>, dismissed: Vec<&str>) -> ai_tags::AiTagEntry {
    ai_tags::AiTagEntry {
      model: "old-model".to_string(),
      created_at: 1,
      tags,
      dismissed: dismissed.into_iter().map(str::to_string).collect(),
    }
  }

  #[test]
  fn tagging_job_saves_classified_tags_and_respects_dismissed() {
    let dir = temp_dir("job");
    let red = upload(&dir, "red.jpg", b"red");
    let blue = upload(&dir, "blue.jpg", b"blue");
    // Existing sidecars: a lower-score tag that must keep its max, and a
    // dismissed tag that must never come back.
    ai_tags::save_ai_tags(
      &dir,
      "red",
      &seeded_entry(vec![ai_tags::AiTag { name: "cat".into(), score: 0.4 }], vec![]),
    )
    .expect("seed red");
    ai_tags::save_ai_tags(
      &dir,
      "blue",
      &seeded_entry(vec![ai_tags::AiTag { name: "cat".into(), score: 0.4 }], vec!["dog"]),
    )
    .expect("seed blue");

    let state = VhaState::new().expect("state");
    let sink = RecordingSink::default();
    let mut examples = HashMap::new();
    examples.insert("cat".to_string(), vec![vec![1.0, 0.0]]);
    examples.insert("dog".to_string(), vec![vec![0.0, 1.0]]);
    let generation = state.background_generation();
    let mut embed = |jpeg: &[u8]| -> Result<Vec<f32>, String> {
      match jpeg {
        b"red" => Ok(vec![1.0, 0.0]),
        b"blue" => Ok(vec![0.0, 1.0]),
        other => Err(format!("unexpected thumbnail {other:?}")),
      }
    };
    run_tagging_job(
      &state,
      &sink,
      &dir,
      vec![("red".to_string(), red), ("blue".to_string(), blue)],
      "test-model",
      &examples,
      0.5,
      generation,
      &mut embed,
    );

    assert_eq!(
      event_names(&sink),
      vec!["tagging-progress", "tagging-done", "tagging-progress", "tagging-done"]
    );
    {
      let events = sink.events.lock().expect("events");
      assert_eq!(
        events[0].1,
        vec![
          Value::from(0u64),
          Value::from(2u64),
          Value::String("red.jpg".into())
        ]
      );
      assert_eq!(events[1].1, vec![Value::String("red".into())]);
      assert_eq!(events[2].1[0], Value::from(1u64));
      assert_eq!(events[2].1[1], Value::from(2u64));
      assert_eq!(events[2].1[2], Value::String("blue.jpg".into()));
      assert_eq!(events[3].1, vec![Value::String("blue".into())]);
    }

    let red_entry = ai_tags::load_ai_tags(&dir, "red").expect("load red").expect("saved");
    assert_eq!(red_entry.model, "test-model");
    assert!(red_entry.created_at > 0);
    assert_eq!(
      red_entry.tags,
      vec![ai_tags::AiTag { name: "cat".into(), score: 1.0 }]
    );
    let blue_entry = ai_tags::load_ai_tags(&dir, "blue").expect("load blue").expect("saved");
    assert_eq!(blue_entry.model, "test-model");
    assert_eq!(
      blue_entry.tags,
      vec![ai_tags::AiTag { name: "cat".into(), score: 0.4 }],
      "a classified tag below threshold keeps the stored score"
    );
    assert_eq!(blue_entry.dismissed, vec!["dog".to_string()]);
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn tagging_job_reports_a_missing_thumbnail_as_an_item_error() {
    let dir = temp_dir("job-error");
    let state = VhaState::new().expect("state");
    let sink = RecordingSink::default();
    let generation = state.background_generation();
    let mut embed = |_: &[u8]| -> Result<Vec<f32>, String> {
      panic!("a missing thumbnail must fail before embedding");
    };
    run_tagging_job(
      &state,
      &sink,
      &dir,
      vec![("missing".to_string(), dir.join("missing.jpg"))],
      "test-model",
      &HashMap::new(),
      0.5,
      generation,
      &mut embed,
    );

    assert_eq!(event_names(&sink), vec!["tagging-progress", "tagging-error"]);
    let events = sink.events.lock().expect("events");
    assert_eq!(events[1].1[0], Value::String("missing".into()));
    assert!(
      events[1].1[1]
        .as_str()
        .is_some_and(|message| message.contains("missing.jpg"))
    );
    drop(events);
    assert!(ai_tags::load_ai_tags(&dir, "missing").expect("load").is_none());
    fs::remove_dir_all(&dir).expect("cleanup");
  }

  #[test]
  fn tagging_job_aborts_with_empty_hash_when_generation_changed() {
    let dir = temp_dir("job-cancel");
    let state = VhaState::new().expect("state");
    let sink = RecordingSink::default();
    let generation = state.background_generation();
    state.cancel_background_work();
    let mut embed = |_: &[u8]| -> Result<Vec<f32>, String> {
      panic!("no thumbnail may be embedded after a cancel");
    };
    run_tagging_job(
      &state,
      &sink,
      &dir,
      vec![("a".to_string(), dir.join("thumb.jpg"))],
      "test-model",
      &HashMap::new(),
      0.5,
      generation,
      &mut embed,
    );
    let events = sink.events.lock().expect("events");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "tagging-error");
    assert_eq!(events[0].1[0], Value::String(String::new()));
    assert!(
      events[0].1[1]
        .as_str()
        .is_some_and(|message| !message.is_empty())
    );
    assert!(!ai_tags::ai_tags_dir(&dir).exists(), "nothing may be saved");
    fs::remove_dir_all(&dir).expect("cleanup");
  }
}
