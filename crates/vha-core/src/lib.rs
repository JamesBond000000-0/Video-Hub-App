//! Core logic for Video Hub App, extracted from the Tauri crate so it can
//! be shared and tested independently of the desktop shell. Modules are
//! added incrementally as they move out of `src-tauri`.

pub mod face;
pub mod face_cluster;
pub mod hub;
pub mod photo;
pub mod settings;
pub mod sleep;
pub mod state;
pub mod storage;
