//! Metadata lookup dialog: search one hub item against the configured
//! providers, list the candidates and apply one to the hub element, its
//! genre tags, its extended properties and the series store.

use dioxus::prelude::*;
use serde_json::Value;

use crate::i18n::{t, t_args};
use crate::metadata_lookup::{
    Candidate, MediaKind, ProviderKind, detect_media_kind, plan_lookup_apply, providers_for,
    search_all_providers, search_query_from_file_name,
};
use crate::series::{
    EpisodeRef, Series, SeriesFile, find_by_external, new_series_id, unique_name as series_unique_name,
    upsert_episode,
};
use crate::settings::{tmdb_api_key, tvdb_api_key};
use crate::tags::TagMutation;

use super::series_panel::apply_series_change;
use super::{GridItem, MetaMutation, unix_now};

/// Default search text for the dialog: the file name stripped of its
/// year/resolution/group/extension, falling back to the hub's clean name
/// when only those tokens remain.
fn default_search_query(file_name: &str, clean_name: &str) -> String {
    let generated = search_query_from_file_name(file_name);
    if generated.trim().is_empty() {
        clean_name.to_string()
    } else {
        generated
    }
}

/// Translated label for a media kind.
fn media_kind_label(kind: MediaKind) -> String {
    t(match kind {
        MediaKind::Movie => "home.lookup.kind.movie",
        MediaKind::Tv => "home.lookup.kind.tv",
        MediaKind::Anime => "home.lookup.kind.anime",
        MediaKind::Unknown => "home.lookup.kind.unknown",
    })
}

/// Translated label for a provider.
fn provider_label(provider: ProviderKind) -> String {
    t(match provider {
        ProviderKind::Tmdb => "home.lookup.provider.tmdb",
        ProviderKind::Tvdb => "home.lookup.provider.tvdb",
    })
}

/// One process-wide worker runtime for lookup searches: the HTTP client
/// keeps its connection pool tied to the runtime that first used it, so
/// every search thread blocks on this same long-lived runtime instead of
/// building and tearing one down per search.
fn lookup_runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> =
        std::sync::OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("lookup worker runtime configuration is valid")
    })
}

/// Start one provider search off the UI thread: the blocking thread runs
/// the async clients on [`lookup_runtime`] and sends the result back
/// through a oneshot channel the UI future awaits. Repeated clicks while
/// a search runs are ignored.
fn run_lookup_search(
    kind: MediaKind,
    query: String,
    settings: Value,
    mut searching: Signal<bool>,
    mut candidates: Signal<Vec<Candidate>>,
    mut chosen: Signal<Option<usize>>,
    mut note: Signal<String>,
) {
    if *searching.read() {
        return;
    }
    let query = query.trim().to_string();
    if query.is_empty() {
        note.set(t("home.lookup.emptyQuery"));
        return;
    }
    let tmdb_key = tmdb_api_key(&settings);
    let tvdb_key = tvdb_api_key(&settings);
    searching.set(true);
    note.set(String::new());
    chosen.set(None);
    spawn(async move {
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let result = lookup_runtime().block_on(search_all_providers(
                &tmdb_key, &tvdb_key, &query, kind,
            ));
            let _ = tx.send(result);
        });
        let result = match rx.await {
            Ok(result) => result,
            Err(error) => Err(error.to_string()),
        };
        searching.set(false);
        match result {
            Ok(found) => {
                if found.is_empty() {
                    note.set(t("home.lookup.noResults"));
                }
                candidates.set(found);
            }
            Err(error) => {
                candidates.set(Vec::new());
                note.set(error);
            }
        }
    });
}

