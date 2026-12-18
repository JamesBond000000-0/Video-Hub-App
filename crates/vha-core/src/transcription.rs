//! Speech-to-text engine and background worker (feature `transcribe`).
//!
//! The engine wraps the ASR model (libtorch backend) in a single instance
//! shared through a mutex: loading the weights is expensive, and the model
//! is not safe to run concurrently. A job turns queued videos into 16 kHz
//! mono WAV with ffmpeg, decodes the WAV to f32 samples, transcribes them,
//! and saves the result as a transcript sidecar (`transcripts/<hash>.json`,
//! see [`crate::transcript`]).
//!
//! Progress and cancellation follow the face scan conventions: the worker
//! emits `transcription-progress`, `transcription-done` and
//! `transcription-error` through the shell's [`EventSink`], and stops at the
//! next item boundary when the background generation changes (cancel or hub
//! switch).

use std::{
  path::{Path, PathBuf},
  sync::{Arc, Mutex},
  time::{Duration, SystemTime, UNIX_EPOCH},
};

use cohere_transcribe_rs::align::is_chinese_or_japanese_script;
use cohere_transcribe_rs::model::{Model, TranscribeOptions, Word as ModelWord};
use serde_json::Value;

use crate::EventSink;
use crate::state::VhaState;
use crate::transcript::{Segment, TranscriptFile, Word};

/// Files a complete model directory must contain before the engine tries
/// to load it (the same set the download job fetches).
const MODEL_FILES: [&str; 4] = [
  "config.json",
  "processor_config.json",
  "tokenizer.json",
  "model.safetensors",
];

/// Fallback language for a run: the model detects the spoken language.
const JOB_LANGUAGE: &str = "auto";

/// Maximum decoder tokens per audio chunk.
const MAX_TOKENS: usize = 448;

/// Time limit for one ffmpeg audio extraction. Unlike a single frame
/// grab, this decodes the whole audio track, so the 60-second default
/// is far too short for long recordings; 30 minutes covers
/// feature-length input even on slow storage.
const AUDIO_EXTRACT_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// A pause between words that starts a new segment.
const SEGMENT_GAP_SECONDS: f64 = 0.75;
/// A segment is cut at this length even without a pause.
const SEGMENT_MAX_SECONDS: f64 = 12.0;
/// ... or after this many words.
const SEGMENT_MAX_WORDS: usize = 60;

// ---------------------------------------------------------------------------
// Audio extraction and decoding
// ---------------------------------------------------------------------------

/// ffmpeg arguments that turn any media file into 16 kHz mono 16-bit PCM
/// WAV, the format the engine consumes: `-y -i <input> -vn -ac 1 -ar 16000
/// -c:a pcm_s16le <output>`.
pub fn extract_audio_args(input: &Path, output: &Path) -> Vec<String> {
  let input = input.to_string_lossy().into_owned();
  let output = output.to_string_lossy().into_owned();
  vec![
    "-y".to_string(),
    "-i".to_string(),
    input,
    "-vn".to_string(),
    "-ac".to_string(),
    "1".to_string(),
    "-ar".to_string(),
    "16000".to_string(),
    "-c:a".to_string(),
    "pcm_s16le".to_string(),
    output,
  ]
}

