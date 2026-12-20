//! Metadata lookup (first slice): guess a file's media kind, choose
//! the provider order, query TMDb / TVDB and cache short-lived
//! results. Every provider returns the common [`Candidate`] shape, so
//! adding one means adding an enum arm and a parser.
//!
//! No UI yet: the settings screen gets the API-key fields and the
//! details pane a search action in the next slice. API keys come from
//! settings (`settings::tmdb_api_key` / `settings::tvdb_api_key`) and
//! are only ever sent in request headers or bodies — never logged or
//! embedded in error text.

#![allow(dead_code)] // no caller yet; the UI wiring is the next slice

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// Lowercase video extensions (without the dot), matching the media
/// scanner's accepted set. A name with any other extension is not a
/// media file at all.
const VIDEO_EXTENSIONS: [&str; 32] = [
    "264", "265", "3g2", "3gp", "asf", "avi", "divx", "flv", "h264", "h265", "hevc", "m2ts",
    "m4a", "m4v", "mkv", "mov", "mp2", "mp4", "mpe", "mpeg", "mpg", "mts", "mxf", "ogg", "ogm",
    "ogv", "rm", "rmvb", "ts", "vob", "webm", "wmv",
];

/// What a file most likely is, used only to pick the provider order
/// and label the search results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Movie,
    Tv,
    Anime,
    Unknown,
}

/// The extension of a file name when it looks like one (last dot,
/// 1-5 ASCII alphanumerics, lowercase). `None` for names without a
/// usable extension, so a dotted title like `Mr. Robot` is not
/// mistaken for an extension.
fn file_extension(file_name: &str) -> Option<String> {
    let (_, extension) = file_name.rsplit_once('.')?;
    let extension = extension.trim().to_ascii_lowercase();
    (!extension.is_empty()
        && extension.len() <= 5
        && extension.chars().all(|c| c.is_ascii_alphanumeric()))
    .then_some(extension)
}

/// Season/episode hints: `S01E02`, `1x02`, `Episode 3` / `Ep. 3`,
/// `Season 1`, `第3話` / `第2期`. The `1x02` arm uses word boundaries so
/// resolution-shaped names (`1920x1080`) never match (a start inside the
/// digits is not a boundary).
fn episode_pattern() -> &'static regex::Regex {
    static PATTERN: OnceLock<regex::Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        regex::Regex::new(
            r"(?i)s\d{1,2}\s*e\d{1,3}|\b\d{1,2}x\d{2}\b|\b(?:episode|ep)\s*\.?\s*\d+|\bseason\s*\d+|第\s*\d+\s*(?:話|期)",
        )
        .expect("episode pattern is valid")
    })
}

/// Guess the media kind from the file name (extension + episode
/// patterns) and tag hints. Anime wins over the generic TV pattern
/// because anime files usually carry season/episode numbering too;
/// a non-video extension wins over everything (it is not a video).
pub fn detect_media_kind(file_name: &str, tags: &[String]) -> MediaKind {
    if let Some(extension) = file_extension(file_name) {
        if !VIDEO_EXTENSIONS.contains(&extension.as_str()) {
            return MediaKind::Unknown;
        }
    }
    let name = file_name.to_lowercase();
    let anime_hint = tags.iter().any(|tag| {
        let tag = tag.to_lowercase();
        tag.contains("anime") || tag.contains("アニメ")
    });
    if anime_hint || name.contains("anime") || name.contains("アニメ") {
        return MediaKind::Anime;
    }
    if episode_pattern().is_match(&name) {
        return MediaKind::Tv;
    }
    MediaKind::Movie
}

/// Metadata provider a [`Candidate`] came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
    Tmdb,
    Tvdb,
}

/// Providers to try for one media kind, best first. An anime-specific
/// provider would only be added to [`ProviderKind`] and placed at the
/// front of the Anime list.
pub fn providers_for(kind: MediaKind) -> &'static [ProviderKind] {
    match kind {
        MediaKind::Movie => &[ProviderKind::Tmdb],
        MediaKind::Tv => &[ProviderKind::Tmdb, ProviderKind::Tvdb],
        MediaKind::Anime => &[ProviderKind::Tvdb, ProviderKind::Tmdb],
        MediaKind::Unknown => &[ProviderKind::Tmdb],
    }
}

/// One search hit, normalized across providers so the UI can show a
/// single result list.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub provider: ProviderKind,
    pub id: String,
    pub title: String,
    pub year: Option<i64>,
    pub kind: MediaKind,
    pub overview: String,
    pub poster_url: Option<String>,
    pub genres: Vec<String>,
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

