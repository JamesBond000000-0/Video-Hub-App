//! Read-only Statistics screen (Phase 3 Slice 4): renders the
//! pure aggregation from `vha_core::statistics` (via the
//! `crate::statistics` shim). The i18n-coupled row helpers that
//! build localized value cells live here with the component;
//! the aggregation itself moved to core in Task 21.

use dioxus::prelude::*;
use serde_json::Value;

use crate::i18n::{t, t_args};
use crate::statistics::{
    compute_hub_stats, format_file_size_mb, format_length_folder, js_num, num_of_folders,
    screenshot_settings_view, ScreenshotSettingsView,
};

/// General-table row for the thumbnail-cleanup notice: `Some(count)`
/// renders the number of generated media files core deleted,
/// `None` renders no row at all (absent notice, not zero).
fn screenshots_deleted_row(count: Option<u64>) -> Option<(String, String)> {
    count.map(|count| (t("statistics.screenshotsDeleted"), count.to_string()))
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
                    (
                        t("statistics.total"),
                        format_length_folder(stats.duration_total),
                    ),
                    (
                        t("statistics.average"),
                        format_length_folder(stats.duration_avg),
                    ),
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
