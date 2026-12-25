//! Metadata lookup: desktop adapter for the core domain module
//! (`vha_core::metadata_lookup`, moved here in Task 15). This file
//! keeps the HTTP half: the TMDb / TVDB / Annict clients, 429
//! retry/backoff, the TVDB token cache and the short-lived query
//! caches. All domain logic (media-kind detection, episode parsing,
//! search-query generation, provider ordering, response parsing,
//! apply-plan computation) lives in core; the existing pub names are
//! kept as thin delegations / type re-exports so call sites
//! (`home/lookup_panel.rs`, `home/series_panel.rs`) are unchanged.
//!
//! API keys come from settings (`settings::tmdb_api_key` /
//! `settings::tvdb_api_key` / `settings::annict_token`) and are only
//! ever sent in request headers or bodies — never logged or embedded
//! in error text.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use vha_core::metadata_lookup as core;

pub use core::{
    default_search_title, detect_media_kind, detect_media_kind_in_path, parse_episode_numbers,
    parse_episode_numbers_in_path, provider_id_key, provider_name, providers_for,
    providers_for_mode, search_query_from_file_name, Candidate, MediaKind, ProviderKind,
    ProviderMode,
};

/// What one candidate apply gesture writes. The shell's shape: the
/// series reference is the series store's own type (below), while the
/// planning itself is core's (see [`plan_lookup_apply`]).
#[derive(Clone, Debug, PartialEq)]
pub struct LookupApplyPlan {
    pub clean_name: String,
    pub year: Option<i64>,
    pub genres: Vec<String>,
    pub properties: Vec<(String, String)>,
    pub series: Option<crate::series::SeriesRef>,
    pub season: i64,
    pub episode: Option<i64>,
}

/// Plan for one chosen candidate, delegated to core. Core plans the
/// series reference as a neutral [`core::SeriesRef`]; this converts it
/// to the series store's type so consumers keep the existing shape.
pub fn plan_lookup_apply(candidate: &Candidate, detected: MediaKind) -> LookupApplyPlan {
    let core_plan = core::plan_lookup_apply(candidate, detected);
    LookupApplyPlan {
        clean_name: core_plan.clean_name,
        year: core_plan.year,
        genres: core_plan.genres,
        properties: core_plan.properties,
        series: core_plan.series.map(|reference| crate::series::SeriesRef {
            provider: reference.provider,
            id: reference.id,
        }),
        season: core_plan.season,
        episode: core_plan.episode,
    }
}

/// Pure provider-response parsers, delegated to core (the production
/// HTTP callers below deserialize through these).
fn parse_tmdb_results(json: &Value, kind: MediaKind) -> Vec<Candidate> {
    core::parse_tmdb_results(json, kind)
}

fn parse_tvdb_results(json: &Value, kind: MediaKind) -> Vec<Candidate> {
    core::parse_tvdb_results(json, kind)
}

fn parse_tvdb_episodes(json: &Value) -> HashMap<(i64, i64), String> {
    core::parse_tvdb_episodes(json)
}

fn annict_search_body(titles: &[String]) -> Value {
    core::annict_search_body(titles)
}

fn graphql_error_text(json: &Value) -> Option<String> {
    core::graphql_error_text(json)
}

fn parse_annict_works(json: &Value) -> Vec<Candidate> {
    core::parse_annict_works(json)
}

