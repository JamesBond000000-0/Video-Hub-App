//! Playlists panel: the playlist popover, its rows and detail views,
//! plus the playlist/thumbnail persistence helpers.

use std::path::{Path, PathBuf};

use dioxus::prelude::*;
use serde_json::Value;

use crate::i18n::{t, t_args};
use crate::playlists::{
    Playlist, PlaylistItem, PlaylistsFile, copy_thumbnail, move_item, remove_item, save_playlists,
    sorted_indices, unique_name,
};

use super::export_ui::{PlaylistExportFormat, export_playlist_file};
use super::{GridItem, clamped_menu_origin, full_path_for};

/// Confirmation copy for deleting a playlist: the media files are kept.
fn playlist_delete_confirm(name: &str) -> String {
    t_args("home.playlists.deleteConfirm", &[("name", name)])
}

/// Index of `path` among `items`, compared case-insensitively like the
/// model's item identity (`playlists::remove_item`). Reorder derives
/// the index from the path at click time, never from the rendered
/// position.
pub(super) fn playlist_item_index(items: &[PlaylistItem], path: &str) -> Option<usize> {
    let wanted = path.to_lowercase();
    items
        .iter()
        .position(|item| item.path.to_lowercase() == wanted)
}

/// Display name of an item's source hub: the file stem of `hubPath`
/// (`C:\hubs\a.vha2` -> `a`). Split on both separators so the helper
/// behaves the same on every test host.
pub(super) fn hub_display_name(hub_path: &str) -> String {
    let file = hub_path.rsplit(['\\', '/']).next().unwrap_or(hub_path);
    match file.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_string(),
        _ => file.to_string(),
    }
}

/// Items ▶ can queue: videos whose absolute path still exists (photos
/// and missing files are skipped by `play_playlist` too), so ▶ is
/// disabled exactly when this is 0.
pub(super) fn playable_video_count(items: &[PlaylistItem]) -> usize {
    items
        .iter()
        .filter(|item| item.kind == "video" && Path::new(&item.path).exists())
        .count()
}

/// A clip length as an optional duration: only finite positive values
/// are kept (a missing or unknown hub length reads as 0).
fn positive_duration(seconds: f64) -> Option<f64> {
    (seconds.is_finite() && seconds > 0.0).then_some(seconds)
}

/// Snapshot of one grid item for a playlist/bin row: identity, title,
/// hash and kind captured at add time (the playlist model's shape).
/// `None` when the item's source directory is unknown
/// (`full_path_for` has no path to store).
pub(super) fn playlist_item_from_grid_item(
    item: &GridItem,
    hub_path: &str,
    hub_object: &Value,
    added_at: u64,
) -> Option<PlaylistItem> {
    let path = full_path_for(hub_object, item)?;
    Some(PlaylistItem {
        hub_path: hub_path.to_string(),
        partial_path: item.partial_path.clone(),
        file_name: item.file_name.clone(),
        hash: item.hash.clone(),
        path: path.to_string_lossy().to_string(),
        title: if item.clean_name.is_empty() {
            item.file_name.clone()
        } else {
            item.clean_name.clone()
        },
        kind: if item.is_photo {
            "photo".to_string()
        } else {
            "video".to_string()
        },
        added_at,
        duration: positive_duration(item.duration),
    })
}

/// Snapshots for the selected hub indices, in hub index order (the
/// selection is a set, so it is sorted first for a stable result).
/// Unknown indices and items without a resolvable source are skipped.
pub(super) fn playlist_items_from_selection(
    items: &[GridItem],
    selection: &std::collections::HashSet<usize>,
    hub_path: &str,
    hub_object: &Value,
    added_at: u64,
) -> Vec<PlaylistItem> {
    let mut indices: Vec<usize> = selection.iter().copied().collect();
    indices.sort_unstable();
    indices
        .into_iter()
        .filter_map(|index| items.iter().find(|item| item.index == index))
        .filter_map(|item| playlist_item_from_grid_item(item, hub_path, hub_object, added_at))
        .collect()
}

/// Asset folder of the open hub (`<hub dir>/vha-<hubName>`), the same
/// rule core `hub::load` uses (the output folder is the .vha2's
/// parent). `None` while the hub path or name is unknown.
pub(crate) fn hub_asset_folder(hub_path: &str, hub_object: &Value) -> Option<PathBuf> {
    if hub_path.is_empty() {
        return None;
    }
    let hub_name = hub_object.get("hubName").and_then(Value::as_str)?;
    Path::new(hub_path)
        .parent()
        .map(|parent| parent.join(format!("vha-{hub_name}")))
}

