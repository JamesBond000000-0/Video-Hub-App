//! Metadata writing: stamp hub metadata into copies of the media files.
//!
//! The source file is never modified. Every write goes to a new file
//! under a user-picked folder, an existing output is never overwritten,
//! and a failed run removes its partial output before reporting.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::home::{GridItem, full_path_for};
use crate::i18n::t_args;

/// Arguments for one copy remux that stamps `metadata`: the input,
/// all streams and the existing global metadata, then one override per
/// tag, then the output path. `-y` is omitted on purpose: an output
/// that appears mid-run must make the run fail, not be overwritten.
pub(crate) fn write_args(
    input: &Path,
    output: &Path,
    metadata: &[(String, String)],
) -> Vec<String> {
    let mut args = vec![
        "-i".to_string(),
        input.to_string_lossy().into_owned(),
        "-c".to_string(),
        "copy".to_string(),
        "-map".to_string(),
        "0".to_string(),
        "-map_metadata".to_string(),
        "0".to_string(),
    ];
    for (key, value) in metadata {
        args.push("-metadata".to_string());
        args.push(format!("{key}={value}"));
    }
    args.push(output.to_string_lossy().into_owned());
    args
}

/// Metadata tags for one item, in output order: `title`, `comment`
/// (notes), `genre` (tags joined with `, `) and `rating` (stars).
/// Empty values are omitted so a missing hub field never clears an
/// existing tag with an empty string.
pub(crate) fn item_metadata(
    title: &str,
    notes: &str,
    tags: &[String],
    stars: f64,
) -> Vec<(String, String)> {
    let mut metadata = Vec::new();
    if !title.trim().is_empty() {
        metadata.push(("title".to_string(), title.to_string()));
    }
    if !notes.trim().is_empty() {
        metadata.push(("comment".to_string(), notes.to_string()));
    }
    let genre = tags
        .iter()
        .map(|tag| tag.trim())
        .filter(|tag| !tag.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    if !genre.is_empty() {
        metadata.push(("genre".to_string(), genre));
    }
    if stars > 0.0 && stars.is_finite() {
        metadata.push(("rating".to_string(), format!("{stars}")));
    }
    metadata
}

/// One planned write: the source file, its destination in the picked
/// folder (same file name) and the tags to embed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MetadataTarget {
    pub input: PathBuf,
    pub output: PathBuf,
    pub metadata: Vec<(String, String)>,
}

/// Plan the writes for the batch selection when non-empty, else every
/// filtered item in display order. Photos, items without a file name
/// and items whose source path cannot be resolved are skipped.
pub(crate) fn metadata_targets(
    root: &Path,
    hub: &Value,
    items: &[GridItem],
    display: &[usize],
    selection: &HashSet<usize>,
) -> Vec<MetadataTarget> {
    let mut indices: Vec<usize> = if selection.is_empty() {
        display.to_vec()
    } else {
        selection.iter().copied().collect()
    };
    indices.sort_unstable();
    indices.dedup();
    let by_index: HashMap<usize, &GridItem> =
        items.iter().map(|item| (item.index, item)).collect();
    indices
        .into_iter()
        .filter_map(|index| by_index.get(&index).copied())
        .filter(|item| !item.is_photo && !item.file_name.is_empty())
        .filter_map(|item| {
            let input = full_path_for(hub, item)?;
            let title = if item.clean_name.is_empty() {
                item.file_name.as_str()
            } else {
                item.clean_name.as_str()
            };
            Some(MetadataTarget {
                input,
                output: root.join(&item.file_name),
                metadata: item_metadata(title, &item.notes, &item.tags, item.stars),
            })
        })
        .collect()
}

/// Whether `output_dir` is the folder `input` lives in: writing
/// `<basename>.<ext>` there would replace the source file.
pub(crate) fn output_dir_is_source_dir(input: &Path, output_dir: &Path) -> bool {
    input
        .parent()
        .is_some_and(|parent| same_folder(parent, output_dir))
}

/// Folder equality: canonical paths when both exist, otherwise a
/// normalized case-insensitive text comparison (Windows folders).
fn same_folder(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => {
            let normalize = |path: &Path| {
                path.to_string_lossy()
                    .trim_end_matches(['\\', '/'])
                    .to_lowercase()
            };
            normalize(a) == normalize(b)
        }
    }
}

/// One decided write: `Written` produced a new file, `Skipped` left an
/// existing output untouched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WriteOutcome {
    Written,
    Skipped,
}

/// Write `metadata` into a copy of `input` at `output`, using the
/// app's media-tool discovery. An existing `output` is never
/// overwritten; a failed run removes the partial output and leaves
/// `input` alone.
pub(crate) fn write_metadata_file(
    input: &Path,
    output: &Path,
    metadata: &[(String, String)],
) -> Result<WriteOutcome, String> {
    run_write(
        &vha_core::media::ffmpeg_executable(),
        input,
        output,
        metadata,
    )
}