/// Exponential backoff for rate-limited requests: 500ms, 1s, 2s.
fn retry_delay(attempt: u32) -> Duration {
    RETRY_BASE_DELAY * (1u32 << attempt.min(8))
}

/// Send a request, retrying at most [`MAX_RATE_LIMIT_RETRIES`] times
/// with exponential backoff when the provider answers 429. Requests
/// run one at a time per caller (each search awaits the previous one),
/// so the backoff also spaces the whole client.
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
        tokio::time::sleep(retry_delay(attempt)).await;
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
const TMDB_POSTER_BASE: &str = "https://image.tmdb.org/t/p/w500";

/// Absolute poster URL for a TMDb `poster_path` (the API returns a
/// relative path like `/abc.jpg`); `None` when there is no poster.
fn tmdb_poster_url(path: Option<&str>) -> Option<String> {
    let path = path.filter(|path| !path.is_empty())?;
    Some(format!(
        "{TMDB_POSTER_BASE}/{}",
        path.trim_start_matches('/')
    ))
}

/// TMDb genre id -> display name. Search responses only carry
/// `genre_ids`; this is the stable public id list (movie and TV ids
/// share one match, unknown ids are skipped).
fn tmdb_genre_name(id: i64) -> Option<&'static str> {
    Some(match id {
        28 => "アクション",
        12 => "アドベンチャー",
        16 => "アニメーション",
        35 => "コメディ",
        80 => "犯罪",
        99 => "ドキュメンタリー",
        18 => "ドラマ",
        10751 => "ファミリー",
        14 => "ファンタジー",
        36 => "歴史",
        27 => "ホラー",
        10402 => "音楽",
        9648 => "ミステリー",
        10749 => "ロマンス",
        878 => "SF",
        10770 => "テレビ映画",
        53 => "スリラー",
        10752 => "戦争",
        37 => "西部劇",
        10759 => "アクション＆アドベンチャー",
        10762 => "キッズ",
        10763 => "ニュース",
        10764 => "リアリティ",
        10765 => "SF＆ファンタジー",
        10766 => "ソープオペラ",
        10767 => "トーク",
        10768 => "戦争＆政治",
        _ => return None,
    })
}

fn id_string(item: &Value) -> String {
    match item.get("id") {
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::String(text)) => text.clone(),
        _ => String::new(),
    }
}

