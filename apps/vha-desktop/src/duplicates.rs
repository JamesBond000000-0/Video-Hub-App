//! Desktop shim for duplicates: the metadata-merge model lives in
//! `vha_core::duplicates`; this module only keeps the path used by
//! existing call sites (`crate::duplicates::...`).

pub use vha_core::duplicates::{merge_metadata, MergeSummary};
