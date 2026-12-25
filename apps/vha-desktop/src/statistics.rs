//! Desktop shim for statistics: the pure aggregation lives in
//! `vha_core::statistics`; this module only keeps the path used by
//! existing call sites (`crate::statistics::...`). The read-only
//! `StatisticsView` component (with its i18n-coupled row helpers)
//! stays desktop-side in `statistics_view.rs`.

pub use vha_core::statistics::{
    compute_hub_stats, format_file_size_mb, format_length_folder, js_num, num_of_folders,
    screenshot_settings_view, HubStats, ScreenshotSettingsView,
};

pub use crate::statistics_view::StatisticsView;
