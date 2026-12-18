//! Playback path resolution: special-folder tokens and session path
//! mappings. Used only when a media path is about to be launched: a
//! path that exists is always returned unchanged.
//!
//! - Special folders are persistent (`settings.json` `specialFolders`):
//!   a leading `[name]` token in a path expands to the configured
//!   folder, e.g. `[movies]\a.mp4`. Names may nest (`a` and `a/b`); the
//!   longest matching name wins, so `[a/b]` never resolves through `a`.
//! - Path mappings are session-only: a path starting with `from` is
//!   rewritten to `to` + the remainder (ASCII case-insensitive, `/`
//!   and `\` equivalent). They live in a process-global store here and
//!   are deliberately never written to `settings.json`, so they vanish
//!   when the app exits.
//!
//! Resolution order: existing path as-is, then special-folder
//! expansion, then path mapping; if the result still does not exist
//! the original path is returned (the caller then reports not-found
//! exactly as before).

use std::path::Path;
use std::sync::Mutex;

use serde_json::{Value, json};

/// One `[name]` token -> folder, persisted in `settings.json` under
/// `specialFolders` as `{ "name": ..., "path": ... }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SpecialFolder {
    pub(crate) name: String,
    pub(crate) path: String,
}

/// One prefix rewrite: a path starting with `from` resolves to `to` +
/// the remainder. Session-only, never saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PathMapping {
    pub(crate) from: String,
    pub(crate) to: String,
}

/// Session-only path mappings. A process global (not a settings key) so
/// every launch path reads the same map and no save path can ever
/// persist it; the settings screen edits it through
/// [`session_path_mappings`] / [`set_session_path_mappings`].
static SESSION_PATH_MAPPINGS: Mutex<Vec<PathMapping>> = Mutex::new(Vec::new());

pub(crate) fn session_path_mappings() -> Vec<PathMapping> {
    SESSION_PATH_MAPPINGS
        .lock()
        .map(|mappings| mappings.clone())
        .unwrap_or_default()
}

pub(crate) fn set_session_path_mappings(mappings: Vec<PathMapping>) {
    if let Ok(mut session) = SESSION_PATH_MAPPINGS.lock() {
        *session = mappings;
    }
}

/// The configured special folders, in stored order. Accepts both the
/// array form (`[{name, path}]`) and a plain map (`{name: path}`) so a
/// hand-edited settings file still works; entries with an empty name or
/// path are skipped.
pub(crate) fn special_folders(settings: &Value) -> Vec<SpecialFolder> {
    let entry = |name: &str, path: &str| -> Option<SpecialFolder> {
        let name = name.trim();
        let path = path.trim();
        if name.is_empty() || path.is_empty() {
            return None;
        }
        Some(SpecialFolder {
            name: name.to_string(),
            path: path.to_string(),
        })
    };
    match settings.get("specialFolders") {
        Some(Value::Array(entries)) => entries
            .iter()
            .filter_map(|value| {
                entry(
                    value.get("name")?.as_str()?,
                    value.get("path")?.as_str()?,
                )
            })
            .collect(),
        Some(Value::Object(map)) => map
            .iter()
            .filter_map(|(name, path)| entry(name, path.as_str()?))
            .collect(),
        _ => Vec::new(),
    }
}

/// Replace `specialFolders` with the array form, preserving every other
/// settings key.
pub(crate) fn set_special_folders(settings: &mut Value, folders: &[SpecialFolder]) {
    if !settings.is_object() {
        *settings = json!({});
    }
    let entries: Vec<Value> = folders
        .iter()
        .map(|folder| json!({ "name": folder.name, "path": folder.path }))
        .collect();
    settings
        .as_object_mut()
        .expect("object ensured above")
        .insert("specialFolders".to_string(), Value::Array(entries));
}

/// Byte prefix of `content` matching `name` case-insensitively, when the
/// remainder is empty or starts a path segment. `None` on no match.
fn name_prefix<'a>(content: &'a str, name: &str) -> Option<&'a str> {
    if name.is_empty() {
        return None;
    }
    let head = content.get(..name.len())?;
    if !head.eq_ignore_ascii_case(name) {
        return None;
    }
    let rest = &content[name.len()..];
    if rest.is_empty() || rest.starts_with(['/', '\\']) {
        Some(rest)
    } else {
        None
    }
}

