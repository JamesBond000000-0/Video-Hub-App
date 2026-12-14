//! Pure query pipeline logic for the Phase 3 Slice 7 sorting &
//! filters port: sort modes, token-set predicates, magic /
//! startsWith searches, duplicate finders, range bounds, and fuzzy
//! ranking. These helpers mirror the Angular pipes cited in the
//! slice spec (`sorting.pipe.ts`, `file-search.pipe.ts`,
//! `magic-search.pipe.ts`, `fuzzy-search.pipe.ts`,
//! `start-with-search.pipe.ts`, `duplicateFinder.pipe.ts`,
//! `length-filter.pipe.ts`) and the duration outlier cutoff in
//! Angular `home.component.ts`. Pipeline integration (applying the
//! predicates to the grid) lands in Task 2.

use crate::home::GridItem;
use fuzzy_matcher::skim::SkimMatcherV2;
use fuzzy_matcher::FuzzyMatcher;
use std::cmp::Ordering;

fn cmp_f64(a: f64, b: f64) -> Ordering {
    // NaN (e.g. 0/0 aspect ratios) compares equal to everything,
    // mirroring the Angular comparator's `<`/`>` fallthrough.
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

fn cmp_f64_dir(a: f64, b: f64, descending: bool) -> Ordering {
    if descending {
        cmp_f64(b, a)
    } else {
        cmp_f64(a, b)
    }
}

/// Compare two optional keys with missing values LAST in both
/// directions, real values ordered by direction. This is the
/// observable behavior of Angular's special `stars`/`year` cases
/// ("show properties that are not empty first", sorting.pipe.ts).
fn cmp_opt_missing_last(a: Option<f64>, b: Option<f64>, descending: bool) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => cmp_f64_dir(x, y, descending),
    }
}

/// Angular `sorting.pipe.ts` sort modes, minus `folderSizeAsc` /
/// `folderSizeDesc` (deferred to the folder-view slice: they compare
/// synthetic folder counts that do not exist yet).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SortMode {
    Default,
    AlphabetAsc,
    AlphabetDesc,
    AlphabetAsc2,
    AlphabetDesc2,
    AspectAsc,
    AspectDesc,
    CreatedAsc,
    CreatedDesc,
    FpsAsc,
    FpsDesc,
    Hash,
    LastPlayedAsc,
    LastPlayedDesc,
    ModifiedAsc,
    ModifiedDesc,
    PlaylistAsc,
    PlaylistDesc,
    Random,
    SizeAsc,
    SizeDesc,
    StarAsc,
    StarDesc,
    TagsAsc,
    TagsDesc,
    TimeAsc,
    TimeDesc,
    TimesPlayedAsc,
    TimesPlayedDesc,
    YearAsc,
    YearDesc,
}

impl SortMode {
    /// Parse an Angular persisted sort setting (`appState.currentSort`);
    /// unknown values fall back to `Default`, matching the Angular
    /// pipe's fallthrough.
    pub(crate) fn from_setting(value: &str) -> SortMode {
        match value {
            "alphabetAsc" => SortMode::AlphabetAsc,
            "alphabetDesc" => SortMode::AlphabetDesc,
            "alphabetAsc2" => SortMode::AlphabetAsc2,
            "alphabetDesc2" => SortMode::AlphabetDesc2,
            "aspectRatioAsc" => SortMode::AspectAsc,
            "aspectRatioDesc" => SortMode::AspectDesc,
            "createdAsc" => SortMode::CreatedAsc,
            "createdDesc" => SortMode::CreatedDesc,
            "fpsAsc" => SortMode::FpsAsc,
            "fpsDesc" => SortMode::FpsDesc,
            "hash" => SortMode::Hash,
            "lastPlayedAsc" => SortMode::LastPlayedAsc,
            "lastPlayedDesc" => SortMode::LastPlayedDesc,
            "modifiedAsc" => SortMode::ModifiedAsc,
            "modifiedDesc" => SortMode::ModifiedDesc,
            "playlistAsc" => SortMode::PlaylistAsc,
            "playlistDesc" => SortMode::PlaylistDesc,
            "random" => SortMode::Random,
            "sizeAsc" => SortMode::SizeAsc,
            "sizeDesc" => SortMode::SizeDesc,
            "starAsc" => SortMode::StarAsc,
            "starDesc" => SortMode::StarDesc,
            "tagsAsc" => SortMode::TagsAsc,
            "tagsDesc" => SortMode::TagsDesc,
            "timeAsc" => SortMode::TimeAsc,
            "timeDesc" => SortMode::TimeDesc,
            "timesPlayedAsc" => SortMode::TimesPlayedAsc,
            "timesPlayedDesc" => SortMode::TimesPlayedDesc,
            "yearAsc" => SortMode::YearAsc,
            "yearDesc" => SortMode::YearDesc,
            _ => SortMode::Default,
        }
    }

