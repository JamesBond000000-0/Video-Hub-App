//! Grid tiles: the mapped `GridItem`, its builder and the synthetic
//! folder/up tiles and files rows.

use dioxus::prelude::*;
use serde_json::Value;

use crate::i18n::{t, t_args};
use crate::protocol::media_url;
use crate::query::{FolderItem, format_folder_count};
use crate::statistics::{format_file_size_mb, format_length_folder};

use super::{ViewMode, format_duration, format_file_size};
use super::grid::{FILES_ROW_H, thumbnail_image_width};

/// One hub image mapped for display. `index` is the position in the
/// hub object's `images` array (used for open/increment mapping).
#[derive(Clone, Debug, PartialEq)]
pub struct GridItem {
    pub index: usize,
    pub hash: String,
    pub file_name: String,
    pub clean_name: String,
    pub partial_path: String,
    pub input_source: u64,
    pub duration: f64,
    pub screens: u64,
    /// Element `defaultScreen` thumb index (integral, >= 0; anything
    /// else/absent ⇒ `None`). Drives the hover-start scrub fraction
    /// and the Ctrl+Shift+click toggle read (Slice 9, Task 2).
    pub default_screen: Option<u64>,
    pub width: u64,
    pub height: u64,
    pub stars: f64,
    /// Element `bitrate` (missing/non-number ⇒ 0.0; Phase 3 Slice 9
    /// Task 1 mapping for the Task 3 meta-row visibility rows).
    pub bitrate: f64,
    pub times_played: u64,
    pub file_size: u64,
    pub last_played: u64,
    pub tags: Vec<String>,
    /// `kind == "photo"` (string compare; absent/other/non-string
    /// ⇒ false). Photos open the viewer, never the video player.
    pub is_photo: bool,
    pub birthtime: f64,
    pub mtime: f64,
    pub fps: f64,
    pub playlist: Option<f64>,
    pub year: Option<i64>,
    pub res_bucket: f64,
    pub notes: String,
    /// Hub-inserted display strings (`durationDisplay` /
    /// `fileSizeDisplay` / `resolution` JSON keys, core-inserted
    /// on load); missing or non-string ⇒ `""`.
    pub duration_display: String,
    pub file_size_display: String,
    pub resolution: String,
}