/// Search the given providers in order and merge the results (one
/// provider failing does not hide the other's hits; when nothing came
/// back the first error is the result). Duplicate provider/id hits keep
/// the first occurrence.
pub async fn search_providers(
    providers: &[ProviderKind],
    tmdb_api_key: &str,
    tvdb_api_key: &str,
    annict_token: &str,
    query: &str,
) -> Result<Vec<Candidate>, String> {
    let mut candidates = Vec::new();
    let mut errors = Vec::new();
    for provider in providers {
        let result = match provider {
            ProviderKind::Tmdb => tmdb_search(tmdb_api_key, query, None).await,
            ProviderKind::Tvdb => {
                let mut client = TvdbClient::new(tvdb_api_key);
                client.search(query).await
            }
            ProviderKind::Annict => {
                AnnictClient::new(annict_token)
                    .search(&[query.to_string()], MediaKind::Anime)
                    .await
            }
        };
        match result {
            Ok(found) => candidates.extend(found),
            Err(error) => errors.push(error),
        }
    }
    if candidates.is_empty() {
        if let Some(error) = errors.into_iter().next() {
            return Err(error);
        }
    }
    Ok(dedupe_candidates(candidates))
}

/// Keep the first candidate per (provider, id).
fn dedupe_candidates(candidates: Vec<Candidate>) -> Vec<Candidate> {
    let mut seen: Vec<(ProviderKind, String)> = Vec::new();
    candidates
        .into_iter()
        .filter(|candidate| {
            let key = (candidate.provider, candidate.id.clone());
            if seen.contains(&key) {
                false
            } else {
                seen.push(key);
                true
            }
        })
        .collect()
}

// ---------------------------------------------------------------------
// Shared HTTP plumbing: one pooled client, 429 backoff, Japanese errors.
// ---------------------------------------------------------------------

/// Requests time out so a hung API cannot hold a search forever.
fn http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .expect("static HTTP client configuration is valid")
    })
}

const MAX_RATE_LIMIT_RETRIES: u32 = 3;
const RETRY_BASE_DELAY: Duration = Duration::from_millis(500);
/// Upper bound on a server-sent `Retry-After` wait, so a broken header
/// cannot hold the search for hours.
const MAX_RETRY_AFTER: Duration = Duration::from_secs(60);

/// Exponential backoff for rate-limited requests: 500ms, 1s, 2s.
fn retry_delay(attempt: u32) -> Duration {
    RETRY_BASE_DELAY * (1u32 << attempt.min(8))
}

/// Wait before a rate-limit retry: the server's `Retry-After` seconds
/// when it sent a valid one (capped at [`MAX_RETRY_AFTER`]), else the
/// exponential backoff.
fn rate_limit_wait(retry_after: Option<&str>, attempt: u32) -> Duration {
    retry_after
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map(|seconds| Duration::from_secs(seconds).min(MAX_RETRY_AFTER))
        .unwrap_or_else(|| retry_delay(attempt))
}

/// Send a request, retrying at most [`MAX_RATE_LIMIT_RETRIES`] times
/// after the server's `Retry-After` (or exponential backoff) when the
/// provider answers 429. Requests run one at a time per caller (each
/// search awaits the previous one), so the wait also spaces the whole
/// client.
async fn send_with_retry<F>(build: F) -> Result<reqwest::Response, reqwest::Error>
where
    F: Fn() -> reqwest::RequestBuilder,
{
    let mut attempt = 0;
    loop {
        let response = build().send().await?;
        if response.status() != reqwest::StatusCode::TOO_MANY_REQUESTS
            || attempt >= MAX_RATE_LIMIT_RETRIES
        {
            return Ok(response);
        }
        let retry_after = response
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        tokio::time::sleep(rate_limit_wait(retry_after.as_deref(), attempt)).await;
        attempt += 1;
    }
}

/// Japanese message for a transport failure (the usual cause is being
/// offline or the API being unreachable).
fn connection_error(provider: &str, error: &reqwest::Error) -> String {
    format!("{provider} に接続できませんでした（オフラインの可能性があります）: {error}")
}

/// Turn a response into its JSON body, with a clear Japanese error for
/// a rejected key (401) or any other non-success status.
async fn ensure_success(response: reqwest::Response, provider: &str) -> Result<Value, String> {
    let status = response.status();
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(format!(
            "{provider} の認証に失敗しました（401 Unauthorized）。API キーを確認してください。"
        ));
    }
    if !status.is_success() {
        return Err(format!(
            "{provider} のリクエストに失敗しました（HTTP {status}）"
        ));
    }
    response
        .json::<Value>()
        .await
        .map_err(|error| format!("{provider} の応答を読み取れませんでした: {error}"))
}

