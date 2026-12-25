//! Desktop adapter for the core query module (`vha_core::query`,
//! moved here in Task 14): the [`QueryItem`] impl for the grid
//! item, the `GridRow<GridItem>` / `FolderItem` / enum aliases the
//! shell already names, and thin delegations keeping the existing
//! call-site signatures. All semantics (sort keys, token sets,
//! magic/startsWith, duplicates, ranges, fuzzy, folder grouping,
//! regex compilation) live in core and are tested there.

use crate::home::GridItem;
use vha_core::query::QueryItem as CoreQueryItem;

/// The core row enum specialised on the shell's grid item.
pub(crate) type GridRow = vha_core::query::GridRow<GridItem>;

pub(crate) use vha_core::query::{
    format_folder_count, DupMode, FolderItem, RangeState, SortMode, TokenMode,
};

impl CoreQueryItem for GridItem {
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

/// Regex compilation, delegated to core (the production path: the
/// home pipeline compiles once per render cycle through this).
pub(crate) fn compile_regex_pattern(pattern: &str) -> Option<regex::Regex> {
    vha_core::query::compile_regex_pattern(pattern)
}

/// Whether a regex pattern is invalid (pass-all + error note).
pub(crate) fn regex_pattern_is_invalid(pattern: &str) -> bool {
    vha_core::query::regex_pattern_is_invalid(pattern)
}

pub(crate) fn sort_items(items: &mut Vec<GridItem>, mode: SortMode, shuffle_seed: u64) {
    vha_core::query::sort_items(items.as_mut_slice(), mode, shuffle_seed)
}

pub(crate) fn folder_view(items: Vec<GridItem>, nav_path: &str, randomize: bool) -> Vec<GridRow> {
    vha_core::query::folder_view(items, nav_path, randomize)
}

pub(crate) fn sort_rows(rows: &mut Vec<GridRow>, mode: SortMode, shuffle_seed: u64) {
    vha_core::query::sort_rows(rows, mode, shuffle_seed)
}

pub(crate) fn apply_duplicate_filter(items: Vec<GridItem>, mode: DupMode) -> Vec<GridItem> {
    vha_core::query::apply_duplicate_filter(items, mode)
}

pub(crate) fn duplicate_groups(items: &[GridItem], mode: DupMode) -> Vec<Vec<usize>> {
    vha_core::query::duplicate_groups(items, mode)
}

pub(crate) fn fuzzy_rank(items: Vec<GridItem>, query: &str) -> Option<Vec<GridItem>> {
    vha_core::query::fuzzy_rank(items, query)
}

pub(crate) use vha_core::query::{
    folder_token_matches, in_strict_range, magic_matches, starts_with_matches,
    token_set_substring_matches, transcript_matches,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(hash: &str) -> GridItem {
        GridItem {
            index: 0,
            hash: hash.to_string(),
            file_name: format!("{hash}.mp4"),
            clean_name: hash.to_string(),
            partial_path: String::new(),
            input_source: 0,
            duration: 0.0,
            screens: 0,
            default_screen: None,
            width: 0,
            height: 0,
            stars: 0.5,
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

    #[test]
    fn grid_item_implements_query_item_with_same_values() {
        let mut entry = sample("h1");
        entry.file_name = "Song.mp4".to_string();
        entry.clean_name = "Song".to_string();
        entry.partial_path = "/music".to_string();
        entry.duration = 12.5;
        entry.file_size = 999;
        entry.times_played = 3;
        entry.last_played = 77;
        entry.stars = 4.5;
        entry.tags = vec!["a".to_string(), "b".to_string()];
        entry.birthtime = 100.0;
        entry.mtime = 200.0;
        entry.fps = 29.97;
        entry.width = 1920;
        entry.height = 1080;
        entry.playlist = Some(5.0);
        entry.year = Some(2020);
        assert_eq!(entry.hash(), "h1");
        assert_eq!(entry.file_name(), "Song.mp4");
        assert_eq!(entry.clean_name(), "Song");
        assert_eq!(entry.partial_path(), "/music");
        assert_eq!(entry.duration(), 12.5);
        assert_eq!(entry.file_size(), 999);
        assert_eq!(entry.times_played(), 3);
        assert_eq!(entry.last_played(), 77);
        assert_eq!(entry.stars(), 4.5);
        assert_eq!(entry.tags_len(), 2);
        assert_eq!(entry.birthtime(), 100.0);
        assert_eq!(entry.mtime(), 200.0);
        assert_eq!(entry.fps(), 29.97);
        assert_eq!(entry.width(), 1920);
        assert_eq!(entry.height(), 1080);
        assert_eq!(entry.playlist(), Some(5.0));
        assert_eq!(entry.year(), Some(2020));
    }

    #[test]
    fn sort_items_delegates_to_core_order() {
        let mut items = vec![sample("b"), sample("a")];
        sort_items(&mut items, SortMode::Hash, 0);
        let hashes: Vec<&str> = items.iter().map(|entry| entry.hash.as_str()).collect();
        assert_eq!(hashes, ["a", "b"]);
    }

    #[test]
    fn folder_view_delegates_to_core_grouping() {
        let mut sub = sample("s1");
        sub.partial_path = "/sub".to_string();
        let rows = folder_view(vec![sample("r1"), sub], "", false);
        assert_eq!(rows.len(), 2);
        assert!(matches!(rows[0], GridRow::File(_)));
        assert!(matches!(&rows[1], GridRow::Folder(folder) if folder.name == "sub"));
    }

    #[test]
    fn regex_helpers_delegate_to_core_compilation() {
        assert!(compile_regex_pattern("").is_none());
        assert!(!regex_pattern_is_invalid(""));
        assert!(compile_regex_pattern("song").is_some());
        assert!(!regex_pattern_is_invalid("song"));
        assert!(compile_regex_pattern("([unclosed").is_none());
        assert!(regex_pattern_is_invalid("([unclosed"));
    }
}
