//! Desktop shim for series: the model and store live in
//! `vha_core::series`; this module only keeps the path used by
//! existing call sites (`crate::series::...`) and the localized
//! wrappers core cannot own (i18n error text).

use std::path::Path;

use crate::i18n::t_args;

pub use vha_core::series::{
    episode_label, find_by_external, new_series_id, series_path, sorted_episodes, sorted_seasons,
    unique_name, upsert_episode, EpisodeRef, Season, Series, SeriesFile, SeriesRef,
};

/// Read `series.json`: a missing file is the empty default, an
/// unreadable or malformed file is an error (the caller must block
/// saving so a malformed file is never overwritten).
pub fn load_series(path: &Path) -> Result<SeriesFile, String> {
    vha_core::series::load_series(path).map_err(|error| {
        t_args(
            "extendedProperties.readFailed",
            &[("file", "series.json"), ("error", &error)],
        )
    })
}

/// Save `series.json` atomically (pretty JSON, `.bak` of the previous
/// file, `.tmp` renamed over the destination).
pub fn save_series(path: &Path, data: &SeriesFile) -> Result<(), String> {
    vha_core::series::save_series(path, data, |label, error| {
        t_args(
            "jsonStore.saveFailed",
            &[("label", label), ("error", error)],
        )
    })
}
