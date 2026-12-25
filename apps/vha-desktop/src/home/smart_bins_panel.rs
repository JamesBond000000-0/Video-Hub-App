//! Smart-bins panel: the saved-filter bins list, its rows and the save
//! path shared by every panel action.

use dioxus::prelude::*;

use crate::i18n::{t, t_args};
use crate::smart_bins::{
    FilterSnapshot, SmartBin, SmartBinsFile, new_bin_id, save_smart_bins,
    unique_name as bin_unique_name,
};

use super::clamped_menu_origin;

/// Persist one smart-bins mutation: mirror it into the in-memory Signal
/// first, then save `smart_bins.json` unless the startup load failed (a
/// malformed file must never be overwritten). A failed save keeps the
/// in-memory state and surfaces the error in the panel note.
fn persist_smart_bins(
    file: &SmartBinsFile,
    smart_bins: &mut Signal<SmartBinsFile>,
    load_failed: bool,
    error_note: &mut Signal<String>,
) {
    smart_bins.set(file.clone());
    if load_failed {
        error_note.set(t("home.smartBins.loadFailed"));
        return;
    }
    let result = match crate::app::smart_bins_config_path() {
        Ok(path) => save_smart_bins(&path, file),
        Err(error) => Err(error),
    };
    match result {
        Ok(()) => error_note.set(String::new()),
        Err(error) => error_note.set(error),
    }
}

/// Apply `change` to a copy of the in-memory smart bins and persist it
/// through `persist_smart_bins` (the one save path every panel action
/// uses).
fn apply_smart_bins_change(
    change: impl FnOnce(&mut SmartBinsFile),
    mut smart_bins: Signal<SmartBinsFile>,
    load_failed: bool,
    mut error_note: Signal<String>,
) {
    let mut next = smart_bins.read().clone();
    change(&mut next);
    persist_smart_bins(&next, &mut smart_bins, load_failed, &mut error_note);
}

/// Rename one smart bin: trims, ignores an empty name (the rename
/// reverts), and suffixes a duplicate (`unique_name` over the others).
fn commit_smart_bin_rename(
    id: &str,
    draft: &str,
    smart_bins: Signal<SmartBinsFile>,
    load_failed: bool,
    error_note: Signal<String>,
) {
    let wanted = draft.trim().to_string();
    if wanted.is_empty() {
        return;
    }
    apply_smart_bins_change(
        move |file| {
            let existing: Vec<String> = file
                .bins
                .iter()
                .filter(|other| other.id != id)
                .map(|other| other.name.clone())
                .collect();
            let existing_refs: Vec<&str> = existing.iter().map(String::as_str).collect();
            let name = bin_unique_name(&wanted, &existing_refs);
            if let Some(target) = file.bins.iter_mut().find(|other| other.id == id) {
                target.name = name;
            }
        },
        smart_bins,
        load_failed,
        error_note,
    );
}

/// Smart-bin indices in display order: pinned first, stable within each
/// group (same shape as the playlists' `sorted_indices`).
fn sorted_bin_indices(bins: &[SmartBin]) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..bins.len()).collect();
    indices.sort_by_key(|&index| !bins[index].pinned);
    indices
}

/// Keeper of one duplicate group (hub `images` indices): the stored
/// override while it is still a member, else the group's head (the
/// first item in duplicate order).
pub(super) fn keeper_for_group(
    group: &[usize],
    overrides: &std::collections::HashMap<usize, usize>,
) -> usize {
    let head = group.first().copied().unwrap_or(0);
    overrides
        .get(&head)
        .copied()
        .filter(|keeper| group.contains(keeper))
        .unwrap_or(head)
}

