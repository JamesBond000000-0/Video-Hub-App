//! Metadata lookup: guess a file's media kind, choose the provider
//! order, build the search query from a file name, query TMDb / TVDB /
//! Annict and cache short-lived results. Every provider returns the
//! common [`Candidate`] shape, so adding one means adding an enum arm
//! and a parser. [`plan_lookup_apply`] turns one chosen candidate into
//! the metadata the details-pane lookup dialog applies.
//!
//! API keys come from settings (`settings::tmdb_api_key` /
//! `settings::tvdb_api_key` / `settings::annict_token`) and are only
//! ever sent in request headers or bodies — never logged or embedded
//! in error text.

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
/// digits is not a boundary). The named groups are read by
/// [`parse_episode_numbers`]; detection only asks whether any arm matches.
fn episode_pattern() -> &'static regex::Regex {
    static PATTERN: OnceLock<regex::Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        regex::Regex::new(
            r"(?i)s(?P<season>\d{1,2})\s*e(?P<episode>\d{1,3})|\b(?P<cross_season>\d{1,2})x(?P<cross_episode>\d{2})\b|\b(?:episode|ep)\s*\.?\s*(?P<ep_number>\d+)|\bseason\s*(?P<season_only>\d+)|第\s*(?P<jp_number>\d+)\s*(?P<jp_marker>話|期)",
        )
        .expect("episode pattern is valid")
    })
}

/// Decimal digits as a number, accepting full-width digits (`１２`): the
/// regex `\d` matches them but `str::parse` would not. `None` for a
/// non-digit or an overflow.
fn parse_digits(text: &str) -> Option<i64> {
    text.chars().try_fold(0i64, |value, character| {
        let digit = match character {
            '0'..='9' => character as i64 - '0' as i64,
            '０'..='９' => character as i64 - '０' as i64,
            _ => return None,
        };
        value.checked_mul(10)?.checked_add(digit)
    })
}

/// Keep the strongest episode hint: lower rank wins, an earlier match
/// wins at the same rank.
fn keep_episode_hint(
    best: &mut Option<(u8, Option<i64>, i64)>,
    rank: u8,
    season: Option<i64>,
    episode: i64,
) {
    if best.is_none_or(|(best_rank, _, _)| rank < best_rank) {
        *best = Some((rank, season, episode));
    }
}

/// Keep the strongest season-only hint (same rule).
fn keep_season_hint(best: &mut Option<(u8, i64)>, rank: u8, season: i64) {
    if best.is_none_or(|(best_rank, _)| rank < best_rank) {
        *best = Some((rank, season));
    }
}

/// Season/episode hints read from one text. `season` is `Some` only when
/// the text named one explicitly; the season 1 default is applied by
/// [`resolve_episode_hints`].
#[derive(Clone, Copy, Default)]
struct EpisodeHints {
    season: Option<i64>,
    episode: Option<i64>,
}

/// Common parser behind [`parse_episode_numbers`] and
/// [`parse_episode_numbers_in_path`]: the strongest hint wins (`SxxEyy`
/// first, then `1x02`, `Ep`/`Episode`, `第N話`), and a season-only hint
/// fills the season of an episode hint that has none (`作品 第2期 第3話`
/// -> season 2, episode 3).
fn parse_episode_hints(text: &str) -> EpisodeHints {
    let mut best_episode: Option<(u8, Option<i64>, i64)> = None;
    let mut best_season: Option<(u8, i64)> = None;
    for captures in episode_pattern().captures_iter(text) {
        if let (Some(season), Some(episode)) =
            (captures.name("season"), captures.name("episode"))
        {
            let (Some(season), Some(episode)) =
                (parse_digits(season.as_str()), parse_digits(episode.as_str()))
            else {
                continue;
            };
            keep_episode_hint(&mut best_episode, 0, Some(season), episode);
        } else if let (Some(season), Some(episode)) = (
            captures.name("cross_season"),
            captures.name("cross_episode"),
        ) {
            let (Some(season), Some(episode)) =
                (parse_digits(season.as_str()), parse_digits(episode.as_str()))
            else {
                continue;
            };
            keep_episode_hint(&mut best_episode, 1, Some(season), episode);
        } else if let Some(number) = captures.name("ep_number") {
            if let Some(number) = parse_digits(number.as_str()) {
                keep_episode_hint(&mut best_episode, 2, None, number);
            }
        } else if let Some(number) = captures.name("season_only") {
            if let Some(number) = parse_digits(number.as_str()) {
                keep_season_hint(&mut best_season, 4, number);
            }
        } else if let Some(number) = captures.name("jp_number") {
            let Some(number) = parse_digits(number.as_str()) else {
                continue;
            };
            if captures
                .name("jp_marker")
                .is_some_and(|marker| marker.as_str() == "期")
            {
                keep_season_hint(&mut best_season, 5, number);
            } else {
                keep_episode_hint(&mut best_episode, 3, None, number);
            }
        }
    }
    match best_episode {
        Some((_, season, episode)) => EpisodeHints {
            season: season.or_else(|| best_season.map(|(_, season)| season)),
            episode: Some(episode),
        },
        None => EpisodeHints {
            season: best_season.map(|(_, season)| season),
            episode: None,
        },
    }
}

