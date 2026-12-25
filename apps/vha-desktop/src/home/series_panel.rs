//! Series panel: the series -> season -> episode tree, the detail view
//! (rename, delete, play/remove episodes) and the save path shared by
//! every tree action and the metadata lookup apply.

use dioxus::prelude::*;

use crate::i18n::{t, t_args};
use crate::series::{
    EpisodeRef, SeriesFile, episode_label, save_series, sorted_episodes, sorted_seasons,
    unique_name as series_unique_name,
};

use super::{GridItem, clamped_menu_origin};

/// Persist one series mutation: mirror it into the in-memory Signal
/// first, then save `series.json` unless the startup load failed (a
/// malformed file must never be overwritten). A failed save keeps the
/// in-memory state and surfaces the error in the panel note.
pub(super) fn persist_series(
    file: &SeriesFile,
    series: &mut Signal<SeriesFile>,
    load_failed: bool,
    error_note: &mut Signal<String>,
) {
    series.set(file.clone());
    if load_failed {
        error_note.set(t("home.series.loadFailed"));
        return;
    }
    let result = match crate::app::series_config_path() {
        Ok(path) => save_series(&path, file),
        Err(error) => Err(error),
    };
    match result {
        Ok(()) => error_note.set(String::new()),
        Err(error) => error_note.set(error),
    }
}

/// Apply `change` to a copy of the in-memory series and persist it
/// through [`persist_series`] (the one save path every series action
/// uses).
pub(super) fn apply_series_change(
    change: impl FnOnce(&mut SeriesFile),
    mut series: Signal<SeriesFile>,
    load_failed: bool,
    mut error_note: Signal<String>,
) {
    let mut next = series.read().clone();
    change(&mut next);
    persist_series(&next, &mut series, load_failed, &mut error_note);
}

/// One flattened tree line: the series it belongs to, the nesting depth
/// (12px per level) and what it shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SeriesTreeRow {
    pub series_index: usize,
    pub depth: usize,
    pub kind: SeriesTreeRowKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum SeriesTreeRowKind {
    Series,
    Season { number: i64 },
    Episode { season: i64, hash: String },
}

/// Flatten the saved series into display rows: each series in saved
/// order, then its seasons in number order, then each season's
/// episodes in episode order (`sorted_seasons` / `sorted_episodes`).
pub(super) fn series_tree_rows(file: &SeriesFile) -> Vec<SeriesTreeRow> {
    let mut rows = Vec::new();
    for (series_index, entry) in file.series.iter().enumerate() {
        rows.push(SeriesTreeRow {
            series_index,
            depth: 0,
            kind: SeriesTreeRowKind::Series,
        });
        for season in sorted_seasons(entry) {
            rows.push(SeriesTreeRow {
                series_index,
                depth: 1,
                kind: SeriesTreeRowKind::Season {
                    number: season.number,
                },
            });
            for episode in sorted_episodes(season) {
                rows.push(SeriesTreeRow {
                    series_index,
                    depth: 2,
                    kind: SeriesTreeRowKind::Episode {
                        season: season.number,
                        hash: episode.hash.clone(),
                    },
                });
            }
        }
    }
    rows
}

/// Confirmation copy for deleting a series: names what the delete takes
/// with it and reassures that media files stay.
fn series_delete_confirm(name: &str, episodes: usize) -> String {
    t_args(
        "home.series.deleteConfirm",
        &[("name", name), ("episodes", &episodes.to_string())],
    )
}

/// Episode count across every season.
fn series_episode_count(file: &SeriesFile, index: usize) -> usize {
    file.series
        .get(index)
        .map(|entry| {
            entry
                .seasons
                .iter()
                .map(|season| season.episodes.len())
                .sum()
        })
        .unwrap_or(0)
}

