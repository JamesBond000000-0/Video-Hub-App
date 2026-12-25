//! New-hub wizard (Phase 2 Task 5): hub name, source/output folders,
//! screenshot/clip settings, and the import submit path.
//!
//! The payload sent to core `handlers::start_import` always carries
//! every field explicitly. Core falls back to `fixed=false` / `n=5`
//! when screenshot keys are absent, which differs from the Angular
//! wizard defaults below (`fixed=true` / `ssConstant=10`), so omitting
//! a key would silently change behavior.
//!
//! Defaults mirror the Angular wizard (`home.component.ts:263-276`);
//! when `settings.json` carries `wizardOptions`, those values seed
//! the wizard instead (per-field, with the Angular defaults filling
//! any missing field). Persisting edits back into
//! `settings.wizardOptions` is Task 6's save-on-change effect in
//! `app.rs` (any change to the wizard Signal is merged and saved);
//! this module only updates the wizard Signal.
//!
//! Submit replicates the (now-deleted) Tauri shell wrapper
//! (`src-tauri/src/ipc.rs` on the archive ref `archive-pre-evacuation-2026-12-25`
//! `start-the-import` arm + `with_error_dialog`/`show_error`):
//! core `start_import` emits a dialog itself only for the
//! hub-already-exists case (and returns `Ok`); every other error
//! propagates silently, so on `Err` this module emits
//! `show-msg-dialog` through the sink with the exact Tauri payload
//! shape `[system_message("error", "Error"),
//! "Could not create and import the new hub", error]` — exactly once.
//! The App event bridge routes that back into the error-dialog Signal.

use std::sync::Arc;

use dioxus::prelude::*;
use serde_json::{Value, json};
use vha_core::state::VhaState;

use crate::i18n::t;

/// Screenshot/clip height options offered by the Angular wizard.
pub const ALLOWED_HEIGHTS: [u64; 6] = [144, 216, 288, 360, 432, 504];

/// One wizard source folder (`selectedSourceFolder` entry). The
/// wizard UI edits index 0 only, as Angular does; additional restored
/// sources are preserved verbatim in the payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFolder {
    pub path: String,
    pub watch: bool,
}

/// Wizard form state. Field defaults are the Angular
/// `home.component.ts:263-276` defaults.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WizardOptions {
    pub future_hub_name: String,
    pub selected_output_folder: String,
    pub source_folders: Vec<SourceFolder>,
    pub is_fixed_number_of_screenshots: bool,
    pub ss_constant: u64,
    pub ss_variable: u64,
    pub screenshot_size_for_import: u64,
    pub extract_clips: bool,
    pub clip_snippets: u64,
    pub clip_snippet_length: u64,
    pub clip_height: u64,
}

impl Default for WizardOptions {
    fn default() -> Self {
        Self {
            future_hub_name: String::new(),
            selected_output_folder: String::new(),
            source_folders: vec![SourceFolder {
                path: String::new(),
                watch: false,
            }],
            is_fixed_number_of_screenshots: true,
            ss_constant: 10,
            ss_variable: 5,
            screenshot_size_for_import: 288,
            extract_clips: false,
            clip_snippets: 3,
            clip_snippet_length: 1,
            clip_height: 144,
        }
    }
}

pub fn clamp_ss_constant(value: u64) -> u64 {
    value.clamp(3, 30)
}

pub fn clamp_ss_variable(value: u64) -> u64 {
    value.clamp(1, 20)
}

pub fn clamp_clip_snippets(value: u64) -> u64 {
    value.clamp(3, 15)
}

pub fn clamp_clip_snippet_length(value: u64) -> u64 {
    value.clamp(1, 5)
}

/// Snap to an allowed height; unknown values fall back (288 for
/// screenshots, the caller-chosen default for clips).
pub fn snap_height(value: u64, fallback: u64) -> u64 {
    if ALLOWED_HEIGHTS.contains(&value) {
        value
    } else {
        fallback
    }
}

