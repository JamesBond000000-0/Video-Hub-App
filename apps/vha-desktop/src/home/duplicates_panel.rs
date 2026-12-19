//! Duplicate-management popover panel.

use dioxus::prelude::*;

use crate::i18n::{t, t_args};
use crate::protocol::media_url;
use crate::query::{DupMode, duplicate_groups};

use super::smart_bins_panel::keeper_for_group;
use super::{
    GridItem, MetaMutation, clamped_menu_origin, file_row_duration_label, file_row_size_label,
};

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
                                                    // A new mode regroups everything:
                                                    // drop the keeper choices keyed
                                                    // by the old groups' heads.
                                                    mode.set(mode_value);
                                                    keeper_reset.write().clear();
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
                                let group_hub: Vec<usize> =
                                    group.iter().map(|&index| items[index].index).collect();
                                let keeper = keeper_for_group(&group_hub, &overrides_now);
                                let others: Vec<usize> = group_hub
                                    .iter()
                                    .copied()
                                    .filter(|&index| index != keeper)
                                    .collect();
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
