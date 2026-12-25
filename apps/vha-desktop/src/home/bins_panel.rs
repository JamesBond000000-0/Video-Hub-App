//! Bins panel: the saved-bins tree, detail view and the save path
//! shared by every tree action.

use std::path::Path;

use dioxus::prelude::*;
use serde_json::Value;

use crate::bins::{
    Bin, BinsFile, can_set_parent, depth_first, new_bin_id as new_tree_bin_id, save_bins,
    subtree_ids, unique_name as tree_unique_name,
};
use crate::i18n::{t, t_args};
use crate::playlists::{Playlist, PlaylistItem, contains_path};

use super::playlists_panel::{
    hub_display_name, playable_video_count, playlist_item_index, playlist_items_from_selection,
};
use super::{GridItem, clamped_menu_origin, unix_now};

/// Bins and items removed with bin `id`: (descendant bins, items across
/// the whole subtree including the bin itself). An unknown id yields
/// zeros.
fn bin_subtree_totals(bins: &[Bin], id: &str) -> (usize, usize) {
    let ids = subtree_ids(bins, id);
    let items = bins
        .iter()
        .filter(|bin| ids.iter().any(|candidate| candidate == &bin.id))
        .map(|bin| bin.items.len())
        .sum();
    (ids.len().saturating_sub(1), items)
}

/// Confirmation copy for deleting a bin: names what the subtree delete
/// takes with it, and reassures that media files stay.
fn bin_delete_confirm(name: &str, descendants: usize, items: usize) -> String {
    t_args(
        "home.bins.deleteConfirm",
        &[
            ("name", name),
            ("descendants", &descendants.to_string()),
            ("items", &items.to_string()),
        ],
    )
}

/// Persist one bins mutation: mirror it into the in-memory Signal
/// first, then save `bins.json` unless the startup load failed (a
/// malformed file must never be overwritten). A failed save keeps the
/// in-memory state and surfaces the error in the panel note.
fn persist_bins(
    file: &BinsFile,
    bins: &mut Signal<BinsFile>,
    load_failed: bool,
    error_note: &mut Signal<String>,
) {
    bins.set(file.clone());
    if load_failed {
        error_note.set(t("home.bins.loadFailed"));
        return;
    }
    let result = match crate::app::bins_config_path() {
        Ok(path) => save_bins(&path, file),
        Err(error) => Err(error),
    };
    match result {
        Ok(()) => error_note.set(String::new()),
        Err(error) => error_note.set(error),
    }
}

/// Apply `change` to a copy of the in-memory bins and persist it
/// through `persist_bins` (the one save path every panel action uses).
fn apply_bins_change(
    change: impl FnOnce(&mut BinsFile),
    mut bins: Signal<BinsFile>,
    load_failed: bool,
    mut error_note: Signal<String>,
) {
    let mut next = bins.read().clone();
    change(&mut next);
    persist_bins(&next, &mut bins, load_failed, &mut error_note);
}

/// Rename one bin: trims, ignores an empty name (the rename reverts),
/// and suffixes a duplicate (`tree_unique_name` over the other bins).
fn commit_bin_rename(
    id: &str,
    draft: &str,
    bins: Signal<BinsFile>,
    load_failed: bool,
    error_note: Signal<String>,
) {
    let wanted = draft.trim().to_string();
    if wanted.is_empty() {
        return;
    }
    apply_bins_change(
        move |file| {
            let existing: Vec<String> = file
                .bins
                .iter()
                .filter(|other| other.id != id)
                .map(|other| other.name.clone())
                .collect();
            let existing_refs: Vec<&str> = existing.iter().map(String::as_str).collect();
            let name = tree_unique_name(&wanted, &existing_refs);
            if let Some(target) = file.bins.iter_mut().find(|other| other.id == id) {
                target.name = name;
            }
        },
        bins,
        load_failed,
        error_note,
    );
}

