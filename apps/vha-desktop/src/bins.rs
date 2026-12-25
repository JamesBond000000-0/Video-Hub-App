//! Desktop shim for bins: the model and pure tree operations live in
//! `vha_core::bins`; this module only keeps the path used by existing
//! call sites (`crate::bins::...`) and the localized wrappers core
//! cannot own (i18n error text).

use std::path::Path;

use crate::i18n::t_args;

pub use vha_core::bins::{
    Bin, BinsFile, bins_path, can_set_parent, children, depth_first, new_bin_id, subtree_ids,
    unique_name,
};

/// Read `bins.json`: a missing file is the empty default, an
/// unreadable or malformed file is an error (the caller must block
/// saving so a malformed file is never overwritten).
pub fn load_bins(path: &Path) -> Result<BinsFile, String> {
    vha_core::bins::load_bins(path)
        .map_err(|error| t_args("home.bins.readFailed", &[("error", &error)]))
}

/// Save `bins.json` atomically: serialize, write `<name>.tmp`, copy the
/// previous file to `<name>.bak` (when it exists), then rename the temp
/// file over the destination.
pub fn save_bins(path: &Path, data: &BinsFile) -> Result<(), String> {
    vha_core::bins::save_bins(path, data, |label, error| {
        t_args(
            "jsonStore.saveFailed",
            &[("label", label), ("error", error)],
        )
    })
}