/// Series panel: a toolbar button plus the popover holding the
/// series/season/episode tree, or one series' detail once opened. Every
/// mutation goes through `apply_series_change`, so a failed startup load
/// blocks saving and the note says why.
#[component]
pub(super) fn SeriesPanel(
    series: Signal<SeriesFile>,
    series_load_failed: Signal<bool>,
    /// Open state owned by the Home view (same shape as the Bins panel).
    panel_open: Signal<bool>,
    /// Hub items in the current gallery: the play action resolves an
    /// episode hash to its hub index here.
    items: Vec<GridItem>,
    on_open: EventHandler<(usize, Option<usize>)>,
) -> Element {
    let mut panel_open = panel_open;
    let mut open_series = use_signal(|| None::<String>);
    let error_note = use_signal(String::new);
    let mut anchor = use_signal(|| (0.0f64, 0.0f64));
    let open_now = *panel_open.read();
    let open_id_now = open_series.read().clone();
    let load_failed_now = *series_load_failed.read();
    let note_now = error_note.read().clone();
    let note_display = if !note_now.is_empty() {
        note_now
    } else if load_failed_now {
        t("home.series.loadFailed")
    } else {
        String::new()
    };

    rsx! {
        button {
            class: "btn",
            "aria-label": t("home.series.title"),
            onclick: move |e: MouseEvent| {
                if *panel_open.read() {
                    panel_open.set(false);
                    open_series.set(None);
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
            {t("home.series.title")}
        }
        if open_now {
            {
                let file = series.read().clone();
                let (anchor_x, anchor_y) = *anchor.read();
                let mut backdrop_close = panel_open;
                let mut backdrop_detail = open_series;
                let mut esc_close = panel_open;
                let mut esc_detail = open_series;
                // Detail only while the open id still names a series: a
                // deleted or hand-edited file falls back to the tree.
                let detail_id = open_id_now
                    .clone()
                    .filter(|id| file.series.iter().any(|entry| &entry.id == id));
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
                            SeriesDetail {
                                key: "{id}",
                                series_id: id,
                                series,
                                series_load_failed,
                                error_note,
                                open_series,
                                items: items.clone(),
                                on_open,
                            }
                        } else {
                            div { class: "playlist-header", {t("home.series.title")} }
                            if file.series.is_empty() {
                                p { class: "playlist-empty", {t("home.series.empty")} }
                            }
                            for row in series_tree_rows(&file) {
                                {
                                    let entry = file.series[row.series_index].clone();
                                    let indent = row.depth * 12;
                                    match row.kind {
                                        SeriesTreeRowKind::Series => {
                                            let episode_count = series_episode_count(&file, row.series_index);
                                            let id = entry.id.clone();
                                            let mut open = open_series;
                                            rsx! {
                                                div { key: "series-{id}", class: "playlist-row", style: "margin-left: {indent}px;",
                                                    button {
                                                        class: "btn playlist-name",
                                                        style: "justify-content: flex-start; text-align: left;",
                                                        title: t("home.series.open"),
                                                        onclick: move |_| open.set(Some(id.clone())),
                                                        "{entry.name}"
                                                    }
                                                    span { class: "meta", "{episode_count}" }
                                                }
                                            }
                                        }
                                        SeriesTreeRowKind::Season { number } => {
                                            let season = entry.seasons.iter().find(|season| season.number == number);
                                            let label = season
                                                .and_then(|season| season.name.clone())
                                                .unwrap_or_else(|| t_args("home.series.season", &[("number", &number.to_string())]));
                                            let count = season.map(|season| season.episodes.len()).unwrap_or(0);
                                            rsx! {
                                                div { key: "season-{entry.id}-{number}", class: "playlist-row", style: "margin-left: {indent}px;",
                                                    span { class: "meta", "{label}" }
                                                    span { class: "meta", "{count}" }
                                                }
                                            }
                                        }
                                        SeriesTreeRowKind::Episode { season, hash } => {
                                            let episode = entry
                                                .seasons
                                                .iter()
                                                .find(|entry| entry.number == season)
                                                .and_then(|entry| entry.episodes.iter().find(|episode| episode.hash == hash));
                                            let label = episode.map(|episode| episode_label(season, episode.number)).unwrap_or_default();
                                            let name = episode.map(|episode| episode.file_name.clone()).unwrap_or_default();
                                            rsx! {
                                                div { key: "episode-{entry.id}-{season}-{hash}", class: "playlist-row", style: "margin-left: {indent}px;",
                                                    span { class: "meta", "{label}" }
                                                    span { class: "playlist-item-title", title: "{name}", "{name}" }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            if !note_display.is_empty() {
                                p { class: "playlist-empty", "{note_display}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One series' detail: header (back, name, rename, delete), the episodes
/// in season/episode order, each playable when its hash is in the open
/// hub and removable from the series. Media files are never touched.
#[component]
fn SeriesDetail(
    series_id: String,
    series: Signal<SeriesFile>,
    series_load_failed: Signal<bool>,
    error_note: Signal<String>,
    open_series: Signal<Option<String>>,
    items: Vec<GridItem>,
    on_open: EventHandler<(usize, Option<usize>)>,
) -> Element {
    let load_failed = *series_load_failed.read();
    let entry_now = series
        .read()
        .series
        .iter()
        .find(|entry| entry.id == series_id)
        .cloned();
    let name = entry_now
        .as_ref()
        .map(|entry| entry.name.clone())
        .unwrap_or_default();
    let episodes: Vec<(i64, EpisodeRef)> = entry_now
        .as_ref()
        .map(|entry| {
            let mut episodes = Vec::new();
            for season in sorted_seasons(entry) {
                for episode in sorted_episodes(season) {
                    episodes.push((season.number, episode.clone()));
                }
            }
            episodes
        })
        .unwrap_or_default();
    let note = error_note.read().clone();

    let mut renaming = use_signal(|| false);
    let mut draft = use_signal(|| name.clone());
    let confirming = use_signal(|| false);
    let renaming_now = *renaming.read();
    let draft_now = draft.read().clone();
    let confirming_now = *confirming.read();
    let confirm_text = series_delete_confirm(&name, episodes.len());

    let mut back = open_series;
    let mut rename_enter = renaming;
    let rename_enter_bins = series;
    let rename_enter_note = error_note;
    let rename_enter_id = series_id.clone();
    let mut rename_ok = renaming;
    let rename_ok_bins = series;
    let rename_ok_note = error_note;
    let rename_ok_id = series_id.clone();
    let mut cancel_rename = renaming;
    let mut open_confirm = confirming;
    let mut cancel_backdrop = confirming;
    let mut cancel_button = confirming;
    let mut esc_confirm = confirming;
    let mut close_confirm = confirming;
    let delete_bins = series;
    let delete_note = error_note;
    let delete_id = series_id.clone();
    let mut close_open_after_delete = open_series;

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
        if renaming_now {
            div { style: "display: flex; gap: 8px; margin-bottom: 8px;",
                input {
                    class: "field",
                    style: "flex: 1; min-width: 0;",
                    "aria-label": t("home.series.nameAria"),
                    value: "{draft_now}",
                    autofocus: true,
                    oninput: move |e: FormEvent| draft.set(e.value()),
                    onkeydown: move |e: KeyboardEvent| {
                        match e.key() {
                            Key::Enter => {
                                e.prevent_default();
                                let wanted = draft.read().clone();
                                commit_series_rename(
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
                        commit_series_rename(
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
            }
        }
        if !note.is_empty() {
            p { class: "playlist-note", "{note}" }
        }
        if entry_now.is_none() {
            p { class: "playlist-empty", {t("home.series.notFound")} }
        }
        for (season_number, episode) in episodes {
            {
                let label = episode_label(season_number, episode.number);
                let file_name = episode.file_name.clone();
                let play_hash = episode.hash.clone();
                let remove_hash = episode.hash.clone();
                let play_items = items.clone();
                let mut play_note = error_note;
                let remove_series = series;
                let remove_note = error_note;
                let remove_id = series_id.clone();
                rsx! {
                    div { class: "playlist-item-row",
                        span { class: "playlist-thumb thumb-sm", "aria-hidden": "true", "▶" }
                        div { class: "playlist-item-text",
                            span { class: "playlist-item-title", "{label} · {file_name}" }
                        }
                        button {
                            class: "btn btn-icon",
                            title: t("common.play"),
                            "aria-label": t("common.play"),
                            onclick: move |_| match play_items.iter().find(|item| item.hash == play_hash) {
                                Some(item) => on_open.call((item.index, None)),
                                None => play_note.set(t("home.series.episodeNotInHub")),
                            },
                            "▶"
                        }
                        button {
                            class: "btn btn-icon",
                            title: t("home.series.removeEpisode"),
                            "aria-label": t("home.series.removeEpisode"),
                            onclick: move |_| {
                                let id = remove_id.clone();
                                let hash = remove_hash.clone();
                                apply_series_change(
                                    move |file| {
                                        if let Some(target) =
                                            file.series.iter_mut().find(|entry| entry.id == id)
                                        {
                                            for season in &mut target.seasons {
                                                season.episodes.retain(|entry| entry.hash != hash);
                                            }
                                            target.seasons.retain(|season| !season.episodes.is_empty());
                                        }
                                    },
                                    remove_series,
                                    load_failed,
                                    remove_note,
                                );
                            },
                            "✕"
                        }
                    }
                }
            }
        }
        if confirming_now {
            div {
                style: "position: fixed; inset: 0; z-index: 70; background: rgba(0,0,0,0.45); display: flex; align-items: center; justify-content: center;",
                onclick: move |_| cancel_backdrop.set(false),
                div {
                    id: "series-dialog",
                    class: "popover",
                    role: "dialog",
                    "aria-modal": "true",
                    "aria-label": t("home.series.deleteTitle"),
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
                    crate::focus_trap::FocusTrap { selector: "#series-dialog".to_string() }
                    h2 { style: "margin-top: 0;", {t("home.series.deleteTitle")} }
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
                                let id = delete_id.clone();
                                close_open_after_delete.set(None);
                                apply_series_change(
                                    move |file| {
                                        file.series.retain(|entry| entry.id != id);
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

/// Rename one series: trims, ignores an empty name (the rename reverts),
/// and suffixes a duplicate (`series::unique_name` over the others).
fn commit_series_rename(
    id: &str,
    draft: &str,
    series: Signal<SeriesFile>,
    load_failed: bool,
    error_note: Signal<String>,
) {
    let wanted = draft.trim().to_string();
    if wanted.is_empty() {
        return;
    }
    apply_series_change(
        move |file| {
            let existing: Vec<String> = file
                .series
                .iter()
                .filter(|other| other.id != id)
                .map(|other| other.name.clone())
                .collect();
            let existing_refs: Vec<&str> = existing.iter().map(String::as_str).collect();
            let name = series_unique_name(&wanted, &existing_refs);
            if let Some(target) = file.series.iter_mut().find(|other| other.id == id) {
                target.name = name;
            }
        },
        series,
        load_failed,
        error_note,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::series::{Season, Series};

    fn episode(hash: &str, number: Option<i64>) -> EpisodeRef {
        EpisodeRef {
            hash: hash.into(),
            hub_path: "C:\\hub".into(),
            file_name: format!("{hash}.mp4"),
            number,
            added_at: 0,
        }
    }

    #[test]
    fn tree_rows_walk_series_seasons_and_episodes_in_order() {
        let file = SeriesFile {
            version: 1,
            series: vec![
                Series {
                    id: "s1".into(),
                    name: "A".into(),
                    external: None,
                    seasons: vec![
                        Season {
                            number: 2,
                            name: None,
                            episodes: vec![episode("a2", Some(1)), episode("a1", Some(2))],
                        },
                        Season {
                            number: 1,
                            name: None,
                            episodes: vec![episode("b", None), episode("c", Some(1))],
                        },
                    ],
                },
                Series {
                    id: "s2".into(),
                    name: "B".into(),
                    external: None,
                    seasons: Vec::new(),
                },
            ],
        };
        let rows = series_tree_rows(&file);
        let kinds: Vec<(&usize, usize, String)> = rows
            .iter()
            .map(|row| {
                let label = match &row.kind {
                    SeriesTreeRowKind::Series => "series".to_string(),
                    SeriesTreeRowKind::Season { number } => format!("season {number}"),
                    SeriesTreeRowKind::Episode { season, hash } => {
                        format!("episode {season}/{hash}")
                    }
                };
                (&row.series_index, row.depth, label)
            })
            .collect();
        assert_eq!(
            kinds,
            vec![
                (&0, 0, "series".to_string()),
                (&0, 1, "season 1".to_string()),
                (&0, 2, "episode 1/c".to_string()),
                (&0, 2, "episode 1/b".to_string()),
                (&0, 1, "season 2".to_string()),
                (&0, 2, "episode 2/a2".to_string()),
                (&0, 2, "episode 2/a1".to_string()),
                (&1, 0, "series".to_string()),
            ]
        );
    }

    #[test]
    fn tree_rows_follow_parsed_season_and_episode_numbers() {
        use crate::metadata_lookup::parse_episode_numbers;
        use crate::series::upsert_episode;

        let mut entry = Series {
            id: "s".into(),
            name: "Show".into(),
            external: None,
            seasons: Vec::new(),
        };
        // Saved out of order: the tree must sort by the parsed numbers.
        for file_name in ["Show.S02E05.mkv", "Show.S01E10.mkv", "Show.S01E02.mkv"] {
            let (season, number) =
                parse_episode_numbers(file_name).expect("the file name carries numbers");
            upsert_episode(
                &mut entry,
                season,
                EpisodeRef {
                    hash: file_name.into(),
                    hub_path: "C:\\hub".into(),
                    file_name: file_name.into(),
                    number,
                    added_at: 0,
                },
            );
        }
        let file = SeriesFile {
            version: 1,
            series: vec![entry],
        };
        let rows: Vec<String> = series_tree_rows(&file)
            .iter()
            .map(|row| match &row.kind {
                SeriesTreeRowKind::Series => "series".to_string(),
                SeriesTreeRowKind::Season { number } => format!("season {number}"),
                SeriesTreeRowKind::Episode { season, hash } => format!("{season}/{hash}"),
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                "series",
                "season 1",
                "1/Show.S01E02.mkv",
                "1/Show.S01E10.mkv",
                "season 2",
                "2/Show.S02E05.mkv",
            ]
        );
    }

    #[test]
    fn delete_confirm_names_the_series_and_keeps_media() {
        assert_eq!(
            series_delete_confirm("冬のアニメ", 3),
            "シリーズ『冬のアニメ』を削除しますか？（エピソード 3 件の登録も外れます。メディアファイルは削除されません）"
        );
    }
}
