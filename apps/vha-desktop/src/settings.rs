//! Settings screen (Phase 2 Task 6): the MVP include-list only —
//! language, dark mode, wizard-default screenshot fields, preferred
//! player fields, additional extensions — plus read-only hub
//! screenshot/watch display. Every edit is save-on-change through
//! `close_state::save_settings_edit` (merge into the loaded settings
//! Value, core `settings::save`, snapshot+Signal update only on
//! success), so untouched settings keys (the ~97 other
//! buttonSettings toggles, remoteSettings,
//! vhaFileHistory, face/photo blocks, resetSettings) survive
//! verbatim. Those deferred blocks are intentionally not edited
//! here; their keys are preserved untouched.
//!
//! Face settings ARE included (Phase 3 Slice 2): they follow the
//! spec's whole-object patch flow instead of the settings.json path
//! — `with_face_defaults(current)` with the edited key replaced goes
//! to core `face_settings_updated` first, then the same object is
//! merged into the hub object's `faceSettings` and saved through
//! `save_hub_object`. The UI reads the current values from core
//! state (`VhaState::face_settings()`, seeded from the hub object at
//! hub open), so — exactly like the settings.json controlled-input
//! pattern — a failed core patch leaves the displayed value at the
//! last-saved one, while a failed hub save leaves the core patch
//! standing and only notes `face settings not saved: {error}` in
//! the status line (the hub snapshot keeps the merged object dirty
//! for the close-save retry, mirroring the watch-toggle flow).
//!
//! Photo settings ARE included (Phase 3 Slice 5): the same
//! whole-object patch flow for the single `enabled` key —
//! `with_photo_defaults(current)` (core defaults `{enabled: false}`)
//! with `enabled` replaced goes to core `photo_settings_updated`
//! first, then the same object is merged into the hub object's
//! `photoSettings` and saved through `save_hub_object`. The UI
//! reads the current value from core state
//! (`VhaState::photo_settings()`, seeded from the hub object at
//! hub open), so a failed core patch leaves the displayed value
//! at the last-saved one and a failed hub save only notes
//! `photo settings not saved: {error}`. Toggling does not rescan:
//! it applies from the next import (Angular parity).
//!
//! Keyboard shortcuts ARE included (Phase 3 Slice 6, Task 3):
//! the editor section lists the 23 editable actions in
//! `shortcuts::ACTION_DISPLAY_ORDER` with their current keys
//! (`-` when unbound; `quit` as two disabled rows `w`/`q`).
//! Clicking a chip arms capture for that action by setting the
//! App-owned `shortcut_capture` Signal; the App ROOT dispatcher's
//! capture branch consumes the next keydown before every other
//! gate (fix wave: the section-local handler this replaced never
//! saw Ctrl-modified or non-character keys in the real webview —
//! Task 4 probes P3/P4): a valid `[0-9a-z]` key (not `q`/`w`)
//! applies through `shortcuts::set_key_binding` and saves
//! immediately via the commit pattern below (a same-key press
//! removes, per the helper); any other key (Esc, Space, Enter,
//! uppercase, symbol, `q`/`w`) cancels and changes nothing.
//! Disabled while the startup load failed.
//!
//! Metadata visibility toggles ARE included (Phase 3 Slice 9,
//! Task 3): the eight `buttonSettings.metaShow*` /
//! `showVideoNotes` rows under the Metadata heading commit
//! through `commit_tag_toggle` (no clear target — no App-owned
//! set is gated by them). The App already reads the same keys
//! from the settings Signal each render (Slice 9, Task 2) and
//! passes plain bools to HomeView, so the success-gated Signal
//! mirror here is the whole flow — no extra plumbing.
//!
//! Seek/preview toggles ARE included (Phase 3 Slice 12): the
//! `openAtTimestamp` (default false) and `hoverScrub` (default
//! true) rows under the playback/preview heading commit through
//! `commit_tag_toggle` (no clear target). The App reads
//! `openAtTimestamp` in `open_hub_item` (Slice 12, Task 1) and
//! threads `hoverScrub` to HomeView to gate Filmstrip-row pan
//! rendering; both read the same settings Signal here.
//!
//! Deferred with reasons (recorded): remote server settings,
//! resetSettings, vhaFileHistory editing, and applying the selected
//! language's translations (Phase 3 i18n; the dropdown only persists
//! `appState.language`). Watch toggles ARE included: they reuse core
//! `start_watching_folder`/`stop_watching_folder` verbatim plus an
//! immediate hub-object merge + `hub::save` (Tier B) — no new core
//! code. Note toggle-on also starts a core scan of that source,
//! mirroring the Angular start-watching behavior.

mod commit;
mod model;
mod view;

pub(crate) use commit::{commit_shortcut_binding, SharedSnapshot, SharedState};
pub use model::{
    annict_token, app_state_bool, app_state_f64, app_state_str, asr_files_ready,
    clamp_cluster_threshold, face_download_fingerprint, face_download_is_in_progress,
    face_download_is_terminal, face_download_percent, face_download_progress_text,
    face_download_size_label, face_download_stage, face_edit_needs_recluster, face_settings_patch,
    input_dir_rows, is_asr_download, is_dark_mode, is_semantic_download, is_show_persons_sidebar,
    language, merge_hub_pointer, merge_wizard_options, metadata_provider, normalize_face_pack,
    parse_cluster_threshold, semantic_enabled, set_annict_token, set_app_state_bool,
    set_app_state_f64, set_app_state_str, set_dark_mode, set_metadata_provider,
    set_semantic_enabled, set_show_persons_sidebar, set_tmdb_api_key, set_transcription_enabled,
    set_transcription_language, set_tvdb_api_key, set_wizard_clip_height,
    set_wizard_clip_snippet_length, set_wizard_clip_snippets, set_wizard_extract_clips,
    set_wizard_fixed, set_wizard_screenshot_size, set_wizard_ss_constant, set_wizard_ss_variable,
    should_clear_face_download, tmdb_api_key, transcription_enabled, transcription_language,
    tvdb_api_key, validate_additional_extensions, LANGUAGES, TRANSCRIPTION_LANGUAGES,
};
pub(crate) use model::{
    get_tag_toggle, photo_enabled, photo_settings_patch, set_tag_toggle_value,
    shortcut_action_label, shortcut_capture_key, shortcut_key_for_action, shortcut_rows,
    with_photo_defaults, META_TOGGLE_SPECS, QUERY_TOGGLE_SPECS, SEEK_TOGGLE_SPECS,
};
pub use view::SettingsView;
