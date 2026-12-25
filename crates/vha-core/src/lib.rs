//! Core logic for Video Hub App, extracted from the Tauri crate so it can
//! be shared and tested independently of the desktop shell. Modules are
//! added incrementally as they move out of `src-tauri`.

pub mod bins;
pub mod duplicates;
pub mod events;
pub mod face;
pub mod face_batch;
pub mod face_cluster;
pub mod face_infer;
pub mod handlers;
pub mod hub;
pub(crate) mod json_util;
pub mod media;
pub mod media_resolver;
pub mod metadata_lookup;
pub mod model_download;
pub mod photo;
pub mod playlists;
pub mod query;
pub mod semantic;
pub mod series;
pub mod settings;
pub mod smart_bins;
pub mod sleep;
pub mod state;
pub mod statistics;
pub mod storage;
pub mod tags;
pub mod subtitles;
pub mod tools;
pub mod transcript;
#[cfg(feature = "transcribe")]
pub mod transcription;

/// Receives progress events emitted by core logic. Shells adapt their
/// native event bus to this trait, preserving the wire shape
/// (`Value::Array(args)` at the Tauri edge).
pub trait EventSink: Send + Sync {
  fn emit(&self, channel: &str, args: Vec<serde_json::Value>);
}

/// Grants the shell's asset protocol access to one hub media
/// directory. The Tauri shell maps this to its asset scope; other
/// shells (and tests) can implement a no-op.
pub trait AssetAccess: Send + Sync {
  fn allow_directory(&self, dir: &std::path::Path) -> Result<(), String>;
}

/// The shell-provided context handed to background jobs: the shared
/// application state plus the event sink progress is reported
/// through. Cloned into job threads as the Tauri `AppHandle` was
/// before the media pipeline moved into core.
#[derive(Clone)]
pub struct JobCtx {
  pub state: std::sync::Arc<state::VhaState>,
  pub sink: std::sync::Arc<dyn EventSink>,
}
