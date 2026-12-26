use dioxus::prelude::*;
use serde_json::{json, Map, Value};

use crate::i18n::t;
use crate::wizard::{
    clamp_clip_snippet_length, clamp_clip_snippets, clamp_ss_constant, clamp_ss_variable,
    snap_height, WizardOptions,
};

/// Supported language codes (Angular `SupportedLanguage`,
/// app-state.ts) in dropdown order.
pub const LANGUAGES: [&str; 22] = [
    "en", "ar", "bn", "zh", "zh-hant", "cs", "nl", "fr", "de", "he", "hi", "it", "ja", "ko", "ms",
    "pl", "pt", "ru", "es", "tr", "uk", "vi",
];

/// The object at `settings[key]`, created empty when missing or
/// non-object; an existing object is preserved as-is.
fn ensure_child_object<'a>(settings: &'a mut Value, key: &str) -> &'a mut Map<String, Value> {
    if !settings.is_object() {
        *settings = json!({});
    }
    let object = settings.as_object_mut().expect("object ensured above");
    let entry = object.entry(key.to_string()).or_insert_with(|| json!({}));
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
    input
        .split(',')
        .all(|element| element.trim().chars().all(|c| c.is_ascii_alphanumeric()))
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
    (
        "folderIntersection",
        "settings.query.folderIntersection",
        true,
    ),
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
    (
        "timesPlayedFilter",
        "settings.query.timesPlayedFilter",
        false,
    ),
    ("yearFilter", "settings.query.yearFilter", false),
    ("resolutionFilter", "settings.query.resolutionFilter", false),
    ("starFilter", "settings.query.starFilter", false),
    ("hideOffline", "settings.query.hideOffline", false),
    (
        "showOnlyFavorites",
        "settings.query.showOnlyFavorites",
        false,
    ),
    ("showOnlyPlaylist", "settings.query.showOnlyPlaylist", false),
    ("duplicateLength", "settings.query.duplicateLength", false),
    ("duplicateSize", "settings.query.duplicateSize", false),
    ("duplicateHash", "settings.query.duplicateHash", false),
    ("sortOrder", "settings.query.sortOrder", true),
    (
        "sortOptionAlphabetical",
        "settings.query.sortOptionAlphabetical",
        true,
    ),
    (
        "sortOptionAlphabetical2",
        "settings.query.sortOptionAlphabetical2",
        false,
    ),
    (
        "sortOptionAspectRatio",
        "settings.query.sortOptionAspectRatio",
        false,
    ),
    (
        "sortOptionCreated",
        "settings.query.sortOptionCreated",
        false,
    ),
    (
        "sortOptionFolderSize",
        "settings.query.sortOptionFolderSize",
        false,
    ),
    ("sortOptionFps", "settings.query.sortOptionFps", false),
    (
        "sortOptionLastPlayed",
        "settings.query.sortOptionLastPlayed",
        false,
    ),
    (
        "sortOptionModified",
        "settings.query.sortOptionModified",
        true,
    ),
    (
        "sortOptionPlaylist",
        "settings.query.sortOptionPlaylist",
        false,
    ),
    ("sortOptionSize", "settings.query.sortOptionSize", true),
    ("sortOptionStar", "settings.query.sortOptionStar", false),
    ("sortOptionTags", "settings.query.sortOptionTags", false),
    ("sortOptionTime", "settings.query.sortOptionTime", true),
    (
        "sortOptionTimesPlayed",
        "settings.query.sortOptionTimesPlayed",
        false,
    ),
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
    (
        "metaShowResolution",
        "settings.meta.metaShowResolution",
        true,
    ),
    ("metaShowBitrate", "settings.meta.metaShowBitrate", false),
    ("metaShowFps", "settings.meta.metaShowFps", false),
    (
        "metaShowTimesPlayed",
        "settings.meta.metaShowTimesPlayed",
        true,
    ),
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
    let toggle = buttons.entry(key.to_string()).or_insert_with(|| json!({}));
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
    ((received as f64 / total as f64) * 100.0)
        .floor()
        .min(100.0) as u64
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

