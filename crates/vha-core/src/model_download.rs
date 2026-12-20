//! One-click face, speech, semantic embedding and AI tagging model
//! downloads: fetch the selected pack's files from their official
//! sources (InsightFace GitHub releases for the buffalo packs, Hugging
//! Face for LVFace-T, the Cohere Transcribe 2 Nano speech model, the
//! EmbeddingGemma 2 embedding model and the DINOv3 tagging model) into
//! their model folders, with progress events and cancellation. The
//! models are never bundled with the app; this only automates the
//! manual placement the README describes, at the user's explicit click.

use std::{
  fs,
  io::{Read, Write},
  path::{Path, PathBuf},
  sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
  },
  time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::{EventSink, state::VhaState};

pub const BUFFALO_L_URL: &str =
  "https://github.com/deepinsight/insightface/releases/download/v0.7/buffalo_l.zip";
pub const BUFFALO_SC_URL: &str =
  "https://github.com/deepinsight/insightface/releases/download/v0.7/buffalo_sc.zip";
pub const LVFACE_T_URL: &str =
  "https://huggingface.co/bytedance-research/LVFace/resolve/main/LVFace-T_Glint360K/LVFace-T_Glint360K.onnx";

/// Pinned SHA-256 of the downloadable artifacts (computed from the
/// official sources; the LVFace value also matches the LFS oid in
/// the Hugging Face API). A mismatch means the download is corrupt,
/// replaced, or upstream changed the file — fail closed and keep any
/// previously working models. Update these deliberately when
/// upstream releases change.
pub const BUFFALO_L_SHA256: &str =
  "80ffe37d8a5940d59a7384c201a2a38d4741f2f3c51eef46ebb28218a7b0ca2f";
pub const BUFFALO_SC_SHA256: &str =
  "57d31b56b6ffa911c8a73cfc1707c73cab76efe7f13b675a05223bf42de47c72";
pub const LVFACE_T_SHA256: &str =
  "bf8da0e1e93c432d9a1d874a9ba0990f5859f970e8864b3990f2f33d11f9cdb3";

