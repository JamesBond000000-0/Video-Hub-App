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

use std::sync::{Arc, Mutex};

use dioxus::prelude::*;
use serde_json::{Map, Value, json};
use vha_core::state::VhaState;

use crate::app::ErrorDialog;
use crate::close_state::{CloseSnapshot, save_hub_object, save_settings_edit, set_input_dir_watch};
use crate::i18n::{t, t_args};
use crate::wizard::{
    WizardOptions, clamp_clip_snippet_length, clamp_clip_snippets, clamp_ss_constant,
    clamp_ss_variable, snap_height,
};

/// Supported language codes (Angular `SupportedLanguage`,
/// app-state.ts) in dropdown order.
pub const LANGUAGES: [&str; 22] = [
    "en", "ar", "bn", "zh", "zh-hant", "cs", "nl", "fr", "de", "he", "hi", "it", "ja", "ko",
    "ms", "pl", "pt", "ru", "es", "tr", "uk", "vi",
];

/// The object at `settings[key]`, created empty when missing or
/// non-object; an existing object is preserved as-is.
fn ensure_child_object<'a>(settings: &'a mut Value, key: &str) -> &'a mut Map<String, Value> {
    if !settings.is_object() {
        *settings = json!({});
    }
    let object = settings.as_object_mut().expect("object ensured above");
    let entry = object
        .entry(key.to_string())
        .or_insert_with(|| json!({}));
    if !entry.is_object() {
        *entry = json!({});
    }
    entry.as_object_mut().expect("object ensured above")
}

fn child_object_mut<'a>(settings: &'a mut Value, key: &str) -> &'a mut Map<String, Value> {
    ensure_child_object(settings, key)
}

/// `addtionalExtensions` validation, mirroring Angular
/// `settings.component.ts:isAdditionalInputValid`: every
/// comma-separated element, trimmed, must contain only
/// `[A-Za-z0-9]` (empty elements pass, as in the original regex
/// test).
pub fn validate_additional_extensions(input: &str) -> bool {
    input.split(',').all(|element| {
        element
            .trim()
            .chars()
            .all(|c| c.is_ascii_alphanumeric())
    })
}

/// Set one `appState` string field, preserving sibling appState keys
/// and every other top-level settings key.
pub fn set_app_state_str(settings: &mut Value, key: &str, value: &str) {
    let app_state = child_object_mut(settings, "appState");
    app_state.insert(key.to_string(), Value::String(value.to_string()));
}