// ---------------------------------------------------------------------
// Short-lived query cache (same query repeated during one session).
// ---------------------------------------------------------------------

const CACHE_TTL: Duration = Duration::from_secs(300);

struct CachedQuery {
    stored_at: Instant,
    candidates: Vec<Candidate>,
}

/// Small in-memory cache keyed by query text. `Instant` is passed in so
/// expiry is testable without sleeping.
#[derive(Default)]
struct QueryCache {
    entries: HashMap<String, CachedQuery>,
}

impl QueryCache {
    fn get(&self, key: &str, now: Instant) -> Option<Vec<Candidate>> {
        let entry = self.entries.get(key)?;
        (now.saturating_duration_since(entry.stored_at) < CACHE_TTL)
            .then(|| entry.candidates.clone())
    }

    fn put(&mut self, key: &str, candidates: Vec<Candidate>, now: Instant) {
        self.entries
            .retain(|_, entry| now.saturating_duration_since(entry.stored_at) < CACHE_TTL);
        self.entries.insert(
            key.to_string(),
            CachedQuery {
                stored_at: now,
                candidates,
            },
        );
    }
}

// Lazy statics: `HashMap::new` is not const, so the caches initialize on
// first use.
static TMDB_CACHE: LazyLock<Mutex<QueryCache>> =
    LazyLock::new(|| Mutex::new(QueryCache::default()));
static TVDB_CACHE: LazyLock<Mutex<QueryCache>> =
    LazyLock::new(|| Mutex::new(QueryCache::default()));

fn cache_lookup(cache: &Mutex<QueryCache>, key: &str) -> Option<Vec<Candidate>> {
    cache.lock().ok()?.get(key, Instant::now())
}

fn cache_store(cache: &Mutex<QueryCache>, key: &str, candidates: Vec<Candidate>) {
    if let Ok(mut cache) = cache.lock() {
        cache.put(key, candidates, Instant::now());
    }
}

// ---------------------------------------------------------------------
// TMDb
// ---------------------------------------------------------------------

const TMDB_API_BASE: &str = "https://api.themoviedb.org/3";

/// Search TMDb for both movies and TV shows and merge the results.
/// `year` narrows the movie endpoint (`year`) and the TV endpoint
/// (`first_air_date_year`). The API key is sent as a Bearer token.
pub async fn tmdb_search(
    api_key: &str,
    query: &str,
    year: Option<i64>,
) -> Result<Vec<Candidate>, String> {
    if api_key.trim().is_empty() {
        return Err("TMDb の API キーが未設定です。API キーを設定してください。".to_string());
    }
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let cache_key = format!("{query}|{year:?}");
    if let Some(cached) = cache_lookup(&TMDB_CACHE, &cache_key) {
        return Ok(cached);
    }

    let mut candidates = Vec::new();
    for (path, kind, year_param) in [
        ("movie", MediaKind::Movie, "year"),
        ("tv", MediaKind::Tv, "first_air_date_year"),
    ] {
        let request = || {
            let mut request = http_client()
                .get(format!("{TMDB_API_BASE}/search/{path}"))
                .bearer_auth(api_key)
                .query(&[("query", query), ("language", "ja-JP")]);
            if let Some(year) = year {
                request = request.query(&[(year_param, year.to_string())]);
            }
            request
        };
        let response = send_with_retry(request)
            .await
            .map_err(|error| connection_error("TMDb", &error))?;
        let json = ensure_success(response, "TMDb").await?;
        candidates.extend(parse_tmdb_results(&json, kind));
    }
    cache_store(&TMDB_CACHE, &cache_key, candidates.clone());
    Ok(candidates)
}

// ---------------------------------------------------------------------
// TVDB (v4)
// ---------------------------------------------------------------------