/// Expand one leading `[name]` token through `folders`. The longest
/// configured name matching the token content wins (`[a/b]` prefers a
/// folder named `a/b` over `a`); a token whose content continues past the
/// matched name (`[a/sub]` with folder `a`) keeps that remainder. `None`
/// when the path has no leading token or no name matches (callers keep
/// the original path).
pub(crate) fn expand_special_folder(path: &str, folders: &[SpecialFolder]) -> Option<String> {
    let rest = path.strip_prefix('[')?;
    let close = rest.find(']')?;
    let content = &rest[..close];
    let after = &rest[close + 1..];
    let mut best: Option<(&SpecialFolder, &str)> = None;
    for folder in folders {
        let Some(trailing) = name_prefix(content, &folder.name) else {
            continue;
        };
        let better = match best {
            Some((current, _)) => folder.name.chars().count() > current.name.chars().count(),
            None => true,
        };
        if better {
            best = Some((folder, trailing));
        }
    }
    let (folder, trailing) = best?;
    let mut resolved = folder
        .path
        .trim_end_matches(['/', '\\'])
        .to_string();
    let trailing = trailing.trim_start_matches(['/', '\\']);
    if !trailing.is_empty() {
        resolved.push(std::path::MAIN_SEPARATOR);
        resolved.push_str(trailing);
    }
    resolved.push_str(after);
    Some(resolved)
}

/// Comparison form of one character: both separators become `/`, ASCII
/// letters fold case. Non-ASCII characters compare exactly.
fn normalize_char(c: char) -> char {
    match c {
        '/' | '\\' => '/',
        other => other.to_ascii_lowercase(),
    }
}

/// The remainder of `path` after a case-insensitive, separator-normalized
/// match of `prefix`, requiring a path boundary (end, or a separator,
/// unless the prefix itself ends with one). `None` on no match.
fn strip_prefix_path<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    if prefix.is_empty() {
        return None;
    }
    let mut path_chars = path.chars();
    for prefix_char in prefix.chars() {
        let path_char = path_chars.next()?;
        if normalize_char(path_char) != normalize_char(prefix_char) {
            return None;
        }
    }
    let consumed = prefix.chars().count();
    let index = path
        .char_indices()
        .nth(consumed)
        .map(|(index, _)| index)
        .unwrap_or(path.len());
    let rest = &path[index..];
    let boundary_ok = prefix.ends_with(['/', '\\'])
        || rest.is_empty()
        || rest.starts_with(['/', '\\']);
    if boundary_ok { Some(rest) } else { None }
}

/// Apply the first mapping whose `from` prefixes `path` (see
/// [`strip_prefix_path`]); `None` when nothing matches.
pub(crate) fn apply_path_mapping(path: &str, mappings: &[PathMapping]) -> Option<String> {
    for mapping in mappings {
        let Some(rest) = strip_prefix_path(path, &mapping.from) else {
            continue;
        };
        let base = mapping
            .to
            .trim_end_matches(['/', '\\']);
        let rest = rest.trim_start_matches(['/', '\\']);
        return Some(if rest.is_empty() {
            base.to_string()
        } else if base.is_empty() {
            rest.to_string()
        } else {
            format!("{base}{}{rest}", std::path::MAIN_SEPARATOR)
        });
    }
    None
}

/// The whole resolution rule with the existence check injected (tests):
/// an existing `path` is returned unchanged; otherwise expand special
/// folders, apply path mappings, and keep the result only when it
/// exists. The original path comes back in every other case.
pub(crate) fn resolve_with_exists(
    path: &str,
    special_folders: &[SpecialFolder],
    mappings: &[PathMapping],
    exists: impl Fn(&str) -> bool,
) -> String {
    if exists(path) {
        return path.to_string();
    }
    let expanded =
        expand_special_folder(path, special_folders).unwrap_or_else(|| path.to_string());
    let mapped = apply_path_mapping(&expanded, mappings).unwrap_or(expanded);
    if mapped != path && exists(&mapped) {
        mapped
    } else {
        path.to_string()
    }
}