fn sha256_hex(digest: &[u8]) -> String {
  digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

const QUALITY_FILES: [&str; 3] = ["det_10g.onnx", "w600k_r50.onnx", "genderage.onnx"];
const LIGHT_FILES: [&str; 2] = ["det_500m.onnx", "w600k_mbf.onnx"];
const LVFACE_REC_FILE: &str = "LVFace-T_Glint360K.onnx";
const LVFACE_DET_FILE: &str = "det_10g.onnx";

pub fn is_downloadable_pack(pack: &str) -> bool {
  matches!(pack, "quality" | "light" | "lvface")
}

fn emit_progress(sink: &dyn EventSink, payload: Value) {
  sink.emit("face-download-progress", vec![payload]);
}

fn progress_payload(pack: &str, stage: &str, received: u64, total: u64, message: &str) -> Value {
  json!({
    "pack": pack,
    "stage": stage,
    "received": received,
    "total": total,
    "message": message,
  })
}

/// Download `url` to `dest` (via a `.part` sibling), emitting progress
/// at most every ~200 ms. Returns Err("cancelled") when the cancel
/// flag is set; the partial file is removed in that case and on error.
fn download_file(
  sink: &dyn EventSink,
  pack: &str,
  url: &str,
  dest: &Path,
  cancel: &AtomicBool,
  expected_sha256: Option<&str>,
) -> Result<(), String> {
  use sha2::Digest;
  let mut hasher = sha2::Sha256::new();
  let client = reqwest::blocking::Client::builder()
    .user_agent("VideoHubApp/3 (face model download)")
    // Bound connection stalls and (generously) the whole transfer so a
    // wedged server cannot pin the single-flight download slot forever.
    .connect_timeout(Duration::from_secs(20))
    .timeout(Duration::from_secs(3600))
    .build()
    .map_err(|error| format!("Cannot create download client: {error}"))?;
  let mut response = client
    .get(url)
    .send()
    .map_err(|error| format!("Download failed for {url}: {error}"))?;
  if !response.status().is_success() {
    return Err(format!("Download of {url} returned {}", response.status()));
  }
  let total = response.content_length().unwrap_or(0);

  if let Some(parent) = dest.parent() {
    fs::create_dir_all(parent)
      .map_err(|error| format!("Cannot create {}: {error}", parent.display()))?;
  }
  let part_path = dest.with_extension("part");
  let mut file = fs::File::create(&part_path)
    .map_err(|error| format!("Cannot create {}: {error}", part_path.display()))?;

  let cleanup = |file: fs::File| {
    drop(file);
    let _ = fs::remove_file(&part_path);
  };

  let mut received: u64 = 0;
  // Option instead of `Instant::now() - 500ms`, which can panic on a
  // freshly booted machine (Instant subtraction underflow).
  let mut last_emit: Option<Instant> = None;
  let mut buffer = vec![0u8; 256 * 1024];
  loop {
    if cancel.load(Ordering::Relaxed) {
      cleanup(file);
      return Err("cancelled".to_string());
    }
    let read = match response.read(&mut buffer) {
      Ok(0) => break,
      Ok(n) => n,
      Err(error) => {
        cleanup(file);
        return Err(format!("Download failed for {url}: {error}"));
      }
    };
    hasher.update(&buffer[..read]);
    if let Err(error) = file.write_all(&buffer[..read]) {
      cleanup(file);
      return Err(format!("Cannot write {}: {error}", part_path.display()));
    }
    received += read as u64;
    let due = last_emit
      .map(|at| at.elapsed() >= Duration::from_millis(200))
      .unwrap_or(true);
    if due {
      last_emit = Some(Instant::now());
      emit_progress(sink, progress_payload(pack, "downloading", received, total, ""));
    }
  }
  if total > 0 && received != total {
    cleanup(file);
    return Err(format!(
      "Download of {url} was incomplete: got {received} of {total} bytes"
    ));
  }
  if let Some(expected) = expected_sha256 {
    let actual = sha256_hex(&hasher.finalize());
    if !actual.eq_ignore_ascii_case(expected) {
      cleanup(file);
      return Err(format!(
        "SHA-256 mismatch for {url}: expected {expected}, got {actual}; refusing to use this file"
      ));
    }
  }
  if let Err(error) = file.sync_all() {
    cleanup(file);
    return Err(format!("Cannot sync {}: {error}", part_path.display()));
  }
  drop(file);
  fs::rename(&part_path, dest)
    .map_err(|error| format!("Cannot move {} into place: {error}", part_path.display()))?;
  emit_progress(sink, progress_payload(pack, "downloading", received, total, ""));
  Ok(())
}

/// Extract only the named entries (matched by file name) from a zip
/// archive into `dest_dir`. Each file is written to a temp sibling and
/// renamed into place, so a failed/cancelled extraction never
/// truncates a previously working model; all `wanted` files must be
/// present afterwards.
fn extract_zip_entries(
  zip_path: &Path,
  dest_dir: &Path,
  wanted: &[&str],
  cancel: &AtomicBool,
) -> Result<(), String> {
  let file = fs::File::open(zip_path)
    .map_err(|error| format!("Cannot open {}: {error}", zip_path.display()))?;
  let mut archive = zip::ZipArchive::new(file)
    .map_err(|error| format!("Cannot read {} as a zip archive: {error}", zip_path.display()))?;
  fs::create_dir_all(dest_dir)
    .map_err(|error| format!("Cannot create {}: {error}", dest_dir.display()))?;
  let mut extracted: Vec<String> = Vec::new();
  for index in 0..archive.len() {
    if cancel.load(Ordering::Relaxed) {
      return Err("cancelled".to_string());
    }
    let mut entry = archive
      .by_index(index)
      .map_err(|error| format!("Cannot read zip entry {index}: {error}"))?;
    let Some(name) = entry
      .enclosed_name()
      .map(|path| path.file_name().map(|name| name.to_string_lossy().to_string()))
    else {
      continue;
    };
    let Some(name) = name else { continue };
    if !wanted.contains(&name.as_str()) {
      continue;
    }
    let out_path = dest_dir.join(&name);
    let tmp_path = dest_dir.join(format!(".tmp-{name}"));
    {
      let mut out = fs::File::create(&tmp_path)
        .map_err(|error| format!("Cannot create {}: {error}", tmp_path.display()))?;
      std::io::copy(&mut entry, &mut out)
        .map_err(|error| format!("Cannot extract {name}: {error}"))?;
      out.sync_all()
        .map_err(|error| format!("Cannot sync {name}: {error}"))?;
    }
    fs::rename(&tmp_path, &out_path)
      .map_err(|error| format!("Cannot move {name} into place: {error}"))?;
    extracted.push(name);
  }
  let missing: Vec<&str> = wanted
    .iter()
    .filter(|name| !extracted.iter().any(|done| done == *name))
    .copied()
    .collect();
  if !missing.is_empty() {
    return Err(format!(
      "{} is missing expected model files: {}",
      zip_path.display(),
      missing.join(", ")
    ));
  }
  Ok(())
}

/// Download a buffalo pack zip and extract its model files into
/// `models_root/<dest_pack>`. `label` is the pack name reported in
/// progress events and may differ from the destination (the lvface
/// flow downloads the quality zip but reports it under "lvface").
fn download_buffalo_pack(
  sink: &dyn EventSink,
  label: &str,
  dest_pack: &str,
  url: &str,
  files: &[&str],
  models_root: &Path,
  cancel: &AtomicBool,
  expected_sha256: &str,
) -> Result<(), String> {
  let temp_zip = models_root.join(format!(".download-{dest_pack}.zip"));
  let result = download_file(sink, label, url, &temp_zip, cancel, Some(expected_sha256)).and_then(|()| {
    emit_progress(sink, progress_payload(label, "extracting", 0, 0, ""));
    extract_zip_entries(&temp_zip, &models_root.join(dest_pack), files, cancel)
  });
  let _ = fs::remove_file(&temp_zip);
  result
}

/// Make sure the lvface folder has det_10g.onnx: copy it from the
/// quality pack when present, otherwise download the quality pack
/// (which also leaves quality ready to use) and copy it over.
fn ensure_lvface_detector(
  sink: &dyn EventSink,
  models_root: &Path,
  cancel: &AtomicBool,
) -> Result<(), String> {
  let lvface_det = models_root.join("lvface").join(LVFACE_DET_FILE);
  if lvface_det.is_file() {
    return Ok(());
  }
  let quality_det = models_root.join("quality").join(LVFACE_DET_FILE);
  if !quality_det.is_file() {
    // The zip's files must land in quality/ (where the copy below
    // reads det_10g.onnx from), while progress reports under lvface.
    download_buffalo_pack(sink, "lvface", "quality", BUFFALO_L_URL, &QUALITY_FILES, models_root, cancel, BUFFALO_L_SHA256)?;
  }
  let lvface_dir = models_root.join("lvface");
  fs::create_dir_all(&lvface_dir)
    .map_err(|error| format!("Cannot create lvface folder: {error}"))?;
  // Copy via a temp sibling + rename so an interrupted copy cannot
  // leave a partial det_10g.onnx that the is_file() guard above would
  // later accept as a usable detector. The pid suffix keeps the temp
  // name from colliding across processes (downloads are single-flight
  // within a process).
  let tmp_path = lvface_dir.join(format!(".det-copy-{}.tmp", std::process::id()));
  let copied = (|| -> Result<(), String> {
    let mut src = fs::File::open(&quality_det).map_err(|error| {
      format!("Cannot copy the detector into the lvface folder: {error}")
    })?;
    let mut out = fs::File::create(&tmp_path).map_err(|error| {
      format!("Cannot copy the detector into the lvface folder: {error}")
    })?;
    std::io::copy(&mut src, &mut out).map_err(|error| {
      format!("Cannot copy the detector into the lvface folder: {error}")
    })?;
    out.sync_all()
      .map_err(|error| format!("Cannot sync {}: {error}", tmp_path.display()))?;
    Ok(())
  })();
  if let Err(error) = copied {
    let _ = fs::remove_file(&tmp_path);
    return Err(error);
  }
  if let Err(error) = fs::rename(&tmp_path, &lvface_det) {
    let _ = fs::remove_file(&tmp_path);
    return Err(format!("Cannot move {} into place: {error}", tmp_path.display()));
  }
  Ok(())
}

/// Run the full download for `pack` into `models_root`, emitting
/// `face-download-progress` events. Designed to run on a background
/// thread; pair with the VhaState begin/cancel/finish bookkeeping.
pub fn run_download(
  sink: &dyn EventSink,
  pack: &str,
  models_root: &Path,
  cancel: &Arc<AtomicBool>,
) -> Result<(), String> {
  fs::create_dir_all(models_root)
    .map_err(|error| format!("Cannot create {}: {error}", models_root.display()))?;

  match pack {
    "quality" => download_buffalo_pack(sink, pack, pack, BUFFALO_L_URL, &QUALITY_FILES, models_root, cancel, BUFFALO_L_SHA256)?,
    "light" => download_buffalo_pack(sink, pack, pack, BUFFALO_SC_URL, &LIGHT_FILES, models_root, cancel, BUFFALO_SC_SHA256)?,
    "lvface" => {
      download_file(
        sink,
        pack,
        LVFACE_T_URL,
        &models_root.join("lvface").join(LVFACE_REC_FILE),
        cancel,
        Some(LVFACE_T_SHA256),
      )?;
      ensure_lvface_detector(sink, models_root, cancel)?;
    }
    _ => return Err(format!("Unknown model pack: {pack}")),
  }

  // Verify the pack is actually usable afterwards (detector +
  // recognizer present), so a truncated or changed archive is
  // reported instead of silently leaving a broken pack behind.
  let info = crate::face::pack_info(pack);
  let pack_dir: PathBuf = models_root.join(pack);
  for required in [info.det_file, info.rec_file] {
    if !pack_dir.join(required).is_file() {
      return Err(format!(
        "Download finished but {required} is missing from {}",
        pack_dir.display()
      ));
    }
  }
  emit_progress(sink, progress_payload(pack, "done", 0, 0, ""));
  Ok(())
}

/// Folder name of the speech model under `asr-models/`.
const ASR_MODEL_NAME: &str = "cohere-transcribe-2.0-nano";
/// Pack label reported in progress events for the speech model.
const ASR_PACK_LABEL: &str = "asr";
/// Pinned Hugging Face revision (commit hash) of the speech model
/// repository. `main` moves, so every URL below resolves this exact
/// revision and the expected sizes are the ones at that revision.
pub const ASR_MODEL_REVISION: &str = "d99838e261282b5198596c33d7a106ca66230ff0";

/// The speech model files and their download URLs. The model is
/// Apache-2.0 licensed and is never bundled with the app: it is fetched
/// from Hugging Face only when the user asks for it.
static ASR_MODEL_FILES: [(&str, &str); 4] = [
  (
    "config.json",
    "https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano/resolve/d99838e261282b5198596c33d7a106ca66230ff0/config.json",
  ),
  (
    "processor_config.json",
    "https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano/resolve/d99838e261282b5198596c33d7a106ca66230ff0/processor_config.json",
  ),
  (
    "tokenizer.json",
    "https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano/resolve/d99838e261282b5198596c33d7a106ca66230ff0/tokenizer.json",
  ),
  (
    "model.safetensors",
    "https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano/resolve/d99838e261282b5198596c33d7a106ca66230ff0/model.safetensors",
  ),
];

/// Expected byte size of each speech model file at
/// [`ASR_MODEL_REVISION`]. A mismatch means the download is corrupt or
/// the revision changed; the file is removed instead of being used.
const ASR_MODEL_SIZES: [(&str, u64); 4] = [
  ("config.json", 1936),
  ("processor_config.json", 1187),
  ("tokenizer.json", 1_816_684),
  ("model.safetensors", 912_147_414),
];

/// Known SHA-256 values at [`ASR_MODEL_REVISION`], verified while the
/// file streams in. `model.safetensors` is the LFS object id published
/// by Hugging Face; the small JSON/tokenizer files are not LFS objects,
/// so their digests were computed from the files served at the pinned
/// revision.
const ASR_MODEL_SHA256: [(&str, &str); 4] = [
  (
    "config.json",
    "257e3681520efc671c34dc065cb04efdb93cb0688ace7654ea2662e5ee506d95",
  ),
  (
    "processor_config.json",
    "c6b8badb39b4621af0348edf9c2fca088ff178d8b6e664933c5023ced493b773",
  ),
  (
    "tokenizer.json",
    "e1d0e811976d86979b8d4320d26b52c626b45588b1d9bb39846613bdb054fee5",
  ),
  (
    "model.safetensors",
    "4b59b6cec716eb988ac7e2e519293d42c5ddd6c615f58914849508f6d2bedc14",
  ),
];

/// A downloadable model's file table: the pack label reported in
/// progress events, file name/URL pairs, and the pinned sizes and
/// digests used to reject corrupt or replaced downloads.
struct ModelFileSet {
  label: &'static str,
  files: &'static [(&'static str, &'static str)],
  sizes: &'static [(&'static str, u64)],
  digests: &'static [(&'static str, &'static str)],
}