/// `(season, episode)` from hints, defaulting a season-less episode to
/// season 1 (`第3話` alone -> season 1). `None` when there is no hint.
fn resolve_episode_hints(hints: EpisodeHints) -> Option<(i64, Option<i64>)> {
    match (hints.season, hints.episode) {
        (Some(season), Some(episode)) => Some((season, Some(episode))),
        (Some(season), None) => Some((season, None)),
        (None, Some(episode)) => Some((1, Some(episode))),
        (None, None) => None,
    }
}

/// Season and episode numbers named by a file name: `(season, episode)`
/// for `S01E02`, `1x02`, `Ep. 3` / `Episode 3` or `第3話`, and
/// `(season, None)` for a bare `Season 1` / `第2期`. The strongest hint
/// wins (`SxxEyy` first, then `1x02`, `Ep`/`Episode`, `第N話`), and a
/// season-only hint fills the season of an episode hint that has none
/// (`作品 第2期 第3話` -> season 2, episode 3; `第3話` alone -> season 1).
/// `None` when the name carries no hint; a year (`2010`) or a resolution
/// (`1920x1080`) is not one.
// The app calls the path-aware variant; this stays the file-name-only
// entry point (and its tests).
#[allow(dead_code)]
pub fn parse_episode_numbers(file_name: &str) -> Option<(i64, Option<i64>)> {
    resolve_episode_hints(parse_episode_hints(file_name))
}

/// Season hints a folder segment carries on its own: `S02` or
/// `2nd Season` (the shared pattern already reads `Season 2` and
/// `第2期`).
fn folder_season_pattern() -> &'static regex::Regex {
    static PATTERN: OnceLock<regex::Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        regex::Regex::new(
            r"(?i)\bs(?P<season>\d{1,2})\b|(?P<ordinal>\d{1,2})\s*(?:st|nd|rd|th)\s*season",
        )
        .expect("folder season pattern is valid")
    })
}

/// First season named by one folder segment through
/// [`folder_season_pattern`].
fn folder_season_hint(segment: &str) -> Option<i64> {
    let captures = folder_season_pattern().captures(segment)?;
    let number = captures
        .name("season")
        .or_else(|| captures.name("ordinal"))?;
    parse_digits(number.as_str())
}

/// Folder segments of a partialPath as hints, nearest to the file first
/// (separators `/` and `\\` both occur in hub data). Each field stops at
/// its first match, so a closer `Season 2` beats an outer `Season 1`.
fn parse_folder_hints(partial_path: &str) -> EpisodeHints {
    let mut hints = EpisodeHints::default();
    for segment in partial_path.split(['/', '\\']).rev() {
        let segment = segment.trim();
        if segment.is_empty() {
            continue;
        }
        let segment_hints = parse_episode_hints(segment);
        if hints.season.is_none() {
            hints.season = segment_hints
                .season
                .or_else(|| folder_season_hint(segment));
        }
        if hints.episode.is_none() {
            hints.episode = segment_hints.episode;
        }
        if hints.season.is_some() && hints.episode.is_some() {
            break;
        }
    }
    hints
}

/// Leading number of a file name that carries no title (`05.mkv`,
/// `05 - Title.mkv`), used as the episode only once a season is known;
/// a year-like number is not an episode.
fn bare_episode_number(file_name: &str) -> Option<i64> {
    let stem = strip_video_extension(file_name);
    let token = stem
        .split(|c: char| c == '.' || c == '_' || c == '-' || c.is_whitespace())
        .find(|token| !token.is_empty())?;
    if token_is_year(token) {
        return None;
    }
    parse_digits(token)
}

/// Season and episode numbers from a file name and its folder path: the
/// file name wins, and the folder fills what it leaves open
/// (`Show/Season 2/Show - Ep 5.mkv` -> (2, 5), `Show/S02/05.mkv` ->
/// (2, 5), `第2期/第3話.mkv` -> (2, 3)). A folder only supplies a season
/// the file name did not state, and an episode the file name did not
/// carry. `None` when neither carries a hint.
pub fn parse_episode_numbers_in_path(
    partial_path: &str,
    file_name: &str,
) -> Option<(i64, Option<i64>)> {
    let file = parse_episode_hints(file_name);
    let folder = parse_folder_hints(partial_path);
    let season = file.season.or(folder.season);
    let mut episode = file.episode.or(folder.episode);
    if episode.is_none() && season.is_some() {
        episode = bare_episode_number(file_name);
    }
    resolve_episode_hints(EpisodeHints { season, episode })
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

/// [`detect_media_kind`] with the folder path as an extra hint: a file
/// whose own name carries no episode marker but whose folders carry
/// season/episode numbers (`Show/S03/06.mp4`) is a TV episode, not a
/// movie. Everything else keeps the file-name verdict.
pub fn detect_media_kind_in_path(
    partial_path: &str,
    file_name: &str,
    tags: &[String],
) -> MediaKind {
    match detect_media_kind(file_name, tags) {
        MediaKind::Movie
            if parse_episode_numbers_in_path(partial_path, file_name).is_some() =>
        {
            MediaKind::Tv
        }
        kind => kind,
    }
}

/// Metadata provider a [`Candidate`] came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
    Tmdb,
    Tvdb,
    Annict,
}