/// Decode a 16-bit PCM WAV into mono f32 samples in `[-1, 1]`.
///
/// Multi-channel frames are averaged down to mono. The sample rate is not
/// resampled: the engine expects 16 kHz audio, which [`extract_audio_args`]
/// guarantees. Anything that is not a complete 16-bit PCM WAV (other
/// formats, other bit depths, truncated chunks, a data length that is not a
/// whole number of frames) is an error.
pub fn wav_samples(bytes: &[u8]) -> Result<Vec<f32>, String> {
  if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
    return Err("not a WAV file: missing RIFF/WAVE header".to_string());
  }
  // (audio format, channels, bits per sample) from the fmt chunk.
  let mut format: Option<(u16, u16, u16)> = None;
  let mut data: Option<&[u8]> = None;
  let mut offset = 12;
  while offset + 8 <= bytes.len() {
    let id = &bytes[offset..offset + 4];
    let size = u32::from_le_bytes(
      bytes[offset + 4..offset + 8]
        .try_into()
        .expect("chunk size is 4 bytes"),
    ) as usize;
    let start = offset + 8;
    let end = start
      .checked_add(size)
      .ok_or_else(|| "WAV chunk size overflow".to_string())?;
    if end > bytes.len() {
      return Err(format!(
        "truncated WAV chunk '{}'",
        String::from_utf8_lossy(id)
      ));
    }
    if id == b"fmt " {
      if size < 16 {
        return Err("WAV fmt chunk is too short".to_string());
      }
      format = Some((
        u16::from_le_bytes([bytes[start], bytes[start + 1]]),
        u16::from_le_bytes([bytes[start + 2], bytes[start + 3]]),
        u16::from_le_bytes([bytes[start + 14], bytes[start + 15]]),
      ));
    } else if id == b"data" {
      data = Some(&bytes[start..end]);
    }
    // RIFF chunks are word-aligned: an odd size is followed by one pad byte.
    offset = end + (size & 1);
  }
  let (audio_format, channels, bits) =
    format.ok_or_else(|| "WAV file has no fmt chunk".to_string())?;
  let data = data.ok_or_else(|| "WAV file has no data chunk".to_string())?;
  if audio_format != 1 {
    return Err(format!(
      "unsupported WAV format {audio_format}: only 16-bit PCM is supported"
    ));
  }
  if bits != 16 {
    return Err(format!(
      "unsupported WAV bit depth {bits}: only 16-bit PCM is supported"
    ));
  }
  if channels == 0 {
    return Err("WAV file declares zero channels".to_string());
  }
  let frame_bytes = channels as usize * 2;
  if data.len() % frame_bytes != 0 {
    return Err(format!(
      "truncated WAV data: {} bytes is not a whole number of {channels}-channel 16-bit frames",
      data.len()
    ));
  }
  let mut samples = Vec::with_capacity(data.len() / frame_bytes);
  for frame in data.chunks_exact(frame_bytes) {
    let mut sum = 0.0f32;
    for sample in frame.chunks_exact(2) {
      sum += i16::from_le_bytes([sample[0], sample[1]]) as f32 / 32768.0;
    }
    samples.push(sum / channels as f32);
  }
  Ok(samples)
}

// ---------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------

/// Validate that `model_dir` holds a complete model before loading it.
fn validate_model_dir(model_dir: &Path) -> Result<(), String> {
  if !model_dir.is_dir() {
    return Err(format!(
      "音声認識モデルのフォルダが見つかりません: {}（モデルをダウンロードしてから実行してください）",
      model_dir.display()
    ));
  }
  let missing: Vec<&str> = MODEL_FILES
    .iter()
    .copied()
    .filter(|name| !model_dir.join(name).is_file())
    .collect();
  if !missing.is_empty() {
    return Err(format!(
      "音声認識モデルのファイルが不足しています: {}。{} にモデル一式を配置するか、設定画面からダウンロードしてください。",
      missing.join("、"),
      model_dir.display()
    ));
  }
  Ok(())
}

/// The model directory's name, recorded in every transcript it produces.
fn model_name(model_dir: &Path) -> String {
  model_dir
    .file_name()
    .map(|name| name.to_string_lossy().into_owned())
    .filter(|name| !name.is_empty())
    .unwrap_or_else(|| "cohere-transcribe".to_string())
}

/// Pick the language a run uses: the trimmed request when the model
/// supports it (`auto` included), automatic detection otherwise, so an
/// empty or unknown code never becomes a per-item error.
fn choose_language<'a>(requested: &'a str, supported: &[String], supports_auto: bool) -> &'a str {
  let requested = requested.trim();
  if requested == JOB_LANGUAGE && supports_auto {
    return requested;
  }
  if supported.iter().any(|code| code == requested) {
    return requested;
  }
  JOB_LANGUAGE
}

/// One loaded model, shared through `Arc<Mutex<...>>` by every job.
pub struct TranscriptionEngine {
  model: Model,
  model_name: String,
}

impl TranscriptionEngine {
  /// Load the model from `model_dir`, first checking that the directory
  /// holds all four model files (a clear error beats a low-level libtorch
  /// failure).
  pub fn load(model_dir: &Path) -> Result<Self, String> {
    validate_model_dir(model_dir)?;
    let model = Model::load(model_dir).map_err(|error| {
      format!(
        "音声認識モデルを読み込めませんでした ({}): {error}",
        model_dir.display()
      )
    })?;
    Ok(Self {
      model,
      model_name: model_name(model_dir),
    })
  }

  /// The language this engine will actually run with: the request when
  /// the model supports it, automatic detection otherwise.
  fn resolved_language(&self, requested: &str) -> String {
    choose_language(
      requested,
      &self.model.supported_languages,
      self.model.supports_auto_language(),
    )
    .to_string()
  }