    /// The exact Angular string for this mode.
    pub(crate) fn to_setting(&self) -> &'static str {
        match self {
            SortMode::Default => "default",
            SortMode::AlphabetAsc => "alphabetAsc",
            SortMode::AlphabetDesc => "alphabetDesc",
            SortMode::AlphabetAsc2 => "alphabetAsc2",
            SortMode::AlphabetDesc2 => "alphabetDesc2",
            SortMode::AspectAsc => "aspectRatioAsc",
            SortMode::AspectDesc => "aspectRatioDesc",
            SortMode::CreatedAsc => "createdAsc",
            SortMode::CreatedDesc => "createdDesc",
            SortMode::FpsAsc => "fpsAsc",
            SortMode::FpsDesc => "fpsDesc",
            SortMode::Hash => "hash",
            SortMode::LastPlayedAsc => "lastPlayedAsc",
            SortMode::LastPlayedDesc => "lastPlayedDesc",
            SortMode::ModifiedAsc => "modifiedAsc",
            SortMode::ModifiedDesc => "modifiedDesc",
            SortMode::PlaylistAsc => "playlistAsc",
            SortMode::PlaylistDesc => "playlistDesc",
            SortMode::Random => "random",
            SortMode::SizeAsc => "sizeAsc",
            SortMode::SizeDesc => "sizeDesc",
            SortMode::StarAsc => "starAsc",
            SortMode::StarDesc => "starDesc",
            SortMode::TagsAsc => "tagsAsc",
            SortMode::TagsDesc => "tagsDesc",
            SortMode::TimeAsc => "timeAsc",
            SortMode::TimeDesc => "timeDesc",
            SortMode::TimesPlayedAsc => "timesPlayedAsc",
            SortMode::TimesPlayedDesc => "timesPlayedDesc",
            SortMode::YearAsc => "yearAsc",
            SortMode::YearDesc => "yearDesc",
        }
    }
}

/// Sort `items` in place per `mode`. Ties keep their input order
/// (stable sort, as in Angular). `Default` leaves hub order
/// untouched. `Random` is a Fisher-Yates shuffle driven by an LCG
/// seeded with `shuffle_seed` (deterministic per seed; the caller
/// reseeds when the mode is (re)selected).
pub(crate) fn sort_items(items: &mut Vec<GridItem>, mode: SortMode, shuffle_seed: u64) {
    match mode {
        SortMode::Default => {}
        SortMode::AlphabetAsc => {
            items.sort_by(|a, b| a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase()))
        }
        SortMode::AlphabetDesc => {
            items.sort_by(|a, b| b.file_name.to_lowercase().cmp(&a.file_name.to_lowercase()))
        }
        SortMode::AlphabetAsc2 => items.sort_by(|a, b| natural_cmp(&a.file_name, &b.file_name)),
        SortMode::AlphabetDesc2 => {
            items.sort_by(|a, b| natural_cmp(&b.file_name, &a.file_name))
        }
        SortMode::AspectAsc | SortMode::AspectDesc => {
            let descending = mode == SortMode::AspectDesc;
            items.sort_by(|a, b| {
                cmp_f64_dir(
                    a.width as f64 / a.height as f64,
                    b.width as f64 / b.height as f64,
                    descending,
                )
            });
        }
        SortMode::CreatedAsc | SortMode::CreatedDesc => {
            let descending = mode == SortMode::CreatedDesc;
            items.sort_by(|a, b| cmp_f64_dir(a.birthtime, b.birthtime, descending));
        }
        SortMode::FpsAsc | SortMode::FpsDesc => {
            let descending = mode == SortMode::FpsDesc;
            items.sort_by(|a, b| cmp_f64_dir(a.fps, b.fps, descending));
        }
        SortMode::Hash => items.sort_by(|a, b| a.hash.cmp(&b.hash)),
        SortMode::LastPlayedAsc | SortMode::LastPlayedDesc => {
            let descending = mode == SortMode::LastPlayedDesc;
            items.sort_by(|a, b| {
                if descending {
                    b.last_played.cmp(&a.last_played)
                } else {
                    a.last_played.cmp(&b.last_played)
                }
            });
        }
        SortMode::ModifiedAsc | SortMode::ModifiedDesc => {
            let descending = mode == SortMode::ModifiedDesc;
            items.sort_by(|a, b| cmp_f64_dir(a.mtime, b.mtime, descending));
        }
        SortMode::PlaylistAsc | SortMode::PlaylistDesc => {
            let descending = mode == SortMode::PlaylistDesc;
            items.sort_by(|a, b| cmp_opt_missing_last(a.playlist, b.playlist, descending));
        }
        SortMode::SizeAsc | SortMode::SizeDesc => {
            let descending = mode == SortMode::SizeDesc;
            items.sort_by(|a, b| {
                if descending {
                    b.file_size.cmp(&a.file_size)
                } else {
                    a.file_size.cmp(&b.file_size)
                }
            });
        }
        SortMode::StarAsc | SortMode::StarDesc => {
            let descending = mode == SortMode::StarDesc;
            let key = |item: &GridItem| {
                if item.stars == 0.5 {
                    None
                } else {
                    Some(item.stars)
                }
            };
            items.sort_by(|a, b| cmp_opt_missing_last(key(a), key(b), descending));
        }
        SortMode::TagsAsc | SortMode::TagsDesc => {
            let descending = mode == SortMode::TagsDesc;
            items.sort_by(|a, b| {
                if descending {
                    b.tags.len().cmp(&a.tags.len())
                } else {
                    a.tags.len().cmp(&b.tags.len())
                }
            });
        }
        SortMode::TimeAsc | SortMode::TimeDesc => {
            let descending = mode == SortMode::TimeDesc;
            items.sort_by(|a, b| cmp_f64_dir(a.duration, b.duration, descending));
        }
        SortMode::TimesPlayedAsc | SortMode::TimesPlayedDesc => {
            let descending = mode == SortMode::TimesPlayedDesc;
            items.sort_by(|a, b| {
                if descending {
                    b.times_played.cmp(&a.times_played)
                } else {
                    a.times_played.cmp(&b.times_played)
                }
            });
        }
        SortMode::YearAsc | SortMode::YearDesc => {
            let descending = mode == SortMode::YearDesc;
            items.sort_by(|a, b| {
                cmp_opt_missing_last(
                    a.year.map(|year| year as f64),
                    b.year.map(|year| year as f64),
                    descending,
                )
            });
        }
        SortMode::Random => {
            // Fisher-Yates driven by a 64-bit LCG (Knuth MMIX
            // constants); high bits are used because low LCG bits
            // cycle predictably. Deterministic for a given seed.
            let mut state = shuffle_seed;
            let mut next = move || {
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                (state >> 32) as usize
            };
            for i in (1..items.len()).rev() {
                let j = next() % (i + 1);
                items.swap(i, j);
            }
        }
    }
}