/// Providers to try for one media kind, best first.
pub fn providers_for(kind: MediaKind) -> &'static [ProviderKind] {
    match kind {
        MediaKind::Movie => &[ProviderKind::Tmdb],
        MediaKind::Tv => &[ProviderKind::Tmdb, ProviderKind::Tvdb],
        MediaKind::Anime => &[
            ProviderKind::Annict,
            ProviderKind::Tvdb,
            ProviderKind::Tmdb,
        ],
        MediaKind::Unknown => &[ProviderKind::Tmdb],
    }
}

/// How the lookup dialog chooses providers: automatically by media
/// kind or one explicit provider. Stored in settings as a string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderMode {
    Auto,
    Tmdb,
    Tvdb,
    Annict,
}

impl ProviderMode {
    /// Parse a settings value; anything unknown means auto.
    pub fn from_setting(value: &str) -> Self {
        match value {
            "tmdb" => Self::Tmdb,
            "tvdb" => Self::Tvdb,
            "annict" => Self::Annict,
            _ => Self::Auto,
        }
    }
}

/// Providers one mode searches for a kind, keeping only those the user
/// has an API key for. Empty when the chosen provider has no key.
pub fn providers_for_mode(
    mode: ProviderMode,
    kind: MediaKind,
    tmdb_available: bool,
    tvdb_available: bool,
    annict_available: bool,
) -> Vec<ProviderKind> {
    let available = |provider: ProviderKind| match provider {
        ProviderKind::Tmdb => tmdb_available,
        ProviderKind::Tvdb => tvdb_available,
        ProviderKind::Annict => annict_available,
    };
    match mode {
        ProviderMode::Auto => providers_for(kind)
            .iter()
            .copied()
            .filter(|provider| available(*provider))
            .collect(),
        ProviderMode::Tmdb => available(ProviderKind::Tmdb)
            .then_some(ProviderKind::Tmdb)
            .into_iter()
            .collect(),
        ProviderMode::Tvdb => available(ProviderKind::Tvdb)
            .then_some(ProviderKind::Tvdb)
            .into_iter()
            .collect(),
        ProviderMode::Annict => available(ProviderKind::Annict)
            .then_some(ProviderKind::Annict)
            .into_iter()
            .collect(),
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
    /// Billed cast names, empty when the provider result carries none
    /// (the search endpoints do not, today).
    pub cast: Vec<String>,
}

/// Stable provider name used in `series.json` external references and
/// in the extended-property id keys.
pub fn provider_name(provider: ProviderKind) -> &'static str {
    match provider {
        ProviderKind::Tmdb => "tmdb",
        ProviderKind::Tvdb => "tvdb",
        ProviderKind::Annict => "annict",
    }
}

/// Extended-property key holding one provider's catalogue id.
pub fn provider_id_key(provider: ProviderKind) -> &'static str {
    match provider {
        ProviderKind::Tmdb => "tmdbId",
        ProviderKind::Tvdb => "tvdbId",
        ProviderKind::Annict => "annictId",
    }
}

// ---------------------------------------------------------------------
// Search query from a file name.
// ---------------------------------------------------------------------

/// The file name without a known video extension (`Mr. Robot` keeps its
/// dotted title because `Robot` is not a video extension).
fn strip_video_extension(file_name: &str) -> &str {
    match file_extension(file_name) {
        Some(extension) if VIDEO_EXTENSIONS.contains(&extension.as_str()) => file_name
            .rsplit_once('.')
            .map(|(stem, _)| stem)
            .unwrap_or(file_name),
        _ => file_name,
    }
}

/// Drop one trailing release-group suffix: the last `-` segment is a
/// plain alphanumeric token and the token before it carries a digit (a
/// codec, episode or year marker), so `Show.S01E02.1080p-GROUP` loses
/// `GROUP` while `Spider-Man` keeps its hyphen.
fn strip_group_suffix(stem: &str) -> &str {
    let Some((prefix, suffix)) = stem.rsplit_once('-') else {
        return stem;
    };
    let looks_like_group = !suffix.is_empty()
        && suffix.chars().all(|c| c.is_ascii_alphanumeric())
        && prefix
            .split(|c: char| c == '.' || c == '_' || c == '-' || c.is_whitespace())
            .rfind(|token| !token.is_empty())
            .is_some_and(|token| token.chars().any(|c| c.is_ascii_digit()));
    if looks_like_group { prefix } else { stem }
}

/// Remove `[...]` / `{...}` segments (fan-sub group names and similar
/// annotations); unmatched closers are ignored.
fn strip_bracket_groups(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    for character in text.chars() {
        match character {
            '[' | '{' => depth += 1,
            ']' | '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(character),
            _ => {}
        }
    }
    out
}

/// Surrounding brackets/parentheses of one token.
fn trim_token(token: &str) -> &str {
    token.trim_matches(|c| matches!(c, '(' | ')' | '[' | ']' | '{' | '}'))
}

/// Four-digit year token in the plausible range.
fn token_is_year(token: &str) -> bool {
    token.len() == 4
        && token.chars().all(|c| c.is_ascii_digit())
        && token
            .parse::<i64>()
            .is_ok_and(|year| (1900..=2099).contains(&year))
}

