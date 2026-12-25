//! Home toolbar/menu controller actions (MVC Controller): the export,
//! playlist-persist and delete handler bodies extracted from HomeView.
//! The view keeps only Signals, EventHandler wiring and rendering;
//! every entry point here takes explicit snapshots/handles and never
//! reads the view's render locals.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use dioxus::prelude::*;
use serde_json::Value;

use crate::contact_sheet::{
    compose_sheet, load_thumbnail, save_sheet, SHEET_COLUMNS, SHEET_GAP, SHEET_TILE_H, SHEET_TILE_W,
};
use crate::export::csv::{input_dir_paths, metadata_csv};
use crate::export::nfo::{nfo_export_note, write_nfo_files};
use crate::extended_properties::ExtendedPropertiesFile;
use crate::i18n::{t, t_args};
use crate::metadata_write::{
    metadata_targets, metadata_write_note, output_dir_is_source_dir, write_metadata_targets,
};
use crate::playlists::{add_item, unique_name, Playlist, PlaylistItem, PlaylistsFile};

use super::export_ui::{contact_sheet_batch, contact_sheet_sources, CONTACT_SHEET_MAX_TILES};
use super::playlists_panel::{
    copy_playlist_thumbnails, hub_asset_folder, new_playlist_id, persist_playlists,
};
use super::{map_images, source_root_for, ContextTarget, GridItem};

/// Selected save/folder dialog for a guarded export.
pub(super) enum ExportDialog {
    /// Async save dialog for a file.
    SaveFile {
        file_name: &'static str,
        filter_label: &'static str,
        extension: &'static str,
    },
    /// Async folder picker.
    PickFolder,
}

/// Guard a toolbar export behind the shared dialog-open signal and open
/// the picked dialog. The close body runs after the guard closes, so
/// every handler releases the guard at the same point relative to its
/// own work. `spawn_needs_tx`: `true` defers via a background thread +
/// oneshot into `note`; `false` writes the note synchronously on the
/// spawned task (the contact-sheet shape, whose work runs inline).
pub(super) fn run_guarded_export<F>(
    mut dialog_open: Signal<bool>,
    dialog: ExportDialog,
    mut note: Signal<String>,
    spawn_needs_tx: bool,
    work: F,
) where
    F: FnOnce(&Path) -> String + Send + 'static,
{
    if *dialog_open.read() {
        return;
    }
    dialog_open.set(true);
    spawn(async move {
        let dialog = match dialog {
            ExportDialog::SaveFile {
                file_name,
                filter_label,
                extension,
            } => {
                rfd::AsyncFileDialog::new()
                    .set_file_name(file_name)
                    .add_filter(filter_label, &[extension])
                    .save_file()
                    .await
            }
            ExportDialog::PickFolder => rfd::AsyncFileDialog::new().pick_folder().await,
        };
        dialog_open.set(false);
        let Some(handle) = dialog else { return };
        let path = handle.path().to_path_buf();
        if spawn_needs_tx {
            let (tx, rx) = tokio::sync::oneshot::channel();
            std::thread::spawn(move || {
                let _ = tx.send(work(&path));
            });
            if let Ok(note_text) = rx.await {
                note.set(note_text);
            }
        } else {
            note.set(work(&path));
        }
    });
}

/// Start the CSV export (guarded; snapshot taken by the caller).
pub(super) fn start_csv_export(
    hub: Value,
    extended: ExtendedPropertiesFile,
    dialog_open: Signal<bool>,
    note: Signal<String>,
) {
    run_guarded_export(
        dialog_open,
        ExportDialog::SaveFile {
            file_name: "video-hub-metadata.csv",
            filter_label: "CSV",
            extension: "csv",
        },
        note,
        true,
        move |path| {
            let images = hub
                .get("images")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let csv = metadata_csv(&images, &input_dir_paths(&hub), &extended);
            match std::fs::write(path, csv.as_bytes()) {
                Ok(()) => t_args(
                    "home.csv.exported",
                    &[("path", &path.display().to_string())],
                ),
                Err(error) => t_args("home.csv.failed", &[("error", &error.to_string())]),
            }
        },
    );
}

