//! Semantic search UI helpers: the index progress row, the queue
//! selection for an index run, the hub embedding index, and the pure
//! scoring/filtering/ranking logic. The worker and the embedding engine
//! live in core (`vha_core::semantic`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use vha_core::semantic::SemanticEntry;

use crate::i18n::t_args;

use super::GridItem;
use super::hub_asset_folder;

/// One `semantic-progress` payload: the item being processed (`done` is
/// its 0-based queue position) out of `total`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SemanticProgress {
    pub done: u64,
    pub total: u64,
    pub file_name: String,
}

/// Header progress label for a semantic index run
/// (`セマンティック検索 2/5: abc123.jpg`).
pub(crate) fn semantic_progress_text(progress: &SemanticProgress) -> String {
    let current = (progress.done + 1).min(progress.total.max(1));
    let current = current.to_string();
    let total = progress.total.to_string();
    if progress.file_name.is_empty() {
        t_args(
            "home.semantic.progress",
            &[("current", &current), ("total", &total)],
        )
    } else {
        t_args(
            "home.semantic.progressFile",
            &[
                ("current", &current),
                ("total", &total),
                ("file", &progress.file_name),
            ],
        )
    }
}

/// One semantic-index queue event that moves the header progress row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SemanticEvent {
    /// `semantic-progress`: the item at `done` is starting.
    Started {
        done: u64,
        total: u64,
        file_name: String,
    },
    /// `semantic-done`: the current item finished and its sidecar was
    /// saved.
    ItemDone,
    /// `semantic-error`: one item failed, or the whole run aborted when
    /// `hash` is empty (cancel or hub switch).
    Error { hash: String },
}

/// Progress after one queued item finished (done or error): the run row
/// clears once every queued item is accounted for, otherwise it stays
/// for the remaining items.
fn item_finished(progress: &Option<SemanticProgress>) -> Option<SemanticProgress> {
    match progress {
        Some(progress) if progress.done + 1 >= progress.total => None,
        other => other.clone(),
    }
}

/// Apply one queue event to the progress row. An abort clears the row
/// because no item owns it; an item error is accounted exactly like a
/// finished item, so the row only clears after the last one.
pub(crate) fn semantic_event_applied(
    progress: &Option<SemanticProgress>,
    event: &SemanticEvent,
) -> Option<SemanticProgress> {
    match event {
        SemanticEvent::Started {
            done,
            total,
            file_name,
        } => Some(SemanticProgress {
            done: *done,
            total: *total,
            file_name: file_name.clone(),
        }),
        SemanticEvent::ItemDone => item_finished(progress),
        SemanticEvent::Error { hash } if hash.is_empty() => None,
        SemanticEvent::Error { .. } => item_finished(progress),
    }
}

/// Queue for a semantic index run: `(hash, thumbnail file)` in hub
/// order. Photos, items without a hash, repeated hashes and items whose
/// thumbnail file is missing are skipped.
pub(crate) fn semantic_queue(items: &[GridItem], asset_folder: &Path) -> Vec<(String, PathBuf)> {
    let mut seen_hashes = std::collections::HashSet::new();
    let mut queue = Vec::new();
    for item in items {
        if item.is_photo || item.hash.is_empty() || !seen_hashes.insert(item.hash.clone()) {
            continue;
        }
        let thumbnail = asset_folder
            .join("thumbnails")
            .join(format!("{}.jpg", item.hash));
        if !thumbnail.is_file() {
            continue;
        }
        queue.push((item.hash.clone(), thumbnail));
    }
    queue
}

/// Embedding index for the open hub: hash -> saved embedding under
/// `<asset folder>/semantic`. A hub without a resolvable asset folder
/// yields an empty index; unreadable sidecars are skipped by core.
pub(crate) fn semantic_index_for(
    hub_path: &str,
    hub_object: &serde_json::Value,
) -> Result<HashMap<String, SemanticEntry>, String> {
    match hub_asset_folder(hub_path, hub_object) {
        Some(asset_folder) => vha_core::semantic::build_index(&asset_folder),
        None => Ok(HashMap::new()),
    }
}

/// Refresh one hash's entry after its index run saved the sidecar, or
/// drop it when the sidecar is gone. An unreadable sidecar or an
/// unknown hub folder leaves the index unchanged.
pub(crate) fn refresh_semantic_index(
    index: &mut HashMap<String, SemanticEntry>,
    hub_path: &str,
    hub_object: &serde_json::Value,
    hash: &str,
) {
    let Some(asset_folder) = hub_asset_folder(hub_path, hub_object) else {
        return;
    };
    match vha_core::semantic::load_entry(&asset_folder, hash) {
        Ok(Some(entry)) => {
            index.insert(hash.to_string(), entry);
        }
        Ok(None) => {
            index.remove(hash);
        }
        Err(_) => {}
    }
}

