//! Export and transcription UI helpers: subtitle/transcript machinery,
//! contact-sheet sources and the playlist NLE export formats.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use dioxus::prelude::*;
use serde_json::Value;

use crate::export::nle::{edl_contents, final_cut_xml, mpv_edl, playlist_csv};
use crate::i18n::{t, t_args};
use crate::playlists::{PlaylistItem, resolve_durations};

use super::playlists_panel::hub_asset_folder;
use super::{GridItem, full_path_for};

/// One `transcription-progress` payload: the item being processed
/// (`done` is its 0-based queue position) out of `total`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TranscriptionProgress {
    pub done: u64,
    pub total: u64,
    pub file_name: String,
}

/// Header progress label for a transcription run
/// (`文字起こし 2/5: clip.mp4`).
pub(crate) fn transcription_progress_text(progress: &TranscriptionProgress) -> String {
    let current = (progress.done + 1).min(progress.total.max(1));
    let current = current.to_string();
    let total = progress.total.to_string();
    if progress.file_name.is_empty() {
        t_args(
            "home.transcription.progress",
            &[("current", &current), ("total", &total)],
        )
    } else {
        t_args(
            "home.transcription.progressFile",
            &[
                ("current", &current),
                ("total", &total),
                ("file", &progress.file_name),
            ],
        )
    }
}

/// Progress after one queued item finished (done or error): the run
/// row clears once every queued item is accounted for, otherwise it
/// stays for the remaining items.
pub(crate) fn transcription_item_finished(
    progress: &Option<TranscriptionProgress>,
) -> Option<TranscriptionProgress> {
    match progress {
        Some(progress) if progress.done + 1 >= progress.total => None,
        other => other.clone(),
    }
}

/// One transcription-queue event that moves the header progress row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum TranscriptionEvent {
    /// `transcription-progress`: the item at `done` is starting.
    Started {
        done: u64,
        total: u64,
        file_name: String,
    },
    /// `transcription-done`: the current item finished and its sidecar
    /// was saved.
    ItemDone,
    /// `transcription-error`: one item failed, or the whole run aborted
    /// when `hash` is empty (cancel or hub switch).
    Error { hash: String },
}

/// Apply one queue event to the progress row. An abort clears the row
/// because no item owns it; an item error is accounted exactly like a
/// finished item, so the row only clears after the last one.
pub(crate) fn transcription_event_applied(
    progress: &Option<TranscriptionProgress>,
    event: &TranscriptionEvent,
) -> Option<TranscriptionProgress> {
    match event {
        TranscriptionEvent::Started {
            done,
            total,
            file_name,
        } => Some(TranscriptionProgress {
            done: *done,
            total: *total,
            file_name: file_name.clone(),
        }),
        TranscriptionEvent::ItemDone => transcription_item_finished(progress),
        TranscriptionEvent::Error { hash } if hash.is_empty() => None,
        TranscriptionEvent::Error { .. } => transcription_item_finished(progress),
    }
}

/// Engine-cache lifecycle behind the transcription toolbar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum EngineLoadState {
    /// No engine cached and no load running.
    #[default]
    Idle,
    /// The weights are loading on a background thread.
    Loading,
    /// The engine is cached; runs start directly.
    Ready,
    /// The last load failed; the next click retries.
    Failed,
}

/// What a toolbar click does in the current engine state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EngineClick {
    /// No engine yet: start the background load.
    Load,
    /// The engine is cached: start the queued run.
    Run,
    /// A load is already in flight: show a note instead of loading
    /// the weights twice.
    AlreadyLoading,
}

/// One toolbar click: the engine state after it and what the click
/// does. `Loading` is sticky, so a double click never starts a second
/// load.
pub(crate) fn engine_click(state: EngineLoadState) -> (EngineLoadState, EngineClick) {
    match state {
        EngineLoadState::Idle | EngineLoadState::Failed => {
            (EngineLoadState::Loading, EngineClick::Load)
        }
        EngineLoadState::Loading => (EngineLoadState::Loading, EngineClick::AlreadyLoading),
        EngineLoadState::Ready => (EngineLoadState::Ready, EngineClick::Run),
    }
}

/// The background load reported back: success makes the engine
/// `Ready`, failure `Failed` so the next click retries.
pub(crate) fn engine_load_finished(state: EngineLoadState, loaded: bool) -> EngineLoadState {
    match (state, loaded) {
        (EngineLoadState::Loading, true) => EngineLoadState::Ready,
        (EngineLoadState::Loading, false) => EngineLoadState::Failed,
        (EngineLoadState::Idle, _) => EngineLoadState::Idle,
        (EngineLoadState::Ready, _) => EngineLoadState::Ready,
        (EngineLoadState::Failed, _) => EngineLoadState::Failed,
    }
}