impl ModelFileSet {
  fn expected_size(&self, name: &str) -> Option<u64> {
    self
      .sizes
      .iter()
      .find(|(known, _)| *known == name)
      .map(|(_, size)| *size)
  }

  fn expected_sha256(&self, name: &str) -> Option<&'static str> {
    self
      .digests
      .iter()
      .find(|(known, _)| *known == name)
      .map(|(_, digest)| *digest)
  }
}

fn asr_file_set() -> ModelFileSet {
  ModelFileSet {
    label: ASR_PACK_LABEL,
    files: &ASR_MODEL_FILES,
    sizes: &ASR_MODEL_SIZES,
    digests: &ASR_MODEL_SHA256,
  }
}

/// File name / URL pairs for the speech model, in download order.
pub fn asr_model_files() -> &'static [(&'static str, &'static str)] {
  &ASR_MODEL_FILES
}

/// Resolve the speech model folder under an explicit user data
/// directory: the portable executable directory when the build set
/// one, else the app settings directory `<config>/video-hub-app-2`
/// (the same base `VhaState` uses for settings.json).
fn asr_model_dir_with(
  portable: Option<PathBuf>,
  config: Option<PathBuf>,
) -> Result<PathBuf, String> {
  let base = match portable {
    Some(dir) => dir,
    None => config
      .ok_or_else(|| "Cannot determine the operating system configuration directory".to_string())?
      .join("video-hub-app-2"),
  };
  Ok(base.join("asr-models").join(ASR_MODEL_NAME))
}

/// Where the speech model files live:
/// `<userData>/asr-models/cohere-transcribe-2.0-nano/`, with `userData`
/// being `PORTABLE_EXECUTABLE_DIR` in a portable build and otherwise the
/// app settings directory.
pub fn asr_model_dir() -> Result<PathBuf, String> {
  asr_model_dir_with(
    std::env::var_os("PORTABLE_EXECUTABLE_DIR").map(PathBuf::from),
    dirs::config_dir(),
  )
}

