use std::sync::Arc;

use dioxus::prelude::*;
use serde_json::{json, Value};

use crate::app::ErrorDialog;
use crate::close_state::{save_hub_object, set_input_dir_watch};
use crate::i18n::{t, t_args};
use crate::wizard::{
    clamp_clip_snippet_length, clamp_clip_snippets, clamp_ss_constant, clamp_ss_variable,
    snap_height, WizardOptions,
};

use super::commit::{
    commit_edit, commit_face_edit, commit_photo_edit, commit_query_toggle, commit_session_mappings,
    commit_show_persons_sidebar, commit_tag_toggle, commit_wizard_edit, pick_folder_into,
    report_save_failure, QueryClear,
};
use super::model::*;
use super::{SharedSnapshot, SharedState};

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
    let dirs = hub_now.as_ref().map(input_dir_rows).unwrap_or_default();

    // --- Face settings section state (Phase 3 Slice 2, Task 6) ---
    // Current values read from core state (seeded from the hub
    // object at hub open, updated by every `face_settings_updated`),
    // defaults-filled for display. Model status / download progress
    // / slim index come from the App-owned Signals (Null = unknown).
    let face_now =
        crate::persons::with_face_defaults(&state.0.face_settings().unwrap_or(Value::Null));
    let face_bool = |key: &str| face_now.get(key).and_then(Value::as_bool).unwrap_or(false);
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
    let query_toggle_rows: Vec<(&'static str, &'static str, bool, QueryClear)> = QUERY_TOGGLE_SPECS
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
                        file.get("present")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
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
    let face_mismatch = face_index_now.get("modelMismatch").and_then(Value::as_bool) == Some(true);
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
    let mut download_last_terminal = use_signal(|| None::<(String, String, u64, u64, String)>);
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
    let semantic_ready_now =
        !semantic_files_now.is_empty() && semantic_files_now.iter().all(|(_, present)| *present);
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
    use std::sync::Mutex;

    use vha_core::state::VhaState;

    use crate::close_state::CloseSnapshot;

    use super::*;
    use serde_json::json;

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
        let state = use_hook(|| SharedState(Arc::new(VhaState::new().expect("test state"))));
        let snapshot =
            use_hook(|| SharedSnapshot(Arc::new(Mutex::new(CloseSnapshot::new(json!({}), false)))));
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
