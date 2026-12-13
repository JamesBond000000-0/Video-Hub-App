//! Settings screen (Phase 2 Task 6): the MVP include-list only —
//! language, dark mode, wizard-default screenshot fields, preferred
//! player fields, additional extensions — plus read-only hub
//! screenshot/watch display. Every edit is save-on-change through
//! `close_state::save_settings_edit` (merge into the loaded settings
//! Value, core `settings::save`, snapshot+Signal update only on
//! success), so untouched settings keys (the ~97 other
//! buttonSettings toggles, shortcuts, remoteSettings,
//! vhaFileHistory, face/photo blocks, resetSettings) survive
//! verbatim. Those deferred blocks are intentionally not edited
//! here; their keys are preserved untouched.
//!
//! Deferred with reasons (recorded): face/photo settings blocks and
//! shortcuts editing (no MVP consumer), remote server settings,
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
        title: "Error".to_string(),
        content: "設定を保存できませんでした".to_string(),
        details: error.to_string(),
    }));
    status_note.set(format!("{context} save failed: {error}"));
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
    match save_settings_edit(&snapshot.0, &state.0.settings_file(), edit) {
        Ok(merged) => {
            if *settings.read() != merged {
                settings.set(merged);
            }
        }
        Err(error) => report_save_failure(error_dialog, status_note, "settings", &error),
    }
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
    match save_settings_edit(&snapshot.0, &state.0.settings_file(), edit_settings) {
        Ok(merged) => {
            if *settings.read() != merged {
                settings.set(merged);
            }
            let mut w = wizard.write();
            edit_wizard(&mut w);
        }
        Err(error) => report_save_failure(error_dialog, status_note, "wizard settings", &error),
    }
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
    load_failed: bool,
    load_error: String,
    state: SharedState,
    snapshot: SharedSnapshot,
    error_dialog: Signal<Option<ErrorDialog>>,
    status_note: Signal<String>,
) -> Element {
    let sink = use_context::<Arc<dyn vha_core::EventSink>>();
    let mut settings = settings;
    let mut wizard = wizard;
    let mut error_dialog = error_dialog;
    let mut status_note = status_note;
    let mut hub_object = hub_object;

    let settings_now = settings.read().clone();
    let wizard_now = wizard.read().clone();
    let current_language = language(&settings_now);
    let dark = is_dark_mode(&settings_now);

    let mut player_draft = use_signal(|| app_state_str(&settings_now, "preferredVideoPlayer"));
    let mut args_draft = use_signal(|| app_state_str(&settings_now, "videoPlayerArgs"));
    let mut extensions_draft = use_signal(|| app_state_str(&settings_now, "addtionalExtensions"));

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

    rsx! {
        div { style: "width: 100%; max-width: 640px; margin: 0 auto; text-align: left;",
            h2 { "設定" }
            if load_failed {
                div {
                    style: "border: 1px solid #b00020; padding: 12px; margin-bottom: 12px;",
                    p { "設定の読み込みに失敗したため、この画面から保存できません。" }
                    p { "{load_error}" }
                    p { "元の settings.json は上書きされません。設定ファイルを修復してからアプリを再起動してください。" }
                }
            }
            // Language (persisted only; translations land in Phase 3)
            div { style: "margin-bottom: 12px;",
                label { "言語 (language): " }
                select {
                    "aria-label": "language",
                    disabled: load_failed,
                    onchange: move |e: FormEvent| {
                        let code = e.value();
                        commit_edit(
                            &snap_lang, &state_lang, &mut settings,
                            &mut error_dialog, &mut status_note,
                            |s| set_app_state_str(s, "language", &code),
                        );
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
            div { style: "margin-bottom: 12px;",
                label {
                    input {
                        r#type: "checkbox",
                        "aria-label": "dark mode",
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
                    " ダークモード"
                }
            }
            // Wizard-default screenshot fields (same source the wizard seeds from)
            h3 { "新規ハブのデフォルト (撮影設定)" }
            div { style: "margin-bottom: 8px;",
                "スクリーンショットサイズ: "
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
            div { style: "margin-bottom: 8px;",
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
                    " 1本あたり "
                }
                input {
                    r#type: "number",
                    "aria-label": "ssConstant",
                    min: "3",
                    max: "30",
                    value: "{wizard_now.ss_constant}",
                    disabled: load_failed || !wizard_now.is_fixed_number_of_screenshots,
                    style: "width: 64px; margin: 0 4px;",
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
                " 枚"
            }
            div { style: "margin-bottom: 8px;",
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
                    " N分ごとに1枚: "
                }
                input {
                    r#type: "number",
                    "aria-label": "ssVariable",
                    min: "1",
                    max: "20",
                    value: "{wizard_now.ss_variable}",
                    disabled: load_failed || wizard_now.is_fixed_number_of_screenshots,
                    style: "width: 64px; margin: 0 4px;",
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
                " 分ごと"
            }
            div { style: "margin-bottom: 8px;",
                label {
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
                    " クリップを抽出する"
                }
            }
            div { style: "margin-bottom: 12px;",
                input {
                    r#type: "number",
                    "aria-label": "clipSnippets",
                    min: "3",
                    max: "15",
                    value: "{wizard_now.clip_snippets}",
                    disabled: load_failed || !wizard_now.extract_clips,
                    style: "width: 64px; margin: 0 4px;",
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
                " スニペット × "
                input {
                    r#type: "number",
                    "aria-label": "clipSnippetLength",
                    min: "1",
                    max: "5",
                    value: "{wizard_now.clip_snippet_length}",
                    disabled: load_failed || !wizard_now.extract_clips,
                    style: "width: 64px; margin: 0 4px;",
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
                " 秒、サイズ: "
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
            h3 { "動画プレーヤー" }
            div { style: "margin-bottom: 8px;",
                label { "優先プレーヤー: " }
                input {
                    r#type: "text",
                    "aria-label": "preferredVideoPlayer",
                    value: "{player_draft.read()}",
                    disabled: load_failed,
                    style: "width: 320px; padding: 4px;",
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
            div { style: "margin-bottom: 12px;",
                label { "プレーヤー引数: " }
                input {
                    r#type: "text",
                    "aria-label": "videoPlayerArgs",
                    value: "{args_draft.read()}",
                    disabled: load_failed,
                    style: "width: 320px; padding: 4px;",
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
            h3 { "追加の拡張子" }
            div { style: "margin-bottom: 12px;",
                input {
                    r#type: "text",
                    "aria-label": "addtionalExtensions",
                    placeholder: "mp4,mkv (カンマ区切り、英数字のみ)",
                    value: "{extensions_draft.read()}",
                    disabled: load_failed,
                    style: "width: 320px; padding: 4px;",
                    oninput: move |e: FormEvent| extensions_draft.set(e.value()),
                }
                button {
                    disabled: load_failed,
                    style: "padding: 4px 12px; margin-left: 8px;",
                    onclick: move |_| {
                        let value = extensions_draft.read().clone();
                        if !validate_additional_extensions(&value) {
                            error_dialog.set(Some(ErrorDialog {
                                title: "Error".to_string(),
                                content: "拡張子が不正です".to_string(),
                                details: "カンマ区切りで、英数字のみを使えます。".to_string(),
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
                    "拡張子を適用"
                }
            }
            // Read-only hub display + watch toggles (Tier B)
            h3 { "現在のハブ (読み取り専用表示)" }
            p { "screenshotSettings: {screenshot_settings_text}" }
            if dirs.is_empty() {
                p { "inputDirs: (ハブが開かれていません)" }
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
                            div { style: "margin-bottom: 6px;",
                                span { "{index}: {path} " }
                                span { if watch_now { "(監視中)" } else { "(監視なし)" } }
                                button {
                                    style: "padding: 4px 12px; margin-left: 8px;",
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
                                    if watch_now { "監視を停止" } else { "監視を開始" }
                                }
                            }
                        }
                    }
                }
            }
            // Deferred blocks (keys preserved untouched, see module docs):
            // face/photo settings, shortcuts, remote server, resetSettings,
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
}