  /// Transcribe 16 kHz mono samples and shape the result as a transcript
  /// sidecar document. Word timings are requested when the checkpoint has
  /// the timestamp heads; segments are grouped from them, or the whole
  /// text becomes one segment otherwise.
  pub fn transcribe(&self, samples: &[f32], language: &str) -> Result<TranscriptFile, String> {
    let language = self.resolved_language(language);
    self
      .model
      .validate_language(&language)
      .map_err(|error| format!("言語設定が正しくありません: {error}"))?;
    let options = TranscribeOptions {
      language: &language,
      punctuation: true,
      transcript_mode: None,
      max_tokens: MAX_TOKENS,
      word_timestamps: self.model.supports_word_timestamps(),
    };
    let transcription = self
      .model
      .transcribe_detailed(samples, &options)
      .map_err(|error| format!("文字起こしに失敗しました: {error}"))?;
    if let Some(error) = &transcription.alignment_error {
      eprintln!("word timestamp alignment failed: {error}");
    }
    let duration = samples.len() as f64 / self.model.mel_cfg.sample_rate as f64;
    let no_space = joins_without_spaces(&language, &transcription.text);
    let segments = match transcription.words {
      Some(words) if !words.is_empty() => segments_from_words(&words, no_space),
      _ => single_segment(&transcription.text, duration),
    };
    Ok(TranscriptFile {
      version: 1,
      model: self.model_name.clone(),
      language,
      created_at: unix_now(),
      segments,
    })
  }
}

/// True when words are written without spaces between them: Japanese and
/// Chinese always, and on `auto` detection only when most of the text's
/// letters are Chinese characters or kana. A single CJK word inside an
/// English transcript ("hello 東京") must not squeeze the whole text
/// together.
fn joins_without_spaces(language: &str, text: &str) -> bool {
  matches!(language, "ja" | "zh")
    || (language == "auto" && is_chinese_or_japanese_script(text))
}

fn ends_sentence(text: &str) -> bool {
  text
    .trim_end()
    .chars()
    .last()
    .is_some_and(|last| "。．！？!?.;".contains(last))
}

fn join_word_text<'a>(words: impl Iterator<Item = &'a str>, no_space: bool) -> String {
  let mut text = String::new();
  for word in words {
    let word = word.trim();
    if word.is_empty() {
      continue;
    }
    if !text.is_empty() && !no_space {
      text.push(' ');
    }
    text.push_str(word);
  }
  text
}

fn push_segment(out: &mut Vec<Segment>, words: &mut Vec<&ModelWord>, no_space: bool) {
  if words.is_empty() {
    return;
  }
  let start = words[0].start;
  let end = words.last().map(|word| word.end).unwrap_or(start);
  out.push(Segment {
    start,
    end,
    text: join_word_text(words.iter().map(|word| word.text.as_str()), no_space),
    words: words
      .iter()
      .map(|word| Word {
        text: word.text.clone(),
        start: word.start,
        end: word.end,
      })
      .collect(),
  });
  words.clear();
}

/// Group timed words into readable segments: a new segment starts after a
/// long pause, a sentence-ending punctuation mark, a maximum duration or a
/// maximum word count.
fn segments_from_words(words: &[ModelWord], no_space: bool) -> Vec<Segment> {
  let mut segments = Vec::new();
  let mut current: Vec<&ModelWord> = Vec::new();
  for word in words {
    let boundary = current.last().is_some_and(|last| {
      word.start - last.end > SEGMENT_GAP_SECONDS
        || word.start - current[0].start >= SEGMENT_MAX_SECONDS
        || ends_sentence(&last.text)
        || current.len() >= SEGMENT_MAX_WORDS
    });
    if boundary {
      push_segment(&mut segments, &mut current, no_space);
    }
    current.push(word);
  }
  push_segment(&mut segments, &mut current, no_space);
  segments
}

/// One segment spanning the whole audio, for models without word timings.
fn single_segment(text: &str, duration: f64) -> Vec<Segment> {
  let text = text.trim();
  if text.is_empty() {
    return Vec::new();
  }
  vec![Segment {
    start: 0.0,
    end: if duration.is_finite() && duration > 0.0 {
      duration
    } else {
      0.0
    },
    text: text.to_string(),
    words: Vec::new(),
  }]
}

fn unix_now() -> u64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|elapsed| elapsed.as_secs())
    .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Worker
// ---------------------------------------------------------------------------