fn string_at(item: &Value, key: &str) -> String {
    item.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// First four digits of a date string (`2010-07-16` -> 2010).
fn year_from_date(item: &Value, key: &str) -> Option<i64> {
    let date = item.get(key).and_then(Value::as_str)?;
    date.get(..4)?.parse().ok()
}

/// Parse one `/search/movie` or `/search/tv` response body.
fn parse_tmdb_results(json: &Value, kind: MediaKind) -> Vec<Candidate> {
    let Some(results) = json.get("results").and_then(Value::as_array) else {
        return Vec::new();
    };
    results
        .iter()
        .filter_map(|item| {
            let id = id_string(item);
            let title = {
                let title = string_at(item, "title");
                if title.is_empty() {
                    string_at(item, "name")
                } else {
                    title
                }
            };
            if id.is_empty() || title.is_empty() {
                return None;
            }
            let genres = item
                .get("genre_ids")
                .and_then(Value::as_array)
                .map(|ids| {
                    ids.iter()
                        .filter_map(Value::as_i64)
                        .filter_map(tmdb_genre_name)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            Some(Candidate {
                provider: ProviderKind::Tmdb,
                id,
                title,
                year: year_from_date(item, "release_date")
                    .or_else(|| year_from_date(item, "first_air_date")),
                kind,
                overview: string_at(item, "overview"),
                poster_url: tmdb_poster_url(item.get("poster_path").and_then(Value::as_str)),
                genres,
            })
        })
        .collect()
}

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
    async fn authorized_get(
        &mut self,
        url: &str,
        query: &[(&str, &str)],
    ) -> Result<Value, String> {
        let mut relogged = false;
        loop {
            self.login().await?;
            let token = self
                .token
                .as_ref()
                .map(|(token, _)| token.clone())
                .unwrap_or_default();
            let response = send_with_retry(|| {
                http_client()
                    .get(url)
                    .query(query)
                    .bearer_auth(&token)
            })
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
}

/// TVDB search ids: the numeric `tvdb_id` when present, else the
/// object `id` string.
fn tvdb_id(item: &Value) -> String {
    match item.get("tvdb_id") {
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::String(text)) => text.clone(),
        _ => id_string(item),
    }
}

/// A year that may arrive as a number or a string.
fn year_value(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// Array of strings, tolerating `{ "name": ... }` objects (some
/// endpoints return genres that way).
fn string_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| match item {
                    Value::String(text) => Some(text.clone()),
                    Value::Object(_) => {
                        item.get("name").and_then(Value::as_str).map(str::to_string)
                    }
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parse one `/search` response body (`data` array).
fn parse_tvdb_results(json: &Value, kind: MediaKind) -> Vec<Candidate> {
    let Some(results) = json.get("data").and_then(Value::as_array) else {
        return Vec::new();
    };
    results
        .iter()
        .filter_map(|item| {
            let id = tvdb_id(item);
            let title = {
                let title = string_at(item, "name");
                if title.is_empty() {
                    string_at(item, "name_translated")
                } else {
                    title
                }
            };
            if id.is_empty() || title.is_empty() {
                return None;
            }
            Some(Candidate {
                provider: ProviderKind::Tvdb,
                id,
                title,
                year: item.get("year").and_then(year_value),
                kind,
                overview: string_at(item, "overview"),
                poster_url: item
                    .get("image_url")
                    .and_then(Value::as_str)
                    .filter(|url| !url.is_empty())
                    .map(str::to_string),
                genres: string_list(item.get("genres")),
            })
        })
        .collect()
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

    fn tags(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn detect_movie_from_a_plain_video_name() {
        assert_eq!(
            detect_media_kind("Spirited.Away.2001.1080p.mkv", &[]),
            MediaKind::Movie
        );
        assert_eq!(detect_media_kind("no_extension_title", &[]), MediaKind::Movie);
    }

    #[test]
    fn detect_tv_from_season_episode_patterns() {
        assert_eq!(detect_media_kind("Show.S01E02.1080p.mkv", &[]), MediaKind::Tv);
        assert_eq!(detect_media_kind("Show - Episode 3.mp4", &[]), MediaKind::Tv);
        assert_eq!(detect_media_kind("Show Ep. 4.mkv", &[]), MediaKind::Tv);
        assert_eq!(detect_media_kind("Show 1x02.mkv", &[]), MediaKind::Tv);
        assert_eq!(detect_media_kind("Show Season 2.mp4", &[]), MediaKind::Tv);
        assert_eq!(detect_media_kind("番組 第3話.mp4", &[]), MediaKind::Tv);
        assert_eq!(detect_media_kind("作品 第2期.mkv", &[]), MediaKind::Tv);
    }

    #[test]
    fn detect_keeps_resolution_names_as_movies() {
        assert_eq!(
            detect_media_kind("Some.Movie.1920x1080.mkv", &[]),
            MediaKind::Movie
        );
    }

    #[test]
    fn detect_anime_from_tags_and_names() {
        assert_eq!(
            detect_media_kind("Show.S01E02.mkv", &tags(&["anime"])),
            MediaKind::Anime
        );
        assert_eq!(
            detect_media_kind("作品.第2期.mkv", &tags(&["アニメ"])),
            MediaKind::Anime
        );
        assert_eq!(
            detect_media_kind("My Anime Show S01E01.mkv", &[]),
            MediaKind::Anime
        );
    }

    #[test]
    fn detect_unknown_for_non_video_extensions() {
        assert_eq!(
            detect_media_kind("notes.txt", &tags(&["anime"])),
            MediaKind::Unknown
        );
        assert_eq!(detect_media_kind("cover.jpg", &[]), MediaKind::Unknown);
        assert_eq!(detect_media_kind("subtitle.srt", &[]), MediaKind::Unknown);
    }

    #[test]
    fn providers_follow_media_kind() {
        assert_eq!(providers_for(MediaKind::Movie), &[ProviderKind::Tmdb]);
        assert_eq!(
            providers_for(MediaKind::Tv),
            &[ProviderKind::Tmdb, ProviderKind::Tvdb]
        );
        assert_eq!(
            providers_for(MediaKind::Anime),
            &[ProviderKind::Tvdb, ProviderKind::Tmdb]
        );
        assert_eq!(providers_for(MediaKind::Unknown), &[ProviderKind::Tmdb]);
    }

    const TMDB_MOVIE_JSON: &str = r#"{
        "page": 1,
        "results": [
            {
                "id": 27205,
                "title": "インセプション",
                "release_date": "2010-07-16",
                "overview": "夢の中へ侵入する。",
                "poster_path": "/abc123.jpg",
                "genre_ids": [28, 878, 999999]
            },
            {
                "id": 550,
                "title": "ファイト・クラブ",
                "release_date": "",
                "overview": "",
                "poster_path": null,
                "genre_ids": [18]
            }
        ]
    }"#;

    #[test]
    fn tmdb_movie_json_maps_to_candidates() {
        let json: Value = serde_json::from_str(TMDB_MOVIE_JSON).unwrap();
        let candidates = parse_tmdb_results(&json, MediaKind::Movie);
        assert_eq!(candidates.len(), 2);
        let first = &candidates[0];
        assert_eq!(first.provider, ProviderKind::Tmdb);
        assert_eq!(first.id, "27205");
        assert_eq!(first.title, "インセプション");
        assert_eq!(first.year, Some(2010));
        assert_eq!(first.kind, MediaKind::Movie);
        assert_eq!(first.overview, "夢の中へ侵入する。");
        assert_eq!(first.genres, vec!["アクション", "SF"]);
        assert_eq!(
            first.poster_url.as_deref(),
            Some("https://image.tmdb.org/t/p/w500/abc123.jpg")
        );
        let second = &candidates[1];
        assert_eq!(second.year, None);
        assert_eq!(second.poster_url, None);
        assert_eq!(second.genres, vec!["ドラマ"]);
    }

    #[test]
    fn tmdb_tv_json_maps_to_candidates() {
        let json: Value = serde_json::from_str(
            r#"{"results":[{"id":1399,"name":"ゲーム・オブ・スローンズ","first_air_date":"2011-04-17","overview":"七王国。","poster_path":"/tv.jpg","genre_ids":[18,10765]}]}"#,
        )
        .unwrap();
        let candidates = parse_tmdb_results(&json, MediaKind::Tv);
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].title, "ゲーム・オブ・スローンズ");
        assert_eq!(candidates[0].year, Some(2011));
        assert_eq!(candidates[0].kind, MediaKind::Tv);
        assert_eq!(candidates[0].genres, vec!["ドラマ", "SF＆ファンタジー"]);
    }

    #[test]
    fn tmdb_poster_url_joins_the_base_and_normalizes_the_slash() {
        assert_eq!(
            tmdb_poster_url(Some("/p.jpg")).as_deref(),
            Some("https://image.tmdb.org/t/p/w500/p.jpg")
        );
        assert_eq!(
            tmdb_poster_url(Some("p.jpg")).as_deref(),
            Some("https://image.tmdb.org/t/p/w500/p.jpg")
        );
        assert_eq!(tmdb_poster_url(None), None);
        assert_eq!(tmdb_poster_url(Some("")), None);
    }

    const TVDB_SEARCH_JSON: &str = r#"{
        "status": "success",
        "data": [
            {
                "object_type": "series",
                "id": "series-121361",
                "tvdb_id": 121361,
                "name": "ゲーム・オブ・スローンズ",
                "year": "2011",
                "overview": "七王国。",
                "image_url": "https://artworks.example/tv.jpg",
                "genres": ["ドラマ", "ファンタジー"]
            },
            {
                "object_type": "movie",
                "tvdb_id": "movie-99",
                "name": "別の作品",
                "year": 2000,
                "genres": [{"name": "アクション"}]
            }
        ]
    }"#;

    #[test]
    fn tvdb_search_json_maps_series_and_movies() {
        let json: Value = serde_json::from_str(TVDB_SEARCH_JSON).unwrap();
        let series = parse_tvdb_results(&json, MediaKind::Tv);
        assert_eq!(series.len(), 2);
        assert_eq!(series[0].provider, ProviderKind::Tvdb);
        assert_eq!(series[0].id, "121361");
        assert_eq!(series[0].title, "ゲーム・オブ・スローンズ");
        assert_eq!(series[0].year, Some(2011));
        assert_eq!(series[0].kind, MediaKind::Tv);
        assert_eq!(
            series[0].poster_url.as_deref(),
            Some("https://artworks.example/tv.jpg")
        );
        assert_eq!(series[0].genres, vec!["ドラマ", "ファンタジー"]);
        assert_eq!(series[1].id, "movie-99");
        assert_eq!(series[1].year, Some(2000));
        assert_eq!(series[1].genres, vec!["アクション"]);

        let movies = parse_tvdb_results(&json, MediaKind::Movie);
        assert_eq!(movies[0].kind, MediaKind::Movie);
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
        assert_eq!(crate::settings::tmdb_api_key(&settings), "tmdb-key");
        assert_eq!(crate::settings::tvdb_api_key(&settings), "tvdb-key");
        // Sibling appState keys survive both writes.
        assert_eq!(
            settings.pointer("/appState/language").and_then(Value::as_str),
            Some("ja")
        );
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
        let results = block_on(tmdb_search(&api_key, "Inception", Some(2010)))
            .expect("TMDb search succeeds");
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
            let results = client.search("Inception").await.expect("TVDB search succeeds");
            eprintln!("TVDB returned {} candidates", results.len());
            assert!(!results.is_empty());
        });
    }
}