/// A file counts as already downloaded when it is a non-empty regular
/// file: empty leftovers from an interrupted write are fetched again.
pub fn model_file_ready(path: &Path) -> bool {
  fs::metadata(path)
    .map(|meta| meta.is_file() && meta.len() > 0)
    .unwrap_or(false)
}

/// Fetch every file of `set` into `dir`, skipping files that are
/// already present, then verify all of them exist. Downloads are
/// checked against the pinned size (and digest where known). Emits the
/// same `face-download-progress` payloads as the face packs, under the
/// set's pack label.
fn download_model_files(
  sink: &dyn EventSink,
  dir: &Path,
  cancel: &AtomicBool,
  set: &ModelFileSet,
) -> Result<(), String> {
  fs::create_dir_all(dir).map_err(|error| format!("Cannot create {}: {error}", dir.display()))?;
  for &(name, url) in set.files.iter() {
    if cancel.load(Ordering::Relaxed) {
      return Err("cancelled".to_string());
    }
    let dest = dir.join(name);
    let expected_size = set.expected_size(name);
    if model_file_ready(&dest) {
      continue;
    }
    download_file(
      sink,
      set.label,
      url,
      &dest,
      cancel,
      set.expected_sha256(name),
    )?;
    if let Some(size) = expected_size {
      let actual = fs::metadata(&dest).map(|meta| meta.len()).unwrap_or(0);
      if actual != size {
        let _ = fs::remove_file(&dest);
        return Err(format!(
          "Downloaded {name} has {actual} bytes, expected {size}; refusing to use this file"
        ));
      }
    }
  }
  for &(name, _) in set.files.iter() {
    if !model_file_ready(&dir.join(name)) {
      return Err(format!(
        "Download finished but {name} is missing from {}",
        dir.display()
      ));
    }
  }
  emit_progress(sink, progress_payload(set.label, "done", 0, 0, ""));
  Ok(())
}

fn download_asr_files(sink: &dyn EventSink, dir: &Path, cancel: &AtomicBool) -> Result<(), String> {
  download_model_files(sink, dir, cancel, &asr_file_set())
}

/// Download the speech model into `asr_model_dir()`, skipping files
/// already present and emitting `face-download-progress` events (pack
/// "asr"). Shares the single-flight model-download slot with the face
/// packs, so a second request while one runs is ignored. Designed to
/// run on a background thread; pair with the VhaState begin/finish
/// bookkeeping done here.
pub fn download_asr_model(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
) -> Result<(), String> {
  let Some(cancel) = state.begin_model_download() else {
    return Ok(());
  };
  let result =
    asr_model_dir().and_then(|dir| download_asr_files(sink.as_ref(), &dir, &cancel));
  state.finish_model_download();
  if let Err(error) = &result {
    let stage = if error == "cancelled" { "cancelled" } else { "error" };
    emit_progress(
      sink.as_ref(),
      progress_payload(
        ASR_PACK_LABEL,
        stage,
        0,
        0,
        if stage == "error" { error } else { "" },
      ),
    );
  }
  result
}

/// Folder name of the semantic embedding model under `semantic-models/`.
const SEMANTIC_MODEL_NAME: &str = "embeddinggemma-2";
/// Pack label reported in progress events for the semantic model.
const SEMANTIC_PACK_LABEL: &str = "semantic";
/// Pinned Hugging Face revision (commit hash) of the semantic embedding
/// model repository. `main` moves, so every URL below resolves this exact
/// revision and the sizes and digests belong to it.
pub const SEMANTIC_MODEL_REVISION: &str = "daa72c51243991dfcaf9f9137d2c573d8f7790c0";

/// The semantic embedding model files and their download URLs. The
/// model is Apache-2.0 licensed and is never bundled with the app: it is
/// fetched from Hugging Face only when the user asks for it. The ONNX
/// graphs keep their weights in the sibling `*_data` files, so those are
/// downloaded next to them under the names the graphs reference.
static SEMANTIC_MODEL_FILES: [(&str, &str); 7] = [
  (
    "config.json",
    "https://huggingface.co/onnx-community/embeddinggemma-2-ONNX/resolve/daa72c51243991dfcaf9f9137d2c573d8f7790c0/config.json",
  ),
  (
    "tokenizer.json",
    "https://huggingface.co/onnx-community/embeddinggemma-2-ONNX/resolve/daa72c51243991dfcaf9f9137d2c573d8f7790c0/tokenizer.json",
  ),
  (
    "tokenizer_config.json",
    "https://huggingface.co/onnx-community/embeddinggemma-2-ONNX/resolve/daa72c51243991dfcaf9f9137d2c573d8f7790c0/tokenizer_config.json",
  ),
  (
    "model.onnx",
    "https://huggingface.co/onnx-community/embeddinggemma-2-ONNX/resolve/daa72c51243991dfcaf9f9137d2c573d8f7790c0/onnx/model.onnx",
  ),
  (
    "model.onnx_data",
    "https://huggingface.co/onnx-community/embeddinggemma-2-ONNX/resolve/daa72c51243991dfcaf9f9137d2c573d8f7790c0/onnx/model.onnx_data",
  ),
  (
    "vision_encoder.onnx",
    "https://huggingface.co/onnx-community/embeddinggemma-2-ONNX/resolve/daa72c51243991dfcaf9f9137d2c573d8f7790c0/onnx/vision_encoder.onnx",
  ),
  (
    "vision_encoder.onnx_data",
    "https://huggingface.co/onnx-community/embeddinggemma-2-ONNX/resolve/daa72c51243991dfcaf9f9137d2c573d8f7790c0/onnx/vision_encoder.onnx_data",
  ),
];

/// Expected byte size of each semantic model file at
/// [`SEMANTIC_MODEL_REVISION`]. A mismatch means the download is corrupt
/// or the revision changed; the file is removed instead of being used.
const SEMANTIC_MODEL_SIZES: [(&str, u64); 7] = [
  ("config.json", 5_031),
  ("tokenizer.json", 32_170_510),
  ("tokenizer_config.json", 1_599),
  ("model.onnx", 421_421),
  ("model.onnx_data", 1_084_170_240),
  ("vision_encoder.onnx", 121_253),
  ("vision_encoder.onnx_data", 671_026_176),
];