pub(super) fn download_u64(payload: &Value, key: &str) -> u64 {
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
pub fn face_download_fingerprint(payload: &Value) -> Option<(String, String, u64, u64, String)> {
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
            let existing_object = existing.as_object_mut().expect("is_object checked above");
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
    wizard_child(settings).insert("isFixedNumberOfScreenshots".to_string(), Value::Bool(fixed));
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
pub(super) fn parse_count(text: &str, current: u64) -> u64 {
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
                entry.get("watch").and_then(Value::as_bool).unwrap_or(false),
            ))
        })
        .collect();
    rows.sort_by_key(|(index, _, _)| *index);
    rows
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
        for key in [
            "remoteSettings",
            "shortcuts",
            "vhaFileHistory",
            "unknownFutureKey",
        ] {
            assert_eq!(
                edited[key], base[key],
                "key {key} must be preserved verbatim"
            );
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
        assert_eq!(
            edited["appState"]["preferredVideoPlayer"],
            json!("C:\\vlc.exe")
        );
        assert_eq!(
            edited["appState"]["currentVhaFile"],
            json!("D:\\hubs\\demo.vha2")
        );
        assert_eq!(edited["appState"]["hubName"], json!("demo"));
        assert_eq!(
            edited["wizardOptions"]["screenshotSizeForImport"],
            json!(360)
        );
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
        assert_eq!(
            settings["buttonSettings"]["darkMode"]["toggled"],
            json!(true)
        );
        assert_eq!(
            settings["wizardOptions"]["isFixedNumberOfScreenshots"],
            json!(false)
        );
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
        assert_eq!(
            settings["wizardOptions"]["screenshotSizeForImport"],
            json!(288)
        );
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
        assert_eq!(
            out["wizardOptions"]["isFixedNumberOfScreenshots"],
            json!(true)
        );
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
            settings["wizardOptions"]["futureUnknownKey"], unknown_nested,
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
        assert_eq!(
            with_photo_defaults(&Value::Null),
            json!({ "enabled": false })
        );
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
        assert!(face_edit_needs_recluster(
            0.5,
            false,
            &patch(0.6, false, true),
            false
        ));
        // Attributes actually changed + enabled -> recluster.
        assert!(face_edit_needs_recluster(
            0.5,
            false,
            &patch(0.5, true, true),
            false
        ));
        // Nothing changed -> no recluster (e.g. a pack switch).
        assert!(!face_edit_needs_recluster(
            0.5,
            false,
            &patch(0.5, false, true),
            false
        ));
        // Disabled in the new object -> no recluster even on change.
        assert!(!face_edit_needs_recluster(
            0.5,
            false,
            &patch(0.6, true, false),
            false
        ));
        // Model mismatch gates the auto-trigger like the button.
        assert!(!face_edit_needs_recluster(
            0.5,
            false,
            &patch(0.6, true, true),
            true
        ));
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
        assert_eq!(
            settings["buttonSettings"]["darkMode"],
            json!({ "toggled": true })
        );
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
        assert!(get_tag_toggle(
            &json!({}),
            "randomizeFoldersScreenshots",
            true
        ));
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
        assert!(!get_tag_toggle(
            &settings,
            "randomizeFoldersScreenshots",
            true
        ));
        assert_eq!(
            settings["buttonSettings"]["randomizeFoldersScreenshots"]["hidden"],
            json!(false)
        );
        assert_eq!(
            settings["buttonSettings"]["darkMode"],
            json!({ "toggled": true })
        );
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
        assert_eq!(
            settings["buttonSettings"]["tagUnion"]["hidden"],
            json!(true)
        );
        assert_eq!(settings["buttonSettings"]["tagUnion"]["extra"], json!([1]));
        assert_eq!(
            settings["buttonSettings"]["darkMode"],
            json!({ "toggled": true })
        );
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
        assert_eq!(
            face_download_progress_text(1572864, 2097152),
            "1.5 / 2.0 MB"
        );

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
        assert_eq!(
            shortcut_action_label("darkMode"),
            "ダークモード／ライトモード"
        );
        assert_eq!(shortcut_action_label("toggleSettings"), "環境設定を表示");
        assert_eq!(
            shortcut_action_label("clearAllFilters"),
            "すべてのフィルターをクリアする"
        );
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
        assert!(crate::shortcuts::set_key_binding(
            &mut settings,
            "e",
            "darkMode"
        ));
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
        assert!(crate::shortcuts::set_key_binding(
            &mut settings,
            "e",
            "darkMode"
        ));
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

        assert!(is_asr_download(
            &json!({ "pack": "asr", "stage": "downloading" })
        ));
        assert!(!is_asr_download(
            &json!({ "pack": "quality", "stage": "downloading" })
        ));
        assert!(!is_asr_download(&json!({})));
        assert!(!is_asr_download(&Value::Null));
    }

    #[test]
    fn semantic_settings_default_off_and_round_trip() {
        let empty = json!({});
        assert!(!semantic_enabled(&empty));
        assert!(!semantic_enabled(
            &json!({ "appState": { "semanticSearchEnabled": "yes" } })
        ));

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
        assert!(!is_semantic_download(
            &json!({ "pack": "asr", "stage": "downloading" })
        ));
        assert!(!is_semantic_download(&json!({ "pack": "quality" })));
        assert!(!is_semantic_download(&json!({})));
        assert!(!is_semantic_download(&Value::Null));
    }
}
