//! AI tag UI helpers: chip projection, sidecar edit actions, index
//! refresh, run labels and example preparation. The sidecar storage and
//! the batch worker live in core (`vha_core::ai_tags`,
//! `vha_core::tagging`).

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use serde_json::Value;
use vha_core::ai_tags::{AiTag, AiTagEntry, examples_from_manual_tags, load_ai_tags};
use vha_core::semantic::SemanticEntry;

use super::hub_asset_folder;
use super::semantic_ui::SemanticProgress;
use crate::i18n::t_args;

/// Longest example-directory name kept from a tag (characters).
const EXAMPLE_DIR_MAX: usize = 80;

/// One AI tag edit emitted by an AI chip's buttons: the App applies it to
/// the sidecar (and, for a promotion, to the hub's manual tags).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AiTagAction {
    /// Drop the AI tag and remember it so a re-scan never re-adds it.
    Dismiss { hash: String, tag: String },
    /// Add the tag to the hub's manual tags, then dismiss the AI copy.
    PromoteToManual {
        index: usize,
        hash: String,
        tag: String,
    },
    /// Copy the item's thumbnail under `tag_examples/<tag>/`.
    RegisterExample { hash: String, tag: String },
}

/// The stored AI tags for one hash (empty without an index entry).
pub(crate) fn ai_tags_for(index: &HashMap<String, AiTagEntry>, hash: &str) -> Vec<AiTag> {
    index
        .get(hash)
        .map(|entry| entry.tags.clone())
        .unwrap_or_default()
}

/// Name/score pairs for the chip renderer.
pub(crate) fn ai_tag_pairs(tags: &[AiTag]) -> Vec<(String, f64)> {
    tags.iter().map(|tag| (tag.name.clone(), tag.score)).collect()
}

/// AI tag name filter: every token must name one of the item's AI tags
/// (exact case, like the other tag filters). No tokens passes everything.
pub(crate) fn ai_tags_match(tags: &[AiTag], tokens: &[String]) -> bool {
    tokens
        .iter()
        .all(|token| tags.iter().any(|tag| &tag.name == token))
}

/// [`ai_tags_match`] over the hub index (no per-item tag clone in the
/// filter pipeline).
pub(crate) fn ai_tags_match_index(
    index: &HashMap<String, AiTagEntry>,
    hash: &str,
    tokens: &[String],
) -> bool {
    tokens.is_empty()
        || index
            .get(hash)
            .is_some_and(|entry| ai_tags_match(&entry.tags, tokens))
}

/// Apply the sidecar half of `action` to one entry: dismiss and promote
/// both remove the tag and record it as dismissed; registering an example
/// never changes the sidecar. Returns true when the entry changed.
pub(crate) fn apply_ai_tag_action(entry: &mut AiTagEntry, action: &AiTagAction) -> bool {
    let tag = match action {
        AiTagAction::Dismiss { tag, .. } | AiTagAction::PromoteToManual { tag, .. } => tag,
        AiTagAction::RegisterExample { .. } => return false,
    };
    let before = entry.tags.len();
    entry.tags.retain(|existing| &existing.name != tag);
    let mut changed = entry.tags.len() != before;
    if !entry.dismissed.iter().any(|name| name == tag) {
        entry.dismissed.push(tag.clone());
        changed = true;
    }
    changed
}