/// Queue for the toolbar transcription button: `(hash, full media
/// path)` for the batch selection when non-empty, else every filtered
/// item in display order. Photos, items with an unknown source and
/// repeated hashes are skipped.
pub(super) fn transcription_queue(
    items: &[GridItem],
    display_indices: &[usize],
    selection: &std::collections::HashSet<usize>,
    hub_object: &Value,
) -> Vec<(String, PathBuf)> {
    let mut targets: Vec<usize> = if selection.is_empty() {
        display_indices.to_vec()
    } else {
        selection.iter().copied().collect()
    };
    targets.sort_unstable();
    targets.dedup();
    // Index the items once: the per-target lookup below must not scan
    // the whole list for every target (O(n²) on a big hub).
    let by_index: std::collections::HashMap<usize, &GridItem> =
        items.iter().map(|item| (item.index, item)).collect();
    let mut seen_hashes = std::collections::HashSet::new();
    let mut queue = Vec::new();
    for index in targets {
        let Some(item) = by_index.get(&index).copied() else {
            continue;
        };
        if item.is_photo || !seen_hashes.insert(item.hash.clone()) {
            continue;
        }
        let Some(path) = full_path_for(hub_object, item) else {
            continue;
        };
        queue.push((item.hash.clone(), path));
    }
    queue
}

/// Search index for the open hub: hash -> lowercased transcript full
/// text (core `build_index` over the hub asset folder). A hub whose
/// folder cannot be determined yields an empty index; read errors are
/// returned for the caller to surface.
pub(crate) fn transcript_index_for(
    hub_path: &str,
    hub_object: &Value,
) -> Result<std::collections::HashMap<String, String>, String> {
    match hub_asset_folder(hub_path, hub_object) {
        Some(asset_folder) => vha_core::transcript::build_index(&asset_folder),
        None => Ok(std::collections::HashMap::new()),
    }
}

/// Refresh one hash's entry after its transcription finished: reload
/// the sidecar and insert its lowercased text, or drop the entry when
/// the sidecar is gone. An unreadable sidecar or an unknown hub folder
/// leaves the index unchanged.
pub(crate) fn refresh_transcript_index(
    index: &mut std::collections::HashMap<String, String>,
    hub_path: &str,
    hub_object: &Value,
    hash: &str,
) {
    let Some(asset_folder) = hub_asset_folder(hub_path, hub_object) else {
        return;
    };
    match vha_core::transcript::load_transcript(&asset_folder, hash) {
        Ok(Some(transcript)) => {
            index.insert(hash.to_string(), transcript.full_text().to_lowercase());
        }
        Ok(None) => {
            index.remove(hash);
        }
        Err(_) => {}
    }
}

/// One video queued for a subtitle export: the transcript sidecar
/// hash and the video file name the subtitle file name derives from.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SubtitleTarget {
    pub hash: String,
    pub file_name: String,
}

/// Subtitle sidecar formats offered by the toolbar export buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SubtitleFormat {
    Srt,
    Vtt,
}

impl SubtitleFormat {
    /// File extension of the sidecar.
    fn extension(self) -> &'static str {
        match self {
            SubtitleFormat::Srt => "srt",
            SubtitleFormat::Vtt => "vtt",
        }
    }

    /// Display label for buttons and status notes.
    fn label(self) -> &'static str {
        match self {
            SubtitleFormat::Srt => "SRT",
            SubtitleFormat::Vtt => "VTT",
        }
    }

    /// The formatted subtitle document for one transcript.
    fn contents(self, transcript: &vha_core::transcript::TranscriptFile) -> String {
        match self {
            SubtitleFormat::Srt => vha_core::subtitles::srt_contents(transcript),
            SubtitleFormat::Vtt => vha_core::subtitles::vtt_contents(transcript),
        }
    }
}

