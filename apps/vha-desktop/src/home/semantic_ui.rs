//! Semantic search UI helpers: the index progress row and the queue
//! selection for an index run. The worker itself lives in core
//! (`vha_core::semantic::start_semantic_index_job`).

use std::path::{Path, PathBuf};

use super::GridItem;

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
    if progress.file_name.is_empty() {
        format!("セマンティック検索 {current}/{}", progress.total)
    } else {
        format!(
            "セマンティック検索 {current}/{}: {}",
            progress.total, progress.file_name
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
#[allow(dead_code)] // wired by the semantic index UI in the next slice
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
}