/// Known SHA-256 values at [`SEMANTIC_MODEL_REVISION`], verified while
/// the file streams in. The ONNX graphs, their weight files and the
/// tokenizer are LFS objects, so their digests are the object ids
/// published by Hugging Face; the small JSON files are not LFS objects,
/// so their digests were computed from the files served at the pinned
/// revision.
const SEMANTIC_MODEL_SHA256: [(&str, &str); 7] = [
  (
    "config.json",
    "8d011bfe08b5e345bbe0b81e5c6fd02c381920b345b986047bc2a33ce7b90d1d",
  ),
  (
    "tokenizer.json",
    "4d777ef5bdc1aa36227abdfb77c3e49e7b9c892d16e1b6bda41c393504828be4",
  ),
  (
    "tokenizer_config.json",
    "17bd5d6e9364ca49a534e1502076593317c298d4a663623091ed45388f004874",
  ),
  (
    "model.onnx",
    "bc47de15f81208a5c99e5ab10f746d5e33b51ea228b7dc0bef9c133a94f1c1c3",
  ),
  (
    "model.onnx_data",
    "9fd452bfc6916e5a92f080f8dada35598ca4512b21c65897d4c5974d5f9630a2",
  ),
  (
    "vision_encoder.onnx",
    "a3fb44f8b5b152cfee6afe16e2cd69e774b7e1d3b822d1db1190ddf7b08b575e",
  ),
  (
    "vision_encoder.onnx_data",
    "ca8d28c99feb8129618f141978a27adae25090e0dadb68a30c235e191c01e37e",
  ),
];

fn semantic_file_set() -> ModelFileSet {
  ModelFileSet {
    label: SEMANTIC_PACK_LABEL,
    files: &SEMANTIC_MODEL_FILES,
    sizes: &SEMANTIC_MODEL_SIZES,
    digests: &SEMANTIC_MODEL_SHA256,
  }
}

/// File name / URL pairs for the semantic embedding model, in download
/// order.
pub fn semantic_model_files() -> &'static [(&'static str, &'static str)] {
  &SEMANTIC_MODEL_FILES
}

/// Resolve the semantic model folder under explicit roots, the same way
/// the speech model folder is resolved.
fn semantic_model_dir_with(
  portable: Option<PathBuf>,
  config: Option<PathBuf>,
) -> Result<PathBuf, String> {
  let base = match portable {
    Some(dir) => dir,
    None => config
      .ok_or_else(|| "Cannot determine the operating system configuration directory".to_string())?
      .join("video-hub-app-2"),
  };
  Ok(base.join("semantic-models").join(SEMANTIC_MODEL_NAME))
}

/// Where the semantic embedding model files live:
/// `<userData>/semantic-models/embeddinggemma-2/`, with `userData` being
/// `PORTABLE_EXECUTABLE_DIR` in a portable build and otherwise the app
/// settings directory.
pub fn semantic_model_dir() -> Result<PathBuf, String> {
  semantic_model_dir_with(
    std::env::var_os("PORTABLE_EXECUTABLE_DIR").map(PathBuf::from),
    dirs::config_dir(),
  )
}

fn download_semantic_files(
  sink: &dyn EventSink,
  dir: &Path,
  cancel: &AtomicBool,
) -> Result<(), String> {
  download_model_files(sink, dir, cancel, &semantic_file_set())
}

/// Download the semantic embedding model into [`semantic_model_dir()`],
/// skipping files already present and emitting `face-download-progress`
/// events (pack "semantic"). Shares the single-flight model-download
/// slot with the face packs and the speech model. Designed to run on a
/// background thread; pair with the VhaState begin/finish bookkeeping
/// done here.
pub fn download_semantic_model(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
) -> Result<(), String> {
  let Some(cancel) = state.begin_model_download() else {
    return Ok(());
  };
  let result =
    semantic_model_dir().and_then(|dir| download_semantic_files(sink.as_ref(), &dir, &cancel));
  state.finish_model_download();
  if let Err(error) = &result {
    let stage = if error == "cancelled" { "cancelled" } else { "error" };
    emit_progress(
      sink.as_ref(),
      progress_payload(
        SEMANTIC_PACK_LABEL,
        stage,
        0,
        0,
        if stage == "error" { error } else { "" },
      ),
    );
  }
  result
}

/// Folder name of the AI tagging model under `tagging-models/`.
const TAGGING_MODEL_NAME: &str = "dinov3-vits16";
/// Pack label reported in progress events for the tagging model.
const TAGGING_PACK_LABEL: &str = "tagging";
/// Pinned Hugging Face revision (commit hash) of the AI tagging model
/// repository. `main` moves, so every URL below resolves this exact
/// revision and the sizes and digests belong to it.
pub const TAGGING_MODEL_REVISION: &str = "48988dfe73065df8d6f5ccc0edc7c8bcf307de41";

/// The AI tagging model files and their download URLs. The ONNX graph
/// keeps its weights in the sibling `model.onnx_data` file, so both are
/// downloaded under the names the graph references.
static TAGGING_MODEL_FILES: [(&str, &str); 2] = [
  (
    "model.onnx",
    "https://huggingface.co/onnx-community/dinov3-vits16-pretrain-lvd1689m-ONNX/resolve/48988dfe73065df8d6f5ccc0edc7c8bcf307de41/onnx/model.onnx",
  ),
  (
    "model.onnx_data",
    "https://huggingface.co/onnx-community/dinov3-vits16-pretrain-lvd1689m-ONNX/resolve/48988dfe73065df8d6f5ccc0edc7c8bcf307de41/onnx/model.onnx_data",
  ),
];

/// Expected byte size of each tagging model file at
/// [`TAGGING_MODEL_REVISION`]. A mismatch means the download is corrupt
/// or the revision changed; the file is removed instead of being used.
const TAGGING_MODEL_SIZES: [(&str, u64); 2] = [
  ("model.onnx", 137_969),
  ("model.onnx_data", 86_347_776),
];

/// Known SHA-256 values at [`TAGGING_MODEL_REVISION`], verified while
/// each file streams in. Both ONNX files are LFS objects, so their
/// digests are the object ids published by Hugging Face.
const TAGGING_MODEL_SHA256: [(&str, &str); 2] = [
  (
    "model.onnx",
    "bb75e9e30ff382ecdbd150266445ab41272be4acc85fd3563218dd89781e36da",
  ),
  (
    "model.onnx_data",
    "1eff0bb9f4fdef831ca61c8bc2b5c88d8cc21ef4756d3b483d9b9c15d8d5d27f",
  ),
];