const TVDB_API_BASE: &str = "https://api4.thetvdb.com/v4";
/// Cached login token lifetime; a 401 also forces a fresh login, so a
/// shorter server-side expiry only costs one extra round trip.
const TOKEN_TTL_SECS: u64 = 30 * 24 * 60 * 60;
/// Upper bound on episode-list pages fetched for one series.
/// shortcut: the first 50 pages only, raise it if a series can have more.
const MAX_EPISODE_PAGES: u32 = 50;

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

/// A cached token is reusable only while non-empty and not expired
/// (`expires_at` is a Unix timestamp in seconds).
fn token_is_valid(token: &Option<(String, u64)>, now: u64) -> bool {
    match token {
        Some((token, expires_at)) => !token.is_empty() && *expires_at > now,
        None => false,
    }
}

/// TVDB v4 client: logs in once, keeps the token (with an expiry) and
/// reuses it for every search until it expires or the API rejects it.
pub struct TvdbClient {
    api_key: String,
    token: Option<(String, u64)>,
}

impl TvdbClient {
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            api_key: api_key.into(),
            token: None,
        }
    }

    /// Obtain a token (a no-op while the cached one is still valid).
    pub async fn login(&mut self) -> Result<(), String> {
        if self.api_key.trim().is_empty() {
            return Err("TVDB の API キーが未設定です。API キーを設定してください。".to_string());
        }
        if token_is_valid(&self.token, now_unix()) {
            return Ok(());
        }
        let response = send_with_retry(|| {
            http_client()
                .post(format!("{TVDB_API_BASE}/login"))
                .json(&json!({ "apikey": &self.api_key }))
        })
        .await
        .map_err(|error| connection_error("TVDB", &error))?;
        let json = ensure_success(response, "TVDB").await?;
        let token = json
            .pointer("/data/token")
            .and_then(Value::as_str)
            .filter(|token| !token.is_empty())
            .ok_or_else(|| "TVDB のログイン応答に token がありませんでした".to_string())?;
        self.token = Some((token.to_string(), now_unix() + TOKEN_TTL_SECS));
        Ok(())
    }

    /// GET with the cached token; an expired/revoked token (401) is
    /// dropped and the request retried once after a fresh login.
    async fn authorized_get(&mut self, url: &str, query: &[(&str, &str)]) -> Result<Value, String> {
        let mut relogged = false;
        loop {
            self.login().await?;
            let token = self
                .token
                .as_ref()
                .map(|(token, _)| token.clone())
                .unwrap_or_default();
            let response =
                send_with_retry(|| http_client().get(url).query(query).bearer_auth(&token))
                    .await
                    .map_err(|error| connection_error("TVDB", &error))?;
            if response.status() == reqwest::StatusCode::UNAUTHORIZED && !relogged {
                self.token = None;
                relogged = true;
                continue;
            }
            return ensure_success(response, "TVDB").await;
        }
    }

    /// Search series and movies, merged into one candidate list.
    pub async fn search(&mut self, query: &str) -> Result<Vec<Candidate>, String> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(cached) = cache_lookup(&TVDB_CACHE, query) {
            return Ok(cached);
        }
        let mut candidates = Vec::new();
        for (search_type, kind) in [("series", MediaKind::Tv), ("movie", MediaKind::Movie)] {
            let json = self
                .authorized_get(
                    &format!("{TVDB_API_BASE}/search"),
                    &[("query", query), ("type", search_type)],
                )
                .await?;
            candidates.extend(parse_tvdb_results(&json, kind));
        }
        cache_store(&TVDB_CACHE, query, candidates.clone());
        Ok(candidates)
    }

    /// Episode titles of one series in its default season order, keyed by
    /// `(season, number)`. Pages through `/series/{id}/episodes/default`
    /// until an empty page or no next link (a request that carries no
    /// links keeps paging until the empty page, bounded by
    /// [`MAX_EPISODE_PAGES`]).
    pub async fn episodes(
        &mut self,
        series_id: &str,
    ) -> Result<HashMap<(i64, i64), String>, String> {
        if series_id.is_empty() || !series_id.chars().all(|c| c.is_ascii_digit()) {
            return Err("TVDB のシリーズ ID が不正です".to_string());
        }
        let url = format!("{TVDB_API_BASE}/series/{series_id}/episodes/default");
        let mut episodes = HashMap::new();
        for page in 0..MAX_EPISODE_PAGES {
            let page = page.to_string();
            let json = self
                .authorized_get(&url, &[("page", page.as_str())])
                .await?;
            let mut page_episodes = parse_tvdb_episodes(&json);
            let empty = page_episodes.is_empty();
            episodes.extend(page_episodes.drain());
            let has_next = json
                .pointer("/links/next")
                .and_then(Value::as_str)
                .is_none_or(|next| !next.is_empty());
            if empty || !has_next {
                break;
            }
        }
        Ok(episodes)
    }
}