/// Subtitle-export targets: the batch selection when non-empty, else
/// every filtered item in display order. Photos, hashless items and
/// items without a file name are skipped; an unknown hub index is
/// ignored.
pub(super) fn subtitle_targets(
    items: &[GridItem],
    display_indices: &[usize],
    selection: &std::collections::HashSet<usize>,
) -> Vec<SubtitleTarget> {
    let mut indices: Vec<usize> = if selection.is_empty() {
        display_indices.to_vec()
    } else {
        selection.iter().copied().collect()
    };
    indices.sort_unstable();
    indices.dedup();
    indices
        .into_iter()
        .filter_map(|index| items.iter().find(|item| item.index == index))
        .filter(|item| !item.is_photo && !item.hash.is_empty() && !item.file_name.is_empty())
        .map(|item| SubtitleTarget {
            hash: item.hash.clone(),
            file_name: item.file_name.clone(),
        })
        .collect()
}

/// Subtitle sidecar name for one video: its file stem plus the format
/// extension (`clip.mp4` -> `clip.srt`; a name without an extension is
/// kept whole). `disambiguator` is appended before the extension when
/// another target would write the same name (`clip - 1a2b3c4d.srt`).
pub(super) fn subtitle_file_name(
    video_file_name: &str,
    extension: &str,
    disambiguator: Option<&str>,
) -> String {
    let stem = Path::new(video_file_name)
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| video_file_name.to_string());
    match disambiguator {
        Some(token) if !token.is_empty() => format!("{stem} - {token}.{extension}"),
        _ => format!("{stem}.{extension}"),
    }
}

/// Subtitle sidecar names for a batch, one per target in order: the
/// plain name unless two targets share the same base name (compared
/// case-insensitively, like Windows folders), in which case the first
/// eight characters of the target hash disambiguate them.
pub(super) fn subtitle_file_names(targets: &[SubtitleTarget], extension: &str) -> Vec<String> {
    let mut counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for target in targets {
        *counts
            .entry(subtitle_file_name(&target.file_name, extension, None).to_lowercase())
            .or_insert(0) += 1;
    }
    targets
        .iter()
        .map(|target| {
            let plain = subtitle_file_name(&target.file_name, extension, None);
            if counts.get(&plain.to_lowercase()).copied().unwrap_or(0) > 1 {
                let token: String = target.hash.chars().take(8).collect();
                subtitle_file_name(&target.file_name, extension, Some(&token))
            } else {
                plain
            }
        })
        .collect()
}

/// Write one subtitle sidecar per target under `root`, reading each
/// transcript from the hub asset folder. Videos without a readable
/// transcript are skipped and counted; a write error aborts with the
/// failing path. Returns `(written, skipped)`.
pub(super) fn export_subtitles(
    root: &Path,
    asset_folder: &Path,
    targets: &[SubtitleTarget],
    format: SubtitleFormat,
) -> Result<(usize, usize), String> {
    let mut written = 0;
    let mut skipped = 0;
    let names = subtitle_file_names(targets, format.extension());
    for (target, name) in targets.iter().zip(names) {
        let transcript = match vha_core::transcript::load_transcript(asset_folder, &target.hash) {
            Ok(Some(transcript)) => transcript,
            _ => {
                skipped += 1;
                continue;
            }
        };
        let path = root.join(name);
        std::fs::write(&path, format.contents(&transcript).as_bytes())
            .map_err(|error| format!("{}: {error}", path.display()))?;
        written += 1;
    }
    Ok((written, skipped))
}

/// Status line for a finished subtitle export.
pub(super) fn subtitle_export_note(format: SubtitleFormat, written: usize, skipped: usize) -> String {
    let label = format.label();
    if written == 0 {
        t_args("home.subtitles.none", &[("format", label)])
    } else if skipped > 0 {
        t_args(
            "home.subtitles.exportedSkipped",
            &[
                ("format", label),
                ("written", &written.to_string()),
                ("skipped", &skipped.to_string()),
            ],
        )
    } else {
        t_args(
            "home.subtitles.exported",
            &[("format", label), ("written", &written.to_string())],
        )
    }
}