/// Read one `appState` string field ("" when absent/non-string).
pub fn app_state_str(settings: &Value, key: &str) -> String {
    settings
        .pointer(&format!("/appState/{key}"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// Set one `appState` boolean field, preserving sibling keys.
pub fn set_app_state_bool(settings: &mut Value, key: &str, value: bool) {
    let app_state = child_object_mut(settings, "appState");
    app_state.insert(key.to_string(), Value::Bool(value));
}

/// Read one `appState` boolean field (`default` when absent/non-bool).
pub fn app_state_bool(settings: &Value, key: &str, default: bool) -> bool {
    settings
        .pointer(&format!("/appState/{key}"))
        .and_then(Value::as_bool)
        .unwrap_or(default)
}

/// Set one `appState` number field, preserving sibling keys.
pub fn set_app_state_f64(settings: &mut Value, key: &str, value: f64) {
    let app_state = child_object_mut(settings, "appState");
    app_state.insert(key.to_string(), json!(value));
}

/// Read one `appState` number field (None when absent/non-number).
pub fn app_state_f64(settings: &Value, key: &str) -> Option<f64> {
    settings
        .pointer(&format!("/appState/{key}"))
        .and_then(Value::as_f64)
}

/// Saved TMDb API key (`appState.tmdbApiKey`, "" when unset). Read by
/// the metadata lookup caller and the settings screen's key field.
pub fn tmdb_api_key(settings: &Value) -> String {
    app_state_str(settings, "tmdbApiKey")
}

pub fn set_tmdb_api_key(settings: &mut Value, key: &str) {
    set_app_state_str(settings, "tmdbApiKey", key);
}

/// Saved TVDB API key (`appState.tvdbApiKey`, "" when unset).
pub fn tvdb_api_key(settings: &Value) -> String {
    app_state_str(settings, "tvdbApiKey")
}

pub fn set_tvdb_api_key(settings: &mut Value, key: &str) {
    set_app_state_str(settings, "tvdbApiKey", key);
}

/// Saved Annict personal access token (`appState.annictToken`, "" when
/// unset). Read by the metadata lookup caller and the settings
/// screen's token field.
pub fn annict_token(settings: &Value) -> String {
    app_state_str(settings, "annictToken")
}

pub fn set_annict_token(settings: &mut Value, token: &str) {
    set_app_state_str(settings, "annictToken", token);
}

/// Default metadata provider (`appState.metadataProvider`): "auto"
/// (kind-based order), "tmdb", "tvdb" or "annict"; anything else
/// reads as auto. The lookup dialog seeds its provider choice from
/// this.
pub fn metadata_provider(settings: &Value) -> String {
    match app_state_str(settings, "metadataProvider").as_str() {
        "tmdb" => "tmdb".to_string(),
        "tvdb" => "tvdb".to_string(),
        "annict" => "annict".to_string(),
        _ => "auto".to_string(),
    }
}

pub fn set_metadata_provider(settings: &mut Value, provider: &str) {
    let provider = match provider {
        "tmdb" | "tvdb" | "annict" => provider,
        _ => "auto",
    };
    set_app_state_str(settings, "metadataProvider", provider);
}

/// Languages the speech model supports (from its processor config),
/// with display-name i18n keys, in dropdown order. "auto" lets the
/// model detect the spoken language itself.
pub const TRANSCRIPTION_LANGUAGES: [(&str, &str); 15] = [
    ("auto", "settings.languageName.auto"),
    ("ar", "settings.languageName.ar"),
    ("de", "settings.languageName.de"),
    ("el", "settings.languageName.el"),
    ("en", "settings.languageName.en"),
    ("es", "settings.languageName.es"),
    ("fr", "settings.languageName.fr"),
    ("it", "settings.languageName.it"),
    ("ja", "settings.languageName.ja"),
    ("ko", "settings.languageName.ko"),
    ("nl", "settings.languageName.nl"),
    ("pl", "settings.languageName.pl"),
    ("pt", "settings.languageName.pt"),
    ("vi", "settings.languageName.vi"),
    ("zh", "settings.languageName.zh"),
];

/// Transcription enable flag (`appState.transcriptionEnabled`,
/// default false like face recognition).
pub fn transcription_enabled(settings: &Value) -> bool {
    app_state_bool(settings, "transcriptionEnabled", false)
}

pub fn set_transcription_enabled(settings: &mut Value, enabled: bool) {
    set_app_state_bool(settings, "transcriptionEnabled", enabled);
}

/// Saved transcription language (`appState.transcriptionLanguage`),
/// normalized to a supported code; "auto" when absent or unknown.
pub fn transcription_language(settings: &Value) -> String {
    let code = app_state_str(settings, "transcriptionLanguage");
    if TRANSCRIPTION_LANGUAGES
        .iter()
        .any(|(known, _)| *known == code)
    {
        code
    } else {
        "auto".to_string()
    }
}

pub fn set_transcription_language(settings: &mut Value, language: &str) {
    let code = if TRANSCRIPTION_LANGUAGES
        .iter()
        .any(|(known, _)| *known == language)
    {
        language
    } else {
        "auto"
    };
    set_app_state_str(settings, "transcriptionLanguage", code);
}

/// Semantic search enable flag (`appState.semanticSearchEnabled`,
/// default false like the other model-backed features).
pub fn semantic_enabled(settings: &Value) -> bool {
    app_state_bool(settings, "semanticSearchEnabled", false)
}

pub fn set_semantic_enabled(settings: &mut Value, enabled: bool) {
    set_app_state_bool(settings, "semanticSearchEnabled", enabled);
}

/// Selected language code; falls back to "en" (the Angular default)
/// when unset or not a string.
pub fn language(settings: &Value) -> String {
    let code = app_state_str(settings, "language");
    if code.is_empty() {
        "en".to_string()
    } else {
        code
    }
}

/// Dark-mode toggle (`buttonSettings.darkMode.toggled`), preserving
/// sibling keys of both `buttonSettings` and `darkMode` (e.g.
/// `hidden`).
pub fn set_dark_mode(settings: &mut Value, toggled: bool) {
    let buttons = child_object_mut(settings, "buttonSettings");
    let dark = buttons
        .entry("darkMode".to_string())
        .or_insert_with(|| json!({}));
    if !dark.is_object() {
        *dark = json!({});
    }
    dark.as_object_mut()
        .expect("object ensured above")
        .insert("toggled".to_string(), Value::Bool(toggled));
}

/// Current dark-mode state (false when unset).
pub fn is_dark_mode(settings: &Value) -> bool {
    settings
        .pointer("/buttonSettings/darkMode/toggled")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// `showPersonsSidebar` gate (`buttonSettings.showPersonsSidebar.toggled`):
/// default true when absent (the sidebar was introduced opt-out).
pub fn is_show_persons_sidebar(settings: &Value) -> bool {
    settings
        .pointer("/buttonSettings/showPersonsSidebar/toggled")
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// Set `buttonSettings.showPersonsSidebar.toggled`, preserving
/// sibling keys of both `buttonSettings` and the toggle object
/// (mirrors [`set_dark_mode`]).
pub fn set_show_persons_sidebar(settings: &mut Value, toggled: bool) {
    let buttons = child_object_mut(settings, "buttonSettings");
    let toggle = buttons
        .entry("showPersonsSidebar".to_string())
        .or_insert_with(|| json!({}));
    if !toggle.is_object() {
        *toggle = json!({});
    }
    toggle
        .as_object_mut()
        .expect("object ensured above")
        .insert("toggled".to_string(), Value::Bool(toggled));
}

/// Read one tag-related `buttonSettings.<key>.toggled` flag
/// (Phase 3 Slice 3): `manualTags`/true, `autoFileTags`/true,
/// `autoFolderTags`/false, `tagUnion`/`tagIntersection`/
/// `tagExclusion`/false (Angular `settings-buttons.ts` defaults —
/// the caller passes the default). Absent or non-bool reads as
/// the default.
pub(crate) fn get_tag_toggle(settings: &Value, key: &str, default: bool) -> bool {
    settings
        .pointer(&format!("/buttonSettings/{key}/toggled"))
        .and_then(Value::as_bool)
        .unwrap_or(default)
}

/// Phase 3 Slice 7 query/sort toggle specs: `(key, label i18n key,
/// Angular default)` for every `buttonSettings` key the slice
/// adds UI for, defaults copied from
/// `src/app/common/settings-buttons.ts` (`toggled` fields):
/// token sets — `folderUnion` F, `folderIntersection` T,
/// `folderExclusion` F, `fileUnion` F, `fileIntersection` T,
/// `exclude` (file exclusion) F, `videoNotes` F; search variants —
/// `magic` T, `regex` F, `fuzzy` T, `startsWith` F; ranges —
/// `durationFilter`/`sizeFilter`/`timesPlayedFilter`/`yearFilter`/
/// `resolutionFilter`/`starFilter` all F; `hideOffline` F;
/// `showOnlyFavorites`/`showOnlyPlaylist` F; duplicates —
/// `duplicateLength`/`duplicateSize`/`duplicateHash` F;
/// `sortOrder` T; sort options ×15 — `sortOptionAlphabetical` T,
/// `sortOptionModified` T, `sortOptionSize` T, `sortOptionTime` T,
/// all others (`Alphabetical2`, `AspectRatio`, `Created`,
/// `FolderSize`, `Fps`, `LastPlayed`, `Playlist`, `Star`, `Tags`,
/// `TimesPlayed`, `Year`) F.
pub(crate) const QUERY_TOGGLE_SPECS: [(&str, &str, bool); 39] = [
    ("folderUnion", "settings.query.folderUnion", false),
    ("folderIntersection", "settings.query.folderIntersection", true),
    ("folderExclusion", "settings.query.folderExclusion", false),
    ("fileUnion", "settings.query.fileUnion", false),
    ("fileIntersection", "settings.query.fileIntersection", true),
    ("exclude", "settings.query.exclude", false),
    ("videoNotes", "settings.query.videoNotes", false),
    ("magic", "settings.query.magic", true),
    ("regex", "settings.query.regex", false),
    ("fuzzy", "settings.query.fuzzy", true),
    ("startsWith", "settings.query.startsWith", false),
    ("durationFilter", "settings.query.durationFilter", false),
    ("sizeFilter", "settings.query.sizeFilter", false),
    ("timesPlayedFilter", "settings.query.timesPlayedFilter", false),
    ("yearFilter", "settings.query.yearFilter", false),
    ("resolutionFilter", "settings.query.resolutionFilter", false),
    ("starFilter", "settings.query.starFilter", false),
    ("hideOffline", "settings.query.hideOffline", false),
    ("showOnlyFavorites", "settings.query.showOnlyFavorites", false),
    ("showOnlyPlaylist", "settings.query.showOnlyPlaylist", false),
    ("duplicateLength", "settings.query.duplicateLength", false),
    ("duplicateSize", "settings.query.duplicateSize", false),
    ("duplicateHash", "settings.query.duplicateHash", false),
    ("sortOrder", "settings.query.sortOrder", true),
    ("sortOptionAlphabetical", "settings.query.sortOptionAlphabetical", true),
    ("sortOptionAlphabetical2", "settings.query.sortOptionAlphabetical2", false),
    ("sortOptionAspectRatio", "settings.query.sortOptionAspectRatio", false),
    ("sortOptionCreated", "settings.query.sortOptionCreated", false),
    ("sortOptionFolderSize", "settings.query.sortOptionFolderSize", false),
    ("sortOptionFps", "settings.query.sortOptionFps", false),
    ("sortOptionLastPlayed", "settings.query.sortOptionLastPlayed", false),
    ("sortOptionModified", "settings.query.sortOptionModified", true),
    ("sortOptionPlaylist", "settings.query.sortOptionPlaylist", false),
    ("sortOptionSize", "settings.query.sortOptionSize", true),
    ("sortOptionStar", "settings.query.sortOptionStar", false),
    ("sortOptionTags", "settings.query.sortOptionTags", false),
    ("sortOptionTime", "settings.query.sortOptionTime", true),
    ("sortOptionTimesPlayed", "settings.query.sortOptionTimesPlayed", false),
    ("sortOptionYear", "settings.query.sortOptionYear", false),
];

/// Phase 3 Slice 9 metadata-visibility toggle specs: `(key,
/// label i18n key, Angular default)` for the seven `metaShow*` keys plus
/// `showVideoNotes`, defaults copied from
/// `src/app/common/settings-buttons.ts` (`toggled` fields:
/// duration/size/resolution/timesPlayed/year true, bitrate/fps
/// false; `showVideoNotes` false). Labels follow the
/// details-pane row names in `home.rs` (長さ, 解像度, 再生回数)
/// with を表示; `showVideoNotes` uses `i18n/ja.json`'s hint
/// verbatim. The App reads the same keys/defaults from the
/// settings Signal each render (Task 2) — these rows only write.
pub(crate) const META_TOGGLE_SPECS: [(&str, &str, bool); 8] = [
    ("metaShowDuration", "settings.meta.metaShowDuration", true),
    ("metaShowSize", "settings.meta.metaShowSize", true),
    ("metaShowResolution", "settings.meta.metaShowResolution", true),
    ("metaShowBitrate", "settings.meta.metaShowBitrate", false),
    ("metaShowFps", "settings.meta.metaShowFps", false),
    ("metaShowTimesPlayed", "settings.meta.metaShowTimesPlayed", true),
    ("metaShowYear", "settings.meta.metaShowYear", true),
    ("showVideoNotes", "settings.meta.showVideoNotes", false),
];

/// Phase 3 Slice 12 seek/preview toggle specs: `(key, label i18n
/// key, Angular default)` for `openAtTimestamp` (default false) and
/// `hoverScrub` (default true), defaults and labels copied from
/// `src/app/common/settings-buttons.ts` (`toggled` fields;
/// `BUTTONS.openAtTimestampHint` / `BUTTONS.hoverScrubHint` in
/// `i18n/ja.json`). The App reads the same keys/defaults from
/// the settings Signal each render (`openAtTimestamp` in
/// `open_hub_item`, `hoverScrub` threaded to HomeView) — these
/// rows only write.
pub(crate) const SEEK_TOGGLE_SPECS: [(&str, &str, bool); 2] = [
    ("openAtTimestamp", "settings.seek.openAtTimestamp", false),
    ("hoverScrub", "settings.seek.hoverScrub", true),
];

/// Set one tag-related `buttonSettings.<key>.toggled` flag,
/// creating the `buttonSettings`/`<key>` objects when missing or
/// non-object and preserving sibling keys of both (e.g. `hidden`),
/// mirroring [`set_dark_mode`].
pub(crate) fn set_tag_toggle_value(settings: &mut Value, key: &str, on: bool) {
    let buttons = child_object_mut(settings, "buttonSettings");
    let toggle = buttons
        .entry(key.to_string())
        .or_insert_with(|| json!({}));
    if !toggle.is_object() {
        *toggle = json!({});
    }
    toggle
        .as_object_mut()
        .expect("object ensured above")
        .insert("toggled".to_string(), Value::Bool(on));
}

/// Translated label for one shortcut action (`settings.shortcut.*`
/// keys — every display-order action plus `quit` has one, so no
/// English fallback is needed). Unknown actions (never passed by the
/// editor) fall back to a generic label.
pub(crate) fn shortcut_action_label(action: &str) -> String {
    let key = match action {
        "showThumbnails" => "settings.shortcut.showThumbnails",
        "showFilmstrip" => "settings.shortcut.showFilmstrip",
        "showFullView" => "settings.shortcut.showFullView",
        "showDetails" => "settings.shortcut.showDetails",
        "showDetails2" => "settings.shortcut.showDetails2",
        "showFiles" => "settings.shortcut.showFiles",
        "showClips" => "settings.shortcut.showClips",
        "focusOnFile" => "settings.shortcut.focusOnFile",
        "focusOnMagic" => "settings.shortcut.focusOnMagic",
        "fuzzySearch" => "settings.shortcut.fuzzySearch",
        "makeSmaller" => "settings.shortcut.makeSmaller",
        "makeLarger" => "settings.shortcut.makeLarger",
        "shuffleGalleryNow" => "settings.shortcut.shuffleGalleryNow",
        "toggleSettings" => "settings.shortcut.toggleSettings",
        "hideSidebar" => "settings.shortcut.hideSidebar",
        "clearAllFilters" => "settings.shortcut.clearAllFilters",
        "showTagTray" => "settings.shortcut.showTagTray",
        "showAutoTags" => "settings.shortcut.showAutoTags",
        "showMoreInfo" => "settings.shortcut.showMoreInfo",
        "compactView" => "settings.shortcut.compactView",
        "toggleMinimalMode" => "settings.shortcut.toggleMinimalMode",
        "darkMode" => "settings.shortcut.darkMode",
        "startWizard" => "settings.shortcut.startWizard",
        "quit" => "settings.shortcut.quit",
        _ => "settings.shortcut.other",
    };
    t(key)
}

/// The key currently bound to `action` in an effective shortcuts
/// map, if any. A hand-edited map could bind one action to
/// several keys; the choice here is deterministic (smallest key)
/// rather than hash-order dependent. The forced `"0"` entry of
/// [`crate::shortcuts::shortcuts_map`] shows `clearAllFilters`
/// as bound to `0` even when absent on disk — matching dispatch.
pub(crate) fn shortcut_key_for_action(
    map: &std::collections::HashMap<String, String>,
    action: &str,
) -> Option<String> {
    map.iter()
        .filter(|(_, bound)| bound.as_str() == action)
        .map(|(key, _)| key)
        .min()
        .cloned()
}

/// Editor rows: every editable action in display order with its
/// current key (`None` = unbound, rendered `-`). `quit` is
/// excluded (the editor renders it as two disabled rows).
pub(crate) fn shortcut_rows(settings: &Value) -> Vec<(&'static str, Option<String>)> {
    let map = crate::shortcuts::shortcuts_map(settings);
    crate::shortcuts::ACTION_DISPLAY_ORDER
        .iter()
        .map(|action| (*action, shortcut_key_for_action(&map, action)))
        .collect()
}

/// The key text a capture keydown contributes: character keys
/// pass their text through (validity — single `[0-9a-z]`, not
/// `q`/`w` — is the `set_key_binding` helper's call, so an
/// uppercase/symbol/q/w press reaches it and is rejected there);
/// every non-character key (Esc, arrows, Enter, …) contributes
/// nothing. Either way the root dispatcher's capture branch ends
/// the capture (consuming the keydown first).
pub(crate) fn shortcut_capture_key(key: &Key) -> Option<String> {
    match key {
        Key::Character(text) => Some(text.clone()),
        _ => None,
    }
}

/// Clustering-threshold clamp/round (Angular `changeFaceThreshold`):
/// round to 2dp, then clamp into 0.1–0.9. Callers gate non-finite
/// input first ([`parse_cluster_threshold`]).
pub fn clamp_cluster_threshold(value: f64) -> f64 {
    let rounded = (value * 100.0).round() / 100.0;
    rounded.clamp(0.1, 0.9)
}

/// Parse a threshold number-input value: the clamped/rounded f64
/// when the text parses to a finite number, else `None` (Angular
/// ignores a NaN parse — no edit is emitted and the controlled
/// input keeps showing the current value).
pub fn parse_cluster_threshold(text: &str) -> Option<f64> {
    let value: f64 = text.trim().parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    Some(clamp_cluster_threshold(value))
}

/// Whole-object face-settings patch (spec amendment): the current
/// settings filled with the core defaults
/// (`persons::with_face_defaults`, which also preserves extra keys),
/// with the single edited `key` replaced by `value`.
pub fn face_settings_patch(current: &Value, key: &str, value: Value) -> Value {
    let mut patch = crate::persons::with_face_defaults(current);
    if let Some(object) = patch.as_object_mut() {
        object.insert(key.to_string(), value);
    }
    patch
}

/// Photo settings with missing keys filled from the core defaults
/// (`photo_settings_with_defaults`: `{enabled: false}` overlaid
/// with the saved object's keys, extra keys preserved; a
/// non-object `settings` yields the defaults object itself),
/// mirroring [`face_settings_patch`]'s defaults fill.
pub(crate) fn with_photo_defaults(settings: &Value) -> Value {
    vha_core::photo::photo_settings_with_defaults(Some(settings))
}

/// Whole-object photo-settings patch: the defaults-filled current
/// settings with `enabled` replaced.
pub(crate) fn photo_settings_patch(current: &Value, enabled: bool) -> Value {
    let mut patch = with_photo_defaults(current);
    if let Some(object) = patch.as_object_mut() {
        object.insert("enabled".to_string(), Value::Bool(enabled));
    }
    patch
}

/// Current `photoSettings.enabled` (false when absent/non-bool).
pub(crate) fn photo_enabled(settings: &Value) -> bool {
    settings
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Whether a committed face-settings patch must also trigger a
/// recluster (Angular `onFaceSettingsChanged` snapshot compare):
/// the cluster threshold or the attributes toggle actually changed
/// (previous-value snapshot), face recognition is enabled in the
/// new object, and the index is not model-mismatched (the Persons
/// screen gates its Recluster button on mismatch too — a core
/// scan-family pass on mismatch would reset face data, so the
/// auto-trigger must not bypass that gate).
pub fn face_edit_needs_recluster(
    previous_threshold: f64,
    previous_attributes_enabled: bool,
    patch: &Value,
    model_mismatch: bool,
) -> bool {
    if model_mismatch {
        return false;
    }
    let enabled = patch
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !enabled {
        return false;
    }
    let threshold = patch
        .get("clusterThreshold")
        .and_then(Value::as_f64)
        .unwrap_or(previous_threshold);
    let attributes_enabled = patch
        .get("attributesEnabled")
        .and_then(Value::as_bool)
        .unwrap_or(previous_attributes_enabled);
    threshold != previous_threshold || attributes_enabled != previous_attributes_enabled
}

/// Normalized model pack for display/download (`quality` for
/// anything unrecognized, mirroring core `pack_name`).
pub fn normalize_face_pack(pack: &str) -> &str {
    match pack {
        "quality" | "light" | "lvface" => pack,
        _ => "quality",
    }
}

/// Approximate pack download size shown on the download button
/// (Angular `downloadSizeLabel`).
pub fn face_download_size_label(pack: &str) -> String {
    match normalize_face_pack(pack) {
        "light" => "~15 MB".to_string(),
        "lvface" => t("settings.face.lvfaceDownloadSize"),
        _ => "~289 MB".to_string(),
    }
}

/// Download percentage: 0 when the total is unknown (0), capped at
/// 100 (Angular `downloadPercent`).
pub fn face_download_percent(received: u64, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    ((received as f64 / total as f64) * 100.0).floor().min(100.0) as u64
}

/// Download progress text: received/total in MB with one decimal,
/// or just the received MB while the total is unknown (Angular
/// `downloadProgressText`).
pub fn face_download_progress_text(received: u64, total: u64) -> String {
    let received_mb = received as f64 / 1048576.0;
    if total > 0 {
        format!("{received_mb:.1} / {:.1} MB", total as f64 / 1048576.0)
    } else {
        format!("{received_mb:.1} MB")
    }
}

/// The `stage` field of a download-progress payload ("" for
/// Null/missing/non-string).
pub fn face_download_stage(payload: &Value) -> &str {
    payload
        .get("stage")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// Whether a download stage means work is running (`downloading`
/// or `extracting`; Angular `downloadInProgress`).
pub fn face_download_is_in_progress(stage: &str) -> bool {
    matches!(stage, "downloading" | "extracting")
}

/// Whether a download stage is terminal (`done`/`error`/`cancelled`
/// stay visible ~6s, then auto-clear — spec amendment).
pub fn face_download_is_terminal(stage: &str) -> bool {
    matches!(stage, "done" | "error" | "cancelled")
}

fn download_u64(payload: &Value, key: &str) -> u64 {
    match payload.get(key) {
        Some(number) => number
            .as_u64()
            .unwrap_or_else(|| number.as_f64().map(|f| f as u64).unwrap_or(0)),
        None => 0,
    }
}

/// Identity fingerprint of one download-progress payload
/// `(pack, stage, received, total, message)`, or `None` for
/// non-object payloads / a missing stage. The auto-clear sleeper
/// compares fingerprints so it can never clear a NEWER progress
/// payload that replaced the terminal one it was armed for.
pub fn face_download_fingerprint(
    payload: &Value,
) -> Option<(String, String, u64, u64, String)> {
    let _ = payload.as_object()?;
    let stage = face_download_stage(payload);
    if stage.is_empty() {
        return None;
    }
    let text = |key: &str| {
        payload
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    Some((
        text("pack"),
        stage.to_string(),
        download_u64(payload, "received"),
        download_u64(payload, "total"),
        text("message"),
    ))
}

/// Auto-clear guard for an armed terminal-download sleeper: clear
/// only when the generation is unchanged (no newer progress of any
/// kind arrived since arming) and the current payload still has
/// the armed fingerprint.
pub fn should_clear_face_download(
    armed_generation: u64,
    current_generation: u64,
    armed: &Option<(String, String, u64, u64, String)>,
    current: &Option<(String, String, u64, u64, String)>,
) -> bool {
    armed_generation == current_generation && armed.is_some() && armed == current
}

/// Whether every speech-model file is present. An empty list is not
/// ready: it means the model directory could not be resolved.
pub fn asr_files_ready(present: &[bool]) -> bool {
    !present.is_empty() && present.iter().all(|present| *present)
}

/// Whether a `face-download-progress` payload belongs to the speech
/// model download (pack "asr") rather than a face pack.
pub fn is_asr_download(payload: &Value) -> bool {
    payload.get("pack").and_then(Value::as_str) == Some("asr")
}

/// Whether one `face-download-progress` payload belongs to the semantic
/// embedding model (pack "semantic") instead of a face pack.
pub fn is_semantic_download(payload: &Value) -> bool {
    payload.get("pack").and_then(Value::as_str) == Some("semantic")
}

/// Hub-pointer upkeep (Angular home.component.ts:779-783): record
/// the just-opened/created hub in `appState.currentVhaFile` /
/// `appState.hubName`, preserving sibling appState keys. Core's
/// `close_with_save` falls back to `currentVhaFile` when no current
/// hub is set in backend state, so this merge is load-bearing.
pub fn merge_hub_pointer(settings: &mut Value, hub_path: &str, hub_name: &str) {
    set_app_state_str(settings, "currentVhaFile", hub_path);
    set_app_state_str(settings, "hubName", hub_name);
}

/// Merge the wizard form state into `wizardOptions` field-wise
/// (the `build_payload` shape is exactly the persisted
/// wizardOptions shape, clamped/snapped): only the payload's
/// managed keys are inserted/overwritten, so any key already in
/// `wizardOptions` that this build does not model survives
/// verbatim — unlike a wholesale replace, which would silently
/// drop it on the first wizard keystroke. When `wizardOptions`
/// is absent or not an object it falls back to setting the
/// payload object. All other settings keys are preserved. This
/// is the same source the wizard seeds from at startup.
pub fn merge_wizard_options(settings: &mut Value, wizard: &WizardOptions) {
    if !settings.is_object() {
        *settings = json!({});
    }
    let payload = wizard.build_payload();
    let object = settings.as_object_mut().expect("object ensured above");
    let existing = object
        .entry("wizardOptions".to_string())
        .or_insert_with(|| json!({}));
    if existing.is_object() {
        if let Some(payload_object) = payload.as_object() {
            let existing_object =
                existing.as_object_mut().expect("is_object checked above");
            for (key, value) in payload_object {
                existing_object.insert(key.clone(), value.clone());
            }
            return;
        }
    }
    *existing = payload;
}

fn wizard_child(settings: &mut Value) -> &mut Map<String, Value> {
    ensure_child_object(settings, "wizardOptions")
}

/// Individual wizard-default setters used by the settings screen.
/// Each preserves every other wizardOptions field and snaps/clamps
/// exactly like the wizard payload builder.
pub fn set_wizard_fixed(settings: &mut Value, fixed: bool) {
    wizard_child(settings).insert(
        "isFixedNumberOfScreenshots".to_string(),
        Value::Bool(fixed),
    );
}

pub fn set_wizard_ss_constant(settings: &mut Value, value: u64) {
    wizard_child(settings).insert(
        "ssConstant".to_string(),
        Value::from(clamp_ss_constant(value)),
    );
}

pub fn set_wizard_ss_variable(settings: &mut Value, value: u64) {
    wizard_child(settings).insert(
        "ssVariable".to_string(),
        Value::from(clamp_ss_variable(value)),
    );
}

pub fn set_wizard_screenshot_size(settings: &mut Value, value: u64) {
    wizard_child(settings).insert(
        "screenshotSizeForImport".to_string(),
        Value::from(snap_height(value, 288)),
    );
}

pub fn set_wizard_extract_clips(settings: &mut Value, value: bool) {
    wizard_child(settings).insert("extractClips".to_string(), Value::Bool(value));
}

pub fn set_wizard_clip_snippets(settings: &mut Value, value: u64) {
    wizard_child(settings).insert(
        "clipSnippets".to_string(),
        Value::from(clamp_clip_snippets(value)),
    );
}

pub fn set_wizard_clip_snippet_length(settings: &mut Value, value: u64) {
    wizard_child(settings).insert(
        "clipSnippetLength".to_string(),
        Value::from(clamp_clip_snippet_length(value)),
    );
}

pub fn set_wizard_clip_height(settings: &mut Value, value: u64) {
    wizard_child(settings).insert(
        "clipHeight".to_string(),
        Value::from(snap_height(value, 144)),
    );
}

/// Parse a number-input value like the wizard does: parsed u64 when
/// possible (via f64, accepting "10.5" -> 10), else `current`.
fn parse_count(text: &str, current: u64) -> u64 {
    text.trim()
        .parse::<f64>()
        .map(|v| v as u64)
        .unwrap_or(current)
}

/// One `(index, path, watch)` row of the hub's inputDirs, sorted by
/// numeric index.
pub fn input_dir_rows(hub: &Value) -> Vec<(u64, String, bool)> {
    let Some(dirs) = hub.get("inputDirs").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut rows: Vec<(u64, String, bool)> = dirs
        .iter()
        .filter_map(|(key, entry)| {
            let index: u64 = key.parse().ok()?;
            Some((
                index,
                entry
                    .get("path")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                entry
                    .get("watch")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            ))
        })
        .collect();
    rows.sort_by_key(|(index, _, _)| *index);
    rows
}

/// `Arc` prop wrappers: Dioxus component props must implement
/// `PartialEq` (memoization compare), which `Arc<VhaState>` /
/// `Arc<Mutex<...>>` do not. Equality is pointer identity — the
/// same shared instance across renders compares equal.
#[derive(Clone)]
pub(crate) struct SharedState(pub std::sync::Arc<VhaState>);

impl PartialEq for SharedState {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone)]
pub(crate) struct SharedSnapshot(pub std::sync::Arc<Mutex<CloseSnapshot>>);

impl PartialEq for SharedSnapshot {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

/// Show a save failure in the shell error dialog + status line (the
/// same surface the hub Play save failure uses). The settings
/// Signal and snapshot keep the last-saved values, so controlled
/// inputs visibly revert.
fn report_save_failure(
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    context: &str,
    error: &str,
) {
    error_dialog.set(Some(ErrorDialog {
        title: t("common.error"),
        content: t("settings.saveFailed"),
        details: error.to_string(),
    }));
    status_note.set(format!("{context} save failed: {error}"));
}

/// Commit one settings edit through the guarded save-on-change path:
/// persist first, mirror the merged value into the settings Signal
/// on success, then run `on_success` (toggle-off clears and the like)
/// before any failure is reported. The mirror writes only when the
/// merged value differs, so a no-op save still runs `on_success` —
/// exactly as the toggle wrappers did before this consolidation. A
/// failed save (including the load-failed block inside
/// `save_settings_edit`) changes nothing and reports via
/// `report_save_failure` under `context`.
fn commit_edit_then<E, S>(
    snapshot: &SharedSnapshot,
    state: &SharedState,
    settings: &mut Signal<Value>,
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    context: &str,
    edit: E,
    on_success: S,
) where
    E: FnOnce(&mut Value),
    S: FnOnce(),
{
    match save_settings_edit(&snapshot.0, &state.0.settings_file(), edit) {
        Ok(merged) => {
            if *settings.read() != merged {
                settings.set(merged);
            }
            on_success();
        }
        Err(error) => report_save_failure(error_dialog, status_note, context, &error),
    }
}

/// Commit one settings edit through the guarded save-on-change path
/// and mirror the merged value into the settings Signal on success.
/// Used by the plain (non-wizard) fields.
fn commit_edit<F>(
    snapshot: &SharedSnapshot,
    state: &SharedState,
    settings: &mut Signal<Value>,
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    edit: F,
) where
    F: FnOnce(&mut Value),
{
    commit_edit_then(
        snapshot,
        state,
        settings,
        error_dialog,
        status_note,
        "settings",
        edit,
        || {},
    );
}

/// Replace the session path mappings (in-memory only, never persisted):
/// write the process-global store the playback launch paths read, then
/// the editor Signal.
fn commit_session_mappings(
    mut mappings: Signal<Vec<crate::path_resolve::PathMapping>>,
    next: Vec<crate::path_resolve::PathMapping>,
) {
    crate::path_resolve::set_session_path_mappings(next.clone());
    mappings.set(next);
}

/// Open the async folder picker at most once at a time (guard Signal)
/// and write the chosen folder into `target`; a cancelled dialog
/// changes nothing.
fn pick_folder_into(mut target: Signal<String>, mut open: Signal<bool>) {
    if *open.read() {
        return;
    }
    open.set(true);
    spawn(async move {
        let picked = rfd::AsyncFileDialog::new().pick_folder().await;
        open.set(false);
        if let Some(handle) = picked {
            target.set(handle.path().to_string_lossy().to_string());
        }
    });
}

/// Commit one wizard-default edit: persist into
/// `settings.wizardOptions` first, and only on success mirror the
/// same change into the wizard form Signal (so the wizard seeds
/// from edited defaults). The App-level wizard-persistence effect
/// then sees the wizard value already reflected in settings and
/// skips its save via the equality guard.
fn commit_wizard_edit<S, W>(
    snapshot: &SharedSnapshot,
    state: &SharedState,
    settings: &mut Signal<Value>,
    wizard: &mut Signal<WizardOptions>,
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    edit_settings: S,
    edit_wizard: W,
) where
    S: FnOnce(&mut Value),
    W: FnOnce(&mut WizardOptions),
{
    commit_edit_then(
        snapshot,
        state,
        settings,
        error_dialog,
        status_note,
        "wizard settings",
        edit_settings,
        || {
            let mut w = wizard.write();
            edit_wizard(&mut w);
        },
    );
}

/// Commit one `showPersonsSidebar` toggle (settings.json path):
/// same save-on-change shape as [`commit_edit`], plus the
/// belt-and-suspenders clear of the App-owned person filter when
/// the toggle goes OFF — the sidebar that normally offers the
/// clear affordance disappears with the gate, so an invisible
/// active filter must not strand the narrowed grid (the Home
/// toolbar clear chip, shown whenever a filter is active, is the
/// second mechanism). The filter clears only on a successful save:
/// a failed save reverts the controlled checkbox to on.
fn commit_show_persons_sidebar(
    snapshot: &SharedSnapshot,
    state: &SharedState,
    settings: &mut Signal<Value>,
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    face_person_filter: &mut Signal<String>,
    toggled: bool,
) {
    commit_edit_then(
        snapshot,
        state,
        settings,
        error_dialog,
        status_note,
        "settings",
        |s| set_show_persons_sidebar(s, toggled),
        || {
            if !toggled {
                face_person_filter.set(String::new());
            }
        },
    );
}

/// Commit one tag toggle (Phase 3 Slice 3, Task 4): the same
/// save-on-change shape as [`commit_show_persons_sidebar`]
/// (`buttonSettings.<key>.toggled` via [`set_tag_toggle_value`]),
/// plus — for the three FILTER toggles only — clearing the
/// corresponding App-owned filter set Signal when the toggle goes
/// OFF (Angular parity; the set is already empty while off, and
/// typed rows hide with the toggle). The clear happens only on a
/// successful save: a failed save reverts the controlled checkbox
/// to on, so the set must stay. The manual/auto source toggles pass
/// `None` (source gates only, never clear a set). Chip-click
/// auto-enable needs no extra wiring here: the App autoset callback
/// writes `toggled = true` into this same settings Signal, which
/// these checkboxes read back every render.
fn commit_tag_toggle(
    snapshot: &SharedSnapshot,
    state: &SharedState,
    settings: &mut Signal<Value>,
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    key: &str,
    toggled: bool,
    clear_target: Option<&mut Signal<Vec<String>>>,
) {
    commit_edit_then(
        snapshot,
        state,
        settings,
        error_dialog,
        status_note,
        "settings",
        |s| set_tag_toggle_value(s, key, toggled),
        || {
            if !toggled {
                if let Some(target) = clear_target {
                    target.set(Vec::new());
                }
            }
        },
    );
}

/// What a query-toggle commit clears when the toggle goes off
/// (Phase 3 Slice 7, Task 3): nothing, a token-set Signal (the
/// seven folder/file/notes sets), or a search-variant string
/// Signal (`magic`/`fuzzy`/`startsWith` — Angular clears those
/// strings in the toggle gesture, `home.component.ts` lines
/// 1959-1967; note Angular clears on either direction, controller
/// ruling (a) pins the toggle-OFF direction).
#[derive(Clone, Copy)]
enum QueryClear {
    None,
    Tokens(Signal<Vec<String>>),
    SearchText(Signal<String>),
}

/// Commit one Slice 7 query/sort toggle: the same save-on-change
/// shape as [`commit_tag_toggle`], plus clearing the mapped
/// token set / search string Signal when the toggle goes OFF.
/// The clear happens only on a successful save (a failed save
/// reverts the controlled checkbox, so the set/string must
/// stay). `regex` passes [`QueryClear::None`]: Angular does not
/// clear the regex string on toggle (no branch for it), unlike
/// magic/fuzzy/startsWith.
fn commit_query_toggle(
    snapshot: &SharedSnapshot,
    state: &SharedState,
    settings: &mut Signal<Value>,
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    key: &str,
    toggled: bool,
    clear_target: QueryClear,
) {
    commit_edit_then(
        snapshot,
        state,
        settings,
        error_dialog,
        status_note,
        "settings",
        |s| set_tag_toggle_value(s, key, toggled),
        || {
            if !toggled {
                match clear_target {
                    QueryClear::None => {}
                    QueryClear::Tokens(mut target) => target.set(Vec::new()),
                    QueryClear::SearchText(mut target) => target.set(String::new()),
                }
            }
        },
    );
}

/// Commit one shortcut rebinding (Phase 3 Slice 6, Task 3):
/// the same save-on-change shape as [`commit_tag_toggle`]
/// (`shortcuts::set_key_binding` through `save_settings_edit`,
/// settings Signal mirrored only on success — a failed save
/// leaves the row showing the last-saved key). The helper
/// rejects invalid keys and `q`/`w` without mutating, and
/// `save_settings_edit` skips the write when nothing changed,
/// so an invalid captured key is a silent no-op. BINDING
/// (Task 2 review carry-forward): only actions from
/// `ACTION_DISPLAY_ORDER` may ever reach `set_key_binding` —
/// never `"quit"` (that would delete the `q`/`w` bindings);
/// the guard below enforces it even if a future caller slips.
/// `pub(crate)` since the fix wave: the App root dispatcher's
/// capture branch commits through this same path.
pub(crate) fn commit_shortcut_binding(
    snapshot: &SharedSnapshot,
    state: &SharedState,
    settings: &mut Signal<Value>,
    error_dialog: &mut Signal<Option<ErrorDialog>>,
    status_note: &mut Signal<String>,
    key: &str,
    action: &str,
) {
    if !crate::shortcuts::ACTION_DISPLAY_ORDER.contains(&action) {
        return;
    }
    commit_edit_then(
        snapshot,
        state,
        settings,
        error_dialog,
        status_note,
        "settings",
        |s| crate::shortcuts::set_key_binding(s, key, action),
        || {},
    );
}

/// Merge `patch` under `key` into the hub snapshot object and save
/// it immediately (the watch-toggle snapshot pattern): the
/// hub-object Signal updates before the save attempt; on failure the
/// merged object stays in the snapshot dirty for the close-save
/// retry and only `"{label} not saved: {error}"` is noted (the core
/// patch stands). Returns the hub clone it merged into (`None`
/// when no hub is open) so a caller can still derive data — e.g.
/// the face-images list, which the merge does not touch — from it.
/// Callers pass
/// the label each outcome used before this consolidation (`face
/// settings` / `photo settings`).
fn merge_patch_into_hub_and_save(
    snapshot: &SharedSnapshot,
    hub_object: &mut Signal<Option<Value>>,
    status_note: &mut Signal<String>,
    key: &str,
    patch: &Value,
    label: &str,
) -> Option<Value> {
    let mut hub = hub_object.read().clone();
    if let Some(hub_value) = hub.as_mut() {
        if !hub_value.is_object() {
            *hub_value = json!({});
        }
        if let Some(object) = hub_value.as_object_mut() {
            object.insert(key.to_string(), patch.clone());
        }
        let saved_hub = hub_value.clone();
        hub_object.set(Some(saved_hub.clone()));
        if let Err(error) = save_hub_object(&snapshot.0, &saved_hub) {
            status_note.set(format!("{label} not saved: {error}"));
        }
    }
    hub
}

/// Commit one face-settings edit (whole-object patch flow):
/// build `with_face_defaults(current core settings)` with `key`
/// replaced, send it to core `face_settings_updated` FIRST, then
/// merge the same object into the hub object's `faceSettings` and
/// save immediately via `save_hub_object` (the watch-toggle
/// snapshot pattern). Failure handling follows the local
/// conventions: a failed core patch changes nothing (the UI reads
/// core state, so the controlled input reverts) and only notes the
/// status; a failed hub save likewise only notes
/// `face settings not saved: {error}` — the core patch stands
/// (next hub open re-seeds from disk) and the snapshot keeps the
/// merged hub dirty for the close-save retry. A threshold/
/// attributes change while enabled (previous-value snapshot,
/// updated here on every successful core patch) additionally
/// emits `face_recluster` with the hub images verbatim.
fn commit_face_edit(
    state: &SharedState,
    snapshot: &SharedSnapshot,
    sink: &Arc<dyn vha_core::EventSink>,
    hub_object: &mut Signal<Option<Value>>,
    status_note: &mut Signal<String>,
    previous: &mut Signal<(f64, bool)>,
    key: &str,
    value: Value,
    model_mismatch: bool,
) {
    let current = state
        .0
        .face_settings()
        .unwrap_or_else(|_| Value::Null);
    let patch = face_settings_patch(&current, key, value);
    let (previous_threshold, previous_attributes) = *previous.read();
    if let Err(error) =
        vha_core::handlers::face_settings_updated(&state.0, sink, vec![patch.clone()])
    {
        status_note.set(format!("face settings not saved: {error}"));
        return;
    }
    let needs_recluster = face_edit_needs_recluster(
        previous_threshold,
        previous_attributes,
        &patch,
        model_mismatch,
    );
    let new_threshold = patch
        .get("clusterThreshold")
        .and_then(Value::as_f64)
        .unwrap_or(previous_threshold);
    let new_attributes = patch
        .get("attributesEnabled")
        .and_then(Value::as_bool)
        .unwrap_or(previous_attributes);
    previous.set((new_threshold, new_attributes));

    // Merge the same object into the hub snapshot object + save.
    // The hub-object Signal updates before the save attempt
    // (watch-toggle pattern); on failure the merged object stays
    // in the snapshot dirty for the close-save retry.
    let hub = merge_patch_into_hub_and_save(
        snapshot,
        hub_object,
        status_note,
        "faceSettings",
        &patch,
        "face settings",
    );

    if needs_recluster {
        let images = hub
            .as_ref()
            .and_then(|hub_value| hub_value.get("images"))
            .cloned()
            .unwrap_or_else(|| json!([]));
        let _ = vha_core::handlers::face_recluster(&state.0, sink, vec![images]);
    }
}

/// Commit one photo-settings edit (whole-object patch flow,
/// mirroring [`commit_face_edit`]): build the defaults-filled
/// current settings (`VhaState::photo_settings()`, seeded from the
/// hub object at hub open) with `enabled` replaced, send it to
/// core `photo_settings_updated` FIRST (its args are
/// `(state, [patch])` — no sink), then merge the same object into
/// the hub object's `photoSettings` and save immediately via
/// `save_hub_object`. A failed core patch changes nothing (the UI
/// reads core state, so the controlled checkbox reverts) and a
/// failed hub save leaves the core patch standing; both only note
/// `photo settings not saved: {error}` in the status line (the hub
/// snapshot keeps the merged object dirty for the close-save
/// retry). Toggling never rescans — it applies from the next
/// import.
fn commit_photo_edit(
    state: &SharedState,
    snapshot: &SharedSnapshot,
    hub_object: &mut Signal<Option<Value>>,
    status_note: &mut Signal<String>,
    enabled: bool,
) {
    let current = state.0.photo_settings().unwrap_or(Value::Null);
    let patch = photo_settings_patch(&current, enabled);
    if let Err(error) = vha_core::handlers::photo_settings_updated(&state.0, vec![patch.clone()]) {
        status_note.set(format!("photo settings not saved: {error}"));
        return;
    }

    // Merge the same object into the hub snapshot object + save
    // (face-edit pattern): the hub-object Signal updates before
    // the save attempt; on failure the merged object stays in the
    // snapshot dirty for the close-save retry.
    let _ = merge_patch_into_hub_and_save(
        snapshot,
        hub_object,
        status_note,
        "photoSettings",
        &patch,
        "photo settings",
    );
}

/// Settings screen. All controls are disabled (and the load error
/// is shown) when the startup settings load failed — saving is
/// blocked in that state, see `close_state::save_settings_edit`.
/// Text fields keep a local draft and commit on change (blur/Enter)
/// so typing is not fought by rerenders.
#[component]
pub fn SettingsView(
    settings: Signal<Value>,
    wizard: Signal<WizardOptions>,
    hub_object: Signal<Option<Value>>,
    /// Last `face-model-status-returning` payload (App-owned;
    /// `Value::Null` while unknown).
    face_model_status: Signal<Value>,
    /// Last `face-download-progress` payload (App-owned).
    face_download: Signal<Value>,
    /// Last speech-model download payload, routed from the same
    /// `face-download-progress` channel (pack "asr").
    asr_download: Signal<Value>,
    /// Last semantic embedding model download payload (pack
    /// "semantic", same channel).
    semantic_download: Signal<Value>,
    /// Last slim `face-index-returning` payload (App-owned): the
    /// model-mismatch note and the stats line read it RAW.
    face_index: Signal<Value>,
    /// App-owned home person filter; cleared when the
    /// `showPersonsSidebar` toggle goes off (see
    /// `commit_show_persons_sidebar`).
    face_person_filter: Signal<String>,
    /// App-owned tag filter sets (Phase 3 Slice 3, Task 4): each is
    /// cleared in the same gesture that turns its settings toggle
    /// off (see `commit_tag_toggle`).
    tag_union: Signal<Vec<String>>,
    tag_intersection: Signal<Vec<String>>,
    tag_exclusion: Signal<Vec<String>>,
    /// App-owned Slice 7 token sets (folder/file ×3 + notes):
    /// each is cleared in the same gesture that turns its
    /// settings toggle off (see `commit_query_toggle`).
    folder_union: Signal<Vec<String>>,
    folder_intersection: Signal<Vec<String>>,
    folder_exclusion: Signal<Vec<String>>,
    file_union: Signal<Vec<String>>,
    file_intersection: Signal<Vec<String>>,
    file_exclusion: Signal<Vec<String>>,
    notes_tokens: Signal<Vec<String>>,
    /// App-owned search-variant strings cleared when their
    /// toggle goes off (`magic`/`fuzzy`/`startsWith`).
    magic_string: Signal<String>,
    fuzzy_query: Signal<String>,
    starts_with_query: Signal<String>,
    /// App-owned armed-capture action (fix wave, P3/P4): chips set
    /// it on click; the App root dispatcher's capture branch
    /// consumes the next keydown and clears it.
    shortcut_capture: Signal<Option<&'static str>>,
    load_failed: bool,
    load_error: String,
    state: SharedState,
    snapshot: SharedSnapshot,
    error_dialog: Signal<Option<ErrorDialog>>,
    status_note: Signal<String>,
    /// Leaves Settings for the remembered previous screen (Home when
    /// none); the App owns that memory and the Esc shortcut.
    on_back: EventHandler<()>,
) -> Element {
    let sink = use_context::<Arc<dyn vha_core::EventSink>>();
    let mut settings = settings;
    let mut wizard = wizard;
    let mut error_dialog = error_dialog;
    let mut status_note = status_note;
    let mut hub_object = hub_object;
    let mut face_download = face_download;
    let mut face_person_filter = face_person_filter;
    let mut tag_union = tag_union;
    let mut tag_intersection = tag_intersection;
    let mut tag_exclusion = tag_exclusion;
    let folder_union = folder_union;
    let folder_intersection = folder_intersection;
    let folder_exclusion = folder_exclusion;
    let file_union = file_union;
    let file_intersection = file_intersection;
    let file_exclusion = file_exclusion;
    let notes_tokens = notes_tokens;
    let magic_string = magic_string;
    let fuzzy_query = fuzzy_query;
    let starts_with_query = starts_with_query;

    let settings_now = settings.read().clone();
    let wizard_now = wizard.read().clone();
    let current_language = language(&settings_now);
    let dark = is_dark_mode(&settings_now);

    let mut player_draft = use_signal(|| app_state_str(&settings_now, "preferredVideoPlayer"));
    let mut args_draft = use_signal(|| app_state_str(&settings_now, "videoPlayerArgs"));
    let mut extensions_draft = use_signal(|| app_state_str(&settings_now, "addtionalExtensions"));
    // Metadata search keys: password fields, so the saved key is
    // seeded but never rendered as plain text.
    let mut tmdb_key_draft = use_signal(|| tmdb_api_key(&settings_now));
    let mut tvdb_key_draft = use_signal(|| tvdb_api_key(&settings_now));
    let mut annict_token_draft = use_signal(|| annict_token(&settings_now));
    let metadata_provider_now = metadata_provider(&settings_now);

    // Path resolution (Slice B): special folders persist in
    // settings.json through the usual `commit_edit`; path mappings are
    // session state (path_resolve's process store) mirrored into a
    // local Signal for this editor, never saved.
    let special_folders_now = crate::path_resolve::special_folders(&settings_now);
    let session_mappings = use_signal(crate::path_resolve::session_path_mappings);
    let mut special_name_draft = use_signal(String::new);
    let mut special_path_draft = use_signal(String::new);
    let mut mapping_from_draft = use_signal(String::new);
    let mut mapping_to_draft = use_signal(String::new);
    let mut folder_dialog_open = use_signal(|| false);
    // Read the editor's mapping Signal during render so a commit
    // re-renders this screen (reads in event handlers do not subscribe).
    let mappings_visible = session_mappings.read().clone();

    let hub_now = hub_object.read().clone();
    let screenshot_settings_text = hub_now
        .as_ref()
        .and_then(|hub| hub.get("screenshotSettings"))
        .map(|value| value.to_string())
        .unwrap_or_else(|| "(no hub open)".to_string());
    let dirs = hub_now
        .as_ref()
        .map(input_dir_rows)
        .unwrap_or_default();

    // --- Face settings section state (Phase 3 Slice 2, Task 6) ---
    // Current values read from core state (seeded from the hub
    // object at hub open, updated by every `face_settings_updated`),
    // defaults-filled for display. Model status / download progress
    // / slim index come from the App-owned Signals (Null = unknown).
    let face_now = crate::persons::with_face_defaults(
        &state.0.face_settings().unwrap_or(Value::Null),
    );
    let face_bool = |key: &str| {
        face_now
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    };
    let face_enabled = face_bool("enabled");
    let face_auto_scan = face_now
        .get("autoScanNew")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let face_attributes = face_bool("attributesEnabled");
    let face_pack_raw = face_now
        .get("modelPack")
        .and_then(Value::as_str)
        .unwrap_or("quality");
    // &'static literals (not borrows of `face_now`): the download
    // handler captures the pack in a 'static closure.
    let face_pack: &'static str = match face_pack_raw {
        "light" => "light",
        "lvface" => "lvface",
        _ => "quality",
    };
    let face_provider_raw = face_now
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or("auto");
    let face_provider: &'static str = match face_provider_raw {
        "cuda" => "cuda",
        "directml" => "directml",
        "coreml" => "coreml",
        "cpu" => "cpu",
        _ => "auto",
    };
    let face_threshold = face_now
        .get("clusterThreshold")
        .and_then(Value::as_f64)
        .unwrap_or(0.5);
    let show_persons_sidebar_now = is_show_persons_sidebar(&settings_now);
    // Tag toggles (Phase 3 Slice 3, Task 4): same settings Signal
    // the chip-click autoset callback writes, so auto-enabled
    // filter toggles show here checked with no extra wiring.
    // Defaults exactly as `settings-buttons.ts`.
    let manual_tags_now = get_tag_toggle(&settings_now, "manualTags", true);
    let auto_file_tags_now = get_tag_toggle(&settings_now, "autoFileTags", true);
    let auto_folder_tags_now = get_tag_toggle(&settings_now, "autoFolderTags", false);
    let tag_union_now = get_tag_toggle(&settings_now, "tagUnion", false);
    let tag_intersection_now = get_tag_toggle(&settings_now, "tagIntersection", false);
    let tag_exclusion_now = get_tag_toggle(&settings_now, "tagExclusion", false);
    // Slice 7 query/sort toggles (Task 3): rows built from
    // `QUERY_TOGGLE_SPECS` (Angular defaults in settings-buttons.ts)
    // with the toggle-off clear mapping — the seven token sets
    // clear their set Signal; magic/fuzzy/startsWith clear their
    // string Signal (ruling (a)); everything else clears nothing
    // (regex included: Angular has no toggle-clear branch for it).
    let query_toggle_rows: Vec<(&'static str, &'static str, bool, QueryClear)> =
        QUERY_TOGGLE_SPECS
            .iter()
            .map(|&(key, label, default)| {
                let clear = match key {
                    "folderUnion" => QueryClear::Tokens(folder_union),
                    "folderIntersection" => QueryClear::Tokens(folder_intersection),
                    "folderExclusion" => QueryClear::Tokens(folder_exclusion),
                    "fileUnion" => QueryClear::Tokens(file_union),
                    "fileIntersection" => QueryClear::Tokens(file_intersection),
                    "exclude" => QueryClear::Tokens(file_exclusion),
                    "videoNotes" => QueryClear::Tokens(notes_tokens),
                    "magic" => QueryClear::SearchText(magic_string),
                    "fuzzy" => QueryClear::SearchText(fuzzy_query),
                    "startsWith" => QueryClear::SearchText(starts_with_query),
                    _ => QueryClear::None,
                };
                (
                    key,
                    label,
                    get_tag_toggle(&settings_now, key, default),
                    clear,
                )
            })
            .collect();
    // Folder-screenshot randomization (Phase 3 Slice 8, Task 3):
    // `buttonSettings.randomizeFoldersScreenshots.toggled`,
    // default true (Angular `settings-buttons.ts`); read through
    // the shared toggle getter and committed below via
    // `commit_tag_toggle` (no filter set to clear on toggle-off).
    let randomize_folders_screenshots_now =
        get_tag_toggle(&settings_now, "randomizeFoldersScreenshots", true);
    // Metadata visibility toggles (Phase 3 Slice 9, Task 3):
    // rows built from `META_TOGGLE_SPECS` (Angular defaults in
    // settings-buttons.ts) and committed via `commit_tag_toggle`
    // with no clear target (the rows gate details-pane display
    // only). The inputs read the same settings Signal the App
    // reads each render to pass the `metaShow*`/`showVideoNotes`
    // bools to HomeView (Task 2), so a successful commit here
    // updates the details pane with no extra plumbing.
    let meta_toggle_rows: Vec<(&'static str, &'static str, bool)> = META_TOGGLE_SPECS
        .iter()
        .map(|&(key, label, default)| (key, label, get_tag_toggle(&settings_now, key, default)))
        .collect();
    // Seek/preview toggles (Phase 3 Slice 12): rows built from
    // `SEEK_TOGGLE_SPECS` (Angular defaults in
    // settings-buttons.ts) and committed via `commit_tag_toggle`
    // with no clear target. The App reads the same Signal each
    // render — `openAtTimestamp` gates preferred-player seek
    // args in `open_hub_item`, `hoverScrub` is threaded to
    // HomeView to gate Filmstrip pan rendering — so toggling
    // here takes effect with no extra wiring.
    let seek_toggle_rows: Vec<(&'static str, &'static str, bool)> = SEEK_TOGGLE_SPECS
        .iter()
        .map(|&(key, label, default)| (key, label, get_tag_toggle(&settings_now, key, default)))
        .collect();
    // Photo toggle (Phase 3 Slice 5): current value read from core
    // state (seeded from the hub object at hub open), defaults
    // filled (`{enabled: false}`).
    let photo_now = with_photo_defaults(&state.0.photo_settings().unwrap_or(Value::Null));
    let photo_enabled_now = photo_enabled(&photo_now);

    // Shortcuts editor (Phase 3 Slice 6, Task 3; capture plumbing
    // corrected in the fix wave): `capture_target` is the App-owned
    // `shortcut_capture` prop — chips set it, and the App root
    // dispatcher's capture branch (checked before every gate)
    // consumes the next keydown and clears it. A section-local
    // handler was tried first (Task 3) but never saw Ctrl-modified
    // or non-character keys in the real webview (Task 4 P3/P4).
    // Rows read the effective map (defaults when `shortcuts` is
    // absent; the forced `"0"` included) from the settings Signal.
    let capture_target = shortcut_capture;
    let capture_now = *capture_target.read();
    let shortcut_rows_now = shortcut_rows(&settings_now);

    let face_status_now = face_model_status.read().clone();
    let status_known = face_status_now.is_object();
    let model_ready = face_status_now
        .get("ready")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let models_dir = face_status_now
        .get("modelsDir")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let model_files: Vec<(String, bool)> = face_status_now
        .get("files")
        .and_then(Value::as_array)
        .map(|files| {
            files
                .iter()
                .filter_map(|file| {
                    let name = file.get("name").and_then(Value::as_str)?;
                    Some((
                        name.to_string(),
                        file.get("present").and_then(Value::as_bool).unwrap_or(false),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let genderage_present = face_status_now
        .get("genderagePresent")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let provider_info = face_status_now.get("providerInfo").cloned();
    let provider_requested = provider_info
        .as_ref()
        .and_then(|info| info.get("requested"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let provider_effective = provider_info
        .as_ref()
        .and_then(|info| info.get("effective"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let provider_cuda_present = provider_info
        .as_ref()
        .and_then(|info| info.get("cudaLibsPresent"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let provider_ort_bin_dir = provider_info
        .as_ref()
        .and_then(|info| info.get("ortBinDir"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let failed_provider_attempts: Vec<(String, String)> = provider_info
        .as_ref()
        .and_then(|info| info.get("attempts"))
        .and_then(Value::as_array)
        .map(|attempts| {
            attempts
                .iter()
                .filter(|attempt| attempt.get("ok").and_then(Value::as_bool) == Some(false))
                .map(|attempt| {
                    (
                        attempt
                            .get("provider")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        attempt
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();

    // Slim-index RAW reads: the mismatch flag must come straight
    // from the payload (the payload helpers read a mismatch index
    // as empty), and the stats line from its `stats` object.
    let face_index_now = face_index.read().clone();
    let face_mismatch = face_index_now
        .get("modelMismatch")
        .and_then(Value::as_bool)
        == Some(true);
    let face_stats_now: Option<(u64, u64, u64)> = face_index_now
        .get("stats")
        .filter(|stats| stats.is_object())
        .map(|stats| {
            let field = |key: &str| match stats.get(key) {
                Some(number) => number
                    .as_u64()
                    .unwrap_or_else(|| number.as_f64().map(|f| f as u64).unwrap_or(0)),
                None => 0,
            };
            (
                field("scannedVideos"),
                field("totalFaces"),
                field("totalPersons"),
            )
        });

    let hub_present = hub_now.is_some();
    // Angular gating (settings.component.html face block): visible
    // when the model status is known or a hub is open.
    let face_visible = hub_present || status_known;
    // No hub open: core seeds faceSettings from the open hub, so
    // there is nothing editable — inputs are disabled with a note.
    let face_inputs_disabled = !hub_present;
    let images_verbatim: Value = hub_now
        .as_ref()
        .and_then(|hub| hub.get("images"))
        .cloned()
        .unwrap_or_else(|| json!([]));

    // Previous-value snapshot for the recluster trigger: seeded
    // from the current core values, advanced by `commit_face_edit`
    // on every successful patch.
    let mut face_previous = use_signal(|| (face_threshold, face_attributes));

    // Download terminal auto-clear (~6s, Angular parity): the
    // effect arms a sleeper on each NEW terminal payload; the
    // sleeper clears the App-owned Signal only when the generation
    // and fingerprint still match (never a newer progress). The
    // sleeper may outlive this screen — it only clears a Signal
    // copy guardedly.
    let mut download_generation = use_signal(|| 0u64);
    let mut download_last_terminal =
        use_signal(|| None::<(String, String, u64, u64, String)>);
    {
        let face_download_for_effect = face_download;
        use_effect(move || {
            let payload = face_download_for_effect.read().clone();
            let stage = face_download_stage(&payload).to_string();
            if face_download_is_terminal(&stage) {
                let fingerprint = face_download_fingerprint(&payload);
                if *download_last_terminal.read() == fingerprint {
                    return;
                }
                download_last_terminal.set(fingerprint.clone());
                let mut generation = download_generation.write();
                *generation += 1;
                let armed_generation = *generation;
                drop(generation);
                let generation_signal = download_generation;
                let mut clear_target = face_download_for_effect;
                spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(6)).await;
                    let current = face_download_fingerprint(&clear_target.read());
                    if should_clear_face_download(
                        armed_generation,
                        *generation_signal.read(),
                        &fingerprint,
                        &current,
                    ) {
                        clear_target.set(Value::Null);
                    }
                });
            } else if download_last_terminal.read().is_some() {
                // Non-terminal progress supersedes any armed clear.
                download_last_terminal.set(None);
                let mut generation = download_generation.write();
                *generation += 1;
            }
        });
    }

    let face_download_now = face_download.read().clone();
    let download_stage = face_download_stage(&face_download_now).to_string();
    let download_in_progress = face_download_is_in_progress(&download_stage);
    let download_terminal = face_download_is_terminal(&download_stage);
    let download_received = download_u64(&face_download_now, "received");
    let download_total = download_u64(&face_download_now, "total");
    let download_percent = face_download_percent(download_received, download_total);
    let download_text = face_download_progress_text(download_received, download_total);
    let download_message = face_download_now
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let download_size_label = face_download_size_label(face_pack);
    // --- Transcription settings section state ---
    // Enabled/language live in settings.json (`appState`); the model
    // files are checked on disk each render; download progress arrives
    // through the App-owned `asr_download` Signal (pack "asr" events).
    let transcription_enabled_now = transcription_enabled(&settings_now);
    let transcription_language_now = transcription_language(&settings_now);
    let asr_model_dir_now = vha_core::model_download::asr_model_dir().ok();
    let asr_files_now: Vec<(String, bool)> = asr_model_dir_now
        .as_ref()
        .map(|dir| {
            vha_core::model_download::asr_model_files()
                .iter()
                .map(|(name, _)| {
                    (
                        name.to_string(),
                        vha_core::model_download::model_file_ready(&dir.join(name)),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let asr_ready_now = asr_files_ready(
        &asr_files_now
            .iter()
            .map(|(_, present)| *present)
            .collect::<Vec<_>>(),
    );
    let asr_download_now = asr_download.read().clone();
    let asr_stage = face_download_stage(&asr_download_now).to_string();
    let asr_in_progress = face_download_is_in_progress(&asr_stage);
    let asr_terminal = face_download_is_terminal(&asr_stage);
    let asr_received = download_u64(&asr_download_now, "received");
    let asr_total = download_u64(&asr_download_now, "total");
    let asr_percent = face_download_percent(asr_received, asr_total);
    let asr_text = face_download_progress_text(asr_received, asr_total);
    let asr_message = asr_download_now
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    // --- Semantic search settings section state ---
    // Enabled flag lives in settings.json; the embedding model files are
    // checked on disk each render; download progress arrives through the
    // App-owned `semantic_download` Signal (pack "semantic" events).
    let semantic_enabled_now = semantic_enabled(&settings_now);
    let semantic_model_dir_now = vha_core::model_download::semantic_model_dir().ok();
    let semantic_files_now: Vec<(String, bool)> = semantic_model_dir_now
        .as_ref()
        .map(|dir| {
            vha_core::model_download::semantic_model_files()
                .iter()
                .map(|(name, _)| {
                    (
                        name.to_string(),
                        vha_core::model_download::model_file_ready(&dir.join(name)),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let semantic_ready_now = !semantic_files_now.is_empty()
        && semantic_files_now.iter().all(|(_, present)| *present);
    let semantic_download_now = semantic_download.read().clone();
    let semantic_stage = face_download_stage(&semantic_download_now).to_string();
    let semantic_in_progress = face_download_is_in_progress(&semantic_stage);
    let semantic_terminal = face_download_is_terminal(&semantic_stage);
    let semantic_received = download_u64(&semantic_download_now, "received");
    let semantic_total = download_u64(&semantic_download_now, "total");
    let semantic_percent = face_download_percent(semantic_received, semantic_total);
    let semantic_text = face_download_progress_text(semantic_received, semantic_total);
    let semantic_message = semantic_download_now
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    // Scan now: enabled && ready (Angular) AND not mismatched
    // (Persons-menu parity). Recluster: enabled AND not mismatched.
    let scan_now_disabled = face_inputs_disabled || !face_enabled || !model_ready || face_mismatch;
    let recluster_disabled = face_inputs_disabled || !face_enabled || face_mismatch;

    // Clones captured by the commit handlers below. Handlers are
    // rebuilt every render, so each captures fresh values.
    let snap_lang = snapshot.clone();
    let state_lang = state.clone();
    let snap_dark = snapshot.clone();
    let state_dark = state.clone();
    // One clone pair per handler below: rsx `move` closures consume
    // what they capture, so each handler needs its own.
    let snap_size = snapshot.clone();
    let state_size = state.clone();
    let snap_fixed = snapshot.clone();
    let state_fixed = state.clone();
    let snap_ss_const = snapshot.clone();
    let state_ss_const = state.clone();
    let snap_var_radio = snapshot.clone();
    let state_var_radio = state.clone();
    let snap_ss_var = snapshot.clone();
    let state_ss_var = state.clone();
    let snap_extract = snapshot.clone();
    let state_extract = state.clone();
    let snap_clip_snippets = snapshot.clone();
    let state_clip_snippets = state.clone();
    let snap_clip_len = snapshot.clone();
    let state_clip_len = state.clone();
    let snap_clip_height = snapshot.clone();
    let state_clip_height = state.clone();
    let snap_player = snapshot.clone();
    let state_player = state.clone();
    let snap_args = snapshot.clone();
    let state_args = state.clone();
    let snap_apply = snapshot.clone();
    let state_apply = state.clone();
    let snap_tmdb = snapshot.clone();
    let state_tmdb = state.clone();
    let snap_tvdb = snapshot.clone();
    let state_tvdb = state.clone();
    let snap_annict = snapshot.clone();
    let state_annict = state.clone();
    let snap_provider = snapshot.clone();
    let state_provider = state.clone();
    // Face-section handler clones (hub_object / previous / status /
    // settings / dialog / filter Signals are Copy handles; the
    // Shared wrappers + sink clone per handler like the ones above).
    let snap_face_enabled = snapshot.clone();
    let state_face_enabled = state.clone();
    let sink_face_enabled = sink.clone();
    let snap_face_autoscan = snapshot.clone();
    let state_face_autoscan = state.clone();
    let sink_face_autoscan = sink.clone();
    let snap_face_attrs = snapshot.clone();
    let state_face_attrs = state.clone();
    let sink_face_attrs = sink.clone();
    let snap_face_pack = snapshot.clone();
    let state_face_pack = state.clone();
    let sink_face_pack = sink.clone();
    let snap_face_provider = snapshot.clone();
    let state_face_provider = state.clone();
    let sink_face_provider = sink.clone();
    let snap_face_threshold = snapshot.clone();
    let state_face_threshold = state.clone();
    let sink_face_threshold = sink.clone();
    let snap_sidebar = snapshot.clone();
    let state_sidebar = state.clone();
    // Tag-toggle handler clones (one pair per toggle; rsx `move`
    // closures consume what they capture).
    let snap_tag_manual = snapshot.clone();
    let state_tag_manual = state.clone();
    let snap_tag_auto_file = snapshot.clone();
    let state_tag_auto_file = state.clone();
    let snap_tag_auto_folder = snapshot.clone();
    let state_tag_auto_folder = state.clone();
    let snap_tag_union = snapshot.clone();
    let state_tag_union = state.clone();
    let snap_tag_intersection = snapshot.clone();
    let state_tag_intersection = state.clone();
    let snap_tag_exclusion = snapshot.clone();
    let state_tag_exclusion = state.clone();
    let snap_photo = snapshot.clone();
    let state_photo = state.clone();
    let snap_rand_folders = snapshot.clone();
    let state_rand_folders = state.clone();
    let quit_label = shortcut_action_label("quit");
    let state_download = state.clone();
    let sink_download = sink.clone();
    let state_download_cancel = state.clone();
    let state_asr_download = state.clone();
    let sink_asr_download = sink.clone();
    let state_asr_cancel = state.clone();
    let state_semantic_download = state.clone();
    let sink_semantic_download = sink.clone();
    let state_semantic_cancel = state.clone();
    let state_scan_now = state.clone();
    let sink_scan_now = sink.clone();
    let state_recluster_btn = state.clone();
    let sink_recluster_btn = sink.clone();

    rsx! {
        div { class: "screen",
            div { class: "toolbar-row", style: "margin-bottom: var(--sp-4);",
                button {
                    class: "btn btn-ghost",
                    "aria-label": t("settings.backAria"),
                    onclick: move |_| on_back.call(()),
                    "‹ " {t("settings.back")}
                }
                h2 { style: "margin: 0;", {t("settings.title")} }
            }
            if load_failed {
                div { class: "error-box",
                    p { {t("settings.loadFailed")} }
                    p { "{load_error}" }
                    p { {t("settings.originalNotOverwritten")} }
                }
            }
            // Language (persisted only; translations land in Phase 3)
            h3 { {t("settings.appearance")} }
            div { class: "section",
                label { r#for: "settings-language", {t("settings.language")} " " }
                select {
                    id: "settings-language",
                    disabled: load_failed,
                    onchange: move |e: FormEvent| {
                        let code = e.value();
                        commit_edit(
                            &snap_lang, &state_lang, &mut settings,
                            &mut error_dialog, &mut status_note,
                            |s| set_app_state_str(s, "language", &code),
                        );
                        // Apply the language immediately. The Signal
                        // still holds the old value when the save
                        // failed, so a failed save changes nothing.
                        crate::i18n::init(&language(&settings.read()));
                    },
                    for code in LANGUAGES {
                        option {
                            value: "{code}",
                            selected: current_language == code,
                            "{code}"
                        }
                    }
                }
            }
            // Dark mode toggle (applied immediately via the shell theme)
            label { class: "toggle-row",
                input {
                    r#type: "checkbox",
                    checked: dark,
                    disabled: load_failed,
                    onclick: {
                        let next = !dark;
                        move |_| {
                            commit_edit(
                                &snap_dark, &state_dark, &mut settings,
                                &mut error_dialog, &mut status_note,
                                |s| set_dark_mode(s, next),
                            );
                        }
                    },
                }
                " " {t("settings.darkMode")}
            }
            // Wizard-default screenshot fields (same source the wizard seeds from)
            h3 { {t("settings.wizardDefaults")} }
            div { class: "section",
                {t("settings.screenshotSize")} " "
                select {
                    "aria-label": "screenshot size",
                    disabled: load_failed,
                    onchange: move |e: FormEvent| {
                        if let Ok(n) = e.value().parse::<u64>() {
                            commit_wizard_edit(
                                &snap_size, &state_size, &mut settings, &mut wizard,
                                &mut error_dialog, &mut status_note,
                                |s| set_wizard_screenshot_size(s, n),
                                |w| w.screenshot_size_for_import = snap_height(n, 288),
                            );
                        }
                    },
                    for h in crate::wizard::ALLOWED_HEIGHTS {
                        option {
                            value: "{h}",
                            selected: wizard_now.screenshot_size_for_import == h,
                            "{h}px"
                        }
                    }
                }
            }
            div { class: "section",
                label {
                    input {
                        r#type: "radio",
                        name: "settings-ss-num-selection",
                        checked: wizard_now.is_fixed_number_of_screenshots,
                        disabled: load_failed,
                        onclick: move |_| {
                            commit_wizard_edit(
                                &snap_fixed, &state_fixed, &mut settings, &mut wizard,
                                &mut error_dialog, &mut status_note,
                                |s| set_wizard_fixed(s, true),
                                |w| w.is_fixed_number_of_screenshots = true,
                            );
                        },
                    }
                    " " {t("settings.perVideo")} " "
                }
                input {
                    r#type: "number",
                    "aria-label": "ssConstant",
                    min: "3",
                    max: "30",
                    value: "{wizard_now.ss_constant}",
                    disabled: load_failed || !wizard_now.is_fixed_number_of_screenshots,
                    class: "field field--sm",
                    onchange: move |e: FormEvent| {
                        let n = parse_count(&e.value(), wizard_now.ss_constant);
                        commit_wizard_edit(
                            &snap_ss_const, &state_ss_const, &mut settings, &mut wizard,
                            &mut error_dialog, &mut status_note,
                            |s| set_wizard_ss_constant(s, n),
                            |w| w.ss_constant = clamp_ss_constant(n),
                        );
                    },
                }
                " " {t("settings.shots")}
            }
            div { class: "section",
                label {
                    input {
                        r#type: "radio",
                        name: "settings-ss-num-selection",
                        checked: !wizard_now.is_fixed_number_of_screenshots,
                        disabled: load_failed,
                        onclick: move |_| {
                            commit_wizard_edit(
                                &snap_var_radio, &state_var_radio, &mut settings, &mut wizard,
                                &mut error_dialog, &mut status_note,
                                |s| set_wizard_fixed(s, false),
                                |w| w.is_fixed_number_of_screenshots = false,
                            );
                        },
                    }
                    " " {t("settings.everyNMinutes")} " "
                }
                input {
                    r#type: "number",
                    "aria-label": "ssVariable",
                    min: "1",
                    max: "20",
                    value: "{wizard_now.ss_variable}",
                    disabled: load_failed || wizard_now.is_fixed_number_of_screenshots,
                    class: "field field--sm",
                    onchange: move |e: FormEvent| {
                        let n = parse_count(&e.value(), wizard_now.ss_variable);
                        commit_wizard_edit(
                            &snap_ss_var, &state_ss_var, &mut settings, &mut wizard,
                            &mut error_dialog, &mut status_note,
                            |s| set_wizard_ss_variable(s, n),
                            |w| w.ss_variable = clamp_ss_variable(n),
                        );
                    },
                }
                " " {t("settings.everyMinutes")}
            }
            label { class: "toggle-row",
                input {
                    r#type: "checkbox",
                    "aria-label": "extract clips",
                    checked: wizard_now.extract_clips,
                    disabled: load_failed,
                    onclick: move |_| {
                        let next = !wizard_now.extract_clips;
                        commit_wizard_edit(
                            &snap_extract, &state_extract, &mut settings, &mut wizard,
                            &mut error_dialog, &mut status_note,
                            |s| set_wizard_extract_clips(s, next),
                            |w| w.extract_clips = next,
                        );
                    },
                }
                " " {t("settings.extractClips")}
            }
            div { class: "section",
                input {
                    r#type: "number",
                    "aria-label": "clipSnippets",
                    min: "3",
                    max: "15",
                    value: "{wizard_now.clip_snippets}",
                    disabled: load_failed || !wizard_now.extract_clips,
                    class: "field field--sm",
                    onchange: move |e: FormEvent| {
                        let n = parse_count(&e.value(), wizard_now.clip_snippets);
                        commit_wizard_edit(
                            &snap_clip_snippets, &state_clip_snippets, &mut settings, &mut wizard,
                            &mut error_dialog, &mut status_note,
                            |s| set_wizard_clip_snippets(s, n),
                            |w| w.clip_snippets = clamp_clip_snippets(n),
                        );
                    },
                }
                " " {t("settings.snippetsTimes")} " "
                input {
                    r#type: "number",
                    "aria-label": "clipSnippetLength",
                    min: "1",
                    max: "5",
                    value: "{wizard_now.clip_snippet_length}",
                    disabled: load_failed || !wizard_now.extract_clips,
                    class: "field field--sm",
                    onchange: move |e: FormEvent| {
                        let n = parse_count(&e.value(), wizard_now.clip_snippet_length);
                        commit_wizard_edit(
                            &snap_clip_len, &state_clip_len, &mut settings, &mut wizard,
                            &mut error_dialog, &mut status_note,
                            |s| set_wizard_clip_snippet_length(s, n),
                            |w| w.clip_snippet_length = clamp_clip_snippet_length(n),
                        );
                    },
                }
                " " {t("settings.secondsSize")} " "
                select {
                    "aria-label": "clip height",
                    disabled: load_failed || !wizard_now.extract_clips,
                    onchange: move |e: FormEvent| {
                        if let Ok(n) = e.value().parse::<u64>() {
                            commit_wizard_edit(
                                &snap_clip_height, &state_clip_height, &mut settings, &mut wizard,
                                &mut error_dialog, &mut status_note,
                                |s| set_wizard_clip_height(s, n),
                                |w| w.clip_height = snap_height(n, 144),
                            );
                        }
                    },
                    for h in crate::wizard::ALLOWED_HEIGHTS {
                        option {
                            value: "{h}",
                            selected: wizard_now.clip_height == h,
                            "{h}px"
                        }
                    }
                }
            }
            // Preferred player (appState strings)
            h3 { {t("settings.videoPlayer")} }
            div { class: "section",
                label { {t("settings.preferredPlayer")} " " }
                input {
                    r#type: "text",
                    "aria-label": "preferredVideoPlayer",
                    value: "{player_draft.read()}",
                    disabled: load_failed,
                    class: "field field--md",
                    style: "max-width: 100%;",
                    oninput: move |e: FormEvent| player_draft.set(e.value()),
                    onchange: move |e: FormEvent| {
                        let value = e.value();
                        commit_edit(
                            &snap_player, &state_player, &mut settings,
                            &mut error_dialog, &mut status_note,
                            |s| set_app_state_str(s, "preferredVideoPlayer", &value),
                        );
                    },
                }
            }
            div { class: "section",
                label { {t("settings.playerArgs")} " " }
                input {
                    r#type: "text",
                    "aria-label": "videoPlayerArgs",
                    value: "{args_draft.read()}",
                    disabled: load_failed,
                    class: "field field--md",
                    style: "max-width: 100%;",
                    oninput: move |e: FormEvent| args_draft.set(e.value()),
                    onchange: move |e: FormEvent| {
                        let value = e.value();
                        commit_edit(
                            &snap_args, &state_args, &mut settings,
                            &mut error_dialog, &mut status_note,
                            |s| set_app_state_str(s, "videoPlayerArgs", &value),
                        );
                    },
                }
            }
            // Additional extensions (sic: on-disk key misspelled in Angular)
            h3 { {t("settings.additionalExtensions")} }
            div { class: "section toolbar-row",
                input {
                    r#type: "text",
                    "aria-label": "addtionalExtensions",
                    placeholder: t("settings.extensionsPlaceholder"),
                    value: "{extensions_draft.read()}",
                    disabled: load_failed,
                    class: "field field--md",
                    style: "max-width: 100%;",
                    oninput: move |e: FormEvent| extensions_draft.set(e.value()),
                }
                button {
                    disabled: load_failed,
                    class: "btn",
                    onclick: move |_| {
                        let value = extensions_draft.read().clone();
                        if !validate_additional_extensions(&value) {
                            error_dialog.set(Some(ErrorDialog {
                                title: t("common.error"),
                                content: t("settings.invalidExtensions"),
                                details: t("settings.invalidExtensionsDetails"),
                            }));
                            status_note.set(
                                "additional extensions invalid: [A-Za-z0-9,] expected".to_string(),
                            );
                            return;
                        }
                        // Core handler first (in-memory extension list),
                        // then persist the string into appState.
                        if let Err(error) = vha_core::handlers::update_additional_extensions(
                            &state_apply.0,
                            vec![Value::String(value.clone())],
                        ) {
                            report_save_failure(
                                &mut error_dialog, &mut status_note, "settings", &error,
                            );
                            return;
                        }
                        commit_edit(
                            &snap_apply, &state_apply, &mut settings,
                            &mut error_dialog, &mut status_note,
                            |s| set_app_state_str(s, "addtionalExtensions", &value),
                        );
                    },
                    {t("settings.applyExtensions")}
                }
            }
            // Path resolution (Slice B): special folders are persistent
            // settings.json entries (`[name]` -> folder); path mappings
            // are session-only (never saved) and edited through the
            // process store the playback launch paths read.
            h3 { {t("settings.pathResolution")} }
            div { class: "section",
                h4 { {t("settings.specialFolders")} }
                p { class: "meta",
                    {t("settings.specialFoldersHint")}
                }
                if special_folders_now.is_empty() {
                    p { {t("settings.noSpecialFolders")} }
                }
                for (index, folder) in special_folders_now.iter().cloned().enumerate() {
                    {
                        let snap_change = snapshot.clone();
                        let state_change = state.clone();
                        let folders_change = special_folders_now.clone();
                        let snap_remove = snapshot.clone();
                        let state_remove = state.clone();
                        let folders_remove = special_folders_now.clone();
                        rsx! {
                            div { class: "folder-row",
                                span { "[{folder.name}] → {folder.path}" }
                                button {
                                    class: "btn",
                                    disabled: load_failed,
                                    onclick: move |_| {
                                        if *folder_dialog_open.read() {
                                            return;
                                        }
                                        folder_dialog_open.set(true);
                                        let snap = snap_change.clone();
                                        let state = state_change.clone();
                                        let mut folders = folders_change.clone();
                                        let mut settings = settings;
                                        let mut error = error_dialog;
                                        let mut status = status_note;
                                        spawn(async move {
                                            let picked =
                                                rfd::AsyncFileDialog::new().pick_folder().await;
                                            folder_dialog_open.set(false);
                                            let Some(handle) = picked else { return };
                                            if let Some(entry) = folders.get_mut(index) {
                                                entry.path =
                                                    handle.path().to_string_lossy().to_string();
                                            }
                                            commit_edit(
                                                &snap, &state, &mut settings,
                                                &mut error, &mut status,
                                                |s| crate::path_resolve::set_special_folders(s, &folders),
                                            );
                                        });
                                    },
                                    {t("settings.changeFolder")}
                                }
                                button {
                                    class: "btn",
                                    disabled: load_failed,
                                    onclick: move |_| {
                                        let mut next = folders_remove.clone();
                                        next.remove(index);
                                        let mut settings = settings;
                                        let mut error = error_dialog;
                                        let mut status = status_note;
                                        commit_edit(
                                            &snap_remove, &state_remove, &mut settings,
                                            &mut error, &mut status,
                                            |s| crate::path_resolve::set_special_folders(s, &next),
                                        );
                                    },
                                    {t("common.delete")}
                                }
                            }
                        }
                    }
                }
                div { class: "folder-row",
                    input {
                        r#type: "text",
                        "aria-label": "special folder name",
                        placeholder: t("settings.specialFolderNamePlaceholder"),
                        value: "{special_name_draft.read()}",
                        disabled: load_failed,
                        class: "field field--sm",
                        oninput: move |e: FormEvent| special_name_draft.set(e.value()),
                    }
                    button {
                        class: "btn",
                        disabled: load_failed,
                        onclick: move |_| pick_folder_into(special_path_draft, folder_dialog_open),
                        {t("settings.selectFolder")}
                    }
                    span { "{special_path_draft.read()}" }
                    button {
                        class: "btn",
                        disabled: load_failed
                            || special_name_draft.read().trim().is_empty()
                            || special_path_draft.read().is_empty(),
                        onclick: {
                            let snap_add = snapshot.clone();
                            let state_add = state.clone();
                            let folders_add = special_folders_now.clone();
                            move |_| {
                                let name = special_name_draft.read().trim().to_string();
                                let path = special_path_draft.read().clone();
                                if name.is_empty() || path.is_empty() {
                                    return;
                                }
                                let mut next = folders_add.clone();
                                next.push(crate::path_resolve::SpecialFolder { name, path });
                                let mut settings = settings;
                                let mut error = error_dialog;
                                let mut status = status_note;
                                commit_edit(
                                    &snap_add, &state_add, &mut settings,
                                    &mut error, &mut status,
                                    |s| crate::path_resolve::set_special_folders(s, &next),
                                );
                                special_name_draft.set(String::new());
                                special_path_draft.set(String::new());
                            }
                        },
                        {t("common.add")}
                    }
                }
            }
            div { class: "section",
                h4 { {t("settings.pathMappings")} }
                p { class: "meta",
                    {t("settings.pathMappingsHint")}
                }
                if mappings_visible.is_empty() {
                    p { {t("settings.noMappings")} }
                }
                for (index, mapping) in mappings_visible.iter().cloned().enumerate() {
                    {
                        let mapping_list = mappings_visible.clone();
                        rsx! {
                            div { class: "folder-row",
                                span { "{mapping.from} → {mapping.to}" }
                                button {
                                    class: "btn",
                                    onclick: move |_| {
                                        let mut next = mapping_list.clone();
                                        next.remove(index);
                                        commit_session_mappings(session_mappings, next);
                                    },
                                    {t("common.delete")}
                                }
                            }
                        }
                    }
                }
                div { class: "folder-row",
                    button {
                        class: "btn",
                        onclick: move |_| pick_folder_into(mapping_from_draft, folder_dialog_open),
                        {t("settings.selectFromFolder")}
                    }
                    span { "{mapping_from_draft.read()}" }
                    button {
                        class: "btn",
                        onclick: move |_| pick_folder_into(mapping_to_draft, folder_dialog_open),
                        {t("settings.selectToFolder")}
                    }
                    span { "{mapping_to_draft.read()}" }
                    button {
                        class: "btn",
                        disabled: mapping_from_draft.read().is_empty()
                            || mapping_to_draft.read().is_empty(),
                        onclick: move |_| {
                            let from = mapping_from_draft.read().clone();
                            let to = mapping_to_draft.read().clone();
                            if from.is_empty() || to.is_empty() {
                                return;
                            }
                            let mut next = session_mappings.read().clone();
                            next.push(crate::path_resolve::PathMapping { from, to });
                            commit_session_mappings(session_mappings, next);
                            mapping_from_draft.set(String::new());
                            mapping_to_draft.set(String::new());
                        },
                        {t("common.add")}
                    }
                }
            }
            // Read-only hub display + watch toggles (Tier B)
            h3 { {t("settings.currentHub")} }
            p { "screenshotSettings: {screenshot_settings_text}" }
            if dirs.is_empty() {
                p { "inputDirs: " {t("settings.noHubOpen")} }
            } else {
                for (index, path, watch) in dirs {
                    {
                        let idx = index;
                        let dir_path = path.clone();
                        let watch_now = watch;
                        let st_watch = state.clone();
                        let sink_watch = sink.clone();
                        let snap_watch = snapshot.clone();
                        rsx! {
                            div { class: "section",
                                span { "{index}: {path} " }
                                span { if watch_now { {t("common.watching")} } else { {t("settings.notWatching")} } }
                                button {
                                    class: "btn",
                                    onclick: move |_| {
                                        let core_result = if watch_now {
                                            vha_core::handlers::stop_watching_folder(
                                                &st_watch.0,
                                                vec![Value::from(idx)],
                                            )
                                        } else {
                                            vha_core::handlers::start_watching_folder(
                                                &st_watch.0,
                                                &sink_watch,
                                                vec![
                                                    Value::from(idx),
                                                    Value::String(dir_path.clone()),
                                                    Value::Bool(true),
                                                ],
                                            )
                                        };
                                        if let Err(error) = core_result {
                                            status_note.set(format!(
                                                "watch toggle failed: {error}"
                                            ));
                                            return;
                                        }
                                        // Tier B: merge into the hub object and save immediately.
                                        let mut hub = hub_object.read().clone();
                                        if let Some(hub_value) = hub.as_mut() {
                                            if set_input_dir_watch(hub_value, idx, !watch_now) {
                                                let saved = hub_value.clone();
                                                hub_object.set(Some(saved.clone()));
                                                if let Err(error) = save_hub_object(&snap_watch.0, &saved) {
                                                    report_save_failure(
                                                        &mut error_dialog, &mut status_note, "hub", &error,
                                                    );
                                                } else {
                                                    status_note.set(format!(
                                                        "watch {} for source {idx}",
                                                        if watch_now { "stopped" } else { "started" }
                                                    ));
                                                }
                                            }
                                        }
                                    },
                                    if watch_now { {t("settings.stopWatching")} } else { {t("settings.startWatching")} }
                                }
                            }
                        }
                    }
                }
            }
            // Face recognition (Phase 3 Slice 2): whole-object patch
            // flow (core first, then hub save — see `commit_face_edit`),
            // gated like Angular (visible when the model status is
            // known or a hub is open) plus the Persons-screen mismatch
            // gate on Scan/Recluster. No hub open => disabled + note.
            // `settings_load_failed` disables ONLY the
            // showPersonsSidebar checkbox here (it writes
            // settings.json; the face section writes the hub file).
            h3 { {t("settings.faceRecognition")} }
            if face_visible {
                div { class: "section",
                    if !hub_present {
                        p { {t("settings.faceNoHub")} }
                    }
                    label { class: "toggle-row",
                        input {
                            r#type: "checkbox",
                            "aria-label": "face enabled",
                            checked: face_enabled,
                            disabled: face_inputs_disabled,
                            onclick: {
                                let next = !face_enabled;
                                move |_| {
                                    commit_face_edit(
                                        &state_face_enabled, &snap_face_enabled, &sink_face_enabled,
                                        &mut hub_object, &mut status_note, &mut face_previous,
                                        "enabled", Value::Bool(next), face_mismatch,
                                    );
                                }
                            },
                        }
                        " " {t("settings.faceEnable")}
                    }
                    label { class: "toggle-row",
                        input {
                            r#type: "checkbox",
                            "aria-label": "face autoScanNew",
                            checked: face_auto_scan,
                            disabled: face_inputs_disabled,
                            onclick: {
                                let next = !face_auto_scan;
                                move |_| {
                                    commit_face_edit(
                                        &state_face_autoscan, &snap_face_autoscan, &sink_face_autoscan,
                                        &mut hub_object, &mut status_note, &mut face_previous,
                                        "autoScanNew", Value::Bool(next), face_mismatch,
                                    );
                                }
                            },
                        }
                        " " {t("settings.faceAutoScan")}
                    }
                    div { class: "section",
                        label { {t("settings.faceModelPack")} " " }
                        select {
                            "aria-label": "face model pack",
                            disabled: face_inputs_disabled,
                            onchange: move |e: FormEvent| {
                                commit_face_edit(
                                    &state_face_pack, &snap_face_pack, &sink_face_pack,
                                    &mut hub_object, &mut status_note, &mut face_previous,
                                    "modelPack", Value::String(e.value()), face_mismatch,
                                );
                            },
                            for pack in ["quality", "light", "lvface"] {
                                option {
                                    value: "{pack}",
                                    selected: face_pack == pack,
                                    "{pack}"
                                }
                            }
                        }
                    }
                    div { class: "section",
                        label { {t("settings.faceProvider")} " " }
                        select {
                            "aria-label": "face provider",
                            disabled: face_inputs_disabled,
                            onchange: move |e: FormEvent| {
                                commit_face_edit(
                                    &state_face_provider, &snap_face_provider, &sink_face_provider,
                                    &mut hub_object, &mut status_note, &mut face_previous,
                                    "provider", Value::String(e.value()), face_mismatch,
                                );
                            },
                            for provider in ["auto", "cuda", "directml", "coreml", "cpu"] {
                                option {
                                    value: "{provider}",
                                    selected: face_provider == provider,
                                    "{provider}"
                                }
                            }
                        }
                    }
                    label { class: "toggle-row",
                        input {
                            r#type: "checkbox",
                            "aria-label": "face attributesEnabled",
                            checked: face_attributes,
                            disabled: face_inputs_disabled,
                            onclick: {
                                let next = !face_attributes;
                                move |_| {
                                    commit_face_edit(
                                        &state_face_attrs, &snap_face_attrs, &sink_face_attrs,
                                        &mut hub_object, &mut status_note, &mut face_previous,
                                        "attributesEnabled", Value::Bool(next), face_mismatch,
                                    );
                                }
                            },
                        }
                        " " {t("settings.faceAttributes")}
                    }
                    div { class: "section",
                        label { {t("settings.faceThreshold")} " " }
                        input {
                            r#type: "number",
                            "aria-label": "face clusterThreshold",
                            min: "0.1",
                            max: "0.9",
                            step: "0.05",
                            value: "{face_threshold}",
                            disabled: face_inputs_disabled,
                            class: "field field--sm",
                            onchange: move |e: FormEvent| {
                                if let Some(value) = parse_cluster_threshold(&e.value()) {
                                    commit_face_edit(
                                        &state_face_threshold, &snap_face_threshold, &sink_face_threshold,
                                        &mut hub_object, &mut status_note, &mut face_previous,
                                        "clusterThreshold", json!(value), face_mismatch,
                                    );
                                }
                            },
                        }
                    }
                    label { class: "toggle-row",
                        input {
                            r#type: "checkbox",
                            "aria-label": "showPersonsSidebar",
                            checked: show_persons_sidebar_now,
                            disabled: load_failed,
                            onclick: {
                                let next = !show_persons_sidebar_now;
                                move |_| {
                                    commit_show_persons_sidebar(
                                        &snap_sidebar, &state_sidebar, &mut settings,
                                        &mut error_dialog, &mut status_note,
                                        &mut face_person_filter, next,
                                    );
                                }
                            },
                        }
                        " " {t("settings.showPersonsSidebar")}
                    }
                    if status_known {
                        div { class: "section",
                            div {
                                if model_ready {
                                    {t("settings.modelFilesFound")}
                                } else {
                                    {t("settings.modelFilesMissing")}
                                }
                            }
                            div { style: "word-break: break-all;", "{models_dir}" }
                            for (file_name, present) in model_files {
                                {
                                    let mark = if present { "✓" } else { "✗" };
                                    rsx! {
                                        div { "{mark} {file_name}" }
                                    }
                                }
                            }
                            if provider_info.is_some() {
                                div {
                                    if provider_effective.is_empty() {
                                        div { {t_args("settings.providerNotRun", &[("provider", &provider_requested)])} }
                                    } else {
                                        div { {t_args("settings.providerInUse", &[("effective", &provider_effective), ("requested", &provider_requested)])} }
                                    }
                                    for (attempt_provider, attempt_error) in failed_provider_attempts {
                                        {
                                            rsx! {
                                                div { "✗ {attempt_provider}: {attempt_error}" }
                                            }
                                        }
                                    }
                                    if provider_cuda_present {
                                        div { {t("settings.cudaLibsPresent")} }
                                    } else {
                                        div { {t("settings.cudaLibsMissing")} }
                                        if !provider_ort_bin_dir.is_empty() {
                                            div { style: "word-break: break-all;", "{provider_ort_bin_dir}" }
                                        }
                                    }
                                }
                            }
                            if !model_ready {
                                div { class: "section",
                                    if download_in_progress {
                                        div { class: "toolbar-row",
                                            if download_stage == "extracting" {
                                                progress {}
                                                span { " " {t("settings.extracting")} }
                                            } else if download_total > 0 {
                                                progress { value: "{download_percent}", max: "100" }
                                                span { " {download_text}" }
                                            } else {
                                                progress {}
                                                span { " {download_text}" }
                                            }
                                            button {
                                                class: "btn",
                                                onclick: move |_| {
                                                    let _ = vha_core::handlers::face_download_cancel(
                                                        &state_download_cancel.0,
                                                    );
                                                },
                                                {t("common.cancel")}
                                            }
                                        }
                                    } else if download_terminal {
                                        if download_stage == "done" {
                                            p { {t("common.downloadDone")} }
                                        } else if download_stage == "cancelled" {
                                            p { {t("common.downloadCancelled")} }
                                        } else {
                                            p { "✗ {download_message}" }
                                        }
                                    } else {
                                        button {
                                            disabled: face_inputs_disabled,
                                            class: "btn",
                                            onclick: move |_| {
                                                let pack = face_pack.to_string();
                                                // Optimistic in-progress
                                                // state (Angular
                                                // requestModelDownload);
                                                // core progress replaces it.
                                                face_download.set(json!({
                                                    "pack": pack,
                                                    "stage": "downloading",
                                                    "received": 0,
                                                    "total": 0,
                                                    "message": ""
                                                }));
                                                if let Err(error) = vha_core::handlers::face_download_models(
                                                    &state_download.0,
                                                    &sink_download,
                                                    vec![Value::String(pack)],
                                                ) {
                                                    face_download.set(Value::Null);
                                                    status_note.set(format!(
                                                        "face download failed: {error}"
                                                    ));
                                                }
                                            },
                                            {t_args("settings.downloadModel", &[("size", &download_size_label)])}
                                        }
                                    }
                                    p { {t("settings.downloadHint")} }
                                }
                            }
                        }
                    }
                    if face_mismatch {
                        div { class: "text-danger",
                            {t("settings.faceMismatch")}
                        }
                    }
                    if let Some((scanned_videos, total_faces, total_persons)) = face_stats_now {
                        div { class: "meta",
                            {t_args("settings.faceStats", &[("videos", &scanned_videos.to_string()), ("faces", &total_faces.to_string()), ("persons", &total_persons.to_string())])}
                        }
                    }
                    if face_attributes && status_known {
                        div { class: "meta",
                            if genderage_present {
                                {t("settings.genderagePresent")}
                            } else {
                                {t("settings.genderageMissing")}
                            }
                        }
                    }
                    div { class: "toolbar-row",
                        button {
                            disabled: scan_now_disabled,
                            class: "btn",
                            onclick: {
                                let images = images_verbatim.clone();
                                move |_| {
                                    let _ = vha_core::handlers::face_scan_request(
                                        &state_scan_now.0,
                                        &sink_scan_now,
                                        vec![images.clone()],
                                    );
                                }
                            },
                            {t("settings.scanFacesNow")}
                        }
                        button {
                            disabled: recluster_disabled,
                            class: "btn",
                            onclick: {
                                let images = images_verbatim.clone();
                                move |_| {
                                    let _ = vha_core::handlers::face_recluster(
                                        &state_recluster_btn.0,
                                        &sink_recluster_btn,
                                        vec![images.clone()],
                                    );
                                }
                            },
                            {t("settings.recluster")}
                        }
                    }
                }
            }
            // Transcription (Task 5): `appState` settings in
            // settings.json plus the speech model's on-disk status and
            // download. The download shares the model-download slot and
            // reports through the same progress channel under pack
            // "asr". The language choice is passed to the core worker
            // when a transcription run starts.
            h3 { {t("settings.transcription")} }
            div { class: "section",
                label { class: "toggle-row",
                    input {
                        r#type: "checkbox",
                        "aria-label": "transcription enabled",
                        checked: transcription_enabled_now,
                        disabled: load_failed,
                        onclick: {
                            let next = !transcription_enabled_now;
                            let snap = snapshot.clone();
                            let state = state.clone();
                            move |_| {
                                commit_edit(
                                    &snap, &state, &mut settings,
                                    &mut error_dialog, &mut status_note,
                                    |s| set_transcription_enabled(s, next),
                                );
                            }
                        },
                    }
                    " " {t("settings.transcriptionEnable")}
                }
                div { class: "section",
                    label { {t("settings.transcriptionLanguage")} " " }
                    select {
                        "aria-label": "transcription language",
                        disabled: load_failed,
                        onchange: {
                            let snap = snapshot.clone();
                            let state = state.clone();
                            move |e: FormEvent| {
                                let language = e.value();
                                commit_edit(
                                    &snap, &state, &mut settings,
                                    &mut error_dialog, &mut status_note,
                                    |s| set_transcription_language(s, &language),
                                );
                            }
                        },
                        for (code, label) in TRANSCRIPTION_LANGUAGES {
                            option {
                                value: "{code}",
                                selected: transcription_language_now == code,
                                {t(label)} " ({code})"
                            }
                        }
                    }
                }
                p { class: "meta",
                    {t("settings.transcriptionLanguageHint")}
                }
                div { class: "section",
                    if let Some(dir) = asr_model_dir_now.clone() {
                        div { {t("settings.modelDir")} " " }
                        div { style: "word-break: break-all;", "{dir.display()}" }
                    } else {
                        div { {t("settings.modelDirUnknown")} }
                    }
                    for (file_name, present) in asr_files_now.clone() {
                        {
                            let mark = if present { "✓" } else { "✗" };
                            rsx! {
                                div { "{mark} {file_name}" }
                            }
                        }
                    }
                    if asr_ready_now {
                        p { {t("settings.modelFilesReady")} }
                    }
                    if asr_in_progress {
                        div { class: "toolbar-row",
                            if asr_total > 0 {
                                progress { value: "{asr_percent}", max: "100" }
                                span { " {asr_text}" }
                            } else {
                                progress {}
                                span { " {asr_text}" }
                            }
                            button {
                                class: "btn",
                                onclick: move |_| {
                                    state_asr_cancel.0.cancel_model_download();
                                },
                                {t("common.cancel")}
                            }
                        }
                    } else if asr_terminal {
                        if asr_stage == "done" {
                            p { {t("common.downloadDone")} }
                        } else if asr_stage == "cancelled" {
                            p { {t("common.downloadCancelled")} }
                        } else if !asr_message.is_empty() {
                            p { class: "text-danger", "✗ {asr_message}" }
                        }
                    }
                    if !asr_ready_now && !asr_in_progress {
                        button {
                            class: "btn",
                            disabled: load_failed,
                            onclick: move |_| {
                                let state = state_asr_download.clone();
                                let sink = sink_asr_download.clone();
                                if state.0.model_download_in_progress() {
                                    status_note.set(
                                        t("settings.otherDownloadInProgress"),
                                    );
                                    return;
                                }
                                status_note.set(
                                    t("settings.downloadingAsr"),
                                );
                                std::thread::spawn(move || {
                                    if let Err(error) =
                                        vha_core::model_download::download_asr_model(&state.0, &sink)
                                    {
                                        eprintln!("asr model download failed: {error}");
                                    }
                                });
                            },
                            {t("settings.downloadAsr")}
                        }
                    }
                }
            }
            // Semantic search: enable flag in settings.json, the
            // embedding model's on-disk status and download (same
            // model-download slot and progress channel as the other
            // packs, under pack "semantic"). The execution provider is
            // shared with the face settings section.
            h3 { {t("settings.semanticSearch")} }
            div { class: "section",
                label { class: "toggle-row",
                    input {
                        r#type: "checkbox",
                        "aria-label": "semantic search enabled",
                        checked: semantic_enabled_now,
                        disabled: load_failed,
                        onclick: {
                            let next = !semantic_enabled_now;
                            let snap = snapshot.clone();
                            let state = state.clone();
                            move |_| {
                                commit_edit(
                                    &snap, &state, &mut settings,
                                    &mut error_dialog, &mut status_note,
                                    |s| set_semantic_enabled(s, next),
                                );
                            }
                        },
                    }
                    " " {t("settings.semanticEnable")}
                }
                p { class: "meta",
                    {t("settings.semanticHint")}
                }
                div { class: "section",
                    if let Some(dir) = semantic_model_dir_now.clone() {
                        div { {t("settings.modelDir")} " " }
                        div { style: "word-break: break-all;", "{dir.display()}" }
                    } else {
                        div { {t("settings.modelDirUnknown")} }
                    }
                    for (file_name, present) in semantic_files_now.clone() {
                        {
                            let mark = if present { "✓" } else { "✗" };
                            rsx! {
                                div { "{mark} {file_name}" }
                            }
                        }
                    }
                    if semantic_ready_now {
                        p { {t("settings.modelFilesReady")} }
                    }
                    if semantic_in_progress {
                        div { class: "toolbar-row",
                            if semantic_total > 0 {
                                progress { value: "{semantic_percent}", max: "100" }
                                span { " {semantic_text}" }
                            } else {
                                progress {}
                                span { " {semantic_text}" }
                            }
                            button {
                                class: "btn",
                                onclick: move |_| {
                                    state_semantic_cancel.0.cancel_model_download();
                                },
                                {t("common.cancel")}
                            }
                        }
                    } else if semantic_terminal {
                        if semantic_stage == "done" {
                            p { {t("common.downloadDone")} }
                        } else if semantic_stage == "cancelled" {
                            p { {t("common.downloadCancelled")} }
                        } else if !semantic_message.is_empty() {
                            p { class: "text-danger", "✗ {semantic_message}" }
                        }
                    }
                    if !semantic_ready_now && !semantic_in_progress {
                        button {
                            class: "btn",
                            disabled: load_failed,
                            onclick: move |_| {
                                let state = state_semantic_download.clone();
                                let sink = sink_semantic_download.clone();
                                if state.0.model_download_in_progress() {
                                    status_note.set(
                                        t("settings.otherDownloadInProgress"),
                                    );
                                    return;
                                }
                                status_note.set(
                                    t("settings.downloadingSemantic"),
                                );
                                std::thread::spawn(move || {
                                    if let Err(error) =
                                        vha_core::model_download::download_semantic_model(&state.0, &sink)
                                    {
                                        eprintln!("semantic model download failed: {error}");
                                    }
                                });
                            },
                            {t("settings.downloadSemantic")}
                        }
                    }
                }
            }
            // Photos (Phase 3 Slice 5): whole-object patch flow
            // (core first, then hub save — see `commit_photo_edit`),
            // disabled without an open hub. Like the face section
            // it writes the hub file, not settings.json, so a
            // failed startup load does not gate it. Toggling does
            // not rescan — it applies from the next import.
            h3 { {t("settings.photos")} }
            div { class: "section",
                if !hub_present {
                    p { "No hub open: photo settings cannot be changed until a hub is opened (they are stored per hub)." }
                }
                label { class: "toggle-row",
                    input {
                        r#type: "checkbox",
                        "aria-label": "photo enabled",
                        checked: photo_enabled_now,
                        disabled: !hub_present,
                        onclick: {
                            let next = !photo_enabled_now;
                            move |_| {
                                commit_photo_edit(
                                    &state_photo, &snap_photo,
                                    &mut hub_object, &mut status_note, next,
                                );
                            }
                        },
                    }
                    " " {t("settings.photosEnable")}
                }
                p { "Note: applies from the next import; enabling this does not rescan the current hub." }
            }
            // Tag toggles (Phase 3 Slice 3, Task 4): settings.json
            // `buttonSettings.<key>.toggled` via `commit_tag_toggle`
            // (merge-preserving save-on-change; disabled while the
            // startup load failed, like every other settings.json
            // control here). `manualTags` gates manual chips, the
            // add-tag editor, and the filter source set;
            // `autoFileTags`/`autoFolderTags` gate the auto chips
            // and filter sources. The three filter toggles also
            // govern the typed-input rows on Home and clear their
            // App set Signal when turned off.
            h3 { {t("settings.tags")} }
            div { class: "section",
                label { class: "toggle-row",
                    input {
                        r#type: "checkbox",
                        "aria-label": "manualTags",
                        checked: manual_tags_now,
                        disabled: load_failed,
                        onclick: {
                            let next = !manual_tags_now;
                            move |_| {
                                commit_tag_toggle(
                                    &snap_tag_manual, &state_tag_manual, &mut settings,
                                    &mut error_dialog, &mut status_note,
                                    "manualTags", next, None,
                                );
                            }
                        },
                    }
                    " " {t("settings.tagsManual")}
                }
                label { class: "toggle-row",
                    input {
                        r#type: "checkbox",
                        "aria-label": "autoFileTags",
                        checked: auto_file_tags_now,
                        disabled: load_failed,
                        onclick: {
                            let next = !auto_file_tags_now;
                            move |_| {
                                commit_tag_toggle(
                                    &snap_tag_auto_file, &state_tag_auto_file, &mut settings,
                                    &mut error_dialog, &mut status_note,
                                    "autoFileTags", next, None,
                                );
                            }
                        },
                    }
                    " " {t("settings.tagsAutoFile")}
                }
                label { class: "toggle-row",
                    input {
                        r#type: "checkbox",
                        "aria-label": "autoFolderTags",
                        checked: auto_folder_tags_now,
                        disabled: load_failed,
                        onclick: {
                            let next = !auto_folder_tags_now;
                            move |_| {
                                commit_tag_toggle(
                                    &snap_tag_auto_folder, &state_tag_auto_folder, &mut settings,
                                    &mut error_dialog, &mut status_note,
                                    "autoFolderTags", next, None,
                                );
                            }
                        },
                    }
                    " " {t("settings.tagsAutoFolder")}
                }
                label { class: "toggle-row",
                    input {
                        r#type: "checkbox",
                        "aria-label": "tagUnion",
                        checked: tag_union_now,
                        disabled: load_failed,
                        onclick: {
                            let next = !tag_union_now;
                            move |_| {
                                commit_tag_toggle(
                                    &snap_tag_union, &state_tag_union, &mut settings,
                                    &mut error_dialog, &mut status_note,
                                    "tagUnion", next, Some(&mut tag_union),
                                );
                            }
                        },
                    }
                    " " {t("settings.tagsUnion")}
                }
                label { class: "toggle-row",
                    input {
                        r#type: "checkbox",
                        "aria-label": "tagIntersection",
                        checked: tag_intersection_now,
                        disabled: load_failed,
                        onclick: {
                            let next = !tag_intersection_now;
                            move |_| {
                                commit_tag_toggle(
                                    &snap_tag_intersection, &state_tag_intersection, &mut settings,
                                    &mut error_dialog, &mut status_note,
                                    "tagIntersection", next, Some(&mut tag_intersection),
                                );
                            }
                        },
                    }
                    " " {t("settings.tagsIntersection")}
                }
                label { class: "toggle-row",
                    input {
                        r#type: "checkbox",
                        "aria-label": "tagExclusion",
                        checked: tag_exclusion_now,
                        disabled: load_failed,
                        onclick: {
                            let next = !tag_exclusion_now;
                            move |_| {
                                commit_tag_toggle(
                                    &snap_tag_exclusion, &state_tag_exclusion, &mut settings,
                                    &mut error_dialog, &mut status_note,
                                    "tagExclusion", next, Some(&mut tag_exclusion),
                                );
                            }
                        },
                    }
                    " " {t("settings.tagsExclusion")}
                }
            }
            // Query/sort toggles (Phase 3 Slice 7, Task 3): one
            // row per `QUERY_TOGGLE_SPECS` entry, committed via
            // `commit_query_toggle` (toggle-off clears the mapped
            // token set / search string on success only). Disabled
            // while the startup load failed, like the tag toggles.
            h3 { {t("settings.filtersAndSort")} }
            div { class: "section",
                for (key, label, checked_now, clear) in query_toggle_rows {
                    {
                        let snap_q = snapshot.clone();
                        let state_q = state.clone();
                        let mut settings_q = settings;
                        let mut error_q = error_dialog;
                        let mut status_q = status_note;
                        let next = !checked_now;
                        rsx! {
                            label { class: "toggle-row",
                                input {
                                    r#type: "checkbox",
                                    "aria-label": "{key}",
                                    checked: checked_now,
                                    disabled: load_failed,
                                    onclick: move |_| {
                                        commit_query_toggle(
                                            &snap_q, &state_q, &mut settings_q,
                                            &mut error_q, &mut status_q,
                                            key, next, clear,
                                        );
                                    },
                                }
                                " " {t(label)}
                            }
                        }
                    }
                }
            }
            // Folder-screenshot randomization (Phase 3 Slice 8,
            // Task 3): `randomizeFoldersScreenshots` (default
            // true), committed via `commit_tag_toggle` — the
            // generic `buttonSettings.<key>.toggled` save path,
            // with no App-owned set to clear on toggle-off.
            // Label is Angular's Japanese `randFolderScreen`.
            label { class: "toggle-row",
                input {
                    r#type: "checkbox",
                    "aria-label": "randomizeFoldersScreenshots",
                    checked: randomize_folders_screenshots_now,
                    disabled: load_failed,
                    onclick: {
                        let next = !randomize_folders_screenshots_now;
                        move |_| {
                            commit_tag_toggle(
                                &snap_rand_folders, &state_rand_folders, &mut settings,
                                &mut error_dialog, &mut status_note,
                                "randomizeFoldersScreenshots", next, None,
                            );
                        }
                    },
                }
                " " {t("settings.randomizeFolderScreenshots")}
            }
            // Metadata visibility toggles (Phase 3 Slice 9,
            // Task 3): one row per `META_TOGGLE_SPECS` entry,
            // committed via `commit_tag_toggle` (the generic
            // `buttonSettings.<key>.toggled` save-on-change path;
            // success-gated Signal mirror, no set to clear on
            // toggle-off). Disabled while the startup load
            // failed, like every other settings.json control.
            // The App reads the same Signal each render and gates
            // the details-pane rows (Task 2), so toggling here
            // takes effect in HomeView with no extra wiring.
            h3 { {t("settings.metadataVisibility")} }
            div { class: "section",
                for (key, label, checked_now) in meta_toggle_rows {
                    {
                        let snap_meta = snapshot.clone();
                        let state_meta = state.clone();
                        let mut settings_meta = settings;
                        let mut error_meta = error_dialog;
                        let mut status_meta = status_note;
                        let next = !checked_now;
                        rsx! {
                            label { class: "toggle-row",
                                input {
                                    r#type: "checkbox",
                                    "aria-label": "{key}",
                                    checked: checked_now,
                                    disabled: load_failed,
                                    onclick: move |_| {
                                        commit_tag_toggle(
                                            &snap_meta, &state_meta, &mut settings_meta,
                                            &mut error_meta, &mut status_meta,
                                            key, next, None,
                                        );
                                    },
                                }
                                " " {t(label)}
                            }
                        }
                    }
                }
            }
            // Metadata search keys: password inputs (the key is
            // masked, never shown as plain text) committed on change
            // through the appState helpers. Each field keeps a local
            // draft like the other text fields, so typing is not
            // fought by rerenders.
            h3 { {t("settings.metadataSearch")} }
            div { class: "section",
                label { r#for: "metadata-provider", {t("settings.metadataProvider")} " " }
                select {
                    id: "metadata-provider",
                    class: "field",
                    disabled: load_failed,
                    onchange: move |e: FormEvent| {
                        let provider = e.value();
                        commit_edit(
                            &snap_provider, &state_provider, &mut settings,
                            &mut error_dialog, &mut status_note,
                            |s| set_metadata_provider(s, &provider),
                        );
                    },
                    option {
                        value: "auto",
                        selected: metadata_provider_now == "auto",
                        {t("settings.metadataProvider.auto")}
                    }
                    option {
                        value: "tmdb",
                        selected: metadata_provider_now == "tmdb",
                        {t("home.lookup.provider.tmdb")}
                    }
                    option {
                        value: "tvdb",
                        selected: metadata_provider_now == "tvdb",
                        {t("home.lookup.provider.tvdb")}
                    }
                    option {
                        value: "annict",
                        selected: metadata_provider_now == "annict",
                        {t("home.lookup.provider.annict")}
                    }
                }
                p { class: "meta", {t("settings.metadataProviderHint")} }
            }
            div { class: "section",
                label { r#for: "tmdb-api-key", {t("settings.tmdbApiKey")} " " }
                input {
                    id: "tmdb-api-key",
                    r#type: "password",
                    value: "{tmdb_key_draft.read()}",
                    disabled: load_failed,
                    class: "field field--md",
                    style: "max-width: 100%;",
                    oninput: move |e: FormEvent| tmdb_key_draft.set(e.value()),
                    onchange: move |e: FormEvent| {
                        let value = e.value();
                        commit_edit(
                            &snap_tmdb, &state_tmdb, &mut settings,
                            &mut error_dialog, &mut status_note,
                            |s| set_tmdb_api_key(s, &value),
                        );
                    },
                }
                p { class: "meta", "TMDb: https://www.themoviedb.org/settings/api" }
            }
            div { class: "section",
                label { r#for: "tvdb-api-key", {t("settings.tvdbApiKey")} " " }
                input {
                    id: "tvdb-api-key",
                    r#type: "password",
                    value: "{tvdb_key_draft.read()}",
                    disabled: load_failed,
                    class: "field field--md",
                    style: "max-width: 100%;",
                    oninput: move |e: FormEvent| tvdb_key_draft.set(e.value()),
                    onchange: move |e: FormEvent| {
                        let value = e.value();
                        commit_edit(
                            &snap_tvdb, &state_tvdb, &mut settings,
                            &mut error_dialog, &mut status_note,
                            |s| set_tvdb_api_key(s, &value),
                        );
                    },
                }
                p { class: "meta", "TVDB: https://thetvdb.com/api-information" }
            }
            div { class: "section",
                label { r#for: "annict-token", {t("settings.annictToken")} " " }
                input {
                    id: "annict-token",
                    r#type: "password",
                    value: "{annict_token_draft.read()}",
                    disabled: load_failed,
                    class: "field field--md",
                    style: "max-width: 100%;",
                    oninput: move |e: FormEvent| annict_token_draft.set(e.value()),
                    onchange: move |e: FormEvent| {
                        let value = e.value();
                        commit_edit(
                            &snap_annict, &state_annict, &mut settings,
                            &mut error_dialog, &mut status_note,
                            |s| set_annict_token(s, &value),
                        );
                    },
                }
                p { class: "meta", "Annict: https://annict.com/settings/apps" }
            }
            // Seek/preview toggles (Phase 3 Slice 12): one row per
            // `SEEK_TOGGLE_SPECS` entry — `openAtTimestamp`
            // (default false; the App gates preferred-player
            // seek args by it) and `hoverScrub` (default true;
            // gates Filmstrip-row pan rendering in HomeView) —
            // committed via `commit_tag_toggle` (the generic
            // `buttonSettings.<key>.toggled` save-on-change path;
            // success-gated Signal mirror, no set to clear
            // on toggle-off). Disabled while the startup load
            // failed, like every other settings.json control.
            h3 { {t("settings.previewAndPlayback")} }
            div { class: "section",
                for (key, label, checked_now) in seek_toggle_rows {
                    {
                        let snap_seek = snapshot.clone();
                        let state_seek = state.clone();
                        let mut settings_seek = settings;
                        let mut error_seek = error_dialog;
                        let mut status_seek = status_note;
                        let next = !checked_now;
                        rsx! {
                            label { class: "toggle-row",
                                input {
                                    r#type: "checkbox",
                                    "aria-label": "{key}",
                                    checked: checked_now,
                                    disabled: load_failed,
                                    onclick: move |_| {
                                        commit_tag_toggle(
                                            &snap_seek, &state_seek, &mut settings_seek,
                                            &mut error_seek, &mut status_seek,
                                            key, next, None,
                                        );
                                    },
                                }
                                " " {t(label)}
                            }
                        }
                    }
                }
            }
            // Keyboard shortcuts (Phase 3 Slice 6, Task 3; capture
            // consumption moved to the App root dispatcher in the
            // fix wave): the 23 editable actions in display order,
            // current key or `-`; `quit` as two disabled rows (`w`,
            // `q` — never passed to `set_key_binding`). Clicking a
            // chip arms capture for that action (highlighted) by
            // setting the App-owned `shortcut_capture` Signal; the
            // root dispatcher's capture branch then consumes the
            // next keydown (any key except a pure modifier press):
            // character keys go through `commit_shortcut_binding`
            // there (the helper applies or rejects; same-key
            // removes), non-character keys cancel. This section
            // intentionally has NO keydown handler of its own — the
            // Task 3 section handler never saw Ctrl-modified or
            // non-character keys in the real webview (Task 4
            // P3/P4). Disabled entirely while the startup load
            // failed (chips disabled; the dispatcher also refuses
            // to commit in that state).
            h3 { {t("settings.shortcuts")} }
            div { class: "section",
                p { {t("settings.shortcutPrefix")} }
                for (action, bound_key) in shortcut_rows_now {
                    {
                        let action_static: &'static str = action;
                        let mut chip_capture = capture_target;
                        let is_capturing = capture_now == Some(action_static);
                        let label = shortcut_action_label(action_static);
                        let key_text =
                            bound_key.unwrap_or_else(|| "-".to_string());
                        let chip_class = if is_capturing {
                            "chip is-capturing"
                        } else {
                            "chip"
                        };
                        rsx! {
                            div { class: "toggle-row",
                                button {
                                    "aria-label": "shortcut {action_static}",
                                    disabled: load_failed,
                                    class: chip_class,
                                    onclick: move |_| chip_capture.set(Some(action_static)),
                                    "{key_text}"
                                }
                                " - {label}"
                            }
                        }
                    }
                }
                div { class: "toggle-row",
                    button {
                        "aria-label": "shortcut quit (w)",
                        disabled: true,
                        class: "chip",
                        "w"
                    }
                    " - {quit_label}"
                }
                div { class: "toggle-row",
                    button {
                        "aria-label": "shortcut quit (q)",
                        disabled: true,
                        class: "chip",
                        "q"
                    }
                    " - {quit_label}"
                }
                p { {t("settings.shortcutEditHint")} }
                p { {t("settings.shortcutRemoveHint")} }
            }
            // Deferred blocks (keys preserved untouched, see module docs):
            // remote server, resetSettings,
            // vhaFileHistory, ~97 other buttonSettings toggles.
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn full_settings() -> Value {
        json!({
            "appState": {
                "language": "ja", "currentSort": "default", "currentVhaFile": "",
                "hubName": "", "preferredVideoPlayer": "", "videoPlayerArgs": "",
                "addtionalExtensions": "", "port": 3000
            },
            "buttonSettings": {
                "darkMode": { "hidden": false, "toggled": false },
                "showThumbnails": { "hidden": false, "toggled": true, "extra": [1, 2] }
            },
            "remoteSettings": { "remotePort": 3000, "nested": { "a": [true] } },
            "shortcuts": { "0": "clearAllFilters", "d": "darkMode", "b": "hideSidebar" },
            "vhaFileHistory": { "0": { "name": "old hub", "path": "C:\\old.vha2" } },
            "wizardOptions": {
                "futureHubName": "", "isFixedNumberOfScreenshots": true,
                "ssConstant": 10, "ssVariable": 5, "screenshotSizeForImport": 288,
                "extractClips": false, "clipSnippets": 3, "clipSnippetLength": 1,
                "clipHeight": 144, "showWizard": false
            },
            "unknownFutureKey": { "keep": "me" }
        })
    }

    #[test]
    fn edits_preserve_untouched_keys_verbatim() {
        let base = full_settings();
        let mut edited = base.clone();
        set_app_state_str(&mut edited, "language", "fr");
        set_dark_mode(&mut edited, true);
        set_app_state_str(&mut edited, "preferredVideoPlayer", "C:\\vlc.exe");
        set_wizard_screenshot_size(&mut edited, 360);
        set_wizard_ss_constant(&mut edited, 12);
        merge_hub_pointer(&mut edited, "D:\\hubs\\demo.vha2", "demo");

        // Untouched top-level sections byte-equal as Values.
        for key in ["remoteSettings", "shortcuts", "vhaFileHistory", "unknownFutureKey"] {
            assert_eq!(edited[key], base[key], "key {key} must be preserved verbatim");
        }
        assert_eq!(
            edited["buttonSettings"]["showThumbnails"],
            base["buttonSettings"]["showThumbnails"]
        );
        assert_eq!(edited["buttonSettings"]["darkMode"]["hidden"], json!(false));
        // appState siblings preserved.
        assert_eq!(edited["appState"]["currentSort"], json!("default"));
        assert_eq!(edited["appState"]["port"], json!(3000));
        // The edits themselves landed.
        assert_eq!(edited["appState"]["language"], json!("fr"));
        assert_eq!(edited["buttonSettings"]["darkMode"]["toggled"], json!(true));
        assert_eq!(edited["appState"]["preferredVideoPlayer"], json!("C:\\vlc.exe"));
        assert_eq!(edited["appState"]["currentVhaFile"], json!("D:\\hubs\\demo.vha2"));
        assert_eq!(edited["appState"]["hubName"], json!("demo"));
        assert_eq!(edited["wizardOptions"]["screenshotSizeForImport"], json!(360));
        assert_eq!(edited["wizardOptions"]["ssConstant"], json!(12));
        assert_eq!(edited["wizardOptions"]["ssVariable"], json!(5));
        assert!(is_dark_mode(&edited));
        assert_eq!(language(&edited), "fr");
    }

    #[test]
    fn app_state_f64_round_trips_and_preserves_siblings() {
        let mut settings = json!({ "appState": { "language": "ja" } });
        set_app_state_f64(&mut settings, "faceMatchThreshold", 0.65);
        assert_eq!(settings["appState"]["faceMatchThreshold"], json!(0.65));
        assert_eq!(settings["appState"]["language"], json!("ja"));
        assert_eq!(app_state_f64(&settings, "faceMatchThreshold"), Some(0.65));
        // Missing / non-number values read as None.
        assert_eq!(app_state_f64(&settings, "missing"), None);
        settings["appState"]["bad"] = json!("0.5");
        assert_eq!(app_state_f64(&settings, "bad"), None);
        // A non-object appState is replaced by a fresh object.
        let mut broken = json!({ "appState": 7 });
        set_app_state_f64(&mut broken, "faceMatchThreshold", 0.4);
        assert_eq!(broken["appState"]["faceMatchThreshold"], json!(0.4));
    }

    #[test]
    fn api_keys_round_trip_and_preserve_sibling_app_state() {
        let mut settings = json!({ "appState": { "language": "ja" } });
        assert_eq!(tmdb_api_key(&settings), "");
        assert_eq!(tvdb_api_key(&settings), "");
        assert_eq!(annict_token(&settings), "");
        set_tmdb_api_key(&mut settings, "fake-tmdb-key");
        set_tvdb_api_key(&mut settings, "fake-tvdb-key");
        set_annict_token(&mut settings, "fake-annict-token");
        assert_eq!(tmdb_api_key(&settings), "fake-tmdb-key");
        assert_eq!(tvdb_api_key(&settings), "fake-tvdb-key");
        assert_eq!(annict_token(&settings), "fake-annict-token");
        assert_eq!(settings["appState"]["language"], json!("ja"));
        // An empty value clears the saved key.
        set_tmdb_api_key(&mut settings, "");
        assert_eq!(tmdb_api_key(&settings), "");
        // Non-string values read as unset.
        let broken = json!({ "appState": { "tmdbApiKey": 7, "annictToken": false } });
        assert_eq!(tmdb_api_key(&broken), "");
        assert_eq!(annict_token(&broken), "");
    }

    #[test]
    fn edits_create_missing_sections_without_touching_others() {
        let mut settings = json!({ "shortcuts": { "d": "darkMode" } });
        set_app_state_str(&mut settings, "language", "en");
        set_dark_mode(&mut settings, true);
        set_wizard_fixed(&mut settings, false);
        assert_eq!(settings["shortcuts"], json!({ "d": "darkMode" }));
        assert_eq!(settings["appState"]["language"], json!("en"));
        assert_eq!(settings["buttonSettings"]["darkMode"]["toggled"], json!(true));
        assert_eq!(settings["wizardOptions"]["isFixedNumberOfScreenshots"], json!(false));
        // Defaults for reads on missing sections.
        assert_eq!(language(&json!({})), "en");
        assert!(!is_dark_mode(&json!({})));
    }

    #[test]
    fn additional_extensions_validation_matches_angular() {
        assert!(validate_additional_extensions(""));
        assert!(validate_additional_extensions("mp4,mkv"));
        assert!(validate_additional_extensions(" mp4 , mkv "));
        assert!(validate_additional_extensions("mp4,,mkv")); // empty element passes (Angular regex)
        assert!(!validate_additional_extensions("mp4,.mkv"));
        assert!(!validate_additional_extensions("mp4,mkv!"));
        assert!(!validate_additional_extensions("mp 4"));
        assert!(!validate_additional_extensions("mp4,mk-v"));
        assert!(!validate_additional_extensions("日本語"));
    }

    #[test]
    fn wizard_fields_clamp_and_snap_like_wizard() {
        let mut settings = json!({});
        set_wizard_ss_constant(&mut settings, 999);
        set_wizard_ss_variable(&mut settings, 0);
        set_wizard_clip_snippets(&mut settings, 99);
        set_wizard_clip_snippet_length(&mut settings, 0);
        set_wizard_screenshot_size(&mut settings, 999);
        set_wizard_clip_height(&mut settings, 123);
        assert_eq!(settings["wizardOptions"]["ssConstant"], json!(30));
        assert_eq!(settings["wizardOptions"]["ssVariable"], json!(1));
        assert_eq!(settings["wizardOptions"]["clipSnippets"], json!(15));
        assert_eq!(settings["wizardOptions"]["clipSnippetLength"], json!(1));
        assert_eq!(settings["wizardOptions"]["screenshotSizeForImport"], json!(288));
        assert_eq!(settings["wizardOptions"]["clipHeight"], json!(144));
    }

    #[test]
    fn merge_wizard_options_writes_defaults_payload() {
        // Missing wizardOptions in settings + default wizard form ->
        // app-init defaults (fixed=true, ssConstant=10, size=288...).
        let mut settings = json!({ "appState": { "language": "ja" } });
        merge_wizard_options(&mut settings, &WizardOptions::default());
        let wo = &settings["wizardOptions"];
        assert_eq!(wo["isFixedNumberOfScreenshots"], json!(true));
        assert_eq!(wo["ssConstant"], json!(10));
        assert_eq!(wo["ssVariable"], json!(5));
        assert_eq!(wo["screenshotSizeForImport"], json!(288));
        assert_eq!(wo["extractClips"], json!(false));
        assert_eq!(wo["clipSnippets"], json!(3));
        assert_eq!(wo["clipSnippetLength"], json!(1));
        assert_eq!(wo["clipHeight"], json!(144));
        assert_eq!(settings["appState"]["language"], json!("ja"));
    }

    #[test]
    fn merge_wizard_options_partial_roundtrip() {
        // Seeding from a partial stored wizardOptions then merging
        // back fills the app defaults for the missing fields.
        let settings = json!({ "wizardOptions": { "ssConstant": 8 } });
        let wizard = WizardOptions::from_settings(&settings);
        let mut out = settings.clone();
        merge_wizard_options(&mut out, &wizard);
        assert_eq!(out["wizardOptions"]["ssConstant"], json!(8));
        assert_eq!(out["wizardOptions"]["screenshotSizeForImport"], json!(288));
        assert_eq!(out["wizardOptions"]["isFixedNumberOfScreenshots"], json!(true));
    }

    #[test]
    fn merge_wizard_options_preserves_unknown_keys_and_updates_managed() {
        // Keys this build does not model (including nested unknown
        // structures) must survive a merge unchanged while the
        // payload's managed keys are inserted/overwritten.
        let unknown_nested = json!({ "nested": [1, { "x": true }, "keep"] });
        let mut settings = json!({
            "appState": { "language": "ja" },
            "wizardOptions": {
                "ssConstant": 8,
                "futureUnknownKey": unknown_nested.clone(),
                "anotherUnknown": "keep-me"
            }
        });
        let mut wizard = WizardOptions::from_settings(&settings);
        wizard.ss_constant = 12;
        merge_wizard_options(&mut settings, &wizard);

        assert_eq!(
            settings["wizardOptions"]["futureUnknownKey"],
            unknown_nested,
            "unknown nested structure must survive verbatim"
        );
        assert_eq!(
            settings["wizardOptions"]["anotherUnknown"],
            json!("keep-me")
        );
        // Managed keys updated/filled from the payload.
        assert_eq!(settings["wizardOptions"]["ssConstant"], json!(12));
        assert_eq!(
            settings["wizardOptions"]["screenshotSizeForImport"],
            json!(288)
        );
        assert_eq!(settings["appState"]["language"], json!("ja"));

        // Non-object existing wizardOptions falls back to the
        // payload object wholesale.
        let mut non_object = json!({ "wizardOptions": "legacy-string" });
        merge_wizard_options(&mut non_object, &WizardOptions::default());
        assert_eq!(non_object["wizardOptions"]["ssConstant"], json!(10));
        assert_eq!(
            non_object["wizardOptions"]["isFixedNumberOfScreenshots"],
            json!(true)
        );
    }

    #[test]
    fn language_list_is_the_22_codes_in_order() {
        assert_eq!(LANGUAGES.len(), 22);
        assert_eq!(LANGUAGES[0], "en");
        assert_eq!(LANGUAGES[4], "zh-hant");
        assert_eq!(LANGUAGES[21], "vi");
    }

    #[test]
    fn input_dir_rows_sorted_by_index() {
        let hub = json!({
            "inputDirs": {
                "1": { "path": "D:\\b", "watch": true },
                "0": { "path": "C:\\a", "watch": false },
                "x": { "path": "E:\\bad" }
            }
        });
        assert_eq!(
            input_dir_rows(&hub),
            vec![
                (0, "C:\\a".to_string(), false),
                (1, "D:\\b".to_string(), true)
            ]
        );
        assert!(input_dir_rows(&json!({})).is_empty());
    }

    #[test]
    fn cluster_threshold_parse_clamps_and_rounds_like_angular() {
        assert_eq!(parse_cluster_threshold("0.5"), Some(0.5));
        assert_eq!(parse_cluster_threshold("0.554"), Some(0.55));
        assert_eq!(parse_cluster_threshold("0.556"), Some(0.56));
        assert_eq!(parse_cluster_threshold("0.05"), Some(0.1));
        assert_eq!(parse_cluster_threshold("0"), Some(0.1));
        assert_eq!(parse_cluster_threshold("0.95"), Some(0.9));
        assert_eq!(parse_cluster_threshold("2"), Some(0.9));
        assert_eq!(parse_cluster_threshold(" 0.7 "), Some(0.7));
        // NaN parses are ignored (no edit emitted).
        assert_eq!(parse_cluster_threshold(""), None);
        assert_eq!(parse_cluster_threshold("abc"), None);
        assert_eq!(parse_cluster_threshold("inf"), None);
        assert_eq!(parse_cluster_threshold("NaN"), None);
    }

    #[test]
    fn face_settings_patch_fills_defaults_replaces_key_preserves_extras() {
        let current = json!({
            "enabled": true,
            "clusterThreshold": 0.44,
            "futureKey": { "keep": [1, 2] }
        });
        let patch = face_settings_patch(&current, "autoScanNew", json!(false));
        // Edited key replaced, present keys kept.
        assert_eq!(patch["autoScanNew"], json!(false));
        assert_eq!(patch["enabled"], json!(true));
        assert_eq!(patch["clusterThreshold"], json!(0.44));
        // Missing keys filled from the core defaults (autoScanNew
        // default true is the overridden one above; check others).
        assert_eq!(patch["modelPack"], json!("quality"));
        assert_eq!(patch["attributesEnabled"], json!(false));
        assert_eq!(patch["provider"], json!("auto"));
        // Unknown extra keys survive verbatim.
        assert_eq!(patch["futureKey"], json!({ "keep": [1, 2] }));
        // Non-object current -> defaults object + the edited key.
        let from_null = face_settings_patch(&Value::Null, "enabled", json!(true));
        assert_eq!(from_null["enabled"], json!(true));
        assert_eq!(from_null["autoScanNew"], json!(true));
        assert_eq!(from_null["modelPack"], json!("quality"));
    }

    #[test]
    fn photo_settings_patch_fills_defaults_replaces_enabled_preserves_extras() {
        let current = json!({
            "enabled": true,
            "futureKey": { "keep": [1, 2] }
        });
        let patch = photo_settings_patch(&current, false);
        assert_eq!(patch["enabled"], json!(false));
        // Unknown extra keys survive verbatim.
        assert_eq!(patch["futureKey"], json!({ "keep": [1, 2] }));
        // Missing keys filled from the core defaults.
        assert_eq!(with_photo_defaults(&json!({})), json!({ "enabled": false }));
        assert_eq!(with_photo_defaults(&Value::Null), json!({ "enabled": false }));
        // Non-object current -> defaults object + the edited key.
        let from_null = photo_settings_patch(&Value::Null, true);
        assert_eq!(from_null, json!({ "enabled": true }));
        let from_string = photo_settings_patch(&json!("sparse"), false);
        assert_eq!(from_string, json!({ "enabled": false }));
        // Enabled reads: absent/non-bool -> false.
        assert!(!photo_enabled(&json!({})));
        assert!(!photo_enabled(&json!({ "enabled": "yes" })));
        assert!(photo_enabled(&json!({ "enabled": true })));
        assert!(!photo_enabled(&patch));
    }

    #[test]
    fn face_recluster_trigger_uses_previous_value_snapshot_and_gates() {
        let patch = |threshold: f64, attributes: bool, enabled: bool| {
            json!({
                "enabled": enabled,
                "clusterThreshold": threshold,
                "attributesEnabled": attributes
            })
        };
        // Threshold actually changed + enabled -> recluster.
        assert!(face_edit_needs_recluster(0.5, false, &patch(0.6, false, true), false));
        // Attributes actually changed + enabled -> recluster.
        assert!(face_edit_needs_recluster(0.5, false, &patch(0.5, true, true), false));
        // Nothing changed -> no recluster (e.g. a pack switch).
        assert!(!face_edit_needs_recluster(0.5, false, &patch(0.5, false, true), false));
        // Disabled in the new object -> no recluster even on change.
        assert!(!face_edit_needs_recluster(0.5, false, &patch(0.6, true, false), false));
        // Model mismatch gates the auto-trigger like the button.
        assert!(!face_edit_needs_recluster(0.5, false, &patch(0.6, true, true), true));
    }

    #[test]
    fn show_persons_sidebar_defaults_true_and_preserves_siblings() {
        assert!(is_show_persons_sidebar(&json!({})));
        assert!(is_show_persons_sidebar(&json!({
            "buttonSettings": { "showPersonsSidebar": { "hidden": true } }
        })));
        let mut settings = json!({
            "buttonSettings": {
                "darkMode": { "toggled": true },
                "showPersonsSidebar": { "hidden": false, "toggled": true }
            },
            "untouched": [1, 2, 3]
        });
        set_show_persons_sidebar(&mut settings, false);
        assert!(!is_show_persons_sidebar(&settings));
        assert_eq!(settings["buttonSettings"]["darkMode"], json!({ "toggled": true }));
        assert_eq!(
            settings["buttonSettings"]["showPersonsSidebar"]["hidden"],
            json!(false)
        );
        assert_eq!(settings["untouched"], json!([1, 2, 3]));
        set_show_persons_sidebar(&mut settings, true);
        assert!(is_show_persons_sidebar(&settings));
    }

    #[test]
    fn query_toggle_specs_carry_angular_defaults() {
        // Defaults copied from settings-buttons.ts `toggled` fields
        // (see QUERY_TOGGLE_SPECS doc): spot-check every `true`
        // and the spec-supplied defaults that differ from plain F.
        assert_eq!(QUERY_TOGGLE_SPECS.len(), 39);
        let default_of = |key: &str| {
            QUERY_TOGGLE_SPECS
                .iter()
                .find(|(spec_key, _, _)| *spec_key == key)
                .map(|(_, _, default)| *default)
        };
        for key in [
            "folderIntersection",
            "fileIntersection",
            "magic",
            "fuzzy",
            "sortOrder",
            "sortOptionAlphabetical",
            "sortOptionModified",
            "sortOptionSize",
            "sortOptionTime",
        ] {
            assert_eq!(default_of(key), Some(true), "{key} must default on");
        }
        for key in [
            "folderUnion",
            "folderExclusion",
            "fileUnion",
            "exclude",
            "videoNotes",
            "regex",
            "startsWith",
            "durationFilter",
            "sizeFilter",
            "timesPlayedFilter",
            "yearFilter",
            "resolutionFilter",
            "starFilter",
            "hideOffline",
            "showOnlyFavorites",
            "showOnlyPlaylist",
            "duplicateLength",
            "duplicateSize",
            "duplicateHash",
            "sortOptionAlphabetical2",
            "sortOptionAspectRatio",
            "sortOptionCreated",
            "sortOptionFolderSize",
            "sortOptionFps",
            "sortOptionLastPlayed",
            "sortOptionPlaylist",
            "sortOptionStar",
            "sortOptionTags",
            "sortOptionTimesPlayed",
            "sortOptionYear",
        ] {
            assert_eq!(default_of(key), Some(false), "{key} must default off");
        }
        assert_eq!(default_of("noSuchKey"), None);
        // Absent settings read the spec defaults through the
        // shared getter (the same call SettingsView makes).
        assert!(get_tag_toggle(&json!({}), "magic", true));
        assert!(!get_tag_toggle(&json!({}), "videoNotes", false));
    }

    #[test]
    fn tag_toggle_absent_reads_default_and_present_reads_value() {
        // Absent key / absent toggled / non-bool toggled -> caller default.
        assert!(get_tag_toggle(&json!({}), "manualTags", true));
        assert!(!get_tag_toggle(&json!({}), "manualTags", false));
        assert!(get_tag_toggle(
            &json!({ "buttonSettings": { "autoFileTags": { "hidden": true } } }),
            "autoFileTags",
            true
        ));
        assert!(!get_tag_toggle(
            &json!({ "buttonSettings": { "tagUnion": { "toggled": "yes" } } }),
            "tagUnion",
            false
        ));
        // Present bool wins over the default, in both directions.
        assert!(!get_tag_toggle(
            &json!({ "buttonSettings": { "manualTags": { "toggled": false } } }),
            "manualTags",
            true
        ));
        assert!(get_tag_toggle(
            &json!({ "buttonSettings": { "autoFolderTags": { "toggled": true } } }),
            "autoFolderTags",
            false
        ));
    }

    #[test]
    fn randomize_folders_screenshots_defaults_true_and_commits() {
        // Angular `settings-buttons.ts`: toggled defaults true.
        // The Settings row reads it with default true and commits
        // through `set_tag_toggle_value` (the `commit_tag_toggle`
        // path), preserving siblings like every other toggle.
        assert!(get_tag_toggle(&json!({}), "randomizeFoldersScreenshots", true));
        assert!(get_tag_toggle(
            &json!({ "buttonSettings": { "randomizeFoldersScreenshots": { "hidden": true } } }),
            "randomizeFoldersScreenshots",
            true
        ));
        let mut settings = json!({
            "buttonSettings": {
                "darkMode": { "toggled": true },
                "randomizeFoldersScreenshots": { "hidden": false, "toggled": true }
            }
        });
        set_tag_toggle_value(&mut settings, "randomizeFoldersScreenshots", false);
        assert!(!get_tag_toggle(&settings, "randomizeFoldersScreenshots", true));
        assert_eq!(
            settings["buttonSettings"]["randomizeFoldersScreenshots"]["hidden"],
            json!(false)
        );
        assert_eq!(settings["buttonSettings"]["darkMode"], json!({ "toggled": true }));
    }

    #[test]
    fn meta_toggle_specs_carry_angular_defaults() {
        // Defaults copied from settings-buttons.ts `toggled`
        // fields (see META_TOGGLE_SPECS doc): the five meta rows
        // on, bitrate/fps/showVideoNotes off.
        assert_eq!(META_TOGGLE_SPECS.len(), 8);
        let default_of = |key: &str| {
            META_TOGGLE_SPECS
                .iter()
                .find(|(spec_key, _, _)| *spec_key == key)
                .map(|(_, _, default)| *default)
        };
        for key in [
            "metaShowDuration",
            "metaShowSize",
            "metaShowResolution",
            "metaShowTimesPlayed",
            "metaShowYear",
        ] {
            assert_eq!(default_of(key), Some(true), "{key} must default on");
        }
        for key in ["metaShowBitrate", "metaShowFps", "showVideoNotes"] {
            assert_eq!(default_of(key), Some(false), "{key} must default off");
        }
        assert_eq!(default_of("noSuchKey"), None);
        // Absent settings read the spec defaults through the
        // shared getter (the same call SettingsView and the App
        // visibility reads make).
        assert!(get_tag_toggle(&json!({}), "metaShowDuration", true));
        assert!(!get_tag_toggle(&json!({}), "showVideoNotes", false));
        // Present bools win over the defaults, in both directions.
        assert!(!get_tag_toggle(
            &json!({ "buttonSettings": { "metaShowYear": { "toggled": false } } }),
            "metaShowYear",
            true
        ));
        assert!(get_tag_toggle(
            &json!({ "buttonSettings": { "metaShowBitrate": { "toggled": true } } }),
            "metaShowBitrate",
            false
        ));
        // The commit path (`set_tag_toggle_value`, via
        // `commit_tag_toggle`) flips the stored bool while
        // preserving sibling toggle keys (e.g. `hidden`).
        let mut settings = json!({
            "buttonSettings": {
                "metaShowSize": { "hidden": true, "toggled": true }
            }
        });
        set_tag_toggle_value(&mut settings, "metaShowSize", false);
        assert!(!get_tag_toggle(&settings, "metaShowSize", true));
        assert_eq!(
            settings["buttonSettings"]["metaShowSize"]["hidden"],
            json!(true)
        );
    }

    #[test]
    fn seek_toggle_specs_carry_angular_defaults() {
        // Defaults copied from settings-buttons.ts `toggled`
        // fields (see SEEK_TOGGLE_SPECS doc): openAtTimestamp off,
        // hoverScrub on.
        assert_eq!(SEEK_TOGGLE_SPECS.len(), 2);
        let default_of = |key: &str| {
            SEEK_TOGGLE_SPECS
                .iter()
                .find(|(spec_key, _, _)| *spec_key == key)
                .map(|(_, _, default)| *default)
        };
        assert_eq!(default_of("openAtTimestamp"), Some(false));
        assert_eq!(default_of("hoverScrub"), Some(true));
        assert_eq!(default_of("noSuchKey"), None);
        // Absent settings read the spec defaults through the
        // shared getter (the same call SettingsView and the App
        // reads make).
        assert!(!get_tag_toggle(&json!({}), "openAtTimestamp", false));
        assert!(get_tag_toggle(&json!({}), "hoverScrub", true));
        // Present bools win over the defaults, in both directions.
        assert!(get_tag_toggle(
            &json!({ "buttonSettings": { "openAtTimestamp": { "toggled": true } } }),
            "openAtTimestamp",
            false
        ));
        assert!(!get_tag_toggle(
            &json!({ "buttonSettings": { "hoverScrub": { "toggled": false } } }),
            "hoverScrub",
            true
        ));
        // The commit path (`set_tag_toggle_value`, via
        // `commit_tag_toggle`) flips the stored bool while
        // preserving sibling toggle keys (e.g. `hidden`).
        let mut settings = json!({
            "buttonSettings": {
                "hoverScrub": { "hidden": true, "toggled": true }
            }
        });
        set_tag_toggle_value(&mut settings, "hoverScrub", false);
        assert!(!get_tag_toggle(&settings, "hoverScrub", true));
        assert_eq!(
            settings["buttonSettings"]["hoverScrub"]["hidden"],
            json!(true)
        );
        set_tag_toggle_value(&mut settings, "openAtTimestamp", true);
        assert!(get_tag_toggle(&settings, "openAtTimestamp", false));
    }

    #[test]
    fn tag_toggle_set_preserves_siblings_and_creates_objects() {
        let mut settings = json!({
            "buttonSettings": {
                "darkMode": { "toggled": true },
                "tagUnion": { "hidden": true, "toggled": false, "extra": [1] }
            },
            "untouched": { "keep": true }
        });
        set_tag_toggle_value(&mut settings, "tagUnion", true);
        assert!(get_tag_toggle(&settings, "tagUnion", false));
        // Sibling keys of the toggle object and of buttonSettings survive.
        assert_eq!(settings["buttonSettings"]["tagUnion"]["hidden"], json!(true));
        assert_eq!(settings["buttonSettings"]["tagUnion"]["extra"], json!([1]));
        assert_eq!(settings["buttonSettings"]["darkMode"], json!({ "toggled": true }));
        assert_eq!(settings["untouched"], json!({ "keep": true }));

        // Missing sections/key are created.
        let mut settings = json!({ "shortcuts": { "d": "darkMode" } });
        set_tag_toggle_value(&mut settings, "manualTags", false);
        assert_eq!(
            settings["buttonSettings"]["manualTags"],
            json!({ "toggled": false })
        );
        assert_eq!(settings["shortcuts"], json!({ "d": "darkMode" }));

        // Non-object intermediates at every level are replaced.
        let mut settings = json!("oops");
        set_tag_toggle_value(&mut settings, "tagExclusion", true);
        assert_eq!(
            settings,
            json!({ "buttonSettings": { "tagExclusion": { "toggled": true } } })
        );
        let mut settings = json!({ "buttonSettings": "oops", "keep": 1 });
        set_tag_toggle_value(&mut settings, "tagIntersection", true);
        assert_eq!(settings["keep"], json!(1));
        assert_eq!(
            settings["buttonSettings"]["tagIntersection"]["toggled"],
            json!(true)
        );
        let mut settings = json!({ "buttonSettings": { "tagUnion": 42 } });
        set_tag_toggle_value(&mut settings, "tagUnion", true);
        assert_eq!(
            settings["buttonSettings"]["tagUnion"],
            json!({ "toggled": true })
        );
    }

    #[test]
    fn face_download_helpers_match_angular_labels_and_math() {
        assert_eq!(face_download_size_label("quality"), "~289 MB");
        assert_eq!(face_download_size_label("light"), "~15 MB");
        assert_eq!(face_download_size_label("lvface"), "~77 MB + 検出器");
        // Unknown packs normalize to quality (core `pack_name`).
        assert_eq!(face_download_size_label("bogus"), "~289 MB");
        assert_eq!(normalize_face_pack("light"), "light");
        assert_eq!(normalize_face_pack(""), "quality");

        assert_eq!(face_download_percent(0, 0), 0);
        assert_eq!(face_download_percent(50, 100), 50);
        assert_eq!(face_download_percent(1, 3), 33);
        assert_eq!(face_download_percent(200, 100), 100); // capped

        assert_eq!(face_download_progress_text(0, 0), "0.0 MB");
        assert_eq!(face_download_progress_text(1572864, 0), "1.5 MB");
        assert_eq!(face_download_progress_text(1572864, 2097152), "1.5 / 2.0 MB");

        assert!(face_download_is_in_progress("downloading"));
        assert!(face_download_is_in_progress("extracting"));
        assert!(!face_download_is_in_progress("done"));
        assert!(face_download_is_terminal("done"));
        assert!(face_download_is_terminal("error"));
        assert!(face_download_is_terminal("cancelled"));
        assert!(!face_download_is_terminal("downloading"));
        assert_eq!(face_download_stage(&Value::Null), "");
        assert_eq!(
            face_download_stage(&json!({ "stage": "extracting" })),
            "extracting"
        );
    }

    #[test]
    fn face_download_clear_guard_never_clears_newer_progress() {
        let done = json!({
            "pack": "light", "stage": "done",
            "received": 0, "total": 0, "message": ""
        });
        let downloading = json!({
            "pack": "light", "stage": "downloading",
            "received": 1048576, "total": 2097152, "message": ""
        });
        let fp_done = face_download_fingerprint(&done);
        let fp_downloading = face_download_fingerprint(&downloading);
        assert!(fp_done.is_some());
        assert!(fp_downloading.is_some());
        assert_eq!(face_download_fingerprint(&Value::Null), None);
        assert_eq!(face_download_fingerprint(&json!({})), None);

        // Same generation + same terminal fingerprint -> clear.
        assert!(should_clear_face_download(3, 3, &fp_done, &fp_done));
        // A newer payload arrived (generation bumped) -> never clear.
        assert!(!should_clear_face_download(3, 4, &fp_done, &fp_downloading));
        assert!(!should_clear_face_download(3, 4, &fp_done, &fp_done));
        // Same generation but a different (newer) fingerprint -> no.
        assert!(!should_clear_face_download(3, 3, &fp_done, &fp_downloading));
        // Nothing armed / nothing current -> no.
        assert!(!should_clear_face_download(3, 3, &None, &fp_done));
        assert!(!should_clear_face_download(3, 3, &fp_done, &None));
    }

    #[test]
    fn shortcut_labels_cover_display_order_and_quit_from_ja_strings() {
        // Every editable action plus quit has a non-empty label;
        // spot-checks pin the `i18n/ja.json` SHORTCUTS spellings.
        for action in crate::shortcuts::ACTION_DISPLAY_ORDER {
            assert!(
                !shortcut_action_label(action).is_empty(),
                "{action} has no label"
            );
        }
        assert_eq!(shortcut_action_label("showThumbnails"), "サムネイル表示");
        assert_eq!(shortcut_action_label("darkMode"), "ダークモード／ライトモード");
        assert_eq!(shortcut_action_label("toggleSettings"), "環境設定を表示");
        assert_eq!(shortcut_action_label("clearAllFilters"), "すべてのフィルターをクリアする");
        assert_eq!(shortcut_action_label("quit"), "アプリケーションを終了");
        assert_eq!(shortcut_action_label("bogus"), "ショートカット");
    }

    #[test]
    fn shortcut_rows_absent_reads_defaults_in_display_order() {
        let rows = shortcut_rows(&json!({}));
        assert_eq!(rows.len(), 23);
        let actions: Vec<&str> = rows.iter().map(|(action, _)| *action).collect();
        assert_eq!(actions, crate::shortcuts::ACTION_DISPLAY_ORDER);
        let key_of = |action: &str| {
            rows.iter()
                .find(|(bound_action, _)| *bound_action == action)
                .and_then(|(_, key)| key.clone())
        };
        assert_eq!(key_of("showThumbnails").as_deref(), Some("1"));
        assert_eq!(key_of("showClips").as_deref(), Some("7"));
        assert_eq!(key_of("darkMode").as_deref(), Some("d"));
        assert_eq!(key_of("startWizard").as_deref(), Some("n"));
        assert_eq!(key_of("clearAllFilters").as_deref(), Some("0"));
        // quit is never an editable row.
        assert!(!actions.contains(&"quit"));
    }

    #[test]
    fn shortcut_rows_partial_map_unbound_except_forced_zero() {
        let rows = shortcut_rows(&json!({ "shortcuts": { "d": "darkMode" } }));
        let key_of = |action: &str| {
            rows.iter()
                .find(|(bound_action, _)| *bound_action == action)
                .and_then(|(_, key)| key.clone())
        };
        assert_eq!(key_of("darkMode").as_deref(), Some("d"));
        // Present-partial map is the whole map: removals stick…
        assert_eq!(key_of("showThumbnails"), None);
        assert_eq!(key_of("startWizard"), None);
        // …except the forced "0" -> clearAllFilters.
        assert_eq!(key_of("clearAllFilters").as_deref(), Some("0"));
    }

    #[test]
    fn shortcut_rows_duplicate_action_picks_smallest_key_deterministically() {
        let rows = shortcut_rows(&json!({
            "shortcuts": { "e": "darkMode", "d": "darkMode", "0": "clearAllFilters" }
        }));
        let dark = rows
            .iter()
            .find(|(action, _)| *action == "darkMode")
            .and_then(|(_, key)| key.clone());
        assert_eq!(dark.as_deref(), Some("d"));
    }

    #[test]
    fn shortcut_rows_reflect_rebind_and_same_key_removal() {
        // Absent shortcuts: the first edit materializes the
        // defaults, then applies (Task 1 helper semantics).
        let mut settings = json!({});
        assert!(crate::shortcuts::set_key_binding(&mut settings, "e", "darkMode"));
        let rows = shortcut_rows(&settings);
        let key_of = |action: &str| {
            rows.iter()
                .find(|(bound_action, _)| *bound_action == action)
                .and_then(|(_, key)| key.clone())
        };
        assert_eq!(key_of("darkMode").as_deref(), Some("e"));
        assert_eq!(key_of("showThumbnails").as_deref(), Some("1"));
        assert_eq!(key_of("clearAllFilters").as_deref(), Some("0"));

        // Same-key press removes the binding (row shows `-`).
        assert!(crate::shortcuts::set_key_binding(&mut settings, "e", "darkMode"));
        let rows = shortcut_rows(&settings);
        let dark = rows
            .iter()
            .find(|(action, _)| *action == "darkMode")
            .and_then(|(_, key)| key.clone());
        assert_eq!(dark, None);
    }

    #[test]
    fn shortcut_capture_key_character_passes_through_others_none() {
        // Character keys reach the helper verbatim (it rejects
        // uppercase/symbols/q/w); non-character keys contribute
        // nothing — capture still ends in the handler either way.
        assert_eq!(
            shortcut_capture_key(&Key::Character("e".to_string())),
            Some("e".to_string())
        );
        assert_eq!(
            shortcut_capture_key(&Key::Character("D".to_string())),
            Some("D".to_string())
        );
        assert_eq!(
            shortcut_capture_key(&Key::Character("q".to_string())),
            Some("q".to_string())
        );
        assert_eq!(shortcut_capture_key(&Key::Escape), None);
        assert_eq!(shortcut_capture_key(&Key::Enter), None);
        assert_eq!(shortcut_capture_key(&Key::ArrowLeft), None);
        assert_eq!(shortcut_capture_key(&Key::Tab), None);
    }

    #[test]
    fn transcription_settings_defaults_round_trip_and_normalize() {
        // Absent keys: disabled, auto detection.
        let empty = json!({});
        assert!(!transcription_enabled(&empty));
        assert_eq!(transcription_language(&empty), "auto");

        // Round trip through appState, preserving sibling keys.
        let mut settings = json!({
            "appState": { "hubName": "demo" },
            "other": 1
        });
        set_transcription_enabled(&mut settings, true);
        set_transcription_language(&mut settings, "ja");
        assert!(transcription_enabled(&settings));
        assert_eq!(transcription_language(&settings), "ja");
        assert_eq!(settings["appState"]["hubName"], json!("demo"));
        assert_eq!(settings["other"], json!(1));

        // Unknown / non-string values normalize to auto.
        set_transcription_language(&mut settings, "xx");
        assert_eq!(transcription_language(&settings), "auto");
        settings["appState"]["transcriptionLanguage"] = json!(7);
        assert_eq!(transcription_language(&settings), "auto");

        // Every offered code is accepted as-is.
        for (code, _) in TRANSCRIPTION_LANGUAGES {
            set_transcription_language(&mut settings, code);
            assert_eq!(transcription_language(&settings), code);
        }
    }

    #[test]
    fn asr_ready_needs_every_file_and_download_routing_reads_the_pack() {
        assert!(!asr_files_ready(&[]), "unresolved model dir is not ready");
        assert!(asr_files_ready(&[true, true, true, true]));
        assert!(!asr_files_ready(&[true, false, true, true]));

        assert!(is_asr_download(&json!({ "pack": "asr", "stage": "downloading" })));
        assert!(!is_asr_download(&json!({ "pack": "quality", "stage": "downloading" })));
        assert!(!is_asr_download(&json!({})));
        assert!(!is_asr_download(&Value::Null));
    }

    #[test]
    fn semantic_settings_default_off_and_round_trip() {
        let empty = json!({});
        assert!(!semantic_enabled(&empty));
        assert!(!semantic_enabled(&json!({ "appState": { "semanticSearchEnabled": "yes" } })));

        // Round trip through appState, preserving sibling keys.
        let mut settings = json!({
            "appState": { "hubName": "demo" },
            "other": 1
        });
        set_semantic_enabled(&mut settings, true);
        assert!(semantic_enabled(&settings));
        assert_eq!(settings["appState"]["hubName"], json!("demo"));
        assert_eq!(settings["other"], json!(1));
        set_semantic_enabled(&mut settings, false);
        assert!(!semantic_enabled(&settings));
    }

    #[test]
    fn semantic_download_routing_reads_the_pack() {
        assert!(is_semantic_download(
            &json!({ "pack": "semantic", "stage": "downloading" })
        ));
        assert!(!is_semantic_download(&json!({ "pack": "asr", "stage": "downloading" })));
        assert!(!is_semantic_download(&json!({ "pack": "quality" })));
        assert!(!is_semantic_download(&json!({})));
        assert!(!is_semantic_download(&Value::Null));
    }

    struct TestSink;

    impl vha_core::EventSink for TestSink {
        fn emit(&self, _channel: &str, _args: Vec<Value>) {}
    }

    /// Renders the whole Settings screen: its props are Signals (they
    /// must come from `use_signal` inside a render) and it reads the
    /// event sink from context.
    #[component]
    fn SettingsHarness() -> Element {
        use_context_provider(|| Arc::new(TestSink) as Arc<dyn vha_core::EventSink>);
        let settings = use_signal(|| json!({ "appState": { "language": "ja" } }));
        let wizard = use_signal(WizardOptions::default);
        let hub_object = use_signal(|| None::<Value>);
        let face_model_status = use_signal(|| Value::Null);
        let face_download = use_signal(|| Value::Null);
        let asr_download = use_signal(|| Value::Null);
        let semantic_download = use_signal(|| Value::Null);
        let face_index = use_signal(|| Value::Null);
        let face_person_filter = use_signal(String::new);
        let tag_union = use_signal(Vec::<String>::new);
        let tag_intersection = use_signal(Vec::<String>::new);
        let tag_exclusion = use_signal(Vec::<String>::new);
        let folder_union = use_signal(Vec::<String>::new);
        let folder_intersection = use_signal(Vec::<String>::new);
        let folder_exclusion = use_signal(Vec::<String>::new);
        let file_union = use_signal(Vec::<String>::new);
        let file_intersection = use_signal(Vec::<String>::new);
        let file_exclusion = use_signal(Vec::<String>::new);
        let notes_tokens = use_signal(Vec::<String>::new);
        let magic_string = use_signal(String::new);
        let fuzzy_query = use_signal(String::new);
        let starts_with_query = use_signal(String::new);
        let shortcut_capture = use_signal(|| None::<&'static str>);
        let error_dialog = use_signal(|| None::<ErrorDialog>);
        let status_note = use_signal(String::new);
        let state = use_hook(|| {
            SharedState(Arc::new(VhaState::new().expect("test state")))
        });
        let snapshot = use_hook(|| {
            SharedSnapshot(Arc::new(Mutex::new(CloseSnapshot::new(json!({}), false))))
        });
        rsx! {
            SettingsView {
                settings,
                wizard,
                hub_object,
                face_model_status,
                face_download,
                asr_download,
                semantic_download,
                face_index,
                face_person_filter,
                tag_union,
                tag_intersection,
                tag_exclusion,
                folder_union,
                folder_intersection,
                folder_exclusion,
                file_union,
                file_intersection,
                file_exclusion,
                notes_tokens,
                magic_string,
                fuzzy_query,
                starts_with_query,
                shortcut_capture,
                load_failed: false,
                load_error: String::new(),
                state,
                snapshot,
                error_dialog,
                status_note,
                on_back: EventHandler::new(|_: ()| {}),
            }
        }
    }

    /// The opening tag of the element carrying `needle`.
    fn tag_with<'a>(html: &'a str, needle: &str) -> &'a str {
        let at = html
            .find(needle)
            .unwrap_or_else(|| panic!("missing {needle}: {html}"));
        let start = html[..at].rfind('<').expect("tag start");
        let end = start + html[start..].find('>').expect("tag end");
        &html[start..=end]
    }

    #[test]
    fn settings_screen_renders_back_navigation_and_metadata_provider() {
        let html = dioxus_ssr::render_element(rsx! { SettingsHarness {} });
        let back = format!(r#"aria-label="{}""#, t("settings.backAria"));
        assert!(tag_with(&html, &back).starts_with("<button"), "{html}");
        assert!(
            tag_with(&html, r#"id="metadata-provider""#).starts_with("<select"),
            "{html}"
        );
        assert!(html.contains(r#"value="auto""#), "{html}");
        assert!(html.contains(r#"value="tmdb""#), "{html}");
        assert!(html.contains(r#"value="tvdb""#), "{html}");
        assert!(html.contains(r#"value="annict""#), "{html}");
        // The key fields keep their visible labels bound.
        assert!(html.contains(r#"for="tmdb-api-key""#), "{html}");
        assert!(html.contains(r#"for="tvdb-api-key""#), "{html}");
        assert!(html.contains(r#"for="annict-token""#), "{html}");
    }
}