/// Filesystem-safe directory name for a tag. Unicode is kept; characters
/// Windows forbids in a name (`<>:"/\|?*` and control chars) become `_`,
/// trailing dots/spaces are dropped, reserved device names get a `_`
/// prefix, and the result is capped at [`EXAMPLE_DIR_MAX`] characters.
///
/// shortcut: the directory name is also the example's tag name, so a tag
/// that needed replacing classifies under the replaced name; store the
/// original tag beside the images if that ever matters.
pub(crate) fn example_dir_name(tag: &str) -> String {
    let mut name: String = tag
        .chars()
        .map(|character| match character {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            control if control.is_control() => '_',
            other => other,
        })
        .collect();
    while name.ends_with('.') || name.ends_with(' ') {
        name.pop();
    }
    if name.is_empty() {
        return "_".to_string();
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0');
    if reserved {
        name.insert(0, '_');
    }
    // The cap itself can land on a trailing dot/space, which Windows
    // strips from directory names: trim again after truncating.
    let mut capped: String = name.chars().take(EXAMPLE_DIR_MAX).collect();
    while capped.ends_with('.') || capped.ends_with(' ') {
        capped.pop();
    }
    if capped.is_empty() {
        "_".to_string()
    } else {
        capped
    }
}

/// Safe single file-name component for a hub hash (same rule as the
/// transcript/AI tag sidecars): every character outside `[A-Za-z0-9_-]`
/// becomes `.`.
fn safe_component(value: &str) -> String {
    let sanitized: String = value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                character
            } else {
                '.'
            }
        })
        .collect();
    if sanitized.is_empty() {
        "_".to_string()
    } else {
        sanitized
    }
}

/// `<asset>/tag_examples/<safe tag>/<safe hash>.jpg`: where a registered
/// example thumbnail lives.
pub(crate) fn example_target_path(asset_dir: &Path, tag: &str, hash: &str) -> PathBuf {
    asset_dir
        .join("tag_examples")
        .join(example_dir_name(tag))
        .join(format!("{}.jpg", safe_component(hash)))
}

/// Every example image under `<asset>/tag_examples/<tag>/`, as
/// `(tag, path)` sorted by tag then file name. A missing directory yields
/// nothing (examples are optional).
pub(crate) fn collect_example_images(asset_dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = fs::read_dir(asset_dir.join("tag_examples")) else {
        return Vec::new();
    };
    let mut tag_dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    tag_dirs.sort();
    let mut images = Vec::new();
    for dir in tag_dirs {
        let Some(tag) = dir.file_name().map(|name| name.to_string_lossy().into_owned()) else {
            continue;
        };
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file()
                    && path
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("jpg"))
            })
            .collect();
        paths.sort();
        images.extend(paths.into_iter().map(|path| (tag.clone(), path)));
    }
    images
}

/// Example embedding set from the hub's manual tags: every non-deleted
/// image that has a saved semantic embedding contributes it to each of
/// its tags. Images without an embedding simply contribute nothing.
///
/// shortcut: only manual-tagged videos already in the semantic index give
/// examples; embed the rest at run time if the recall is too low.
pub(crate) fn manual_examples(
    images: &[Value],
    semantic: &HashMap<String, SemanticEntry>,
) -> HashMap<String, Vec<Vec<f32>>> {
    let embeddings: HashMap<String, Vec<f32>> = semantic
        .iter()
        .map(|(hash, entry)| (hash.clone(), entry.vector.clone()))
        .collect();
    examples_from_manual_tags(images, &embeddings)
}

/// Append freshly embedded example images to the example set, skipping a
/// vector a tag already has.
pub(crate) fn merge_example_embeddings(
    examples: &mut HashMap<String, Vec<Vec<f32>>>,
    embedded: Vec<(String, Vec<f32>)>,
) {
    for (tag, vector) in embedded {
        let vectors = examples.entry(tag).or_default();
        if !vectors.iter().any(|existing| existing == &vector) {
            vectors.push(vector);
        }
    }
}

/// Reload one hash's AI tags into the index after the tagging worker saved
/// its sidecar, or drop it when the sidecar is gone. An unreadable sidecar
/// or an unknown hub folder leaves the index unchanged.
pub(crate) fn refresh_ai_tag_index(
    index: &mut HashMap<String, AiTagEntry>,
    hub_path: &str,
    hub_object: &Value,
    hash: &str,
) {
    let Some(asset_folder) = hub_asset_folder(hub_path, hub_object) else {
        return;
    };
    match load_ai_tags(&asset_folder, hash) {
        Ok(Some(entry)) => {
            index.insert(hash.to_string(), entry);
        }
        Ok(None) => {
            index.remove(hash);
        }
        Err(_) => {}
    }
}