fn num_u64(value: &Value) -> Option<u64> {
    match value {
        Value::Number(n) => n.as_u64().or_else(|| n.as_f64().map(|f| f as u64)),
        Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

impl WizardOptions {
    /// Seed from the startup-loaded settings Signal: a present
    /// `wizardOptions` object overrides the Angular defaults field by
    /// field (missing fields keep the defaults). Angular replaces the
    /// whole object (`home.component.ts:881-883`), but per-field
    /// defaults keep a partial restored object from falling through
    /// to core's different fallbacks.
    pub fn from_settings(settings: &Value) -> Self {
        let mut opts = Self::default();
        let Some(restored) = settings.get("wizardOptions").filter(|v| v.is_object()) else {
            return opts;
        };
        if let Some(name) = restored.get("futureHubName").and_then(Value::as_str) {
            opts.future_hub_name = name.to_string();
        }
        if let Some(path) = restored.get("selectedOutputFolder").and_then(Value::as_str) {
            opts.selected_output_folder = path.to_string();
        }
        if let Some(sources) = restored
            .get("selectedSourceFolder")
            .and_then(Value::as_object)
        {
            let mut entries: Vec<(u64, SourceFolder)> = sources
                .iter()
                .filter_map(|(key, entry)| {
                    let index: u64 = key.parse().ok()?;
                    Some((
                        index,
                        SourceFolder {
                            path: entry
                                .get("path")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string(),
                            watch: entry
                                .get("watch")
                                .and_then(Value::as_bool)
                                .unwrap_or(false),
                        },
                    ))
                })
                .collect();
            if !entries.is_empty() {
                entries.sort_by_key(|(index, _)| *index);
                opts.source_folders = entries.into_iter().map(|(_, f)| f).collect();
            }
        }
        if let Some(fixed) = restored
            .get("isFixedNumberOfScreenshots")
            .and_then(Value::as_bool)
        {
            opts.is_fixed_number_of_screenshots = fixed;
        }
        if let Some(n) = restored.get("ssConstant").and_then(num_u64) {
            opts.ss_constant = clamp_ss_constant(n);
        }
        if let Some(n) = restored.get("ssVariable").and_then(num_u64) {
            opts.ss_variable = clamp_ss_variable(n);
        }
        if let Some(n) = restored.get("screenshotSizeForImport").and_then(num_u64) {
            opts.screenshot_size_for_import = snap_height(n, 288);
        }
        if let Some(v) = restored.get("extractClips").and_then(Value::as_bool) {
            opts.extract_clips = v;
        }
        if let Some(n) = restored.get("clipSnippets").and_then(num_u64) {
            opts.clip_snippets = clamp_clip_snippets(n);
        }
        if let Some(n) = restored.get("clipSnippetLength").and_then(num_u64) {
            opts.clip_snippet_length = clamp_clip_snippet_length(n);
        }
        if let Some(n) = restored.get("clipHeight").and_then(num_u64) {
            opts.clip_height = snap_height(n, 144);
        }
        opts
    }

    /// Path of source folder 0 (the one the wizard edits), or "".
    pub fn source_path(&self) -> &str {
        self.source_folders
            .first()
            .map(|source| source.path.as_str())
            .unwrap_or_default()
    }

    /// Angular `input-folder-chosen` handler
    /// (`home.component.ts:491-499`): choosing a source folder sets
    /// source[0].path and the output folder to the same path
    /// (unconditionally in the Angular source).
    pub fn apply_source_chosen(&mut self, path: String) {
        if self.source_folders.is_empty() {
            self.source_folders.push(SourceFolder {
                path: String::new(),
                watch: false,
            });
        }
        self.source_folders[0].path = path.clone();
        self.selected_output_folder = path;
    }

    /// The `start_import` args[0] wizard object. Every field is sent
    /// explicitly (see module docs); numeric ranges are clamped to
    /// the Angular wizard's min/max and heights snapped to the
    /// allowed select values. `clipSnippets` is sent even when
    /// `extractClips` is false — core forces it to 0 in that case.
    pub fn build_payload(&self) -> Value {
        let mut sources = serde_json::Map::new();
        if self.source_folders.is_empty() {
            sources.insert(
                "0".to_string(),
                json!({ "path": "", "watch": false }),
            );
        } else {
            for (index, source) in self.source_folders.iter().enumerate() {
                sources.insert(
                    index.to_string(),
                    json!({ "path": source.path, "watch": source.watch }),
                );
            }
        }
        json!({
            "futureHubName": self.future_hub_name,
            "selectedOutputFolder": self.selected_output_folder,
            "selectedSourceFolder": Value::Object(sources),
            "isFixedNumberOfScreenshots": self.is_fixed_number_of_screenshots,
            "ssConstant": clamp_ss_constant(self.ss_constant),
            "ssVariable": clamp_ss_variable(self.ss_variable),
            "screenshotSizeForImport": snap_height(self.screenshot_size_for_import, 288),
            "extractClips": self.extract_clips,
            "clipSnippets": clamp_clip_snippets(self.clip_snippets),
            "clipSnippetLength": clamp_clip_snippet_length(self.clip_snippet_length),
            "clipHeight": snap_height(self.clip_height, 144),
            "showWizard": false,
        })
    }
}

/// Hub-name input sanitizer: the Angular keypress filter
/// (`wizard.component.ts:45-57`) allows only `[A-Za-z0-9 ]`.
/// Applied on every input change so paste/type of other characters
/// is stripped immediately.
pub fn sanitize_hub_name(input: &str) -> String {
    input
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ')
        .collect()
}

/// Create-button gating, mirroring the Angular wizard's disabled
/// expression (name/source/output non-empty) plus the in-flight
/// import guard (`importStage !== 'done'`).
pub fn can_create(wizard: &WizardOptions, importing: bool) -> bool {
    !importing
        && !wizard.future_hub_name.is_empty()
        && !wizard.source_path().is_empty()
        && !wizard.selected_output_folder.is_empty()
}

/// Submit the wizard to core, replicating the (now-deleted) Tauri shell wrapper
/// (`src-tauri/src/ipc.rs` `start-the-import` + `with_error_dialog` on the archive ref):
/// on `Err`, emit `show-msg-dialog` via the sink with
/// `[state.system_message("error", "Error"),
/// "Could not create and import the new hub", error]` and return the
/// error. On `Ok` nothing extra is emitted here — core already
/// emitted either `final-object-returning` (success) or its own
/// hub-exists dialog + `please-fix-hub-name` (duplicate), so dialogs
/// stay exactly-once. The bridge routes both into Signals.
pub fn submit_import(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
    assets: &dyn vha_core::AssetAccess,
    wizard: &WizardOptions,
) -> Result<(), String> {
    match vha_core::handlers::start_import(
        state,
        sink,
        assets,
        vec![wizard.build_payload()],
    ) {
        Ok(()) => Ok(()),
        Err(error) => {
            sink.emit(
                "show-msg-dialog",
                vec![
                    Value::String(state.system_message("error", "Error")),
                    Value::String("Could not create and import the new hub".to_string()),
                    Value::String(error.clone()),
                ],
            );
            Err(error)
        }
    }
}

/// Cancel the running import/scan via core (the wizard's cancel
/// button; Angular `cancelCurrentImport`).
pub fn cancel_import(
    state: &Arc<VhaState>,
    sink: &Arc<dyn vha_core::EventSink>,
) -> Result<(), String> {
    vha_core::handlers::cancel_current_import(state, sink)
}

/// Parse a number-input value into a clamped u64, keeping `current`
/// when the text does not parse. Applied on change (commit, like
/// Angular's `(change)` handlers); plain input stores the parsed
/// value unclamped so mid-typing states are not fought, and the
/// payload builder clamps again as the final guarantee.
fn parse_clamped(text: &str, min: u64, max: u64, current: u64) -> u64 {
    text.trim()
        .parse::<f64>()
        .map(|v| (v as u64).clamp(min, max))
        .unwrap_or(current)
}

fn parse_count(text: &str, current: u64) -> u64 {
    text.trim()
        .parse::<f64>()
        .map(|v| v as u64)
        .unwrap_or(current)
}

/// Wizard screen. Edits go straight into the `wizard` Signal owned
/// by the App (Task 6's effect in `app.rs` persists them into
/// settings on change).
/// Folder selection uses the async rfd folder picker (its own
/// thread; see `folder_dialog_open` above); choosing a source also
/// fills the output folder (see `apply_source_chosen`).
#[component]
pub fn WizardView(
    wizard: Signal<WizardOptions>,
    importing: Signal<bool>,
    progress_text: String,
    on_create: EventHandler<()>,
    on_cancel: EventHandler<()>,
) -> Element {
    let opts = wizard.read().clone();
    // True while a folder picker is up (pickers run async off the UI
    // thread, like the header open-hub dialog in app.rs: a sync rfd
    // dialog's modal loop would dispatch queued tao events
    // reentrantly into Dioxus while this click holds the arena borrow).
    let mut folder_dialog_open = use_signal(|| false);
    let is_importing = *importing.read();
    let source_path = opts.source_path().to_string();
    let name_empty = opts.future_hub_name.is_empty();
    let source_empty = source_path.is_empty();
    let output_empty = opts.selected_output_folder.is_empty();
    let steps_ready = !name_empty && !source_empty && !output_empty;
    let create_enabled = can_create(&opts, is_importing);

    rsx! {
        div { class: "screen-narrow",
            h2 { {t("wizard.createHubTitle")} }
            // Step 1: hub name
            p { {t("wizard.stepHubName")} }
            input {
                r#type: "text",
                "aria-label": t("wizard.hubName"),
                placeholder: t("wizard.hubNamePlaceholder"),
                value: "{opts.future_hub_name}",
                class: "field",
                oninput: move |e: FormEvent| {
                    let clean = sanitize_hub_name(&e.value());
                    wizard.write().future_hub_name = clean;
                },
            }
            p { class: "meta", {t("wizard.hubNameHint")} }
            // Step 2: source folder
            p { {t("wizard.stepSourceFolder")} }
            div { class: "folder-row",
                button {
                    disabled: name_empty,
                    class: "btn",
                    onclick: move |_| {
                        if *folder_dialog_open.read() {
                            return;
                        }
                        folder_dialog_open.set(true);
                        spawn(async move {
                            let picked = rfd::AsyncFileDialog::new().pick_folder().await;
                            folder_dialog_open.set(false);
                            if let Some(handle) = picked {
                                wizard.write().apply_source_chosen(
                                    handle.path().to_string_lossy().to_string(),
                                );
                            }
                        });
                    },
                    if source_empty { {t("wizard.selectFolder")} } else { {t("wizard.changeFolder")} }
                }
                span { "{source_path}" }
            }
            // Step 3: output folder
            p { {t("wizard.stepOutputFolder")} }
            div { class: "folder-row",
                button {
                    disabled: name_empty || source_empty,
                    class: "btn",
                    onclick: move |_| {
                        if *folder_dialog_open.read() {
                            return;
                        }
                        folder_dialog_open.set(true);
                        spawn(async move {
                            let picked = rfd::AsyncFileDialog::new().pick_folder().await;
                            folder_dialog_open.set(false);
                            if let Some(handle) = picked {
                                wizard.write().selected_output_folder =
                                    handle.path().to_string_lossy().to_string();
                            }
                        });
                    },
                    if output_empty { {t("wizard.selectFolder")} } else { {t("wizard.changeFolder")} }
                }
                span { "{opts.selected_output_folder}" }
            }
            // Step 4: screenshot count + size
            p { {t("wizard.stepScreenshot")} }
            div {
                label {
                    input {
                        r#type: "radio",
                        name: "ss-num-selection",
                        checked: opts.is_fixed_number_of_screenshots,
                        disabled: !steps_ready,
                        onclick: move |_| wizard.write().is_fixed_number_of_screenshots = true,
                    }
                    " " {t("wizard.perVideo")} " "
                }
                input {
                    r#type: "number",
                    "aria-label": t("wizard.screenshotCountFixed"),
                    min: "3",
                    max: "30",
                    value: "{opts.ss_constant}",
                    disabled: !steps_ready || !opts.is_fixed_number_of_screenshots,
                    class: "field field--sm",
                    oninput: move |e: FormEvent| {
                        let mut w = wizard.write();
                        w.ss_constant = parse_count(&e.value(), w.ss_constant);
                    },
                    onchange: move |e: FormEvent| {
                        let mut w = wizard.write();
                        w.ss_constant = parse_clamped(&e.value(), 3, 30, w.ss_constant);
                    },
                }
                " " {t("wizard.shots")}
            }
            div {
                label {
                    input {
                        r#type: "radio",
                        name: "ss-num-selection",
                        checked: !opts.is_fixed_number_of_screenshots,
                        disabled: !steps_ready,
                        onclick: move |_| wizard.write().is_fixed_number_of_screenshots = false,
                    }
                    " " {t("wizard.everyNMinutes")} " "
                }
                input {
                    r#type: "number",
                    "aria-label": t("wizard.screenshotIntervalMinutes"),
                    min: "1",
                    max: "20",
                    value: "{opts.ss_variable}",
                    disabled: !steps_ready || opts.is_fixed_number_of_screenshots,
                    class: "field field--sm",
                    oninput: move |e: FormEvent| {
                        let mut w = wizard.write();
                        w.ss_variable = parse_count(&e.value(), w.ss_variable);
                    },
                    onchange: move |e: FormEvent| {
                        let mut w = wizard.write();
                        w.ss_variable = parse_clamped(&e.value(), 1, 20, w.ss_variable);
                    },
                }
                " " {t("wizard.everyMinutes")}
            }
            div { class: "wizard-row",
                {t("wizard.size")} " "
                select {
                    "aria-label": t("wizard.screenshotSize"),
                    disabled: !steps_ready,
                    onchange: move |e: FormEvent| {
                        if let Ok(n) = e.value().parse::<u64>() {
                            wizard.write().screenshot_size_for_import = snap_height(n, 288);
                        }
                    },
                    for h in ALLOWED_HEIGHTS {
                        option {
                            value: "{h}",
                            selected: opts.screenshot_size_for_import == h,
                            "{h}px"
                        }
                    }
                }
            }
            // Step 5: clips
            p { {t("wizard.stepClips")} }
            div {
                label {
                    input {
                        r#type: "checkbox",
                        checked: opts.extract_clips,
                        disabled: !steps_ready,
                        onclick: move |_| {
                            let mut w = wizard.write();
                            w.extract_clips = !w.extract_clips;
                        },
                    }
                    " " {t("wizard.extractClips")}
                }
            }
            div { class: "wizard-row",
                input {
                    r#type: "number",
                    "aria-label": t("wizard.clipSnippetCount"),
                    min: "3",
                    max: "15",
                    value: "{opts.clip_snippets}",
                    disabled: !steps_ready || !opts.extract_clips,
                    class: "field field--sm",
                    oninput: move |e: FormEvent| {
                        let mut w = wizard.write();
                        w.clip_snippets = parse_count(&e.value(), w.clip_snippets);
                    },
                    onchange: move |e: FormEvent| {
                        let mut w = wizard.write();
                        w.clip_snippets = parse_clamped(&e.value(), 3, 15, w.clip_snippets);
                    },
                }
                " " {t("wizard.snippetsTimes")} " "
                input {
                    r#type: "number",
                    "aria-label": t("wizard.snippetLengthSeconds"),
                    min: "1",
                    max: "5",
                    value: "{opts.clip_snippet_length}",
                    disabled: !steps_ready || !opts.extract_clips,
                    class: "field field--sm",
                    oninput: move |e: FormEvent| {
                        let mut w = wizard.write();
                        w.clip_snippet_length = parse_count(&e.value(), w.clip_snippet_length);
                    },
                    onchange: move |e: FormEvent| {
                        let mut w = wizard.write();
                        w.clip_snippet_length = parse_clamped(&e.value(), 1, 5, w.clip_snippet_length);
                    },
                }
                " " {t("wizard.secondsSize")} " "
                select {
                    "aria-label": t("wizard.clipSize"),
                    disabled: !opts.extract_clips,
                    onchange: move |e: FormEvent| {
                        if let Ok(n) = e.value().parse::<u64>() {
                            wizard.write().clip_height = snap_height(n, 144);
                        }
                    },
                    for h in ALLOWED_HEIGHTS {
                        option {
                            value: "{h}",
                            selected: opts.clip_height == h,
                            "{h}px"
                        }
                    }
                }
            }
            // Step 6: create / cancel
            div { class: "wizard-actions",
                button {
                    disabled: !create_enabled,
                    class: "btn btn-primary",
                    onclick: move |_| on_create.call(()),
                    {t("wizard.createHub")}
                }
                if is_importing {
                    button {
                        class: "btn",
                        onclick: move |_| on_cancel.call(()),
                        {t("wizard.cancelImport")}
                    }
                }
            }
            if is_importing || !progress_text.is_empty() {
                p { class: "meta", "{progress_text}" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sink::ChannelSink;
    use std::sync::Arc;
    use tokio::sync::mpsc;

    fn drain(rx: &mut mpsc::UnboundedReceiver<crate::sink::EventMessage>) -> Vec<crate::sink::EventMessage> {
        let mut events = Vec::new();
        while let Ok(event) = rx.try_recv() {
            events.push(event);
        }
        events
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir()
            .join("opencode")
            .join(format!("vha-desktop-wizard-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_match_angular_wizard() {
        let opts = WizardOptions::default();
        assert_eq!(opts.future_hub_name, "");
        assert_eq!(opts.selected_output_folder, "");
        assert_eq!(opts.source_path(), "");
        assert_eq!(opts.source_folders.len(), 1);
        assert!(!opts.source_folders[0].watch);
        assert!(opts.is_fixed_number_of_screenshots);
        assert_eq!(opts.ss_constant, 10);
        assert_eq!(opts.ss_variable, 5);
        assert_eq!(opts.screenshot_size_for_import, 288);
        assert!(!opts.extract_clips);
        assert_eq!(opts.clip_snippets, 3);
        assert_eq!(opts.clip_snippet_length, 1);
        assert_eq!(opts.clip_height, 144);
    }

    #[test]
    fn payload_sends_every_field_explicitly_fixed() {
        let payload = WizardOptions::default().build_payload();
        // Core reads these keys; none may be omitted.
        for key in [
            "futureHubName",
            "selectedOutputFolder",
            "selectedSourceFolder",
            "isFixedNumberOfScreenshots",
            "ssConstant",
            "ssVariable",
            "screenshotSizeForImport",
            "extractClips",
            "clipSnippets",
            "clipSnippetLength",
            "clipHeight",
        ] {
            assert!(payload.get(key).is_some(), "missing payload key {key}");
        }
        assert_eq!(payload["isFixedNumberOfScreenshots"], json!(true));
        assert_eq!(payload["ssConstant"], json!(10));
        assert_eq!(payload["ssVariable"], json!(5));
        assert_eq!(payload["screenshotSizeForImport"], json!(288));
        // Source shape: JSON object {"0": {"path": ..., "watch": false}}.
        assert_eq!(
            payload["selectedSourceFolder"],
            json!({ "0": { "path": "", "watch": false } })
        );
    }

    #[test]
    fn payload_variable_mode_carries_both_counts() {
        let mut opts = WizardOptions::default();
        opts.is_fixed_number_of_screenshots = false;
        let payload = opts.build_payload();
        // Core picks ssVariable when not fixed; ssConstant still sent.
        assert_eq!(payload["isFixedNumberOfScreenshots"], json!(false));
        assert_eq!(payload["ssConstant"], json!(10));
        assert_eq!(payload["ssVariable"], json!(5));
    }

    #[test]
    fn payload_extract_clips_false_still_sends_clip_fields() {
        let mut opts = WizardOptions::default();
        assert!(!opts.extract_clips);
        opts.clip_snippets = 7;
        opts.clip_snippet_length = 3;
        opts.clip_height = 216;
        let payload = opts.build_payload();
        // UI values are sent verbatim; core forces clipSnippets to 0
        // when extractClips is false (screenshot_settings_from_wizard).
        assert_eq!(payload["extractClips"], json!(false));
        assert_eq!(payload["clipSnippets"], json!(7));
        assert_eq!(payload["clipSnippetLength"], json!(3));
        assert_eq!(payload["clipHeight"], json!(216));
    }

    #[test]
    fn payload_clamps_ranges_and_snaps_heights() {
        let mut opts = WizardOptions::default();
        opts.ss_constant = 999;
        opts.ss_variable = 0;
        opts.clip_snippets = 99;
        opts.clip_snippet_length = 0;
        opts.screenshot_size_for_import = 999;
        opts.clip_height = 123;
        let payload = opts.build_payload();
        assert_eq!(payload["ssConstant"], json!(30));
        assert_eq!(payload["ssVariable"], json!(1));
        assert_eq!(payload["clipSnippets"], json!(15));
        assert_eq!(payload["clipSnippetLength"], json!(1));
        assert_eq!(payload["screenshotSizeForImport"], json!(288));
        assert_eq!(payload["clipHeight"], json!(144));

        let mut opts = WizardOptions::default();
        opts.ss_constant = 3;
        opts.ss_variable = 20;
        opts.clip_snippets = 3;
        opts.clip_snippet_length = 5;
        opts.screenshot_size_for_import = 504;
        opts.clip_height = 432;
        let payload = opts.build_payload();
        assert_eq!(payload["ssConstant"], json!(3));
        assert_eq!(payload["ssVariable"], json!(20));
        assert_eq!(payload["screenshotSizeForImport"], json!(504));
        assert_eq!(payload["clipHeight"], json!(432));
    }

    #[test]
    fn sanitize_keeps_only_ascii_alphanumeric_and_space() {
        assert_eq!(sanitize_hub_name("My Hub 2"), "My Hub 2");
        assert_eq!(sanitize_hub_name("a/b\\c.d:e"), "abcde");
        assert_eq!(sanitize_hub_name("日本語hub!"), "hub");
        assert_eq!(sanitize_hub_name(""), "");
        assert_eq!(sanitize_hub_name("  spaced  "), "  spaced  ");
    }

    #[test]
    fn can_create_gating() {
        let mut opts = WizardOptions::default();
        assert!(!can_create(&opts, false)); // everything empty
        opts.future_hub_name = "demo".to_string();
        assert!(!can_create(&opts, false)); // no source/output
        opts.apply_source_chosen("C:\\videos".to_string());
        assert!(can_create(&opts, false));
        assert!(!can_create(&opts, true)); // importing blocks
        opts.future_hub_name = String::new();
        assert!(!can_create(&opts, false));
    }

    #[test]
    fn apply_source_chosen_prefills_output() {
        // Angular input-folder-chosen (home.component.ts:491-499):
        // source[0].path and selectedOutputFolder both take the path.
        let mut opts = WizardOptions::default();
        opts.apply_source_chosen("C:\\videos".to_string());
        assert_eq!(opts.source_path(), "C:\\videos");
        assert_eq!(opts.selected_output_folder, "C:\\videos");
    }

    #[test]
    fn from_settings_without_wizard_options_uses_defaults() {
        assert_eq!(WizardOptions::from_settings(&json!({})), WizardOptions::default());
        assert_eq!(
            WizardOptions::from_settings(&json!({ "wizardOptions": 42 })),
            WizardOptions::default()
        );
    }

    #[test]
    fn from_settings_restored_wizard_options_seed_fields() {
        let settings = json!({
            "wizardOptions": {
                "futureHubName": "restored hub",
                "selectedOutputFolder": "D:\\hubs",
                "selectedSourceFolder": {
                    "0": { "path": "C:\\videos", "watch": true },
                    "1": { "path": "E:\\more", "watch": false }
                },
                "isFixedNumberOfScreenshots": false,
                "ssConstant": 12,
                "ssVariable": 7,
                "screenshotSizeForImport": 360,
                "extractClips": true,
                "clipSnippets": 9,
                "clipSnippetLength": 4,
                "clipHeight": 216
            }
        });
        let opts = WizardOptions::from_settings(&settings);
        assert_eq!(opts.future_hub_name, "restored hub");
        assert_eq!(opts.selected_output_folder, "D:\\hubs");
        assert_eq!(opts.source_folders.len(), 2);
        assert_eq!(opts.source_path(), "C:\\videos");
        assert!(opts.source_folders[0].watch);
        assert_eq!(opts.source_folders[1].path, "E:\\more");
        assert!(!opts.is_fixed_number_of_screenshots);
        assert_eq!(opts.ss_constant, 12);
        assert_eq!(opts.ss_variable, 7);
        assert_eq!(opts.screenshot_size_for_import, 360);
        assert!(opts.extract_clips);
        assert_eq!(opts.clip_snippets, 9);
        assert_eq!(opts.clip_snippet_length, 4);
        assert_eq!(opts.clip_height, 216);
        // Restored sources survive into the payload object shape.
        let payload = opts.build_payload();
        assert_eq!(payload["selectedSourceFolder"]["0"]["path"], json!("C:\\videos"));
        assert_eq!(payload["selectedSourceFolder"]["0"]["watch"], json!(true));
        assert_eq!(payload["selectedSourceFolder"]["1"]["path"], json!("E:\\more"));
    }

    #[test]
    fn from_settings_partial_wizard_options_fill_defaults() {
        let settings = json!({ "wizardOptions": { "futureHubName": "only name" } });
        let opts = WizardOptions::from_settings(&settings);
        assert_eq!(opts.future_hub_name, "only name");
        // Missing fields keep Angular defaults (not core fallbacks).
        assert!(opts.is_fixed_number_of_screenshots);
        assert_eq!(opts.ss_constant, 10);
        assert_eq!(opts.source_path(), "");
    }

    #[test]
    fn submit_invalid_name_emits_one_tauri_wrapper_dialog_and_errors() {
        let dir = temp_dir("invalid-name");
        let state = Arc::new(VhaState::new().expect("state"));
        let (tx, mut rx) = mpsc::unbounded_channel();
        let sink: Arc<dyn vha_core::EventSink> = Arc::new(ChannelSink::new(tx));
        let assets = crate::sink::NoopAssetAccess;

        let mut opts = WizardOptions::default();
        opts.future_hub_name = "bad/name".to_string();
        opts.selected_output_folder = dir.to_string_lossy().to_string();
        opts.source_folders[0].path = dir.to_string_lossy().to_string();

        let result = submit_import(&state, &sink, &assets, &opts);
        assert_eq!(result, Err("Hub has an invalid hubName".to_string()));

        let events = drain(&mut rx);
        let dialogs: Vec<_> = events
            .iter()
            .filter(|(channel, _)| channel == "show-msg-dialog")
            .collect();
        assert_eq!(dialogs.len(), 1, "events: {events:?}");
        // Exact Tauri wrapper payload: [error title, content, details].
        assert_eq!(dialogs[0].1[0], json!("Error"));
        assert_eq!(dialogs[0].1[1], json!("Could not create and import the new hub"));
        assert_eq!(dialogs[0].1[2], json!("Hub has an invalid hubName"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn submit_duplicate_name_core_dialogs_once_and_keeps_existing_file() {
        let dir = temp_dir("duplicate");
        let hub_path = dir.join("demo.vha2");
        std::fs::write(&hub_path, b"keep me").unwrap();

        let state = Arc::new(VhaState::new().expect("state"));
        let (tx, mut rx) = mpsc::unbounded_channel();
        let sink: Arc<dyn vha_core::EventSink> = Arc::new(ChannelSink::new(tx));
        let assets = crate::sink::NoopAssetAccess;

        let mut opts = WizardOptions::default();
        opts.future_hub_name = "demo".to_string();
        opts.selected_output_folder = dir.to_string_lossy().to_string();
        opts.source_folders[0].path = dir.to_string_lossy().to_string();

        // Core returns Ok after its own dialog + please-fix-hub-name;
        // the wrapper must NOT add a second dialog.
        let result = submit_import(&state, &sink, &assets, &opts);
        assert_eq!(result, Ok(()));

        let events = drain(&mut rx);
        let dialogs: Vec<_> = events
            .iter()
            .filter(|(channel, _)| channel == "show-msg-dialog")
            .collect();
        assert_eq!(dialogs.len(), 1, "events: {events:?}");
        assert_eq!(dialogs[0].1[0], json!("Error"));
        // Core resolves these through state.system_message, whose
        // embedded en.json SYSTEM strings win over the fallbacks.
        assert_eq!(dialogs[0].1[1], json!("Hub already exists with this name"));
        assert_eq!(dialogs[0].1[2], json!("Please change the hub name above"));
        assert!(
            events.iter().any(|(channel, _)| channel == "please-fix-hub-name"),
            "events: {events:?}"
        );
        assert_eq!(std::fs::read(&hub_path).unwrap(), b"keep me");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