/// [`write_metadata_file`] with an explicit executable, so tests can
/// exercise the skip and failure paths without a real media tool.
fn run_write(
    executable: &Path,
    input: &Path,
    output: &Path,
    metadata: &[(String, String)],
) -> Result<WriteOutcome, String> {
    if output.exists() {
        return Ok(WriteOutcome::Skipped);
    }
    let run = std::process::Command::new(executable)
        .args(write_args(input, output, metadata))
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("Cannot start the media tool: {error}"))?;
    if !run.status.success() {
        discard_partial_output(output);
        return Err(format!(
            "The media tool exited {}: {}",
            run.status,
            stderr_tail(&run.stderr)
        ));
    }
    Ok(WriteOutcome::Written)
}

/// Remove whatever a failed run left at `output`. The input path is
/// never passed here.
fn discard_partial_output(output: &Path) {
    let _ = std::fs::remove_file(output);
}

/// Last 300 characters of the tool's stderr, trimmed.
fn stderr_tail(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let tail: String = text
        .chars()
        .rev()
        .take(300)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    tail.trim().to_string()
}

/// Per-run counts of [`write_metadata_targets`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WriteSummary {
    pub written: usize,
    pub skipped: usize,
    pub failed: usize,
}

/// Write every target in order, counting outcomes: a missing source
/// counts as failed, an existing output as skipped, a tool error as
/// failed. One failure never stops the remaining targets.
pub(crate) fn write_metadata_targets(targets: &[MetadataTarget]) -> WriteSummary {
    let mut summary = WriteSummary::default();
    for target in targets {
        if !target.input.is_file() {
            summary.failed += 1;
            continue;
        }
        match write_metadata_file(&target.input, &target.output, &target.metadata) {
            Ok(WriteOutcome::Written) => summary.written += 1,
            Ok(WriteOutcome::Skipped) => summary.skipped += 1,
            Err(_) => summary.failed += 1,
        }
    }
    summary
}

