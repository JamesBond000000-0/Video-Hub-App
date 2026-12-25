//! Duplicate-management popover panel.

use dioxus::prelude::*;

use crate::i18n::{t, t_args};
use crate::protocol::media_url;
use crate::query::{DupMode, duplicate_groups};

use super::smart_bins_panel::keeper_for_group;
use super::{
    GridItem, MetaMutation, clamped_menu_origin, file_row_duration_label, file_row_size_label,
};

/// Hub-index projection of one duplicate group: `duplicate_groups`
/// indexes the mapped slice, while merge/delete/keeper targets are
/// hub indices. Order (duplicate order) is preserved.
/// Characterized in `mod tests`.
fn group_hub_indices(items: &[GridItem], group: &[usize]) -> Vec<usize> {
    group.iter().map(|&index| items[index].index).collect()
}

/// Non-keeper members of a duplicate group, in duplicate order (the
/// merge/delete target list; empty for a single-member group).
/// Characterized in `mod tests`.
fn group_others(group_hub: &[usize], keeper: usize) -> Vec<usize> {
    group_hub
        .iter()
        .copied()
        .filter(|&index| index != keeper)
        .collect()
}

/// Mode-change reset: switching the duplicate mode regroups
/// everything, so the keeper choices keyed by the old groups' heads
/// are dropped (`overrides` cleared in place); the caller sets the
/// mode first, then calls this under a write guard scoped to the
/// clear alone (original order preserved). Characterized in
/// `mod tests`.
fn regrouped_mode(
    overrides: &mut std::collections::HashMap<usize, usize>,
    new_mode: DupMode,
) -> DupMode {
    // A new mode regroups everything: drop the keeper choices keyed
    // by the old groups' heads.
    overrides.clear();
    new_mode
}