/// Start the NFO export (guarded folder picker).
pub(super) fn start_nfo_export(hub: Value, dialog_open: Signal<bool>, note: Signal<String>) {
    run_guarded_export(
        dialog_open,
        ExportDialog::PickFolder,
        note,
        true,
        move |root| {
            let images = hub
                .get("images")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            match write_nfo_files(root, &images) {
                Ok((written, skipped)) => nfo_export_note(written, skipped),
                Err(error) => t_args("home.nfo.failed", &[("error", &error.to_string())]),
            }
        },
    );
}

/// Start the metadata sidecar write (guarded folder picker).
pub(super) fn start_metadata_export(
    hub: Value,
    items: Vec<GridItem>,
    display: Arc<Vec<usize>>,
    selection: std::collections::HashSet<usize>,
    dialog_open: Signal<bool>,
    note: Signal<String>,
) {
    run_guarded_export(
        dialog_open,
        ExportDialog::PickFolder,
        note,
        true,
        move |root| {
            let targets = metadata_targets(root, &hub, &items, &display, &selection);
            if targets.is_empty() {
                t("home.metadata.noTargets")
            } else if targets
                .iter()
                .any(|target| output_dir_is_source_dir(&target.input, root))
            {
                t("home.metadata.sameFolder")
            } else {
                let summary = write_metadata_targets(&targets);
                metadata_write_note(summary.written, summary.skipped, summary.failed)
            }
        },
    );
}

/// Start the contact-sheet export (guarded save dialog; work runs
/// inline on the spawned task, as before). The asset-folder check, the
/// tile loading and the truncation note all happen after the pick and
/// land in the note exactly as the toolbar handler did.
pub(super) fn start_contact_sheet_export(
    hub_path: String,
    hub: Value,
    items: Vec<GridItem>,
    display: Arc<Vec<usize>>,
    dialog_open: Signal<bool>,
    note: Signal<String>,
) {
    run_guarded_export(
        dialog_open,
        ExportDialog::SaveFile {
            file_name: "contact-sheet.png",
            filter_label: "PNG",
            extension: "png",
        },
        note,
        false,
        move |path| {
            let path_copy: PathBuf = path.to_path_buf();
            let Some(asset_folder) = hub_asset_folder(&hub_path, &hub) else {
                return t("home.contactSheet.noAssetFolder");
            };
            let sources = contact_sheet_sources(&items, &display, &asset_folder);
            let (sources, truncated) = contact_sheet_batch(&sources);
            let mut tiles = Vec::new();
            for source in sources {
                if let Some(tile) = load_thumbnail(source, SHEET_TILE_W, SHEET_TILE_H) {
                    tiles.push(tile);
                }
            }
            if tiles.is_empty() {
                return t("home.contactSheet.noTargets");
            }
            let skipped = sources.len() - tiles.len();
            let sheet = compose_sheet(&tiles, SHEET_COLUMNS, SHEET_TILE_W, SHEET_TILE_H, SHEET_GAP);
            let limit_note = if truncated {
                t_args(
                    "home.contactSheet.truncated",
                    &[("limit", &CONTACT_SHEET_MAX_TILES.to_string())],
                )
            } else {
                String::new()
            };
            match save_sheet(&path_copy, &sheet) {
                Ok(()) => {
                    if skipped > 0 {
                        t_args(
                            "home.contactSheet.exportedSkipped",
                            &[
                                ("written", &tiles.len().to_string()),
                                ("skipped", &skipped.to_string()),
                                ("limit", &limit_note),
                            ],
                        )
                    } else {
                        t_args(
                            "home.contactSheet.exported",
                            &[
                                ("written", &tiles.len().to_string()),
                                ("limit", &limit_note),
                            ],
                        )
                    }
                }
                Err(error) => t_args("home.contactSheet.failed", &[("error", &error.to_string())]),
            }
        },
    );
}