/// Embedding vector the semantic stages score against this render.
/// An explicit similar-to target wins (its saved vector needs no
/// inference); otherwise the cached text embedding counts only while
/// it still matches the current input. `None` = no semantic query.
pub(crate) fn active_semantic_vector(
    text: &str,
    similar_to: Option<&str>,
    embedding: Option<&(String, Arc<Vec<f32>>)>,
    index: &HashMap<String, SemanticEntry>,
) -> Option<Arc<Vec<f32>>> {
    if let Some(hash) = similar_to {
        return index.get(hash).map(|entry| Arc::new(entry.vector.clone()));
    }
    if text.trim().is_empty() {
        return None;
    }
    embedding
        .filter(|(cached, _)| cached == text)
        .map(|(_, vector)| vector.clone())
}

/// Cosine score per hub hash for a query vector. Entries whose saved
/// vector has another length (different model or truncated file) are
/// left out instead of scoring 0, so they never pass the filter.
pub(crate) fn semantic_scores(
    query: &[f32],
    index: &HashMap<String, SemanticEntry>,
) -> HashMap<String, f64> {
    index
        .iter()
        .filter(|(_, entry)| entry.vector.len() == query.len())
        .map(|(hash, entry)| {
            (
                hash.clone(),
                vha_core::semantic::cosine(query, &entry.vector),
            )
        })
        .collect()
}