/// Duplicates panel: a toolbar toggle plus the popover grouping the
/// hub's near-duplicates by the chosen mode (length / size / hash). Each
/// group lists its copies (thumbnail, name, duration, size, stars) with
/// a keeper radio; merge folds the others' metadata into the keeper,
/// delete routes the other copies through the grid's existing delete
/// confirmation.
#[component]
pub(super) fn DuplicatesPanel(
    duplicate_panel_open: Signal<bool>,
    duplicate_mode: Signal<DupMode>,
    items: Vec<GridItem>,
    delete_confirm: Signal<Option<Vec<usize>>>,
    on_meta_mutate: EventHandler<MetaMutation>,
) -> Element {
    let mut panel_open = duplicate_panel_open;
    let mut mode = duplicate_mode;
    let mut anchor = use_signal(|| (0.0f64, 0.0f64));
    let keeper_overrides = use_signal(std::collections::HashMap::<usize, usize>::new);
    let open_now = *panel_open.read();
    let mode_now = *mode.read();
    let overrides_now = keeper_overrides.read().clone();
    // Grouping sorts every item: skip it while the panel is closed.
    let groups = if open_now {
        duplicate_groups(&items, mode_now)
    } else {
        Vec::new()
    };

    rsx! {
        button {
            class: "btn",
            "aria-label": t("home.duplicates.title"),
            style: if open_now { "font-weight: bold;" } else { "font-weight: normal;" },
            onclick: move |e: MouseEvent| {
                if *panel_open.read() {
                    panel_open.set(false);
                    return;
                }
                let point = (e.client_coordinates().x, e.client_coordinates().y);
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
            {t("home.duplicates.title")}
        }
        if open_now {
            {
                let (anchor_x, anchor_y) = *anchor.read();
                let mut backdrop_close = panel_open;
                let mut esc_close = panel_open;
                rsx! {
                    div {
                        style: "position: fixed; inset: 0; z-index: 40;",
                        onclick: move |_| backdrop_close.set(false),
                    }
                    div {
                        class: "playlist-panel popover",
                        style: "position: fixed; left: {anchor_x}px; top: {anchor_y}px; z-index: 50; min-width: 360px; max-width: 440px;",
                        tabindex: "0",
                        autofocus: true,
                        onclick: move |e: MouseEvent| e.stop_propagation(),
                        onkeydown: move |e: KeyboardEvent| {
                            if e.key() == Key::Escape {
                                e.stop_propagation();
                                esc_close.set(false);
                            }
                        },
                        div { class: "playlist-header", {t("home.duplicates.title")} }
                        div { style: "display: flex; gap: 12px; align-items: center; margin: 4px 8px 8px;",
                            for (mode_value, mode_label) in [
                                (DupMode::Length, t("home.duplicates.modeLength")),
                                (DupMode::Size, t("home.duplicates.modeSize")),
                                (DupMode::Hash, t("home.duplicates.modeHash")),
                            ] {
                                label { style: "font-size: 12px;",
                                    {
                                        let mut keeper_reset = keeper_overrides;
                                        rsx! {
                                            input {
                                                r#type: "radio",
                                                name: "duplicate-mode",
                                                checked: mode_now == mode_value,
                                                onchange: move |_| {
                                                    mode.set(mode_value);
                                                    { let mut o = keeper_reset.write(); regrouped_mode(&mut o, mode_value); }
                                                },
                                            }
                                            " {mode_label}"
                                        }
                                    }
                                }
                            }
                        }
                        if groups.is_empty() {
                            p { class: "playlist-empty", {t("home.duplicates.empty")} }
                        }
                        for group in groups {
                            {
                                // duplicate_groups indexes the mapped slice;
                                // the merge/delete targets are hub indices.
                                let group_hub: Vec<usize> = group_hub_indices(&items, &group);
                                let keeper = keeper_for_group(&group_hub, &overrides_now);
                                let others: Vec<usize> = group_others(&group_hub, keeper);
                                let group_key = group_hub.first().copied().unwrap_or(0);
                                let rows: Vec<GridItem> =
                                    group.iter().map(|&index| items[index].clone()).collect();
                                let count = rows.len();
                                let merge = on_meta_mutate;
                                let merge_others = others.clone();
                                let mut open_delete = delete_confirm;
                                let delete_targets = others.clone();
                                rsx! {
                                    div {
                                        key: "dup-group-{group_key}",
                                        style: "border: 1px solid var(--border); border-radius: var(--r-sm); padding: var(--sp-2); margin-bottom: var(--sp-2);",
                                        div { style: "font-size: 12px; font-weight: bold; margin-bottom: 4px;", {t_args("home.duplicates.groupCount", &[("count", &count.to_string())])} }
                                        for row in rows {
                                            {
                                                let row_index = row.index;
                                                let mut keeper_click = keeper_overrides;
                                                rsx! {
                                                    label {
                                                        key: "dup-{row_index}",
                                                        style: "display: flex; gap: 8px; align-items: center; margin-bottom: 4px;",
                                                        input {
                                                            r#type: "radio",
                                                            name: "keeper-{group_key}",
                                                            checked: keeper == row_index,
                                                            onchange: move |_| {
                                                                keeper_click.write().insert(group_key, row_index);
                                                            },
                                                        }
                                                        img {
                                                            src: media_url("thumbnails", &row.hash, "jpg"),
                                                            style: "width: 72px; height: 40px; object-fit: cover; border-radius: var(--r-sm);",
                                                            alt: "",
                                                        }
                                                        span { style: "flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;", "{row.file_name}" }
                                                        span { class: "meta", "{file_row_duration_label(&row)}" }
                                                        span { class: "meta", "{file_row_size_label(&row)}" }
                                                        span { class: "meta", "★{row.stars}" }
                                                    }
                                                }
                                            }
                                        }
                                        div { style: "display: flex; gap: 8px; justify-content: flex-end;",
                                            button {
                                                class: "btn",
                                                disabled: others.is_empty(),
                                                onclick: move |_| {
                                                    merge.call(MetaMutation::MergeDuplicates {
                                                        keeper,
                                                        others: merge_others.clone(),
                                                    });
                                                },
                                                {t("home.duplicates.merge")}
                                            }
                                            button {
                                                class: "btn btn-danger",
                                                disabled: others.is_empty(),
                                                onclick: move |_| open_delete.set(Some(delete_targets.clone())),
                                                {t("home.duplicates.deleteOthers")}
                                            }
                                        }
                                    }
                                }
                            }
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

    // Characterization (Task 4): the pure group rules driving the
    // duplicates panel. `keeper_for_group` itself is pinned in
    // smart_bins_panel.rs; these pin the slice-index -> hub-index
    // mapping, the non-keeper target list and the mode-change
    // keeper reset.

    /// One hub item; only the fields the group mapping reads are
    /// meaningful (mirrors the lookup_panel.rs test fixture).
    fn grid_item(index: usize) -> GridItem {
        GridItem {
            index,
            hash: "hash".to_string(),
            file_name: format!("file-{index}.mp4"),
            clean_name: String::new(),
            partial_path: String::new(),
            input_source: 0,
            duration: 0.0,
            screens: 0,
            default_screen: None,
            width: 0,
            height: 0,
            stars: 0.0,
            bitrate: 0.0,
            times_played: 0,
            file_size: 0,
            last_played: 0,
            tags: Vec::new(),
            is_photo: false,
            birthtime: 0.0,
            mtime: 0.0,
            fps: 0.0,
            playlist: None,
            year: None,
            res_bucket: 0.0,
            notes: String::new(),
            duration_display: String::new(),
            file_size_display: String::new(),
            resolution: String::new(),
        }
    }

    #[test]
    fn group_hub_indices_map_slice_positions_to_hub_indices_in_order() {
        // Slice positions index the mapped `items`; hub `index`
        // fields differ whenever the display order is filtered.
        let items = vec![grid_item(10), grid_item(4), grid_item(7), grid_item(12)];
        assert_eq!(group_hub_indices(&items, &[2, 0]), vec![7, 10]);
        assert_eq!(group_hub_indices(&items, &[3, 1]), vec![12, 4]);
        assert_eq!(group_hub_indices(&items, &[1]), vec![4]);
        assert!(group_hub_indices(&items, &[]).is_empty());
    }

    #[test]
    fn group_others_are_every_member_but_the_keeper_in_order() {
        // Default-head keeper: the rest keep duplicate order.
        assert_eq!(group_others(&[4, 9, 12], 4), vec![9, 12]);
        // Override keeper (mid-group): skipped, order preserved.
        assert_eq!(group_others(&[4, 9, 12], 9), vec![4, 12]);
        // Single-member group: nothing to merge/delete (buttons
        // disabled on empty `others`).
        assert!(group_others(&[4], 4).is_empty());
        assert!(group_others(&[], 0).is_empty());
    }

    #[test]
    fn regroup_clears_every_keeper_override_and_returns_the_new_mode() {
        // A mode change regroups everything: ALL keeper overrides
        // (keyed by the old groups' heads) are dropped; nothing
        // else survives besides the new mode itself.
        let mut overrides = std::collections::HashMap::new();
        overrides.insert(4usize, 9usize);
        overrides.insert(20usize, 21usize);
        assert_eq!(regrouped_mode(&mut overrides, DupMode::Size), DupMode::Size);
        assert!(overrides.is_empty());
        // Clearing an already-empty map stays empty; each mode
        // passes through unchanged.
        assert_eq!(
            regrouped_mode(&mut overrides, DupMode::Length),
            DupMode::Length
        );
        assert_eq!(regrouped_mode(&mut overrides, DupMode::Hash), DupMode::Hash);
        assert!(overrides.is_empty());
    }

    #[test]
    fn keeper_selection_through_the_hub_mapping() {
        // End-to-end pin of the panel's per-group derivation:
        // slice group -> hub indices -> keeper (head by default, a
        // still-member override wins, a stale one falls back).
        let items = vec![grid_item(10), grid_item(4), grid_item(7), grid_item(12)];
        let group_hub = group_hub_indices(&items, &[2, 0, 3]); // [7, 10, 12]
        let empty = std::collections::HashMap::new();
        assert_eq!(keeper_for_group(&group_hub, &empty), 7);
        let mut overrides = std::collections::HashMap::new();
        overrides.insert(7, 12);
        assert_eq!(keeper_for_group(&group_hub, &overrides), 12);
        overrides.insert(7, 99); // stale: no longer a member
        assert_eq!(keeper_for_group(&group_hub, &overrides), 7);
    }
}