/// Add every target to one playlist row (context-menu click): clone
/// the live file, apply the adds, persist only when something changed,
/// then copy thumbnails unconditionally (as the inline handler did).
pub(super) fn add_to_playlist(
    mut playlists: Signal<PlaylistsFile>,
    mut note: Signal<String>,
    load_failed: bool,
    playlist_id: &str,
    targets: &[PlaylistItem],
    asset_folder: Option<&Path>,
) {
    let mut next = playlists.read().clone();
    let mut changed = false;
    for target in targets {
        changed |= add_item(&mut next, playlist_id, target.clone());
    }
    if changed {
        persist_playlists(&next, &mut playlists, load_failed, &mut note);
    }
    copy_playlist_thumbnails(targets, asset_folder);
}

/// Create a fresh playlist and add every target to it (context-menu
/// "new playlist" click), then persist and copy thumbnails.
pub(super) fn create_playlist_with_items(
    mut playlists: Signal<PlaylistsFile>,
    mut note: Signal<String>,
    load_failed: bool,
    targets: &[PlaylistItem],
    asset_folder: Option<&Path>,
) {
    let mut next = playlists.read().clone();
    let existing: Vec<String> = next
        .playlists
        .iter()
        .map(|playlist| playlist.name.clone())
        .collect();
    let existing_refs: Vec<&str> = existing.iter().map(String::as_str).collect();
    let name = unique_name("", &existing_refs);
    let id = new_playlist_id(&next.playlists);
    next.playlists.push(Playlist {
        id: id.clone(),
        name,
        pinned: false,
        items: Vec::new(),
    });
    for target in targets {
        add_item(&mut next, &id, target.clone());
    }
    persist_playlists(&next, &mut playlists, load_failed, &mut note);
    copy_playlist_thumbnails(targets, asset_folder);
}

/// Confirm one delete: trash each target through core's
/// `delete_media_file` (one call per item) and update the selection,
/// status note, menu and modal exactly as the inline handler did.
/// Core's trash reports failures to stderr and still returns Ok, so
/// the target path's existence after the call is the success signal.
#[allow(clippy::too_many_arguments)]
pub(super) fn confirm_delete(
    targets: &[usize],
    hub: &Value,
    sink: &Arc<dyn vha_core::EventSink>,
    mut selection: Signal<std::collections::HashSet<usize>>,
    mut status: Signal<String>,
    mut menu: Signal<Option<ContextTarget>>,
    mut close: Signal<Option<Vec<usize>>>,
) {
    let mut deleted_indices: Vec<usize> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    {
        let grid_items = map_images(hub);
        for index in targets.iter().copied() {
            let Some(grid_item) = grid_items.iter().find(|item| item.index == index) else {
                continue;
            };
            let Some(json_item) = hub
                .get("images")
                .and_then(Value::as_array)
                .and_then(|images| images.get(index))
                .cloned()
            else {
                continue;
            };
            let Some(base_path) = source_root_for(hub, grid_item) else {
                failed.push(t_args(
                    "home.delete.sourceMissing",
                    &[("name", &grid_item.file_name)],
                ));
                continue;
            };
            let target = vha_core::hub::video_path(
                Path::new(base_path),
                &grid_item.partial_path,
                &grid_item.file_name,
            );
            let opener: Arc<dyn vha_core::Opener> = Arc::new(crate::sink::ShellOpener);
            if let Err(error) = vha_core::handlers::delete_media_file(
                sink,
                &opener,
                vec![
                    Value::String(base_path.to_string()),
                    json_item,
                    Value::Bool(false),
                ],
            ) {
                failed.push(format!("{}: {error}", grid_item.file_name));
                continue;
            }
            if target.exists() {
                failed.push(t_args(
                    "home.delete.notTrashed",
                    &[("path", &target.display().to_string())],
                ));
            } else {
                deleted_indices.push(index);
            }
        }
    }
    if !failed.is_empty() {
        let more = if failed.len() > 1 {
            t_args(
                "home.delete.more",
                &[("count", &(failed.len() - 1).to_string())],
            )
        } else {
            String::new()
        };
        status.set(t_args(
            "home.delete.failed",
            &[("error", &failed[0]), ("more", &more)],
        ));
    }
    {
        let mut selection = selection.write();
        for index in deleted_indices {
            selection.remove(&index);
        }
    }
    menu.set(None);
    close.set(None);
}
