//! Lookup search controller: owns the provider-search execution for the
//! metadata lookup dialog — the off-UI-thread worker runtime, the
//! thread + `block_on` bridge to the async provider clients, the API-key
//! source (read from the settings snapshot passed in by the panel) and
//! the TVDB episode-title fetch. The panel (`home/lookup_panel.rs`) keeps
//! only Signals, EventHandler callbacks and rendering; it passes its
//! Signal handles in as parameters and this module never reads them
//! through any global.

use dioxus::prelude::*;
use serde_json::Value;

use crate::i18n::t;
use crate::metadata_lookup::{search_providers, Candidate, ProviderKind, TvdbClient};
use crate::settings::{annict_token, tmdb_api_key, tvdb_api_key};

/// One process-wide worker runtime for lookup searches: the HTTP client
/// keeps its connection pool tied to the runtime that first used it, so
/// every search thread blocks on this same long-lived runtime instead of
/// building and tearing one down per search.
fn lookup_runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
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
pub(crate) fn run_lookup_search(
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
pub(crate) fn fetch_episode_title(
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
