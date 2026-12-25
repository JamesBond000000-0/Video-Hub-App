//! Core logic for Video Hub App, extracted from the (now-deleted) Tauri
//! crate so it can be shared and tested independently of the desktop
//! shell. Modules were added incrementally as they moved out of it.

pub mod bins;
pub mod duplicates;
pub mod events;
pub mod face;
pub mod face_batch;
pub mod face_cluster;
pub mod face_infer;
pub mod handlers;
pub mod hub;
pub mod image_ops;
pub mod infra;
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

/// Runs OS-level actions on the shell's behalf: opening a file with
/// the default application, launching the user's preferred player,
/// and moving a file to the trash. Core decides *what* happens;
/// shells decide *how* (which opener binary, spawn shape), so core
/// never builds a `Command` itself. Errors are plain strings so the
/// shell's message wording survives unchanged to the handler's
/// event/log mapping.
pub trait Opener: Send + Sync {
  /// Hand `path` to the OS default application for it.
  fn open_with_default_app(&self, path: &std::path::Path) -> Result<(), String>;
  /// Spawn `executable` with `args` (argv array, no shell) and reap
  /// it detached: the call returns once the process started, so
  /// playback never blocks the caller. `Err` only when the spawn
  /// itself fails.
  fn launch_player(
    &self,
    executable: &std::path::Path,
    args: &[std::ffi::OsString],
  ) -> Result<(), String>;
  /// Move `path` to the trash/recycle bin.
  fn delete_to_trash(&self, path: &std::path::Path) -> Result<(), String>;
}

/// The shell-provided context handed to background jobs: the shared
/// application state plus the event sink progress is reported
/// through. Cloned into job threads as the Tauri `AppHandle` was
/// before the media pipeline moved into core. `infra` is the same
/// `Arc<Infra>` the state's accessors delegate to (`state.infra()`),
/// so the child registry and watchers are shared 1:1 between the
/// shell-facing handlers and every job that registers children.
#[derive(Clone)]
pub struct JobCtx {
  pub state: std::sync::Arc<state::VhaState>,
  pub sink: std::sync::Arc<dyn EventSink>,
  pub infra: std::sync::Arc<infra::Infra>,
}
