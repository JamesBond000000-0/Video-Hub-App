//! Tags view-model and hub-mutation helpers (Phase 3 Slice 3, Task 1):
//! pure chip derivation from manual/auto sources, the exact-token
//! filter predicate, color resolution, typeahead suggestion, and
//! JSON mutations over the hub object (`images[].tags`, `tagColors`).
//! Consumed by the details-pane editor (Task 3) and the filter/batch
//! UI (Task 4); no UI lives here.

use serde_json::Value;

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TagSource {
    Manual,
    AutoFile,
    AutoFolder,
    /// AI-generated tag from the per-hash sidecar (score carried on the chip).
    Ai,
}

/// Background of an AI tag chip: a violet no manual palette color uses,
/// so AI tags never look like a user-chosen manual color.
pub(crate) const AI_TAG_COLOR: &str = "#8b5cf6";

/// One App-owned tag mutation (Phase 3 Slice 3, Task 2): the Home
/// editor/batch gestures emit these; App applies the matching
/// Task 1 helper (`add_manual_tag` / `remove_manual_tag` /
/// `set_tag_color`) and saves once per gesture.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TagMutation {
    AddTag { indices: Vec<usize>, tag: String },
    RemoveTag { indices: Vec<usize>, tag: String },
    SetColor { tag: String, color: Option<String> },
}

/// Which tag-filter toggle a chip click auto-enables (Task 2):
/// persisted to `buttonSettings.<key>.toggled = true` by the App
/// callback (`on_tag_filter_autoset`).
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TagSort {
    Union,
    Intersection,
    Exclusion,
}

#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TagChip {
    pub name: String,
    pub source: TagSource,
    pub color: String,
    pub removable: bool,
    /// Confidence score of an AI chip; `None` for every other source.
    pub score: Option<f64>,
}

/// Display chips for one item, mirroring `tag-display.pipe.ts`:
/// manual tags sorted ascending (exact-case), then auto-file tokens
/// in occurrence order, then folder tokens, then AI tags (name/score
/// pairs from the sidecar index) when their source is shown. Dedupe is
/// case-sensitive across sources with first occurrence winning;
/// `removable` is true only for manual chips. Manual color is
/// `tag_colors[name]` when it is a non-empty string (empty falls back
/// to the default, matching Angular's `getTagColor(tag) || Colors.manualTags`),
/// else the default `#f5f5f5`; auto-file `#a8bffb`, auto-folder
/// `#fec02f` (Angular `Colors`), AI [`AI_TAG_COLOR`].
#[allow(dead_code)]
pub(crate) fn display_tags(
    manual: &[String],
    clean_name: &str,
    partial_path: &str,
    show_manual: bool,
    show_file: bool,
    show_folder: bool,
    tag_colors: &Value,
    ai_tags: &[(String, f64)],
    show_ai: bool,
) -> Vec<TagChip> {
    let mut out: Vec<TagChip> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    if show_manual {
        let mut sorted: Vec<String> = manual.to_vec();
        sorted.sort();
        for name in sorted {
            if seen.contains(&name) {
                continue;
            }
            seen.push(name.clone());
            let color = tag_colors
                .get(&name)
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| "#f5f5f5".to_string());
            out.push(TagChip {
                name,
                source: TagSource::Manual,
                color,
                removable: true,
                score: None,
            });
        }
    }
    if show_file {
        for token in auto_file_tokens(clean_name) {
            if seen.contains(&token) {
                continue;
            }
            seen.push(token.clone());
            out.push(TagChip {
                name: token,
                source: TagSource::AutoFile,
                color: "#a8bffb".to_string(),
                removable: false,
                score: None,
            });
        }
    }
    if show_folder {
        for token in auto_folder_tokens(partial_path) {
            if seen.contains(&token) {
                continue;
            }
            seen.push(token.clone());
            out.push(TagChip {
                name: token,
                source: TagSource::AutoFolder,
                color: "#fec02f".to_string(),
                removable: false,
                score: None,
            });
        }
    }
    if show_ai {
        for (name, score) in ai_tags {
            if seen.contains(name) {
                continue;
            }
            seen.push(name.clone());
            out.push(TagChip {
                name: name.clone(),
                source: TagSource::Ai,
                color: AI_TAG_COLOR.to_string(),
                removable: false,
                score: Some(*score),
            });
        }
    }
    out
}

