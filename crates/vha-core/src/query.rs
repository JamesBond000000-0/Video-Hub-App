//! Pure query pipeline logic: sort modes, token-set predicates,
//! magic / startsWith searches, duplicate finders, range bounds,
//! and fuzzy ranking. Moved here from the desktop shell (Task 14)
//! behind the neutral [`QueryItem`] trait so the semantics are
//! testable without the View type; the desktop `query.rs` is now a
//! thin adapter (trait impl for its grid item + re-export shim).
//! The helpers mirror the Angular pipes cited in the slice spec
//! (`sorting.pipe.ts`, `file-search.pipe.ts`, `magic-search.pipe.ts`,
//! `fuzzy-search.pipe.ts`, `start-with-search.pipe.ts`,
//! `duplicateFinder.pipe.ts`, `length-filter.pipe.ts`) and the
//! duration outlier cutoff in Angular `home.component.ts`.
//!
//! Regex decision (Task 14): the production pipeline hoists one
//! compilation per render cycle. That compilation now lives here
//! ([`compile_regex_pattern`] / [`regex_pattern_is_invalid`]) and
//! the desktop delegates to it, so the unit-tested regex predicate
//! ([`regex_matches`]) and the production path share the same code.

use fuzzy_matcher::FuzzyMatcher;
use fuzzy_matcher::skim::SkimMatcherV2;
use std::cmp::Ordering;

/// The item fields the query predicates and sort keys actually
/// read — the neutral interface between this module and any shell's
/// display item (the desktop shell implements it for its grid
/// item). `tags_len` is exposed instead of the tags themselves
/// because the sort only counts them; the tag *contents* are read
/// by the string predicates, which take plain slices.
pub trait QueryItem {
    fn hash(&self) -> &str;
    fn file_name(&self) -> &str;
    fn clean_name(&self) -> &str;
    fn partial_path(&self) -> &str;
    fn duration(&self) -> f64;
    fn file_size(&self) -> u64;
    fn times_played(&self) -> u64;
    fn last_played(&self) -> u64;
    fn stars(&self) -> f64;
    fn tags_len(&self) -> usize;
    fn birthtime(&self) -> f64;
    fn mtime(&self) -> f64;
    fn fps(&self) -> f64;
    fn width(&self) -> u64;
    fn height(&self) -> u64;
    fn playlist(&self) -> Option<f64>;
    fn year(&self) -> Option<i64>;
}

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

