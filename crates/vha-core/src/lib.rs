//! Core logic for Video Hub App, extracted from the Tauri crate so it can
//! be shared and tested independently of the desktop shell. Modules are
//! added incrementally as they move out of `src-tauri`.

pub mod face;
pub mod face_cluster;
pub mod face_infer;
pub mod hub;
pub mod media;
pub mod media_resolver;
pub mod model_download;
pub mod photo;
pub mod settings;
pub mod sleep;
pub mod state;
pub mod storage;

/// Receives progress events emitted by core logic. Shells adapt their
/// native event bus to this trait, preserving the wire shape
/// (`Value::Array(args)` at the Tauri edge).
pub trait EventSink: Send + Sync {
  fn emit(&self, channel: &str, args: Vec<serde_json::Value>);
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