/// Resolution tokens: `1080p` / `720i` / `1920x1080` / `4K` / `UHD`.
fn token_is_resolution(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "4k" | "8k" | "uhd" | "hd" | "sd" | "fhd" | "qhd"
    ) {
        return true;
    }
    if let Some((width, height)) = lower.split_once('x') {
        return width.len() >= 3
            && height.len() >= 3
            && width.chars().all(|c| c.is_ascii_digit())
            && height.chars().all(|c| c.is_ascii_digit());
    }
    let digits = lower.trim_end_matches(['p', 'i']);
    (lower.ends_with('p') || lower.ends_with('i'))
        && (3..=4).contains(&digits.len())
        && digits.chars().all(|c| c.is_ascii_digit())
}

/// Default search text for a file name: extension, year, resolution and
/// release-group tokens removed, separators turned into spaces
/// (`Inception.2010.1080p.BluRay.x264-GROUP.mkv` -> `Inception BluRay
/// x264`). May be empty for a name made only of those tokens; the
/// caller falls back to the hub's clean name.
pub fn search_query_from_file_name(file_name: &str) -> String {
    let stem = strip_video_extension(file_name);
    let stem = strip_group_suffix(stem);
    let cleaned = strip_bracket_groups(stem);
    let mut tokens: Vec<&str> = Vec::new();
    for token in cleaned.split(|c: char| c == '.' || c == '_' || c.is_whitespace()) {
        let token = trim_token(token).trim_matches('-');
        if token.is_empty() || token_is_year(token) || token_is_resolution(token) {
            continue;
        }
        tokens.push(token);
    }
    tokens.join(" ")
}

/// Whether cleaned search text names nothing besides a season/episode
/// marker (`05`, `Episode 5`, `S02` -> true; `Show Ep 5` -> false).
fn query_is_title_less(text: &str) -> bool {
    let stripped = episode_pattern().replace_all(text, " ");
    let stripped = folder_season_pattern().replace_all(&stripped, " ");
    !stripped.chars().any(char::is_alphabetic)
}

/// Default search text for the lookup dialog: the cleaned file name, or
/// the nearest folder name that carries a title when the file name is
/// only an episode marker (`Show/Season 2/05.mkv` -> `Show`,
/// `Movies/Episode 5.mkv` -> `Movies`). May be empty when neither does;
/// the caller falls back to the hub's clean name.
pub fn default_search_title(partial_path: &str, file_name: &str) -> String {
    let query = search_query_from_file_name(file_name);
    if !query_is_title_less(&query) {
        return query;
    }
    partial_path
        .split(['/', '\\'])
        .rev()
        .map(str::trim)
        .find(|segment| !segment.is_empty() && !query_is_title_less(segment))
        .map(str::to_string)
        .unwrap_or(query)
}

// ---------------------------------------------------------------------
// Applying one candidate.
// ---------------------------------------------------------------------

/// What one candidate apply gesture writes: the hub element's clean name
/// and year, the genre tags, the extended properties, and (for TV/anime)
/// the series identity plus season/episode numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookupApplyPlan {
    pub clean_name: String,
    pub year: Option<i64>,
    pub genres: Vec<String>,
    pub properties: Vec<(String, String)>,
    pub series: Option<crate::series::SeriesRef>,
    pub season: i64,
    pub episode: Option<i64>,
}

/// Plan for one chosen candidate. Genre tags are trimmed, non-empty and
/// deduplicated in provider order; the provider id comes first, then a
/// non-empty overview and cast. TV/anime kinds get a series reference,
/// season 1 and an unknown episode (the search results carry no episode
/// numbers; a later detail lookup can refine them).
pub fn plan_lookup_apply(candidate: &Candidate, detected: MediaKind) -> LookupApplyPlan {
    let mut genres: Vec<String> = Vec::new();
    for genre in &candidate.genres {
        let genre = genre.trim();
        if !genre.is_empty() && !genres.iter().any(|existing| existing == genre) {
            genres.push(genre.to_string());
        }
    }
    let mut properties = vec![(
        provider_id_key(candidate.provider).to_string(),
        candidate.id.clone(),
    )];
    let overview = candidate.overview.trim();
    if !overview.is_empty() {
        properties.push(("overview".to_string(), overview.to_string()));
    }
    if !candidate.cast.is_empty() {
        properties.push(("cast".to_string(), candidate.cast.join(", ")));
    }
    let series = matches!(detected, MediaKind::Tv | MediaKind::Anime).then(|| {
        crate::series::SeriesRef {
            provider: provider_name(candidate.provider).to_string(),
            id: candidate.id.clone(),
        }
    });
    LookupApplyPlan {
        clean_name: candidate.title.trim().to_string(),
        year: candidate.year,
        genres,
        properties,
        series,
        season: 1,
        episode: None,
    }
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

/// Alias of [`crate::helpers::string_field`] under this module's
/// local name.
fn string_at(item: &Value, key: &str) -> String {
    crate::helpers::string_field(item, key)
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
                cast: Vec::new(),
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
                cast: Vec::new(),
            })
        })
        .collect()
}