/// Order items by descending semantic score. Unscored items keep their
/// relative order after every scored one; equal scores keep input
/// order (stable sort).
pub(crate) fn sort_by_similarity(items: &mut [GridItem], scores: &HashMap<String, f64>) {
    items.sort_by(|a, b| match (scores.get(&a.hash), scores.get(&b.hash)) {
        (Some(x), Some(y)) => y.total_cmp(x),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
}

/// File name shown for the similar-to chip: the target item's name,
/// falling back to the raw hash while the hub no longer has it.
pub(crate) fn similar_target_label(items: &[GridItem], hash: &str) -> String {
    items
        .iter()
        .find(|item| item.hash == hash)
        .map(|item| item.file_name.clone())
        .unwrap_or_else(|| hash.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::{map_images, sample_hub};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vha-semantic-ui-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("thumbnails")).expect("create temp dir");
        dir
    }

    #[test]
    fn semantic_progress_text_and_finish_lifecycle() {
        let progress = SemanticProgress {
            done: 1,
            total: 3,
            file_name: "abc123.jpg".to_string(),
        };
        assert_eq!(semantic_progress_text(&progress), "セマンティック検索 2/3: abc123.jpg");
        // The first item and an empty file name.
        assert_eq!(
            semantic_progress_text(&SemanticProgress {
                done: 0,
                total: 3,
                file_name: String::new(),
            }),
            "セマンティック検索 1/3"
        );
        // done is clamped to total (a full run never prints 4/3).
        assert_eq!(
            semantic_progress_text(&SemanticProgress {
                done: 4,
                total: 3,
                file_name: String::new(),
            }),
            "セマンティック検索 3/3"
        );

        let first = Some(progress.clone());
        assert_eq!(
            semantic_event_applied(&first, &SemanticEvent::ItemDone),
            Some(SemanticProgress {
                done: 1,
                ..progress.clone()
            })
        );
        let last = Some(SemanticProgress {
            done: 2,
            total: 3,
            file_name: "last.jpg".to_string(),
        });
        assert_eq!(semantic_event_applied(&last, &SemanticEvent::ItemDone), None);
        // An abort clears the row; an item error only steps it.
        assert_eq!(
            semantic_event_applied(
                &first,
                &SemanticEvent::Error {
                    hash: String::new()
                }
            ),
            None
        );
        assert!(semantic_event_applied(
            &first,
            &SemanticEvent::Error {
                hash: "abc123".to_string()
            }
        )
        .is_some());
        assert_eq!(semantic_event_applied(&None, &SemanticEvent::ItemDone), None);
    }

    #[test]
    fn semantic_queue_skips_photos_duplicates_and_missing_thumbnails() {
        let hub = sample_hub();
        let items = map_images(&hub);
        // A photo and a repeated hash next to the real items.
        let mut all = items.clone();
        all.push(GridItem {
            index: 50,
            hash: "photo1".into(),
            is_photo: true,
            ..items[0].clone()
        });
        all.push(GridItem {
            index: 51,
            ..items[0].clone()
        });
        let folder = temp_dir("queue");
        let thumbnails = folder.join("thumbnails");
        std::fs::write(thumbnails.join("abc123.jpg"), b"jpeg").expect("write abc123");

        // def456 has no thumbnail file yet: skipped.
        assert_eq!(
            semantic_queue(&all, &folder),
            vec![("abc123".to_string(), thumbnails.join("abc123.jpg"))]
        );

        std::fs::write(thumbnails.join("def456.jpg"), b"jpeg").expect("write def456");
        assert_eq!(
            semantic_queue(&all, &folder),
            vec![
                ("abc123".to_string(), thumbnails.join("abc123.jpg")),
                ("def456".to_string(), thumbnails.join("def456.jpg")),
            ]
        );
        std::fs::remove_dir_all(&folder).expect("cleanup");
    }

    fn entry(vector: Vec<f32>) -> SemanticEntry {
        SemanticEntry {
            model: vha_core::semantic::EMBEDDING_MODEL_NAME.to_string(),
            dim: vector.len(),
            vector,
            created_at: 1,
        }
    }

    fn vector_of(value: Option<Arc<Vec<f32>>>) -> Option<Vec<f32>> {
        value.map(|vector| (*vector).clone())
    }

    #[test]
    fn active_semantic_vector_prefers_similar_target_then_matching_text() {
        let mut index = HashMap::new();
        index.insert("abc123".to_string(), entry(vec![1.0, 0.0]));
        let cached = ("query text".to_string(), Arc::new(vec![0.0, 1.0]));
        // An explicit similar-to target uses its saved vector.
        assert_eq!(
            vector_of(active_semantic_vector(
                "query text",
                Some("abc123"),
                Some(&cached),
                &index
            )),
            Some(vec![1.0, 0.0])
        );
        // An unknown target resolves to no query at all.
        assert_eq!(
            active_semantic_vector("query text", Some("missing"), Some(&cached), &index),
            None
        );
        // The text embedding counts only while it matches the input.
        assert_eq!(
            vector_of(active_semantic_vector("query text", None, Some(&cached), &index)),
            Some(vec![0.0, 1.0])
        );
        assert_eq!(
            active_semantic_vector("edited", None, Some(&cached), &index),
            None
        );
        // Empty input is no query even with a stale cache.
        assert_eq!(
            active_semantic_vector("  ", None, Some(&cached), &index),
            None
        );
    }

    #[test]
    fn semantic_scores_rank_matching_dimensions_only() {
        let mut index = HashMap::new();
        index.insert("near".to_string(), entry(vec![1.0, 0.0]));
        index.insert("far".to_string(), entry(vec![0.0, 1.0]));
        index.insert("wrong".to_string(), entry(vec![1.0, 0.0, 0.0]));
        let scores = semantic_scores(&[1.0, 0.0], &index);
        assert_eq!(scores.len(), 2);
        assert!((scores["near"] - 1.0).abs() < 1e-9);
        assert_eq!(scores["far"], 0.0);
        assert!(!scores.contains_key("wrong"));
    }

    #[test]
    fn sort_by_similarity_orders_descending_and_unscored_last() {
        let mut items = map_images(&sample_hub());
        let mut scores = HashMap::new();
        scores.insert("abc123".to_string(), 0.2);
        scores.insert("def456".to_string(), 0.9);
        sort_by_similarity(&mut items, &scores);
        let hashes: Vec<&str> = items.iter().map(|item| item.hash.as_str()).collect();
        assert_eq!(hashes, ["def456", "abc123"]);
        // A missing score sorts after every scored item.
        scores.remove("abc123");
        sort_by_similarity(&mut items, &scores);
        let hashes: Vec<&str> = items.iter().map(|item| item.hash.as_str()).collect();
        assert_eq!(hashes, ["def456", "abc123"]);
    }

    #[test]
    fn semantic_index_builds_and_refreshes_from_hub_sidecars() {
        let folder = temp_dir("index-refresh");
        let asset = folder.join("vha-demo");
        let hub_path = folder.join("demo.vha2").to_string_lossy().to_string();
        let hub = serde_json::json!({ "hubName": "demo" });
        vha_core::semantic::save_entry(&asset, "abc123", &entry(vec![1.0, 0.0]))
            .expect("save entry");

        let mut index = semantic_index_for(&hub_path, &hub).expect("build");
        assert_eq!(index.get("abc123").map(|entry| entry.vector.clone()), Some(vec![1.0, 0.0]));

        // A saved sidecar is added on refresh, a removed one is dropped.
        vha_core::semantic::save_entry(&asset, "def456", &entry(vec![0.0, 1.0]))
            .expect("save second");
        refresh_semantic_index(&mut index, &hub_path, &hub, "def456");
        assert!(index.contains_key("def456"));
        std::fs::remove_file(vha_core::semantic::entry_path(&asset, "abc123"))
            .expect("remove sidecar");
        refresh_semantic_index(&mut index, &hub_path, &hub, "abc123");
        assert!(!index.contains_key("abc123"));

        // No resolvable hub folder: empty index, refresh is a no-op.
        assert!(semantic_index_for("", &hub).expect("empty").is_empty());
        refresh_semantic_index(&mut index, "", &hub, "def456");
        assert!(index.contains_key("def456"));
        std::fs::remove_dir_all(&folder).expect("cleanup");
    }

    #[test]
    fn similar_target_label_uses_file_name_and_falls_back_to_hash() {
        let items = map_images(&sample_hub());
        assert_eq!(similar_target_label(&items, "abc123"), "Jeremy Song.mp4");
        assert_eq!(similar_target_label(&items, "unknown"), "unknown");
    }
}