/// Digit-chunk-aware ("natural order") string compare for the
/// Alphabet2 modes: maximal runs of ASCII digits compare by numeric
/// value, other chunks compare lexicographically.
pub(crate) fn natural_cmp(a: &str, b: &str) -> Ordering {
    fn chunks(value: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for ch in value.chars() {
            let digit = ch.is_ascii_digit();
            match out.last_mut() {
                Some((is_digit, chunk)) if *is_digit == digit => chunk.push(ch),
                _ => out.push((digit, ch.to_string())),
            }
        }
        out
    }

    fn cmp_numeric_chunks(a: &str, b: &str) -> Ordering {
        let a_trimmed = a.trim_start_matches('0');
        let b_trimmed = b.trim_start_matches('0');
        // With leading zeros stripped, longer means larger.
        a_trimmed
            .len()
            .cmp(&b_trimmed.len())
            .then_with(|| a_trimmed.cmp(b_trimmed))
    }

    let a_chunks = chunks(a);
    let b_chunks = chunks(b);
    for ((a_digit, a_chunk), (b_digit, b_chunk)) in a_chunks.iter().zip(b_chunks.iter()) {
        let ord = if *a_digit && *b_digit {
            cmp_numeric_chunks(a_chunk, b_chunk)
        } else {
            a_chunk.cmp(b_chunk)
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    match a_chunks.len().cmp(&b_chunks.len()) {
        Ordering::Equal => a.cmp(b),
        ord => ord,
    }
}

/// How a token set combines per-token substring matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TokenMode {
    Union,
    Intersection,
    Exclusion,
}

/// Angular `fileSearchPipe` substring rule: count tokens occurring
/// (case-insensitively) in the haystack; Union needs > 0,
/// Intersection needs all, Exclusion needs 0. Empty token list
/// matches everything. The haystack is expected pre-lowercased by
/// the caller ("lower source"); tokens are lowercased here per the
/// pipe (`element.toLowerCase()`), and the haystack is lowercased
/// defensively (idempotent for pre-lowered input).
pub(crate) fn token_set_substring_matches(
    haystack_lower_source: &str,
    tokens: &[String],
    mode: TokenMode,
) -> bool {
    if tokens.is_empty() {
        return true;
    }
    let haystack = haystack_lower_source.to_lowercase();
    let matches = tokens
        .iter()
        .filter(|token| haystack.contains(&token.to_lowercase()))
        .count();
    match mode {
        TokenMode::Union => matches > 0,
        TokenMode::Intersection => matches == tokens.len(),
        TokenMode::Exclusion => matches == 0,
    }
}

/// Folder token-set match including the Angular shortcut: when the
/// first token starts with `/`, it is a case-sensitive prefix match
/// against `partial_path` regardless of mode or remaining tokens.
pub(crate) fn folder_token_matches(
    partial_path: &str,
    tokens: &[String],
    mode: TokenMode,
) -> bool {
    if let Some(first) = tokens.first() {
        if first.starts_with('/') {
            return partial_path.starts_with(first.as_str());
        }
    }
    token_set_substring_matches(partial_path, tokens, mode)
}

/// Angular `magicSearchPipe` predicate: empty needle matches all;
/// otherwise any of partial path, file name, manual tags (joined
/// with `,` like the pipe's `tags.join()`), or person display names
/// contains the needle, case-insensitively.
pub(crate) fn magic_matches(
    partial_path: &str,
    file_name: &str,
    tags: &[String],
    person_names: &[String],
    needle: &str,
) -> bool {
    if needle.is_empty() {
        return true;
    }
    let needle_lower = needle.to_lowercase();
    partial_path.to_lowercase().contains(&needle_lower)
        || file_name.to_lowercase().contains(&needle_lower)
        || tags.join(",").to_lowercase().contains(&needle_lower)
        || person_names
            .iter()
            .any(|name| name.to_lowercase().contains(&needle_lower))
}

/// Angular `startsWithSearchPipe` predicate: some whitespace-split
/// word of the lowercased clean name starts with `needle`. The
/// needle is NOT lowercased (Angular quirk preserved), so an
/// uppercase needle never matches.
pub(crate) fn starts_with_matches(clean_name: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    clean_name
        .to_lowercase()
        .split_whitespace()
        .any(|word| word.starts_with(needle))
}

/// Angular `regexSearchPipe` predicate over `file_name`: empty
/// pattern matches all; otherwise a case-insensitive regex search.
/// An invalid pattern matches all (the pipe falls back to an empty
/// regex and flags the error via a side effect; surfacing that error
/// note is the caller's job in Task 2).
// The home pipeline hoists compilation once per render cycle and
// matches with the compiled regex directly (Task 2 carry-forward),
// so this per-call helper is exercised only by unit tests; kept as
// the pinned pure predicate.
#[allow(dead_code)]
pub(crate) fn regex_matches(file_name: &str, pattern: &str) -> bool {
    if pattern.is_empty() {
        return true;
    }
    match regex::RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
    {
        Ok(compiled) => compiled.is_match(file_name),
        Err(_) => true,
    }
}

/// Which feature the duplicate finder groups by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DupMode {
    Length,
    Size,
    Hash,
}