fn flush_file_token(out: &mut Vec<String>, current: &mut String) {
    if current.is_empty() {
        return;
    }
    let token = std::mem::take(current).to_lowercase();
    if token.chars().count() >= 3 {
        out.push(token);
    }
}

/// Auto-file tokens from `cleanName`: runs of
/// `is_alphabetic() || is_ascii_digit()` chars (the hand-rolled
/// equivalent of Angular's `/[\p{L}\d]+/u`), lowercased, keeping
/// tokens of at least 3 chars. Occurrence order, duplicates kept
/// (dedupe is [`display_tags`]'s job).
#[allow(dead_code)]
pub(crate) fn auto_file_tokens(clean_name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    for character in clean_name.chars() {
        if character.is_alphabetic() || character.is_ascii_digit() {
            current.push(character);
        } else {
            flush_file_token(&mut out, &mut current);
        }
    }
    flush_file_token(&mut out, &mut current);
    out
}

/// Auto-folder tokens from `partialPath`, mirroring
/// `tag-display.pipe.ts:59` exactly: lowercase the whole path,
/// strip the **first** `.`, split on `/`, keep segments of at
/// least 3 chars.
#[allow(dead_code)]
pub(crate) fn auto_folder_tokens(partial_path: &str) -> Vec<String> {
    let stripped = partial_path.to_lowercase().replacen('.', "", 1);
    stripped
        .split('/')
        .filter(|segment| segment.chars().count() >= 3)
        .map(str::to_string)
        .collect()
}

/// Chip text color for a background hex: port of Angular
/// `getContrastColor` (`view-tags.component.ts:133-156`) — strip the
/// first `#`, require exactly 6 hex digits (invalid input reads as
/// black background), luminance `(0.299r + 0.587g + 0.114b) / 255`;
/// light backgrounds get black text, dark ones white. Angular
/// returns the strings `"black"`/`"white"`; this port returns the
/// hex forms `"#000000"`/`"#ffffff"` per the brief.
#[allow(dead_code)]
pub(crate) fn tag_text_color(bg_hex: &str) -> &'static str {
    let hex = bg_hex.replacen('#', "", 1);
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return "#000000";
    }
    let channel = |start: usize| -> f64 {
        u32::from_str_radix(&hex[start..start + 2], 16).unwrap_or(0) as f64
    };
    let luminance =
        (0.299 * channel(0) + 0.587 * channel(2) + 0.114 * channel(4)) / 255.0;
    if luminance > 0.5 {
        "#000000"
    } else {
        "#ffffff"
    }
}

/// Exact-token filter predicate over the displayed chip names:
/// union empty or any match, intersection all present, exclusion
/// none present (all three AND-ed; exact-case identity).
#[allow(dead_code)]
pub(crate) fn item_matches_tag_filters(
    display: &[TagChip],
    union: &[String],
    intersection: &[String],
    exclusion: &[String],
) -> bool {
    let has = |name: &str| display.iter().any(|chip| chip.name == name);
    (union.is_empty() || union.iter().any(|tag| has(tag)))
        && intersection.iter().all(|tag| has(tag))
        && exclusion.iter().all(|tag| !has(tag))
}

/// Typeahead suggestion over all manual tags in the hub (duplicates
/// encode frequency): case-sensitive `starts_with(prefix)`
/// candidates, most frequent wins, first-seen breaks ties. Counting
/// uses an ordered Vec — no HashMap iteration nondeterminism. An
/// empty prefix never suggests (Angular `getTypeahead` guard).
#[allow(dead_code)]
pub(crate) fn manual_tag_suggestion(all_manual: &[String], prefix: &str) -> Option<String> {
    if prefix.is_empty() {
        return None;
    }
    let mut counts: Vec<(String, usize)> = Vec::new();
    for tag in all_manual {
        if !tag.starts_with(prefix) {
            continue;
        }
        if let Some(entry) = counts.iter_mut().find(|(name, _)| name == tag) {
            entry.1 += 1;
        } else {
            counts.push((tag.clone(), 1));
        }
    }
    let mut best: Option<&(String, usize)> = None;
    for entry in &counts {
        if best.is_none_or(|current| entry.1 > current.1) {
            best = Some(entry);
        }
    }
    best.map(|(name, _)| name.clone())
}