// ---------------------------------------------------------------------
// Annict (GraphQL, anime only)
// ---------------------------------------------------------------------

const ANNICT_GRAPHQL_URL: &str = "https://api.annict.com/graphql";

static ANNICT_CACHE: LazyLock<Mutex<QueryCache>> =
    LazyLock::new(|| Mutex::new(QueryCache::default()));

/// Annict client: a personal access token sent as a Bearer credential.
/// The token is never logged or embedded in error text.
pub struct AnnictClient {
    token: String,
}

impl AnnictClient {
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: token.into(),
        }
    }

    /// Search works by title (kana included). Every hit is an anime
    /// candidate; `kind` does not narrow the query because Annict
    /// carries anime only.
    pub async fn search(
        &self,
        titles: &[String],
        _kind: MediaKind,
    ) -> Result<Vec<Candidate>, String> {
        if self.token.trim().is_empty() {
            return Err(
                "Annict のアクセストークンが未設定です。設定画面でアクセストークンを設定してください。"
                    .to_string(),
            );
        }
        let titles: Vec<String> = titles
            .iter()
            .map(|title| title.trim().to_string())
            .filter(|title| !title.is_empty())
            .collect();
        if titles.is_empty() {
            return Ok(Vec::new());
        }
        let cache_key = titles.join("|");
        if let Some(cached) = cache_lookup(&ANNICT_CACHE, &cache_key) {
            return Ok(cached);
        }
        let body = annict_search_body(&titles);
        let response = send_with_retry(|| {
            http_client()
                .post(ANNICT_GRAPHQL_URL)
                .bearer_auth(&self.token)
                .json(&body)
        })
        .await
        .map_err(|error| connection_error("Annict", &error))?;
        let json = ensure_success(response, "Annict").await?;
        if let Some(errors) = graphql_error_text(&json) {
            return Err(format!("Annict の検索でエラーが返りました: {errors}"));
        }
        let candidates = parse_annict_works(&json);
        cache_store(&ANNICT_CACHE, &cache_key, candidates.clone());
        Ok(candidates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_candidate() -> Candidate {
        Candidate {
            provider: ProviderKind::Tmdb,
            id: "1".to_string(),
            title: "例".to_string(),
            year: Some(2020),
            kind: MediaKind::Movie,
            overview: String::new(),
            poster_url: None,
            genres: Vec::new(),
            cast: Vec::new(),
        }
    }

    /// Minimal single-thread runtime for the async guards and probes
    /// (the app's tokio features have no `macros`).
    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(future)
    }

    #[test]
    fn annict_search_without_a_token_fails_before_the_request() {
        let error = block_on(AnnictClient::new("").search(&["作品".to_string()], MediaKind::Anime))
            .unwrap_err();
        assert!(error.contains("アクセストークン"), "{error}");
    }

    #[test]
    fn annict_search_with_empty_titles_returns_no_candidates() {
        let client = AnnictClient::new("fake-token");
        let results = block_on(client.search(&["  ".to_string()], MediaKind::Anime)).unwrap();
        assert_eq!(results, Vec::new());
    }

    #[test]
    fn query_cache_serves_fresh_entries_and_expires_them() {
        let mut cache = QueryCache::default();
        let now = Instant::now();
        let candidate = sample_candidate();
        cache.put("q", vec![candidate.clone()], now);
        assert_eq!(
            cache.get("q", now + Duration::from_secs(1)),
            Some(vec![candidate])
        );
        assert_eq!(cache.get("q", now + CACHE_TTL), None);
        assert_eq!(cache.get("other", now), None);
    }

    #[test]
    fn query_cache_prunes_expired_entries_on_store() {
        let mut cache = QueryCache::default();
        let now = Instant::now();
        cache.put("old", vec![sample_candidate()], now);
        cache.put("new", vec![sample_candidate()], now + CACHE_TTL);
        assert_eq!(cache.entries.len(), 1);
        assert!(cache.entries.contains_key("new"));
    }

    #[test]
    fn retry_delay_doubles_per_attempt() {
        assert_eq!(retry_delay(0), Duration::from_millis(500));
        assert_eq!(retry_delay(1), Duration::from_millis(1000));
        assert_eq!(retry_delay(2), Duration::from_millis(2000));
    }

    #[test]
    fn retry_after_header_overrides_the_backoff_and_is_capped() {
        assert_eq!(rate_limit_wait(Some("5"), 0), Duration::from_secs(5));
        assert_eq!(rate_limit_wait(Some(" 0 "), 2), Duration::ZERO);
        assert_eq!(rate_limit_wait(Some("3600"), 0), MAX_RETRY_AFTER);
        // Missing / non-numeric values fall back to the backoff.
        assert_eq!(rate_limit_wait(None, 1), Duration::from_secs(1));
        assert_eq!(rate_limit_wait(Some("soon"), 0), Duration::from_millis(500));
    }

    #[test]
    fn cached_token_is_reused_only_before_expiry() {
        let token = Some(("abc".to_string(), 200));
        assert!(token_is_valid(&token, 100));
        assert!(!token_is_valid(&token, 200));
        assert!(!token_is_valid(&None, 0));
        assert!(!token_is_valid(&Some((String::new(), u64::MAX)), 0));
    }

    #[test]
    fn login_with_a_valid_token_skips_the_network() {
        let mut client = TvdbClient {
            api_key: "key".to_string(),
            token: Some(("cached".to_string(), u64::MAX)),
        };
        block_on(client.login()).expect("cached token is accepted");
    }

    #[test]
    fn empty_queries_return_no_candidates_without_a_request() {
        block_on(async {
            assert_eq!(tmdb_search("key", "  ", None).await.unwrap(), Vec::new());
            let mut client = TvdbClient::new("key");
            assert_eq!(client.search("").await.unwrap(), Vec::new());
        });
    }

    #[test]
    fn api_key_helpers_roundtrip_through_settings() {
        let mut settings = json!({"appState": {"language": "ja"}});
        crate::settings::set_tmdb_api_key(&mut settings, "tmdb-key");
        crate::settings::set_tvdb_api_key(&mut settings, "tvdb-key");
        crate::settings::set_annict_token(&mut settings, "annict-token");
        assert_eq!(crate::settings::tmdb_api_key(&settings), "tmdb-key");
        assert_eq!(crate::settings::tvdb_api_key(&settings), "tvdb-key");
        assert_eq!(crate::settings::annict_token(&settings), "annict-token");
        // Sibling appState keys survive both writes.
        assert_eq!(
            settings
                .pointer("/appState/language")
                .and_then(Value::as_str),
            Some("ja")
        );
    }

    #[test]
    fn dedupe_keeps_the_first_provider_id_pair() {
        let mut first = sample_candidate();
        first.title = "first".to_string();
        let mut duplicate = sample_candidate();
        duplicate.title = "duplicate".to_string();
        let mut other_provider = sample_candidate();
        other_provider.provider = ProviderKind::Tvdb;
        let mut other_id = sample_candidate();
        other_id.id = "2".to_string();
        let deduped = dedupe_candidates(vec![first, duplicate, other_provider, other_id]);
        assert_eq!(deduped.len(), 3);
        assert_eq!(deduped[0].title, "first");
        assert_eq!(deduped[1].provider, ProviderKind::Tvdb);
        assert_eq!(deduped[2].id, "2");
    }

    /// Manual probe against the real TMDb API; run only on request:
    /// `$env:TMDB_API_KEY = ...; cargo test --manifest-path apps/vha-desktop/Cargo.toml tmdb_search_manual_probe -- --ignored --nocapture`
    #[test]
    #[ignore = "manual probe: needs TMDB_API_KEY and network access"]
    fn tmdb_search_manual_probe() {
        let Ok(api_key) = std::env::var("TMDB_API_KEY") else {
            eprintln!("TMDB_API_KEY is not set; skipping the manual probe");
            return;
        };
        let results =
            block_on(tmdb_search(&api_key, "Inception", Some(2010))).expect("TMDb search succeeds");
        eprintln!("TMDb returned {} candidates", results.len());
        assert!(!results.is_empty());
    }

    /// Manual probe against the real TVDB API; run only on request:
    /// `$env:TVDB_API_KEY = ...; cargo test --manifest-path apps/vha-desktop/Cargo.toml tvdb_search_manual_probe -- --ignored --nocapture`
    #[test]
    #[ignore = "manual probe: needs TVDB_API_KEY and network access"]
    fn tvdb_search_manual_probe() {
        let Ok(api_key) = std::env::var("TVDB_API_KEY") else {
            eprintln!("TVDB_API_KEY is not set; skipping the manual probe");
            return;
        };
        block_on(async {
            let mut client = TvdbClient::new(api_key);
            client.login().await.expect("TVDB login succeeds");
            let results = client
                .search("Inception")
                .await
                .expect("TVDB search succeeds");
            eprintln!("TVDB returned {} candidates", results.len());
            assert!(!results.is_empty());
        });
    }

    /// Manual probe against the real TVDB API; run only on request:
    /// `$env:TVDB_API_KEY = ...; cargo test --manifest-path apps/vha-desktop/Cargo.toml tvdb_episodes_manual_probe -- --ignored --nocapture`
    #[test]
    #[ignore = "manual probe: needs TVDB_API_KEY and network access"]
    fn tvdb_episodes_manual_probe() {
        let Ok(api_key) = std::env::var("TVDB_API_KEY") else {
            eprintln!("TVDB_API_KEY is not set; skipping the manual probe");
            return;
        };
        block_on(async {
            let mut client = TvdbClient::new(api_key);
            let episodes = client
                .episodes("121361")
                .await
                .expect("TVDB episodes succeed");
            eprintln!("TVDB returned {} episodes", episodes.len());
            assert!(!episodes.is_empty());
        });
    }

    /// Manual probe against the real Annict API; run only on request:
    /// `$env:ANNICT_TOKEN = ...; cargo test --manifest-path apps/vha-desktop/Cargo.toml annict_search_manual_probe -- --ignored --nocapture`
    #[test]
    #[ignore = "manual probe: needs ANNICT_TOKEN and network access"]
    fn annict_search_manual_probe() {
        let Ok(token) = std::env::var("ANNICT_TOKEN") else {
            eprintln!("ANNICT_TOKEN is not set; skipping the manual probe");
            return;
        };
        let results = block_on(
            AnnictClient::new(token).search(&["進撃の巨人".to_string()], MediaKind::Anime),
        )
        .expect("Annict search succeeds");
        eprintln!("Annict returned {} candidates", results.len());
        assert!(!results.is_empty());
    }
}