/// Angular `sorting.pipe.ts` sort modes, including `folderSizeAsc` /
/// `folderSizeDesc` (Phase 3 Slice 8: they compare synthetic folder
/// counts against files' `-Infinity` key — see `file_sort_key`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortMode {
    Default,
    AlphabetAsc,
    AlphabetDesc,
    AlphabetAsc2,
    AlphabetDesc2,
    AspectAsc,
    AspectDesc,
    CreatedAsc,
    CreatedDesc,
    FolderSizeAsc,
    FolderSizeDesc,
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
    /// Semantic similarity to the active semantic query. The order
    /// itself is applied by the home pipeline before sorting; this
    /// mode is a no-op here (like Default) so the pre-order stands.
    Similarity,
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
    pub fn from_setting(value: &str) -> SortMode {
        match value {
            "alphabetAsc" => SortMode::AlphabetAsc,
            "alphabetDesc" => SortMode::AlphabetDesc,
            "alphabetAsc2" => SortMode::AlphabetAsc2,
            "alphabetDesc2" => SortMode::AlphabetDesc2,
            "aspectRatioAsc" => SortMode::AspectAsc,
            "aspectRatioDesc" => SortMode::AspectDesc,
            "createdAsc" => SortMode::CreatedAsc,
            "createdDesc" => SortMode::CreatedDesc,
            "folderSizeAsc" => SortMode::FolderSizeAsc,
            "folderSizeDesc" => SortMode::FolderSizeDesc,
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
            "similarity" => SortMode::Similarity,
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
    pub fn to_setting(&self) -> &'static str {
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
            SortMode::FolderSizeAsc => "folderSizeAsc",
            SortMode::FolderSizeDesc => "folderSizeDesc",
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
            SortMode::Similarity => "similarity",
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

/// One step of the shared 64-bit LCG (Knuth MMIX constants); the
/// high 32 bits are returned because low LCG bits cycle
/// predictably. Deterministic for a given seed.
fn lcg_next(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    *state >> 32
}

/// Fisher-Yates shuffle driven by `lcg_next` seeded with `seed`
/// (shared by `sort_items` / `sort_rows` Random modes).
fn shuffle<T>(items: &mut [T], seed: u64) {
    let mut state = seed;
    for i in (1..items.len()).rev() {
        let j = (lcg_next(&mut state) as usize) % (i + 1);
        items.swap(i, j);
    }
}

/// FNV-1a 64-bit hash of `value` (preview-randomization seed).
fn fnv1a_64(value: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in value.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// JS `Math.round` (half toward +infinity), as `floor(x + 0.5)`.
fn js_math_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

/// Whether `mode` sorts descending (the `*Desc` modes; `Hash` and
/// the `*Asc` modes ascend).
fn descending(mode: SortMode) -> bool {
    matches!(
        mode,
        SortMode::AlphabetDesc
            | SortMode::AlphabetDesc2
            | SortMode::AspectDesc
            | SortMode::CreatedDesc
            | SortMode::FolderSizeDesc
            | SortMode::FpsDesc
            | SortMode::LastPlayedDesc
            | SortMode::ModifiedDesc
            | SortMode::PlaylistDesc
            | SortMode::SizeDesc
            | SortMode::StarDesc
            | SortMode::TagsDesc
            | SortMode::TimeDesc
            | SortMode::TimesPlayedDesc
            | SortMode::YearDesc
    )
}

/// The comparable key of one row under one sort mode. Both the
/// file-only sort and the row sort key through this, so the modes
/// cannot drift between them. All numeric modes compare as `f64`
/// (folder aggregates are `f64`; realistic file values — byte
/// sizes, timestamps, counts — are exact in `f64`).
#[derive(Clone)]
enum SortKey {
    Text(String),
    Natural(String),
    Num(f64),
    OptNum(Option<f64>),
}

/// Neutral key for rows a mode never compares directly (the
/// extracted `Up` row; `Default`/`Random` on any row). The variant
/// matches what the mode's key function produces for real rows.
fn neutral_sort_key(mode: SortMode) -> SortKey {
    match mode {
        SortMode::AlphabetAsc | SortMode::AlphabetDesc | SortMode::Hash => {
            SortKey::Text(String::new())
        }
        SortMode::AlphabetAsc2 | SortMode::AlphabetDesc2 => SortKey::Natural(String::new()),
        SortMode::PlaylistAsc
        | SortMode::PlaylistDesc
        | SortMode::StarAsc
        | SortMode::StarDesc
        | SortMode::YearAsc
        | SortMode::YearDesc => SortKey::OptNum(None),
        _ => SortKey::Num(0.0),
    }
}

/// Key of a real file item under `mode`, mirroring the Angular
/// `sorting.pipe.ts` property mapping. The `folderSize` case
/// follows sorting.pipe.ts:116-120 exactly: non-folders key as
/// `-Infinity` (the `parseInt(fileSizeDisplay)` branch applies
/// only to `*FOLDER*` synthetics, whose display string holds the
/// file count).
fn file_sort_key<T: QueryItem>(item: &T, mode: SortMode) -> SortKey {
    match mode {
        SortMode::AlphabetAsc | SortMode::AlphabetDesc => {
            SortKey::Text(item.file_name().to_lowercase())
        }
        SortMode::AlphabetAsc2 | SortMode::AlphabetDesc2 => {
            SortKey::Natural(item.file_name().to_string())
        }
        SortMode::AspectAsc | SortMode::AspectDesc => {
            SortKey::Num(item.width() as f64 / item.height() as f64)
        }
        SortMode::CreatedAsc | SortMode::CreatedDesc => SortKey::Num(item.birthtime()),
        SortMode::FolderSizeAsc | SortMode::FolderSizeDesc => SortKey::Num(f64::NEG_INFINITY),
        SortMode::FpsAsc | SortMode::FpsDesc => SortKey::Num(item.fps()),
        SortMode::Hash => SortKey::Text(item.hash().to_string()),
        SortMode::LastPlayedAsc | SortMode::LastPlayedDesc => {
            SortKey::Num(item.last_played() as f64)
        }
        SortMode::ModifiedAsc | SortMode::ModifiedDesc => SortKey::Num(item.mtime()),
        SortMode::PlaylistAsc | SortMode::PlaylistDesc => SortKey::OptNum(item.playlist()),
        SortMode::SizeAsc | SortMode::SizeDesc => SortKey::Num(item.file_size() as f64),
        SortMode::StarAsc | SortMode::StarDesc => SortKey::OptNum(if item.stars() == 0.5 {
            None
        } else {
            Some(item.stars())
        }),
        SortMode::TagsAsc | SortMode::TagsDesc => SortKey::Num(item.tags_len() as f64),
        SortMode::TimeAsc | SortMode::TimeDesc => SortKey::Num(item.duration()),
        SortMode::TimesPlayedAsc | SortMode::TimesPlayedDesc => {
            SortKey::Num(item.times_played() as f64)
        }
        SortMode::YearAsc | SortMode::YearDesc => {
            SortKey::OptNum(item.year().map(|year| year as f64))
        }
        SortMode::Default | SortMode::Random | SortMode::Similarity => SortKey::Num(0.0),
    }
}

/// Key of a synthetic folder row under `mode`: generic property
/// compare on the synthetic element's fields as built by
/// `folder-view.pipe.ts` (`determineFolderProperties` + the
/// `NewImageElement()` defaults the pipe leaves untouched —
/// width 0 / height 144, fps 0, no tags/playlist/year).
fn folder_sort_key(folder: &FolderItem, mode: SortMode) -> SortKey {
    match mode {
        SortMode::AlphabetAsc | SortMode::AlphabetDesc => SortKey::Text(folder.name.to_lowercase()),
        SortMode::AlphabetAsc2 | SortMode::AlphabetDesc2 => SortKey::Natural(folder.name.clone()),
        // Synthetic width/height are the NewImageElement defaults
        // 0/144 = 0.
        SortMode::AspectAsc | SortMode::AspectDesc => SortKey::Num(0.0),
        SortMode::CreatedAsc | SortMode::CreatedDesc => SortKey::Num(folder.birthtime_min),
        SortMode::FolderSizeAsc | SortMode::FolderSizeDesc => SortKey::Num(folder.count as f64),
        SortMode::FpsAsc | SortMode::FpsDesc => SortKey::Num(0.0),
        SortMode::Hash => SortKey::Text(folder.preview_hashes.join(":")),
        SortMode::LastPlayedAsc | SortMode::LastPlayedDesc => SortKey::Num(folder.last_played_max),
        SortMode::ModifiedAsc | SortMode::ModifiedDesc => SortKey::Num(folder.mtime_max),
        SortMode::PlaylistAsc | SortMode::PlaylistDesc => SortKey::OptNum(None),
        SortMode::SizeAsc | SortMode::SizeDesc => SortKey::Num(folder.total_size as f64),
        SortMode::StarAsc | SortMode::StarDesc => SortKey::OptNum(if folder.stars_avg == 0.5 {
            None
        } else {
            Some(folder.stars_avg)
        }),
        SortMode::TagsAsc | SortMode::TagsDesc => SortKey::Num(0.0),
        SortMode::TimeAsc | SortMode::TimeDesc => SortKey::Num(folder.total_duration),
        SortMode::TimesPlayedAsc | SortMode::TimesPlayedDesc => {
            SortKey::Num(folder.times_played_max)
        }
        SortMode::YearAsc | SortMode::YearDesc => SortKey::OptNum(None),
        SortMode::Default | SortMode::Random | SortMode::Similarity => SortKey::Num(0.0),
    }
}

fn row_sort_key<T: QueryItem>(row: &GridRow<T>, mode: SortMode) -> SortKey {
    match row {
        GridRow::File(item) => file_sort_key(item, mode),
        GridRow::Folder(folder) => folder_sort_key(folder, mode),
        GridRow::Up { .. } => neutral_sort_key(mode),
    }
}

/// Compare two same-mode keys (mismatched variants — unreachable
/// when both come from the same mode's key function — are equal).
fn cmp_sort_keys(a: &SortKey, b: &SortKey, mode: SortMode) -> Ordering {
    let descending = descending(mode);
    match (a, b) {
        (SortKey::Text(x), SortKey::Text(y)) => {
            if descending {
                y.cmp(x)
            } else {
                x.cmp(y)
            }
        }
        (SortKey::Natural(x), SortKey::Natural(y)) => {
            if descending {
                natural_cmp(y, x)
            } else {
                natural_cmp(x, y)
            }
        }
        (SortKey::Num(x), SortKey::Num(y)) => cmp_f64_dir(*x, *y, descending),
        (SortKey::OptNum(x), SortKey::OptNum(y)) => cmp_opt_missing_last(*x, *y, descending),
        _ => Ordering::Equal,
    }
}

/// Sort `items` in place per `mode`. Ties keep their input order
/// (stable sort, as in Angular). `Default` leaves hub order
/// untouched. `Random` is a Fisher-Yates shuffle driven by an LCG
/// seeded with `shuffle_seed` (deterministic per seed; the caller
/// reseeds when the mode is (re)selected).
pub fn sort_items<T: QueryItem>(items: &mut [T], mode: SortMode, shuffle_seed: u64) {
    match mode {
        SortMode::Default | SortMode::Similarity => {}
        SortMode::Random => shuffle(items, shuffle_seed),
        _ => items
            .sort_by(|a, b| cmp_sort_keys(&file_sort_key(a, mode), &file_sort_key(b, mode), mode)),
    }
}

/// One synthetic folder row (Angular `*FOLDER*` element):
/// aggregates over the folder's files per
/// `determineFolderProperties` (`folder-view.pipe.ts:32-79`),
/// plus the folder's display name and full partial path.
#[derive(Clone, Debug, PartialEq)]
pub struct FolderItem {
    pub name: String,
    pub partial_path: String,
    pub count: u64,
    pub total_duration: f64,
    pub total_size: u64,
    pub stars_avg: f64,
    pub times_played_max: f64,
    pub last_played_max: f64,
    pub mtime_max: f64,
    pub birthtime_min: f64,
    pub preview_hashes: Vec<String>,
}

/// One display row after the folder-view stage: a real file, a
/// synthetic folder, or the `*UP*` navigation row (first, when
/// inside a folder).
#[derive(Clone, Debug, PartialEq)]
pub enum GridRow<T> {
    File(T),
    Folder(FolderItem),
    Up { parent_path: String },
}

/// Angular `folderSizePipe` (`folder-size.pipe.ts`):
/// `count >= 1000` renders as `floor(count / 1000)` + `"k"`.
pub fn format_folder_count(count: u64) -> String {
    if count >= 1000 {
        format!("{}k", count / 1000)
    } else {
        count.to_string()
    }
}

/// Up to 4 preview hashes for a folder group (Angular
/// `extractFourPreviewHashes`): the first 4 in encounter order,
/// or — when `randomize` and the group has more than 4 files — a
/// deterministic pseudo-random 4 without replacement (LCG seeded
/// from FNV-1a of the folder's partial path XOR the file count,
/// stable across renders; a recorded deviation from Angular's
/// per-render `Math.random`).
fn folder_preview_hashes<T: QueryItem>(
    files: &[T],
    partial_path: &str,
    randomize: bool,
) -> Vec<String> {
    if randomize && files.len() > 4 {
        let mut state = fnv1a_64(partial_path) ^ files.len() as u64;
        let mut remaining: Vec<String> = files.iter().map(|file| file.hash().to_string()).collect();
        let mut picked = Vec::with_capacity(4);
        for _ in 0..4 {
            let index = (lcg_next(&mut state) as usize) % remaining.len();
            picked.push(remaining.remove(index));
        }
        picked
    } else {
        files
            .iter()
            .take(4)
            .map(|file| file.hash().to_string())
            .collect()
    }
}

/// Aggregate one folder group exactly like
/// `determineFolderProperties` (`folder-view.pipe.ts:32-79`):
/// size/duration sums, timesPlayed/lastPlayed/mtime maxima,
/// birthtime minimum (init `Number.MAX_SAFE_INTEGER`), and the
/// star average over files with `stars != 0.5` rounded via
/// `Math.round(avg - 0.5) + 0.5` (NaN/0 fall back to `0.5`).
fn aggregate_folder<T: QueryItem>(
    name: String,
    partial_path: String,
    files: &[T],
    randomize: bool,
) -> FolderItem {
    let mut birthtime_min = 9007199254740991.0_f64; // Number.MAX_SAFE_INTEGER
    let mut last_played_max: u64 = 0;
    let mut mtime_max = 0.0_f64;
    let mut star_sum = 0.0_f64;
    let mut star_count: u64 = 0;
    let mut times_played_max: u64 = 0;
    let mut total_duration = 0.0_f64;
    let mut total_size: u64 = 0;
    for element in files {
        total_size += element.file_size();
        total_duration += element.duration();
        if element.times_played() > times_played_max {
            times_played_max = element.times_played();
        }
        if element.last_played() > last_played_max {
            last_played_max = element.last_played();
        }
        if element.mtime() > mtime_max {
            mtime_max = element.mtime();
        }
        if element.birthtime() < birthtime_min {
            birthtime_min = element.birthtime();
        }
        if element.stars() != 0.5 {
            star_count += 1;
            star_sum += element.stars();
        }
    }
    let star_average = star_sum / star_count as f64;
    let rounded = js_math_round(star_average - 0.5) + 0.5;
    let stars_avg = if rounded == 0.0 || rounded.is_nan() {
        0.5
    } else {
        rounded
    };
    let preview_hashes = folder_preview_hashes(files, &partial_path, randomize);
    FolderItem {
        name,
        partial_path,
        count: files.len() as u64,
        total_duration,
        total_size,
        stars_avg,
        times_played_max: times_played_max as f64,
        last_played_max: last_played_max as f64,
        mtime_max,
        birthtime_min,
        preview_hashes,
    }
}

/// The folder-view stage (`folder-view.pipe.ts` `transform`):
/// subset = items whose `partial_path` equals `nav_path` or
/// starts with `nav_path + "/"` (root `""` keeps every item);
/// group by the first path segment below `nav_path` (exact-path
/// items form the direct-files group); emit `Up` first when
/// `nav_path` is non-empty (parent = path up to the last `/`,
/// `""` at the top level), then the groups in first-appearance
/// (Map insertion) order — direct files as `File` rows in input
/// order, each other group as one aggregated `Folder` row. Group
/// paths are built Angular-style: `nav_path + "/" + segment`
/// (`"/" + segment` at the root), on the core partialPath format
/// (`"/"`, `"/sub"`, `"/sub/inner"`).
pub fn folder_view<T: QueryItem + Clone>(
    items: Vec<T>,
    nav_path: &str,
    randomize: bool,
) -> Vec<GridRow<T>> {
    let subset: Vec<T> = if nav_path.is_empty() {
        items
    } else {
        let prefix = format!("{nav_path}/");
        items
            .into_iter()
            .filter(|item| {
                item.partial_path() == nav_path || item.partial_path().starts_with(&prefix)
            })
            .collect()
    };

    // Groups in first-appearance order; key "" = direct files,
    // otherwise the first segment below `nav_path`.
    let mut groups: Vec<(String, Vec<T>)> = Vec::new();
    for item in subset {
        let remainder = if nav_path.is_empty() {
            item.partial_path()
        } else {
            &item.partial_path()[nav_path.len()..]
        };
        // Remainder is "" (exact path) or "/segment/..."; the
        // first segment after the leading '/' names the group.
        let after_slash = remainder.strip_prefix('/').unwrap_or(remainder);
        let segment = after_slash.split('/').next().unwrap_or("");
        match groups.iter_mut().find(|(key, _)| key == segment) {
            Some((_, group)) => group.push(item),
            None => groups.push((segment.to_string(), vec![item])),
        }
    }

    let mut rows = Vec::new();
    if !nav_path.is_empty() {
        let parent_path = match nav_path.rfind('/') {
            Some(index) => &nav_path[..index],
            None => "",
        };
        rows.push(GridRow::Up {
            parent_path: parent_path.to_string(),
        });
    }
    for (segment, files) in groups {
        if segment.is_empty() {
            rows.extend(files.into_iter().map(GridRow::File));
        } else {
            let partial_path = if nav_path.is_empty() {
                format!("/{segment}")
            } else {
                format!("{nav_path}/{segment}")
            };
            rows.push(GridRow::Folder(aggregate_folder(
                segment,
                partial_path,
                &files,
                randomize,
            )));
        }
    }
    rows
}

/// Sort display rows per `mode`, sharing `sort_items`' key logic
/// (`sort_rows` compares folder aggregates for folder rows). The
/// `Up` row is pinned first always (Angular `sorting.pipe.ts`
/// UP handling): extracted before sorting — including `Random` —
/// and prepended after. `Default` leaves the remaining order
/// untouched.
pub fn sort_rows<T: QueryItem>(rows: &mut Vec<GridRow<T>>, mode: SortMode, shuffle_seed: u64) {
    let mut ups: Vec<GridRow<T>> = Vec::new();
    let mut rest: Vec<GridRow<T>> = Vec::with_capacity(rows.len());
    for row in rows.drain(..) {
        if matches!(row, GridRow::Up { .. }) {
            ups.push(row);
        } else {
            rest.push(row);
        }
    }
    match mode {
        SortMode::Default | SortMode::Similarity => {}
        SortMode::Random => shuffle(&mut rest, shuffle_seed),
        _ => {
            rest.sort_by(|a, b| cmp_sort_keys(&row_sort_key(a, mode), &row_sort_key(b, mode), mode))
        }
    }
    rows.extend(ups);
    rows.extend(rest);
}

/// Digit-chunk-aware ("natural order") string compare for the
/// Alphabet2 modes: maximal runs of ASCII digits compare by numeric
/// value, other chunks compare lexicographically.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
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
pub enum TokenMode {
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
pub fn token_set_substring_matches(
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

/// Transcript token filter (AND): every token must occur, as a
/// case-insensitive substring, in the transcript full text. An empty
/// token list matches everything; an item without a transcript
/// matches nothing while tokens are present. The index stores the
/// text already lowercased, and lowercasing again is idempotent, so
/// callers may pass either form.
pub fn transcript_matches(transcript: Option<&str>, tokens: &[String]) -> bool {
    if tokens.is_empty() {
        return true;
    }
    let Some(text) = transcript else {
        return false;
    };
    let text = text.to_lowercase();
    tokens
        .iter()
        .all(|token| text.contains(&token.to_lowercase()))
}

/// shortcut: folder token-set match including the Angular shortcut;
/// when the first token starts with `/`, it is a case-sensitive prefix
/// match against `partial_path` regardless of mode or remaining tokens;
/// revisit when the filter syntax is unified.
pub fn folder_token_matches(partial_path: &str, tokens: &[String], mode: TokenMode) -> bool {
    if let Some(first) = tokens.first() {
        if first.starts_with('/') {
            return partial_path.starts_with(first.as_str());
        }
    }
    token_set_substring_matches(partial_path, tokens, mode)
}

/// Angular `magicSearchPipe` predicate: empty needle matches all;
/// otherwise any of partial path, file name, manual tags (joined
/// with `,` like the pipe's `tags.join()`), person display names, or
/// the transcript full text contains the needle,
/// case-insensitively.
pub fn magic_matches(
    partial_path: &str,
    file_name: &str,
    tags: &[String],
    person_names: &[String],
    transcript: Option<&str>,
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
        || transcript.is_some_and(|text| text.to_lowercase().contains(&needle_lower))
}

/// Angular `startsWithSearchPipe` predicate: some whitespace-split
/// word of the lowercased clean name starts with `needle`. The
/// needle is NOT lowercased (Angular quirk preserved), so an
/// uppercase needle never matches.
pub fn starts_with_matches(clean_name: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    clean_name
        .to_lowercase()
        .split_whitespace()
        .any(|word| word.starts_with(needle))
}

/// Compile one regex search pattern once (case-insensitive, per
/// Angular `regexSearchPipe`); empty pattern => `None` (pass-all,
/// no error). The home pipeline compiles at most once per render
/// cycle through this fn and matches with the compiled form --
/// never per item -- so this IS the production path, not a copy.
pub fn compile_regex_pattern(pattern: &str) -> Option<regex::Regex> {
    if pattern.is_empty() {
        None
    } else {
        regex::RegexBuilder::new(pattern)
            .case_insensitive(true)
            .build()
            .ok()
    }
}

/// Whether a regex pattern is invalid (non-empty and fails to
/// compile) -- the pass-all + error-note condition.
pub fn regex_pattern_is_invalid(pattern: &str) -> bool {
    !pattern.is_empty() && compile_regex_pattern(pattern).is_none()
}

/// Angular `regexSearchPipe` predicate over `file_name`: empty
/// pattern matches all; otherwise a case-insensitive regex search
/// via [`compile_regex_pattern`] (the production compilation).
/// An invalid pattern matches all (the pipe falls back to an empty
/// regex and flags the error via a side effect; surfacing that
/// error note is the caller's job).
pub fn regex_matches(file_name: &str, pattern: &str) -> bool {
    if pattern.is_empty() {
        return true;
    }
    match compile_regex_pattern(pattern) {
        Some(compiled) => compiled.is_match(file_name),
        None => true,
    }
}

/// Which feature the duplicate finder groups by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DupMode {
    Length,
    Size,
    Hash,
}

/// Duplicate-finder order for `mode`: duration descending, file
/// size descending, hash ascending.
fn cmp_duplicate_order<T: QueryItem>(a: &T, b: &T, mode: DupMode) -> Ordering {
    match mode {
        DupMode::Length => cmp_f64(b.duration(), a.duration()),
        DupMode::Size => b.file_size().cmp(&a.file_size()),
        DupMode::Hash => a.hash().cmp(&b.hash()),
    }
}

/// Whether two neighbours in duplicate order are near-duplicates:
/// |Δduration| < 1.0, |ΔfileSize| < 500, or equal hash.
fn adjacent_duplicate<T: QueryItem>(a: &T, b: &T, mode: DupMode) -> bool {
    match mode {
        DupMode::Length => (a.duration() - b.duration()).abs() < 1.0,
        DupMode::Size => a.file_size().abs_diff(b.file_size()) < 500,
        DupMode::Hash => a.hash() == b.hash(),
    }
}

/// Angular `duplicateFinderPipe`: sort by the feature (duration
/// descending, file size descending, hash ascending — the pipe's
/// `timeDesc` / `sizeDesc` / `hash` sorts), then keep every item
/// that has an adjacent near-duplicate in that order
/// (|Δduration| < 1.0, |ΔfileSize| < 500, or equal hash), preserving
/// the sorted order.
pub fn apply_duplicate_filter<T: QueryItem>(items: Vec<T>, mode: DupMode) -> Vec<T> {
    let mut sorted = items;
    sorted.sort_by(|a, b| cmp_duplicate_order(a, b, mode));
    let keep: Vec<bool> = (0..sorted.len())
        .map(|i| {
            (i > 0 && adjacent_duplicate(&sorted[i - 1], &sorted[i], mode))
                || (i + 1 < sorted.len() && adjacent_duplicate(&sorted[i], &sorted[i + 1], mode))
        })
        .collect();
    sorted
        .into_iter()
        .zip(keep)
        .filter_map(|(entry, keep)| keep.then_some(entry))
        .collect()
}

/// Duplicate groups as indices into `items`: the same order and
/// adjacency rules as `apply_duplicate_filter`, grouped into maximal
/// runs of adjacent near-duplicates. Runs of one are dropped, so
/// every index appears in at most one group.
pub fn duplicate_groups<T: QueryItem>(items: &[T], mode: DupMode) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&a, &b| cmp_duplicate_order(&items[a], &items[b], mode));
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut run: Vec<usize> = Vec::new();
    for index in order {
        match run.last() {
            Some(&last) if adjacent_duplicate(&items[last], &items[index], mode) => {
                run.push(index);
            }
            Some(_) => {
                if run.len() > 1 {
                    groups.push(std::mem::take(&mut run));
                } else {
                    run.clear();
                }
                run.push(index);
            }
            None => run.push(index),
        }
    }
    if run.len() > 1 {
        groups.push(run);
    }
    groups
}

/// Strict range bounds (`v > left && v < right`), per the Angular
/// range-filter pipes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RangeState {
    pub left: f64,
    pub right: f64,
}

/// `v > left && v < right` (boundaries excluded).
pub fn in_strict_range(v: f64, r: &RangeState) -> bool {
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
pub fn duration_bounds(durations: &[f64]) -> RangeState {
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
    RangeState { left: 0.0, right }
}

/// Fuzzy ranking over `clean_name` (Skim V2 via `fuzzy-matcher`,
/// approximating the Angular Fuse.js pipe): `None` (passthrough)
/// when the query has fewer than 3 chars; otherwise the items whose
/// fuzzy score is > 0, best score first.
pub fn fuzzy_rank<T: QueryItem>(items: Vec<T>, query: &str) -> Option<Vec<T>> {
    if query.chars().count() < 3 {
        return None;
    }
    let matcher = SkimMatcherV2::default();
    let mut scored: Vec<(i64, T)> = Vec::new();
    for entry in items {
        if let Some(score) = matcher.fuzzy_match(&entry.clean_name(), query) {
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

    /// Fixture DTO standing in for a shell's display item: only
    /// the fields the query logic reads, with the same defaults
    /// the desktop fixture used.
    #[derive(Clone, Debug, Default)]
    struct TestItem {
        hash: String,
        file_name: String,
        clean_name: String,
        partial_path: String,
        duration: f64,
        width: u64,
        height: u64,
        stars: f64,
        times_played: u64,
        file_size: u64,
        last_played: u64,
        tags: Vec<String>,
        birthtime: f64,
        mtime: f64,
        fps: f64,
        playlist: Option<f64>,
        year: Option<i64>,
        file_size_display: String,
    }

    impl QueryItem for TestItem {
        fn hash(&self) -> &str {
            &self.hash
        }
        fn file_name(&self) -> &str {
            &self.file_name
        }
        fn clean_name(&self) -> &str {
            &self.clean_name
        }
        fn partial_path(&self) -> &str {
            &self.partial_path
        }
        fn duration(&self) -> f64 {
            self.duration
        }
        fn file_size(&self) -> u64 {
            self.file_size
        }
        fn times_played(&self) -> u64 {
            self.times_played
        }
        fn last_played(&self) -> u64 {
            self.last_played
        }
        fn stars(&self) -> f64 {
            self.stars
        }
        fn tags_len(&self) -> usize {
            self.tags.len()
        }
        fn birthtime(&self) -> f64 {
            self.birthtime
        }
        fn mtime(&self) -> f64 {
            self.mtime
        }
        fn fps(&self) -> f64 {
            self.fps
        }
        fn width(&self) -> u64 {
            self.width
        }
        fn height(&self) -> u64 {
            self.height
        }
        fn playlist(&self) -> Option<f64> {
            self.playlist
        }
        fn year(&self) -> Option<i64> {
            self.year
        }
    }

    fn item(hash: &str) -> TestItem {
        TestItem {
            hash: hash.to_string(),
            file_name: format!("{hash}.mp4"),
            clean_name: hash.to_string(),
            stars: 0.5,
            ..TestItem::default()
        }
    }

    fn hashes(items: &[TestItem]) -> Vec<&str> {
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
            (SortMode::FolderSizeAsc, "folderSizeAsc"),
            (SortMode::FolderSizeDesc, "folderSizeDesc"),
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
            (SortMode::Similarity, "similarity"),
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
        assert_eq!(SortMode::from_setting("ALPHABETASC"), SortMode::Default);
    }

    #[test]
    fn sort_default_preserves_order() {
        let mut items = vec![item("c"), item("a"), item("b")];
        sort_items(&mut items, SortMode::Default, 42);
        assert_eq!(hashes(&items), ["c", "a", "b"]);
    }

    #[test]
    fn sort_similarity_keeps_the_preordered_sequence() {
        // Similarity order is applied by the home pipeline before
        // sorting; the sort stage itself must not disturb it.
        let mut items = vec![item("b"), item("c"), item("a")];
        sort_items(&mut items, SortMode::Similarity, 42);
        assert_eq!(hashes(&items), ["b", "c", "a"]);
        let mut rows: Vec<GridRow<TestItem>> = items.into_iter().map(GridRow::File).collect();
        sort_rows(&mut rows, SortMode::Similarity, 42);
        let row_hashes: Vec<&str> = rows
            .iter()
            .map(|row| match row {
                GridRow::File(item) => item.hash.as_str(),
                _ => "",
            })
            .collect();
        assert_eq!(row_hashes, ["b", "c", "a"]);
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

    type Setter = fn(&mut TestItem, f64);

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
        check_numeric(SortMode::AspectAsc, SortMode::AspectDesc, |entry, value| {
            entry.width = (value * 10.0) as u64;
            entry.height = 10;
        });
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
        let base: Vec<TestItem> = ["a", "b", "c", "d", "e", "f"]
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
        for mode in [
            TokenMode::Union,
            TokenMode::Intersection,
            TokenMode::Exclusion,
        ] {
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
        assert!(folder_token_matches(
            path,
            &strs(&["/music"]),
            TokenMode::Union
        ));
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
        assert!(folder_token_matches(
            path,
            &strs(&["ROCK"]),
            TokenMode::Union
        ));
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
            magic_matches(
                "/Music/",
                "Jeremy Song.mp4",
                &tags,
                &persons,
                Some("the quiet part"),
                needle,
            )
        };
        assert!(check(""));
        assert!(check("music")); // partialPath
        assert!(check("JEREMY")); // fileName, needle lowercased
        assert!(check("song.mp4"));
        assert!(check("live")); // manual tag
        assert!(check("alice")); // person display name
        assert!(check("SMITH"));
        assert!(check("QUIET")); // transcript full text
        assert!(!check("nope"));
        assert!(!magic_matches(
            "/Music/",
            "Jeremy Song.mp4",
            &[],
            &[],
            None,
            "live"
        ));
        // A missing transcript never matches transcript-only needles.
        assert!(!magic_matches("", "", &[], &[], None, "quiet"));
    }

    #[test]
    fn transcript_matches_requires_every_token_case_insensitively() {
        let tokens = strs(&["Hello", "WORLD"]);
        assert!(transcript_matches(Some("hello big world"), &tokens));
        assert!(!transcript_matches(Some("hello there"), &tokens), "AND");
        assert!(!transcript_matches(None, &tokens), "no transcript");
        // Empty token set passes everything, transcript or not.
        assert!(transcript_matches(None, &[]));
        assert!(transcript_matches(Some("anything"), &[]));
        // Empty tokens are harmless (a substring test always matches).
        assert!(transcript_matches(Some("anything"), &strs(&[""])));
        assert!(!transcript_matches(None, &strs(&[""])));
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
        let mut items = vec![item("c"), item("a"), item("e"), item("d"), item("b")];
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

    fn items_with_durations(durations: &[f64]) -> Vec<TestItem> {
        durations
            .iter()
            .enumerate()
            .map(|(index, &duration)| {
                let mut entry = item(&format!("h{index}"));
                entry.duration = duration;
                entry
            })
            .collect()
    }

    #[test]
    fn duplicate_groups_collects_chains_once() {
        // durations 10.0, 10.5, 11.2 (chain a~b~c) and 100.0 (single)
        let items = items_with_durations(&[10.0, 10.5, 11.2, 100.0]);
        let groups = duplicate_groups(&items, DupMode::Length);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].len(), 3);
        // Indices point into the input slice, in sorted (desc) order.
        assert_eq!(groups[0], vec![2, 1, 0]);
    }

    #[test]
    fn duplicate_groups_size_and_hash_modes() {
        let mut items = items_with_durations(&[0.0; 4]);
        items[0].file_size = 1000;
        items[1].file_size = 1100;
        items[2].file_size = 2500;
        items[3].file_size = 9000;
        assert_eq!(duplicate_groups(&items, DupMode::Size), vec![vec![1, 0]]);

        let items = vec![item("dup"), item("other"), item("dup")];
        // Sorted by hash: dup(0), dup(2), other(1).
        assert_eq!(duplicate_groups(&items, DupMode::Hash), vec![vec![0, 2]]);
    }

    #[test]
    fn duplicate_groups_empty_and_all_singletons() {
        assert!(duplicate_groups::<TestItem>(&[], DupMode::Length).is_empty());
        let items = items_with_durations(&[10.0, 20.0, 30.0]);
        assert!(duplicate_groups(&items, DupMode::Length).is_empty());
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

    // --- Slice 8 Task 1: folder synthetics grouping + row sorting ---

    fn path_item(hash: &str, partial_path: &str) -> TestItem {
        let mut entry = item(hash);
        entry.partial_path = partial_path.to_string();
        entry
    }

    fn row_labels(rows: &[GridRow<TestItem>]) -> Vec<String> {
        rows.iter()
            .map(|row| match row {
                GridRow::File(entry) => format!("file:{}", entry.hash),
                GridRow::Folder(folder) => format!("folder:{}:{}", folder.name, folder.count),
                GridRow::Up { parent_path } => format!("up:{parent_path}"),
            })
            .collect()
    }

    fn find_folder<'a>(rows: &'a [GridRow<TestItem>], name: &str) -> &'a FolderItem {
        rows.iter()
            .find_map(|row| match row {
                GridRow::Folder(folder) if folder.name == name => Some(folder),
                _ => None,
            })
            .expect("folder present")
    }

    fn folder_row(name: &str, count: u64) -> FolderItem {
        FolderItem {
            name: name.to_string(),
            partial_path: format!("/{name}"),
            count,
            total_duration: 0.0,
            total_size: 0,
            stars_avg: 0.5,
            times_played_max: 0.0,
            last_played_max: 0.0,
            mtime_max: 0.0,
            birthtime_min: 0.0,
            preview_hashes: Vec::new(),
        }
    }

    #[test]
    fn folder_view_root_groups_by_first_segment_in_map_order() {
        // Angular `folder-view.pipe.ts`: groups are keyed by the
        // first subfolder segment and emitted in first-appearance
        // (Map insertion) order; the direct-files group ("") is
        // emitted as a block at its first-appearance position.
        let rows = folder_view(
            vec![
                path_item("r1", "/"),
                path_item("s1", "/sub"),
                path_item("r2", "/"),
                path_item("s2", "/sub/inner"),
                path_item("o1", "/other"),
                path_item("s3", "/sub"),
            ],
            "",
            false,
        );
        assert_eq!(
            row_labels(&rows),
            ["file:r1", "file:r2", "folder:sub:3", "folder:other:1"]
        );
        assert_eq!(find_folder(&rows, "sub").partial_path, "/sub");
        assert_eq!(find_folder(&rows, "other").partial_path, "/other");
        // No UP row at the root.
        assert!(rows.iter().all(|row| !matches!(row, GridRow::Up { .. })));
    }

    #[test]
    fn folder_view_empty_partial_path_is_direct_root_file() {
        let rows = folder_view(vec![path_item("root", "")], "", false);
        assert_eq!(row_labels(&rows), ["file:root"]);
    }

    #[test]
    fn folder_view_nested_prefix_up_subset_and_group_order() {
        let rows = folder_view(
            vec![
                path_item("d1", "/sub/inner"),
                path_item("f1", "/sub"),
                path_item("x1", "/other"),
                path_item("x2", "/sub2"),
                path_item("d2", "/sub/inner/deeper"),
                path_item("d3", "/sub/inner2"),
            ],
            "/sub",
            false,
        );
        // UP first (parent "" at top level), then groups in
        // first-appearance order; "/other" and the prefix-trap
        // "/sub2" are outside the subset.
        assert_eq!(
            row_labels(&rows),
            ["up:", "folder:inner:2", "file:f1", "folder:inner2:1"]
        );
        assert_eq!(find_folder(&rows, "inner").partial_path, "/sub/inner");
        assert_eq!(find_folder(&rows, "inner2").partial_path, "/sub/inner2");
    }

    #[test]
    fn folder_up_parent_path_computation() {
        let rows = folder_view(vec![path_item("x", "/a/b/c/d")], "/a/b/c", false);
        assert_eq!(row_labels(&rows), ["up:/a/b", "folder:d:1"]);

        let rows = folder_view(vec![path_item("x", "/sub")], "/sub", false);
        assert_eq!(row_labels(&rows), ["up:", "file:x"]);

        // Nav without any '/' also parents to "" (Angular
        // `substring(0, lastIndexOf('/'))` with -1 -> "").
        let rows = folder_view(vec![path_item("x", "sub")], "sub", false);
        assert_eq!(row_labels(&rows), ["up:", "file:x"]);
    }

    #[test]
    fn folder_aggregates_match_determine_folder_properties() {
        let mut f1 = path_item("f1", "/agg");
        f1.file_size = 100;
        f1.duration = 10.0;
        f1.times_played = 3;
        f1.last_played = 100;
        f1.mtime = 1000.0;
        f1.birthtime = 500.0;
        f1.stars = 5.5;
        let mut f2 = path_item("f2", "/agg");
        f2.file_size = 250;
        f2.duration = 20.5;
        f2.times_played = 7;
        f2.last_played = 50;
        f2.mtime = 2000.0;
        f2.birthtime = 300.0;
        f2.stars = 3.5;
        let mut f3 = path_item("f3", "/agg");
        f3.file_size = 50;
        f3.duration = 9.5;
        f3.times_played = 1;
        f3.last_played = 200;
        f3.mtime = 1500.0;
        f3.birthtime = 800.0;
        f3.stars = 0.5; // unrated sentinel: excluded from the average
        let mut n1 = path_item("n1", "/none");
        n1.stars = 0.5;
        let mut n2 = path_item("n2", "/none");
        n2.stars = 0.5;
        let mut r1 = path_item("r1", "/round");
        r1.stars = 1.5;
        let mut r2 = path_item("r2", "/round");
        r2.stars = 2.5;
        let mut z1 = path_item("z1", "/zero");
        z1.stars = 0.0;

        let rows = folder_view(vec![f1, f2, f3, n1, n2, r1, r2, z1], "", false);

        let agg = find_folder(&rows, "agg");
        assert_eq!(agg.count, 3);
        assert_eq!(agg.total_size, 400);
        assert_eq!(agg.total_duration, 40.0);
        assert_eq!(agg.times_played_max, 7.0);
        assert_eq!(agg.last_played_max, 200.0);
        assert_eq!(agg.mtime_max, 2000.0);
        assert_eq!(agg.birthtime_min, 300.0);
        // avg(5.5, 3.5) = 4.5 -> round(4.5 - 0.5) + 0.5 = 4.5.
        assert_eq!(agg.stars_avg, 4.5);

        // All unrated: NaN average falls back to the 0.5 sentinel.
        assert_eq!(find_folder(&rows, "none").stars_avg, 0.5);
        // avg(1.5, 2.5) = 2.0 -> round(1.5) + 0.5 = 2.5 (JS half-up).
        assert_eq!(find_folder(&rows, "round").stars_avg, 2.5);
        // avg 0.0 -> JS Math.round(-0.5) is -0, +0.5 = 0.5 (not -0.5).
        assert_eq!(find_folder(&rows, "zero").stars_avg, 0.5);
    }

    #[test]
    fn folder_preview_hashes_first_four_and_randomized_stable() {
        let six: Vec<TestItem> = (1..=6)
            .map(|n| path_item(&format!("p{n}"), "/prev"))
            .collect();
        let rows = folder_view(six.clone(), "", false);
        assert_eq!(
            find_folder(&rows, "prev").preview_hashes,
            ["p1", "p2", "p3", "p4"]
        );

        // Randomize only engages above 4 files; exactly 4 keeps
        // encounter order.
        let four: Vec<TestItem> = (1..=4)
            .map(|n| path_item(&format!("q{n}"), "/prev4"))
            .collect();
        let rows = folder_view(four, "", true);
        assert_eq!(
            find_folder(&rows, "prev4").preview_hashes,
            ["q1", "q2", "q3", "q4"]
        );

        // Randomized >4: deterministic across calls (seeded from
        // the folder partial_path XOR count), 4 distinct hashes
        // drawn from the folder's files.
        let first = folder_view(six.clone(), "", true);
        let second = folder_view(six, "", true);
        let a = find_folder(&first, "prev").preview_hashes.clone();
        let b = find_folder(&second, "prev").preview_hashes.clone();
        assert_eq!(a, b);
        assert_eq!(a.len(), 4);
        let distinct: std::collections::HashSet<&String> = a.iter().collect();
        assert_eq!(distinct.len(), 4);
        for hash in &a {
            assert!(["p1", "p2", "p3", "p4", "p5", "p6"].contains(&hash.as_str()));
        }

        // 5 files randomized: also stable.
        let five: Vec<TestItem> = (1..=5)
            .map(|n| path_item(&format!("s{n}"), "/prev5"))
            .collect();
        let first = folder_view(five.clone(), "", true);
        let second = folder_view(five, "", true);
        assert_eq!(
            find_folder(&first, "prev5").preview_hashes,
            find_folder(&second, "prev5").preview_hashes
        );
        assert_eq!(find_folder(&first, "prev5").preview_hashes.len(), 4);
    }

    #[test]
    fn format_folder_count_boundaries() {
        // Angular `folderSizePipe`: >= 1000 -> floor(count/1000)+"k".
        assert_eq!(format_folder_count(0), "0");
        assert_eq!(format_folder_count(1), "1");
        assert_eq!(format_folder_count(999), "999");
        assert_eq!(format_folder_count(1000), "1k");
        assert_eq!(format_folder_count(1999), "1k");
        assert_eq!(format_folder_count(2000), "2k");
        assert_eq!(format_folder_count(123456), "123k");
    }

    #[test]
    fn sort_rows_up_pinned_first_under_all_modes() {
        let mut a = item("a");
        a.duration = 1.0;
        let mut b = item("b");
        b.duration = 2.0;
        let base = vec![
            GridRow::File(b),
            GridRow::Up {
                parent_path: String::new(),
            },
            GridRow::Folder(folder_row("f", 2)),
            GridRow::File(a),
        ];
        for mode in [
            SortMode::Default,
            SortMode::TimeAsc,
            SortMode::TimeDesc,
            SortMode::FolderSizeAsc,
            SortMode::FolderSizeDesc,
            SortMode::Random,
        ] {
            let mut rows = base.clone();
            sort_rows(&mut rows, mode, 42);
            assert!(
                matches!(rows[0], GridRow::Up { .. }),
                "UP must stay first under {:?}",
                mode
            );
        }
        // TimeAsc: folder duration 0 < a(1) < b(2).
        let mut rows = base.clone();
        sort_rows(&mut rows, SortMode::TimeAsc, 0);
        assert_eq!(row_labels(&rows), ["up:", "folder:f:2", "file:a", "file:b"]);
        // Random: the rest is a permutation of the non-UP rows.
        let mut rows = base.clone();
        sort_rows(&mut rows, SortMode::Random, 42);
        let mut rest = row_labels(&rows[1..]);
        rest.sort();
        assert_eq!(rest, ["file:a", "file:b", "folder:f:2"]);
    }

    #[test]
    fn sort_rows_folder_aggregate_keys_match_file_keys() {
        let mut big = folder_row("big", 5);
        big.total_duration = 30.0;
        big.total_size = 300;
        big.times_played_max = 9.0;
        big.last_played_max = 900.0;
        big.mtime_max = 9000.0;
        big.birthtime_min = 100.0;
        big.stars_avg = 4.5;
        big.preview_hashes = vec!["z1".to_string()];
        let mut small = folder_row("small", 1);
        small.total_duration = 5.0;
        small.total_size = 50;
        small.times_played_max = 1.0;
        small.last_played_max = 10.0;
        small.mtime_max = 10.0;
        small.birthtime_min = 900.0;
        small.stars_avg = 1.5;
        small.preview_hashes = vec!["a1".to_string()];

        let mut mid = item("m1");
        mid.file_name = "mid.mp4".to_string();
        mid.duration = 10.0;
        mid.file_size = 100;
        mid.times_played = 5;
        mid.last_played = 50;
        mid.mtime = 500.0;
        mid.birthtime = 500.0;
        mid.stars = 3.5;
        mid.tags = vec!["a".to_string(), "b".to_string()];
        mid.fps = 30.0;
        mid.width = 200;
        mid.height = 100;
        mid.playlist = Some(5.0);
        mid.year = Some(2001);

        let base = vec![
            GridRow::Folder(big),
            GridRow::Folder(small),
            GridRow::File(mid),
        ];
        let labels_for = |mode: SortMode| {
            let mut rows = base.clone();
            sort_rows(&mut rows, mode, 7);
            row_labels(&rows)
        };
        let small_first = ["folder:small:1", "file:m1", "folder:big:5"];
        let big_first = ["folder:big:5", "file:m1", "folder:small:1"];
        // duration=sum, fileSize=sum, timesPlayed=max, lastPlayed=max,
        // mtime=max, stars=avg: small < file < big (desc reversed).
        for (asc, desc) in [
            (SortMode::TimeAsc, SortMode::TimeDesc),
            (SortMode::SizeAsc, SortMode::SizeDesc),
            (SortMode::TimesPlayedAsc, SortMode::TimesPlayedDesc),
            (SortMode::LastPlayedAsc, SortMode::LastPlayedDesc),
            (SortMode::ModifiedAsc, SortMode::ModifiedDesc),
            (SortMode::StarAsc, SortMode::StarDesc),
        ] {
            assert_eq!(labels_for(asc), small_first, "asc {:?}", asc);
            assert_eq!(labels_for(desc), big_first, "desc {:?}", desc);
        }
        // birthtime=min: big(100) < file(500) < small(900).
        assert_eq!(labels_for(SortMode::CreatedAsc), big_first);
        assert_eq!(labels_for(SortMode::CreatedDesc), small_first);
        // fps=0 and tags=0 for synthetics (file has 30fps / 2 tags);
        // equal folder keys keep input order (big before small).
        assert_eq!(
            labels_for(SortMode::FpsAsc),
            ["folder:big:5", "folder:small:1", "file:m1"]
        );
        assert_eq!(
            labels_for(SortMode::FpsDesc),
            ["file:m1", "folder:big:5", "folder:small:1"]
        );
        assert_eq!(
            labels_for(SortMode::TagsAsc),
            ["folder:big:5", "folder:small:1", "file:m1"]
        );
        assert_eq!(
            labels_for(SortMode::TagsDesc),
            ["file:m1", "folder:big:5", "folder:small:1"]
        );
        // alphabet = folder name (the synthetic's fileName).
        assert_eq!(
            labels_for(SortMode::AlphabetAsc),
            ["folder:big:5", "file:m1", "folder:small:1"]
        );
        assert_eq!(
            labels_for(SortMode::AlphabetDesc),
            ["folder:small:1", "file:m1", "folder:big:5"]
        );
        // hash = colon-joined preview hashes ("a1" < "m1" < "z1").
        assert_eq!(labels_for(SortMode::Hash), small_first);
        // aspect: synthetic width/height = 0/144 = 0 < file 2.0.
        assert_eq!(
            labels_for(SortMode::AspectAsc),
            ["folder:big:5", "folder:small:1", "file:m1"]
        );
        assert_eq!(
            labels_for(SortMode::AspectDesc),
            ["file:m1", "folder:big:5", "folder:small:1"]
        );
        // playlist/year: synthetic has neither -> missing LAST in
        // both directions.
        for mode in [
            SortMode::PlaylistAsc,
            SortMode::PlaylistDesc,
            SortMode::YearAsc,
            SortMode::YearDesc,
        ] {
            assert_eq!(
                labels_for(mode),
                ["file:m1", "folder:big:5", "folder:small:1"],
                "missing-last {:?}",
                mode
            );
        }

        // AlphabetAsc2 natural order also uses the folder name.
        let mut two = item("two");
        two.file_name = "file2.mp4".to_string();
        let rows = vec![
            GridRow::Folder(folder_row("file10", 1)),
            GridRow::File(two),
            GridRow::Folder(folder_row("file1", 1)),
        ];
        let mut rows = rows;
        sort_rows(&mut rows, SortMode::AlphabetAsc2, 0);
        assert_eq!(
            row_labels(&rows),
            ["folder:file1:1", "file:two", "folder:file10:1"]
        );
    }

    #[test]
    fn sort_rows_folder_size_matches_angular_folder_size_case() {
        // Angular `sorting.pipe.ts` folderSize case (lines 116-120):
        // folders compare by parseInt(fileSizeDisplay) — the
        // synthetic's display string holds the file count — while
        // non-folders compare as -Infinity, regardless of a real
        // file's own fileSizeDisplay. Files therefore group first
        // (asc) / last (desc) in input order.
        let mut f1 = item("f1");
        f1.file_size_display = "9999".to_string();
        let mut f2 = item("f2");
        f2.file_size_display = "1".to_string();
        let base = vec![
            GridRow::Folder(folder_row("a", 3)),
            GridRow::File(f1.clone()),
            GridRow::Folder(folder_row("b", 1)),
            GridRow::File(f2.clone()),
            GridRow::Folder(folder_row("c", 2)),
        ];
        let mut asc = base.clone();
        sort_rows(&mut asc, SortMode::FolderSizeAsc, 0);
        assert_eq!(
            row_labels(&asc),
            [
                "file:f1",
                "file:f2",
                "folder:b:1",
                "folder:c:2",
                "folder:a:3"
            ]
        );
        let mut desc = base;
        sort_rows(&mut desc, SortMode::FolderSizeDesc, 0);
        assert_eq!(
            row_labels(&desc),
            [
                "folder:a:3",
                "folder:c:2",
                "folder:b:1",
                "file:f1",
                "file:f2"
            ]
        );

        // Files-only sort under folderSize modes is a stable no-op
        // (every file key is -Infinity).
        let mut files = vec![f1, f2];
        sort_items(&mut files, SortMode::FolderSizeAsc, 0);
        assert_eq!(hashes(&files), ["f1", "f2"]);
        sort_items(&mut files, SortMode::FolderSizeDesc, 0);
        assert_eq!(hashes(&files), ["f1", "f2"]);
    }
}