/// Status line for a finished metadata write.
pub(crate) fn metadata_write_note(written: usize, skipped: usize, failed: usize) -> String {
    let mut note = t_args("home.metadata.writeNote", &[("written", &written.to_string())]);
    if skipped > 0 {
        note.push_str(&t_args(
            "home.metadata.writeNoteSkipped",
            &[("skipped", &skipped.to_string())],
        ));
    }
    if failed > 0 {
        note.push_str(&t_args(
            "home.metadata.writeNoteFailed",
            &[("failed", &failed.to_string())],
        ));
    }
    note
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::map_images;
    use serde_json::json;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("opencode")
            .join(format!("vha-metadata-write-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn write_args_copy_all_streams_keep_metadata_and_never_force() {
        let args = write_args(
            Path::new("C:\\videos\\clip.mp4"),
            Path::new("C:\\out\\clip.mp4"),
            &[
                ("title".to_string(), "My Clip".to_string()),
                ("comment".to_string(), "a note".to_string()),
                ("genre".to_string(), "x, y".to_string()),
                ("rating".to_string(), "2.5".to_string()),
            ],
        );
        assert_eq!(
            args,
            vec![
                "-i",
                "C:\\videos\\clip.mp4",
                "-c",
                "copy",
                "-map",
                "0",
                "-map_metadata",
                "0",
                "-metadata",
                "title=My Clip",
                "-metadata",
                "comment=a note",
                "-metadata",
                "genre=x, y",
                "-metadata",
                "rating=2.5",
                "C:\\out\\clip.mp4",
            ]
        );
        assert!(!args.iter().any(|arg| arg == "-y"), "never force an overwrite");
        assert_eq!(args.last().map(String::as_str), Some("C:\\out\\clip.mp4"));
    }

    #[test]
    fn item_metadata_maps_fields_and_omits_empty_values() {
        assert_eq!(
            item_metadata(
                "My Clip",
                "a note",
                &["x".to_string(), "y".to_string()],
                2.5
            ),
            vec![
                ("title".to_string(), "My Clip".to_string()),
                ("comment".to_string(), "a note".to_string()),
                ("genre".to_string(), "x, y".to_string()),
                ("rating".to_string(), "2.5".to_string()),
            ]
        );
        // Integral stars print without a fraction; zero stars and empty
        // text/tags produce no tag at all.
        assert_eq!(
            item_metadata("T", "", &[], 5.0),
            vec![
                ("title".to_string(), "T".to_string()),
                ("rating".to_string(), "5".to_string()),
            ]
        );
        assert_eq!(item_metadata("  ", "", &["".to_string()], 0.0), Vec::new());
        // Tags are trimmed and joined; a non-finite rating is dropped.
        assert_eq!(
            item_metadata("T", "N", &[" x ".to_string(), "".to_string()], f64::NAN),
            vec![
                ("title".to_string(), "T".to_string()),
                ("comment".to_string(), "N".to_string()),
                ("genre".to_string(), "x".to_string()),
            ]
        );
    }

    #[test]
    fn metadata_targets_prefer_selection_and_plan_same_name_outputs() {
        let hub = json!({
            "hubName": "demo",
            "inputDirs": { "0": { "path": "C:\\videos" } },
            "images": [
                { "hash": "aaa", "fileName": "one.mp4", "cleanName": "One", "notes": "n", "tags": ["t"], "stars": 3, "inputSource": 0 },
                { "hash": "photo", "fileName": "still.jpg", "kind": "photo", "inputSource": 0 },
                { "hash": "ccc", "fileName": "two.mp4", "partialPath": "sub", "inputSource": 0 }
            ]
        });
        let items = map_images(&hub);
        let display = vec![0, 1, 2];
        let root = Path::new("C:\\out");
        let all = metadata_targets(root, &hub, &items, &display, &HashSet::new());
        assert_eq!(all.len(), 2, "photos are skipped");
        assert_eq!(all[0].input, PathBuf::from("C:\\videos\\one.mp4"));
        assert_eq!(all[0].output, PathBuf::from("C:\\out\\one.mp4"));
        assert_eq!(
            all[0].metadata,
            vec![
                ("title".to_string(), "One".to_string()),
                ("comment".to_string(), "n".to_string()),
                ("genre".to_string(), "t".to_string()),
                ("rating".to_string(), "3".to_string()),
            ]
        );
        // A file name without a clean name falls back to the file name.
        assert_eq!(all[1].input, PathBuf::from("C:\\videos\\sub\\two.mp4"));
        assert_eq!(
            all[1].metadata,
            vec![("title".to_string(), "two.mp4".to_string())]
        );

        // The selection wins over the display order.
        let selection = HashSet::from([2]);
        let picked = metadata_targets(root, &hub, &items, &display, &selection);
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].input, PathBuf::from("C:\\videos\\sub\\two.mp4"));
        // Unknown indices plan nothing.
        assert!(
            metadata_targets(root, &hub, &items, &display, &HashSet::from([99])).is_empty()
        );
    }

    #[test]
    fn output_dir_is_source_dir_compares_folders() {
        let base = temp_dir("same-dir");
        let source = base.join("videos");
        let other = base.join("out");
        std::fs::create_dir_all(&source).expect("source");
        std::fs::create_dir_all(&other).expect("other");
        let input = source.join("clip.mp4");
        std::fs::write(&input, b"x").expect("input");
        assert!(output_dir_is_source_dir(&input, &source));
        assert!(!output_dir_is_source_dir(&input, &other));
        // A trailing separator is the same folder.
        let with_separator = PathBuf::from(format!("{}\\", source.display()));
        assert!(output_dir_is_source_dir(&input, &with_separator));
        // Fallback comparison for paths that do not exist yet.
        assert!(output_dir_is_source_dir(
            Path::new("C:\\x\\clip.mp4"),
            Path::new("c:\\X\\")
        ));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn existing_output_is_skipped_and_never_overwritten() {
        let dir = temp_dir("skip");
        let input = dir.join("clip.mp4");
        let output = dir.join("clip-copy.mp4");
        std::fs::write(&input, b"original").expect("input");
        std::fs::write(&output, b"existing").expect("output");
        // The executable does not exist: reaching it would fail, so a
        // skip proves the run never started.
        let outcome = run_write(
            &dir.join("missing-tool"),
            &input,
            &output,
            &[("title".to_string(), "T".to_string())],
        );
        assert_eq!(outcome, Ok(WriteOutcome::Skipped));
        assert_eq!(std::fs::read(&output).expect("output"), b"existing");
        assert_eq!(std::fs::read(&input).expect("input"), b"original");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_run_keeps_input_and_discards_partial_output() {
        let dir = temp_dir("failure");
        let input = dir.join("clip.mp4");
        let output = dir.join("clip-copy.mp4");
        let original = b"source bytes that must survive".to_vec();
        std::fs::write(&input, &original).expect("input");
        // A missing executable fails before anything is written: the
        // input is byte-identical and no output appears.
        let result = run_write(&dir.join("missing-tool"), &input, &output, &[]);
        assert!(result.is_err());
        assert_eq!(std::fs::read(&input).expect("input"), original);
        assert!(!output.exists());
        // A partial output from an interrupted run is removed, the
        // input stays untouched.
        std::fs::write(&output, b"partial").expect("partial");
        discard_partial_output(&output);
        assert!(!output.exists());
        assert_eq!(std::fs::read(&input).expect("input"), original);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn targets_summary_counts_missing_sources_and_writes_note() {
        let dir = temp_dir("summary");
        let target = MetadataTarget {
            input: dir.join("missing.mp4"),
            output: dir.join("missing-copy.mp4"),
            metadata: Vec::new(),
        };
        assert_eq!(
            write_metadata_targets(&[target]),
            WriteSummary {
                written: 0,
                skipped: 0,
                failed: 1
            }
        );
        assert_eq!(
            metadata_write_note(3, 0, 0),
            "メタデータを書き込みました: 3 件"
        );
        assert_eq!(
            metadata_write_note(2, 1, 1),
            "メタデータを書き込みました: 2 件（1 件は同名ファイルがあるためスキップ）（1 件は失敗）"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