/// Production resolution for a playback path: persistent special folders
/// from `settings`, session mappings from the global store, real
/// filesystem existence check.
pub(crate) fn resolve_playback_path(settings: &Value, path: &str) -> String {
    resolve_with_exists(
        path,
        &special_folders(settings),
        &session_path_mappings(),
        |candidate| Path::new(candidate).exists(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str, path: &str) -> SpecialFolder {
        SpecialFolder {
            name: name.to_string(),
            path: path.to_string(),
        }
    }

    fn mapping(from: &str, to: &str) -> PathMapping {
        PathMapping {
            from: from.to_string(),
            to: to.to_string(),
        }
    }

    fn existing(paths: &[&str]) -> impl Fn(&str) -> bool {
        let paths: Vec<String> = paths.iter().map(|path| path.to_string()).collect();
        move |candidate| paths.iter().any(|path| path == candidate)
    }

    #[test]
    fn special_folders_reads_array_and_map_forms() {
        let array = json!({
            "specialFolders": [
                { "name": "movies", "path": "D:\\Movies" },
                { "name": " ", "path": "ignored" },
                { "name": "empty", "path": "" },
                { "name": "nested", "path": "E:\\Nested" }
            ],
            "other": 1
        });
        assert_eq!(
            special_folders(&array),
            vec![folder("movies", "D:\\Movies"), folder("nested", "E:\\Nested")]
        );
        let map = json!({ "specialFolders": { "a": "C:\\a", "b": "C:\\b" } });
        let mut names: Vec<String> = special_folders(&map)
            .into_iter()
            .map(|folder| folder.name)
            .collect();
        names.sort();
        assert_eq!(names, vec!["a", "b"]);
        assert!(special_folders(&json!({})).is_empty());
        assert!(special_folders(&json!({ "specialFolders": "nope" })).is_empty());
    }

    #[test]
    fn set_special_folders_round_trips_and_preserves_siblings() {
        let mut settings = json!({ "appState": { "language": "ja" }, "specialFolders": { "old": "x" } });
        let folders = vec![folder("movies", "D:\\Movies"), folder("anime", "E:\\Anime")];
        set_special_folders(&mut settings, &folders);
        assert_eq!(special_folders(&settings), folders);
        assert_eq!(settings["appState"]["language"], json!("ja"));
        assert!(settings["specialFolders"].is_array());
        // An empty list removes every entry but keeps the key.
        set_special_folders(&mut settings, &[]);
        assert_eq!(settings["specialFolders"], json!([]));
        assert!(special_folders(&settings).is_empty());
        // Non-object settings become an object.
        let mut broken = json!("legacy");
        set_special_folders(&mut broken, &folders);
        assert_eq!(special_folders(&broken), folders);
    }

    #[test]
    fn expand_special_folder_replaces_the_leading_token() {
        let folders = vec![folder("movies", "D:\\Movies")];
        assert_eq!(
            expand_special_folder("[movies]\\a.mp4", &folders),
            Some("D:\\Movies\\a.mp4".to_string())
        );
        // Trailing separator on the folder path is not doubled.
        let trailing = vec![folder("movies", "D:\\Movies\\")];
        assert_eq!(
            expand_special_folder("[movies]\\a.mp4", &trailing),
            Some("D:\\Movies\\a.mp4".to_string())
        );
        // No token or no bracket -> no expansion.
        assert_eq!(expand_special_folder("D:\\Movies\\a.mp4", &folders), None);
        assert_eq!(expand_special_folder("[movies\\a.mp4", &folders), None);
    }

    #[test]
    fn expand_special_folder_missing_name_keeps_path() {
        let folders = vec![folder("movies", "D:\\Movies")];
        assert_eq!(expand_special_folder("[shows]\\a.mp4", &folders), None);
        assert_eq!(expand_special_folder("[movie]\\a.mp4", &folders), None);
        assert_eq!(expand_special_folder("[moviesx]\\a.mp4", &folders), None);
        assert_eq!(expand_special_folder("[movies]\\a.mp4", &[]), None);
    }

    #[test]
    fn expand_special_folder_prefers_the_longest_name() {
        // Both folders can match `[a/b]`; the longer name must win, in
        // either stored order.
        let short_first = vec![folder("a", "C:\\a"), folder("a/b", "D:\\b")];
        let long_first = vec![folder("a/b", "D:\\b"), folder("a", "C:\\a")];
        for folders in [short_first, long_first] {
            assert_eq!(
                expand_special_folder("[a/b]\\x.mp4", &folders),
                Some("D:\\b\\x.mp4".to_string())
            );
            // Exact short token still resolves through the short folder.
            assert_eq!(
                expand_special_folder("[a]\\x.mp4", &folders),
                Some("C:\\a\\x.mp4".to_string())
            );
            // A subpath under the short folder keeps the remainder.
            assert_eq!(
                expand_special_folder("[a/c]\\x.mp4", &folders),
                Some("C:\\a\\c\\x.mp4".to_string())
            );
        }
    }

    #[test]
    fn apply_path_mapping_ignores_case_and_separator_style() {
        let mappings = vec![mapping("D:\\Movies", "E:\\Archive")];
        let expected = Some(format!("E:\\Archive{}a.mp4", std::path::MAIN_SEPARATOR));
        assert_eq!(apply_path_mapping("D:\\Movies\\a.mp4", &mappings), expected);
        assert_eq!(apply_path_mapping("d:/movies/a.mp4", &mappings), expected);
        assert_eq!(apply_path_mapping("D:\\MOVIES\\sub\\a.mp4", &mappings),
            Some(format!("E:\\Archive{}sub\\a.mp4", std::path::MAIN_SEPARATOR)));
        // The mapping target's trailing separator is normalized.
        let trailing = vec![mapping("D:\\Movies\\", "E:\\Archive\\")];
        assert_eq!(apply_path_mapping("D:\\Movies\\a.mp4", &trailing), expected);
        // Exact prefix maps to the target itself.
        assert_eq!(
            apply_path_mapping("D:\\Movies", &mappings),
            Some("E:\\Archive".to_string())
        );
        // First matching mapping wins.
        let layered = vec![mapping("D:\\Movies", "E:\\One"), mapping("D:\\Movies", "E:\\Two")];
        assert_eq!(apply_path_mapping("D:\\Movies\\a.mp4", &layered),
            Some(format!("E:\\One{}a.mp4", std::path::MAIN_SEPARATOR)));
        // No match or an empty `from`.
        assert_eq!(apply_path_mapping("F:\\Other\\a.mp4", &mappings), None);
        assert_eq!(apply_path_mapping("D:\\Movies\\a.mp4", &[mapping("", "E:\\X")]), None);
    }

    #[test]
    fn apply_path_mapping_requires_a_path_boundary() {
        let mappings = vec![mapping("D:\\Movies", "E:\\Archive")];
        // A sibling folder sharing the prefix text is not a match.
        assert_eq!(apply_path_mapping("D:\\Movies-old\\a.mp4", &mappings), None);
        assert_eq!(apply_path_mapping("D:\\Movies2\\a.mp4", &mappings), None);
    }

    #[test]
    fn resolve_keeps_an_existing_path_unchanged() {
        // Even when a mapping would rewrite it, an existing path wins.
        let mappings = vec![mapping("D:\\Movies", "E:\\Archive")];
        let folders = vec![folder("movies", "E:\\Archive")];
        assert_eq!(
            resolve_with_exists(
                "D:\\Movies\\a.mp4",
                &folders,
                &mappings,
                existing(&["D:\\Movies\\a.mp4"])
            ),
            "D:\\Movies\\a.mp4"
        );
    }

    #[test]
    fn resolve_expands_then_maps_only_when_the_candidate_exists() {
        let folders = vec![folder("movies", "D:\\Gone")];
        let mappings = vec![mapping("D:\\Gone", "E:\\Real")];
        let candidate = format!("E:\\Real{}a.mp4", std::path::MAIN_SEPARATOR);
        // Expansion feeds the mapping, and the mapped path exists.
        assert_eq!(
            resolve_with_exists("[movies]\\a.mp4", &folders, &mappings, existing(&[&candidate])),
            candidate
        );
        // Mapping alone (no token) also resolves.
        assert_eq!(
            resolve_with_exists("D:\\Gone\\a.mp4", &folders, &mappings, existing(&[&candidate])),
            candidate
        );
        // The candidate does not exist -> the original path comes back.
        assert_eq!(
            resolve_with_exists("[movies]\\a.mp4", &folders, &mappings, existing(&[])),
            "[movies]\\a.mp4"
        );
        // Expansion without a mapping still resolves.
        let expanded = format!("D:\\Gone{}a.mp4", std::path::MAIN_SEPARATOR);
        assert_eq!(
            resolve_with_exists("[movies]\\a.mp4", &folders, &[], existing(&[&expanded])),
            expanded
        );
    }

    #[test]
    fn resolve_with_no_rules_is_the_identity() {
        assert_eq!(
            resolve_with_exists("D:\\x\\a.mp4", &[], &[], existing(&[])),
            "D:\\x\\a.mp4"
        );
    }
}