/// Angular `duplicateFinderPipe`: sort by the feature (duration
/// descending, file size descending, hash ascending — the pipe's
/// `timeDesc` / `sizeDesc` / `hash` sorts), then keep every item
/// that has an adjacent near-duplicate in that order
/// (|Δduration| < 1.0, |ΔfileSize| < 500, or equal hash), preserving
/// the sorted order.
pub(crate) fn apply_duplicate_filter(items: Vec<GridItem>, mode: DupMode) -> Vec<GridItem> {
    let mut sorted = items;
    match mode {
        DupMode::Length => sorted.sort_by(|a, b| cmp_f64(b.duration, a.duration)),
        DupMode::Size => sorted.sort_by(|a, b| b.file_size.cmp(&a.file_size)),
        DupMode::Hash => sorted.sort_by(|a, b| a.hash.cmp(&b.hash)),
    }
    let adjacent = |a: &GridItem, b: &GridItem| match mode {
        DupMode::Length => (a.duration - b.duration).abs() < 1.0,
        DupMode::Size => a.file_size.abs_diff(b.file_size) < 500,
        DupMode::Hash => a.hash == b.hash,
    };
    let keep: Vec<bool> = (0..sorted.len())
        .map(|i| {
            (i > 0 && adjacent(&sorted[i - 1], &sorted[i]))
                || (i + 1 < sorted.len() && adjacent(&sorted[i], &sorted[i + 1]))
        })
        .collect();
    sorted
        .into_iter()
        .zip(keep)
        .filter_map(|(entry, keep)| keep.then_some(entry))
        .collect()
}

/// Strict range bounds (`v > left && v < right`), per the Angular
/// range-filter pipes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RangeState {
    pub left: f64,
    pub right: f64,
}

/// `v > left && v < right` (boundaries excluded).
pub(crate) fn in_strict_range(v: f64, r: &RangeState) -> bool {
    v > r.left && v < r.right
}

/// Duration range bounds: left 0, right = Angular outlier cutoff
/// `min(Q3 + 3 * IQR, max)` over the durations (quartiles at indices
/// `floor(n/4)` and `ceil(n * 3/4)` of the sorted values, per
/// `home.component.ts` `getOutlierCutoff`). Empty input yields
/// `{0, ∞}`.
///
/// Retained from Task 1 but no longer used for range initialization:
/// controller ruling (d) for Task 3 sets first-enable bounds to the
/// Angular pipe-field inits (`{0, ∞}` etc.), not this data-derived
/// cutoff. Kept (with its unit tests) as the pinned pure helper.
#[allow(dead_code)]
pub(crate) fn duration_bounds(durations: &[f64]) -> RangeState {
    if durations.is_empty() {
        return RangeState {
            left: 0.0,
            right: f64::INFINITY,
        };
    }
    let mut values = durations.to_vec();
    values.sort_by(|a, b| cmp_f64(*a, *b));
    let max = *values.last().expect("non-empty checked above");
    let q1 = values[(values.len() / 4).min(values.len() - 1)];
    // Angular indexes `ceil(len * 3/4)` directly (out of range for
    // len < 4, where JS yields undefined); clamp into range.
    let q3_index = ((values.len() as f64 * 3.0 / 4.0).ceil() as usize).min(values.len() - 1);
    let q3 = values[q3_index];
    let right = (q3 + 3.0 * (q3 - q1)).min(max);
    RangeState {
        left: 0.0,
        right,
    }
}

