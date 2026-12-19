//! Statistics screen helpers (Phase 3 Slice 4): pure aggregation over
//! the loaded hub object's `images`, faithful ports of the Angular
//! `lengthPipe:'folder'` / `fileSizePipe` (Windows) formatters, plus
//! the read-only Statistics view.

use std::collections::HashSet;

use dioxus::prelude::*;
use serde_json::Value;

use crate::i18n::{t, t_args};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HubStats {
    pub file_count: u64,
    pub duration_min: Option<f64>,
    pub duration_max: Option<f64>,
    pub duration_total: f64,
    pub duration_avg: f64,
    pub size_min: Option<u64>,
    pub size_max: Option<u64>,
    pub size_total: u64,
    pub size_avg: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ScreenshotSettingsView {
    pub height: f64,
    pub fixed: bool,
    pub n_per_video: f64,
    pub clip_snippets: f64,
    pub clip_height: f64,
    pub clip_snippet_length: f64,
}

/// Aggregate duration/file-size stats over the hub `images` array
/// (`images` is the array Value itself, e.g. `hub["images"]`; a
/// non-array yields the empty stats). Entries that are not objects
/// or have `deleted == true` are skipped (mirrors `home::map_images`);
/// there is no `kind` filtering, so photo entries count (Angular
/// parity). Missing/non-numeric `duration`/`fileSize` count as 0.
/// Min/max are `None` iff the counted entries number zero; averages
/// are `round(total / n)` (duration as f64, size rounded to u64).
pub(crate) fn compute_hub_stats(images: &Value) -> HubStats {
    let mut stats = HubStats {
        file_count: 0,
        duration_min: None,
        duration_max: None,
        duration_total: 0.0,
        duration_avg: 0.0,
        size_min: None,
        size_max: None,
        size_total: 0,
        size_avg: 0,
    };
    let Some(entries) = images.as_array() else {
        return stats;
    };
    for entry in entries {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        if obj.get("deleted").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        stats.file_count += 1;
        let duration = obj.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
        // `as u64` truncates toward zero and saturates (negative or
        // non-finite -> 0), matching the u64 size fields.
        let size = obj.get("fileSize").and_then(Value::as_f64).unwrap_or(0.0) as u64;
        stats.duration_total += duration;
        stats.size_total = stats.size_total.saturating_add(size);
        stats.duration_min = Some(match stats.duration_min {
            Some(current) => current.min(duration),
            None => duration,
        });
        stats.duration_max = Some(match stats.duration_max {
            Some(current) => current.max(duration),
            None => duration,
        });
        stats.size_min = Some(match stats.size_min {
            Some(current) => current.min(size),
            None => size,
        });
        stats.size_max = Some(match stats.size_max {
            Some(current) => current.max(size),
            None => size,
        });
    }
    if stats.file_count > 0 {
        let n = stats.file_count as f64;
        stats.duration_avg = (stats.duration_total / n).round();
        stats.size_avg = (stats.size_total as f64 / n).round() as u64;
    }
    stats
}

/// Faithful port of Angular `lengthPipe:'folder'`
/// (`src/app/pipes/length.pipe.ts`, folder branch): with
/// `d = floor(secs/86400)`, `h = floor(secs/3600)`,
/// `m = floor(secs/60) % 60` — `d > 3` => `"{d}+ days"`, else
/// `h > 24` => `"{h} hr"`, else `h != 0` => `"{h} hr {m:02} min"`,
/// else `m != 0` => `"{m} min"`, else `"<1 min"`. The pipe's early
/// returns also apply before the mode branch: `undefined` (here:
/// NaN, which no hub value produces) => `""`, `Infinity` => `"every"`.
/// Word-form summary, not a clock format, so it stays separate from
/// the duration formatters.
pub(crate) fn format_length_folder(secs: f64) -> String {
    if secs.is_nan() {
        return String::new();
    }
    if secs == f64::INFINITY {
        return "every".to_string();
    }
    if secs == f64::NEG_INFINITY {
        return String::new();
    }
    let d = (secs / 86400.0).floor() as i64;
    let h = (secs / 3600.0).floor() as i64;
    let m = ((secs / 60.0).floor() as i64) % 60;
    if d > 3 {
        format!("{d}+ days")
    } else if h > 24 {
        format!("{h} hr")
    } else if h != 0 {
        format!("{h} hr {m:02} min")
    } else if m != 0 {
        format!("{m} min")
    } else {
        "<1 min".to_string()
    }
}

/// Faithful port of Angular `fileSizePipe`'s Windows branch
/// (`src/app/pipes/file-size.pipe.ts`, base 1,048,576), i.e. the
/// statistics template's `fileSizePipe:true` (no parentheses):
/// `rounded = Math.round(bytes/1048576)`; `rounded > 999000` =>
/// `(rounded/1048576).toFixed(1) + " TB"`, else `rounded > 999` =>
/// `(rounded/1024).toFixed(1) + " GB"`, else `"{rounded} MB"`.
/// `toFixed(1)` is reproduced with exact integer arithmetic: both
/// divisors are powers of two, so `rounded/divisor` is exact in
/// binary and JS picks the nearest tenth, ties going up (e.g.
/// 1280/1024 = 1.25 -> "1.3", where Rust `{:.1}` would give "1.2").
/// Kept separate from the hub display: ties round up here and zero
/// prints `0 MB`, where the hub uses the float formatter and prints
/// nothing.
pub(crate) fn format_file_size_mb(bytes: u64) -> String {
    let rounded = (bytes as f64 / 1_048_576.0).round() as u64;
    if rounded > 999_000 {
        format!("{} TB", fixed1(rounded, 1_048_576))
    } else if rounded > 999 {
        format!("{} GB", fixed1(rounded, 1024))
    } else {
        format!("{rounded} MB")
    }
}

/// `(numerator / divisor).toFixed(1)` for a power-of-two divisor:
/// nearest tenth, exact ties up, via integer tenths.
fn fixed1(numerator: u64, divisor: u64) -> String {
    let tenths = (numerator * 10 + divisor / 2) / divisor;
    format!("{}.{}", tenths / 10, tenths % 10)
}

/// Number of source folders: the hub's stored `numOfFolders` when it
/// is a non-negative integer (integer-valued floats accepted),
/// otherwise the distinct `partialPath` count over non-deleted
/// object entries in `images` (missing/non-string path counts as
/// `""`, mirroring core's `string_field` default), otherwise 0.
pub(crate) fn num_of_folders(hub: &Value) -> u64 {
    if let Some(stored) = hub.get("numOfFolders").and_then(non_negative_int) {
        return stored;
    }
    let Some(images) = hub.get("images").and_then(Value::as_array) else {
        return 0;
    };
    let mut folders: HashSet<String> = HashSet::new();
    for entry in images {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        if obj.get("deleted").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        folders.insert(
            obj.get("partialPath")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        );
    }
    folders.len() as u64
}

fn non_negative_int(value: &Value) -> Option<u64> {
    let number = value.as_number()?;
    if let Some(int) = number.as_u64() {
        return Some(int);
    }
    let float = number.as_f64()?;
    if float.is_finite() && float >= 0.0 && float.fract() == 0.0 {
        Some(float as u64)
    } else {
        None
    }
}

/// General-table row for the thumbnail-cleanup notice: `Some(count)`
/// renders the number of generated media files core deleted,
/// `None` renders no row at all (absent notice, not zero).
fn screenshots_deleted_row(count: Option<u64>) -> Option<(String, String)> {
    count.map(|count| (t("statistics.screenshotsDeleted"), count.to_string()))
}

/// Screenshot settings for display, from `hub.screenshotSettings`
/// with the defaults `{height:288, fixed:false, n:5, clipSnippets:0,
/// clipHeight:144, clipSnippetLength:1}` filling missing or
/// non-numeric keys (a non-bool `fixed` likewise defaults to false).
pub(crate) fn screenshot_settings_view(hub: &Value) -> ScreenshotSettingsView {
    let settings = hub.get("screenshotSettings");
    let num = |key: &str, default: f64| {
        settings
            .and_then(|value| value.get(key))
            .and_then(Value::as_f64)
            .unwrap_or(default)
    };
    ScreenshotSettingsView {
        height: num("height", 288.0),
        fixed: settings
            .and_then(|value| value.get("fixed"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        n_per_video: num("n", 5.0),
        clip_snippets: num("clipSnippets", 0.0),
        clip_height: num("clipHeight", 144.0),
        clip_snippet_length: num("clipSnippetLength", 1.0),
    }
}

/// JS number-to-string for the settings values (`288`, not `288.0`):
/// integral values within the exact-integer range print as integers,
/// everything else uses Rust's shortest-round-trip float spelling
/// (same digits as JS for the magnitudes hub settings carry).
fn js_num(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_992.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// Thumbnails value cell: `"1本あたり {n}"` when fixed, else
/// `"{n} 分ごとに1枚"` (statistics template, Japanese fragments).
fn thumbs_value(settings: &ScreenshotSettingsView) -> String {
    let n = js_num(settings.n_per_video);
    if settings.fixed {
        t_args("statistics.thumbsFixed", &[("n", &n)])
    } else {
        t_args("statistics.thumbsInterval", &[("n", &n)])
    }
}

/// Clip-count value cell: `"1本あたり {clipSnippets}"` when clips
/// are extracted, else `"抽出しない"`.
fn clips_value(settings: &ScreenshotSettingsView) -> String {
    if settings.clip_snippets > 0.0 {
        t_args(
            "statistics.clipsPerVideo",
            &[("n", &js_num(settings.clip_snippets))],
        )
    } else {
        t("statistics.noExtraction")
    }
}

/// Read-only Statistics screen: hub heading + path, display-only
/// source-folder list, and the General / Extraction settings /
/// Video lengths / File sizes tables (Angular parity; folder
/// management stays in Settings). Label choices: the project's
/// Japanese `STATISTICS` translations (`i18n/ja.json`) throughout —
/// which also carry the shell's `長さ`/`サイズ` precedents from
/// `home.rs` (`動画の長さ`, `ファイルサイズ`) — with two documented
/// exceptions: the extraction heading uses `抽出設定` (the ja
/// `settings` string `プレビュー` would mislabel clip extraction),
/// and the value fragments follow the brief-pinned Japanese forms
/// (`1本あたり ...`, `... 分ごとに1枚`, `抽出しない`, `... 秒`). The
/// watch marker reuses `settings.rs`'s
/// `(監視中)` text, shown only when `watch` is true. With no hub
/// open, an empty-state line (settings.rs's wording) renders.
/// `screenshots_deleted` is the last thumbnail-cleanup count from
/// core (None = no notice); the App owns its lifetime.
#[component]
pub fn StatisticsView(
    hub_object: Signal<Option<Value>>,
    hub_path: Signal<String>,
    screenshots_deleted: Signal<Option<u64>>,
) -> Element {
    let hub_now = hub_object.read().clone();
    let path_now = hub_path.read().clone();
    let screenshots_deleted_now = *screenshots_deleted.read();
    let Some(hub) = hub_now.as_ref() else {
        return rsx! {
            div {
                style: "text-align: center;",
                p { {t("statistics.noHubOpen")} }
            }
        };
    };

    let hub_name = hub
        .get("hubName")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let images_value = hub.get("images").cloned().unwrap_or(Value::Null);
    let stats = compute_hub_stats(&images_value);
    let folders = num_of_folders(hub);
    let settings_view = screenshot_settings_view(hub);
    let source_folders = crate::settings::input_dir_rows(hub);

    let general_rows: Vec<(String, String)> = {
        let mut rows = vec![
            (t("statistics.folderCount"), folders.to_string()),
            (t("statistics.fileCount"), stats.file_count.to_string()),
        ];
        // Thumbnail-cleanup notice from core: Some only until the
        // user has seen it or the hub changes (the App owns that
        // lifetime), so None adds no row at all.
        if let Some(row) = screenshots_deleted_row(screenshots_deleted_now) {
            rows.push(row);
        }
        rows
    };
    let mut extraction_rows: Vec<(String, String)> = vec![
        (
            t("statistics.previewImageSize"),
            format!("{}px", js_num(settings_view.height)),
        ),
        (t("statistics.thumbnailCount"), thumbs_value(&settings_view)),
    ];
    if settings_view.clip_snippets > 0.0 {
        extraction_rows.push((
            t("statistics.clipSize"),
            format!("{}px", js_num(settings_view.clip_height)),
        ));
    }
    extraction_rows.push((t("statistics.clipCount"), clips_value(&settings_view)));
    if settings_view.clip_snippets > 0.0 {
        extraction_rows.push((
            t("statistics.clipLength"),
            t_args(
                "statistics.seconds",
                &[("n", &js_num(settings_view.clip_snippet_length))],
            ),
        ));
    }

    // Empty hub: every length/size cell is `-` (recorded deviation
    // from Angular's NaN/0 artifacts); otherwise folder-format
    // lengths and Windows-MB sizes — totals/averages included.
    let (length_rows, size_rows): (Vec<(String, String)>, Vec<(String, String)>) =
        if stats.file_count == 0 {
            (
                vec![
                    (t("statistics.shortest"), "-".to_string()),
                    (t("statistics.longest"), "-".to_string()),
                    (t("statistics.total"), "-".to_string()),
                    (t("statistics.average"), "-".to_string()),
                ],
                vec![
                    (t("statistics.minimum"), "-".to_string()),
                    (t("statistics.maximum"), "-".to_string()),
                    (t("statistics.total"), "-".to_string()),
                    (t("statistics.average"), "-".to_string()),
                ],
            )
        } else {
            (
                vec![
                    (
                        t("statistics.shortest"),
                        format_length_folder(stats.duration_min.unwrap_or(0.0)),
                    ),
                    (
                        t("statistics.longest"),
                        format_length_folder(stats.duration_max.unwrap_or(0.0)),
                    ),
                    (t("statistics.total"), format_length_folder(stats.duration_total)),
                    (t("statistics.average"), format_length_folder(stats.duration_avg)),
                ],
                vec![
                    (
                        t("statistics.minimum"),
                        format_file_size_mb(stats.size_min.unwrap_or(0)),
                    ),
                    (
                        t("statistics.maximum"),
                        format_file_size_mb(stats.size_max.unwrap_or(0)),
                    ),
                    (t("statistics.total"), format_file_size_mb(stats.size_total)),
                    (t("statistics.average"), format_file_size_mb(stats.size_avg)),
                ],
            )
        };

    rsx! {
        div { class: "screen",
            h2 { "{hub_name}" }
            p { class: "meta", "{path_now}" }
            div { class: "section",
                h3 { {t("statistics.videoFolderLocations")} }
                for (_index, path, watch) in source_folders {
                    div {
                        span { "{path}" }
                        if watch {
                            span { {format!(" {}", t("statistics.watching"))} }
                        }
                    }
                }
            }
            div { class: "stat-grid",
                table { class: "stat-table",
                    tr { td { colspan: "2", class: "stat-heading", strong { {t("statistics.general")} } } }
                    for (label, value) in general_rows {
                        tr {
                            td { "{label}" }
                            td { "{value}" }
                        }
                    }
                    tr { td { colspan: "2", class: "stat-heading", strong { {t("statistics.extraction")} } } }
                    for (label, value) in extraction_rows {
                        tr {
                            td { "{label}" }
                            td { "{value}" }
                        }
                    }
                }
                table { class: "stat-table",
                    tr { td { colspan: "2", class: "stat-heading", strong { {t("statistics.videoLength")} } } }
                    for (label, value) in length_rows {
                        tr {
                            td { "{label}" }
                            td { "{value}" }
                        }
                    }
                    tr { td { colspan: "2", class: "stat-heading", strong { {t("statistics.fileSize")} } } }
                    for (label, value) in size_rows {
                        tr {
                            td { "{label}" }
                            td { "{value}" }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn compute_hub_stats_basic_min_max_total_avg() {
        let images = json!([
            {"duration": 60, "fileSize": 1048576},
            {"duration": 120, "fileSize": 2097152},
            {"duration": 180, "fileSize": 3145728},
        ]);
        let stats = compute_hub_stats(&images);
        assert_eq!(stats.file_count, 3);
        assert_eq!(stats.duration_min, Some(60.0));
        assert_eq!(stats.duration_max, Some(180.0));
        assert_eq!(stats.duration_total, 360.0);
        assert_eq!(stats.duration_avg, 120.0);
        assert_eq!(stats.size_min, Some(1048576));
        assert_eq!(stats.size_max, Some(3145728));
        assert_eq!(stats.size_total, 6291456);
        assert_eq!(stats.size_avg, 2097152);
    }

    #[test]
    fn compute_hub_stats_avg_rounds_half_up() {
        // (295 + 296) / 2 = 295.5 -> round -> 296 (brief's example).
        let images = json!([
            {"duration": 295, "fileSize": 1},
            {"duration": 296, "fileSize": 2},
        ]);
        let stats = compute_hub_stats(&images);
        assert_eq!(stats.duration_avg, 296.0);
        // (1 + 2) / 2 = 1.5 -> round -> 2.
        assert_eq!(stats.size_avg, 2);
    }

    #[test]
    fn compute_hub_stats_skips_deleted_and_non_objects() {
        let images = json!([
            {"duration": 30, "fileSize": 100},
            {"duration": 9999, "fileSize": 9999, "deleted": true},
            "garbage",
            42,
            null,
            {"fileSize": 200},
            {},
            {"duration": "bad", "fileSize": "bad", "deleted": false},
        ]);
        let stats = compute_hub_stats(&images);
        // Object entries that are not deleted count, including {} and
        // the missing/non-numeric-field entries (values count as 0).
        assert_eq!(stats.file_count, 4);
        assert_eq!(stats.duration_min, Some(0.0));
        assert_eq!(stats.duration_max, Some(30.0));
        assert_eq!(stats.duration_total, 30.0);
        assert_eq!(stats.duration_avg, 8.0); // 30/4 = 7.5 -> 8
        assert_eq!(stats.size_min, Some(0));
        assert_eq!(stats.size_max, Some(200));
        assert_eq!(stats.size_total, 300);
        assert_eq!(stats.size_avg, 75);
    }

    #[test]
    fn compute_hub_stats_empty_and_non_array() {
        for images in [json!([]), json!(null), json!({}), json!("nope")] {
            let stats = compute_hub_stats(&images);
            assert_eq!(stats.file_count, 0);
            assert_eq!(stats.duration_min, None);
            assert_eq!(stats.duration_max, None);
            assert_eq!(stats.size_min, None);
            assert_eq!(stats.size_max, None);
            assert_eq!(stats.duration_total, 0.0);
            assert_eq!(stats.duration_avg, 0.0);
            assert_eq!(stats.size_total, 0);
            assert_eq!(stats.size_avg, 0);
        }
    }

    #[test]
    fn compute_hub_stats_counts_photo_entries() {
        // No `kind` filtering (Angular parity): photos count.
        let images = json!([
            {"kind": "photo", "duration": 10, "fileSize": 10},
            {"kind": "video", "duration": 20, "fileSize": 30},
        ]);
        let stats = compute_hub_stats(&images);
        assert_eq!(stats.file_count, 2);
        assert_eq!(stats.duration_total, 30.0);
        assert_eq!(stats.size_total, 40);
    }

    #[test]
    fn format_length_folder_thresholds() {
        // Copied from length.pipe.ts 'folder' branch: d>3 => "+ days",
        // h>24 => "hr", h!=0 => "hr ... min", m!=0 => "min", else "<1 min".
        assert_eq!(format_length_folder(0.0), "<1 min");
        assert_eq!(format_length_folder(59.0), "<1 min");
        assert_eq!(format_length_folder(59.9), "<1 min");
        assert_eq!(format_length_folder(60.0), "1 min");
        assert_eq!(format_length_folder(3599.0), "59 min");
        assert_eq!(format_length_folder(3600.0), "1 hr 00 min");
        assert_eq!(format_length_folder(3660.0), "1 hr 01 min");
        assert_eq!(format_length_folder(3661.7), "1 hr 01 min");
        assert_eq!(format_length_folder(86399.0), "23 hr 59 min");
        assert_eq!(format_length_folder(86400.0), "24 hr 00 min");
        assert_eq!(format_length_folder(89999.0), "24 hr 59 min");
        assert_eq!(format_length_folder(90000.0), "25 hr");
        assert_eq!(format_length_folder(172800.0), "48 hr");
        assert_eq!(format_length_folder(259200.0), "72 hr");
        assert_eq!(format_length_folder(345600.0), "4+ days");
        assert_eq!(format_length_folder(864000.0), "10+ days");
    }

    #[test]
    fn format_length_folder_fractional_and_infinite() {
        assert_eq!(format_length_folder(60.9), "1 min");
        // length.pipe.ts early return: Infinity -> 'every' (any mode).
        assert_eq!(format_length_folder(f64::INFINITY), "every");
    }

    #[test]
    fn format_file_size_mb_thresholds() {
        // Windows branch of file-size.pipe.ts (base 1,048,576):
        // rounded = Math.round(bytes/1048576); >999000 TB, >999 GB, else MB.
        const MIB: u64 = 1_048_576;
        assert_eq!(format_file_size_mb(0), "0 MB");
        assert_eq!(format_file_size_mb(1), "0 MB");
        assert_eq!(format_file_size_mb(MIB / 2 - 1), "0 MB");
        assert_eq!(format_file_size_mb(MIB / 2), "1 MB");
        assert_eq!(format_file_size_mb(MIB), "1 MB");
        assert_eq!(format_file_size_mb(3 * MIB / 2), "2 MB");
        assert_eq!(format_file_size_mb(999 * MIB), "999 MB");
        assert_eq!(format_file_size_mb(1000 * MIB), "1.0 GB");
        assert_eq!(format_file_size_mb(1024 * MIB), "1.0 GB");
        // 1280/1024 = 1.25 exactly; JS toFixed(1) rounds half up -> 1.3.
        assert_eq!(format_file_size_mb(1280 * MIB), "1.3 GB");
        assert_eq!(format_file_size_mb(1536 * MIB), "1.5 GB");
        assert_eq!(format_file_size_mb(999_000 * MIB), "975.6 GB");
        assert_eq!(format_file_size_mb(999_001 * MIB), "1.0 TB");
        assert_eq!(format_file_size_mb(1_048_576 * MIB), "1.0 TB");
        assert_eq!(format_file_size_mb(1_572_864 * MIB), "1.5 TB");
    }

    #[test]
    fn num_of_folders_prefers_field_then_distinct_partial_paths() {
        // Valid stored field wins, even 0 and even over distinct paths.
        assert_eq!(
            num_of_folders(&json!({"numOfFolders": 3, "images": [{"partialPath": "a"}]})),
            3
        );
        assert_eq!(
            num_of_folders(&json!({"numOfFolders": 0, "images": [{"partialPath": "a"}]})),
            0
        );
        // Missing field: distinct partialPath over non-deleted images.
        assert_eq!(
            num_of_folders(&json!({"images": [
                {"partialPath": "a"},
                {"partialPath": "a"},
                {"partialPath": "b"},
                {"partialPath": "c", "deleted": true},
                {"partialPath": "b"},
            ]})),
            2
        );
        // Missing partialPath counts as the "" folder (core string_field).
        assert_eq!(
            num_of_folders(&json!({"images": [{}, {"partialPath": "a"}]})),
            2
        );
        // Invalid fields fall back.
        for bad in [json!(-1), json!(2.5), json!("3"), json!(null)] {
            let hub = json!({"numOfFolders": bad, "images": [{"partialPath": "x"}, {"partialPath": "y"}]});
            assert_eq!(num_of_folders(&hub), 2);
        }
        // No usable images -> 0.
        assert_eq!(num_of_folders(&json!({})), 0);
        assert_eq!(num_of_folders(&json!({"images": "nope"})), 0);
        assert_eq!(num_of_folders(&json!(null)), 0);
    }

    #[test]
    fn screenshot_settings_view_defaults_fill() {
        let expected = ScreenshotSettingsView {
            height: 288.0,
            fixed: false,
            n_per_video: 5.0,
            clip_snippets: 0.0,
            clip_height: 144.0,
            clip_snippet_length: 1.0,
        };
        assert_eq!(screenshot_settings_view(&json!({})), expected);
        assert_eq!(
            screenshot_settings_view(&json!({"screenshotSettings": null})),
            expected
        );
        assert_eq!(
            screenshot_settings_view(&json!({"screenshotSettings": "nope"})),
            expected
        );
    }

    #[test]
    fn screenshot_settings_view_partial_and_non_numeric() {
        let view = screenshot_settings_view(&json!({
            "screenshotSettings": {"height": 720, "clipSnippets": 3}
        }));
        assert_eq!(view.height, 720.0);
        assert!(!view.fixed);
        assert_eq!(view.n_per_video, 5.0);
        assert_eq!(view.clip_snippets, 3.0);
        assert_eq!(view.clip_height, 144.0);
        assert_eq!(view.clip_snippet_length, 1.0);

        let view = screenshot_settings_view(&json!({
            "screenshotSettings": {
                "height": "720", "fixed": true, "n": 10,
                "clipSnippets": null, "clipHeight": 240, "clipSnippetLength": 2.5
            }
        }));
        assert_eq!(view.height, 288.0);
        assert!(view.fixed);
        assert_eq!(view.n_per_video, 10.0);
        assert_eq!(view.clip_snippets, 0.0);
        assert_eq!(view.clip_height, 240.0);
        assert_eq!(view.clip_snippet_length, 2.5);
    }

    #[test]
    fn thumbs_and_clips_value_conditionals() {
        let base = ScreenshotSettingsView {
            height: 288.0,
            fixed: true,
            n_per_video: 5.0,
            clip_snippets: 0.0,
            clip_height: 144.0,
            clip_snippet_length: 1.0,
        };
        assert_eq!(thumbs_value(&base), "1本あたり 5");
        let variable = ScreenshotSettingsView {
            fixed: false,
            n_per_video: 2.5,
            ..base.clone()
        };
        assert_eq!(thumbs_value(&variable), "2.5 分ごとに1枚");
        assert_eq!(clips_value(&base), "抽出しない");
        let clips = ScreenshotSettingsView {
            clip_snippets: 3.0,
            ..base.clone()
        };
        assert_eq!(clips_value(&clips), "1本あたり 3");
    }

    #[test]
    fn js_num_renders_integers_without_decimal() {
        assert_eq!(js_num(288.0), "288");
        assert_eq!(js_num(5.0), "5");
        assert_eq!(js_num(2.5), "2.5");
        assert_eq!(js_num(0.0), "0");
    }

    #[test]
    fn screenshots_deleted_row_only_for_some() {
        assert_eq!(screenshots_deleted_row(None), None);
        assert_eq!(
            screenshots_deleted_row(Some(0)),
            Some(("削除されたスクリーンショット".to_string(), "0".to_string()))
        );
        assert_eq!(
            screenshots_deleted_row(Some(42)),
            Some(("削除されたスクリーンショット".to_string(), "42".to_string()))
        );
    }
}