/// Apply one candidate: clean name + year through the metadata mutation
/// (one hub save), genres through the tag path, overview/cast/provider id
/// as extended properties, and a TV/anime series upsert.
fn apply_lookup_candidate(
    candidate: Candidate,
    item_index: usize,
    item_hash: String,
    item_file_name: String,
    kind: MediaKind,
    hub_path: String,
    series: Signal<SeriesFile>,
    series_load_failed: bool,
    on_meta_mutate: EventHandler<MetaMutation>,
    on_tag_mutate: EventHandler<TagMutation>,
    on_extended_properties_set: EventHandler<(String, String, Option<String>)>,
    mut note: Signal<String>,
    series_note: Signal<String>,
) {
    let plan = plan_lookup_apply(&candidate, kind);
    on_meta_mutate.call(MetaMutation::SetLookupMetadata {
        index: item_index,
        clean_name: plan.clean_name.clone(),
        year: plan.year,
    });
    for genre in &plan.genres {
        on_tag_mutate.call(TagMutation::AddTag {
            indices: vec![item_index],
            tag: genre.clone(),
        });
    }
    for (key, value) in &plan.properties {
        on_extended_properties_set.call((
            item_hash.clone(),
            key.clone(),
            Some(value.clone()),
        ));
    }
    if let Some(external) = &plan.series {
        let title = candidate.title.clone();
        let season = plan.season;
        let episode = plan.episode;
        let external = external.clone();
        apply_series_change(
            move |file| {
                let index = match find_by_external(&file.series, &external) {
                    Some(index) => index,
                    None => {
                        let existing: Vec<&str> =
                            file.series.iter().map(|entry| entry.name.as_str()).collect();
                        let name = series_unique_name(&title, &existing);
                        file.series.push(Series {
                            id: new_series_id(&file.series),
                            name,
                            external: Some(external.clone()),
                            seasons: Vec::new(),
                        });
                        file.series.len() - 1
                    }
                };
                upsert_episode(
                    &mut file.series[index],
                    season,
                    EpisodeRef {
                        hash: item_hash,
                        hub_path,
                        file_name: item_file_name,
                        number: episode,
                        added_at: unix_now(),
                    },
                );
            },
            series,
            series_load_failed,
            series_note,
        );
    }
    note.set(t("home.lookup.applied"));
}