/// Bins panel: a toolbar button plus the popover holding the hierarchical
/// bin tree, or one bin's item list once a bin is opened. The tree is the
/// saved order walked depth-first (`depth_first`) with a 12px indent per
/// level. Every mutation goes through `persist_bins`, so a failed startup
/// load blocks saving and the note says why.
#[component]
pub(super) fn BinsPanel(
    bins: Signal<BinsFile>,
    bins_load_failed: Signal<bool>,
    /// Open state owned by the Home view so the hub prop is cloned only
    /// while the panel is open.
    panel_open: Signal<bool>,
    hub_path: Signal<String>,
    hub_object: Value,
    selection: Signal<std::collections::HashSet<usize>>,
    items: Vec<GridItem>,
    settings: Signal<Value>,
) -> Element {
    let mut panel_open = panel_open;
    let mut open_bin = use_signal(|| None::<String>);
    let error_note = use_signal(String::new);
    let mut anchor = use_signal(|| (0.0f64, 0.0f64));
    let open_now = *panel_open.read();
    let open_id_now = open_bin.read().clone();
    let load_failed_now = *bins_load_failed.read();
    let note_now = error_note.read().clone();
    let note_display = if !note_now.is_empty() {
        note_now
    } else if load_failed_now {
        t("home.bins.loadFailed")
    } else {
        String::new()
    };

    rsx! {
        button {
            class: "btn",
            "aria-label": "Bins",
            onclick: move |e: MouseEvent| {
                if *panel_open.read() {
                    panel_open.set(false);
                    open_bin.set(None);
                    return;
                }
                let point = (e.client_coordinates().x, e.client_coordinates().y);
                // Keyboard activation reports (0, 0): fall back to the
                // focused button's origin so the panel opens under it.
                let pointer = if point.0 == 0.0 && point.1 == 0.0 {
                    None
                } else {
                    Some(point)
                };
                spawn(async move {
                    let (x, y) = clamped_menu_origin(pointer).await;
                    anchor.set((x, y + 24.0));
                    panel_open.set(true);
                });
            },
            "Bins"
        }
        if open_now {
            {
                let file = bins.read().clone();
                let (anchor_x, anchor_y) = *anchor.read();
                let mut backdrop_close = panel_open;
                let mut backdrop_detail = open_bin;
                let mut esc_close = panel_open;
                let mut esc_detail = open_bin;
                // Detail only while the open id still names a bin: a
                // deleted or hand-edited file falls back to the tree.
                let detail_id = open_id_now
                    .clone()
                    .filter(|id| file.bins.iter().any(|bin| &bin.id == id));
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
                            BinDetail {
                                key: "{id}",
                                bin_id: id,
                                bins,
                                bins_load_failed,
                                error_note,
                                open_bin,
                                hub_path,
                                hub_object: hub_object.clone(),
                                selection,
                                items: items.clone(),
                                settings,
                            }
                        } else {
                            div { class: "playlist-header", "Bins" }
                            if file.bins.is_empty() {
                                p { class: "playlist-empty", {t("home.bins.empty")} }
                            }
                            for (index, depth) in depth_first(&file.bins) {
                                {
                                    let row = file.bins[index].clone();
                                    rsx! {
                                        BinTreeRow {
                                            key: "{row.id}",
                                            bin: row,
                                            depth,
                                            bins,
                                            bins_load_failed,
                                            error_note,
                                            open_bin,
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
                                    "aria-label": t("home.bins.newAria"),
                                    onclick: move |_| {
                                        apply_bins_change(
                                            |file| {
                                                let existing: Vec<String> = file
                                                    .bins
                                                    .iter()
                                                    .map(|bin| bin.name.clone())
                                                    .collect();
                                                let existing_refs: Vec<&str> =
                                                    existing.iter().map(String::as_str).collect();
                                                let name = tree_unique_name("", &existing_refs);
                                                let id = new_tree_bin_id(&file.bins);
                                                file.bins.push(Bin {
                                                    id,
                                                    name,
                                                    parent_id: None,
                                                    items: Vec::new(),
                                                });
                                            },
                                            bins,
                                            load_failed_now,
                                            error_note,
                                        );
                                    },
                                    {t("home.bins.new")}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One bin row in the tree: indented by depth, with the name (opens the
/// bin), add-child, inline rename, parent move (cycle-checked through
/// `can_set_parent`) and the subtree delete confirmation.
#[component]
fn BinTreeRow(
    bin: Bin,
    depth: usize,
    bins: Signal<BinsFile>,
    bins_load_failed: Signal<bool>,
    error_note: Signal<String>,
    open_bin: Signal<Option<String>>,
) -> Element {
    let load_failed = *bins_load_failed.read();
    let mut renaming = use_signal(|| false);
    let mut draft = use_signal(|| bin.name.clone());
    let moving = use_signal(|| false);
    let confirming_delete = use_signal(|| false);

    let id = bin.id.clone();
    let name = bin.name.clone();
    let parent_now = bin.parent_id.clone();
    let item_count = bin.items.len();
    let renaming_now = *renaming.read();
    let draft_now = draft.read().clone();
    let moving_now = *moving.read();
    let confirming_now = *confirming_delete.read();
    let indent = depth * 12;
    let file_now = bins.read().clone();
    let (descendants, subtree_items) = bin_subtree_totals(&file_now.bins, &id);
    let parent_options: Vec<(String, String)> = file_now
        .bins
        .iter()
        .filter(|candidate| can_set_parent(&file_now.bins, &id, Some(candidate.id.as_str())))
        .map(|candidate| (candidate.id.clone(), candidate.name.clone()))
        .collect();
    let confirm_text = bin_delete_confirm(&name, descendants, subtree_items);

    let mut open_row = open_bin;
    let open_row_id = id.clone();
    let add_child = bins;
    let add_child_note = error_note;
    let add_child_id = id.clone();
    let mut cancel_rename = renaming;
    let mut rename_enter = renaming;
    let rename_enter_bins = bins;
    let rename_enter_note = error_note;
    let rename_enter_id = id.clone();
    let mut rename_ok = renaming;
    let rename_ok_bins = bins;
    let rename_ok_note = error_note;
    let rename_ok_id = id.clone();
    let mut open_move = moving;
    let mut close_move = moving;
    let move_bins = bins;
    let move_note = error_note;
    let move_id = id.clone();
    let mut open_confirm = confirming_delete;
    let mut cancel_backdrop = confirming_delete;
    let mut cancel_button = confirming_delete;
    let mut esc_confirm = confirming_delete;
    let mut close_confirm = confirming_delete;
    let delete_bins = bins;
    let delete_note = error_note;
    let delete_id = id.clone();
    let mut close_open_after_delete = open_bin;

    rsx! {
        div {
            class: "playlist-row",
            style: "margin-left: {indent}px;",
            if renaming_now {
                input {
                    class: "field",
                    style: "flex: 1; min-width: 0;",
                    "aria-label": t("home.bins.nameAria"),
                    value: "{draft_now}",
                    autofocus: true,
                    oninput: move |e: FormEvent| draft.set(e.value()),
                    onkeydown: move |e: KeyboardEvent| {
                        match e.key() {
                            Key::Enter => {
                                e.prevent_default();
                                let wanted = draft.read().clone();
                                commit_bin_rename(
                                    &rename_enter_id,
                                    &wanted,
                                    rename_enter_bins,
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
                    onclick: move |_| {
                        let wanted = draft.read().clone();
                        commit_bin_rename(
                            &rename_ok_id,
                            &wanted,
                            rename_ok_bins,
                            load_failed,
                            rename_ok_note,
                        );
                        rename_ok.set(false);
                    },
                    "✓"
                }
            } else if moving_now {
                select {
                    class: "field",
                    style: "flex: 1; min-width: 0;",
                    "aria-label": t("home.bins.moveTargetAria"),
                    onchange: move |e: FormEvent| {
                        let value = e.value();
                        let next = if value.is_empty() { None } else { Some(value) };
                        apply_bins_change(
                            |file| {
                                if can_set_parent(&file.bins, &move_id, next.as_deref()) {
                                    if let Some(target) =
                                        file.bins.iter_mut().find(|other| other.id == move_id)
                                    {
                                        target.parent_id = next.clone();
                                    }
                                }
                            },
                            move_bins,
                            load_failed,
                            move_note,
                        );
                        close_move.set(false);
                    },
                    option { value: "", selected: parent_now.is_none(), {t("home.bins.root")} }
                    for (candidate_id, candidate_name) in parent_options {
                        option {
                            value: "{candidate_id}",
                            selected: parent_now.as_deref() == Some(candidate_id.as_str()),
                            "{candidate_name}"
                        }
                    }
                }
                button {
                    class: "btn btn-icon",
                    title: t("home.bins.cancelMove"),
                    "aria-label": t("home.bins.cancelMove"),
                    onclick: move |_| open_move.set(false),
                    "✕"
                }
            } else {
                button {
                    class: "btn playlist-name",
                    style: "justify-content: flex-start; text-align: left;",
                    title: t("home.bins.open"),
                    onclick: move |_| open_row.set(Some(open_row_id.clone())),
                    "{name}"
                }
                span { class: "meta", "{item_count}" }
                button {
                    class: "btn btn-icon",
                    title: t("home.bins.addChild"),
                    "aria-label": t("home.bins.addChild"),
                    onclick: move |_| {
                        apply_bins_change(
                            |file| {
                                let existing: Vec<String> = file
                                    .bins
                                    .iter()
                                    .map(|bin| bin.name.clone())
                                    .collect();
                                let existing_refs: Vec<&str> =
                                    existing.iter().map(String::as_str).collect();
                                let name = tree_unique_name("", &existing_refs);
                                let id = new_tree_bin_id(&file.bins);
                                file.bins.push(Bin {
                                    id,
                                    name,
                                    parent_id: Some(add_child_id.clone()),
                                    items: Vec::new(),
                                });
                            },
                            add_child,
                            load_failed,
                            add_child_note,
                        );
                    },
                    "＋"
                }
                button {
                    class: "btn btn-icon",
                    title: t("common.rename"),
                    "aria-label": t("common.rename"),
                    onclick: move |_| {
                        draft.set(name.clone());
                        renaming.set(true);
                    },
                    "✎"
                }
                button {
                    class: "btn btn-icon",
                    title: t("home.bins.changeParent"),
                    "aria-label": t("home.bins.changeParent"),
                    onclick: move |_| open_move.set(true),
                    "⇄"
                }
                button {
                    class: "btn btn-icon btn-danger",
                    title: t("common.delete"),
                    "aria-label": t("common.delete"),
                    onclick: move |_| open_confirm.set(true),
                    "🗑"
                }
            }
        }
        if confirming_now {
            div {
                style: "position: fixed; inset: 0; z-index: 70; background: rgba(0,0,0,0.45); display: flex; align-items: center; justify-content: center;",
                onclick: move |_| cancel_backdrop.set(false),
                div {
                    id: "bins-dialog",
                    class: "popover",
                    role: "dialog",
                    "aria-modal": "true",
                    "aria-label": t("home.bins.deleteTitle"),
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
                    crate::focus_trap::FocusTrap { selector: "#bins-dialog".to_string() }
                    h2 { style: "margin-top: 0;", {t("home.bins.deleteTitle")} }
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
                                let doomed = subtree_ids(&bins.read().bins, &delete_id);
                                if close_open_after_delete
                                    .read()
                                    .as_deref()
                                    .is_some_and(|current| doomed.iter().any(|id| id == current))
                                {
                                    close_open_after_delete.set(None);
                                }
                                apply_bins_change(
                                    |file| {
                                        let doomed = subtree_ids(&file.bins, &delete_id);
                                        file.bins
                                            .retain(|other| !doomed.iter().any(|id| id == &other.id));
                                    },
                                    delete_bins,
                                    load_failed,
                                    delete_note,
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

/// One bin's detail inside the panel: back row, name, ▶ (whole bin) and
/// the item rows. 「選択中の動画を追加」 snapshots the gallery's current
/// multi-selection into the bin; with no selection it does nothing.
#[component]
fn BinDetail(
    bin_id: String,
    bins: Signal<BinsFile>,
    bins_load_failed: Signal<bool>,
    error_note: Signal<String>,
    open_bin: Signal<Option<String>>,
    hub_path: Signal<String>,
    hub_object: Value,
    selection: Signal<std::collections::HashSet<usize>>,
    items: Vec<GridItem>,
    settings: Signal<Value>,
) -> Element {
    let load_failed = *bins_load_failed.read();
    let bin_now = bins
        .read()
        .bins
        .iter()
        .find(|bin| bin.id == bin_id)
        .cloned();
    let name = bin_now
        .as_ref()
        .map(|bin| bin.name.clone())
        .unwrap_or_default();
    let bin_items = bin_now
        .as_ref()
        .map(|bin| bin.items.clone())
        .unwrap_or_default();
    let playable = playable_video_count(&bin_items);
    let note = error_note.read().clone();

    let mut back = open_bin;
    let play_bin = bin_now.clone();
    let play_settings = settings;
    let mut play_note = error_note;
    let add_bins = bins;
    let add_note = error_note;
    let add_id = bin_id.clone();
    let add_hub_path = hub_path;
    let add_hub_object = hub_object;
    let add_selection = selection;
    let add_items = items;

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
                    let Some(bin) = play_bin.clone() else { return };
                    // Same playback path as the playlist detail ▶: hand the
                    // bin's items over as a playlist.
                    let playlist = Playlist {
                        id: bin.id,
                        name: bin.name,
                        pinned: false,
                        items: bin.items,
                    };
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
        button {
            class: "btn",
            style: "margin-bottom: 8px;",
            title: t("home.bins.addSelectedTitle"),
            onclick: move |_| {
                let selected = add_selection.read().clone();
                if selected.is_empty() {
                    return;
                }
                let hub_path_now = add_hub_path.read().clone();
                let snapshots = playlist_items_from_selection(
                    &add_items,
                    &selected,
                    &hub_path_now,
                    &add_hub_object,
                    unix_now(),
                );
                if snapshots.is_empty() {
                    return;
                }
                apply_bins_change(
                    |file| {
                        if let Some(target) =
                            file.bins.iter_mut().find(|bin| bin.id == add_id)
                        {
                            for snapshot in snapshots {
                                if !contains_path(&target.items, &snapshot.path) {
                                    target.items.push(snapshot);
                                }
                            }
                        }
                    },
                    add_bins,
                    load_failed,
                    add_note,
                );
            },
            {t("home.bins.addSelected")}
        }
        if !note.is_empty() {
            p { class: "playlist-note", "{note}" }
        }
        if bin_now.is_none() {
            p { class: "playlist-empty", {t("home.bins.notFound")} }
        }
        for item in bin_items {
            BinItemRow {
                key: "{item.path}",
                bin_id: bin_id.clone(),
                item,
                bins,
                bins_load_failed,
                error_note,
                settings,
            }
        }
    }
}

/// One item row in a bin: launch the stored path, remove it from the bin,
/// and show the source hub / missing note. Media files are never touched.
#[component]
fn BinItemRow(
    bin_id: String,
    item: PlaylistItem,
    bins: Signal<BinsFile>,
    bins_load_failed: Signal<bool>,
    error_note: Signal<String>,
    settings: Signal<Value>,
) -> Element {
    let load_failed = *bins_load_failed.read();
    let missing = !Path::new(&item.path).exists();
    let title = item.title.clone();
    let hub_name = hub_display_name(&item.hub_path);
    let is_photo = item.kind == "photo";
    let path = item.path.clone();

    let launch_settings = settings;
    let launch_item = item.clone();
    let button_item = item.clone();
    let mut launch_note = error_note;
    let remove_id = bin_id;
    let remove_path = path;
    let remove_bins = bins;
    let remove_note = error_note;

    rsx! {
        div {
            class: if missing { "playlist-item-row is-missing" } else { "playlist-item-row" },
            // Pointer users can click anywhere on the row; the thumbnail is the
            // keyboard path (WCAG 2.1.1). The title stays plain text so it keeps
            // reading as content rather than part of a button's name.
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
                "aria-label": t_args("home.bins.playAria", &[("title", &title)]),
                onclick: move |e: MouseEvent| {
                    e.stop_propagation();
                    let settings_now = launch_settings.read().clone();
                    match crate::app::launch_playlist_item(&button_item, &settings_now) {
                        Ok(()) => launch_note.set(String::new()),
                        Err(error) => launch_note.set(error),
                    }
                },
                span { class: "playlist-thumb thumb-sm", "aria-hidden": "true",
                    if is_photo { "🖼" } else { "▶" }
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
                title: t("home.bins.removeItem"),
                "aria-label": t("home.bins.removeItem"),
                onclick: move |e: MouseEvent| {
                    e.stop_propagation();
                    apply_bins_change(
                        |file| {
                            if let Some(target) =
                                file.bins.iter_mut().find(|bin| bin.id == remove_id)
                            {
                                if let Some(index) =
                                    playlist_item_index(&target.items, &remove_path)
                                {
                                    target.items.remove(index);
                                }
                            }
                        },
                        remove_bins,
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
    use crate::home::item_at;

    fn tree_bin(id: &str, parent: Option<&str>, items: usize) -> Bin {
        Bin {
            id: id.into(),
            name: id.into(),
            parent_id: parent.map(str::to_string),
            items: (0..items)
                .map(|n| item_at(&format!("C:\\v\\{id}-{n}.mp4"), "video"))
                .collect(),
        }
    }

    #[test]
    fn bin_subtree_totals_counts_descendants_and_every_item() {
        let bins = vec![
            tree_bin("r", None, 1),
            tree_bin("a", Some("r"), 2),
            tree_bin("b", Some("a"), 3),
            tree_bin("x", None, 0),
        ];
        // Descendants exclude the bin itself; items cover the whole subtree.
        assert_eq!(bin_subtree_totals(&bins, "r"), (2, 6));
        assert_eq!(bin_subtree_totals(&bins, "a"), (1, 5));
        assert_eq!(bin_subtree_totals(&bins, "b"), (0, 3));
        assert_eq!(bin_subtree_totals(&bins, "x"), (0, 0));
        assert_eq!(bin_subtree_totals(&bins, "missing"), (0, 0));
    }

    #[test]
    fn bin_delete_confirm_names_counts_and_keeps_media() {
        assert_eq!(
            bin_delete_confirm("旅行", 2, 5),
            "Bin『旅行』を削除しますか？（子孫 Bin 2 件・アイテム 5 件も削除されます。メディアファイルは削除されません）"
        );
    }
}