/// Header progress label for an AI tagging run
/// (`AI タグ付け 2/5: abc123.jpg`).
pub(crate) fn tagging_progress_text(progress: &SemanticProgress) -> String {
    let current = (progress.done + 1).min(progress.total.max(1)).to_string();
    let total = progress.total.to_string();
    if progress.file_name.is_empty() {
        t_args(
            "home.tagging.progress",
            &[("current", &current), ("total", &total)],
        )
    } else {
        t_args(
            "home.tagging.progressFile",
            &[
                ("current", &current),
                ("total", &total),
                ("file", &progress.file_name),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use vha_core::ai_tags::AiTag;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vha-ai-tags-ui-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn entry(tags: &[(&str, f64)], dismissed: &[&str]) -> AiTagEntry {
        AiTagEntry {
            model: "test-model".to_string(),
            created_at: 1,
            tags: tags
                .iter()
                .map(|(name, score)| AiTag {
                    name: (*name).to_string(),
                    score: *score,
                })
                .collect(),
            dismissed: dismissed.iter().map(|name| (*name).to_string()).collect(),
        }
    }

    fn tag(name: &str, score: f64) -> AiTag {
        AiTag {
            name: name.to_string(),
            score,
        }
    }

    #[test]
    fn ai_tag_index_projection_and_name_filter() {
        let mut index = HashMap::new();
        index.insert("h1".to_string(), entry(&[("cat", 0.8), ("dog", 0.4)], &[]));
        assert_eq!(ai_tags_for(&index, "h1"), vec![tag("cat", 0.8), tag("dog", 0.4)]);
        assert!(ai_tags_for(&index, "missing").is_empty());
        assert_eq!(
            ai_tag_pairs(&ai_tags_for(&index, "h1")),
            vec![("cat".to_string(), 0.8), ("dog".to_string(), 0.4)]
        );

        let tags = ai_tags_for(&index, "h1");
        assert!(ai_tags_match(&tags, &[]));
        assert!(ai_tags_match(&tags, &["cat".to_string()]));
        assert!(ai_tags_match(&tags, &["cat".to_string(), "dog".to_string()]));
        assert!(!ai_tags_match(&tags, &["cat".to_string(), "bird".to_string()]));
        // Exact case, like the other tag filters.
        assert!(!ai_tags_match(&tags, &["Cat".to_string()]));

        // The index form matches the same rules without a tag clone.
        assert!(ai_tags_match_index(&index, "h1", &[]));
        assert!(ai_tags_match_index(&index, "h1", &["cat".to_string()]));
        assert!(!ai_tags_match_index(&index, "h1", &["bird".to_string()]));
        assert!(!ai_tags_match_index(&index, "missing", &["cat".to_string()]));
    }

    #[test]
    fn dismiss_and_promote_remove_the_tag_and_record_it() {
        let mut sidecar = entry(&[("cat", 0.8), ("dog", 0.4)], &["bird"]);
        assert!(apply_ai_tag_action(
            &mut sidecar,
            &AiTagAction::Dismiss {
                hash: "h1".into(),
                tag: "cat".into()
            }
        ));
        assert_eq!(sidecar.tags, vec![tag("dog", 0.4)]);
        assert_eq!(sidecar.dismissed, vec!["bird".to_string(), "cat".to_string()]);

        // A promotion applies the same sidecar half.
        assert!(apply_ai_tag_action(
            &mut sidecar,
            &AiTagAction::PromoteToManual {
                index: 3,
                hash: "h1".into(),
                tag: "dog".into()
            }
        ));
        assert!(sidecar.tags.is_empty());
        assert_eq!(sidecar.dismissed, vec!["bird", "cat", "dog"]);

        // Repeating is a no-op (already dismissed, no tag left).
        assert!(!apply_ai_tag_action(
            &mut sidecar,
            &AiTagAction::Dismiss {
                hash: "h1".into(),
                tag: "dog".into()
            }
        ));
        // Registering an example never edits the sidecar.
        assert!(!apply_ai_tag_action(
            &mut sidecar,
            &AiTagAction::RegisterExample {
                hash: "h1".into(),
                tag: "cat".into()
            }
        ));
    }

    #[test]
    fn example_dir_name_is_filesystem_safe() {
        assert_eq!(example_dir_name("cat"), "cat");
        assert_eq!(example_dir_name("海辺の夕日"), "海辺の夕日");
        assert_eq!(example_dir_name("a/b\\c:d*e?f\"g<h>i|j"), "a_b_c_d_e_f_g_h_i_j");
        assert_eq!(example_dir_name("trailing...  "), "trailing");
        assert_eq!(example_dir_name(""), "_");
        assert_eq!(example_dir_name("..."), "_");
        assert_eq!(example_dir_name("日本語のタグ"), "日本語のタグ");
        // Reserved device names stay usable.
        assert_eq!(example_dir_name("CON"), "_CON");
        assert_eq!(example_dir_name("nul.txt"), "_nul.txt");
        assert_eq!(example_dir_name("COM1"), "_COM1");
        assert_eq!(example_dir_name("COM0"), "COM0");
        // Control characters are replaced, not kept.
        assert_eq!(example_dir_name("a\u{7}b"), "a_b");
        // Capped.
        assert_eq!(example_dir_name(&"x".repeat(200)).chars().count(), EXAMPLE_DIR_MAX);
        // Truncation never leaves a trailing dot (Windows would strip it).
        let long = format!("{}.tail", "x".repeat(EXAMPLE_DIR_MAX - 1));
        let capped = example_dir_name(&long);
        assert!(capped.chars().count() <= EXAMPLE_DIR_MAX - 1, "{capped}");
        assert!(!capped.ends_with('.'), "{capped}");
    }

    #[test]
    fn example_target_path_stays_under_tag_examples() {
        let asset = Path::new("assets");
        assert_eq!(
            example_target_path(asset, "cat", "abc123"),
            PathBuf::from("assets")
                .join("tag_examples")
                .join("cat")
                .join("abc123.jpg")
        );
        let path = example_target_path(asset, "../escape", "../../h");
        assert_eq!(
            path.parent().unwrap().parent().unwrap(),
            asset.join("tag_examples").as_path()
        );
        assert_eq!(
            path.file_name().unwrap().to_string_lossy(),
            "......h.jpg"
        );
        // An empty hash never yields a dotless file name.
        assert_eq!(
            example_target_path(asset, "cat", "").file_name().unwrap().to_string_lossy(),
            "_.jpg"
        );
    }

    #[test]
    fn collect_example_images_reads_tag_folders_sorted() {
        let asset = temp_dir("collect");
        assert!(collect_example_images(&asset).is_empty(), "missing folder yields nothing");
        let cat = asset.join("tag_examples").join("cat");
        let dog = asset.join("tag_examples").join("dog");
        fs::create_dir_all(&cat).expect("cat dir");
        fs::create_dir_all(&dog).expect("dog dir");
        fs::write(cat.join("b.jpg"), b"b").expect("b");
        fs::write(cat.join("a.JPG"), b"a").expect("a");
        fs::write(cat.join("note.txt"), b"t").expect("txt");
        fs::write(dog.join("c.jpg"), b"c").expect("c");
        let images = collect_example_images(&asset);
        let names: Vec<(String, String)> = images
            .iter()
            .map(|(tag, path)| (tag.clone(), path.file_name().unwrap().to_string_lossy().into_owned()))
            .collect();
        assert_eq!(
            names,
            vec![
                ("cat".to_string(), "a.JPG".to_string()),
                ("cat".to_string(), "b.jpg".to_string()),
                ("dog".to_string(), "c.jpg".to_string()),
            ]
        );
        fs::remove_dir_all(&asset).expect("cleanup");
    }

    #[test]
    fn manual_examples_use_saved_semantic_embeddings() {
        let images = vec![
            json!({ "hash": "h1", "tags": ["cat", "dog"] }),
            json!({ "hash": "h2", "tags": ["cat"] }),
            json!({ "hash": "h3", "tags": ["cat"], "deleted": true }),
            json!({ "hash": "no-embedding", "tags": ["dog"] }),
        ];
        let mut semantic = HashMap::new();
        semantic.insert(
            "h1".to_string(),
            SemanticEntry {
                model: "m".into(),
                dim: 2,
                vector: vec![1.0, 0.0],
                created_at: 1,
            },
        );
        semantic.insert(
            "h2".to_string(),
            SemanticEntry {
                model: "m".into(),
                dim: 2,
                vector: vec![0.0, 1.0],
                created_at: 1,
            },
        );
        semantic.insert(
            "h3".to_string(),
            SemanticEntry {
                model: "m".into(),
                dim: 2,
                vector: vec![9.0, 9.0],
                created_at: 1,
            },
        );
        let examples = manual_examples(&images, &semantic);
        assert_eq!(examples.len(), 2);
        assert_eq!(
            examples.get("cat"),
            Some(&vec![vec![1.0, 0.0], vec![0.0, 1.0]])
        );
        assert_eq!(examples.get("dog"), Some(&vec![vec![1.0, 0.0]]));
    }

    #[test]
    fn merge_example_embeddings_appends_without_duplicates() {
        let mut examples = HashMap::new();
        examples.insert("cat".to_string(), vec![vec![1.0, 0.0]]);
        merge_example_embeddings(
            &mut examples,
            vec![
                ("cat".to_string(), vec![1.0, 0.0]),
                ("cat".to_string(), vec![0.0, 1.0]),
                ("dog".to_string(), vec![0.5, 0.5]),
            ],
        );
        assert_eq!(
            examples.get("cat"),
            Some(&vec![vec![1.0, 0.0], vec![0.0, 1.0]])
        );
        assert_eq!(examples.get("dog"), Some(&vec![vec![0.5, 0.5]]));
    }

    #[test]
    fn refresh_ai_tag_index_reads_saved_sidecar() {
        let folder = temp_dir("refresh");
        let asset = folder.join("vha-demo");
        let hub_path = folder.join("demo.vha2").to_string_lossy().to_string();
        let hub = json!({ "hubName": "demo" });
        vha_core::ai_tags::save_ai_tags(&asset, "abc123", &entry(&[("cat", 0.9)], &[]))
            .expect("save entry");
        let mut index = HashMap::new();
        refresh_ai_tag_index(&mut index, &hub_path, &hub, "abc123");
        assert_eq!(index.get("abc123"), Some(&entry(&[("cat", 0.9)], &[])));
        fs::remove_file(vha_core::ai_tags::ai_tag_path(&asset, "abc123")).expect("remove sidecar");
        refresh_ai_tag_index(&mut index, &hub_path, &hub, "abc123");
        assert!(!index.contains_key("abc123"));
        // No resolvable hub folder: no-op.
        refresh_ai_tag_index(&mut index, "", &hub, "abc123");
        assert!(index.is_empty());
        fs::remove_dir_all(&folder).expect("cleanup");
    }

    #[test]
    fn tagging_progress_text_clamps_and_names_the_file() {
        assert_eq!(
            tagging_progress_text(&SemanticProgress {
                done: 1,
                total: 3,
                file_name: "abc.jpg".into(),
            }),
            "AI タグ付け 2/3: abc.jpg"
        );
        assert_eq!(
            tagging_progress_text(&SemanticProgress {
                done: 0,
                total: 3,
                file_name: String::new(),
            }),
            "AI タグ付け 1/3"
        );
        assert_eq!(
            tagging_progress_text(&SemanticProgress {
                done: 4,
                total: 3,
                file_name: String::new(),
            }),
            "AI タグ付け 3/3"
        );
    }
}
