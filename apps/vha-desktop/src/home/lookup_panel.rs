//! Metadata lookup dialog: search one hub item against the configured
//! providers, list the candidates and apply one to the hub element, its
//! genre tags, its extended properties and the series store.

use dioxus::document;
use dioxus::prelude::*;
use serde_json::Value;

use crate::i18n::{t, t_args};
use crate::metadata_lookup::{
    Candidate, MediaKind, ProviderKind, ProviderMode, TvdbClient, default_search_title,
    detect_media_kind_in_path, parse_episode_numbers_in_path, plan_lookup_apply, providers_for_mode,
    search_providers,
};
use crate::series::{
    EpisodeRef, Series, SeriesFile, find_by_external, new_series_id, unique_name as series_unique_name,
    upsert_episode,
};
use crate::settings::{annict_token, tmdb_api_key, tvdb_api_key};
use crate::tags::TagMutation;

use super::series_panel::apply_series_change;
use super::{GridItem, MetaMutation, unix_now};

/// Default search text for the dialog: the file name stripped of its
/// year/resolution/group/extension, the nearest titled folder name when
/// the file name is only an episode marker, falling back to the hub's
/// clean name when neither remains.
fn default_search_query(partial_path: &str, file_name: &str, clean_name: &str) -> String {
    let generated = default_search_title(partial_path, file_name);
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
        ProviderKind::Annict => "home.lookup.provider.annict",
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
/// a search runs are ignored, and an empty provider list is a note, not a
/// request.
fn run_lookup_search(
    providers: Vec<ProviderKind>,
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
    if providers.is_empty() {
        note.set(t("home.lookup.providerNoKey"));
        return;
    }
    let tmdb_key = tmdb_api_key(&settings);
    let tvdb_key = tvdb_api_key(&settings);
    let annict_token = annict_token(&settings);
    searching.set(true);
    note.set(String::new());
    chosen.set(None);
    spawn(async move {
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let result = lookup_runtime().block_on(search_providers(
                &providers,
                &tmdb_key,
                &tvdb_key,
                &annict_token,
                &query,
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

/// Look up one episode's TVDB title in the background and store it as the
/// `episodeTitle` extended property; a failed lookup leaves it unset.
fn fetch_episode_title(
    series_id: String,
    api_key: String,
    season: i64,
    episode: i64,
    hash: String,
    set_property: EventHandler<(String, String, Option<String>)>,
) {
    if api_key.trim().is_empty() {
        return;
    }
    spawn(async move {
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            let result = lookup_runtime().block_on(async {
                let mut client = TvdbClient::new(api_key);
                client.episodes(&series_id).await
            });
            let _ = tx.send(result);
        });
        if let Ok(Ok(episodes)) = rx.await {
            if let Some(title) = episodes.get(&(season, episode)) {
                set_property.call((hash, "episodeTitle".to_string(), Some(title.clone())));
            }
        }
    });
}

/// Apply one candidate: clean name + year through the metadata mutation
/// (one hub save), genres through the tag path, overview/cast/provider id
/// as extended properties, and a TV/anime series upsert. A season/episode
/// the candidate result lacks comes from the file name, and a TVDB series
/// then also stores the matching episode title.
fn apply_lookup_candidate(
    candidate: Candidate,
    item_index: usize,
    item_hash: String,
    item_file_name: String,
    item_partial_path: String,
    kind: MediaKind,
    hub_path: String,
    tvdb_api_key: String,
    series: Signal<SeriesFile>,
    series_load_failed: bool,
    on_meta_mutate: EventHandler<MetaMutation>,
    on_tag_mutate: EventHandler<TagMutation>,
    on_extended_properties_set: EventHandler<(String, String, Option<String>)>,
    mut note: Signal<String>,
    series_note: Signal<String>,
) {
    let plan = plan_lookup_apply(&candidate, kind);
    // File-name and folder hints fill in what the candidate result does
    // not carry.
    let (season, episode) = match (
        parse_episode_numbers_in_path(&item_partial_path, &item_file_name),
        plan.episode,
    ) {
        (_, Some(episode)) => (plan.season, Some(episode)),
        (Some((season, episode)), None) => (season, episode),
        (None, None) => (plan.season, None),
    };
    let title_hash = item_hash.clone();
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
        if candidate.provider == ProviderKind::Tvdb {
            if let Some(number) = episode {
                fetch_episode_title(
                    candidate.id.clone(),
                    tvdb_api_key,
                    season,
                    number,
                    title_hash,
                    on_extended_properties_set,
                );
            }
        }
    }
    note.set(t("home.lookup.applied"));
}

/// Close the dialog and hand keyboard focus back to the app shell: the
/// dialog unmounts, so without this the webview drops focus to `<body>`.
fn close_lookup(mut open: Signal<Option<usize>>) {
    open.set(None);
    spawn(async move {
        let _ = document::eval("document.querySelector('.app')?.focus();").await;
    });
}

/// Lookup dialog for one hub item. The query starts as the file name with
/// its year/resolution/group/extension removed (falling back to the clean
/// name), the kind is detected from the name + tags, and the provider
/// choice starts from the settings default (auto when that provider has
/// no API key). Unavailable providers are disabled with the reason shown.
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
    let kind = detect_media_kind_in_path(&item.partial_path, &item.file_name, &item.tags);
    let kind_label_text = media_kind_label(kind);
    // API-key availability gates the provider choice: the settings
    // screen is the only place to enter a key.
    let settings_now = settings.read().clone();
    let tmdb_available = !tmdb_api_key(&settings_now).trim().is_empty();
    let tvdb_available = !tvdb_api_key(&settings_now).trim().is_empty();
    let annict_available = !annict_token(&settings_now).trim().is_empty();
    let saved_mode =
        ProviderMode::from_setting(&crate::settings::metadata_provider(&settings_now));
    let tvdb_key_for_apply = tvdb_api_key(&settings_now);
    let initial_mode = match saved_mode {
        ProviderMode::Tmdb if !tmdb_available => ProviderMode::Auto,
        ProviderMode::Tvdb if !tvdb_available => ProviderMode::Auto,
        ProviderMode::Annict if !annict_available => ProviderMode::Auto,
        mode => mode,
    };
    let mut provider_mode = use_signal(|| initial_mode);
    let provider_mode_now = *provider_mode.read();
    let active_providers = providers_for_mode(
        provider_mode_now,
        kind,
        tmdb_available,
        tvdb_available,
        annict_available,
    );
    let provider_label_text = if active_providers.is_empty() {
        t("home.lookup.provider.none")
    } else {
        active_providers
            .iter()
            .map(|provider| provider_label(*provider))
            .collect::<Vec<_>>()
            .join(" / ")
    };
    let mut query = use_signal(|| {
        default_search_query(&item.partial_path, &item.file_name, &item.clean_name)
    });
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
    let item_partial_path = item.partial_path.clone();

    let backdrop_close = open;
    let esc_close = open;
    let close_button = open;
    // Each rsx handler moves its own copy (the Vec is not Copy).
    let providers_for_enter = active_providers.clone();
    let providers_for_button = active_providers.clone();

    rsx! {
        div {
            style: "position: fixed; inset: 0; z-index: 70; background: rgba(0,0,0,0.45); display: flex; align-items: center; justify-content: center;",
            onclick: move |_| close_lookup(backdrop_close),
            div {
                id: "lookup-dialog",
                class: "popover",
                role: "dialog",
                "aria-modal": "true",
                "aria-label": t("home.lookup.title"),
                style: "width: min(720px, calc(100vw - 48px)); max-height: calc(100vh - 64px); overflow: auto; box-shadow: var(--shadow-2);",
                onclick: move |e: MouseEvent| e.stop_propagation(),
                onkeydown: move |e: KeyboardEvent| {
                    if e.key() == Key::Escape {
                        e.stop_propagation();
                        close_lookup(esc_close);
                    }
                },
                crate::focus_trap::FocusTrap { selector: "#lookup-dialog".to_string() }
                h2 { style: "margin-top: 0;", {t("home.lookup.title")} }
                p { class: "meta", "{item_file_name}" }
                div { style: "display: flex; gap: 8px; align-items: center; margin-bottom: 8px;",
                    input {
                        class: "field",
                        style: "flex: 1; min-width: 0;",
                        "aria-label": t("home.lookup.query"),
                        placeholder: t("home.lookup.query"),
                        autofocus: true,
                        value: "{query_now}",
                        oninput: move |e: FormEvent| query.set(e.value()),
                        onkeydown: move |e: KeyboardEvent| {
                            if e.key() == Key::Enter {
                                e.prevent_default();
                                run_lookup_search(
                                    providers_for_enter.clone(),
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
                            providers_for_button.clone(),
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
                div { style: "display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin-bottom: 8px;",
                    label { r#for: "lookup-provider", {t("home.lookup.providerLabel")} }
                    select {
                        id: "lookup-provider",
                        class: "field",
                        style: "max-width: 100%;",
                        onchange: move |e: FormEvent| {
                            provider_mode.set(ProviderMode::from_setting(&e.value()));
                        },
                        option {
                            value: "auto",
                            selected: provider_mode_now == ProviderMode::Auto,
                            {t("home.lookup.provider.auto")}
                        }
                        option {
                            value: "tmdb",
                            disabled: !tmdb_available,
                            selected: provider_mode_now == ProviderMode::Tmdb,
                            {t("home.lookup.provider.tmdb")}
                        }
                        option {
                            value: "tvdb",
                            disabled: !tvdb_available,
                            selected: provider_mode_now == ProviderMode::Tvdb,
                            {t("home.lookup.provider.tvdb")}
                        }
                        option {
                            value: "annict",
                            disabled: !annict_available,
                            selected: provider_mode_now == ProviderMode::Annict,
                            {t("home.lookup.provider.annict")}
                        }
                    }
                }
                if !tmdb_available {
                    p { class: "meta",
                        {t_args("home.lookup.providerMissingKey", &[("provider", &t("home.lookup.provider.tmdb"))])}
                    }
                }
                if !tvdb_available {
                    p { class: "meta",
                        {t_args("home.lookup.providerMissingKey", &[("provider", &t("home.lookup.provider.tvdb"))])}
                    }
                }
                if !annict_available {
                    p { class: "meta",
                        {t_args("home.lookup.providerMissingKey", &[("provider", &t("home.lookup.provider.annict"))])}
                    }
                }
                p { class: "meta", {t_args("home.lookup.providers", &[("providers", &provider_label_text)])} }
                div { role: "status",
                    if !note_now.is_empty() {
                        p { class: "playlist-note", "{note_now}" }
                    }
                    if !series_note_now.is_empty() {
                        p { class: "playlist-note", "{series_note_now}" }
                    }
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
                        onclick: move |_| close_lookup(close_button),
                        {t("home.lookup.close")}
                    }
                    button {
                        class: "btn",
                        disabled: chosen_now.is_none(),
                        onclick: {
                            let apply_hash = item_hash.clone();
                            let apply_file_name = item_file_name.clone();
                            let apply_partial_path = item_partial_path.clone();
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
                                    apply_partial_path.clone(),
                                    kind,
                                    hub_path.read().clone(),
                                    tvdb_key_for_apply.clone(),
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
    use serde_json::json;

    #[test]
    fn kind_and_provider_labels_fall_back_to_the_keys_when_untranslated() {
        // The dictionaries are embedded; these keys exist in both files
        // (the i18n equality test covers the pairing).
        assert!(!media_kind_label(MediaKind::Tv).is_empty());
        assert!(!provider_label(ProviderKind::Tvdb).is_empty());
        assert!(!provider_label(ProviderKind::Annict).is_empty());
    }

    #[test]
    fn default_query_falls_back_to_the_clean_name_when_generation_is_empty() {
        assert_eq!(
            default_search_query("", "2010.1080p.mkv", "Some Movie"),
            "Some Movie"
        );
        assert_eq!(
            default_search_query("", "Inception.2010.1080p.mkv", "Inception"),
            "Inception"
        );
        // A file name that is only an episode marker searches the folder.
        assert_eq!(default_search_query("Show/Season 2", "05.mkv", "05"), "Show");
    }

    /// One hub item; only the fields the dialog reads are meaningful.
    fn grid_item() -> GridItem {
        GridItem {
            index: 0,
            hash: "hash".to_string(),
            file_name: "Show.S01E02.1080p.mkv".to_string(),
            clean_name: "Show".to_string(),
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

    /// Wraps `LookupPanel` in a real component scope: its props are
    /// Signals, which must come from `use_signal` during a render.
    #[component]
    fn LookupHarness(
        tmdb_key: String,
        tvdb_key: String,
        annict_token: String,
        default_provider: String,
    ) -> Element {
        let hub_path = use_signal(|| "C:\\hub.vha2".to_string());
        let settings = use_signal(move || {
            json!({
                "appState": {
                    "tmdbApiKey": tmdb_key,
                    "tvdbApiKey": tvdb_key,
                    "annictToken": annict_token,
                    "metadataProvider": default_provider,
                }
            })
        });
        let series = use_signal(SeriesFile::default);
        let series_load_failed = use_signal(|| false);
        let open = use_signal(|| Some(0usize));
        rsx! {
            LookupPanel {
                item: grid_item(),
                hub_path,
                settings,
                series,
                series_load_failed,
                open,
                on_meta_mutate: EventHandler::new(|_: MetaMutation| {}),
                on_tag_mutate: EventHandler::new(|_: TagMutation| {}),
                on_extended_properties_set: EventHandler::new(
                    |_: (String, String, Option<String>)| {},
                ),
            }
        }
    }

    /// The opening tag of the element carrying `needle`.
    fn tag_with<'a>(html: &'a str, needle: &str) -> &'a str {
        let at = html
            .find(needle)
            .unwrap_or_else(|| panic!("missing {needle}: {html}"));
        let start = html[..at].rfind('<').expect("tag start");
        let end = start + html[start..].find('>').expect("tag end");
        &html[start..=end]
    }

    #[test]
    fn lookup_dialog_renders_provider_choice_and_disables_keyless_providers() {
        // TMDb key only: TVDB and Annict stay listed but cannot be
        // chosen.
        let tmdb_only = dioxus_ssr::render_element(rsx! {
            LookupHarness {
                tmdb_key: "fake-tmdb".to_string(),
                tvdb_key: String::new(),
                annict_token: String::new(),
                default_provider: "auto".to_string(),
            }
        });
        assert!(tag_with(&tmdb_only, r#"id="lookup-provider""#).starts_with("<select"));
        assert!(tmdb_only.contains(r#"for="lookup-provider""#), "{tmdb_only}");
        assert!(!tag_with(&tmdb_only, r#"value="auto""#).contains("disabled"));
        assert!(!tag_with(&tmdb_only, r#"value="tmdb""#).contains("disabled"));
        assert!(tag_with(&tmdb_only, r#"value="tvdb""#).contains("disabled"));
        assert!(tag_with(&tmdb_only, r#"value="annict""#).contains("disabled"));

        // Every key: TVDB and Annict become selectable and the saved
        // default preselects one.
        let both = dioxus_ssr::render_element(rsx! {
            LookupHarness {
                tmdb_key: "fake-tmdb".to_string(),
                tvdb_key: "fake-tvdb".to_string(),
                annict_token: "fake-annict".to_string(),
                default_provider: "tvdb".to_string(),
            }
        });
        assert!(!tag_with(&both, r#"value="tvdb""#).contains("disabled"));
        assert!(tag_with(&both, r#"value="tvdb""#).contains("selected"));
        assert!(!tag_with(&both, r#"value="annict""#).contains("disabled"));

        let annict_selected = dioxus_ssr::render_element(rsx! {
            LookupHarness {
                tmdb_key: String::new(),
                tvdb_key: String::new(),
                annict_token: "fake-annict".to_string(),
                default_provider: "annict".to_string(),
            }
        });
        assert!(tag_with(&annict_selected, r#"value="annict""#).contains("selected"));

        // A saved default without its key falls back to auto.
        let fallback = dioxus_ssr::render_element(rsx! {
            LookupHarness {
                tmdb_key: "fake-tmdb".to_string(),
                tvdb_key: String::new(),
                annict_token: String::new(),
                default_provider: "tvdb".to_string(),
            }
        });
        assert!(tag_with(&fallback, r#"value="auto""#).contains("selected"));

        let annict_fallback = dioxus_ssr::render_element(rsx! {
            LookupHarness {
                tmdb_key: "fake-tmdb".to_string(),
                tvdb_key: String::new(),
                annict_token: String::new(),
                default_provider: "annict".to_string(),
            }
        });
        assert!(tag_with(&annict_fallback, r#"value="auto""#).contains("selected"));
    }
}