/// `<config>/playlist-thumbs/<hash>.jpg`: the local thumbnail copies the
/// context menu writes at add time, beside `playlists.json`.
fn playlist_thumb_path(hash: &str) -> Option<PathBuf> {
    let config = crate::app::playlists_config_path().ok()?;
    Some(
        config
            .with_file_name("playlist-thumbs")
            .join(format!("{hash}.jpg")),
    )
}

/// Base64 (RFC 4648, `=` padded) for the inline thumbnail data URL - the
/// one use, so no crate.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0] as u32;
        let b = chunk.get(1).copied().unwrap_or(0) as u32;
        let c = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (a << 16) | (b << 8) | c;
        out.push(ALPHABET[(triple >> 18) as usize & 63] as char);
        out.push(ALPHABET[(triple >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(triple >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[triple as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Inline `data:` URL for a playlist thumbnail copy, so the panel can show
/// it without a media-protocol route into the config dir (the protocol
/// resolves only the open hub). `None` when the copy is missing or
/// unreadable - the row falls back to the placeholder glyph.
fn thumbnail_data_url(hash: &str) -> Option<String> {
    let path = playlist_thumb_path(hash)?;
    let bytes = std::fs::read(path).ok()?;
    Some(format!("data:image/jpeg;base64,{}", base64(&bytes)))
}

/// Store a freshly loaded thumbnail data URL in the render cache. Only a
/// hit is inserted: a persistent miss leaves the map unchanged, and the
/// row takes the write guard only when this can insert, so a miss can
/// never re-mark the row scope and spin it.
fn remember_thumbnail(
    cache: &mut std::collections::HashMap<String, String>,
    hash: &str,
    loaded: Option<String>,
) -> Option<String> {
    if let Some(url) = &loaded {
        cache.insert(hash.to_string(), url.clone());
    }
    loaded
}

/// Best-effort copy of every target's hub thumbnail into the playlist
/// thumbnail store: a missing source or a failed copy just leaves the
/// placeholder, never blocks the add.
pub(super) fn copy_playlist_thumbnails(targets: &[PlaylistItem], asset_folder: Option<&Path>) {
    let Some(asset_folder) = asset_folder else {
        return;
    };
    let Some(config) = crate::app::playlists_config_path().ok() else {
        return;
    };
    let dest = config.with_file_name("playlist-thumbs");
    for item in targets {
        if item.hash.is_empty() {
            continue;
        }
        let source = asset_folder
            .join("thumbnails")
            .join(format!("{}.jpg", item.hash));
        let _ = copy_thumbnail(&source, &dest, &item.hash);
    }
}

/// Fresh playlist id: time-based with a numeric suffix on a collision
/// with an existing id (same-nanosecond creates).
pub(super) fn new_playlist_id(existing: &[Playlist]) -> String {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let mut candidate = format!("pl-{stamp}");
    let mut suffix = 2;
    while existing.iter().any(|playlist| playlist.id == candidate) {
        candidate = format!("pl-{stamp}-{suffix}");
        suffix += 1;
    }
    candidate
}

/// Persist one playlist mutation: mirror it into the in-memory Signal
/// first, then save `playlists.json` unless the startup load failed (a
/// malformed file must never be overwritten). A failed save keeps the
/// in-memory state and surfaces the error in the panel note.
pub(super) fn persist_playlists(
    file: &PlaylistsFile,
    playlists: &mut Signal<PlaylistsFile>,
    load_failed: bool,
    error_note: &mut Signal<String>,
) {
    playlists.set(file.clone());
    if load_failed {
        error_note.set(t("home.playlists.loadFailed"));
        return;
    }
    let result = match crate::app::playlists_config_path() {
        Ok(path) => save_playlists(&path, file),
        Err(error) => Err(error),
    };
    match result {
        Ok(()) => error_note.set(String::new()),
        Err(error) => error_note.set(error),
    }
}

/// Apply `change` to a copy of the in-memory playlists and persist it
/// through `persist_playlists` (the one save path every panel action
/// uses).
fn apply_playlist_change(
    change: impl FnOnce(&mut PlaylistsFile),
    mut playlists: Signal<PlaylistsFile>,
    load_failed: bool,
    mut error_note: Signal<String>,
) {
    let mut next = playlists.read().clone();
    change(&mut next);
    persist_playlists(&next, &mut playlists, load_failed, &mut error_note);
}

/// Rename one playlist: trims, ignores an empty name (the rename
/// reverts), and suffixes a duplicate (`unique_name` over the other
/// playlists).
fn commit_playlist_rename(
    id: &str,
    draft: &str,
    playlists: Signal<PlaylistsFile>,
    load_failed: bool,
    error_note: Signal<String>,
) {
    let wanted = draft.trim().to_string();
    if wanted.is_empty() {
        return;
    }
    apply_playlist_change(
        move |file| {
            let existing: Vec<String> = file
                .playlists
                .iter()
                .filter(|other| other.id != id)
                .map(|other| other.name.clone())
                .collect();
            let existing_refs: Vec<&str> = existing.iter().map(String::as_str).collect();
            let name = unique_name(&wanted, &existing_refs);
            if let Some(target) = file.playlists.iter_mut().find(|other| other.id == id) {
                target.name = name;
            }
        },
        playlists,
        load_failed,
        error_note,
    );
}

/// Top-bar 「プレイリスト」 button plus the popover panel it toggles: one
/// row per playlist (sorted pinned-first), create footer, and the
/// load/save note - or, while a playlist is open, its detail view
/// (`PlaylistDetail`). Anchored under the button with the context
/// menu's clamp helper; Esc or the backdrop closes it.
#[component]
pub(super) fn PlaylistPanel(
    playlists: Signal<PlaylistsFile>,
    playlists_load_failed: Signal<bool>,
    playlist_panel_open: Signal<bool>,
    open_playlist: Signal<Option<String>>,
    settings: Signal<Value>,
    /// The open hub's object (or `Value::Null`): the detail view resolves
    /// missing item durations from it before an NLE export.
    hub: Value,
) -> Element {
    let mut playlist_panel_open = playlist_panel_open;
    let mut open_playlist = open_playlist;
    // Transient panel state (never persisted, local to this view): the
    // last load/save/play error or note and the clamped anchor point.
    let playlist_error = use_signal(String::new);
    let mut playlist_anchor = use_signal(|| (0.0f64, 0.0f64));
    // Render cache for the detail rows' thumbnail data URLs, keyed by hash:
    // any PlaylistsFile mutation re-renders every visible row, but the file
    // read + base64 encode happen once per hash. No eviction in v1 - the
    // set is bounded by the user's playlist items.
    let thumb_cache = use_signal(std::collections::HashMap::<String, String>::new);

    let open_now = *playlist_panel_open.read();
    let open_id_now = open_playlist.read().clone();
    let load_failed_now = *playlists_load_failed.read();
    let note_now = playlist_error.read().clone();
    let note_display = if !note_now.is_empty() {
        note_now
    } else if load_failed_now {
        t("home.playlists.loadFailed")
    } else {
        String::new()
    };

    rsx! {
        button {
            class: "btn",
            "aria-label": t("home.playlists.title"),
            onclick: move |e: MouseEvent| {
                let open = *playlist_panel_open.read();
                if open {
                    playlist_panel_open.set(false);
                    open_playlist.set(None);
                    return;
                }
                let point = (e.client_coordinates().x, e.client_coordinates().y);
                // Keyboard activation reports (0, 0): fall back to the
                // focused button's origin so the panel still opens under it.
                let pointer = if point.0 == 0.0 && point.1 == 0.0 {
                    None
                } else {
                    Some(point)
                };
                spawn(async move {
                    let (x, y) = clamped_menu_origin(pointer).await;
                    playlist_anchor.set((x, y + 24.0));
                    playlist_panel_open.set(true);
                });
            },
            {t("home.playlists.title")}
        }
        if open_now {
            {
                let file = playlists.read().clone();
                let order = sorted_indices(&file.playlists);
                let (anchor_x, anchor_y) = *playlist_anchor.read();
                let mut backdrop_close = playlist_panel_open;
                let mut backdrop_detail = open_playlist;
                let mut esc_close = playlist_panel_open;
                let mut esc_detail = open_playlist;
                let create_playlists = playlists;
                let create_note = playlist_error;
                // Detail only while the open id still names a playlist: a
                // deleted or hand-edited file falls back to the list.
                let detail_id = open_id_now
                    .clone()
                    .filter(|id| file.playlists.iter().any(|playlist| &playlist.id == id));
                rsx! {
                    div {
                        style: "position: fixed; inset: 0; z-index: 40;",
                        onclick: move |_| {
                            backdrop_close.set(false);
                            backdrop_detail.set(None);
                        },
                    }
                    div {
                        class: "playlist-panel popover",
                        style: "position: fixed; left: {anchor_x}px; top: {anchor_y}px; z-index: 50;",
                        tabindex: "0",
                        autofocus: true,
                        onclick: move |e: MouseEvent| e.stop_propagation(),
                        onkeydown: move |e: KeyboardEvent| {
                            if e.key() == Key::Escape {
                                e.stop_propagation();
                                esc_close.set(false);
                                esc_detail.set(None);
                            }
                        },
                        if let Some(id) = detail_id {
                            PlaylistDetail {
                                key: "{id}",
                                playlist_id: id,
                                playlists,
                                playlists_load_failed,
                                error_note: playlist_error,
                                open_playlist,
                                settings,
                                thumb_cache,
                                hub: hub.clone(),
                            }
                        } else {
                            div { class: "playlist-header", {t("home.playlists.title")} }
                            if file.playlists.is_empty() {
                                p { class: "playlist-empty", {t("home.playlists.empty")} }
                            }
                            for index in order {
                                {
                                    let row = file.playlists[index].clone();
                                    rsx! {
                                        PlaylistRow {
                                            key: "{row.id}",
                                            playlist: row,
                                            playlists,
                                            playlists_load_failed,
                                            error_note: playlist_error,
                                            open_playlist,
                                        }
                                    }
                                }
                            }
                            if !note_display.is_empty() {
                                p { class: "playlist-empty", "{note_display}" }
                            }
                            div { class: "playlist-create",
                                button {
                                    class: "btn",
                                    "aria-label": t("home.playlists.newAria"),
                                    onclick: move |_| {
                                        apply_playlist_change(
                                            |file| {
                                                let existing: Vec<String> = file
                                                    .playlists
                                                    .iter()
                                                    .map(|playlist| playlist.name.clone())
                                                    .collect();
                                                let existing_refs: Vec<&str> =
                                                    existing.iter().map(String::as_str).collect();
                                                let name = unique_name("", &existing_refs);
                                                let id = new_playlist_id(&file.playlists);
                                                file.playlists.push(Playlist {
                                                    id,
                                                    name,
                                                    pinned: false,
                                                    items: Vec::new(),
                                                });
                                            },
                                            create_playlists,
                                            load_failed_now,
                                            create_note,
                                        );
                                    },
                                    {t("home.playlists.new")}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One playlist row inside the panel: pin toggle, name (inline rename),
/// item count, rename/delete actions, and the delete confirmation modal.
/// Clicking the row opens the playlist detail.
#[component]
fn PlaylistRow(
    playlist: Playlist,
    playlists: Signal<PlaylistsFile>,
    playlists_load_failed: Signal<bool>,
    error_note: Signal<String>,
    open_playlist: Signal<Option<String>>,
) -> Element {
    let load_failed = *playlists_load_failed.read();
    let mut renaming = use_signal(|| false);
    let mut draft = use_signal(|| playlist.name.clone());
    let confirming_delete = use_signal(|| false);

    let id = playlist.id.clone();
    let name = playlist.name.clone();
    let pinned = playlist.pinned;
    let item_count = playlist.items.len();
    let renaming_now = *renaming.read();
    let draft_now = draft.read().clone();
    let confirming_now = *confirming_delete.read();

    let mut open_row = open_playlist;
    let open_row_id = id.clone();
    let pin_playlists = playlists;
    let pin_note = error_note;
    let pin_id = id.clone();
    let name_for_open = name.clone();
    let mut cancel_rename = renaming;
    let mut rename_enter = renaming;
    let rename_enter_playlists = playlists;
    let rename_enter_note = error_note;
    let rename_enter_id = id.clone();
    let mut rename_ok = renaming;
    let rename_ok_playlists = playlists;
    let rename_ok_note = error_note;
    let rename_ok_id = id.clone();
    let mut open_confirm = confirming_delete;
    let mut cancel_backdrop = confirming_delete;
    let mut cancel_button = confirming_delete;
    let mut esc_confirm = confirming_delete;
    let mut close_confirm = confirming_delete;
    let confirm_playlists = playlists;
    let confirm_note = error_note;
    let confirm_id = id.clone();
    let confirm_name = name.clone();
    let confirm_text = playlist_delete_confirm(&confirm_name);

    rsx! {
        div {
            class: if pinned { "playlist-row is-pinned" } else { "playlist-row" },
            onclick: move |_| open_row.set(Some(open_row_id.clone())),
            button {
                class: "btn btn-icon playlist-pin",
                title: if pinned { t("common.unpin") } else { t("common.pin") },
                "aria-label": if pinned { t("common.unpin") } else { t("common.pin") },
                onclick: move |e: MouseEvent| {
                    e.stop_propagation();
                    apply_playlist_change(
                        |file| {
                            if let Some(target) =
                                file.playlists.iter_mut().find(|other| other.id == pin_id)
                            {
                                target.pinned = !target.pinned;
                            }
                        },
                        pin_playlists,
                        load_failed,
                        pin_note,
                    );
                },
                "📌"
            }
            if renaming_now {
                input {
                    class: "field",
                    style: "flex: 1; min-width: 0;",
                    "aria-label": t("home.playlists.nameAria"),
                    value: "{draft_now}",
                    autofocus: true,
                    onclick: move |e: MouseEvent| e.stop_propagation(),
                    oninput: move |e: FormEvent| draft.set(e.value()),
                    onkeydown: move |e: KeyboardEvent| {
                        match e.key() {
                            Key::Enter => {
                                e.prevent_default();
                                let wanted = draft.read().clone();
                                commit_playlist_rename(
                                    &rename_enter_id,
                                    &wanted,
                                    rename_enter_playlists,
                                    load_failed,
                                    rename_enter_note,
                                );
                                rename_enter.set(false);
                            }
                            Key::Escape => {
                                e.stop_propagation();
                                cancel_rename.set(false);
                            }
                            _ => {}
                        }
                    },
                }
                button {
                    class: "btn btn-icon",
                    title: t("common.confirm"),
                    "aria-label": t("common.confirm"),
                    onclick: move |e: MouseEvent| {
                        e.stop_propagation();
                        let wanted = draft.read().clone();
                        commit_playlist_rename(
                            &rename_ok_id,
                            &wanted,
                            rename_ok_playlists,
                            load_failed,
                            rename_ok_note,
                        );
                        rename_ok.set(false);
                    },
                    "✓"
                }
            } else {
                span { class: "playlist-name", "{name}" }
                span { class: "meta", {t_args("home.playlists.itemCount", &[("count", &item_count.to_string())])} }
                button {
                    class: "btn btn-icon",
                    title: t("common.rename"),
                    "aria-label": t("common.rename"),
                    onclick: move |e: MouseEvent| {
                        e.stop_propagation();
                        draft.set(name_for_open.clone());
                        renaming.set(true);
                    },
                    "✎"
                }
                button {
                    class: "btn btn-icon btn-danger",
                    title: t("common.delete"),
                    "aria-label": t("common.delete"),
                    onclick: move |e: MouseEvent| {
                        e.stop_propagation();
                        open_confirm.set(true);
                    },
                    "🗑"
                }
            }
        }
        if confirming_now {
            div {
                style: "position: fixed; inset: 0; z-index: 70; background: rgba(0,0,0,0.45); display: flex; align-items: center; justify-content: center;",
                onclick: move |_| cancel_backdrop.set(false),
                div {
                    id: "playlists-dialog",
                    class: "popover",
                    role: "dialog",
                    "aria-modal": "true",
                    "aria-label": t("home.playlists.deleteTitle"),
                    tabindex: "0",
                    autofocus: true,
                    style: "width: min(460px, calc(100vw - 48px)); box-shadow: var(--shadow-2);",
                    onclick: move |e: MouseEvent| e.stop_propagation(),
                    onkeydown: move |e: KeyboardEvent| {
                        if e.key() == Key::Escape {
                            e.stop_propagation();
                            esc_confirm.set(false);
                        }
                    },
                    crate::focus_trap::FocusTrap { selector: "#playlists-dialog".to_string() }
                    h2 { style: "margin-top: 0;", {t("home.playlists.deleteTitle")} }
                    p { "{confirm_text}" }
                    div {
                        style: "display: flex; gap: 8px; justify-content: flex-end; margin-top: var(--sp-4);",
                        button {
                            class: "btn",
                            onclick: move |_| cancel_button.set(false),
                            {t("common.cancel")}
                        }
                        button {
                            class: "btn btn-danger",
                            onclick: move |_| {
                                apply_playlist_change(
                                    |file| file.playlists.retain(|other| other.id != confirm_id),
                                    confirm_playlists,
                                    load_failed,
                                    confirm_note,
                                );
                                close_confirm.set(false);
                            },
                            {t("common.delete")}
                        }
                    }
                }
            }
        }
    }
}

/// Playlist detail inside the panel: the back row 「‹ 一覧へ」, the name,
/// the ▶ button (disabled when no playable video exists) and one row
/// per item. Everything renders from the stored item data, so switching
/// hubs while the panel is open changes nothing here.
#[component]
fn PlaylistDetail(
    playlist_id: String,
    playlists: Signal<PlaylistsFile>,
    playlists_load_failed: Signal<bool>,
    error_note: Signal<String>,
    open_playlist: Signal<Option<String>>,
    settings: Signal<Value>,
    thumb_cache: Signal<std::collections::HashMap<String, String>>,
    /// The open hub's object (or `Value::Null`): `resolve_durations`
    /// fills missing item durations from it before an NLE export.
    hub: Value,
) -> Element {
    let playlist_now = {
        let file = playlists.read();
        file.playlists
            .iter()
            .find(|playlist| playlist.id == playlist_id)
            .cloned()
    };
    let name = playlist_now
        .as_ref()
        .map(|playlist| playlist.name.clone())
        .unwrap_or_default();
    let items = playlist_now
        .as_ref()
        .map(|playlist| playlist.items.clone())
        .unwrap_or_default();
    let count = items.len();
    let playable = playable_video_count(&items);
    let note = error_note.read().clone();

    let mut back = open_playlist;
    let play_target = playlist_now.clone();
    let play_settings = settings;
    let mut play_note = error_note;
    // Export row: every button gets its own copies (the item list and
    // the hub are not Copy) and calls `export_playlist_file`, which
    // resolves missing durations before writing.
    let export_name = name.clone();
    let export_items = items.clone();
    let export_hub = hub;
    let export_formats = [
        (PlaylistExportFormat::Edl, "EDL", t("home.playlists.exportEdl")),
        (PlaylistExportFormat::Xml, "XML", t("home.playlists.exportXml")),
        (PlaylistExportFormat::Csv, "CSV", t("home.playlists.exportCsv")),
        (PlaylistExportFormat::Mpv, "MPV", t("home.playlists.exportMpv")),
    ];

    rsx! {
        div { class: "playlist-detail-header",
            button {
                class: "btn",
                title: t("common.backToList"),
                "aria-label": t("common.backToList"),
                onclick: move |_| back.set(None),
                {t("common.backToListShort")}
            }
            span { class: "playlist-detail-name", "{name}" }
            button {
                class: "btn btn-icon",
                title: t("common.play"),
                "aria-label": t("common.play"),
                disabled: playable == 0,
                onclick: move |_| {
                    let Some(playlist) = play_target.clone() else { return };
                    let settings_now = play_settings.read().clone();
                    match crate::app::play_playlist(&playlist, &settings_now) {
                        Ok(None) => play_note.set(String::new()),
                        Ok(Some(note)) => play_note.set(note),
                        Err(error) => play_note.set(error),
                    }
                },
                "▶"
            }
        }
        if !note.is_empty() {
            p { class: "playlist-note", "{note}" }
        }
        if playlist_now.is_some() {
            div {
                style: "display: flex; gap: 6px; flex-wrap: wrap; margin-bottom: 8px;",
                for (format, label, title) in export_formats {
                    {
                        let name = export_name.clone();
                        let items = export_items.clone();
                        let hub = export_hub.clone();
                        rsx! {
                            button {
                                key: "{label}",
                                class: "btn",
                                title: "{title}",
                                onclick: move |_| export_playlist_file(format, &name, &items, &hub, error_note),
                                "{label}"
                            }
                        }
                    }
                }
            }
        }
        if playlist_now.is_none() {
            p { class: "playlist-empty", {t("home.playlists.notFound")} }
        }
        for (index, item) in items.into_iter().enumerate() {
            PlaylistItemRow {
                key: "{item.path}",
                item,
                playlist_id: playlist_id.clone(),
                index,
                count,
                playlists,
                playlists_load_failed,
                error_note,
                settings,
                thumb_cache,
            }
        }
    }
}

/// One item row in the playlist detail: the copied thumbnail (placeholder
/// glyph when no copy exists), title, hub name, a missing note, and ↑ ↓ ✕.
/// The row click launches the stored absolute path; reorder and remove
/// resolve the item by `path`, never by the rendered index.
#[component]
fn PlaylistItemRow(
    item: PlaylistItem,
    playlist_id: String,
    index: usize,
    count: usize,
    playlists: Signal<PlaylistsFile>,
    playlists_load_failed: Signal<bool>,
    error_note: Signal<String>,
    settings: Signal<Value>,
    thumb_cache: Signal<std::collections::HashMap<String, String>>,
) -> Element {
    let load_failed = *playlists_load_failed.read();
    let missing = !Path::new(&item.path).exists();
    // Cache hit: the stored data URL, no file read. Miss: read + encode
    // once, then store it only when a URL exists. `peek` keeps this render
    // from subscribing to the cache, and the write guard is taken only when
    // there is something to insert - dioxus marks subscribers dirty on any
    // write guard drop, so an unconditional write on a persistent miss
    // (no copied thumbnail) would re-render the row forever.
    let cached = thumb_cache.peek().get(&item.hash).cloned();
    let thumb_src = match cached {
        Some(url) => Some(url),
        None => {
            let loaded = thumbnail_data_url(&item.hash);
            if loaded.is_some() {
                let mut cache = thumb_cache.write();
                remember_thumbnail(&mut cache, &item.hash, loaded)
            } else {
                None
            }
        }
    };
    let title = item.title.clone();
    let hub_name = hub_display_name(&item.hub_path);
    let is_photo = item.kind == "photo";
    let path = item.path.clone();
    let first = index == 0;
    let last = index + 1 >= count;

    let launch_settings = settings;
    let launch_item = item.clone();
    let button_item = item.clone();
    let mut launch_note = error_note;
    let up_id = playlist_id.clone();
    let up_path = path.clone();
    let up_playlists = playlists;
    let up_note = error_note;
    let down_id = playlist_id.clone();
    let down_path = path.clone();
    let down_playlists = playlists;
    let down_note = error_note;
    let remove_id = playlist_id.clone();
    let remove_path = path.clone();
    let remove_playlists = playlists;
    let remove_note = error_note;

    rsx! {
        div {
            class: if missing { "playlist-item-row is-missing" } else { "playlist-item-row" },
            // Pointer users can click anywhere on the row; the keyboard path
            // is the thumbnail button (WCAG 2.1.1). The title stays plain text
            // so it keeps reading as content, not as part of a button's name.
            onclick: move |_| {
                let settings_now = launch_settings.read().clone();
                match crate::app::launch_playlist_item(&launch_item, &settings_now) {
                    Ok(()) => launch_note.set(String::new()),
                    Err(error) => launch_note.set(error),
                }
            },
            button {
                r#type: "button",
                class: "playlist-item-main",
                "aria-label": t_args("home.playlists.playAria", &[("title", &title)]),
                onclick: move |e: MouseEvent| {
                    e.stop_propagation();
                    let settings_now = launch_settings.read().clone();
                    match crate::app::launch_playlist_item(&button_item, &settings_now) {
                        Ok(()) => launch_note.set(String::new()),
                        Err(error) => launch_note.set(error),
                    }
                },
                if let Some(src) = thumb_src {
                    img {
                        class: "playlist-thumb thumb-sm",
                        src: "{src}",
                        alt: "",
                    }
                } else {
                    span { class: "playlist-thumb thumb-sm", "aria-hidden": "true",
                        if is_photo { "🖼" } else { "▶" }
                    }
                }
            }
            div { class: "playlist-item-text",
                span { class: "playlist-item-title", title: "{title}", "{title}" }
                span { class: "playlist-item-hub meta",
                    "{hub_name}"
                    if missing {
                        span { class: "playlist-missing", " " {t("common.missing")} }
                    }
                }
            }
            button {
                class: "btn btn-icon",
                title: t("home.playlists.moveUp"),
                "aria-label": t("home.playlists.moveUp"),
                disabled: first,
                onclick: move |e: MouseEvent| {
                    e.stop_propagation();
                    apply_playlist_change(
                        |file| {
                            let index = file
                                .playlists
                                .iter()
                                .find(|other| other.id == up_id)
                                .and_then(|playlist| playlist_item_index(&playlist.items, &up_path));
                            if let Some(index) = index {
                                move_item(file, &up_id, index, -1);
                            }
                        },
                        up_playlists,
                        load_failed,
                        up_note,
                    );
                },
                "↑"
            }
            button {
                class: "btn btn-icon",
                title: t("home.playlists.moveDown"),
                "aria-label": t("home.playlists.moveDown"),
                disabled: last,
                onclick: move |e: MouseEvent| {
                    e.stop_propagation();
                    apply_playlist_change(
                        |file| {
                            let index = file
                                .playlists
                                .iter()
                                .find(|other| other.id == down_id)
                                .and_then(|playlist| playlist_item_index(&playlist.items, &down_path));
                            if let Some(index) = index {
                                move_item(file, &down_id, index, 1);
                            }
                        },
                        down_playlists,
                        load_failed,
                        down_note,
                    );
                },
                "↓"
            }
            button {
                class: "btn btn-icon",
                title: t("home.playlists.removeItem"),
                "aria-label": t("home.playlists.removeItem"),
                onclick: move |e: MouseEvent| {
                    e.stop_propagation();
                    apply_playlist_change(
                        |file| {
                            remove_item(file, &remove_id, &remove_path);
                        },
                        remove_playlists,
                        load_failed,
                        remove_note,
                    );
                },
                "✕"
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::{item_at, map_images, sample_hub};
    use serde_json::json;

    #[test]
    fn playlist_delete_confirm_names_the_playlist_and_keeps_the_videos() {
        assert_eq!(
            playlist_delete_confirm("旅行動画"),
            "プレイリスト『旅行動画』を削除しますか？（動画ファイルは削除されません）"
        );
    }

    #[test]
    fn new_playlist_id_is_unique_against_existing_ids() {
        let existing = vec![Playlist {
            id: "pl-1".into(),
            name: "A".into(),
            pinned: false,
            items: vec![],
        }];
        let first = new_playlist_id(&existing);
        assert!(!existing.iter().any(|playlist| playlist.id == first));
        let mut more = existing;
        more.push(Playlist {
            id: first.clone(),
            name: "B".into(),
            pinned: false,
            items: vec![],
        });
        let second = new_playlist_id(&more);
        assert_ne!(first, second);
    }

    #[test]
    fn playlist_item_index_matches_the_path_case_insensitively() {
        let items = vec![item_at("C:\\v\\one.mp4", "video"), item_at("C:\\v\\two.mp4", "video")];
        assert_eq!(playlist_item_index(&items, "c:\\v\\TWO.MP4"), Some(1));
        assert_eq!(playlist_item_index(&items, "C:\\v\\missing.mp4"), None);
        assert_eq!(playlist_item_index(&[], "C:\\v\\one.mp4"), None);
    }

    #[test]
    fn hub_display_name_is_the_hub_file_stem() {
        assert_eq!(hub_display_name("C:\\hubs\\旅行.vha2"), "旅行");
        assert_eq!(hub_display_name("D:/other/my hub.vha2"), "my hub");
        assert_eq!(hub_display_name("plain"), "plain");
    }

    #[test]
    fn playable_video_count_keeps_only_existing_videos() {
        let dir = std::env::temp_dir()
            .join("opencode")
            .join(format!("vha-playable-count-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let present = dir.join("present.mp4");
        std::fs::write(&present, b"x").unwrap();
        let present = present.to_string_lossy().to_string();
        let missing = dir.join("missing.mp4").to_string_lossy().to_string();
        let photo = dir.join("photo.jpg");
        std::fs::write(&photo, b"x").unwrap();
        let photo = photo.to_string_lossy().to_string();
        let items = vec![
            item_at(&present, "video"),
            item_at(&missing, "video"),
            item_at(&photo, "photo"),
        ];
        assert_eq!(playable_video_count(&items), 1);
        assert_eq!(playable_video_count(&[]), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hub_asset_folder_is_the_hub_dir_plus_the_hub_name() {
        let hub = json!({ "hubName": "demo" });
        assert_eq!(
            hub_asset_folder("C:\\hubs\\demo.vha2", &hub),
            Some(PathBuf::from("C:\\hubs\\vha-demo"))
        );
        // Unknown path or name: no folder to copy thumbnails from.
        assert_eq!(hub_asset_folder("", &hub), None);
        assert_eq!(hub_asset_folder("C:\\hubs\\demo.vha2", &json!({})), None);
    }

    #[test]
    fn playlist_item_from_grid_item_captures_identity_and_skips_unknown_source() {
        let hub = sample_hub();
        let items = map_images(&hub);
        let first = &items[0];
        let expected_path = full_path_for(&hub, first).unwrap().to_string_lossy().to_string();
        let snapshot =
            playlist_item_from_grid_item(first, "C:\\hubs\\demo.vha2", &hub, 7).unwrap();
        assert_eq!(snapshot.hub_path, "C:\\hubs\\demo.vha2");
        assert_eq!(snapshot.path, expected_path);
        assert_eq!(snapshot.partial_path, first.partial_path);
        assert_eq!(snapshot.file_name, first.file_name);
        assert_eq!(snapshot.hash, first.hash);
        assert_eq!(snapshot.title, "Jeremy Song");
        assert_eq!(snapshot.kind, "video");
        assert_eq!(snapshot.added_at, 7);
        assert_eq!(snapshot.duration, Some(180.0));
        // No inputDirs entry for this source: no path to store.
        let orphan = GridItem {
            input_source: 99,
            ..first.clone()
        };
        assert_eq!(playlist_item_from_grid_item(&orphan, "h", &hub, 0), None);
    }

    #[test]
    fn playlist_items_from_selection_is_hub_ordered_and_skips_unknown() {
        let hub = sample_hub();
        let items = map_images(&hub);
        let selection: std::collections::HashSet<usize> =
            [items[1].index, items[0].index, 999].into_iter().collect();
        let snapshots = playlist_items_from_selection(&items, &selection, "h", &hub, 3);
        assert_eq!(snapshots.len(), 2);
        assert_eq!(snapshots[0].hash, items[0].hash);
        assert_eq!(snapshots[1].hash, items[1].hash);
        assert!(snapshots.iter().all(|snapshot| snapshot.added_at == 3));
        assert!(
            playlist_items_from_selection(
                &items,
                &std::collections::HashSet::new(),
                "h",
                &hub,
                0
            )
            .is_empty()
        );
    }

    #[test]
    fn base64_pads_partial_chunks() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn remember_thumbnail_stores_hits_and_never_a_miss() {
        let mut cache = std::collections::HashMap::new();
        // A loaded URL is stored and returned.
        assert_eq!(
            remember_thumbnail(&mut cache, "abc", Some("data:image/jpeg;base64,eA==".into()))
                .as_deref(),
            Some("data:image/jpeg;base64,eA==")
        );
        assert_eq!(
            cache.get("abc").map(String::as_str),
            Some("data:image/jpeg;base64,eA==")
        );
        // A persistent miss (no copied thumbnail) inserts nothing: the
        // cache stays byte-for-byte unchanged, so the row's guarded write
        // can never re-mark the scope and spin it.
        let before = cache.clone();
        assert_eq!(remember_thumbnail(&mut cache, "gone", None), None);
        assert_eq!(remember_thumbnail(&mut cache, "gone", None), None);
        assert_eq!(cache, before);
        assert!(!cache.contains_key("gone"));
    }
}