/// Start one subtitle export from the toolbar: open the async folder
/// picker (guarded so one dialog is up at a time), then write one
/// sidecar per target below the picked folder on a background thread.
/// The hub value and path are snapshotted before the dialog, so an
/// export that outlives a hub switch keeps reading the hub it was
/// started for instead of the newly opened one. A cancelled dialog does
/// nothing; the outcome lands in the status note.
pub(super) fn start_subtitle_export(
    format: SubtitleFormat,
    hub: Value,
    hub_path: Signal<String>,
    items: Vec<GridItem>,
    display_indices: Arc<Vec<usize>>,
    selection: Signal<std::collections::HashSet<usize>>,
    mut dialog_open: Signal<bool>,
    mut note: Signal<String>,
) {
    if *dialog_open.read() {
        return;
    }
    dialog_open.set(true);
    let targets = subtitle_targets(&items, &display_indices, &selection.read());
    // Read the path now, together with the hub value: reading it after
    // the dialog could pair the new hub's path with the old snapshot.
    let hub_path = hub_path.read().clone();
    spawn(async move {
        let picked = rfd::AsyncFileDialog::new().pick_folder().await;
        dialog_open.set(false);
        let Some(handle) = picked else {
            return;
        };
        let root = handle.path().to_path_buf();
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let note_text = match hub_asset_folder(&hub_path, &hub) {
                None => t("home.subtitles.noAssetFolder"),
                Some(asset_folder) => {
                    if targets.is_empty() {
                        t("home.subtitles.noTargets")
                    } else {
                        match export_subtitles(&root, &asset_folder, &targets, format) {
                            Ok((written, skipped)) => {
                                subtitle_export_note(format, written, skipped)
                            }
                            Err(error) => t_args(
                                "home.subtitles.exportFailed",
                                &[("format", format.label()), ("error", &error)],
                            ),
                        }
                    }
                }
            };
            let _ = tx.send(note_text);
        });
        if let Ok(note_text) = rx.await {
            note.set(note_text);
        }
    });
}

/// Reveal a file in the OS file manager (the context menu's
/// エクスプローラーで表示): Windows selects the file in Explorer,
/// macOS reveals it in Finder, other platforms open its folder.
/// Best effort - a failed spawn has no UI surface here.
pub(super) fn reveal_in_file_manager(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // `/select,"<path>"` must reach Explorer as one raw argument:
        // the default arg quoting would wrap the leading `/select,`
        // too and Explorer would treat the whole thing as a path.
        let _ = std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn();
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let folder = path.parent().unwrap_or(path);
        let _ = std::process::Command::new("xdg-open").arg(folder).spawn();
    }
}

/// Upper bound on the tiles a contact sheet lays out: all tiles and the
/// composed sheet are held in memory at once, so a huge hub would
/// otherwise load hundreds of thumbnails into one giant image.
pub(super) const CONTACT_SHEET_MAX_TILES: usize = 200;

/// The first [`CONTACT_SHEET_MAX_TILES`] sources for the sheet, plus
/// whether the list was cut (the status line then says only the first N
/// are shown).
pub(super) fn contact_sheet_batch(sources: &[PathBuf]) -> (&[PathBuf], bool) {
    let truncated = sources.len() > CONTACT_SHEET_MAX_TILES;
    (
        &sources[..sources.len().min(CONTACT_SHEET_MAX_TILES)],
        truncated,
    )
}

/// Thumbnail files for the contact sheet, in display order:
/// `<asset_folder>/thumbnails/<hash>.jpg` for every display index that
/// still maps to a grid item (photos included; `items` is the
/// `map_images` output, so deleted/hashless entries are already gone).
pub(super) fn contact_sheet_sources(
    items: &[GridItem],
    display: &[usize],
    asset_folder: &Path,
) -> Vec<PathBuf> {
    let by_index: std::collections::HashMap<usize, &GridItem> =
        items.iter().map(|item| (item.index, item)).collect();
    display
        .iter()
        .filter_map(|index| by_index.get(index).copied())
        .filter(|item| !item.hash.is_empty())
        .map(|item| {
            asset_folder
                .join("thumbnails")
                .join(format!("{}.jpg", item.hash))
        })
        .collect()
}

/// Export formats offered by the playlist detail row.
#[derive(Clone, Copy)]
pub(super) enum PlaylistExportFormat {
    Edl,
    Xml,
    Csv,
    Mpv,
}

impl PlaylistExportFormat {
    /// Save-dialog filter label and default extension for this format.
    fn dialog(self) -> (&'static str, &'static str) {
        match self {
            PlaylistExportFormat::Edl => ("EDL", "edl"),
            PlaylistExportFormat::Xml => ("Final Cut XML", "xml"),
            PlaylistExportFormat::Csv => ("CSV", "csv"),
            PlaylistExportFormat::Mpv => ("MPV EDL", "edl"),
        }
    }

    /// The exported document for `name` and `items`.
    fn contents(self, name: &str, items: &[PlaylistItem]) -> String {
        match self {
            PlaylistExportFormat::Edl => edl_contents(name, items),
            PlaylistExportFormat::Xml => final_cut_xml(name, items),
            PlaylistExportFormat::Csv => playlist_csv(items),
            PlaylistExportFormat::Mpv => mpv_edl(items),
        }
    }
}