/// Snapshot of the background-work generation a transcription run belongs
/// to. The worker stops when a cancel or hub switch invalidates it
/// (`VhaState::background_work_is_current`), the same rule the face scan
/// follows.
pub fn transcribe_cancel_flag(state: &VhaState) -> u64 {
  state.background_generation()
}

/// A unique WAV path for one queued video, next to the other temporary
/// files. The hash is reduced to a file-name-safe token.
fn temp_wav_path(hash: &str) -> PathBuf {
  let safe: String = hash
    .chars()
    .map(|character| {
      if character.is_ascii_alphanumeric() {
        character
      } else {
        '_'
      }
    })
    .collect();
  let unique = SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|elapsed| elapsed.as_nanos())
    .unwrap_or(0);
  std::env::temp_dir().join(format!(
    "vha-transcribe-{}-{safe}-{unique}.wav",
    std::process::id()
  ))
}

/// Transcribe and save one video: extract its audio, decode it, run the
/// engine (the mutex is only held while the model runs), and write the
/// sidecar.
fn transcribe_path(
  asset_folder: &Path,
  engine: &Arc<Mutex<TranscriptionEngine>>,
  model_name: &str,
  language: &str,
  hash: &str,
  video_path: &Path,
) -> Result<(), String> {
  let wav_path = temp_wav_path(hash);
  let result = (|| {
    crate::face_infer::run_ffmpeg_with_timeout(
      &extract_audio_args(video_path, &wav_path),
      AUDIO_EXTRACT_TIMEOUT,
    )?;
    let bytes = std::fs::read(&wav_path)
      .map_err(|error| format!("cannot read extracted audio {}: {error}", wav_path.display()))?;
    let samples = wav_samples(&bytes)?;
    let mut transcript = {
      let engine = engine
        .lock()
        .map_err(|_| "transcription engine state is unavailable".to_string())?;
      engine.transcribe(&samples, language)?
    };
    // The job's model directory is authoritative for the saved sidecar.
    transcript.model = model_name.to_string();
    crate::transcript::save_transcript(asset_folder, hash, &transcript)
  })();
  let _ = std::fs::remove_file(&wav_path);
  result
}

