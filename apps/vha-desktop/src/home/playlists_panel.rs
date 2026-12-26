//! Playlists panel: the playlist popover, its rows and detail views,
//! plus the playlist/thumbnail persistence helpers.

use std::path::{Path, PathBuf};

use dioxus::document;
use dioxus::prelude::*;
use serde_json::Value;

use crate::i18n::{t, t_args};
use crate::playlists::{
    Playlist, PlaylistItem, PlaylistsFile, copy_thumbnail, move_item, remove_item, save_playlists,
    sorted_indices, unique_name,
};

use super::export_ui::{PlaylistExportFormat, export_playlist_file};
use super::persist::{apply_panel_change, persist_panel_file};
use super::popover_shell::{PopoverShell, PopoverToggleButton};
use super::{GridItem, full_path_for};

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
fn save_playlists_file(file: &PlaylistsFile) -> Result<(), String> {
    match crate::app::playlists_config_path() {
        Ok(path) => save_playlists(&path, file),
        Err(error) => Err(error),
    }
}

pub(super) fn persist_playlists(
    file: &PlaylistsFile,
    playlists: &mut Signal<PlaylistsFile>,
    load_failed: bool,
    error_note: &mut Signal<String>,
) {
    persist_panel_file(
        file,
        playlists,
        load_failed,
        error_note,
        "home.playlists.loadFailed",
        save_playlists_file,
    );
}