fn str_field(obj: &serde_json::Map<String, Value>, key: &str) -> String {
    obj.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn num_field(obj: &serde_json::Map<String, Value>, key: &str) -> f64 {
    obj.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn source_field(obj: &serde_json::Map<String, Value>) -> u64 {
    match obj.get("inputSource") {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// Map the hub object's `images` array to grid items, preserving hub
/// order. Tolerates missing fields (defaults). `deleted == true`
/// items are filtered here (core `hub::load` keeps them; `hub::save`
/// drops them). Items without a hash cannot resolve media and are
/// skipped.
pub fn map_images(hub_object: &Value) -> Vec<GridItem> {
    let Some(images) = hub_object.get("images").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for (index, image) in images.iter().enumerate() {
        let Some(obj) = image.as_object() else { continue };
        if obj.get("deleted").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let hash = str_field(obj, "hash");
        if hash.is_empty() {
            continue;
        }
        let tags = obj
            .get("tags")
            .and_then(Value::as_array)
            .map(|tags| {
                tags.iter()
                    .filter_map(|tag| {
                        tag.as_str().map(str::to_string).or_else(|| {
                            tag.get("name")
                                .or_else(|| tag.get("tag"))
                                .and_then(Value::as_str)
                                .map(str::to_string)
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        items.push(GridItem {
            index,
            hash,
            file_name: str_field(obj, "fileName"),
            clean_name: str_field(obj, "cleanName"),
            partial_path: str_field(obj, "partialPath"),
            input_source: source_field(obj),
            duration: num_field(obj, "duration"),
            screens: num_field(obj, "screens") as u64,
            default_screen: obj
                .get("defaultScreen")
                .and_then(Value::as_f64)
                .filter(|value| value.is_finite() && value.fract() == 0.0 && *value >= 0.0)
                .map(|value| value as u64),
            width: num_field(obj, "width") as u64,
            height: num_field(obj, "height") as u64,
            stars: num_field(obj, "stars"),
            bitrate: num_field(obj, "bitrate"),
            times_played: num_field(obj, "timesPlayed") as u64,
            file_size: num_field(obj, "fileSize") as u64,
            last_played: num_field(obj, "lastPlayed") as u64,
            tags,
            is_photo: obj.get("kind").and_then(Value::as_str) == Some("photo"),
            birthtime: num_field(obj, "birthtime"),
            mtime: num_field(obj, "mtime"),
            fps: num_field(obj, "fps"),
            playlist: obj.get("playlist").and_then(Value::as_f64),
            year: obj.get("year").and_then(Value::as_f64).and_then(|value| {
                if value.is_finite()
                    && value.fract() == 0.0
                    && value >= i64::MIN as f64
                    && value <= i64::MAX as f64
                {
                    Some(value as i64)
                } else {
                    None
                }
            }),
            res_bucket: num_field(obj, "resBucket"),
            notes: str_field(obj, "notes"),
            duration_display: str_field(obj, "durationDisplay"),
            file_size_display: str_field(obj, "fileSizeDisplay"),
            resolution: str_field(obj, "resolution"),
        });
    }
    items
}

/// Positions in the hub `images` array whose element is an object
/// with `kind == "photo"` and `deleted != true`, in array order.
/// `images` is the array value itself (`hub["images"]`), not the
/// hub object. Non-array input yields no positions; non-object
/// elements are skipped. Consumed by the photo viewer (Task 2)
/// for prev/next navigation over all hub photos in master order.
pub(crate) fn photo_indices(images: &Value) -> Vec<usize> {
    let Some(images) = images.as_array() else {
        return Vec::new();
    };
    images
        .iter()
        .enumerate()
        .filter_map(|(index, image)| {
            let obj = image.as_object()?;
            let is_photo = obj.get("kind").and_then(Value::as_str) == Some("photo");
            let deleted = obj.get("deleted").and_then(Value::as_bool) == Some(true);
            if is_photo && !deleted {
                Some(index)
            } else {
                None
            }
        })
        .collect()
}

/// Details-pane duration row visibility: photos carry no duration
/// (core stores 0), so the row — which would read `0:00` — is
/// hidden for them and shown for videos.
pub(crate) fn show_duration_row(item: &GridItem) -> bool {
    !item.is_photo
}

/// Files-view file-row labels (Phase 3 Slice 8, Task 3; Angular
/// `file.component.html`): the hub-inserted display strings win
/// when present (`resolution` / `fileSizeDisplay` /
/// `durationDisplay`, core-inserted on load — Task 1), otherwise
/// the shell derives them (`{width}×{height}`, [`format_file_size`],
/// [`format_duration`]) without changing the details-pane
/// formatting. The size label carries the Angular parentheses.
pub(crate) fn file_row_resolution(item: &GridItem) -> String {
    if !item.resolution.is_empty() {
        item.resolution.clone()
    } else {
        format!("{}×{}", item.width, item.height)
    }
}

pub(crate) fn file_row_size_label(item: &GridItem) -> String {
    if !item.file_size_display.is_empty() {
        format!("({})", item.file_size_display)
    } else {
        format!("({})", format_file_size(item.file_size))
    }
}

pub(crate) fn file_row_duration_label(item: &GridItem) -> String {
    if !item.duration_display.is_empty() {
        item.duration_display.clone()
    } else {
        format_duration(item.duration)
    }
}

/// Files-view heart (`♥`): lit exactly at the favorite rating,
/// mirroring Angular's `video.stars === 5.5` heart-lit class (the
/// details pane's `>= 5.5` text reads the same for every rating
/// the hub can store).
pub(crate) fn file_row_is_favorite(item: &GridItem) -> bool {
    item.stars == 5.5
}

/// Files-view folder-row aggregate labels: total size through the
/// statistics `fileSizePipe` port and total duration through the
/// `lengthPipe:'folder'` port (exactly the Angular folder row).
fn folder_files_size_label(folder: &FolderItem) -> String {
    format_file_size_mb(folder.total_size)
}

fn folder_files_duration_label(folder: &FolderItem) -> String {
    format_length_folder(folder.total_duration)
}

/// Synthetic folder tile (Slice 8, Task 2), same 240px tile
/// geometry as file tiles so the fixed-row virtualizer treats it
/// as an ordinary grid cell. Navigation-only: the click sets the
/// App-owned `folder_path` to the folder's partial path and resets
/// the virtualizer scroll (`first_row` Signal — the existing
/// scroll-reset mechanism). There are deliberately NO
/// double-click / right-click handlers, and the click navigates
/// even in batch mode (folder rows are never selectable/batch
/// targets; Angular's batch check lives in the video click path
/// only). Scroll-memory restoration on folder navigation
/// (Angular `scrollAppropriately`) is NOT implemented — recorded
/// deviation: navigation always lands at the top.
#[component]
pub(super) fn FolderTile(
    folder: FolderItem,
    mode: ViewMode,
    media_epoch: u64,
    folder_path: Signal<String>,
    first_row: Signal<usize>,
    reduced_motion_on: bool,
    /// Current tile width (the `makeLarger`/`makeSmaller` zoom
    /// Signal): the preview box follows it so folder cells keep the
    /// same geometry as file tiles.
    tile_w: f64,
) -> Element {
    let mut folder_path = folder_path;
    let mut first_row = first_row;
    let target_path = folder.partial_path.clone();
    let target_path_key = target_path.clone();
    let folder_name_key = folder.name.clone();
    let count_badge = format_folder_count(folder.count);
    let duration_badge = format_duration(folder.total_duration);
    let size_badge = format_file_size(folder.total_size);
    let clips_title = format!("{} [{} files]", folder.name, folder.count);
    let preview_w = thumbnail_image_width(tile_w, false);
    rsx! {
        div {
            onclick: move |_| {
                folder_path.set(target_path.clone());
                first_row.set(0);
            },
            // Keyboard path (UI review HIGH, WCAG 2.1.1): Enter/Space
            // navigate exactly like the pointer click.
            tabindex: "0",
            role: "button",
            "aria-label": t_args("home.tiles.openFolder", &[("name", &folder_name_key)]),
            onkeydown: move |e: KeyboardEvent| {
                let activate = matches!(e.key(), Key::Enter)
                    || matches!(&e.key(), Key::Character(text) if text == " ");
                if activate {
                    e.prevent_default();
                    folder_path.set(target_path_key.clone());
                    first_row.set(0);
                }
            },
            class: "tile",
            div { style: "position: relative; width: {preview_w}px; height: 135px; background: var(--media-bg);",
                match mode {
                    ViewMode::Thumbnail => {
                        if folder.count == 1 {
                            if let Some(hash) = folder.preview_hashes.first() {
                                rsx! {
                                    img {
                                        key: "folder-thumb-{media_epoch}-{hash}",
                                        src: media_url("thumbnails", hash, "jpg"),
                                        style: "width: 100%; height: 135px; object-fit: cover; display: block;",
                                    }
                                }
                            } else {
                                rsx! {}
                            }
                        } else {
                            rsx! {
                                div { style: "display: grid; grid-template-columns: 1fr 1fr; grid-template-rows: 1fr 1fr; width: {preview_w}px; height: 135px;",
                                    for hash in folder.preview_hashes.iter().take(4) {
                                        img {
                                            key: "folder-thumb-{media_epoch}-{hash}",
                                            src: media_url("thumbnails", hash, "jpg"),
                                            style: "width: 100%; height: 100%; object-fit: cover; display: block; min-width: 0;",
                                        }
                                    }
                                }
                            }
                        }
                    }
                    ViewMode::Clips => rsx! {
                        div { style: "display: grid; grid-template-columns: 1fr 1fr; grid-template-rows: 1fr 1fr; width: {preview_w}px; height: 135px;",
                            for hash in folder.preview_hashes.iter().take(4) {
                                // Reduced motion (UI review HIGH, 2.2.2):
                                // autoplaying looped clips are motion the
                                // user asked to reduce; the poster stands in.
                                if reduced_motion_on {
                                    img {
                                        key: "folder-clip-still-{media_epoch}-{hash}",
                                        src: media_url("thumbnails", hash, "jpg"),
                                        style: "width: 100%; height: 100%; object-fit: cover; display: block; min-width: 0;",
                                    }
                                } else {
                                    video {
                                        key: "folder-clip-{media_epoch}-{hash}",
                                        src: media_url("clips", hash, "mp4"),
                                        poster: media_url("thumbnails", hash, "jpg"),
                                        autoplay: true,
                                        muted: true,
                                        loop: true,
                                        playsinline: true,
                                        style: "width: 100%; height: 100%; object-fit: cover; display: block; min-width: 0;",
                                    }
                                }
                            }
                        }
                    },
                    // Unreachable: the folder stage never runs in
                    // Filmstrip, Full, or Details/Details2, and
                    // Files mode renders `FolderFilesRow` instead
                    // of this tile. Kept as a name-only fallback so
                    // the match stays exhaustive if that ever
                    // changes.
                    ViewMode::Filmstrip | ViewMode::Files | ViewMode::Full | ViewMode::Details
                    | ViewMode::Details2 => rsx! {
                        div { style: "height: 135px; display: flex; align-items: center; justify-content: center; color: white;",
                            "{folder.name}"
                        }
                    },
                }
                if mode == ViewMode::Thumbnail {
                    span { style: "position: absolute; top: 6px; right: 6px; background: rgba(0,0,0,0.65); color: white; padding: 2px 6px; border-radius: 10px; font-size: 12px;", "{count_badge}" }
                }
            }
            match mode {
                ViewMode::Thumbnail => rsx! {
                    p { class: "tile-caption", style: "margin: 4px 0 0 0;", "{folder.name}" }
                    p { class: "meta", style: "margin: 2px 0 0 0; font-size: var(--fs-xs);", "{duration_badge} · {size_badge}" }
                },
                ViewMode::Clips => rsx! {
                    p { class: "tile-caption", style: "margin: 4px 0 0 0;", "{clips_title}" }
                },
                ViewMode::Filmstrip | ViewMode::Files | ViewMode::Full | ViewMode::Details
                | ViewMode::Details2 => rsx! {
                    p { class: "tile-caption", style: "margin: 4px 0 0 0;", "{folder.name}" }
                },
            }
        }
    }
}

/// `*UP*` navigation tile (Slice 8, Task 2), same tile geometry.
/// The shell has no icon font, so Angular's chevron icon renders
/// as the text glyph `⌃` with a `..` label (recorded deviation).
/// Click sets `folder_path` to the parent path and resets scroll
/// (same recorded scroll-memory deviation as `FolderTile`).
#[component]
pub(super) fn UpTile(
    parent_path: String,
    folder_path: Signal<String>,
    first_row: Signal<usize>,
) -> Element {
    let mut folder_path = folder_path;
    let mut first_row = first_row;
    let target_path = parent_path.clone();
    let target_path_key = target_path.clone();
    rsx! {
        div {
            onclick: move |_| {
                folder_path.set(target_path.clone());
                first_row.set(0);
            },
            // Keyboard path (UI review HIGH, WCAG 2.1.1): Enter/Space
            // navigate exactly like the pointer click.
            tabindex: "0",
            role: "button",
            "aria-label": t("home.tiles.up"),
            onkeydown: move |e: KeyboardEvent| {
                let activate = matches!(e.key(), Key::Enter)
                    || matches!(&e.key(), Key::Character(text) if text == " ");
                if activate {
                    e.prevent_default();
                    folder_path.set(target_path_key.clone());
                    first_row.set(0);
                }
            },
            class: "tile",
            div { style: "height: 135px; display: flex; align-items: center; justify-content: center; background: var(--surface-2);",
                span { class: "up-glyph", "⌃" }
            }
            p { class: "tile-caption", style: "margin: 4px 0 0 0; text-align: center;", ".." }
        }
    }
}

/// Synthetic folder row in Files view (Slice 8, Task 3; Angular
/// `file.component.html` folder block): a text-glyph marker
/// (`▸` — the shell has no icon font, so no `📁`), the file
/// count, the folder name, the total size (`fileSizePipe` port)
/// and the total duration (`lengthPipe:'folder'` port). Single
/// short text row at `FILES_ROW_H`. Navigation-only, exactly like
/// `FolderTile`: the click sets `folder_path` and resets scroll,
/// with no double-click/right-click handlers and no batch
/// targeting (the folder stage already excludes synthetics from
/// selection).
#[component]
pub(super) fn FolderFilesRow(
    folder: FolderItem,
    folder_path: Signal<String>,
    first_row: Signal<usize>,
) -> Element {
    let mut folder_path = folder_path;
    let mut first_row = first_row;
    let target_path = folder.partial_path.clone();
    let target_path_key = target_path.clone();
    let folder_name_key = folder.name.clone();
    let count_label = format_folder_count(folder.count);
    let size_label = folder_files_size_label(&folder);
    let duration_label = folder_files_duration_label(&folder);
    rsx! {
        div {
            onclick: move |_| {
                folder_path.set(target_path.clone());
                first_row.set(0);
            },
            // Keyboard path (UI review HIGH, WCAG 2.1.1): Enter/Space
            // navigate exactly like the pointer click.
            tabindex: "0",
            role: "button",
            "aria-label": t_args("home.tiles.openFolder", &[("name", &folder_name_key)]),
            onkeydown: move |e: KeyboardEvent| {
                let activate = matches!(e.key(), Key::Enter)
                    || matches!(&e.key(), Key::Character(text) if text == " ");
                if activate {
                    e.prevent_default();
                    folder_path.set(target_path_key.clone());
                    first_row.set(0);
                }
            },
            class: "tile",
            style: format!("display:flex; align-items:baseline; gap:var(--sp-4); overflow:hidden; white-space:nowrap; font-size:var(--fs-sm); width:100%; height:{FILES_ROW_H}px;"),
            span { style: "flex: none;", "▸" }
            span { class: "meta-mono", style: "flex: none;", "{count_label}" }
            span { class: "tile-caption", style: "flex: 1; min-width: 0;", "{folder.name}" }
            span { class: "meta-mono", style: "flex: none;", "{size_label}" }
            span { class: "meta-mono", style: "flex: none;", "{duration_label}" }
        }
    }
}

/// `*UP*` row in Files view (Slice 8, Task 3): chevron only (the
/// same `⌃` text glyph as `UpTile` — no `..` label in the text
/// row). Click sets `folder_path` to the parent path and resets
/// scroll (same recorded scroll-memory deviation as `UpTile`).
#[component]
pub(super) fn UpFilesRow(
    parent_path: String,
    folder_path: Signal<String>,
    first_row: Signal<usize>,
) -> Element {
    let mut folder_path = folder_path;
    let mut first_row = first_row;
    let target_path = parent_path.clone();
    let target_path_key = target_path.clone();
    rsx! {
        div {
            onclick: move |_| {
                folder_path.set(target_path.clone());
                first_row.set(0);
            },
            // Keyboard path (UI review HIGH, WCAG 2.1.1): Enter/Space
            // navigate exactly like the pointer click.
            tabindex: "0",
            role: "button",
            "aria-label": t("home.tiles.up"),
            onkeydown: move |e: KeyboardEvent| {
                let activate = matches!(e.key(), Key::Enter)
                    || matches!(&e.key(), Key::Character(text) if text == " ");
                if activate {
                    e.prevent_default();
                    folder_path.set(target_path_key.clone());
                    first_row.set(0);
                }
            },
            class: "tile",
            style: format!("display:flex; align-items:center; font-size:var(--fs-sm); width:100%; height:{FILES_ROW_H}px;"),
            span { "⌃" }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::sample_hub;
    use serde_json::json;

    #[test]
    fn map_images_filters_deleted_and_hashless_and_defaults_missing_fields() {
        let items = map_images(&sample_hub());
        assert_eq!(items.len(), 2);
        let first = &items[0];
        assert_eq!(first.index, 0);
        assert_eq!(first.hash, "abc123");
        assert_eq!(first.clean_name, "Jeremy Song");
        assert_eq!(first.input_source, 0);
        assert_eq!(first.times_played, 3);
        assert_eq!(first.file_size, 52518988);
        assert_eq!(first.tags, vec!["music".to_string(), "live".to_string()]);
        let second = &items[1];
        assert_eq!(second.index, 3);
        assert_eq!(second.input_source, 1); // string source parsed
        assert_eq!(second.screens, 0); // missing -> default
        assert_eq!(second.width, 0);
        assert_eq!(second.stars, 0.0);
    }

    #[test]
    fn map_images_tolerates_non_object_hub_and_garbage_entries() {
        assert!(map_images(&json!(null)).is_empty());
        assert!(map_images(&json!({})).is_empty());
        let hub = json!({ "images": [42, "text", null, { "hash": "ok1" }] });
        let items = map_images(&hub);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].hash, "ok1");
        assert_eq!(items[0].index, 3);
    }

    #[test]
    fn map_images_maps_query_fields_and_defaults_missing_or_invalid() {
        let hub = json!({
            "images": [
                {
                    "hash": "h1", "fileName": "A.mp4",
                    "birthtime": 111.0, "mtime": 222.0, "fps": 29.97,
                    "playlist": 333.0, "year": 2020,
                    "resBucket": 1080.0, "notes": "hello notes"
                },
                {
                    "hash": "h2", "fileName": "B.mp4",
                    "year": 2020.5, "playlist": "soon", "notes": 42, "fps": "30"
                }
            ]
        });
        let items = map_images(&hub);
        assert_eq!(items.len(), 2);
        let first = &items[0];
        assert_eq!(first.birthtime, 111.0);
        assert_eq!(first.mtime, 222.0);
        assert_eq!(first.fps, 29.97);
        assert_eq!(first.playlist, Some(333.0));
        assert_eq!(first.year, Some(2020));
        assert_eq!(first.res_bucket, 1080.0);
        assert_eq!(first.notes, "hello notes");
        let second = &items[1];
        assert_eq!(second.birthtime, 0.0);
        assert_eq!(second.mtime, 0.0);
        assert_eq!(second.fps, 0.0); // non-number -> default
        assert_eq!(second.playlist, None); // non-number -> None
        assert_eq!(second.year, None); // non-integer -> None
        assert_eq!(second.res_bucket, 0.0);
        assert_eq!(second.notes, ""); // non-string -> empty
    }

    #[test]
    fn map_images_kind_mapping_photo_video_absent_nonstring() {
        let hub = json!({
            "images": [
                { "hash": "p1", "fileName": "a.jpg", "kind": "photo" },
                { "hash": "v1", "fileName": "b.mp4", "kind": "video" },
                { "hash": "a1", "fileName": "c.mp4" },
                { "hash": "n1", "fileName": "d.mp4", "kind": 42 },
                { "hash": "c1", "fileName": "e.jpg", "kind": "Photo" }
            ]
        });
        let items = map_images(&hub);
        assert_eq!(items.len(), 5);
        assert!(items[0].is_photo); // kind == "photo"
        assert!(!items[1].is_photo); // kind == "video"
        assert!(!items[2].is_photo); // kind absent
        assert!(!items[3].is_photo); // kind non-string
        assert!(!items[4].is_photo); // case-sensitive string compare
    }

    #[test]
    fn photo_indices_order_deleted_skip_nonobject_skip() {
        let images = json!([
            { "kind": "photo", "hash": "a" },
            { "kind": "video", "hash": "b" },
            42,
            { "kind": "photo", "deleted": true, "hash": "c" },
            { "kind": "photo", "deleted": false, "hash": "d" },
            { "hash": "e" },
            { "kind": 123 },
            "text",
            { "kind": "photo" }
        ]);
        // Array order; deleted photos and non-objects skipped; a
        // photo without a hash still counts (kind + !deleted only).
        assert_eq!(photo_indices(&images), vec![0, 4, 8]);
        // Non-array inputs yield no photos.
        assert!(photo_indices(&json!({ "hubName": "demo" })).is_empty());
        assert!(photo_indices(&Value::Null).is_empty());
        assert!(photo_indices(&json!([])).is_empty());
    }

    #[test]
    fn map_images_maps_display_strings_and_defaults_missing_or_nonstring() {
        let hub = json!({
            "images": [
                {
                    "hash": "h1", "fileName": "A.mp4",
                    "durationDisplay": "01:05", "fileSizeDisplay": "50mb",
                    "resolution": "1080"
                },
                { "hash": "h2", "fileName": "B.mp4" },
                {
                    "hash": "h3", "fileName": "C.mp4",
                    "durationDisplay": 65, "fileSizeDisplay": 50000,
                    "resolution": 1080
                }
            ]
        });
        let items = map_images(&hub);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].duration_display, "01:05");
        assert_eq!(items[0].file_size_display, "50mb");
        assert_eq!(items[0].resolution, "1080");
        // Absent keys default to "" (brief Task 1 mapping rule).
        assert_eq!(items[1].duration_display, "");
        assert_eq!(items[1].file_size_display, "");
        assert_eq!(items[1].resolution, "");
        // Non-string values also default to "".
        assert_eq!(items[2].duration_display, "");
        assert_eq!(items[2].file_size_display, "");
        assert_eq!(items[2].resolution, "");
    }

    #[test]
    fn duration_row_hidden_for_photos_only() {
        let hub = json!({
            "images": [
                { "hash": "p1", "fileName": "a.jpg", "kind": "photo" },
                { "hash": "v1", "fileName": "b.mp4", "kind": "video", "duration": 65.0 }
            ]
        });
        let items = map_images(&hub);
        assert!(!show_duration_row(&items[0])); // photo: no duration row
        assert!(show_duration_row(&items[1])); // video: duration row shown
    }

    #[test]
    fn files_file_row_labels_prefer_mapped_display_strings() {
        let hub = json!({
            "images": [
                {
                    "hash": "f1", "fileName": "A.mp4", "cleanName": "A",
                    "duration": 65.0, "width": 1920, "height": 1080,
                    "fileSize": 52518988, "stars": 5.5,
                    "durationDisplay": "1:05", "fileSizeDisplay": "50 MB",
                    "resolution": "1080p"
                }
            ]
        });
        let items = map_images(&hub);
        let item = &items[0];
        assert_eq!(file_row_resolution(item), "1080p");
        assert_eq!(file_row_size_label(item), "(50 MB)");
        assert_eq!(file_row_duration_label(item), "1:05");
        assert!(file_row_is_favorite(item));
    }

    #[test]
    fn files_file_row_labels_fall_back_when_display_strings_absent() {
        let hub = json!({
            "images": [
                {
                    "hash": "f2", "fileName": "B.mp4", "cleanName": "B",
                    "duration": 65.0, "width": 1920, "height": 1080,
                    "fileSize": 52518988, "stars": 0.5
                },
                {
                    "hash": "f3", "fileName": "C.mp4", "cleanName": "C",
                    "duration": 180.0, "width": 1280, "height": 720,
                    "fileSize": 1024, "stars": 5.0
                }
            ]
        });
        let items = map_images(&hub);
        let item = &items[0];
        assert_eq!(file_row_resolution(item), "1920×1080");
        assert_eq!(file_row_size_label(item), "(50.1 MiB)");
        assert_eq!(file_row_duration_label(item), "1:05");
        assert!(!file_row_is_favorite(item));
        // Only the exact favorite rating lights the heart.
        assert!(!file_row_is_favorite(&items[1]));
    }

    #[test]
    fn files_folder_row_labels_use_statistics_helpers() {
        let folder = FolderItem {
            name: "sub".to_string(),
            partial_path: "/sub".to_string(),
            count: 123_456,
            total_duration: 3660.0,
            total_size: 2 * 1024 * 1024,
            stars_avg: 0.0,
            times_played_max: 0.0,
            last_played_max: 0.0,
            mtime_max: 0.0,
            birthtime_min: 0.0,
            preview_hashes: Vec::new(),
        };
        // Count goes through `format_folder_count` (Nk), size
        // through `format_file_size_mb`, duration through
        // `format_length_folder` — the Angular folder row splits.
        assert_eq!(format_folder_count(folder.count), "123k");
        assert_eq!(folder_files_size_label(&folder), "2 MB");
        assert_eq!(folder_files_duration_label(&folder), "1 hr 01 min");
    }

    #[test]
    fn map_images_maps_bitrate_missing_and_non_number_default_zero() {
        let hub = json!({
            "images": [
                { "hash": "b1", "fileName": "A.mp4", "bitrate": 1234.5 },
                { "hash": "b2", "fileName": "B.mp4" },
                { "hash": "b3", "fileName": "C.mp4", "bitrate": "fast" }
            ]
        });
        let items = map_images(&hub);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].bitrate, 1234.5);
        assert_eq!(items[1].bitrate, 0.0); // missing ⇒ 0.0
        assert_eq!(items[2].bitrate, 0.0); // non-number ⇒ 0.0
    }
}