/// Save one playlist export: open the async save dialog (the same
/// pattern as the hub-open picker), then fill missing item durations
/// from the snapshot of the open hub and write the chosen format on a
/// background thread. A cancelled dialog does nothing; a write failure
/// lands in the panel note.
pub(super) fn export_playlist_file(
    format: PlaylistExportFormat,
    name: &str,
    items: &[PlaylistItem],
    hub: &Value,
    mut note: Signal<String>,
) {
    let name = if name.trim().is_empty() {
        "playlist".to_string()
    } else {
        name.trim().to_string()
    };
    let mut items = items.to_vec();
    let hub = hub.clone();
    spawn(async move {
        let (label, extension) = format.dialog();
        let picked = rfd::AsyncFileDialog::new()
            .set_file_name(format!("{name}.{extension}"))
            .add_filter(label, &[extension])
            .save_file()
            .await;
        let Some(handle) = picked else { return };
        let path = handle.path().to_path_buf();
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            resolve_durations(&mut items, &hub);
            let contents = format.contents(&name, &items);
            let note_text = match std::fs::write(&path, contents.as_bytes()) {
                Ok(()) => t_args("home.export.done", &[("path", &path.display().to_string())]),
                Err(error) => t_args("home.export.failed", &[("error", &error.to_string())]),
            };
            let _ = tx.send(note_text);
        });
        if let Ok(note_text) = rx.await {
            note.set(note_text);
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::{map_images, sample_hub};
    use serde_json::json;

    #[test]
    fn contact_sheet_sources_follows_display_order_and_includes_photos() {
        let hub = sample_hub();
        let items = map_images(&hub);
        // A photo tile: the sheet includes every media kind.
        let photo = GridItem {
            index: 50,
            hash: "photo1".into(),
            is_photo: true,
            ..items[0].clone()
        };
        let mut all = items.clone();
        all.push(photo);
        let display = vec![items[1].index, 12345, items[0].index, 50];
        let folder = PathBuf::from("C:\\hubs\\vha-demo");
        assert_eq!(
            contact_sheet_sources(&all, &display, &folder),
            vec![
                folder
                    .join("thumbnails")
                    .join(format!("{}.jpg", items[1].hash)),
                folder
                    .join("thumbnails")
                    .join(format!("{}.jpg", items[0].hash)),
                folder.join("thumbnails").join("photo1.jpg"),
            ]
        );
        assert!(contact_sheet_sources(&all, &[], &folder).is_empty());
    }

    #[test]
    fn contact_sheet_batch_caps_at_the_tile_limit() {
        let sources: Vec<PathBuf> = (0..CONTACT_SHEET_MAX_TILES + 5)
            .map(|n| PathBuf::from(format!("{n}.jpg")))
            .collect();
        let (batch, truncated) = contact_sheet_batch(&sources);
        assert_eq!(batch.len(), CONTACT_SHEET_MAX_TILES);
        assert!(truncated);
        assert_eq!(batch[0], PathBuf::from("0.jpg"));
        assert_eq!(
            batch[CONTACT_SHEET_MAX_TILES - 1],
            PathBuf::from(format!("{}.jpg", CONTACT_SHEET_MAX_TILES - 1))
        );
        // Exactly at the limit is not a truncation.
        let (batch, truncated) = contact_sheet_batch(&sources[..CONTACT_SHEET_MAX_TILES]);
        assert_eq!(batch.len(), CONTACT_SHEET_MAX_TILES);
        assert!(!truncated);
        let (batch, truncated) = contact_sheet_batch(&sources[..3]);
        assert_eq!(batch.len(), 3);
        assert!(!truncated);
        assert!(contact_sheet_batch(&[]).0.is_empty());
    }

    #[test]
    fn transcription_queue_prefers_selection_and_skips_photos_and_duplicates() {
        let hub = json!({
            "hubName": "demo",
            "inputDirs": { "0": { "path": "C:\\videos" } },
            "images": [
                { "hash": "aaa", "fileName": "one.mp4", "partialPath": "", "inputSource": 0 },
                { "hash": "photo", "fileName": "still.jpg", "kind": "photo", "inputSource": 0 },
                { "hash": "ccc", "fileName": "two.mp4", "partialPath": "sub", "inputSource": 0 },
                { "hash": "aaa", "fileName": "one.mp4", "partialPath": "copy", "inputSource": 0 }
            ]
        });
        let items = map_images(&hub);
        let display = vec![0, 1, 2, 3];

        // No selection: every filtered video, photos skipped and the
        // repeated hash kept once.
        let all = transcription_queue(&items, &display, &std::collections::HashSet::new(), &hub);
        assert_eq!(
            all,
            vec![
                ("aaa".to_string(), PathBuf::from("C:\\videos\\one.mp4")),
                (
                    "ccc".to_string(),
                    PathBuf::from("C:\\videos\\sub\\two.mp4")
                ),
            ]
        );

        // A selection wins over the display order, even when it is
        // outside it (selection is not filtered).
        let selection = std::collections::HashSet::from([2]);
        assert_eq!(
            transcription_queue(&items, &display, &selection, &hub),
            vec![(
                "ccc".to_string(),
                PathBuf::from("C:\\videos\\sub\\two.mp4")
            )]
        );
        // A photo-only selection queues nothing.
        let photos = std::collections::HashSet::from([1]);
        assert!(transcription_queue(&items, &display, &photos, &hub).is_empty());
        // Unknown indices and items whose source is missing are skipped.
        let unknown = std::collections::HashSet::from([99]);
        assert!(transcription_queue(&items, &display, &unknown, &hub).is_empty());
        let no_source = json!({ "images": [{ "hash": "h", "fileName": "x.mp4" }] });
        let no_source_items = map_images(&no_source);
        assert!(transcription_queue(
            &no_source_items,
            &[0],
            &std::collections::HashSet::new(),
            &no_source
        )
        .is_empty());
    }

    #[test]
    fn transcription_progress_text_and_finish_lifecycle() {
        let progress = TranscriptionProgress {
            done: 1,
            total: 3,
            file_name: "clip.mp4".to_string(),
        };
        assert_eq!(transcription_progress_text(&progress), "文字起こし 2/3: clip.mp4");
        // The first item and an empty file name.
        assert_eq!(
            transcription_progress_text(&TranscriptionProgress {
                done: 0,
                total: 3,
                file_name: String::new(),
            }),
            "文字起こし 1/3"
        );
        // done is clamped to total (a full run never prints 4/3).
        assert_eq!(
            transcription_progress_text(&TranscriptionProgress {
                done: 4,
                total: 3,
                file_name: String::new(),
            }),
            "文字起こし 3/3"
        );

        // One finished item keeps the row; the last one clears it.
        let first = Some(progress.clone());
        assert_eq!(
            transcription_item_finished(&first),
            Some(TranscriptionProgress { done: 1, ..progress.clone() })
        );
        let last = Some(TranscriptionProgress {
            done: 2,
            total: 3,
            file_name: "last.mp4".to_string(),
        });
        assert_eq!(transcription_item_finished(&last), None);
        assert_eq!(transcription_item_finished(&None), None);
    }

    #[test]
    fn transcription_event_sequence_abort_clears_the_row() {
        // A three-item run: the first item starts, saves, then errors.
        let mut progress = None;
        for event in [
            TranscriptionEvent::Started {
                done: 0,
                total: 3,
                file_name: "one.mp4".to_string(),
            },
            TranscriptionEvent::ItemDone,
            TranscriptionEvent::Error {
                hash: "abc123".to_string(),
            },
        ] {
            progress = transcription_event_applied(&progress, &event);
        }
        // An item error is one item accounted for: the row stays for
        // the remaining items.
        assert_eq!(
            progress,
            Some(TranscriptionProgress {
                done: 0,
                total: 3,
                file_name: "one.mp4".to_string(),
            })
        );
        // The next item starts; a run-level abort (empty hash, e.g. a
        // generation change) clears the row even though items remain.
        progress = transcription_event_applied(
            &progress,
            &TranscriptionEvent::Started {
                done: 1,
                total: 3,
                file_name: "two.mp4".to_string(),
            },
        );
        assert_eq!(
            transcription_event_applied(
                &progress,
                &TranscriptionEvent::Error {
                    hash: String::new(),
                },
            ),
            None
        );
        // The last item's error also clears the row.
        let last = Some(TranscriptionProgress {
            done: 2,
            total: 3,
            file_name: "last.mp4".to_string(),
        });
        assert_eq!(
            transcription_event_applied(
                &last,
                &TranscriptionEvent::Error {
                    hash: "def456".to_string(),
                },
            ),
            None
        );
        // An abort with no row is a no-op.
        assert_eq!(
            transcription_event_applied(
                &None,
                &TranscriptionEvent::Error {
                    hash: String::new(),
                },
            ),
            None
        );
    }

    #[test]
    fn engine_load_flag_blocks_a_second_click_until_ready_or_failed() {
        // First click: start loading.
        let (state, click) = engine_click(EngineLoadState::Idle);
        assert_eq!((state, click), (EngineLoadState::Loading, EngineClick::Load));
        // Second click while loading: never a parallel load.
        assert_eq!(
            engine_click(state),
            (EngineLoadState::Loading, EngineClick::AlreadyLoading)
        );
        // Success: the cached engine runs directly.
        let ready = engine_load_finished(state, true);
        assert_eq!(ready, EngineLoadState::Ready);
        assert_eq!(
            engine_click(ready),
            (EngineLoadState::Ready, EngineClick::Run)
        );
        // Failure clears the flag so the next click retries.
        let failed = engine_load_finished(EngineLoadState::Loading, false);
        assert_eq!(failed, EngineLoadState::Failed);
        assert_eq!(
            engine_click(failed),
            (EngineLoadState::Loading, EngineClick::Load)
        );
        // A result arriving with no load in flight changes nothing.
        assert_eq!(
            engine_load_finished(EngineLoadState::Idle, true),
            EngineLoadState::Idle
        );
    }

    #[test]
    fn subtitle_file_name_strips_the_video_extension() {
        assert_eq!(subtitle_file_name("clip.mp4", "srt", None), "clip.srt");
        assert_eq!(subtitle_file_name("clip.tar.mp4", "vtt", None), "clip.tar.vtt");
        assert_eq!(subtitle_file_name("制作メモ.mkv", "srt", None), "制作メモ.srt");
        assert_eq!(subtitle_file_name("no-extension", "srt", None), "no-extension.srt");
        assert_eq!(
            subtitle_file_name("clip.mp4", "srt", Some("1a2b3c4d")),
            "clip - 1a2b3c4d.srt"
        );
    }

    #[test]
    fn subtitle_file_names_disambiguate_only_duplicate_stems() {
        // Unique stems keep the plain names.
        let unique = vec![
            SubtitleTarget {
                hash: "aaaa1111ffff".to_string(),
                file_name: "one.mp4".to_string(),
            },
            SubtitleTarget {
                hash: "bbbb2222ffff".to_string(),
                file_name: "two.mkv".to_string(),
            },
        ];
        assert_eq!(
            subtitle_file_names(&unique, "srt"),
            vec!["one.srt".to_string(), "two.srt".to_string()]
        );
        // Same stem from different folders: only these get a hash suffix,
        // and the extension of the source file does not matter.
        let duplicates = vec![
            SubtitleTarget {
                hash: "1a2b3c4d5555".to_string(),
                file_name: "clip.mp4".to_string(),
            },
            SubtitleTarget {
                hash: "9f8e7d6c5555".to_string(),
                file_name: "clip.mkv".to_string(),
            },
        ];
        assert_eq!(
            subtitle_file_names(&duplicates, "vtt"),
            vec![
                "clip - 1a2b3c4d.vtt".to_string(),
                "clip - 9f8e7d6c.vtt".to_string()
            ]
        );
        // The comparison is case-insensitive (Windows folders are), and
        // a short hash keeps whatever it has.
        let case = vec![
            SubtitleTarget {
                hash: "abc".to_string(),
                file_name: "Clip.mp4".to_string(),
            },
            SubtitleTarget {
                hash: "def".to_string(),
                file_name: "clip.mp4".to_string(),
            },
        ];
        assert_eq!(
            subtitle_file_names(&case, "srt"),
            vec!["Clip - abc.srt".to_string(), "clip - def.srt".to_string()]
        );
    }

    #[test]
    fn subtitle_targets_prefer_selection_and_skip_photos() {
        let hub = json!({
            "hubName": "demo",
            "images": [
                { "hash": "aaa", "fileName": "one.mp4" },
                { "hash": "photo", "fileName": "still.jpg", "kind": "photo" },
                { "hash": "ccc", "fileName": "two.mp4" }
            ]
        });
        let items = map_images(&hub);
        let display = vec![0, 1, 2];
        assert_eq!(
            subtitle_targets(&items, &display, &std::collections::HashSet::new()),
            vec![
                SubtitleTarget { hash: "aaa".to_string(), file_name: "one.mp4".to_string() },
                SubtitleTarget { hash: "ccc".to_string(), file_name: "two.mp4".to_string() },
            ]
        );
        // A selection wins over the display order; photos in it are skipped.
        let selection = std::collections::HashSet::from([1, 2]);
        assert_eq!(
            subtitle_targets(&items, &display, &selection),
            vec![SubtitleTarget { hash: "ccc".to_string(), file_name: "two.mp4".to_string() }]
        );
        // Unknown indices are ignored.
        let unknown = std::collections::HashSet::from([99]);
        assert!(subtitle_targets(&items, &display, &unknown).is_empty());
    }

    #[test]
    fn export_subtitles_writes_files_and_skips_missing_transcripts() {
        let root = std::env::temp_dir().join(format!("vha-subtitle-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("root");
        let asset = root.join("vha-demo");
        let transcript = vha_core::transcript::TranscriptFile {
            segments: vec![vha_core::transcript::Segment {
                start: 0.0,
                end: 1.5,
                text: "こんにちは".to_string(),
                words: Vec::new(),
            }],
            ..Default::default()
        };
        vha_core::transcript::save_transcript(&asset, "aaa", &transcript).expect("save");
        let targets = vec![
            SubtitleTarget { hash: "aaa".to_string(), file_name: "one.mp4".to_string() },
            SubtitleTarget { hash: "missing".to_string(), file_name: "two.mp4".to_string() },
        ];
        let out = root.join("out");
        std::fs::create_dir_all(&out).expect("out");

        let (written, skipped) =
            export_subtitles(&out, &asset, &targets, SubtitleFormat::Srt).expect("export");
        assert_eq!((written, skipped), (1, 1));
        assert_eq!(
            std::fs::read_to_string(out.join("one.srt")).expect("read srt"),
            vha_core::subtitles::srt_contents(&transcript)
        );
        assert!(!out.join("two.srt").exists());

        let (written, skipped) =
            export_subtitles(&out, &asset, &targets, SubtitleFormat::Vtt).expect("export vtt");
        assert_eq!((written, skipped), (1, 1));
        assert_eq!(
            std::fs::read_to_string(out.join("one.vtt")).expect("read vtt"),
            vha_core::subtitles::vtt_contents(&transcript)
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn subtitle_export_note_reports_counts() {
        assert_eq!(
            subtitle_export_note(SubtitleFormat::Srt, 2, 0),
            "字幕 (SRT) を書き出しました: 2 件"
        );
        assert_eq!(
            subtitle_export_note(SubtitleFormat::Vtt, 2, 1),
            "字幕 (VTT) を書き出しました: 2 件（1 件は文字起こしなし）"
        );
        assert_eq!(
            subtitle_export_note(SubtitleFormat::Srt, 0, 3),
            "字幕 (SRT): 文字起こしのある動画がありませんでした"
        );
    }

    #[test]
    fn transcript_index_builds_and_refreshes_from_hub_sidecars() {
        let dir = std::env::temp_dir().join(format!("vha-transcript-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let hub = json!({ "hubName": "demo" });
        let hub_path = dir.join("demo.vha2").to_string_lossy().to_string();
        let asset = dir.join("vha-demo");
        let transcript = vha_core::transcript::TranscriptFile {
            segments: vec![vha_core::transcript::Segment {
                text: "Hello World".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        vha_core::transcript::save_transcript(&asset, "aaa", &transcript).expect("save");

        let index = transcript_index_for(&hub_path, &hub).expect("index");
        assert_eq!(index.get("aaa").map(String::as_str), Some("hello world"));

        // A finished transcription refreshes one entry in place.
        let updated = vha_core::transcript::TranscriptFile {
            segments: vec![vha_core::transcript::Segment {
                text: "Updated Text".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        vha_core::transcript::save_transcript(&asset, "aaa", &updated).expect("save updated");
        let mut index = index;
        refresh_transcript_index(&mut index, &hub_path, &hub, "aaa");
        assert_eq!(index.get("aaa").map(String::as_str), Some("updated text"));

        // A removed sidecar drops the entry.
        std::fs::remove_file(vha_core::transcript::transcript_path(&asset, "aaa"))
            .expect("remove sidecar");
        refresh_transcript_index(&mut index, &hub_path, &hub, "aaa");
        assert!(index.is_empty());

        // An unknown hub folder leaves the index unchanged.
        let mut untouched = std::collections::HashMap::from([("keep".to_string(), "x".to_string())]);
        refresh_transcript_index(&mut untouched, "", &hub, "aaa");
        assert_eq!(untouched.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