/// Apply `change` to a copy of the in-memory playlists and persist it
/// through `persist_playlists` (the one save path every panel action
/// uses).
fn apply_playlist_change(
    change: impl FnOnce(&mut PlaylistsFile),
    playlists: Signal<PlaylistsFile>,
    load_failed: bool,
    error_note: Signal<String>,
) {
    apply_panel_change(
        change,
        playlists,
        load_failed,
        error_note,
        "home.playlists.loadFailed",
        save_playlists_file,
    );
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

/// Top-bar 「プレイリスト」 button plus the popover panel it toggles: the
/// list view (`PlaylistList`) under its title, or, while a playlist is
/// open, its detail view (`PlaylistDetail`). Anchored under the button
/// with the context menu's clamp helper; Esc or the backdrop closes it.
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
    // A programmatic open (Playlist screen handoff) mounts the panel with a
    // zero anchor; measure the toolbar toggle once and anchor under it.
    let mut handoff_panel_open = playlist_panel_open;
    let mut handoff_anchor = playlist_anchor;
    let anchor_attempted = use_signal(|| false);
    use_effect(move || {
        if !*handoff_panel_open.read() {
            if *anchor_attempted.peek() {
                let mut attempted = anchor_attempted;
                attempted.set(false);
            }
            return;
        }
        if *handoff_anchor.read() != (0.0, 0.0) || *anchor_attempted.peek() {
            return;
        }
        let mut attempted = anchor_attempted;
        attempted.set(true);
        spawn(async move {
            if let Some(anchor) = measured_toggle_anchor().await {
                handoff_anchor.set(anchor);
            }
        });
    });
    // Render cache for the detail rows' thumbnail data URLs, keyed by hash:
    // any PlaylistsFile mutation re-renders every visible row, but the file
    // read + base64 encode happen once per hash. No eviction in v1 - the
    // set is bounded by the user's playlist items.
    let thumb_cache = use_signal(std::collections::HashMap::<String, String>::new);

    let open_now = *playlist_panel_open.read();
    let open_id_now = open_playlist.read().clone();

    let mut close_panel = playlist_panel_open;
    let mut close_detail = open_playlist;
    let close_popover = EventHandler::new(move |_: ()| {
        close_panel.set(false);
        close_detail.set(None);
    });
    let mut toggle_close_panel = playlist_panel_open;
    let mut toggle_close_detail = open_playlist;
    let on_close_toggle = EventHandler::new(move |_: ()| {
        toggle_close_panel.set(false);
        toggle_close_detail.set(None);
    });
    let title_now = t("home.playlists.title");
    rsx! {
        PopoverToggleButton {
            label: t("home.playlists.title"),
            aria_label: t("home.playlists.title"),
            id: "playlist-panel-toggle".to_string(),
            anchor: playlist_anchor,
            panel_open: playlist_panel_open,
            on_close_toggle: Some(on_close_toggle),
        }
        if open_now {
            {
                let file = playlists.read().clone();
                let (anchor_x, anchor_y) = *playlist_anchor.read();
                // Detail only while the open id still names a playlist: a
                // deleted or hand-edited file falls back to the list.
                let detail_id = open_id_now
                    .clone()
                    .filter(|id| file.playlists.iter().any(|playlist| &playlist.id == id));
                let mut back_detail = open_playlist;
                let on_back = EventHandler::new(move |_: ()| back_detail.set(None));
                rsx! {
                    PopoverShell {
                        open: open_now,
                        anchor_x,
                        anchor_y,
                        on_close: close_popover,
                        if let Some(id) = detail_id {
                            PlaylistDetail {
                                key: "{id}",
                                playlist_id: id,
                                playlists,
                                playlists_load_failed,
                                error_note: playlist_error,
                                show_back: true,
                                on_back: Some(on_back),
                                settings,
                                thumb_cache,
                                hub: hub.clone(),
                            }
                        } else {
                            div { class: "playlist-header", "{title_now}" }
                            PlaylistList {
                                playlists,
                                playlists_load_failed,
                                error_note: playlist_error,
                                selected: open_playlist,
                                on_open_popover: None,
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Origin under the toolbar playlist toggle for a programmatic open:
/// measures the button's rect in the webview, clamps it with the same
/// helper as the click path and applies the same 24px nudge. `None`
/// when the button or rect cannot be measured (the panel then stays at
/// (0, 0) rather than retrying forever).
async fn measured_toggle_anchor() -> Option<(f64, f64)> {
    let script = "const el = document.getElementById('playlist-panel-toggle'); \
                  if (!el) return null; \
                  const r = el.getBoundingClientRect(); \
                  return [r.left, r.bottom];";
    let value = document::eval(script).await.ok()?;
    let point = super::eval_pair(&value)?;
    let (x, y) = super::clamped_menu_origin(Some(point)).await;
    Some((x, y + 24.0))
}

/// One row context-menu request: the target playlist plus the clamped
/// viewport origin (pointer coordinates, or the focused row's origin
/// for the keyboard route).
#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistRowMenuRequest {
    pub id: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
}

/// One action offered by the playlist row context menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlaylistRowMenuAction {
    OpenInPopover,
    Rename,
    Delete,
}

/// What a row menu action does: hand the playlist to the Home popover,
/// start inline rename with the current name, or open the delete
/// confirmation. Pure so the menu wiring is testable without a DOM.
#[derive(Clone, Debug, PartialEq, Eq)]
enum PlaylistRowMenuEffect {
    OpenPopover(String),
    Rename { id: String, draft: String },
    Delete(String),
}

fn row_menu_effect(
    action: PlaylistRowMenuAction,
    id: &str,
    name: &str,
) -> PlaylistRowMenuEffect {
    match action {
        PlaylistRowMenuAction::OpenInPopover => PlaylistRowMenuEffect::OpenPopover(id.to_string()),
        PlaylistRowMenuAction::Rename => PlaylistRowMenuEffect::Rename {
            id: id.to_string(),
            draft: name.to_string(),
        },
        PlaylistRowMenuAction::Delete => PlaylistRowMenuEffect::Delete(id.to_string()),
    }
}

/// Open a row's context menu at `pointer` (clamped into the viewport)
/// or at the focused row's origin for the keyboard route.
fn request_row_menu(
    mut menu: Signal<Option<PlaylistRowMenuRequest>>,
    id: String,
    name: String,
    pointer: Option<(f64, f64)>,
) {
    spawn(async move {
        let (x, y) = crate::home::clamped_menu_origin(pointer).await;
        menu.set(Some(PlaylistRowMenuRequest { id, name, x, y }));
    });
}

/// Playlist list: empty message, sorted rows, load/save note and create
/// footer. Shared by the Home popover (`on_open_popover: None`) and the
/// playlist screen; the row context menu is active only when
/// `on_open_popover` is given.
#[component]
pub fn PlaylistList(
    playlists: Signal<PlaylistsFile>,
    playlists_load_failed: Signal<bool>,
    error_note: Signal<String>,
    selected: Signal<Option<String>>,
    #[props(default)] on_open_popover: Option<EventHandler<String>>,
) -> Element {
    let renaming_id = use_signal(|| None::<String>);
    let rename_draft = use_signal(String::new);
    let confirming_id = use_signal(|| None::<String>);
    let menu = use_signal(|| None::<PlaylistRowMenuRequest>);

    let file = playlists.read().clone();
    let order = sorted_indices(&file.playlists);
    let load_failed_now = *playlists_load_failed.read();
    let note_now = error_note.read().clone();
    let note_display = if !note_now.is_empty() {
        note_now
    } else if load_failed_now {
        t("home.playlists.loadFailed")
    } else {
        String::new()
    };
    let menu_enabled = on_open_popover.is_some();
    let menu_now = menu.read().clone();
    let confirming_now = confirming_id.read().clone();
    let confirm_playlist = confirming_now
        .as_ref()
        .and_then(|id| file.playlists.iter().find(|playlist| &playlist.id == id).cloned());
    let create_playlists = playlists;
    let create_note = error_note;

    rsx! {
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
                        error_note,
                        selected,
                        renaming_id,
                        rename_draft,
                        confirming_id,
                        menu,
                        menu_enabled,
                    }
                }
            }
        }
        p {
            class: "playlist-empty",
            role: "status",
            "aria-live": "polite",
            "{note_display}"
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
        if let Some(request) = menu_now {
            {
                let mut action_menu = menu;
                let mut rename_id = renaming_id;
                let mut rename_text = rename_draft;
                let mut delete_id = confirming_id;
                let on_action = EventHandler::new(move |effect: PlaylistRowMenuEffect| {
                    action_menu.set(None);
                    match effect {
                        PlaylistRowMenuEffect::OpenPopover(id) => {
                            if let Some(handler) = on_open_popover {
                                handler.call(id);
                            }
                        }
                        PlaylistRowMenuEffect::Rename { id, draft } => {
                            rename_id.set(Some(id));
                            rename_text.set(draft);
                        }
                        PlaylistRowMenuEffect::Delete(id) => delete_id.set(Some(id)),
                    }
                });
                let mut close_menu = menu;
                let on_close = EventHandler::new(move |_: ()| close_menu.set(None));
                rsx! {
                    PlaylistRowContextMenu {
                        request,
                        on_action,
                        on_close,
                    }
                }
            }
        }
        if let Some(playlist) = confirm_playlist {
            {
                let confirm_id = playlist.id.clone();
                let confirm_text = playlist_delete_confirm(&playlist.name);
                let confirm_playlists = playlists;
                let confirm_note = error_note;
                let mut cancel_backdrop = confirming_id;
                let mut cancel_button = confirming_id;
                let mut esc_confirm = confirming_id;
                let mut close_confirm = confirming_id;
                rsx! {
                    div {
                        style: "position: fixed; inset: 0; z-index: 70; background: rgba(0,0,0,0.45); display: flex; align-items: center; justify-content: center;",
                        onclick: move |_| cancel_backdrop.set(None),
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
                                    esc_confirm.set(None);
                                }
                            },
                            crate::focus_trap::FocusTrap { selector: "#playlists-dialog".to_string() }
                            h2 { style: "margin-top: 0;", {t("home.playlists.deleteTitle")} }
                            p { "{confirm_text}" }
                            div {
                                style: "display: flex; gap: 8px; justify-content: flex-end; margin-top: var(--sp-4);",
                                button {
                                    class: "btn",
                                    onclick: move |_| cancel_button.set(None),
                                    {t("common.cancel")}
                                }
                                button {
                                    class: "btn btn-danger",
                                    onclick: move |_| {
                                        apply_playlist_change(
                                            |file| file.playlists.retain(|other| other.id != confirm_id),
                                            confirm_playlists,
                                            load_failed_now,
                                            confirm_note,
                                        );
                                        close_confirm.set(None);
                                    },
                                    {t("common.delete")}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One playlist row inside the shared list: pin toggle, selectable name
/// button (inline rename while renaming), item count, rename/delete
/// actions and the right-click menu trigger when enabled.
#[component]
fn PlaylistRow(
    playlist: Playlist,
    playlists: Signal<PlaylistsFile>,
    playlists_load_failed: Signal<bool>,
    error_note: Signal<String>,
    selected: Signal<Option<String>>,
    renaming_id: Signal<Option<String>>,
    rename_draft: Signal<String>,
    confirming_id: Signal<Option<String>>,
    menu: Signal<Option<PlaylistRowMenuRequest>>,
    menu_enabled: bool,
) -> Element {
    let load_failed = *playlists_load_failed.read();
    let id = playlist.id.clone();
    let name = playlist.name.clone();
    let pinned = playlist.pinned;
    let item_count = playlist.items.len();
    let selected_now = selected.read().as_deref() == Some(id.as_str());
    let renaming_now = renaming_id.read().as_deref() == Some(id.as_str());
    let draft_now = rename_draft.read().clone();
    let row_class = match (pinned, selected_now) {
        (true, true) => "playlist-row is-pinned is-selected",
        (true, false) => "playlist-row is-pinned",
        (false, true) => "playlist-row is-selected",
        (false, false) => "playlist-row",
    };

    let mut select_row = selected;
    let select_row_id = id.clone();
    let pin_playlists = playlists;
    let pin_note = error_note;
    let pin_id = id.clone();
    let mut select_name = selected;
    let select_name_id = id.clone();
    let mut input_draft = rename_draft;
    let enter_draft = rename_draft;
    let mut cancel_rename = renaming_id;
    let mut rename_enter = renaming_id;
    let rename_enter_playlists = playlists;
    let rename_enter_note = error_note;
    let rename_enter_id = id.clone();
    let ok_draft = rename_draft;
    let mut rename_ok = renaming_id;
    let rename_ok_playlists = playlists;
    let rename_ok_note = error_note;
    let rename_ok_id = id.clone();
    let mut start_rename = renaming_id;
    let mut start_rename_draft = rename_draft;
    let start_rename_id = id.clone();
    let start_rename_name = name.clone();
    let mut open_confirm = confirming_id;
    let open_confirm_id = id.clone();
    let ctx_menu = menu;
    let ctx_menu_id = id.clone();
    let ctx_menu_name = name.clone();
    let key_menu = menu;
    let key_menu_id = id.clone();
    let key_menu_name = name.clone();
    let mut key_close_menu = menu;
    let menu_btn_menu = menu;
    let menu_btn_id = id.clone();
    let menu_btn_name = name.clone();
    let count_key = if item_count == 1 {
        "home.playlists.itemCountOne"
    } else {
        "home.playlists.itemCount"
    };

    rsx! {
        div {
            class: row_class,
            onclick: move |_| select_row.set(Some(select_row_id.clone())),
            oncontextmenu: move |e: MouseEvent| {
                if !menu_enabled {
                    return;
                }
                e.prevent_default();
                let pointer = Some((e.client_coordinates().x, e.client_coordinates().y));
                request_row_menu(
                    ctx_menu,
                    ctx_menu_id.clone(),
                    ctx_menu_name.clone(),
                    pointer,
                );
            },
            onkeydown: move |e: KeyboardEvent| {
                if menu_enabled {
                    let is_menu_key = e.key() == Key::ContextMenu
                        || (e.key() == Key::F10 && e.modifiers().contains(Modifiers::SHIFT));
                    if is_menu_key {
                        e.prevent_default();
                        request_row_menu(
                            key_menu,
                            key_menu_id.clone(),
                            key_menu_name.clone(),
                            None,
                        );
                        return;
                    }
                }
                if e.key() == Key::Escape && key_close_menu.read().is_some() {
                    e.stop_propagation();
                    key_close_menu.set(None);
                }
            },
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
                    oninput: move |e: FormEvent| input_draft.set(e.value()),
                    onkeydown: move |e: KeyboardEvent| {
                        match e.key() {
                            Key::Enter => {
                                e.prevent_default();
                                let wanted = enter_draft.read().clone();
                                commit_playlist_rename(
                                    &rename_enter_id,
                                    &wanted,
                                    rename_enter_playlists,
                                    load_failed,
                                    rename_enter_note,
                                );
                                rename_enter.set(None);
                            }
                            Key::Escape => {
                                e.stop_propagation();
                                cancel_rename.set(None);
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
                        let wanted = ok_draft.read().clone();
                        commit_playlist_rename(
                            &rename_ok_id,
                            &wanted,
                            rename_ok_playlists,
                            load_failed,
                            rename_ok_note,
                        );
                        rename_ok.set(None);
                    },
                    "✓"
                }
            } else {
                button {
                    r#type: "button",
                    class: "btn playlist-name",
                    style: "justify-content: flex-start; text-align: left;",
                    title: "{name}",
                    "aria-pressed": if selected_now { "true" } else { "false" },
                    onclick: move |e: MouseEvent| {
                        e.stop_propagation();
                        select_name.set(Some(select_name_id.clone()));
                    },
                    "{name}"
                }
                span { class: "meta", {t_args(count_key, &[("count", &item_count.to_string())])} }
                button {
                    class: "btn btn-icon",
                    title: t("common.rename"),
                    "aria-label": t("common.rename"),
                    onclick: move |e: MouseEvent| {
                        e.stop_propagation();
                        start_rename_draft.set(start_rename_name.clone());
                        start_rename.set(Some(start_rename_id.clone()));
                    },
                    "✎"
                }
                button {
                    class: "btn btn-icon btn-danger",
                    title: t("common.delete"),
                    "aria-label": t("common.delete"),
                    onclick: move |e: MouseEvent| {
                        e.stop_propagation();
                        open_confirm.set(Some(open_confirm_id.clone()));
                    },
                    "🗑"
                }
                if menu_enabled {
                    button {
                        class: "btn btn-icon",
                        title: t("home.playlists.rowMenuAria"),
                        "aria-label": t("home.playlists.rowMenuAria"),
                        onclick: move |e: MouseEvent| {
                            e.stop_propagation();
                            let point = (e.client_coordinates().x, e.client_coordinates().y);
                            let pointer = if point.0 == 0.0 && point.1 == 0.0 {
                                None
                            } else {
                                Some(point)
                            };
                            request_row_menu(
                                menu_btn_menu,
                                menu_btn_id.clone(),
                                menu_btn_name.clone(),
                                pointer,
                            );
                        },
                        "⋯"
                    }
                }
            }
        }
    }
}

/// Context menu for a playlist row: open in Home playlist panel, rename
/// and delete. The fixed backdrop (click or right-click) and Esc close
/// it; item clicks report the mapped effect through `on_action` (the
/// parent closes the menu). The focus trap focuses the first item on
/// open, keeps Tab inside and restores focus to the trigger on unmount.
#[component]
fn PlaylistRowContextMenu(
    request: PlaylistRowMenuRequest,
    on_action: EventHandler<PlaylistRowMenuEffect>,
    on_close: EventHandler<()>,
) -> Element {
    let backdrop_close = on_close;
    let backdrop_right = on_close;
    let esc_close = on_close;
    let open_action = on_action;
    let rename_action = on_action;
    let delete_action = on_action;
    let open_effect = row_menu_effect(
        PlaylistRowMenuAction::OpenInPopover,
        &request.id,
        &request.name,
    );
    let rename_effect = row_menu_effect(PlaylistRowMenuAction::Rename, &request.id, &request.name);
    let delete_effect = row_menu_effect(PlaylistRowMenuAction::Delete, &request.id, &request.name);
    rsx! {
        div {
            style: "position: fixed; inset: 0; z-index: 59;",
            onclick: move |_| backdrop_close.call(()),
            oncontextmenu: move |e: MouseEvent| {
                e.prevent_default();
                backdrop_right.call(());
            },
        }
        div {
            id: "playlist-row-menu",
            class: "context-menu",
            style: format!("left: {}px; top: {}px;", request.x, request.y),
            role: "group",
            tabindex: "0",
            onkeydown: move |e: KeyboardEvent| {
                if e.key() == Key::Escape {
                    e.stop_propagation();
                    esc_close.call(());
                }
            },
            crate::focus_trap::FocusTrap { selector: "#playlist-row-menu".to_string() }
            button {
                class: "context-menu-item",
                onclick: move |_| open_action.call(open_effect.clone()),
                {t("home.playlists.openInPopover")}
            }
            button {
                class: "context-menu-item",
                onclick: move |_| rename_action.call(rename_effect.clone()),
                {t("common.rename")}
            }
            button {
                class: "context-menu-item is-danger",
                onclick: move |_| delete_action.call(delete_effect.clone()),
                {t("common.delete")}
            }
        }
    }
}

/// Playlist detail inside the panel: the optional back row 「‹ 一覧へ」,
/// the name, the ▶ button (disabled when no playable video exists) and
/// one row per item. Everything renders from the stored item data, so
/// switching hubs while the panel is open changes nothing here.
#[component]
pub fn PlaylistDetail(
    playlist_id: String,
    playlists: Signal<PlaylistsFile>,
    playlists_load_failed: Signal<bool>,
    error_note: Signal<String>,
    #[props(default)] show_back: bool,
    #[props(default)] on_back: Option<EventHandler<()>>,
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
            if show_back && on_back.is_some() {
                button {
                    class: "btn",
                    title: t("common.backToList"),
                    "aria-label": t("common.backToList"),
                    onclick: move |_| {
                        if let Some(handler) = on_back {
                            handler.call(());
                        }
                    },
                    {t("common.backToListShort")}
                }
            }
            span { class: "playlist-detail-name", title: "{name}", "{name}" }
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
        p {
            class: "playlist-note",
            role: "status",
            "aria-live": "polite",
            "{note}"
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

    fn test_playlists_file() -> PlaylistsFile {
        PlaylistsFile {
            version: 1,
            playlists: vec![
                Playlist {
                    id: "a".into(),
                    name: "Alpha".into(),
                    pinned: true,
                    items: vec![item_at("C:\\v\\one.mp4", "video")],
                },
                Playlist {
                    id: "b".into(),
                    name: "Beta".into(),
                    pinned: false,
                    items: vec![],
                },
            ],
        }
    }

    /// Wraps `PlaylistList` in a real component scope: its props are
    /// Signals, and `Signal::new` panics outside a Dioxus runtime, so
    /// the signals must come from `use_signal` during a render.
    #[component]
    fn PlaylistListHarness(
        playlists: PlaylistsFile,
        selected: Option<String>,
        #[props(default)]
        menu_enabled: bool,
    ) -> Element {
        let playlists = use_signal(|| playlists);
        let load_failed = use_signal(|| false);
        let error_note = use_signal(String::new);
        let selected = use_signal(|| selected);
        let on_open_popover = menu_enabled.then(|| EventHandler::new(|_: String| {}));
        rsx! {
            PlaylistList {
                playlists,
                playlists_load_failed: load_failed,
                error_note,
                selected,
                on_open_popover,
            }
        }
    }

    /// Wraps `PlaylistDetail` the same way (all props are Signals or
    /// values; `on_back` is optional).
    #[component]
    fn PlaylistDetailHarness(show_back: bool, with_back: bool) -> Element {
        let playlists = use_signal(test_playlists_file);
        let load_failed = use_signal(|| false);
        let error_note = use_signal(String::new);
        let settings = use_signal(|| Value::Null);
        let thumb_cache = use_signal(std::collections::HashMap::<String, String>::new);
        let on_back = with_back.then(|| EventHandler::new(|_: ()| {}));
        rsx! {
            PlaylistDetail {
                playlist_id: "a".to_string(),
                playlists,
                playlists_load_failed: load_failed,
                error_note,
                show_back,
                on_back,
                settings,
                thumb_cache,
                hub: Value::Null,
            }
        }
    }

    #[component]
    fn PlaylistRowContextMenuHarness() -> Element {
        rsx! {
            PlaylistRowContextMenu {
                request: PlaylistRowMenuRequest {
                    id: "a".to_string(),
                    name: "Alpha".to_string(),
                    x: 10.0,
                    y: 10.0,
                },
                on_action: EventHandler::new(|_: PlaylistRowMenuEffect| {}),
                on_close: EventHandler::new(|_: ()| {}),
            }
        }
    }

    /// The opening tag of the element containing `needle`.
    fn opening_tag_with<'a>(html: &'a str, needle: &str) -> &'a str {
        let at = html
            .find(needle)
            .unwrap_or_else(|| panic!("missing {needle}: {html}"));
        let start = html[..at].rfind('<').expect("tag start");
        let end = start + html[start..].find('>').expect("tag end");
        &html[start..=end]
    }

    #[test]
    fn playlist_list_renders_rows_and_marks_the_selected_one() {
        let html = dioxus_ssr::render_element(rsx! {
            PlaylistListHarness { playlists: test_playlists_file(), selected: Some("a".to_string()) }
        });
        assert!(html.contains("Alpha"), "{html}");
        assert!(html.contains("Beta"), "{html}");
        assert!(
            html.contains(r#"class="playlist-row is-pinned is-selected""#),
            "{html}"
        );
        assert!(html.contains(r#"class="playlist-row""#), "{html}");
        // The name is a button and announces the selected state.
        let alpha_tag = opening_tag_with(&html, "Alpha");
        assert!(alpha_tag.contains(r#"aria-pressed="true""#), "{alpha_tag}");
        assert!(alpha_tag.contains(r#"title="Alpha""#), "{alpha_tag}");
        let beta_tag = opening_tag_with(&html, "Beta");
        assert!(beta_tag.contains(r#"aria-pressed="false""#), "{beta_tag}");
        // The status note is a stable live region even while empty.
        assert!(html.contains(r#"role="status""#), "{html}");
        // Home popover rows (no on_open_popover) have no visible menu trigger.
        assert!(!html.contains(&t("home.playlists.rowMenuAria")), "{html}");
    }

    #[test]
    fn playlist_row_menu_trigger_appears_only_when_menu_is_enabled() {
        let html = dioxus_ssr::render_element(rsx! {
            PlaylistListHarness {
                playlists: test_playlists_file(),
                selected: None,
                menu_enabled: true,
            }
        });
        assert!(html.contains(&t("home.playlists.rowMenuAria")), "{html}");
    }

    #[test]
    fn playlist_detail_hides_back_button_when_show_back_is_false() {
        let hidden = dioxus_ssr::render_element(rsx! {
            PlaylistDetailHarness { show_back: false, with_back: false }
        });
        assert!(hidden.contains("Alpha"), "{hidden}");
        assert!(!hidden.contains(&t("common.backToList")), "{hidden}");

        let shown = dioxus_ssr::render_element(rsx! {
            PlaylistDetailHarness { show_back: true, with_back: true }
        });
        assert!(shown.contains("Alpha"), "{shown}");
        assert!(shown.contains(&t("common.backToList")), "{shown}");
        // Both crossing cases need both the flag and the handler.
        let no_handler = dioxus_ssr::render_element(rsx! {
            PlaylistDetailHarness { show_back: true, with_back: false }
        });
        assert!(!no_handler.contains(&t("common.backToList")), "{no_handler}");
        let no_flag = dioxus_ssr::render_element(rsx! {
            PlaylistDetailHarness { show_back: false, with_back: true }
        });
        assert!(!no_flag.contains(&t("common.backToList")), "{no_flag}");
    }

    #[test]
    fn playlist_row_context_menu_lists_the_three_actions() {
        let html = dioxus_ssr::render_element(rsx! {
            PlaylistRowContextMenuHarness {}
        });
        assert!(html.contains(r#"id="playlist-row-menu""#), "{html}");
        assert!(html.contains(&t("home.playlists.openInPopover")), "{html}");
        assert!(html.contains(&t("common.rename")), "{html}");
        assert!(html.contains(&t("common.delete")), "{html}");
        let delete_tag = opening_tag_with(&html, &t("common.delete"));
        assert!(
            delete_tag.contains("context-menu-item is-danger"),
            "{delete_tag}"
        );
    }

    #[test]
    fn playlist_row_menu_effect_maps_the_three_actions() {
        assert_eq!(
            row_menu_effect(PlaylistRowMenuAction::OpenInPopover, "a", "Alpha"),
            PlaylistRowMenuEffect::OpenPopover("a".to_string())
        );
        assert_eq!(
            row_menu_effect(PlaylistRowMenuAction::Rename, "a", "Alpha"),
            PlaylistRowMenuEffect::Rename {
                id: "a".to_string(),
                draft: "Alpha".to_string()
            }
        );
        assert_eq!(
            row_menu_effect(PlaylistRowMenuAction::Delete, "a", "Alpha"),
            PlaylistRowMenuEffect::Delete("a".to_string())
        );
    }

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

