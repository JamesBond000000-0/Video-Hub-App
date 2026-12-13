//! Core logic for Video Hub App, extracted from the Tauri crate so it can
//! be shared and tested independently of the desktop shell. Modules are
//! added incrementally as they move out of `src-tauri`.

pub mod face;
pub mod face_cluster;
pub mod hub;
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
