//! Desktop shim for smart_bins: the model and store live in
//! `vha_core::smart_bins`; this module only keeps the path used by
//! existing call sites (`crate::smart_bins::...`) and the localized
//! wrappers core cannot own (i18n error text, the localized default
//! bin name).

use std::path::Path;

use crate::i18n::{t, t_args};

pub use vha_core::smart_bins::{
    new_bin_id, smart_bins_path, FilterSnapshot, RangeEnabled, RangeSnapshot, SmartBin,
    SmartBinsFile,
};

/// Save `smart_bins.json` atomically (pretty JSON, `.bak` of the
/// previous file, `.tmp` renamed over the destination).
pub fn save_smart_bins(path: &Path, data: &SmartBinsFile) -> Result<(), String> {
    vha_core::smart_bins::save_smart_bins(path, data, |label, error| {
        t_args(
            "jsonStore.saveFailed",
            &[("label", label), ("error", error)],
        )
    })
}

/// Read `smart_bins.json`: a missing file is the empty default, an
/// unreadable or malformed file is an error (the caller must block
/// saving so a malformed file is never overwritten).
pub fn load_smart_bins(path: &Path) -> Result<SmartBinsFile, String> {
    vha_core::smart_bins::load_smart_bins(path)
        .map_err(|error| t_args("home.smartBins.readFailed", &[("error", &error)]))
}

/// A trimmed, non-empty name that does not collide with `existing`:
/// blank input becomes the localized default name, duplicates get a
/// " (2)" suffix (then " (3)", ...).
pub fn unique_name(wanted: &str, existing: &[&str]) -> String {
    vha_core::smart_bins::unique_name_with_default(
        wanted,
        &t("home.smartBins.defaultName"),
        existing,
    )
}