/// Run the queue `(hash, video full path)` on a worker thread, one video at
/// a time, saving each transcript and emitting:
///
/// - `transcription-progress [done, total, fileName]` before each video,
/// - `transcription-done [hash]` after it is saved,
/// - `transcription-error [hash, message]` when it fails (the queue
///   continues with the next video).
///
/// The job stops between videos when the background generation changes.
/// `model_dir` names the model recorded in the transcripts, and
/// `language` is the requested language code (`auto` for detection); an
/// empty or unsupported code falls back to `auto`.
pub fn start_transcription_job(
  state: &Arc<VhaState>,
  sink: &Arc<dyn EventSink>,
  engine: &Arc<Mutex<TranscriptionEngine>>,
  model_dir: &Path,
  language: &str,
  paths: Vec<(String, PathBuf)>,
) -> Result<(), String> {
  let hub = state
    .current_hub()?
    .ok_or_else(|| "ハブが開かれていません".to_string())?;
  let generation = transcribe_cancel_flag(state);
  let model_name = model_name(model_dir);
  let state = Arc::clone(state);
  let sink = Arc::clone(sink);
  let engine = Arc::clone(engine);
  let language = language.to_string();
  std::thread::spawn(move || {
    let _sleep_guard = crate::sleep::SleepGuard::acquire();
    // Resolve once per run: the model knows which codes it supports,
    // and the same language applies to every queued video.
    let language = match engine.lock() {
      Ok(engine) => engine.resolved_language(&language),
      Err(_) => JOB_LANGUAGE.to_string(),
    };
    let total = paths.len();
    for (done, (hash, video_path)) in paths.into_iter().enumerate() {
      if !state.background_work_is_current(generation) {
        eprintln!("transcription cancelled (background generation changed)");
        // A terminal event: the progress row belongs to this run, and
        // nothing else would clear it when the run stops early. The
        // empty hash marks a run-level abort (no single video failed).
        sink.emit(
          "transcription-error",
          vec![
            Value::String(String::new()),
            Value::String("文字起こしを中止しました".to_string()),
          ],
        );
        return;
      }
      let file_name = video_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
      sink.emit(
        "transcription-progress",
        vec![
          Value::from(done as u64),
          Value::from(total as u64),
          Value::String(file_name),
        ],
      );
      match transcribe_path(
        &hub.asset_folder,
        &engine,
        &model_name,
        &language,
        &hash,
        &video_path,
      ) {
        Ok(()) => sink.emit("transcription-done", vec![Value::String(hash)]),
        Err(error) => {
          eprintln!("transcription failed for {hash}: {error}");
          sink.emit(
            "transcription-error",
            vec![Value::String(hash), Value::String(error)],
          );
        }
      }
    }
  });
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  // -- extract_audio_args ---------------------------------------------------

  #[test]
  fn extract_audio_args_is_the_full_ffmpeg_command() {
    let args = extract_audio_args(
      Path::new("C:\\videos\\clip.mp4"),
      Path::new("C:\\temp\\audio.wav"),
    );
    assert_eq!(
      args,
      vec![
        "-y",
        "-i",
        "C:\\videos\\clip.mp4",
        "-vn",
        "-ac",
        "1",
        "-ar",
        "16000",
        "-c:a",
        "pcm_s16le",
        "C:\\temp\\audio.wav",
      ]
      .into_iter()
      .map(str::to_string)
      .collect::<Vec<_>>()
    );
  }

  // -- wav_samples ----------------------------------------------------------

  /// A minimal PCM WAV around `data` with the given channel count and bit
  /// depth.
  fn wav_bytes_with_data(data: &[u8], channels: u16, bits: u16) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    let riff_size = 4 + (8 + 16) + (8 + data.len() + (data.len() & 1));
    bytes.extend_from_slice(&(riff_size as u32).to_le_bytes());
    bytes.extend_from_slice(b"WAVE");
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&16000u32.to_le_bytes());
    bytes.extend_from_slice(&(16000u32 * channels as u32 * (bits as u32 / 8)).to_le_bytes());
    bytes.extend_from_slice(&(channels * bits / 8).to_le_bytes());
    bytes.extend_from_slice(&bits.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
    bytes.extend_from_slice(data);
    if data.len() & 1 == 1 {
      bytes.push(0); // RIFF pad byte
    }
    bytes
  }

  fn pcm16(samples: &[i16]) -> Vec<u8> {
    samples
      .iter()
      .flat_map(|sample| sample.to_le_bytes())
      .collect()
  }

  fn mono_wav(samples: &[i16]) -> Vec<u8> {
    wav_bytes_with_data(&pcm16(samples), 1, 16)
  }

  #[test]
  fn wav_samples_decodes_16_bit_pcm_to_f32() {
    let samples = wav_samples(&mono_wav(&[0, 16384, -32768, 8192])).expect("decode");
    assert_eq!(samples, vec![0.0, 0.5, -1.0, 0.25]);
    assert_eq!(wav_samples(&mono_wav(&[])).expect("empty"), Vec::<f32>::new());
  }

  #[test]
  fn wav_samples_averages_stereo_frames_to_mono() {
    // Frames (1000, 3000), (-2000, 2000): the average is 2000 and 0.
    let data = pcm16(&[1000, 3000, -2000, 2000]);
    let samples = wav_samples(&wav_bytes_with_data(&data, 2, 16)).expect("decode");
    assert_eq!(samples.len(), 2);
    assert!((samples[0] - 2000.0 / 32768.0).abs() < 1e-6);
    assert!((samples[1] - 0.0).abs() < 1e-6);
  }

  #[test]
  fn wav_samples_rejects_non_wav_and_odd_lengths() {
    assert!(wav_samples(b"").is_err());
    assert!(wav_samples(b"this is not a wav file").is_err());
    // Right magic, wrong form type.
    assert!(wav_samples(b"RIFF\x00\x00\x00\x00AVI ").is_err());
    // Odd data length: 3 bytes cannot be a 16-bit mono frame.
    assert!(wav_samples(&wav_bytes_with_data(&[1, 2, 3], 1, 16)).is_err());
    // 8-bit PCM is not supported.
    assert!(wav_samples(&wav_bytes_with_data(&[1, 2], 1, 8)).is_err());
    // Truncated data chunk.
    let mut truncated = mono_wav(&[1, 2, 3, 4]);
    truncated.truncate(truncated.len() - 3);
    assert!(wav_samples(&truncated).is_err());
  }

  // -- model directory validation -------------------------------------------

  #[test]
  fn model_dir_validation_names_every_missing_file() {
    let dir = std::env::temp_dir().join(format!(
      "vha-transcribe-model-check-{}",
      std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(validate_model_dir(&dir).is_err(), "missing directory is Err");

    std::fs::create_dir_all(&dir).expect("create dir");
    let error = validate_model_dir(&dir).expect_err("empty directory");
    for name in MODEL_FILES {
      assert!(error.contains(name), "error must name {name}: {error}");
    }
    for name in MODEL_FILES {
      std::fs::write(dir.join(name), b"x").expect("write model file");
    }
    validate_model_dir(&dir).expect("complete directory");
    std::fs::remove_dir_all(&dir).expect("cleanup");
  }

  // -- segment shaping ------------------------------------------------------

  fn model_word(text: &str, start: f64, end: f64) -> ModelWord {
    ModelWord {
      text: text.to_string(),
      start,
      end,
    }
  }

  #[test]
  fn segments_split_on_pauses_and_sentence_ends() {
    let words = vec![
      model_word("Hello", 0.0, 0.4),
      model_word("world.", 0.4, 0.9),
      model_word("Next", 2.0, 2.3),
    ];
    let segments = segments_from_words(&words, false);
    assert_eq!(segments.len(), 2);
    assert_eq!(segments[0].text, "Hello world.");
    assert_eq!((segments[0].start, segments[0].end), (0.0, 0.9));
    assert_eq!(segments[0].words.len(), 2);
    assert_eq!(segments[1].text, "Next");
  }

  #[test]
  fn segments_join_japanese_without_spaces() {
    let words = vec![
      model_word("こんにちは", 0.0, 0.5),
      model_word("世界", 0.5, 1.0),
    ];
    let segments = segments_from_words(&words, true);
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].text, "こんにちは世界");
    assert_eq!(segments[0].words.len(), 2);
    assert!(joins_without_spaces("auto", "こんにちは世界"));
    assert!(!joins_without_spaces("auto", "hello 東京"));
    assert!(!joins_without_spaces("auto", "hello world"));
    assert!(joins_without_spaces("ja", "hello"));
    assert!(joins_without_spaces("zh", "hello"));
  }

  #[test]
  fn single_segment_skips_empty_text() {
    assert!(single_segment("   ", 3.0).is_empty());
    let segments = single_segment(" hello ", 2.5);
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].text, "hello");
    assert_eq!((segments[0].start, segments[0].end), (0.0, 2.5));
    assert!(segments[0].words.is_empty());
    // A non-finite duration degrades to zero instead of NaN.
    assert_eq!(single_segment("hello", f64::NAN)[0].end, 0.0);
  }

  // -- language selection ---------------------------------------------------

  #[test]
  fn choose_language_falls_back_to_auto_for_empty_or_unknown_codes() {
    let supported = vec!["en".to_string(), "ja".to_string()];
    assert_eq!(choose_language(" ja ", &supported, true), "ja");
    assert_eq!(choose_language("auto", &supported, true), "auto");
    assert_eq!(choose_language("", &supported, true), "auto");
    assert_eq!(choose_language("   ", &supported, true), "auto");
    assert_eq!(choose_language("xx", &supported, true), "auto");
  }

  // -- cancellation ---------------------------------------------------------

  #[test]
  fn cancel_flag_follows_background_generation() {
    let state = Arc::new(VhaState::new().expect("state"));
    let generation = transcribe_cancel_flag(&state);
    assert!(state.background_work_is_current(generation));
    state.cancel_background_work();
    assert!(!state.background_work_is_current(generation));
  }

  // -- real model probe -----------------------------------------------------

  /// Manual probe (ignored by default): transcribe a real WAV with the real
  /// model. Set TRANSCRIBE_MODEL_DIR (the model directory) and
  /// TRANSCRIBE_WAV (a 16 kHz mono PCM WAV), then:
  ///   cargo test -p vha-core --features transcribe manual_probe -- --ignored --nocapture
  #[test]
  #[ignore]
  fn manual_probe_with_real_model() {
    let model_dir = PathBuf::from(
      std::env::var("TRANSCRIBE_MODEL_DIR").expect("TRANSCRIBE_MODEL_DIR must be set"),
    );
    let wav = PathBuf::from(std::env::var("TRANSCRIBE_WAV").expect("TRANSCRIBE_WAV must be set"));
    let engine = TranscriptionEngine::load(&model_dir).expect("model must load");
    let samples = wav_samples(&std::fs::read(&wav).expect("read wav")).expect("decode wav");
    let transcript = engine.transcribe(&samples, "en").expect("transcribe");
    println!("{}", transcript.full_text());
    assert!(!transcript.segments.is_empty(), "probe audio must produce text");
  }
}