/// Normalized string form of a raw `tags` array, mirroring
/// `home::map_images`: string entries as-is, `{name}`/`{tag}`
/// objects (name first) reduced to their string value, all other
/// entries dropped.
fn normalized_tag_strings(entries: &[Value]) -> Vec<String> {
    entries
        .iter()
        .filter_map(|entry| {
            entry.as_str().map(str::to_string).or_else(|| {
                entry
                    .get("name")
                    .or_else(|| entry.get("tag"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
        })
        .collect()
}

fn image_object_mut<'a>(
    hub: &'a mut Value,
    image_index: usize,
) -> Option<&'a mut serde_json::Map<String, Value>> {
    hub.as_object_mut()?
        .get_mut("images")?
        .as_array_mut()?
        .get_mut(image_index)?
        .as_object_mut()
}

/// Append a manual tag to `hub.images[image_index]`. The tag is
/// trimmed first; empty-after-trim and exact-case duplicates of the
/// normalized existing entries return false. Existing entries are
/// normalized to strings in place before the duplicate check (so a
/// duplicate rejection still rewrites object-form entries); a
/// missing/null/non-array `tags` value starts a fresh array.
#[allow(dead_code)]
pub(crate) fn add_manual_tag(hub: &mut Value, image_index: usize, tag: &str) -> bool {
    let trimmed = tag.trim();
    if trimmed.is_empty() {
        return false;
    }
    let Some(image) = image_object_mut(hub, image_index) else {
        return false;
    };
    if matches!(image.get("tags"), Some(Value::Array(_))) {
        let Some(entries) = image.get_mut("tags").and_then(Value::as_array_mut) else {
            return false;
        };
        let normalized: Vec<Value> = normalized_tag_strings(entries)
            .into_iter()
            .map(Value::String)
            .collect();
        *entries = normalized;
        if entries
            .iter()
            .any(|entry| entry.as_str() == Some(trimmed))
        {
            return false;
        }
        entries.push(Value::String(trimmed.to_string()));
        true
    } else {
        image.insert(
            "tags".to_string(),
            Value::Array(vec![Value::String(trimmed.to_string())]),
        );
        true
    }
}

/// Remove every exact-case match of `tag` from
/// `hub.images[image_index]`. Entries are normalized to strings in
/// place first (so object-form tags are removable, and normalization
/// lands even on a miss); returns true only when something was
/// removed. Emptying leaves `tags: []`; a missing/non-array `tags`
/// value is a no-op false.
#[allow(dead_code)]
pub(crate) fn remove_manual_tag(hub: &mut Value, image_index: usize, tag: &str) -> bool {
    let Some(image) = image_object_mut(hub, image_index) else {
        return false;
    };
    if !matches!(image.get("tags"), Some(Value::Array(_))) {
        return false;
    }
    let Some(entries) = image.get_mut("tags").and_then(Value::as_array_mut) else {
        return false;
    };
    let normalized = normalized_tag_strings(entries);
    let kept: Vec<Value> = normalized
        .iter()
        .filter(|name| *name != tag)
        .map(|name| Value::String(name.clone()))
        .collect();
    let removed = kept.len() != normalized.len();
    *entries = kept;
    removed
}

/// Set or reset a manual-tag color in hub `tagColors`. `Some(hex)`
/// sets the value (creating the `tagColors` object when absent or
/// non-object); `None` deletes the key, leaving `tagColors: {}`
/// when emptied. Returns false on no-ops: the same value already
/// stored, or a reset of an absent key/object.
#[allow(dead_code)]
pub(crate) fn set_tag_color(hub: &mut Value, tag: &str, color: Option<&str>) -> bool {
    let Some(colors) = hub.as_object_mut() else {
        return false;
    };
    match color {
        Some(hex) => {
            if !matches!(colors.get("tagColors"), Some(Value::Object(_))) {
                colors.insert(
                    "tagColors".to_string(),
                    Value::Object(serde_json::Map::new()),
                );
            }
            let Some(map) = colors
                .get_mut("tagColors")
                .and_then(Value::as_object_mut)
            else {
                return false;
            };
            if map.get(tag).and_then(Value::as_str) == Some(hex) {
                return false;
            }
            map.insert(tag.to_string(), Value::String(hex.to_string()));
            true
        }
        None => {
            let Some(map) = colors
                .get_mut("tagColors")
                .and_then(Value::as_object_mut)
            else {
                return false;
            };
            map.remove(tag).is_some()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn chip(name: &str, source: TagSource, color: &str, removable: bool) -> TagChip {
        TagChip {
            name: name.to_string(),
            source,
            color: color.to_string(),
            removable,
            score: None,
        }
    }

    fn named(name: &str) -> TagChip {
        chip(name, TagSource::Manual, "#f5f5f5", true)
    }

    fn hub_with(tags: Value) -> Value {
        json!({
            "images": [
                { "hash": "h1", "tags": tags },
                { "hash": "h2" }
            ]
        })
    }

    fn tags_of(hub: &Value, index: usize) -> Vec<String> {
        hub["images"][index]["tags"]
            .as_array()
            .expect("tags array")
            .iter()
            .map(|entry| entry.as_str().expect("tag string").to_string())
            .collect()
    }

    // ---- auto_file_tokens ----

    #[test]
    fn auto_file_tokens_splits_lowercases_and_keeps_digits() {
        assert_eq!(
            auto_file_tokens("My-Video.File_Name 2024.mkv"),
            vec!["video", "file", "name", "2024", "mkv"]
        );
        assert_eq!(auto_file_tokens("abc123def"), vec!["abc123def"]);
        assert_eq!(auto_file_tokens(""), Vec::<String>::new());
        assert_eq!(auto_file_tokens("-- .. --"), Vec::<String>::new());
    }

    #[test]
    fn auto_file_tokens_min_length_three_chars() {
        assert_eq!(auto_file_tokens("a ab abc abcd"), vec!["abc", "abcd"]);
    }

    #[test]
    fn auto_file_tokens_japanese_min_length() {
        assert_eq!(
            auto_file_tokens("あい うえお こんにちは世界 ABC"),
            vec!["うえお", "こんにちは世界", "abc"]
        );
    }

    #[test]
    fn auto_file_tokens_keep_occurrence_duplicates() {
        // Dedupe happens at display level, not in the tokenizer.
        assert_eq!(
            auto_file_tokens("rock ROCK Rock"),
            vec!["rock", "rock", "rock"]
        );
    }

    // ---- auto_folder_tokens ----

    #[test]
    fn auto_folder_tokens_lowercases_and_strips_first_dot() {
        // Angular parity (tag-display.pipe.ts:59): the whole path is
        // lowercased before the first-`.` strip and `/` split.
        assert_eq!(auto_folder_tokens("./Movies/Action"), vec!["movies", "action"]);
        assert_eq!(
            auto_folder_tokens("Movies.v2/Action Films"),
            vec!["moviesv2", "action films"]
        );
    }

    #[test]
    fn auto_folder_tokens_only_first_dot_removed() {
        assert_eq!(auto_folder_tokens("a.b.c/defg"), vec!["ab.c", "defg"]);
    }

    #[test]
    fn auto_folder_tokens_min_length_three_chars() {
        assert_eq!(
            auto_folder_tokens("ab/abc/a/日本/日本語"),
            vec!["abc", "日本語"]
        );
        assert_eq!(auto_folder_tokens(""), Vec::<String>::new());
    }

    // ---- display_tags ----

    #[test]
    fn display_tags_order_sort_colors_and_removable() {
        let manual = vec!["zebra".to_string(), "Apple".to_string(), "apple".to_string()];
        let colors = json!({ "zebra": "#FFADAD", "Apple": 42 });
        let chips = display_tags(
            &manual,
            "Rock Music ROCK live",
            "Movies/Concerts",
            true,
            true,
            true,
            &colors,
            &[],
            false,
        );
        assert_eq!(
            chips,
            vec![
                chip("Apple", TagSource::Manual, "#f5f5f5", true),
                chip("apple", TagSource::Manual, "#f5f5f5", true),
                chip("zebra", TagSource::Manual, "#FFADAD", true),
                chip("rock", TagSource::AutoFile, "#a8bffb", false),
                chip("music", TagSource::AutoFile, "#a8bffb", false),
                chip("live", TagSource::AutoFile, "#a8bffb", false),
                chip("movies", TagSource::AutoFolder, "#fec02f", false),
                chip("concerts", TagSource::AutoFolder, "#fec02f", false),
            ]
        );
    }

    #[test]
    fn display_tags_toggles_off_sources() {
        let manual = vec!["rock".to_string()];
        // manual off: auto token "rock" is no longer shadowed.
        let chips = display_tags(&manual, "rock music", "Movies", false, true, true, &Value::Null, &[], false);
        assert_eq!(
            chips,
            vec![
                chip("rock", TagSource::AutoFile, "#a8bffb", false),
                chip("music", TagSource::AutoFile, "#a8bffb", false),
                chip("movies", TagSource::AutoFolder, "#fec02f", false),
            ]
        );
        // file off
        let chips = display_tags(&manual, "rock music", "Movies", true, false, true, &Value::Null, &[], false);
        assert_eq!(
            chips,
            vec![
                chip("rock", TagSource::Manual, "#f5f5f5", true),
                chip("movies", TagSource::AutoFolder, "#fec02f", false),
            ]
        );
        // folder off + all off
        let chips = display_tags(&manual, "rock music", "Movies", true, true, false, &Value::Null, &[], false);
        assert_eq!(
            chips,
            vec![
                chip("rock", TagSource::Manual, "#f5f5f5", true),
                chip("music", TagSource::AutoFile, "#a8bffb", false),
            ]
        );
        let chips = display_tags(&manual, "rock music", "Movies", false, false, false, &Value::Null, &[], false);
        assert!(chips.is_empty());
    }

    #[test]
    fn display_tags_dedupe_case_sensitive_first_wins() {
        let manual = vec!["Rock".to_string(), "Movies".to_string()];
        let chips = display_tags(
            &manual,
            "rock movies",
            "Movies/ROCK",
            true,
            true,
            true,
            &Value::Null,
            &[],
            false,
        );
        // Manual sorted: Movies, Rock. File tokens are lowercase (case
        // differs from manual, so both survive). Folder tokens are
        // lowercased too ("Movies/ROCK" -> "movies", "rock"), so they
        // collide with the earlier auto-file chips and are dropped
        // (first wins) — no AutoFolder chips remain.
        assert_eq!(
            chips,
            vec![
                chip("Movies", TagSource::Manual, "#f5f5f5", true),
                chip("Rock", TagSource::Manual, "#f5f5f5", true),
                chip("rock", TagSource::AutoFile, "#a8bffb", false),
                chip("movies", TagSource::AutoFile, "#a8bffb", false),
            ]
        );
        // Exact-case duplicate: manual wins over auto-file.
        let chips = display_tags(
            &["rock".to_string()],
            "rock",
            "",
            true,
            true,
            false,
            &Value::Null,
            &[],
            false,
        );
        assert_eq!(chips, vec![chip("rock", TagSource::Manual, "#f5f5f5", true)]);
    }

    #[test]
    fn display_tags_manual_color_empty_string_falls_back_to_default() {
        // Angular `getTagColor(tag) || Colors.manualTags`: an empty
        // string color is falsy and reads as absent.
        let colors = json!({ "zebra": "", "apple": "#FFADAD" });
        let manual = vec!["zebra".to_string(), "apple".to_string()];
        let chips = display_tags(&manual, "", "", true, false, false, &colors, &[], false);
        assert_eq!(
            chips,
            vec![
                chip("apple", TagSource::Manual, "#FFADAD", true),
                chip("zebra", TagSource::Manual, "#f5f5f5", true),
            ]
        );
    }

    #[test]
    fn display_tags_ai_source_appends_distinct_scored_chips() {
        let ai = vec![
            ("cat".to_string(), 0.9),
            ("rock".to_string(), 0.4),
            ("dog".to_string(), 0.3),
        ];
        // Manual "rock" shadows the AI copy (first source wins); AI chips
        // come last and carry their score and the AI color.
        let chips = display_tags(
            &["rock".to_string()],
            "",
            "",
            true,
            false,
            false,
            &Value::Null,
            &ai,
            true,
        );
        assert_eq!(
            chips,
            vec![
                chip("rock", TagSource::Manual, "#f5f5f5", true),
                TagChip {
                    name: "cat".to_string(),
                    source: TagSource::Ai,
                    color: AI_TAG_COLOR.to_string(),
                    removable: false,
                    score: Some(0.9),
                },
                TagChip {
                    name: "dog".to_string(),
                    source: TagSource::Ai,
                    color: AI_TAG_COLOR.to_string(),
                    removable: false,
                    score: Some(0.3),
                },
            ]
        );
        // Source off: no AI chips at all.
        let chips = display_tags(
            &[],
            "",
            "",
            true,
            true,
            true,
            &Value::Null,
            &ai,
            false,
        );
        assert!(chips.is_empty());
        // The AI color is distinct from every manual/auto source color.
        assert_ne!(AI_TAG_COLOR, "#f5f5f5");
        assert_ne!(AI_TAG_COLOR, "#a8bffb");
        assert_ne!(AI_TAG_COLOR, "#fec02f");
    }

    // ---- tag_text_color ----


    #[test]
    fn tag_text_color_luminance_rule() {
        assert_eq!(tag_text_color("#FFFFFF"), "#000000");
        assert_eq!(tag_text_color("#FFADAD"), "#000000");
        assert_eq!(tag_text_color("#000000"), "#ffffff");
        assert_eq!(tag_text_color("#0000FF"), "#ffffff");
        // No leading '#' is still accepted by the Angular rule.
        assert_eq!(tag_text_color("FFADAD"), "#000000");
    }

    #[test]
    fn tag_text_color_boundary_and_invalid() {
        // luminance > 0.5 -> black text, otherwise white.
        assert_eq!(tag_text_color("#808080"), "#000000");
        assert_eq!(tag_text_color("#7F7F7F"), "#ffffff");
        // Invalid inputs fall back to black (Angular behavior).
        assert_eq!(tag_text_color(""), "#000000");
        assert_eq!(tag_text_color("#fff"), "#000000");
        assert_eq!(tag_text_color("GGGGGG"), "#000000");
        assert_eq!(tag_text_color("#12345"), "#000000");
    }

    // ---- item_matches_tag_filters ----

    #[test]
    fn tag_filters_empty_sets_match_everything() {
        assert!(item_matches_tag_filters(&[], &[], &[], &[]));
        assert!(item_matches_tag_filters(&[named("rock")], &[], &[], &[]));
    }

    #[test]
    fn tag_filters_union_any_match() {
        let display = vec![named("rock"), named("roll")];
        assert!(item_matches_tag_filters(&display, &["jazz".into(), "rock".into()], &[], &[]));
        assert!(!item_matches_tag_filters(&display, &["jazz".into(), "pop".into()], &[], &[]));
    }

    #[test]
    fn tag_filters_intersection_all_present() {
        let display = vec![named("rock"), named("roll")];
        assert!(item_matches_tag_filters(&display, &[], &["rock".into(), "roll".into()], &[]));
        assert!(!item_matches_tag_filters(&display, &[], &["rock".into(), "jazz".into()], &[]));
    }

    #[test]
    fn tag_filters_exclusion_none_present() {
        let display = vec![named("rock")];
        assert!(!item_matches_tag_filters(&display, &[], &[], &["rock".into()]));
        assert!(item_matches_tag_filters(&display, &[], &[], &["jazz".into()]));
    }

    #[test]
    fn tag_filters_combined_and_exact_case() {
        let display = vec![named("Rock"), named("roll")];
        // union pass + intersection pass + exclusion pass -> true
        assert!(item_matches_tag_filters(
            &display,
            &["Rock".into()],
            &["roll".into()],
            &["jazz".into()]
        ));
        // overlapping intersection/exclusion on the same tag -> false
        assert!(!item_matches_tag_filters(
            &display,
            &[],
            &["Rock".into()],
            &["Rock".into()]
        ));
        // exact-case membership: "rock" does not match chip "Rock"
        assert!(!item_matches_tag_filters(&display, &["rock".into()], &[], &[]));
        assert!(item_matches_tag_filters(&display, &[], &[], &["rock".into()]));
    }

    // ---- manual_tag_suggestion ----

    #[test]
    fn suggestion_most_frequent_wins() {
        let all: Vec<String> = ["rock", "roll", "rock", "robin", "roll", "roll"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(manual_tag_suggestion(&all, "ro"), Some("roll".to_string()));
        assert_eq!(manual_tag_suggestion(&all, "rob"), Some("robin".to_string()));
    }

    #[test]
    fn suggestion_first_seen_tiebreak() {
        let all: Vec<String> = ["rock", "roll", "rock", "roll"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(manual_tag_suggestion(&all, "ro"), Some("rock".to_string()));
        // prefix equal to a full tag still counts as a candidate.
        let all2: Vec<String> = ["rock".to_string(), "rocky".to_string()].to_vec();
        assert_eq!(manual_tag_suggestion(&all2, "rock"), Some("rock".to_string()));
    }

    #[test]
    fn suggestion_case_sensitive_and_none_cases() {
        let all: Vec<String> = ["Rock".to_string(), "rock".to_string()].to_vec();
        assert_eq!(manual_tag_suggestion(&all, "ro"), Some("rock".to_string()));
        assert_eq!(manual_tag_suggestion(&all, "Ro"), Some("Rock".to_string()));
        assert_eq!(manual_tag_suggestion(&all, "zz"), None);
        assert_eq!(manual_tag_suggestion(&[], "ro"), None);
        // Empty prefix: no suggestion (Angular getTypeahead guard).
        assert_eq!(manual_tag_suggestion(&all, ""), None);
    }

    // ---- add_manual_tag ----

    #[test]
    fn add_manual_tag_appends_and_trims() {
        let mut hub = hub_with(json!(["music"]));
        assert!(add_manual_tag(&mut hub, 0, " live "));
        assert_eq!(tags_of(&hub, 0), vec!["music", "live"]);
    }

    #[test]
    fn add_manual_tag_creates_tags_when_absent() {
        let mut hub = hub_with(json!([]));
        assert!(add_manual_tag(&mut hub, 1, "rock"));
        assert_eq!(tags_of(&hub, 1), vec!["rock"]);
    }

    #[test]
    fn add_manual_tag_rejects_empty_and_duplicate_without_change() {
        let mut hub = hub_with(json!(["music"]));
        let before = hub.clone();
        assert!(!add_manual_tag(&mut hub, 0, "  "));
        assert_eq!(hub, before);
        assert!(!add_manual_tag(&mut hub, 0, ""));
        assert!(!add_manual_tag(&mut hub, 0, "music"));
        assert!(!add_manual_tag(&mut hub, 0, " music "));
        assert_eq!(hub, before);
        // Exact-case identity: different case is not a duplicate.
        assert!(add_manual_tag(&mut hub, 0, "Music"));
        assert_eq!(tags_of(&hub, 0), vec!["music", "Music"]);
    }

    #[test]
    fn add_manual_tag_normalizes_object_forms_before_checking() {
        let mut hub = hub_with(json!([
            { "name": "rock" },
            { "tag": "roll" },
            "jazz",
            42,
            { "other": "x" }
        ]));
        assert!(add_manual_tag(&mut hub, 0, "pop"));
        assert_eq!(tags_of(&hub, 0), vec!["rock", "roll", "jazz", "pop"]);

        // Normalization lands in place even when the add then fails
        // as a duplicate (normalized before checking).
        let mut hub = hub_with(json!([{ "name": "rock" }]));
        assert!(!add_manual_tag(&mut hub, 0, "rock"));
        assert_eq!(tags_of(&hub, 0), vec!["rock"]);
    }

    #[test]
    fn add_manual_tag_bad_targets_and_non_array_tags() {
        let mut hub = hub_with(json!(["music"]));
        let before = hub.clone();
        assert!(!add_manual_tag(&mut hub, 9, "rock"));
        assert_eq!(hub, before);

        let mut hub = json!({ "images": [] });
        assert!(!add_manual_tag(&mut hub, 0, "rock"));
        let mut hub = json!([]);
        assert!(!add_manual_tag(&mut hub, 0, "rock"));
        let mut hub = json!({});
        assert!(!add_manual_tag(&mut hub, 0, "rock"));

        // Non-array tags value reads as no usable tags (home.rs
        // precedent): replaced by a fresh array holding the new tag.
        let mut hub = hub_with(json!("oops"));
        assert!(add_manual_tag(&mut hub, 0, "rock"));
        assert_eq!(tags_of(&hub, 0), vec!["rock"]);
        let mut hub = hub_with(Value::Null);
        assert!(add_manual_tag(&mut hub, 0, "rock"));
        assert_eq!(tags_of(&hub, 0), vec!["rock"]);
    }

    // ---- remove_manual_tag ----

    #[test]
    fn remove_manual_tag_removes_all_exact_matches() {
        let mut hub = hub_with(json!(["rock", "roll", "rock"]));
        assert!(remove_manual_tag(&mut hub, 0, "rock"));
        assert_eq!(tags_of(&hub, 0), vec!["roll"]);
        // Emptying leaves `tags: []` in place.
        assert!(remove_manual_tag(&mut hub, 0, "roll"));
        assert_eq!(hub["images"][0]["tags"], json!([]));
    }

    #[test]
    fn remove_manual_tag_miss_is_noop_and_exact_case() {
        let mut hub = hub_with(json!(["rock"]));
        let before = hub.clone();
        assert!(!remove_manual_tag(&mut hub, 0, "jazz"));
        assert!(!remove_manual_tag(&mut hub, 0, "Rock"));
        assert_eq!(hub, before);
        assert!(!remove_manual_tag(&mut hub, 9, "rock"));
        assert_eq!(hub, before);
    }

    #[test]
    fn remove_manual_tag_normalizes_object_forms_first() {
        let mut hub = hub_with(json!([{ "name": "rock" }, { "tag": "roll" }]));
        assert!(remove_manual_tag(&mut hub, 0, "roll"));
        assert_eq!(tags_of(&hub, 0), vec!["rock"]);

        // Tag stored only in object form is still removable.
        let mut hub = hub_with(json!([{ "name": "rock" }, "rock"]));
        assert!(remove_manual_tag(&mut hub, 0, "rock"));
        assert_eq!(hub["images"][0]["tags"], json!([]));

        // Normalization lands even when nothing is removed (false).
        let mut hub = hub_with(json!([{ "name": "rock" }]));
        assert!(!remove_manual_tag(&mut hub, 0, "jazz"));
        assert_eq!(tags_of(&hub, 0), vec!["rock"]);
    }

    #[test]
    fn remove_manual_tag_absent_or_non_array() {
        let mut hub = hub_with(json!([]));
        assert!(!remove_manual_tag(&mut hub, 1, "rock"));
        // No `tags` key is created by a remove.
        assert!(hub["images"][1].get("tags").is_none());

        let mut hub = hub_with(json!("oops"));
        let before = hub.clone();
        assert!(!remove_manual_tag(&mut hub, 0, "rock"));
        assert_eq!(hub, before);
    }

    // ---- set_tag_color ----

    #[test]
    fn set_tag_color_sets_and_replaces() {
        let mut hub = json!({});
        assert!(set_tag_color(&mut hub, "rock", Some("#FFADAD")));
        assert_eq!(hub["tagColors"], json!({ "rock": "#FFADAD" }));
        assert!(set_tag_color(&mut hub, "rock", Some("#CAFFBF")));
        assert_eq!(hub["tagColors"]["rock"], json!("#CAFFBF"));
        // Sibling keys preserved.
        assert!(set_tag_color(&mut hub, "roll", Some("#9BF6FF")));
        assert_eq!(
            hub["tagColors"],
            json!({ "rock": "#CAFFBF", "roll": "#9BF6FF" })
        );
    }

    #[test]
    fn set_tag_color_same_value_and_reset_noops() {
        let mut hub = json!({ "tagColors": { "rock": "#FFADAD" } });
        let before = hub.clone();
        assert!(!set_tag_color(&mut hub, "rock", Some("#FFADAD")));
        assert_eq!(hub, before);
        // Reset of an absent key is a no-op (and creates nothing).
        assert!(!set_tag_color(&mut hub, "jazz", None));
        assert_eq!(hub, before);
        let mut hub = json!({});
        assert!(!set_tag_color(&mut hub, "rock", None));
        assert_eq!(hub, json!({}));
    }

    #[test]
    fn set_tag_color_reset_removes_key_leaving_object() {
        let mut hub = json!({ "tagColors": { "rock": "#FFADAD", "roll": "#9BF6FF" } });
        assert!(set_tag_color(&mut hub, "rock", None));
        assert_eq!(hub["tagColors"], json!({ "roll": "#9BF6FF" }));
        assert!(set_tag_color(&mut hub, "roll", None));
        assert_eq!(hub["tagColors"], json!({}));
    }

    #[test]
    fn set_tag_color_non_object_tag_colors_and_bad_hub() {
        let mut hub = json!({ "tagColors": [] });
        assert!(set_tag_color(&mut hub, "rock", Some("#FFADAD")));
        assert_eq!(hub["tagColors"], json!({ "rock": "#FFADAD" }));

        let mut hub = json!({ "tagColors": "oops" });
        let before = hub.clone();
        assert!(!set_tag_color(&mut hub, "rock", None));
        assert_eq!(hub, before);

        let mut hub = json!([]);
        assert!(!set_tag_color(&mut hub, "rock", Some("#FFADAD")));
        assert!(!set_tag_color(&mut hub, "rock", None));
    }
}