/// Smart Bins panel: a toolbar button plus the popover listing saved
/// filter snapshots (pinned first). A name click applies the saved
/// filter through the App callback; pin, inline rename and delete
/// mutate `smart_bins.json` through `persist_smart_bins`.
#[component]
pub(super) fn SmartBinsPanel(
    smart_bins: Signal<SmartBinsFile>,
    smart_bins_load_failed: Signal<bool>,
    smart_bins_panel_open: Signal<bool>,
    current_filter: Callback<(), FilterSnapshot>,
    on_apply_smart_bin: EventHandler<FilterSnapshot>,
) -> Element {
    let mut panel_open = smart_bins_panel_open;
    let error_note = use_signal(String::new);
    let mut anchor = use_signal(|| (0.0f64, 0.0f64));
    let open_now = *panel_open.read();
    let load_failed_now = *smart_bins_load_failed.read();
    let note_now = error_note.read().clone();
    let note_display = if !note_now.is_empty() {
        note_now
    } else if load_failed_now {
        t("home.smartBins.loadFailed")
    } else {
        String::new()
    };

    rsx! {
        button {
            class: "btn",
            "aria-label": t("home.smartBins.title"),
            onclick: move |e: MouseEvent| {
                if *panel_open.read() {
                    panel_open.set(false);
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
            {t("home.smartBins.title")}
        }
        if open_now {
            {
                let file = smart_bins.read().clone();
                let order = sorted_bin_indices(&file.bins);
                let (anchor_x, anchor_y) = *anchor.read();
                let mut backdrop_close = panel_open;
                let mut esc_close = panel_open;
                let mut save_bins = smart_bins;
                let mut save_note = error_note;
                let save_filter = current_filter;
                rsx! {
                    div {
                        style: "position: fixed; inset: 0; z-index: 40;",
                        onclick: move |_| backdrop_close.set(false),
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
                            }
                        },
                        div { class: "playlist-header", {t("home.smartBins.title")} }
                        if file.bins.is_empty() {
                            p { class: "playlist-empty", {t("home.smartBins.empty")} }
                        }
                        for index in order {
                            {
                                let row = file.bins[index].clone();
                                rsx! {
                                    SmartBinRow {
                                        key: "{row.id}",
                                        bin: row,
                                        smart_bins,
                                        smart_bins_load_failed,
                                        error_note,
                                        smart_bins_panel_open,
                                        on_apply_smart_bin,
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
                                "aria-label": t("home.smartBins.saveCurrentAria"),
                                onclick: move |_| {
                                    // Ask the App for the live filter state, then
                                    // append a uniquely named bin and persist.
                                    let filter = save_filter.call(());
                                    let mut next = save_bins.read().clone();
                                    let existing: Vec<String> =
                                        next.bins.iter().map(|bin| bin.name.clone()).collect();
                                    let existing_refs: Vec<&str> =
                                        existing.iter().map(String::as_str).collect();
                                    let name = bin_unique_name("", &existing_refs);
                                    let id = new_bin_id(&next.bins);
                                    next.bins.push(SmartBin {
                                        id,
                                        name,
                                        pinned: false,
                                        filter,
                                    });
                                    persist_smart_bins(
                                        &next,
                                        &mut save_bins,
                                        load_failed_now,
                                        &mut save_note,
                                    );
                                },
                                {t("home.smartBins.saveCurrent")}
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One smart bin row inside the panel: pin toggle, name (applies the
/// saved filter and closes the panel), inline rename, and delete with a
/// confirmation modal.
#[component]
fn SmartBinRow(
    bin: SmartBin,
    smart_bins: Signal<SmartBinsFile>,
    smart_bins_load_failed: Signal<bool>,
    error_note: Signal<String>,
    smart_bins_panel_open: Signal<bool>,
    on_apply_smart_bin: EventHandler<FilterSnapshot>,
) -> Element {
    let load_failed = *smart_bins_load_failed.read();
    let mut renaming = use_signal(|| false);
    let mut draft = use_signal(|| bin.name.clone());
    let confirming_delete = use_signal(|| false);

    let id = bin.id.clone();
    let name = bin.name.clone();
    let pinned = bin.pinned;
    let renaming_now = *renaming.read();
    let draft_now = draft.read().clone();
    let confirming_now = *confirming_delete.read();

    let pin_bins = smart_bins;
    let pin_note = error_note;
    let pin_id = id.clone();
    let apply = on_apply_smart_bin;
    let mut close_on_apply = smart_bins_panel_open;
    let apply_filter = bin.filter.clone();
    let name_for_apply = name.clone();
    let mut cancel_rename = renaming;
    let mut rename_enter = renaming;
    let rename_enter_bins = smart_bins;
    let rename_enter_note = error_note;
    let rename_enter_id = id.clone();
    let mut rename_ok = renaming;
    let rename_ok_bins = smart_bins;
    let rename_ok_note = error_note;
    let rename_ok_id = id.clone();
    let mut open_confirm = confirming_delete;
    let mut cancel_backdrop = confirming_delete;
    let mut cancel_button = confirming_delete;
    let mut esc_confirm = confirming_delete;
    let mut close_confirm = confirming_delete;
    let confirm_bins = smart_bins;
    let confirm_note = error_note;
    let confirm_id = id.clone();
    let confirm_text = t_args("home.smartBins.deleteConfirm", &[("name", &name)]);

    rsx! {
        div {
            class: if pinned { "playlist-row is-pinned" } else { "playlist-row" },
            button {
                class: "btn btn-icon playlist-pin",
                title: if pinned { t("common.unpin") } else { t("common.pin") },
                "aria-label": if pinned { t("common.unpin") } else { t("common.pin") },
                onclick: move |_| {
                    apply_smart_bins_change(
                        |file| {
                            if let Some(target) =
                                file.bins.iter_mut().find(|other| other.id == pin_id)
                            {
                                target.pinned = !target.pinned;
                            }
                        },
                        pin_bins,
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
                    "aria-label": t("home.smartBins.nameAria"),
                    value: "{draft_now}",
                    autofocus: true,
                    oninput: move |e: FormEvent| draft.set(e.value()),
                    onkeydown: move |e: KeyboardEvent| {
                        match e.key() {
                            Key::Enter => {
                                e.prevent_default();
                                let wanted = draft.read().clone();
                                commit_smart_bin_rename(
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
                        commit_smart_bin_rename(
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
            } else {
                button {
                    class: "btn playlist-name",
                    style: "justify-content: flex-start; text-align: left;",
                    title: t("home.smartBins.applyFilter"),
                    onclick: move |_| {
                        apply.call(apply_filter.clone());
                        close_on_apply.set(false);
                    },
                    "{name_for_apply}"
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
                    id: "smart-bins-dialog",
                    class: "popover",
                    role: "dialog",
                    "aria-modal": "true",
                    "aria-label": t("home.smartBins.deleteTitle"),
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
                    crate::focus_trap::FocusTrap { selector: "#smart-bins-dialog".to_string() }
                    h2 { style: "margin-top: 0;", {t("home.smartBins.deleteTitle")} }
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
                                apply_smart_bins_change(
                                    |file| file.bins.retain(|other| other.id != confirm_id),
                                    confirm_bins,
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
#[cfg(test)]
mod tests {
    use super::*;

    fn bin(id: &str, pinned: bool) -> SmartBin {
        SmartBin {
            id: id.into(),
            name: id.into(),
            pinned,
            filter: FilterSnapshot::default(),
        }
    }

    #[test]
    fn sorted_bin_indices_pins_first_and_stays_stable() {
        let bins = vec![bin("a", false), bin("b", true), bin("c", false), bin("d", true)];
        // Pinned entries keep their mutual order, then the rest in
        // their original order (stable sort, same as playlists).
        assert_eq!(sorted_bin_indices(&bins), vec![1, 3, 0, 2]);
        assert!(sorted_bin_indices(&[]).is_empty());
    }

    #[test]
    fn keeper_for_group_defaults_to_head_and_keeps_valid_overrides() {
        let group = [4, 9, 12];
        let empty = std::collections::HashMap::new();
        assert_eq!(keeper_for_group(&group, &empty), 4);
        let mut overrides = std::collections::HashMap::new();
        overrides.insert(4, 9);
        assert_eq!(keeper_for_group(&group, &overrides), 9);
        // A stale override (the keeper left the group) falls back to
        // the head.
        overrides.insert(4, 7);
        assert_eq!(keeper_for_group(&group, &overrides), 4);
        // Overrides key off the group's head, not other members.
        let mut other = std::collections::HashMap::new();
        other.insert(9, 12);
        assert_eq!(keeper_for_group(&group, &other), 4);
    }
}