fn tagging_file_set() -> ModelFileSet {
  ModelFileSet {
    label: TAGGING_PACK_LABEL,
    files: &TAGGING_MODEL_FILES,
    sizes: &TAGGING_MODEL_SIZES,
    digests: &TAGGING_MODEL_SHA256,
  }
}

/// File name / URL pairs for the AI tagging model, in download order.
pub fn tagging_model_files() -> &'static [(&'static str, &'static str)] {
  &TAGGING_MODEL_FILES
}

/// Resolve the AI tagging model folder under explicit roots, the same
/// way the speech model folder is resolved.
fn tagging_model_dir_with(
  portable: Option<PathBuf>,
  config: Option<PathBuf>,
) -> Result<PathBuf, String> {
  let base = match portable {
    Some(dir) => dir,
    None => config
      .ok_or_else(|| "Cannot determine the operating system configuration directory".to_string())?
      .join("video-hub-app-2"),
  };
  Ok(base.join("tagging-models").join(TAGGING_MODEL_NAME))
}

/// Where the AI tagging model files live:
/// `<userData>/tagging-models/dinov3-vits16/`, with `userData` being
/// `PORTABLE_EXECUTABLE_DIR` in a portable build and otherwise the app
/// settings directory.
pub fn tagging_model_dir() -> Result<PathBuf, String> {
  tagging_model_dir_with(
    std::env::var_os("PORTABLE_EXECUTABLE_DIR").map(PathBuf::from),
    dirs::config_dir(),
  )
}

fn download_tagging_files(
  sink: &dyn EventSink,
  dir: &Path,
  cancel: &AtomicBool,
) -> Result<(), String> {
  download_model_files(sink, dir, cancel, &tagging_file_set())
}