/// Fuzzy ranking over `clean_name` (Skim V2 via `fuzzy-matcher`,
/// approximating the Angular Fuse.js pipe): `None` (passthrough)
/// when the query has fewer than 3 chars; otherwise the items whose
/// fuzzy score is > 0, best score first.
pub(crate) fn fuzzy_rank(items: Vec<GridItem>, query: &str) -> Option<Vec<GridItem>> {
    if query.chars().count() < 3 {
        return None;
    }
    let matcher = SkimMatcherV2::default();
    let mut scored: Vec<(i64, GridItem)> = Vec::new();
    for entry in items {
        if let Some(score) = matcher.fuzzy_match(&entry.clean_name, query) {
            if score > 0 {
                scored.push((score, entry));
            }
        }
    }
    // Stable descending sort: equal scores keep input order.
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    Some(scored.into_iter().map(|(_, entry)| entry).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    fn item(hash: &str) -> GridItem {
        GridItem {
            index: 0,
            hash: hash.to_string(),
            file_name: format!("{hash}.mp4"),
            clean_name: hash.to_string(),
            partial_path: String::new(),
            input_source: 0,
            duration: 0.0,
            screens: 0,
            width: 0,
            height: 0,
            stars: 0.5,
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
        }
    }

    fn hashes(items: &[GridItem]) -> Vec<&str> {
        items.iter().map(|item| item.hash.as_str()).collect()
    }

    fn strs(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn sort_mode_setting_roundtrip_and_unknown_default() {
        let cases: &[(SortMode, &str)] = &[
            (SortMode::Default, "default"),
            (SortMode::AlphabetAsc, "alphabetAsc"),
            (SortMode::AlphabetDesc, "alphabetDesc"),
            (SortMode::AlphabetAsc2, "alphabetAsc2"),
            (SortMode::AlphabetDesc2, "alphabetDesc2"),
            (SortMode::AspectAsc, "aspectRatioAsc"),
            (SortMode::AspectDesc, "aspectRatioDesc"),
            (SortMode::CreatedAsc, "createdAsc"),
            (SortMode::CreatedDesc, "createdDesc"),
            (SortMode::FpsAsc, "fpsAsc"),
            (SortMode::FpsDesc, "fpsDesc"),
            (SortMode::Hash, "hash"),
            (SortMode::LastPlayedAsc, "lastPlayedAsc"),
            (SortMode::LastPlayedDesc, "lastPlayedDesc"),
            (SortMode::ModifiedAsc, "modifiedAsc"),
            (SortMode::ModifiedDesc, "modifiedDesc"),
            (SortMode::PlaylistAsc, "playlistAsc"),
            (SortMode::PlaylistDesc, "playlistDesc"),
            (SortMode::Random, "random"),
            (SortMode::SizeAsc, "sizeAsc"),
            (SortMode::SizeDesc, "sizeDesc"),
            (SortMode::StarAsc, "starAsc"),
            (SortMode::StarDesc, "starDesc"),
            (SortMode::TagsAsc, "tagsAsc"),
            (SortMode::TagsDesc, "tagsDesc"),
            (SortMode::TimeAsc, "timeAsc"),
            (SortMode::TimeDesc, "timeDesc"),
            (SortMode::TimesPlayedAsc, "timesPlayedAsc"),
            (SortMode::TimesPlayedDesc, "timesPlayedDesc"),
            (SortMode::YearAsc, "yearAsc"),
            (SortMode::YearDesc, "yearDesc"),
        ];
        for &(mode, setting) in cases {
            assert_eq!(mode.to_setting(), setting);
            assert_eq!(SortMode::from_setting(setting), mode);
        }
        assert_eq!(SortMode::from_setting(""), SortMode::Default);
        assert_eq!(SortMode::from_setting("bogus"), SortMode::Default);
        // Deferred mode has no variant here.
        assert_eq!(SortMode::from_setting("folderSizeAsc"), SortMode::Default);
        assert_eq!(SortMode::from_setting("ALPHABETASC"), SortMode::Default);
    }

    #[test]
    fn sort_default_preserves_order() {
        let mut items = vec![item("c"), item("a"), item("b")];
        sort_items(&mut items, SortMode::Default, 42);
        assert_eq!(hashes(&items), ["c", "a", "b"]);
    }

    #[test]
    fn sort_alphabetical_is_case_insensitive_file_name() {
        let mut banana = item("a");
        banana.file_name = "banana.mp4".to_string();
        let mut apple = item("b");
        apple.file_name = "Apple.mp4".to_string();
        let mut cherry = item("c");
        cherry.file_name = "cherry.mp4".to_string();

        let mut asc = vec![banana.clone(), apple.clone(), cherry.clone()];
        sort_items(&mut asc, SortMode::AlphabetAsc, 0);
        assert_eq!(hashes(&asc), ["b", "a", "c"]);

        let mut desc = vec![banana, apple, cherry];
        sort_items(&mut desc, SortMode::AlphabetDesc, 0);
        assert_eq!(hashes(&desc), ["c", "a", "b"]);
    }

    #[test]
    fn natural_cmp_digit_chunks() {
        assert_eq!(natural_cmp("file2", "file10"), Ordering::Less);
        assert_eq!(natural_cmp("file10", "file2"), Ordering::Greater);
        assert_eq!(natural_cmp("abc", "abc"), Ordering::Equal);
        assert_eq!(natural_cmp("abc", "abd"), Ordering::Less);
        assert_eq!(natural_cmp("file", "file2"), Ordering::Less);
        assert_eq!(natural_cmp("x9y", "x10y"), Ordering::Less);
        assert_eq!(natural_cmp("2", "10"), Ordering::Less);
        // Equal numeric values with different padding: deterministic
        // fallback to plain string order.
        assert_eq!(natural_cmp("a01", "a1"), Ordering::Less);
        assert_eq!(natural_cmp("a1", "a01"), Ordering::Greater);
    }

    #[test]
    fn sort_alphabetical2_natural_order() {
        let mut ten = item("a");
        ten.file_name = "file10.mp4".to_string();
        let mut two = item("b");
        two.file_name = "file2.mp4".to_string();
        let mut one = item("c");
        one.file_name = "file1.mp4".to_string();

        let mut asc = vec![ten.clone(), two.clone(), one.clone()];
        sort_items(&mut asc, SortMode::AlphabetAsc2, 0);
        assert_eq!(hashes(&asc), ["c", "b", "a"]);

        let mut desc = vec![ten, two, one];
        sort_items(&mut desc, SortMode::AlphabetDesc2, 0);
        assert_eq!(hashes(&desc), ["a", "b", "c"]);
    }

    type Setter = fn(&mut GridItem, f64);

    fn check_numeric(mode_asc: SortMode, mode_desc: SortMode, set: Setter) {
        let build = || {
            let mut items = vec![item("a"), item("b"), item("c")];
            for (entry, value) in items.iter_mut().zip([30.0, 10.0, 20.0]) {
                set(entry, value);
            }
            items
        };
        let mut asc = build();
        sort_items(&mut asc, mode_asc, 0);
        assert_eq!(hashes(&asc), ["b", "c", "a"], "asc {:?}", mode_asc);
        let mut desc = build();
        sort_items(&mut desc, mode_desc, 0);
        assert_eq!(hashes(&desc), ["a", "c", "b"], "desc {:?}", mode_desc);
    }

    #[test]
    fn sort_numeric_modes() {
        check_numeric(
            SortMode::CreatedAsc,
            SortMode::CreatedDesc,
            |entry, value| entry.birthtime = value,
        );
        check_numeric(SortMode::FpsAsc, SortMode::FpsDesc, |entry, value| {
            entry.fps = value
        });
        check_numeric(
            SortMode::ModifiedAsc,
            SortMode::ModifiedDesc,
            |entry, value| entry.mtime = value,
        );
        check_numeric(
            SortMode::LastPlayedAsc,
            SortMode::LastPlayedDesc,
            |entry, value| entry.last_played = value as u64,
        );
        check_numeric(SortMode::SizeAsc, SortMode::SizeDesc, |entry, value| {
            entry.file_size = value as u64
        });
        check_numeric(SortMode::TimeAsc, SortMode::TimeDesc, |entry, value| {
            entry.duration = value
        });
        check_numeric(
            SortMode::TimesPlayedAsc,
            SortMode::TimesPlayedDesc,
            |entry, value| entry.times_played = value as u64,
        );
        check_numeric(
            SortMode::AspectAsc,
            SortMode::AspectDesc,
            |entry, value| {
                entry.width = (value * 10.0) as u64;
                entry.height = 10;
            },
        );
        check_numeric(SortMode::TagsAsc, SortMode::TagsDesc, |entry, value| {
            entry.tags = vec!["t".to_string(); (value / 10.0) as usize];
        });
    }

    #[test]
    fn sort_hash_ascending() {
        let mut items = vec![item("delta"), item("alpha"), item("charlie")];
        sort_items(&mut items, SortMode::Hash, 0);
        assert_eq!(hashes(&items), ["alpha", "charlie", "delta"]);
    }

    #[test]
    fn sort_star_unrated_last_both_directions() {
        // Angular `stars` case: 0.5 is the unrated sentinel and
        // non-empty values sort first ("show properties that are
        // not empty first") in both directions.
        let build = || {
            let mut mid = item("a");
            mid.stars = 3.5;
            let mut unrated = item("b");
            unrated.stars = 0.5;
            let mut top = item("c");
            top.stars = 5.5;
            let mut low = item("d");
            low.stars = 1.5;
            vec![mid, unrated, top, low]
        };
        let mut asc = build();
        sort_items(&mut asc, SortMode::StarAsc, 0);
        assert_eq!(hashes(&asc), ["d", "a", "c", "b"]);
        let mut desc = build();
        sort_items(&mut desc, SortMode::StarDesc, 0);
        assert_eq!(hashes(&desc), ["c", "a", "d", "b"]);
    }

    #[test]
    fn sort_year_missing_last_both_directions() {
        let build = || {
            let mut newer = item("a");
            newer.year = Some(2020);
            let mut missing = item("b");
            missing.year = None;
            let mut older = item("c");
            older.year = Some(1999);
            vec![newer, missing, older]
        };
        let mut asc = build();
        sort_items(&mut asc, SortMode::YearAsc, 0);
        assert_eq!(hashes(&asc), ["c", "a", "b"]);
        let mut desc = build();
        sort_items(&mut desc, SortMode::YearDesc, 0);
        assert_eq!(hashes(&desc), ["a", "c", "b"]);
    }

    #[test]
    fn sort_playlist_missing_last_both_directions() {
        let build = || {
            let mut late = item("a");
            late.playlist = Some(300.0);
            let mut missing = item("b");
            missing.playlist = None;
            let mut early = item("c");
            early.playlist = Some(100.0);
            vec![late, missing, early]
        };
        let mut asc = build();
        sort_items(&mut asc, SortMode::PlaylistAsc, 0);
        assert_eq!(hashes(&asc), ["c", "a", "b"]);
        let mut desc = build();
        sort_items(&mut desc, SortMode::PlaylistDesc, 0);
        assert_eq!(hashes(&desc), ["a", "c", "b"]);
    }

    #[test]
    fn sort_random_seeded_deterministic_permutation() {
        let base: Vec<GridItem> = ["a", "b", "c", "d", "e", "f"]
            .iter()
            .map(|hash| item(hash))
            .collect();
        let mut first = base.clone();
        sort_items(&mut first, SortMode::Random, 42);
        let mut second = base.clone();
        sort_items(&mut second, SortMode::Random, 42);
        assert_eq!(hashes(&first), hashes(&second));
        let mut sorted = hashes(&first);
        sorted.sort_unstable();
        assert_eq!(sorted, ["a", "b", "c", "d", "e", "f"]);
        let mut other_seed = base;
        sort_items(&mut other_seed, SortMode::Random, 43);
        assert_ne!(hashes(&first), hashes(&other_seed));
    }

    #[test]
    fn token_set_modes() {
        let haystack = "Hello World Music";
        // Empty tokens match everything in every mode.
        for mode in [TokenMode::Union, TokenMode::Intersection, TokenMode::Exclusion] {
            assert!(token_set_substring_matches(haystack, &[], mode));
        }
        assert!(token_set_substring_matches(
            haystack,
            &strs(&["hello", "nope"]),
            TokenMode::Union
        ));
        assert!(!token_set_substring_matches(
            haystack,
            &strs(&["nope", "nah"]),
            TokenMode::Union
        ));
        assert!(token_set_substring_matches(
            haystack,
            &strs(&["hello", "music"]),
            TokenMode::Intersection
        ));
        assert!(!token_set_substring_matches(
            haystack,
            &strs(&["hello", "nope"]),
            TokenMode::Intersection
        ));
        assert!(token_set_substring_matches(
            haystack,
            &strs(&["nope"]),
            TokenMode::Exclusion
        ));
        assert!(!token_set_substring_matches(
            haystack,
            &strs(&["hello"]),
            TokenMode::Exclusion
        ));
        assert!(!token_set_substring_matches(
            haystack,
            &strs(&["nope", "hello"]),
            TokenMode::Exclusion
        ));
    }

    #[test]
    fn folder_token_slash_prefix_shortcut_is_case_sensitive() {
        let path = "/music/rock/";
        assert!(folder_token_matches(path, &strs(&["/music"]), TokenMode::Union));
        // Case-sensitive: differing case does not prefix-match.
        assert!(!folder_token_matches(
            path,
            &strs(&["/Music"]),
            TokenMode::Union
        ));
        // Shortcut ignores mode and remaining tokens entirely.
        assert!(folder_token_matches(
            path,
            &strs(&["/music", "jazz"]),
            TokenMode::Exclusion
        ));
        assert!(!folder_token_matches(
            path,
            &strs(&["/jazz", "music"]),
            TokenMode::Union
        ));
        // Non-slash tokens use the substring rule over partialPath.
        assert!(folder_token_matches(path, &strs(&["ROCK"]), TokenMode::Union));
        assert!(folder_token_matches(
            path,
            &strs(&["music", "rock"]),
            TokenMode::Intersection
        ));
        assert!(folder_token_matches(path, &[], TokenMode::Union));
    }

    #[test]
    fn magic_matches_all_fields_case_insensitive() {
        let tags = strs(&["Live", "Raw"]);
        let persons = strs(&["Alice Smith"]);
        let check = |needle: &str| {
            magic_matches("/Music/", "Jeremy Song.mp4", &tags, &persons, needle)
        };
        assert!(check(""));
        assert!(check("music")); // partialPath
        assert!(check("JEREMY")); // fileName, needle lowercased
        assert!(check("song.mp4"));
        assert!(check("live")); // manual tag
        assert!(check("alice")); // person display name
        assert!(check("SMITH"));
        assert!(!check("nope"));
        assert!(!magic_matches("/Music/", "Jeremy Song.mp4", &[], &[], "live"));
    }

    #[test]
    fn starts_with_words_lowercased_but_needle_raw() {
        assert!(starts_with_matches("Jeremy Song Live", "jer"));
        assert!(starts_with_matches("Jeremy Song Live", "son"));
        assert!(starts_with_matches("Jeremy Song Live", "live"));
        // Angular quirk: needle is not lowercased, words are.
        assert!(!starts_with_matches("Jeremy Song Live", "Son"));
        assert!(!starts_with_matches("Jeremy Song Live", "JER"));
        assert!(!starts_with_matches("Jeremy Song Live", "xyz"));
        assert!(!starts_with_matches("Jeremy Song Live", "song live"));
        assert!(starts_with_matches("Jeremy Song Live", ""));
    }

    #[test]
    fn regex_matches_file_name_case_insensitively_and_invalid_matches_all() {
        assert!(regex_matches("Jeremy Song.mp4", "jeremy"));
        assert!(regex_matches("Jeremy Song.mp4", r"SONG\.MP4"));
        assert!(regex_matches("Jeremy Song.mp4", "^jeremy"));
        assert!(!regex_matches("Jeremy Song.mp4", "live"));
        // Angular quirk: invalid pattern falls back to matching all.
        assert!(regex_matches("Jeremy Song.mp4", "([unclosed"));
        assert!(regex_matches("Jeremy Song.mp4", ""));
    }

    #[test]
    fn duplicate_length_keeps_adjacent_pairs_descending() {
        let mut items = vec![
            item("c"),
            item("a"),
            item("e"),
            item("d"),
            item("b"),
        ];
        items[0].duration = 50.0; // c
        items[1].duration = 10.0; // a
        items[2].duration = 99.0; // e (alone -> dropped)
        items[3].duration = 50.9; // d
        items[4].duration = 10.5; // b
        let kept = apply_duplicate_filter(items, DupMode::Length);
        assert_eq!(hashes(&kept), ["d", "c", "b", "a"]);
    }

    #[test]
    fn duplicate_length_chain_all_kept_via_adjacency() {
        // A≈B and B≈C (|Δ| = 0.6 < 1) even though A..C differ by 1.2:
        // adjacency (not grouping by first) keeps all three.
        let mut items = vec![item("x"), item("y"), item("z"), item("w")];
        items[0].duration = 10.0;
        items[1].duration = 10.6;
        items[2].duration = 11.2;
        items[3].duration = 30.0;
        let kept = apply_duplicate_filter(items, DupMode::Length);
        assert_eq!(hashes(&kept), ["z", "y", "x"]);
    }

    #[test]
    fn duplicate_length_exactly_one_second_apart_dropped() {
        let mut items = vec![item("a"), item("b")];
        items[0].duration = 10.0;
        items[1].duration = 11.0;
        assert!(apply_duplicate_filter(items, DupMode::Length).is_empty());
    }

    #[test]
    fn duplicate_size_threshold_is_strict() {
        let mut items = vec![item("s1"), item("s2"), item("s3"), item("s4")];
        items[0].file_size = 1000;
        items[1].file_size = 1500; // Δ = 500, not < 500 -> dropped pair
        items[2].file_size = 9000;
        items[3].file_size = 9499; // Δ = 499 < 500 -> kept
        let kept = apply_duplicate_filter(items, DupMode::Size);
        assert_eq!(hashes(&kept), ["s4", "s3"]);
    }

    #[test]
    fn duplicate_hash_keeps_equal_hash_group() {
        let mut one = item("dup");
        one.file_name = "one.mp4".to_string();
        let mut two = item("dup");
        two.file_name = "two.mp4".to_string();
        let mut three = item("aaa");
        three.file_name = "three.mp4".to_string();
        let mut four = item("dup");
        four.file_name = "four.mp4".to_string();
        let kept = apply_duplicate_filter(vec![one, two, three, four], DupMode::Hash);
        let names: Vec<&str> = kept.iter().map(|entry| entry.file_name.as_str()).collect();
        assert_eq!(names, ["one.mp4", "two.mp4", "four.mp4"]);
    }

    #[test]
    fn strict_range_excludes_boundaries() {
        let range = RangeState {
            left: 10.0,
            right: 20.0,
        };
        assert!(!in_strict_range(10.0, &range));
        assert!(!in_strict_range(20.0, &range));
        assert!(in_strict_range(15.0, &range));
        assert!(!in_strict_range(9.9, &range));
        assert!(!in_strict_range(20.1, &range));
    }

    #[test]
    fn duration_bounds_outlier_cutoff_formula() {
        // Empty -> {0, ∞} passthrough bounds.
        let empty = duration_bounds(&[]);
        assert_eq!(empty.left, 0.0);
        assert!(empty.right.is_infinite());
        // n=9: q1 = values[floor(9/4)] = values[2] = 30,
        // q3 = values[ceil(9*3/4)] = values[7] = 80, IQR = 50,
        // cutoff = min(80 + 3*50, 1000) = 230.
        let bounds = duration_bounds(&[1000.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0]);
        assert_eq!(bounds.left, 0.0);
        assert_eq!(bounds.right, 230.0);
        // Cutoff capped at max: n=8: q1 = values[2] = 30,
        // q3 = values[6] = 70, IQR = 40, min(70 + 120, 80) = 80.
        let capped = duration_bounds(&[10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0]);
        assert_eq!(capped.right, 80.0);
        // Single value zeroes the IQR under index clamping.
        let single = duration_bounds(&[42.0]);
        assert_eq!(single.right, 42.0);
    }

    #[test]
    fn fuzzy_gate_and_ordering() {
        let build = || {
            let mut scattered = item("scattered");
            scattered.clean_name = "Jxxexxrxexmxxxy".to_string();
            let mut exact = item("exact");
            exact.clean_name = "Jeremy".to_string();
            let mut unrelated = item("unrelated");
            unrelated.clean_name = "Completely Different".to_string();
            vec![scattered, exact, unrelated]
        };
        // Fewer than 3 chars -> passthrough None.
        assert!(fuzzy_rank(build(), "").is_none());
        assert!(fuzzy_rank(build(), "ab").is_none());
        // >= 3 chars -> scored, best first, unrelated excluded.
        let ranked = fuzzy_rank(build(), "jeremy").expect("3+ chars engage fuzzy");
        assert_eq!(hashes(&ranked), ["exact", "scattered"]);
        assert!(fuzzy_rank(build(), "xyz").is_some());
    }
}