/// Lookup dialog for one hub item. The query starts as the file name with
/// its year/resolution/group/extension removed (falling back to the clean
/// name), the kind is detected from the name + tags, and the providers run
/// in `providers_for` order.
#[component]
pub(super) fn LookupPanel(
    item: GridItem,
    hub_path: Signal<String>,
    settings: Signal<Value>,
    series: Signal<SeriesFile>,
    series_load_failed: Signal<bool>,
    /// Target hub index; `None` closes the dialog.
    open: Signal<Option<usize>>,
    on_meta_mutate: EventHandler<MetaMutation>,
    on_tag_mutate: EventHandler<TagMutation>,
    on_extended_properties_set: EventHandler<(String, String, Option<String>)>,
) -> Element {
    let kind = detect_media_kind(&item.file_name, &item.tags);
    let provider_order: Vec<ProviderKind> = providers_for(kind).to_vec();
    let provider_label_text = provider_order
        .iter()
        .map(|provider| provider_label(*provider))
        .collect::<Vec<_>>()
        .join(" / ");
    let kind_label_text = media_kind_label(kind);
    let mut query = use_signal(|| default_search_query(&item.file_name, &item.clean_name));
    let searching = use_signal(|| false);
    let candidates = use_signal(Vec::<Candidate>::new);
    let mut chosen = use_signal(|| None::<usize>);
    let note = use_signal(String::new);
    let series_note = use_signal(String::new);

    let query_now = query.read().clone();
    let searching_now = *searching.read();
    let candidates_now = candidates.read().clone();
    let chosen_now = *chosen.read();
    let note_now = note.read().clone();
    let series_note_now = series_note.read().clone();
    let series_load_failed_now = *series_load_failed.read();
    let item_index = item.index;
    let item_hash = item.hash.clone();
    let item_file_name = item.file_name.clone();

    let mut backdrop_close = open;
    let mut esc_close = open;
    let mut close_button = open;

    rsx! {
        div {
            style: "position: fixed; inset: 0; z-index: 70; background: rgba(0,0,0,0.45); display: flex; align-items: center; justify-content: center;",
            onclick: move |_| backdrop_close.set(None),
            div {
                class: "popover",
                role: "dialog",
                "aria-modal": "true",
                "aria-label": t("home.lookup.title"),
                tabindex: "0",
                autofocus: true,
                style: "width: min(720px, calc(100vw - 48px)); max-height: calc(100vh - 64px); overflow: auto; box-shadow: var(--shadow-2);",
                onclick: move |e: MouseEvent| e.stop_propagation(),
                onkeydown: move |e: KeyboardEvent| {
                    if e.key() == Key::Escape {
                        e.stop_propagation();
                        esc_close.set(None);
                    }
                },
                h2 { style: "margin-top: 0;", {t("home.lookup.title")} }
                p { class: "meta", "{item_file_name}" }
                div { style: "display: flex; gap: 8px; align-items: center; margin-bottom: 8px;",
                    input {
                        class: "field",
                        style: "flex: 1; min-width: 0;",
                        "aria-label": t("home.lookup.query"),
                        placeholder: t("home.lookup.query"),
                        value: "{query_now}",
                        oninput: move |e: FormEvent| query.set(e.value()),
                        onkeydown: move |e: KeyboardEvent| {
                            if e.key() == Key::Enter {
                                e.prevent_default();
                                run_lookup_search(
                                    kind,
                                    query.read().clone(),
                                    settings.read().clone(),
                                    searching,
                                    candidates,
                                    chosen,
                                    note,
                                );
                            }
                        },
                    }
                    button {
                        class: "btn",
                        disabled: searching_now,
                        onclick: move |_| run_lookup_search(
                            kind,
                            query.read().clone(),
                            settings.read().clone(),
                            searching,
                            candidates,
                            chosen,
                            note,
                        ),
                        if searching_now { {t("home.lookup.searching")} } else { {t("home.lookup.search")} }
                    }
                }
                p { class: "meta", {t_args("home.lookup.kind", &[("kind", &kind_label_text)])} }
                p { class: "meta", {t_args("home.lookup.providers", &[("providers", &provider_label_text)])} }
                if !note_now.is_empty() {
                    p { class: "playlist-note", "{note_now}" }
                }
                if !series_note_now.is_empty() {
                    p { class: "playlist-note", "{series_note_now}" }
                }
                for (index, candidate) in candidates_now.iter().enumerate() {
                    {
                        let selected = chosen_now == Some(index);
                        let border = if selected { "var(--accent)" } else { "var(--border)" };
                        let candidate_title = candidate.title.clone();
                        let candidate_year = candidate.year;
                        let candidate_kind = media_kind_label(candidate.kind);
                        let candidate_provider = provider_label(candidate.provider);
                        let candidate_overview = candidate.overview.clone();
                        let candidate_poster = candidate.poster_url.clone();
                        let candidate_key = format!("{}-{}", index, candidate.id);
                        rsx! {
                            button {
                                key: "{candidate_key}",
                                class: "playlist-row",
                                "aria-pressed": selected,
                                style: "display: flex; gap: 8px; width: 100%; text-align: left; border: 1px solid {border}; border-radius: 6px; margin-bottom: 6px;",
                                onclick: move |_| chosen.set(Some(index)),
                                if let Some(url) = candidate_poster {
                                    img {
                                        src: "{url}",
                                        alt: "",
                                        loading: "lazy",
                                        style: "width: 46px; height: 69px; object-fit: cover; flex: none; border-radius: 4px;",
                                    }
                                }
                                span {
                                    style: "display: flex; flex-direction: column; gap: 2px; flex: 1; min-width: 0;",
                                    span {
                                        style: "font-weight: bold;",
                                        "{candidate_title}"
                                        if let Some(year) = candidate_year {
                                            span { class: "meta", " ({year})" }
                                        }
                                    }
                                    span { class: "meta", "{candidate_provider} · {candidate_kind}" }
                                    if !candidate_overview.is_empty() {
                                        span { class: "meta", "{candidate_overview}" }
                                    }
                                }
                            }
                        }
                    }
                }
                div { style: "display: flex; justify-content: flex-end; gap: 8px; margin-top: 8px;",
                    button {
                        class: "btn",
                        onclick: move |_| close_button.set(None),
                        {t("home.lookup.close")}
                    }
                    button {
                        class: "btn",
                        disabled: chosen_now.is_none(),
                        onclick: {
                            let apply_hash = item_hash.clone();
                            let apply_file_name = item_file_name.clone();
                            move |_| {
                                let Some(candidate) = chosen
                                    .read()
                                    .and_then(|index| candidates.read().get(index).cloned())
                                else {
                                    return;
                                };
                                apply_lookup_candidate(
                                    candidate,
                                    item_index,
                                    apply_hash.clone(),
                                    apply_file_name.clone(),
                                    kind,
                                    hub_path.read().clone(),
                                    series,
                                    series_load_failed_now,
                                    on_meta_mutate,
                                    on_tag_mutate,
                                    on_extended_properties_set,
                                    note,
                                    series_note,
                                );
                            }
                        },
                        {t("home.lookup.apply")}
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_and_provider_labels_fall_back_to_the_keys_when_untranslated() {
        // The dictionaries are embedded; these keys exist in both files
        // (the i18n equality test covers the pairing).
        assert!(!media_kind_label(MediaKind::Tv).is_empty());
        assert!(!provider_label(ProviderKind::Tvdb).is_empty());
    }

    #[test]
    fn default_query_falls_back_to_the_clean_name_when_generation_is_empty() {
        assert_eq!(default_search_query("2010.1080p.mkv", "Some Movie"), "Some Movie");
        assert_eq!(
            default_search_query("Inception.2010.1080p.mkv", "Inception"),
            "Inception"
        );
    }
}