/// Parse `data.episodes` of one series-episodes response into
/// `(season, number) -> title`; episodes without a season, number or
/// non-blank title are skipped.
fn parse_tvdb_episodes(json: &Value) -> HashMap<(i64, i64), String> {
    json.pointer("/data/episodes")
        .and_then(Value::as_array)
        .map(|episodes| {
            episodes
                .iter()
                .filter_map(|episode| {
                    let season = episode.get("seasonNumber").and_then(Value::as_i64)?;
                    let number = episode.get("number").and_then(Value::as_i64)?;
                    let title = episode.get("name").and_then(Value::as_str)?.trim();
                    (!title.is_empty()).then(|| ((season, number), title.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------------
// Annict (GraphQL, anime only)
// ---------------------------------------------------------------------

const ANNICT_GRAPHQL_URL: &str = "https://api.annict.com/graphql";
/// Results requested per search (the dialog shows a short list).
const ANNICT_RESULT_LIMIT: u32 = 10;

/// The search query: each `titles` element matches title / title_kana
/// as a partial match (kana search works). Only the fields mapped into
/// [`Candidate`] are requested.
const ANNICT_SEARCH_QUERY: &str = r#"query SearchWorks($titles: [String!], $first: Int) {
  searchWorks(titles: $titles, first: $first) {
    nodes {
      annictId
      title
      seasonYear
      image {
        recommendedImageUrl
      }
    }
  }
}"#;

/// GraphQL request body for one work search. Split out from the client
/// so the request shape is testable without a network.
fn annict_search_body(titles: &[String]) -> Value {
    json!({
        "query": ANNICT_SEARCH_QUERY,
        "variables": {
            "titles": titles,
            "first": ANNICT_RESULT_LIMIT,
        }
    })
}

/// Error text for a GraphQL `errors` response: the API can answer HTTP
/// 200 with errors instead of data, so both parts are checked. `None`
/// when there are no errors; an entry without a `message` falls back to
/// its raw JSON text.
fn graphql_error_text(json: &Value) -> Option<String> {
    let errors = json.get("errors").and_then(Value::as_array)?;
    if errors.is_empty() {
        return None;
    }
    let messages: Vec<String> = errors
        .iter()
        .map(|error| {
            error
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| error.to_string())
        })
        .collect();
    Some(messages.join(" / "))
}

/// Annict id as text (the API sends a number).
fn annict_id(work: &Value) -> String {
    match work.get("annictId") {
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::String(text)) => text.clone(),
        _ => String::new(),
    }
}

/// Parse one GraphQL search response (`data.searchWorks.nodes`).
/// Missing or null fields degrade: a work without an id or title is
/// dropped, an absent year or poster stays `None`.
fn parse_annict_works(json: &Value) -> Vec<Candidate> {
    let Some(nodes) = json
        .pointer("/data/searchWorks/nodes")
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    nodes
        .iter()
        .filter_map(|work| {
            let id = annict_id(work);
            let title = string_at(work, "title");
            if id.is_empty() || title.is_empty() {
                return None;
            }
            Some(Candidate {
                provider: ProviderKind::Annict,
                id,
                title,
                year: work.get("seasonYear").and_then(year_value),
                kind: MediaKind::Anime,
                // The work search result carries neither a synopsis
                // nor genres.
                overview: String::new(),
                poster_url: work
                    .pointer("/image/recommendedImageUrl")
                    .and_then(Value::as_str)
                    .filter(|url| !url.is_empty())
                    .map(str::to_string),
                genres: Vec::new(),
                cast: Vec::new(),
            })
        })
        .collect()
}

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
    fn detect_in_path_upgrades_a_bare_episode_file_in_a_season_folder() {
        // The file name alone is ambiguous, the folder makes it a TV
        // episode.
        assert_eq!(
            detect_media_kind_in_path("/Detect Show/S03", "06.mp4", &[]),
            MediaKind::Tv
        );
        assert_eq!(
            detect_media_kind_in_path("/第2期", "第3話.mp4", &[]),
            MediaKind::Tv
        );
        // A year/resolution is not a season hint: still a movie.
        assert_eq!(
            detect_media_kind_in_path(
                "/Plain Movie 2010",
                "Plain Movie 2010 1080p.mp4",
                &[]
            ),
            MediaKind::Movie
        );
        // Anime tags keep the anime kind.
        assert_eq!(
            detect_media_kind_in_path("/Show/S03", "06.mp4", &tags(&["anime"])),
            MediaKind::Anime
        );
    }

    #[test]
    fn parse_episode_numbers_reads_every_supported_pattern() {
        assert_eq!(parse_episode_numbers("Show.S01E02.1080p.mkv"), Some((1, Some(2))));
        assert_eq!(parse_episode_numbers("show.s1e2.mkv"), Some((1, Some(2))));
        assert_eq!(parse_episode_numbers("Show 1x02.mkv"), Some((1, Some(2))));
        assert_eq!(parse_episode_numbers("番組 第3話.mp4"), Some((1, Some(3))));
        assert_eq!(parse_episode_numbers("Show Ep. 3.mkv"), Some((1, Some(3))));
        assert_eq!(parse_episode_numbers("Show Episode 3.mp4"), Some((1, Some(3))));
        assert_eq!(parse_episode_numbers("Show Season 2.mp4"), Some((2, None)));
        assert_eq!(parse_episode_numbers("作品 第2期.mkv"), Some((2, None)));
        assert_eq!(parse_episode_numbers("no numbers here.mkv"), None);
    }

    #[test]
    fn parse_episode_numbers_prefers_sxxeyy_and_combines_season_hints() {
        // SxxEyy beats every other arm wherever it appears.
        assert_eq!(
            parse_episode_numbers("Show.1x02.S03E07.mkv"),
            Some((3, Some(7)))
        );
        assert_eq!(
            parse_episode_numbers("Show Ep. 4 S02E09.mkv"),
            Some((2, Some(9)))
        );
        // A season-only hint fills an episode hint without a season.
        assert_eq!(parse_episode_numbers("作品 第2期 第3話.mkv"), Some((2, Some(3))));
        assert_eq!(parse_episode_numbers("Show Season 4 Ep 2.mkv"), Some((4, Some(2))));
        // An explicit season is never overridden by a season-only hint.
        assert_eq!(
            parse_episode_numbers("Show Season 4 S01E05.mkv"),
            Some((1, Some(5)))
        );
    }

    #[test]
    fn parse_episode_numbers_ignores_years_and_resolutions() {
        assert_eq!(parse_episode_numbers("Some.Movie.1920x1080.mkv"), None);
        assert_eq!(parse_episode_numbers("Some.Movie.2010.1080p.mkv"), None);
        assert_eq!(parse_episode_numbers("Spirited.Away.2001.mkv"), None);
        // The year next to a real hint does not disturb it.
        assert_eq!(
            parse_episode_numbers("Show.2010.S01E02.720p.mkv"),
            Some((1, Some(2)))
        );
    }

    #[test]
    fn parse_episode_numbers_reads_full_width_digits() {
        assert_eq!(parse_episode_numbers("番組 第３話.mp4"), Some((1, Some(3))));
        assert_eq!(parse_episode_numbers("作品 第２期 第５話.mkv"), Some((2, Some(5))));
        assert_eq!(parse_episode_numbers("Show.S０１E０２.mkv"), Some((1, Some(2))));
    }

    #[test]
    fn parse_episode_numbers_in_path_fills_from_folders() {
        assert_eq!(
            parse_episode_numbers_in_path("Show/Season 2", "Show - Ep 5.mkv"),
            Some((2, Some(5)))
        );
        assert_eq!(
            parse_episode_numbers_in_path("Show/S02", "05.mkv"),
            Some((2, Some(5)))
        );
        assert_eq!(
            parse_episode_numbers_in_path("第2期", "第3話.mkv"),
            Some((2, Some(3)))
        );
        assert_eq!(
            parse_episode_numbers_in_path("Show/2nd Season", "05.mkv"),
            Some((2, Some(5)))
        );
        // The nearest folder segment wins, and Windows separators read
        // the same as hub-style slashes.
        assert_eq!(
            parse_episode_numbers_in_path("Show/Season 2/Season 3", "05.mkv"),
            Some((3, Some(5)))
        );
        assert_eq!(
            parse_episode_numbers_in_path("Show\\Season 2", "Show - Ep 5.mkv"),
            Some((2, Some(5)))
        );
    }

    #[test]
    fn parse_episode_numbers_in_path_prefers_the_file_name() {
        assert_eq!(
            parse_episode_numbers_in_path("Show/Season 2", "Show - S01E05.mkv"),
            Some((1, Some(5)))
        );
        // A file season-only hint also beats the folder season.
        assert_eq!(
            parse_episode_numbers_in_path("Show/Season 2", "Show Season 4.mkv"),
            Some((4, None))
        );
        // A folder episode only fills a missing file episode.
        assert_eq!(
            parse_episode_numbers_in_path("Show/Ep 7", "Show - Ep 5.mkv"),
            Some((1, Some(5)))
        );
    }

    #[test]
    fn parse_episode_numbers_in_path_without_folder_hints_is_the_file_name() {
        assert_eq!(
            parse_episode_numbers_in_path("Other", "Show.S01E02.mkv"),
            Some((1, Some(2)))
        );
        assert_eq!(parse_episode_numbers_in_path("", "no numbers here.mkv"), None);
        assert_eq!(parse_episode_numbers_in_path("Other", "05.mkv"), None);
        // A year-like bare number is not an episode even with a season.
        assert_eq!(
            parse_episode_numbers_in_path("Show/Season 2", "2010.mkv"),
            Some((2, None))
        );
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
            &[
                ProviderKind::Annict,
                ProviderKind::Tvdb,
                ProviderKind::Tmdb
            ]
        );
        assert_eq!(providers_for(MediaKind::Unknown), &[ProviderKind::Tmdb]);
    }

    #[test]
    fn provider_mode_parses_settings_and_unknown_means_auto() {
        assert_eq!(ProviderMode::from_setting("auto"), ProviderMode::Auto);
        assert_eq!(ProviderMode::from_setting("tmdb"), ProviderMode::Tmdb);
        assert_eq!(ProviderMode::from_setting("tvdb"), ProviderMode::Tvdb);
        assert_eq!(ProviderMode::from_setting("annict"), ProviderMode::Annict);
        assert_eq!(ProviderMode::from_setting(""), ProviderMode::Auto);
        assert_eq!(ProviderMode::from_setting("other"), ProviderMode::Auto);
    }

    #[test]
    fn provider_mode_keeps_only_available_providers() {
        // Auto keeps the kind order and drops key-less providers.
        assert_eq!(
            providers_for_mode(ProviderMode::Auto, MediaKind::Tv, true, true, true),
            vec![ProviderKind::Tmdb, ProviderKind::Tvdb]
        );
        assert_eq!(
            providers_for_mode(ProviderMode::Auto, MediaKind::Anime, true, false, true),
            vec![ProviderKind::Annict, ProviderKind::Tmdb]
        );
        assert_eq!(
            providers_for_mode(ProviderMode::Auto, MediaKind::Anime, true, true, false),
            vec![ProviderKind::Tvdb, ProviderKind::Tmdb]
        );
        assert_eq!(
            providers_for_mode(ProviderMode::Auto, MediaKind::Movie, false, true, true),
            Vec::<ProviderKind>::new()
        );
        // An explicit provider without a key searches nothing.
        assert_eq!(
            providers_for_mode(ProviderMode::Tmdb, MediaKind::Tv, true, true, true),
            vec![ProviderKind::Tmdb]
        );
        assert_eq!(
            providers_for_mode(ProviderMode::Tvdb, MediaKind::Tv, true, false, true),
            Vec::<ProviderKind>::new()
        );
        assert_eq!(
            providers_for_mode(ProviderMode::Tvdb, MediaKind::Movie, true, true, false),
            vec![ProviderKind::Tvdb]
        );
        assert_eq!(
            providers_for_mode(ProviderMode::Annict, MediaKind::Anime, false, false, true),
            vec![ProviderKind::Annict]
        );
        assert_eq!(
            providers_for_mode(ProviderMode::Annict, MediaKind::Anime, true, true, false),
            Vec::<ProviderKind>::new()
        );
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

    const TVDB_EPISODES_JSON: &str = r#"{
        "status": "success",
        "data": {
            "series": { "id": 121361, "name": "ゲーム・オブ・スローンズ" },
            "episodes": [
                { "id": 1, "seasonNumber": 1, "number": 1, "name": "冬の始まり" },
                { "id": 2, "seasonNumber": 1, "number": 2, "name": " 王の道 " },
                { "id": 3, "seasonNumber": 2, "number": null, "name": "番号なし" },
                { "id": 4, "seasonNumber": 2, "number": 3, "name": "   " },
                { "id": 5, "seasonNumber": 0, "number": 7, "name": "スペシャル" }
            ]
        }
    }"#;

    #[test]
    fn tvdb_episode_json_maps_season_number_to_title() {
        let json: Value = serde_json::from_str(TVDB_EPISODES_JSON).unwrap();
        let episodes = parse_tvdb_episodes(&json);
        assert_eq!(episodes.len(), 3);
        assert_eq!(
            episodes.get(&(1, 1)).map(String::as_str),
            Some("冬の始まり")
        );
        assert_eq!(episodes.get(&(1, 2)).map(String::as_str), Some("王の道"));
        assert_eq!(
            episodes.get(&(0, 7)).map(String::as_str),
            Some("スペシャル")
        );
        // A missing number, a blank title or a missing episodes array
        // contributes nothing.
        assert_eq!(parse_tvdb_episodes(&json!({ "data": {} })), HashMap::new());
        assert_eq!(parse_tvdb_episodes(&json!({ "status": "success" })), HashMap::new());
    }

    const ANNICT_SEARCH_JSON: &str = r#"{
        "data": {
            "searchWorks": {
                "nodes": [
                    {
                        "annictId": 1234,
                        "title": "作品 A",
                        "seasonYear": 2020,
                        "image": { "recommendedImageUrl": "https://example.test/a.jpg" }
                    },
                    {
                        "annictId": "5678",
                        "title": "作品 B",
                        "seasonYear": "2019",
                        "image": null
                    },
                    { "annictId": null, "title": "id なし" },
                    { "annictId": 9, "title": null },
                    { "annictId": 10, "title": "欠損フィールド" }
                ]
            }
        }
    }"#;

    #[test]
    fn annict_search_json_maps_nodes_to_candidates_and_tolerates_nulls() {
        let json: Value = serde_json::from_str(ANNICT_SEARCH_JSON).unwrap();
        let candidates = parse_annict_works(&json);
        // The null-id and null-title works are dropped.
        assert_eq!(candidates.len(), 3);
        let first = &candidates[0];
        assert_eq!(first.provider, ProviderKind::Annict);
        assert_eq!(first.id, "1234");
        assert_eq!(first.title, "作品 A");
        assert_eq!(first.year, Some(2020));
        assert_eq!(first.kind, MediaKind::Anime);
        assert_eq!(first.overview, "");
        assert!(first.genres.is_empty());
        assert_eq!(
            first.poster_url.as_deref(),
            Some("https://example.test/a.jpg")
        );
        let second = &candidates[1];
        assert_eq!(second.id, "5678");
        assert_eq!(second.year, Some(2019));
        assert_eq!(second.poster_url, None);
        // Every other field missing: id + title still make a candidate.
        let last = &candidates[2];
        assert_eq!(last.id, "10");
        assert_eq!(last.year, None);
        assert_eq!(last.poster_url, None);
        // Missing/empty data contributes nothing.
        assert_eq!(parse_annict_works(&json!({})), Vec::new());
        assert_eq!(
            parse_annict_works(&json!({ "data": { "searchWorks": null } })),
            Vec::new()
        );
        assert_eq!(
            parse_annict_works(&json!({ "data": { "searchWorks": { "nodes": [] } } })),
            Vec::new()
        );
    }

    #[test]
    fn annict_search_body_carries_the_titles_and_limit() {
        let body = annict_search_body(&["作品 A".to_string(), "Work B".to_string()]);
        let query = body.get("query").and_then(Value::as_str).unwrap();
        assert!(query.contains("searchWorks"), "{query}");
        assert_eq!(
            body.pointer("/variables/titles"),
            Some(&json!(["作品 A", "Work B"]))
        );
        assert_eq!(body.pointer("/variables/first"), Some(&json!(10)));
    }

    #[test]
    fn graphql_errors_are_collected_for_the_error_message() {
        let json = json!({
            "data": null,
            "errors": [
                { "message": "first" },
                { "message": "second" }
            ]
        });
        assert_eq!(
            graphql_error_text(&json).as_deref(),
            Some("first / second")
        );
        // An error entry without a message still counts (raw text).
        let without_message = json!({ "errors": [{ "path": ["searchWorks"] }] });
        assert_eq!(
            graphql_error_text(&without_message).as_deref(),
            Some(r#"{"path":["searchWorks"]}"#)
        );
        assert_eq!(graphql_error_text(&json!({ "data": {} })), None);
        assert_eq!(graphql_error_text(&json!({ "errors": [] })), None);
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
        assert_eq!(
            rate_limit_wait(Some("soon"), 0),
            Duration::from_millis(500)
        );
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
            settings.pointer("/appState/language").and_then(Value::as_str),
            Some("ja")
        );
    }

    #[test]
    fn search_query_drops_extension_year_resolution_and_group() {
        assert_eq!(
            search_query_from_file_name("Inception.2010.1080p.BluRay.x264-GROUP.mkv"),
            "Inception BluRay x264"
        );
        assert_eq!(
            search_query_from_file_name("Show.S01E02.720p.WEB-DL.mkv"),
            "Show S01E02 WEB-DL"
        );
        assert_eq!(
            search_query_from_file_name("[Group] Some Anime - 第3話 [1080p].mkv"),
            "Some Anime 第3話"
        );
        assert_eq!(
            search_query_from_file_name("Some.Movie.1920x1080.4K.mp4"),
            "Some Movie"
        );
        assert_eq!(
            search_query_from_file_name("Spirited_Away_(2001)_.mkv"),
            "Spirited Away"
        );
        // A dotted title is not mistaken for an extension.
        assert_eq!(search_query_from_file_name("Mr. Robot"), "Mr Robot");
        // A hyphen inside the title survives: no digit precedes it.
        assert_eq!(search_query_from_file_name("Spider-Man.2002.mkv"), "Spider-Man");
    }

    #[test]
    fn search_query_may_be_empty_for_a_metadata_only_name() {
        assert_eq!(search_query_from_file_name("2010.1080p.mkv"), "");
    }

    #[test]
    fn default_search_title_uses_the_folder_when_the_file_name_has_no_title() {
        assert_eq!(default_search_title("Show/Season 2", "05.mkv"), "Show");
        assert_eq!(default_search_title("Movies", "Episode 5.mkv"), "Movies");
        assert_eq!(default_search_title("Show/Season 2", "S02E05.mkv"), "Show");
        // A file name with a title keeps it.
        assert_eq!(
            default_search_title("Show/Season 2", "Show - Ep 5.mkv"),
            "Show Ep 5"
        );
        assert_eq!(default_search_title("", "2010.1080p.mkv"), "");
    }

    #[test]
    fn apply_plan_sets_metadata_and_series_for_tv() {
        let mut candidate = sample_candidate();
        candidate.title = " インセプション ".to_string();
        candidate.overview = "夢の中へ侵入する。".to_string();
        candidate.genres = vec!["SF".to_string(), " SF ".to_string(), String::new(), "アクション".to_string()];
        candidate.cast = vec!["Aさん".to_string(), "Bさん".to_string()];
        let plan = plan_lookup_apply(&candidate, MediaKind::Movie);
        assert_eq!(plan.clean_name, "インセプション");
        assert_eq!(plan.year, Some(2020));
        assert_eq!(plan.genres, vec!["SF", "アクション"]);
        assert_eq!(
            plan.properties,
            vec![
                ("tmdbId".to_string(), "1".to_string()),
                ("overview".to_string(), "夢の中へ侵入する。".to_string()),
                ("cast".to_string(), "Aさん, Bさん".to_string()),
            ]
        );
        assert_eq!(plan.series, None);
        assert_eq!(plan.season, 1);
        assert_eq!(plan.episode, None);

        let tv_plan = plan_lookup_apply(&candidate, MediaKind::Anime);
        assert_eq!(
            tv_plan.series,
            Some(crate::series::SeriesRef {
                provider: "tmdb".to_string(),
                id: "1".to_string(),
            })
        );
    }

    #[test]
    fn apply_plan_skips_empty_optional_properties() {
        let candidate = sample_candidate();
        let plan = plan_lookup_apply(&candidate, MediaKind::Movie);
        assert_eq!(plan.properties, vec![("tmdbId".to_string(), "1".to_string())]);
        assert_eq!(plan.genres, Vec::<String>::new());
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
        let deduped = dedupe_candidates(vec![
            first,
            duplicate,
            other_provider,
            other_id,
        ]);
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
