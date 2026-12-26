//! App startup loads: the once-only reads App performed inline in its
//! first render (settings via core `settings::load`, plus the four
//! sidecar stores beside `settings.json`), returned as one
//! initial-state struct so App only calls [`load_initial_state`] once
//! and seeds its Signals from it.
//!
//! Failure contracts are unchanged from the inline code:
//! - settings: missing file => empty object; load error => empty
//!   object + status note + the load error string, with the
//!   load-failed flag set (blocks every later settings save, so the
//!   fallback never overwrites a malformed-but-real `settings.json`);
//! - each store: any path-resolution or load error => the store's
//!   `Default` + its load-failed flag (blocks every later save so a
//!   malformed file is never overwritten; the panel shows the error).
//! Errors are swallowed exactly as before (`Err(_) => (default, true)`).
//!
//! Side effects kept with the settings load, in the same order as the
//! inline code: `mark_frontend_ready` first, then the UI-language
//! `i18n::init` right after the settings match. The settings-directory
//! resolution and the four `*_config_path` helpers stay in the `app`
//! root because the save paths and home panels share them; this module
//! only consumes them.

use serde_json::Value;
use vha_core::state::VhaState;

use crate::smart_bins::SmartBinsFile;

/// One store load as `(value, load_failed)`: the load itself succeeds
/// (missing file = the empty default) or fails (default kept + flag
/// set, so a malformed file is never overwritten).
fn load_or_default<T: Default>(load: impl FnOnce() -> Result<T, String>) -> (T, bool) {
    match load() {
        Ok(file) => (file, false),
        Err(_) => (T::default(), true),
    }
}

/// Everything App loads once at startup, before its first render's
/// Signals are seeded. Field-for-field the values the inline
/// `use_hook`s produced.
#[derive(Clone)]
pub struct InitialState {
    pub settings: Value,
    pub settings_note: Option<String>,
    pub settings_load_failed: bool,
    pub settings_load_error: Option<String>,
    pub playlists: crate::playlists::PlaylistsFile,
    pub playlists_load_failed: bool,
    pub smart_bins: SmartBinsFile,
    pub smart_bins_load_failed: bool,
    pub bins: crate::bins::BinsFile,
    pub bins_load_failed: bool,
    pub series: crate::series::SeriesFile,
    pub series_load_failed: bool,
}

/// Run every startup load once, in the order App did inline:
/// settings (with `mark_frontend_ready` + language init), then
/// playlists, smart bins, bins, series.
pub fn load_initial_state(state: &VhaState) -> InitialState {
    state.mark_frontend_ready();
    let (settings, settings_note, settings_load_failed, settings_load_error) =
        match vha_core::settings::load(&state.settings_file()) {
            Ok(Some(value)) => (value, None, false, None),
            Ok(None) => (serde_json::json!({}), None, false, None),
            Err(error) => (
                serde_json::json!({}),
                Some(format!("settings load failed: {error}")),
                true,
                Some(error),
            ),
        };
    // Select the UI language once at startup; the settings screen
    // re-initializes it right after a language change is saved.
    crate::i18n::init(&crate::settings::language(&settings));

    let (playlists, playlists_load_failed) =
        load_or_default(|| crate::playlists::load_playlists(&super::playlists_config_path()?));
    let (smart_bins, smart_bins_load_failed) =
        load_or_default(|| crate::smart_bins::load_smart_bins(&super::smart_bins_config_path()?));
    let (bins, bins_load_failed) =
        load_or_default(|| crate::bins::load_bins(&super::bins_config_path()?));
    let (series, series_load_failed) =
        load_or_default(|| crate::series::load_series(&super::series_config_path()?));

    InitialState {
        settings,
        settings_note,
        settings_load_failed,
        settings_load_error,
        playlists,
        playlists_load_failed,
        smart_bins,
        smart_bins_load_failed,
        bins,
        bins_load_failed,
        series,
        series_load_failed,
    }
}