/// Download the AI tagging model into [`tagging_model_dir()`], skipping
/// files already present and emitting `face-download-progress` events
/// (pack "tagging"). Shares the single-flight model-download slot with
/// the other model packs. Designed to run on a background thread; pair
/// with the VhaState begin/finish bookkeeping done here.
pub fn download_tagging_model(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
) -> Result<(), String> {
  let Some(cancel) = state.begin_model_download() else {
    return Ok(());
  };
  let result =
    tagging_model_dir().and_then(|dir| download_tagging_files(sink.as_ref(), &dir, &cancel));
  state.finish_model_download();
  if let Err(error) = &result {
    let stage = if error == "cancelled" { "cancelled" } else { "error" };
    emit_progress(
      sink.as_ref(),
      progress_payload(
        TAGGING_PACK_LABEL,
        stage,
        0,
        0,
        if stage == "error" { error } else { "" },
      ),
    );
  }
  result
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn sha256_hex_matches_known_vector_and_detects_mismatch() {
    use sha2::Digest;
    let mut hasher = sha2::Sha256::new();
    hasher.update(b"abc");
    let digest = hasher.finalize();
    // NIST example digest for "abc".
    assert_eq!(
      sha256_hex(&digest),
      "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert!(sha256_hex(&digest) != BUFFALO_L_SHA256);
  }

  /// Records every (channel, args) pair emitted through the sink so
  /// tests can pin the exact wire shape without a shell handle.
  #[derive(Default)]
  struct CollectingSink {
    events: std::sync::Mutex<Vec<(String, Vec<Value>)>>,
  }

  impl crate::EventSink for CollectingSink {
    fn emit(&self, channel: &str, args: Vec<Value>) {
      self.events.lock().expect("sink lock").push((channel.to_string(), args));
    }
  }

  #[test]
  fn emit_progress_reports_stages_through_sink() {
    let sink = CollectingSink::default();
    emit_progress(&sink, progress_payload("light", "downloading", 123, 456, ""));
    emit_progress(&sink, progress_payload("light", "extracting", 0, 0, ""));
    emit_progress(&sink, progress_payload("light", "done", 0, 0, ""));
    let events = sink.events.lock().expect("sink lock");
    assert_eq!(events.len(), 3);
    for (channel, _) in events.iter() {
      assert_eq!(channel, "face-download-progress");
    }
    assert_eq!(
      events[0].1,
      vec![json!({
        "pack": "light",
        "stage": "downloading",
        "received": 123,
        "total": 456,
        "message": "",
      })]
    );
    assert_eq!(
      events[1].1,
      vec![json!({
        "pack": "light",
        "stage": "extracting",
        "received": 0,
        "total": 0,
        "message": "",
      })]
    );
    assert_eq!(
      events[2].1,
      vec![json!({
        "pack": "light",
        "stage": "done",
        "received": 0,
        "total": 0,
        "message": "",
      })]
    );
  }

  #[test]
  fn only_known_packs_are_downloadable() {
    assert!(is_downloadable_pack("quality"));
    assert!(is_downloadable_pack("light"));
    assert!(is_downloadable_pack("lvface"));
    assert!(!is_downloadable_pack("buffalo_l"));
    assert!(!is_downloadable_pack(""));
  }

  #[test]
  fn asr_model_dir_resolves_portable_and_settings_roots() {
    let portable = std::env::temp_dir().join("vha-asr-portable");
    let config = std::env::temp_dir().join("vha-asr-config");
    let model = Path::new("asr-models").join("cohere-transcribe-2.0-nano");
    assert_eq!(
      asr_model_dir_with(Some(portable.clone()), Some(config.clone())).expect("portable"),
      portable.join(&model)
    );
    assert_eq!(
      asr_model_dir_with(None, Some(config.clone())).expect("settings dir"),
      config.join("video-hub-app-2").join(&model)
    );
    assert!(asr_model_dir_with(None, None).is_err());
  }

  #[test]
  fn asr_model_files_lists_pinned_hugging_face_urls() {
    let files = asr_model_files();
    assert_eq!(
      files.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
      vec![
        "config.json",
        "processor_config.json",
        "tokenizer.json",
        "model.safetensors"
      ]
    );
    let prefix = format!(
      "https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano/resolve/{ASR_MODEL_REVISION}/"
    );
    for (name, url) in files {
      assert!(
        url.starts_with(&prefix),
        "{url} should resolve the pinned revision {ASR_MODEL_REVISION}"
      );
      assert!(!url.contains("/resolve/main/"), "{url} must not follow main");
      assert!(url.ends_with(&format!("/{name}")), "{url} should end with {name}");
      assert!(asr_file_set().expected_size(name).is_some(), "{name} should have a pinned size");
    }
    // Every file has a pinned digest at the revision.
    for (name, _) in files {
      assert!(
        asr_file_set().expected_sha256(name).is_some(),
        "{name} should have a pinned digest"
      );
    }
    assert_eq!(
      asr_file_set().expected_sha256("config.json"),
      Some("257e3681520efc671c34dc065cb04efdb93cb0688ace7654ea2662e5ee506d95")
    );
    assert_eq!(
      asr_file_set().expected_sha256("model.safetensors"),
      Some("4b59b6cec716eb988ac7e2e519293d42c5ddd6c615f58914849508f6d2bedc14")
    );
    assert_eq!(asr_file_set().expected_size("model.safetensors"), Some(912_147_414));
  }

  #[test]
  fn semantic_model_dir_resolves_portable_and_settings_roots() {
    let portable = std::env::temp_dir().join("vha-semantic-portable");
    let config = std::env::temp_dir().join("vha-semantic-config");
    let model = Path::new("semantic-models").join("embeddinggemma-2");
    assert_eq!(
      semantic_model_dir_with(Some(portable.clone()), Some(config.clone())).expect("portable"),
      portable.join(&model)
    );
    assert_eq!(
      semantic_model_dir_with(None, Some(config.clone())).expect("settings dir"),
      config.join("video-hub-app-2").join(&model)
    );
    assert!(semantic_model_dir_with(None, None).is_err());
  }

  #[test]
  fn semantic_model_files_lists_pinned_hugging_face_urls() {
    let files = semantic_model_files();
    assert_eq!(
      files.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
      vec![
        "config.json",
        "tokenizer.json",
        "tokenizer_config.json",
        "model.onnx",
        "model.onnx_data",
        "vision_encoder.onnx",
        "vision_encoder.onnx_data"
      ]
    );
    let prefix = format!(
      "https://huggingface.co/onnx-community/embeddinggemma-2-ONNX/resolve/{SEMANTIC_MODEL_REVISION}/"
    );
    for (name, url) in files {
      assert!(
        url.starts_with(&prefix),
        "{url} should resolve the pinned revision {SEMANTIC_MODEL_REVISION}"
      );
      assert!(!url.contains("/resolve/main/"), "{url} must not follow main");
      assert!(url.ends_with(&format!("/{name}")), "{url} should end with {name}");
      assert!(
        semantic_file_set().expected_size(name).is_some(),
        "{name} should have a pinned size"
      );
      assert!(
        semantic_file_set().expected_sha256(name).is_some(),
        "{name} should have a pinned digest"
      );
    }
    // The ONNX graphs and their weight files live under onnx/ upstream.
    for name in [
      "model.onnx",
      "model.onnx_data",
      "vision_encoder.onnx",
      "vision_encoder.onnx_data",
    ] {
      let url = files
        .iter()
        .find(|(file, _)| *file == name)
        .map(|(_, url)| *url)
        .expect(name);
      assert!(url.contains("/onnx/"), "{url}");
    }
    assert_eq!(
      semantic_file_set().expected_size("model.onnx_data"),
      Some(1_084_170_240)
    );
    assert_eq!(
      semantic_file_set().expected_sha256("model.onnx_data"),
      Some("9fd452bfc6916e5a92f080f8dada35598ca4512b21c65897d4c5974d5f9630a2")
    );
  }

  #[test]
  fn semantic_download_skips_files_already_present() {
    let root = std::env::temp_dir().join(format!("vha-semantic-skip-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create test dir");
    for (name, _) in semantic_model_files() {
      fs::write(root.join(name), b"already here").expect("seed file");
    }
    let sink = CollectingSink::default();
    download_semantic_files(&sink, &root, &AtomicBool::new(false)).expect("skip everything");
    let events = sink.events.lock().expect("sink lock");
    assert_eq!(events.len(), 1, "no download events when every file exists");
    assert_eq!(events[0].0, "face-download-progress");
    assert_eq!(events[0].1[0]["stage"], json!("done"));
    assert_eq!(events[0].1[0]["pack"], json!("semantic"));
    drop(events);
    fs::remove_dir_all(root).expect("cleanup");
  }

  /// Real end-to-end download of the semantic embedding model from
  /// Hugging Face. Ignored by default: needs network access and a
  /// ~1.8 GB transfer. Run with:
  /// cargo test --manifest-path crates/vha-core/Cargo.toml download_semantic_model_end_to_end -- --ignored
  #[test]
  #[ignore]
  fn download_semantic_model_end_to_end() {
    let root = std::env::temp_dir().join(format!("vha-semantic-dl-e2e-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let sink = CollectingSink::default();
    download_semantic_files(&sink, &root, &AtomicBool::new(false)).expect("download");
    for (name, _) in semantic_model_files() {
      assert!(model_file_ready(&root.join(name)), "{name} should be downloaded");
    }
    fs::remove_dir_all(root).expect("cleanup");
  }

  #[test]
  fn tagging_model_dir_resolves_portable_and_settings_roots() {
    let portable = std::env::temp_dir().join("vha-tagging-portable");
    let config = std::env::temp_dir().join("vha-tagging-config");
    let model = Path::new("tagging-models").join("dinov3-vits16");
    assert_eq!(
      tagging_model_dir_with(Some(portable.clone()), Some(config.clone())).expect("portable"),
      portable.join(&model)
    );
    assert_eq!(
      tagging_model_dir_with(None, Some(config.clone())).expect("settings dir"),
      config.join("video-hub-app-2").join(&model)
    );
    assert!(tagging_model_dir_with(None, None).is_err());
  }

  #[test]
  fn tagging_model_files_lists_pinned_hugging_face_urls() {
    let files = tagging_model_files();
    assert_eq!(
      files.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
      vec!["model.onnx", "model.onnx_data"]
    );
    let prefix = format!(
      "https://huggingface.co/onnx-community/dinov3-vits16-pretrain-lvd1689m-ONNX/resolve/{TAGGING_MODEL_REVISION}/"
    );
    for (name, url) in files {
      assert!(
        url.starts_with(&prefix),
        "{url} should resolve the pinned revision {TAGGING_MODEL_REVISION}"
      );
      assert!(!url.contains("/resolve/main/"), "{url} must not follow main");
      assert!(url.ends_with(&format!("/{name}")), "{url} should end with {name}");
      assert!(
        tagging_file_set().expected_size(name).is_some(),
        "{name} should have a pinned size"
      );
      assert!(
        tagging_file_set().expected_sha256(name).is_some(),
        "{name} should have a pinned digest"
      );
    }
    assert_eq!(
      tagging_file_set().expected_size("model.onnx_data"),
      Some(86_347_776)
    );
    assert_eq!(
      tagging_file_set().expected_sha256("model.onnx_data"),
      Some("1eff0bb9f4fdef831ca61c8bc2b5c88d8cc21ef4756d3b483d9b9c15d8d5d27f")
    );
  }

  #[test]
  fn tagging_download_skips_files_already_present() {
    let root = std::env::temp_dir().join(format!("vha-tagging-skip-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create test dir");
    for (name, _) in tagging_model_files() {
      fs::write(root.join(name), b"already here").expect("seed file");
    }
    let sink = CollectingSink::default();
    download_tagging_files(&sink, &root, &AtomicBool::new(false)).expect("skip everything");
    let events = sink.events.lock().expect("sink lock");
    assert_eq!(events.len(), 1, "no download events when every file exists");
    assert_eq!(events[0].0, "face-download-progress");
    assert_eq!(events[0].1[0]["stage"], json!("done"));
    assert_eq!(events[0].1[0]["pack"], json!("tagging"));
    drop(events);
    fs::remove_dir_all(root).expect("cleanup");
  }

  /// Real end-to-end download of the AI tagging model from Hugging
  /// Face. Ignored by default: needs network access and an ~82 MB
  /// transfer. Run with:
  /// cargo test --manifest-path crates/vha-core/Cargo.toml download_tagging_model_end_to_end -- --ignored
  #[test]
  #[ignore]
  fn download_tagging_model_end_to_end() {
    let root = std::env::temp_dir().join(format!("vha-tagging-dl-e2e-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let sink = CollectingSink::default();
    download_tagging_files(&sink, &root, &AtomicBool::new(false)).expect("download");
    for (name, _) in tagging_model_files() {
      assert!(model_file_ready(&root.join(name)), "{name} should be downloaded");
    }
    fs::remove_dir_all(root).expect("cleanup");
  }

  #[test]
  fn model_file_ready_requires_a_non_empty_regular_file() {
    let root = std::env::temp_dir().join(format!("vha-asr-ready-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create test dir");
    let path = root.join("config.json");
    assert!(!model_file_ready(&path), "missing file is not ready");
    fs::write(&path, b"").expect("write empty file");
    assert!(!model_file_ready(&path), "empty file is not ready");
    fs::write(&path, b"{}").expect("write file");
    assert!(model_file_ready(&path), "non-empty file is ready");
    assert!(!model_file_ready(&root), "a directory is not ready");
    fs::remove_dir_all(root).expect("cleanup");
  }

  #[test]
  fn asr_download_skips_files_already_present() {
    let root = std::env::temp_dir().join(format!("vha-asr-skip-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create test dir");
    for (name, _) in asr_model_files() {
      fs::write(root.join(name), b"already here").expect("seed file");
    }
    let sink = CollectingSink::default();
    download_asr_files(&sink, &root, &AtomicBool::new(false)).expect("skip everything");
    let events = sink.events.lock().expect("sink lock");
    assert_eq!(events.len(), 1, "no download events when every file exists");
    assert_eq!(events[0].0, "face-download-progress");
    assert_eq!(events[0].1[0]["stage"], json!("done"));
    assert_eq!(events[0].1[0]["pack"], json!("asr"));
    drop(events);
    fs::remove_dir_all(root).expect("cleanup");
  }

  /// Real end-to-end download of the speech model from Hugging Face.
  /// Ignored by default: needs network access and a large transfer.
  /// Run with: cargo test download_asr_model_end_to_end -- --ignored
  #[test]
  #[ignore]
  fn download_asr_model_end_to_end() {
    let root = std::env::temp_dir().join(format!("vha-asr-dl-e2e-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let sink = CollectingSink::default();
    download_asr_files(&sink, &root, &AtomicBool::new(false)).expect("download");
    for (name, _) in asr_model_files() {
      assert!(model_file_ready(&root.join(name)), "{name} should be downloaded");
    }
    fs::remove_dir_all(root).expect("cleanup");
  }

  #[test]
  fn zip_extraction_keeps_only_wanted_files() {
    let root = std::env::temp_dir().join(format!("vha-model-dl-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create test dir");
    let zip_path = root.join("pack.zip");
    {
      let file = fs::File::create(&zip_path).expect("create zip");
      let mut writer = zip::ZipWriter::new(file);
      let options = zip::write::SimpleFileOptions::default();
      for (name, bytes) in [
        ("det_500m.onnx", &b"det"[..]),
        ("w600k_mbf.onnx", &b"rec"[..]),
        ("unwanted.onnx", &b"skip"[..]),
      ] {
        writer.start_file(name, options).expect("start entry");
        writer.write_all(bytes).expect("write entry");
      }
      writer.finish().expect("finish zip");
    }
    let dest = root.join("light");
    extract_zip_entries(&zip_path, &dest, &LIGHT_FILES, &AtomicBool::new(false)).expect("extract");
    assert!(dest.join("det_500m.onnx").is_file());
    assert!(dest.join("w600k_mbf.onnx").is_file());
    assert!(!dest.join("unwanted.onnx").exists());
    fs::remove_dir_all(root).expect("cleanup");
  }

  /// Real end-to-end download of the smallest pack (15 MB) from the
  /// official release. Ignored by default: needs network access.
  /// Run with: cargo test download_light_pack_end_to_end -- --ignored
  #[test]
  #[ignore]
  fn download_light_pack_end_to_end() {
    let root = std::env::temp_dir().join(format!("vha-model-dl-e2e-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create test dir");

    // The download path is exercised through the same helpers the
    // IPC handler composes, minus event emission.
    let zip_path = root.join("buffalo_sc.zip");
    let client = reqwest::blocking::Client::builder()
      .user_agent("VideoHubApp/3 (face model download test)")
      .build()
      .expect("client");
    let bytes = client
      .get(BUFFALO_SC_URL)
      .send()
      .expect("download")
      .error_for_status()
      .expect("status")
      .bytes()
      .expect("body");
    assert!(bytes.len() > 10_000_000, "buffalo_sc.zip should be ~15 MB");
    fs::write(&zip_path, &bytes).expect("write zip");
    extract_zip_entries(&zip_path, &root.join("light"), &LIGHT_FILES, &AtomicBool::new(false)).expect("extract");
    assert!(root.join("light").join("det_500m.onnx").is_file());
    assert!(root.join("light").join("w600k_mbf.onnx").is_file());
    fs::remove_dir_all(root).expect("cleanup");
  }
}
