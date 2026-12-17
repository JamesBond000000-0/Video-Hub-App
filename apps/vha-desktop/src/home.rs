//! Home screen (Phase 2 Task 4): hub item grid (Thumbnail /
//! Filmstrip / Clips / Files view modes, virtualized), search filter, and the
//! read-only details pane for the selected item.
//!
//! Data comes from the `final-object-returning` hub object stored in
//! app.rs. Media URLs are built ONLY via `protocol::media_url`
//! (`http://vha-media.<kind>/<hash>.<ext>`) — raw filesystem paths
//! never reach an img/video URL. The one exception is the details
//! pane's full-path text and the open call, which use
//! `full_path_for` (inputDirs base + partialPath + fileName through
//! core `hub::video_path`).
//!
//! Click semantics mirror the Angular default
//! (`doubleClickMode=on`, home.component.ts handleClick): single
//! click selects (details update), double click opens. The details
//! pane's Play button is the single-click accessible open path.
//!
//! Deferred (recorded in the Task 4 report): Full/Details2 views,
//! metadata editing, sorting UI. (Files view and folder synthetics
//! landed in Phase 3 Slice 8; Filmstrip-row hover pan scrub landed
//! in Phase 3 Slice 12 — its fraction divides the wrapper-relative
//! mouse x by the row width pushed by the wrapper's
//! ResizeObserver (fix wave; the awaited rect query is
//! unreachable here since `onmounted` is never delivered),
//! with the nominal fallback in `pan_fraction_from_x` only as
//! a transient guard.)

use std::path::{Path, PathBuf};
use std::sync::Arc;

use dioxus::document;
use dioxus::prelude::*;
use serde_json::Value;

use crate::bins::{
    Bin, BinsFile, can_set_parent, depth_first, new_bin_id as new_tree_bin_id, save_bins, subtree_ids,
    unique_name as tree_unique_name,
};
use crate::contact_sheet::{
    SHEET_COLUMNS, SHEET_GAP, SHEET_TILE_H, SHEET_TILE_W, compose_sheet, load_thumbnail, save_sheet,
};
use crate::export::csv::{input_dir_paths, metadata_csv};
use crate::export::nfo::{nfo_for_image, nfo_relative_path};
use crate::export::nle::{edl_contents, final_cut_xml, mpv_edl, playlist_csv};
use crate::persons::{
    PersonVm, crop_kind_for, display_crop_face_ids, persons_from_payload, sidebar_person_ids,
};
use crate::playlists::{
    Playlist, PlaylistItem, PlaylistsFile, add_item, contains_path, copy_thumbnail, move_item,
    remove_item, resolve_durations, save_playlists, sorted_indices, unique_name,
};
use crate::protocol::{face_crop_url, media_url};
use crate::query::{
    DupMode, FolderItem, GridRow, RangeState, SortMode, TokenMode, apply_duplicate_filter,
    duplicate_groups, folder_token_matches, folder_view, format_folder_count, fuzzy_rank,
    in_strict_range, magic_matches, sort_items, sort_rows, starts_with_matches,
    token_set_substring_matches, transcript_matches,
};
use crate::smart_bins::{
    FilterSnapshot, SmartBin, SmartBinsFile, new_bin_id, save_smart_bins, unique_name as bin_unique_name,
};
use crate::statistics::{format_file_size_mb, format_length_folder};
use crate::tags::{
    TagChip, TagMutation, TagSort, TagSource, display_tags, item_matches_tag_filters,
    manual_tag_suggestion, tag_text_color,
};

/// Angular's exact 3×3 manual-tag color palette (spec Goal 5), in
/// row order.
const TAG_PALETTE: [&str; 9] = [
    "#FFADAD", "#FFD6A5", "#FDFFB6", "#CAFFBF", "#9BF6FF", "#A0C4FF", "#BDB2FF", "#FFC6FF",
    "#FFFFFF",
];

/// Add-tag submit glue for the meta-editor input (Enter submits the
/// typed tag, Tab submits the typeahead suggestion): trims, rejects
/// empty input silently, and — outside batch mode — rejects an
/// exact-case duplicate of the displayed item's manual tags with the
/// inline `既に存在します` note and NO callback. In batch mode the
/// mutation targets every selected index and per-item duplicates are
/// skipped silently by the App callback (`add_manual_tag` no-ops per
/// item). A fired callback clears the input and the note.
///
/// The input/note Signals are index-keyed WIPs
/// (`Option<(hub index, text)>`, the year/notes/rename pattern since
/// Slice 11, Task 2): only the owning item's editor shows its
/// in-progress text/note (via `editor_display`), so Details rows +
/// the pane can share the Signals without leaking one item's draft
/// into another's editor. Clearing drops the WIP slot entirely.
fn submit_tag_input(
    on_tag_mutate: EventHandler<TagMutation>,
    raw_tag: &str,
    batch_on: bool,
    selection: &[usize],
    displayed_index: usize,
    displayed_manual_tags: &[String],
    mut tag_input: Signal<Option<(usize, String)>>,
    mut tag_note: Signal<Option<(usize, String)>>,
) {
    let tag = raw_tag.trim();
    if tag.is_empty() {
        return;
    }
    if batch_on {
        if selection.is_empty() {
            return;
        }
    } else if displayed_manual_tags.iter().any(|existing| existing == tag) {
        tag_note.set(Some((displayed_index, "既に存在します".to_string())));
        return;
    }
    let indices = if batch_on {
        selection.to_vec()
    } else {
        vec![displayed_index]
    };
    on_tag_mutate.call(TagMutation::AddTag {
        indices,
        tag: tag.to_string(),
    });
    tag_input.set(None);
    tag_note.set(None);
}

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Thumbnail,
    Filmstrip,
    Clips,
    Files,
    Full,
    Details,
    Details2,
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

/// One App-owned metadata mutation (Phase 3 Slice 9, Task 1): the
/// details-pane editor (Task 2) emits these; the App callback applies
/// the JSON variants (`SetStars`/`SetYear`/`SetNotes`/
/// `SetDefaultScreen`) through the pure helpers below with one
/// `save_hub_object` per gesture, routes `Rename` through core
/// `rename_media_file` (handler-direct, shell precedent — the reply
/// arrives on the `rename-file-response` bridge arm), and opens the
/// async image picker for `ReplaceThumbnail` before calling core
/// `replace_thumbnail`.
///
/// `Rename::new_file_name` is the FULL target file name including
/// the preserved extension (as built by [`rename_new_file_name`]),
/// not the clean-name WIP. The stars reset rule (clicking the
/// current rating ⇒ 0.5) and the year click-fills-2000 behavior are
/// UI-side (Task 2); the helpers here store/commit the given value.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MetaMutation {
    SetStars { index: usize, stars: f64 },
    SetYear { index: usize, year: Option<i64> },
    SetNotes { index: usize, notes: String },
    SetDefaultScreen { index: usize, thumb_index: usize },
    Rename { index: usize, new_file_name: String },
    ReplaceThumbnail { index: usize },
    /// Merge tag/star/play-count/notes metadata of duplicate copies
    /// into one keeper (hub `images` indices), then save once.
    MergeDuplicates { keeper: usize, others: Vec<usize> },
}

/// Mutable view of `hub.images[image_index]` when it is an object;
/// `None` for a missing/`null`/non-array `images`, an out-of-range
/// index, or a non-object element. Shared by the metadata mutation
/// helpers below.
fn meta_image_object_mut<'a>(
    hub: &'a mut Value,
    image_index: usize,
) -> Option<&'a mut serde_json::Map<String, Value>> {
    hub.get_mut("images")?
        .as_array_mut()?
        .get_mut(image_index)?
        .as_object_mut()
}

/// Store `stars` on `hub.images[image_index]` (Angular
/// `imageElementService.HandleEmission({index, stars})`). Returns
/// true only when the stored value changed; a missing/non-object
/// target and a non-finite rating are no-ops (false).
pub(crate) fn set_stars(hub: &mut Value, image_index: usize, stars: f64) -> bool {
    if !stars.is_finite() {
        return false;
    }
    let Some(image) = meta_image_object_mut(hub, image_index) else {
        return false;
    };
    if image.get("stars").and_then(Value::as_f64) == Some(stars) {
        return false;
    }
    image.insert("stars".to_string(), Value::from(stars));
    true
}

/// Flag `hub.images[image_index]` as deleted. The element stays in
/// place with `deleted: true` (Angular's delete flow): `map_images`
/// filters it out of the grid and core `hub::save` drops it from
/// disk, so no index-based state (selection, anchor, context target,
/// details item) ever shifts. Returns true when the target element
/// existed.
pub(crate) fn mark_deleted(hub: &mut Value, image_index: usize) -> bool {
    let Some(image) = meta_image_object_mut(hub, image_index) else {
        return false;
    };
    image.insert("deleted".to_string(), Value::Bool(true));
    true
}

/// Validate one year-input commit, mirroring Angular meta
/// `validateYear` exactly: the parsed value is `NaN` for empty or
/// unparseable text (⇒ `None`, the field is removed); a finite
/// value below 1800 or above 3000 ⇒ `Some(2000)`; anything else
/// stores as an `i64` year (fractional input truncates, matching
/// the hub year type). The UI-side key blocklist (`. e - +`) and
/// click-fills-2000 behavior live in Task 2.
#[allow(dead_code)]
pub(crate) fn validate_year_input(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let value: f64 = trimmed.parse().ok()?;
    if value.is_nan() {
        return None;
    }
    if value < 1800.0 || value > 3000.0 {
        return Some(2000);
    }
    Some(value as i64)
}

/// Store or remove `year` on `hub.images[image_index]` (Angular
/// `HandleEmission({index, year})`; `year: undefined` in Angular
/// drops the key on save). `None` removes the field. Returns true
/// only when the element changed; bad targets are no-ops.
pub(crate) fn set_year(hub: &mut Value, image_index: usize, year: Option<i64>) -> bool {
    let Some(image) = meta_image_object_mut(hub, image_index) else {
        return false;
    };
    match year {
        Some(year) => {
            let value = Value::from(year);
            if image.get("year") == Some(&value) {
                return false;
            }
            image.insert("year".to_string(), value);
            true
        }
        None => image.remove("year").is_some(),
    }
}

/// Store `notes` on `hub.images[image_index]` verbatim (Angular
/// `saveVideoNotes`: `updateElementAt(index, {notes: value})` — the
/// textarea value is saved as-is, so an empty blur leaves
/// `notes: ""` present rather than removing the field). Returns
/// true only when the stored value changed.
pub(crate) fn set_notes(hub: &mut Value, image_index: usize, notes: &str) -> bool {
    let Some(image) = meta_image_object_mut(hub, image_index) else {
        return false;
    };
    if image.get("notes").and_then(Value::as_str) == Some(notes) {
        return false;
    }
    image.insert("notes".to_string(), Value::String(notes.to_string()));
    true
}

/// Toggle `defaultScreen` on `hub.images[image_index]` (Angular
/// sheet `setDefaultScreenshot`: emitting the current index clears
/// the field — `defaultScreen: undefined` — any other index stores
/// it). Always a change when the target element exists (the other
/// thumb indices all replace); bad targets are no-ops (false).
pub(crate) fn set_default_screen(
    hub: &mut Value,
    image_index: usize,
    thumb_index: usize,
) -> bool {
    let Some(image) = meta_image_object_mut(hub, image_index) else {
        return false;
    };
    let current = image
        .get("defaultScreen")
        .and_then(Value::as_f64)
        .filter(|value| value.fract() == 0.0)
        .map(|value| value as i64);
    if current == Some(thumb_index as i64) {
        image.remove("defaultScreen");
    } else {
        image.insert(
            "defaultScreen".to_string(),
            Value::from(thumb_index as u64),
        );
    }
    true
}

/// Build the full target file name for a rename: the trimmed clean
/// WIP plus the old file name's exact extension (after the last
/// dot, case preserved). No extension (or a trailing dot) yields
/// just the trimmed name. An empty/whitespace WIP yields the old
/// name unchanged (the caller also guards, mirroring Angular's
/// non-empty WIP check in `tryRenamingFile`).
#[allow(dead_code)]
pub(crate) fn rename_new_file_name(clean_wip: &str, old_file_name: &str) -> String {
    let trimmed = clean_wip.trim();
    if trimmed.is_empty() {
        return old_file_name.to_string();
    }
    match old_file_name.rsplit_once('.') {
        Some((_stem, extension)) if !extension.is_empty() => {
            format!("{trimmed}.{extension}")
        }
        _ => trimmed.to_string(),
    }
}

/// Apply a successful core rename response to
/// `hub.images[image_index]` (Angular `replaceFileNameInFinalArray`):
/// only when the stored `fileName` still equals `old_file_name` are
/// `fileName`/`cleanName` replaced with `rename_to` and its
/// extension-stripped form (text before the last dot; a dot-less
/// name stays whole). Returns true only when the element changed;
/// the App arm owns the save.
pub(crate) fn apply_rename_success(
    hub: &mut Value,
    image_index: usize,
    rename_to: &str,
    old_file_name: &str,
) -> bool {
    let Some(image) = meta_image_object_mut(hub, image_index) else {
        return false;
    };
    if image.get("fileName").and_then(Value::as_str) != Some(old_file_name) {
        return false;
    }
    let clean_name = match rename_to.rfind('.') {
        Some(position) => &rename_to[..position],
        None => rename_to,
    };
    let file_changed = image.get("fileName").and_then(Value::as_str) != Some(rename_to);
    let clean_changed =
        image.get("cleanName").and_then(Value::as_str) != Some(clean_name);
    if !file_changed && !clean_changed {
        return false;
    }
    image.insert(
        "fileName".to_string(),
        Value::String(rename_to.to_string()),
    );
    image.insert(
        "cleanName".to_string(),
        Value::String(clean_name.to_string()),
    );
    true
}

/// Stars-widget click rule (Angular meta `setStarRating`,
/// meta.ts:173-182): clicking the button for the CURRENT rating
/// resets to 0.5 ("N/A"); any other button sets its own value.
/// Task 1's `set_stars` stores the result as-is.
pub(crate) fn star_rating_for_click(current: f64, button: f64) -> f64 {
    if current == button {
        0.5
    } else {
        button
    }
}

/// Stars-widget lit state (Angular meta.html star buttons): the
/// 1.5..5.5 buttons light at `stars > 1` .. `stars > 5`.
pub(crate) fn star_button_lit(stars: f64, threshold: f64) -> bool {
    stars > threshold
}

/// Files-row heart toggle (Angular `toggleHeart` / meta
/// `setHeart`): 5.5 unfavorites to 0.5, anything else favorites
/// to 5.5.
pub(crate) fn heart_toggle_stars(current: f64) -> f64 {
    if current == 5.5 {
        0.5
    } else {
        5.5
    }
}

/// Bulk favorite toggle (spec Bulk semantics): when every target is
/// already favorite, turn the whole group off (0.5); otherwise turn
/// it all on (5.5). One shared value for every target so a mixed
/// selection always converges instead of flipping per item.
fn favorite_next(all_favorite: bool) -> f64 {
    if all_favorite {
        0.5
    } else {
        5.5
    }
}

/// Year-input key blocklist (Angular meta
/// `preventUnwantedKeypress`): `.`, `e`, `-`, `+` are prevented
/// (the caller applies `prevent_default`).
pub(crate) fn year_key_is_blocked(key: &Key) -> bool {
    match key {
        Key::Character(text) => matches!(text.as_str(), "." | "e" | "-" | "+"),
        _ => false,
    }
}

/// Thumbnail index for a hover scrub fraction (Slice 9, Task 2):
/// `floor(frac * screens)`, clamped to the last screen; no
/// screens (or a non-finite fraction) yields 0.
pub(crate) fn scrub_thumb_index(fraction: f64, screens: u64) -> usize {
    if screens == 0 || !fraction.is_finite() {
        return 0;
    }
    let raw = (fraction.clamp(0.0, 1.0) * screens as f64).floor() as u64;
    raw.min(screens - 1) as usize
}

/// Thumbnail index for a hover/click fraction (Slice 12): the
/// `floor(frac * screens)` clamped mapping the open path uses to
/// turn a scrub fraction into the thumb index appended to
/// `on_open`. Delegates to [`scrub_thumb_index`] (incl. the
/// frac=1.0 clamp to the last screen) so every fraction→index
/// consumer shares one boundary rule.
pub(crate) fn thumb_index_from_frac(frac: f64, screens: u64) -> usize {
    scrub_thumb_index(frac, screens)
}

/// Seek time (seconds) for a clicked thumbnail index (Slice 12,
/// Angular `openVideo` time computation): `None` or thumb 0
/// (falsy in Angular) ⇒ 0.0; no screens ⇒ 0.0; otherwise
/// `duration / (screens + 1) * (thumb + 1)`.
pub(crate) fn seek_time_for_thumb(duration: f64, screens: u64, thumb: Option<usize>) -> f64 {
    match thumb {
        None | Some(0) => 0.0,
        Some(thumb) => {
            if screens == 0 {
                0.0
            } else {
                duration / (screens as f64 + 1.0) * (thumb as f64 + 1.0)
            }
        }
    }
}

/// Nominal Filmstrip-row width (px) used only until a row's
/// measured width lands (see [`pan_fraction_from_x`]): the same
/// nominal family as `FULL_GALLERY_W` (1000px), the shell's
/// standing no-measurement-yet constant for full-width galleries.
const FILM_ROW_FALLBACK_W: f64 = 1000.0;

/// Filmstrip-row pan fraction (Slice 12) from an element-relative
/// mouse x: the fraction derivation is `x / row_width`, clamped
/// to 0..1, where `x` is `MouseEvent::element_coordinates().x`
/// relative to the row wrapper element the handlers attach to
/// and `row_width` is that wrapper's measured width (pushed
/// by its ResizeObserver `onresize` entry on activation and
/// every resize — see the measurement note by `trace_film`).
/// Until a
/// measurement resolves `row_width` reads 0 and the fraction
/// divides by [`FILM_ROW_FALLBACK_W`] instead (transient guard
/// only), so the strip still pans in the right direction (and
/// saturates gracefully) rather than staying pinned. A
/// non-positive/non-finite measured width
/// likewise falls back; a non-finite `x` reads as the strip
/// start (0), matching `scrub_thumb_index`'s NaN guard. Recorded
/// deviation from Angular's pixel formula
/// (`filmstrip.component.ts` `updateFilmXoffset`, which pans by
/// whole-frame pixel strides against a measured container
/// width): the percentage pan is visually equivalent, and the
/// click index is the same `floor(frac * screens)` clamp
/// Angular's `indexToShow` computation applies.
pub(crate) fn pan_fraction_from_x(x: f64, row_width: f64) -> f64 {
    if !x.is_finite() {
        return 0.0;
    }
    (x / effective_film_row_width(row_width)).clamp(0.0, 1.0)
}

/// Effective Filmstrip row width (px): the measured width when
/// finite and positive, else the nominal fallback. Single
/// choke point for the fallback so the fraction, the pixel-pan
/// container width, and the click index always divide by the
/// same denominator.
pub(crate) fn effective_film_row_width(row_width: f64) -> f64 {
    if row_width.is_finite() && row_width > 0.0 {
        row_width
    } else {
        FILM_ROW_FALLBACK_W
    }
}

/// Filmstrip strip image height (px): the rendered row image
/// height (the pre-Slice-12 `<img>` box height, Angular's
/// `imgHeight` for this view). The strip composite is
/// `screens` frames of 16:9 side by side (core extracts
/// 512x288 frames), so at this height each frame renders
/// `FILM_IMG_H * 16/9` px wide.
pub(crate) const FILM_IMG_H: f64 = 140.0;

/// One filmstrip frame's rendered width (px) at
/// [`FILM_IMG_H`]: `140 * 16/9` (Angular's hardcoded 16:9).
pub(crate) fn film_frame_w() -> f64 {
    FILM_IMG_H * 16.0 / 9.0
}

/// Filmstrip pixel pan (Slice 12 fix wave): the CSS
/// `background-position-x` (px, always ≤ 0) for hover fraction
/// `frac` over a strip container `container_w` px wide:
/// `-clamp(frac, 0, 1) * max(0, totalW - containerW)` with
/// `totalW = max(screens, 1) * film_frame_w()` (the composite
/// is aspect-preserved by `background-size: auto 140px`, so
/// its rendered width is exactly that). frac=0 aligns frame
/// 1's left edge with the container left; frac=1 aligns the
/// last frame's right edge with the container right — no
/// blank overscroll. `totalW <= containerW` (photo
/// screens=1 in a wide row, screens=0 floored to one frame,
/// short strips) never pans. Non-finite `frac` reads as the
/// strip start; a non-finite/negative container reads as 0
/// (callers pass the effective measured width minus wrapper
/// chrome, so this is only a guard).
pub(crate) fn filmstrip_bg_pos_x_px(frac: f64, screens: u64, container_w: f64) -> f64 {
    if !frac.is_finite() {
        return 0.0;
    }
    let total_w = screens.max(1) as f64 * film_frame_w();
    let container_w = if container_w.is_finite() && container_w > 0.0 {
        container_w
    } else {
        0.0
    };
    let travel = (total_w - container_w).max(0.0);
    -(frac.clamp(0.0, 1.0) * travel)
}

/// Filmstrip click thumb index (Slice 12): the pan fraction of
/// the click's element-relative x mapped through
/// [`thumb_index_from_frac`] — the single fraction→index rule
/// every open/gesture path shares. Consumed by the Filmstrip
/// row wrapper's Ctrl+Shift+click gesture and double-click
/// open handlers with the click event's own coordinates (not
/// the hover Signal), so the index is correct even when no
/// mousemove preceded the click.
pub(crate) fn filmstrip_thumb_index_from_x(x: f64, row_width: f64, screens: u64) -> usize {
    thumb_index_from_frac(pan_fraction_from_x(x, row_width), screens)
}

/// Env-gated filmstrip-width trace (Slice 12 fix wave, mirror
/// of the Slice 6 `VHA_KEY_TRACE` pattern in app.rs): when
/// `VHA_FILM_TRACE` names a file, every width-measurement
/// attempt and every Filmstrip index derivation appends one
/// line there, separating "the webview never answered the rect
/// query" from "the query answered but the handler misused
/// it" in GUI probes. Inert (one OnceLock env read) when unset.
static FILM_TRACE_PATH: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

fn trace_film(line: String) {
    let path = FILM_TRACE_PATH.get_or_init(|| {
        std::env::var("VHA_FILM_TRACE")
            .ok()
            .filter(|value| !value.is_empty())
    });
    if let Some(path) = path {
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(file, "{line}");
        }
    }
}

// Filmstrip row-width measurement (Slice 12 fix wave): the
// row wrapper's `onresize` handler stores the ResizeObserver
// border-box width pushed by the interpreter for THAT element
// (the same wrapper whose `element_coordinates().x` the
// handlers read) into `film_row_w`, traced via `trace_film`.
// The observer's initial callback lands on Filmstrip
// activation and every window resize re-pushes, so the width
// is fresh at hover/click time. The query-based alternative
// (`MountedData::get_client_rect` awaited in-handler) is
// unreachable in this stack: `onmounted` is never delivered
// to these row divs under dioxus-desktop 0.7.10 (traced in
// the fix-wave GUI runs — zero mount-handler firings, so no
// element handle ever exists to query), which is also why
// the Task 2 mount-time measurement silently fell back to
// 1000px. Only finite positive widths land (same-value
// guarded); until the first push the nominal fallback in
// `effective_film_row_width` governs (transient guard).

/// Initial hover scrub fraction for a tile (Angular
/// thumbnail.ts): `defaultScreenOffset` is
/// `100 * defaultScreen / screens` percent, observable as the
/// hover starting at that screen. Present `defaultScreen` ⇒
/// `Some(default / screens)` (clamped); absent — or no screens
/// to divide by — ⇒ `None` (callers start at 0.0). Note the
/// Angular init rule treats `defaultScreen: 0` as falsy, which
/// is the same observable start (fraction 0) as the default.
pub(crate) fn default_screen_fraction(item: &GridItem) -> Option<f64> {
    if item.screens == 0 {
        return None;
    }
    item.default_screen
        .map(|index| (index as f64 / item.screens as f64).clamp(0.0, 1.0))
}

/// Details-pane bitrate row text (Angular meta.html): the raw
/// bitrate value plus the ` mb/s` suffix (`video.bitrate +
/// ' mb/s'`, no fixed-decimal formatting).
pub(crate) fn bitrate_label(bitrate: f64) -> String {
    format!("{bitrate} mb/s")
}

/// Friendly Japanese rename-error text for a core errMsg key
/// (handlers.rs emits only `RIGHTCLICK.errorFileNameExists` /
/// `errorFileNotFound` / `errorSomeError`; ja.json strings are
/// used verbatim). Unknown keys fall back to the raw key text.
pub(crate) fn rename_error_message(key: &str) -> String {
    match key {
        "RIGHTCLICK.errorFileNameExists" => {
            "同じ名前のファイルが既に存在します。".to_string()
        }
        "RIGHTCLICK.errorFileNotFound" => "元のファイルが見つかりません。".to_string(),
        // Core emits one generic key for every remaining fs error, so
        // the copy names the two causes a user can actually act on
        // instead of a bare 「エラーが発生しました」 (UI review HIGH:
        // an error that names no way to recover).
        "RIGHTCLICK.errorSomeError" => {
            "名前を変更できませんでした。使用できない文字（\\ / : * ? \" < > |）が含まれていないか、\
             同じ名前のファイルが無いか確認してください。"
                .to_string()
        }
        other => other.to_string(),
    }
}

/// Local rename-error note derived from the App status note the
/// Task 1 bridge arm sets on rename failure
/// (`"rename failed: {errMsg}"`). Non-failure statuses (and an
/// empty remainder) yield `None`.
pub(crate) fn rename_error_from_status(status: &str) -> Option<String> {
    let key = status.strip_prefix("rename failed: ")?;
    if key.is_empty() {
        None
    } else {
        Some(rename_error_message(key))
    }
}

/// Local rename-error note for ONE editor instance (Slice 11,
/// Task 2, fix wave): the pane-era derivation
/// (`rename_error_from_status` + the cleared-token suppression)
/// PLUS attempt-instance scoping — the failure shows only in the
/// editor instance that attempted the rename: same item
/// (`attempt.0 == item_index`) AND same source (`attempt.1` is
/// the attempting editor's row flag, `editor_is_row` — the
/// compact row variant vs the pane). A row-editor failure never
/// mirrors into the same item's pane editor (probe (d), Task 3
/// GUI), and sibling rows differ by item index.
pub(crate) fn rename_error_display_for(
    status_note: &str,
    cleared_token: &str,
    attempt: Option<(usize, bool)>,
    item_index: usize,
    editor_is_row: bool,
) -> String {
    if attempt != Some((item_index, editor_is_row)) {
        return String::new();
    }
    match rename_error_from_status(status_note) {
        Some(message) if cleared_token != status_note => message,
        _ => String::new(),
    }
}

/// Displayed text for a details-pane editor input (year / notes /
/// rename): the local WIP while it belongs to the displayed item,
/// otherwise the stored field — so selecting another item
/// re-seeds every editor with no render-time sync writes.
fn editor_display(wip: &Option<(usize, String)>, index: usize, stored: &str) -> String {
    match wip {
        Some((wip_index, text)) if *wip_index == index => text.clone(),
        _ => stored.to_string(),
    }
}

/// Case-insensitive substring search over cleanName + fileName +
/// partialPath + any manual tag. Empty query matches everything.
pub fn matches_search(item: &GridItem, query: &str) -> bool {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    item.clean_name.to_lowercase().contains(&needle)
        || item.file_name.to_lowercase().contains(&needle)
        || item.partial_path.to_lowercase().contains(&needle)
        || item
            .tags
            .iter()
            .any(|tag| tag.to_lowercase().contains(&needle))
}

/// Person-filter predicate: with no filter (`person_filter` empty)
/// every item matches; otherwise the item's hash must be in the
/// filtered person's `video_hashes`. An unknown person id (stale
/// filter, since the hub switch cleared it) matches nothing.
pub fn matches_person_filter(
    item_hash: &str,
    person_filter: &str,
    persons: &[PersonVm],
) -> bool {
    if person_filter.is_empty() {
        return true;
    }
    persons
        .iter()
        .find(|person| person.person_id == person_filter)
        .map(|person| person.video_hashes.iter().any(|hash| hash == item_hash))
        .unwrap_or(false)
}

/// Add one trimmed token to a tag-filter set (exact-case dedupe):
/// empty-after-trim and duplicates return false with the set
/// unchanged. Used by the typed filter inputs (Enter).
fn add_filter_token(set: &mut Vec<String>, raw: &str) -> bool {
    let token = raw.trim();
    if token.is_empty() || set.iter().any(|existing| existing == token) {
        return false;
    }
    set.push(token.to_string());
    true
}

/// Pop the last token of a tag-filter set (typed-input Backspace on
/// an empty draft); false when already empty.
fn pop_last_filter_token(set: &mut Vec<String>) -> bool {
    set.pop().is_some()
}

/// Toggle one hub `images` index in a batch selection set (insert
/// when absent, remove when present). Pure set logic behind the
/// batch-mode grid click.
fn toggle_index_selection(
    selection: &mut std::collections::HashSet<usize>,
    index: usize,
) {
    if !selection.insert(index) {
        selection.remove(&index);
    }
}

/// Tri-state of one tag across a multi-selection's per-item manual
/// tags (parallel slices): present in every item -> Checked, in some
/// -> Mixed, in none -> Unchecked. An empty selection reads
/// Unchecked (nothing is tagged). Drives the context menu's tag
/// chips and their click semantics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TagState {
    Checked,
    Mixed,
    Unchecked,
}

fn tag_state(per_item_tags: &[Vec<String>], tag: &str) -> TagState {
    if per_item_tags.is_empty() {
        return TagState::Unchecked;
    }
    let tagged = per_item_tags
        .iter()
        .filter(|tags| tags.iter().any(|existing| existing == tag))
        .count();
    if tagged == per_item_tags.len() {
        TagState::Checked
    } else if tagged > 0 {
        TagState::Mixed
    } else {
        TagState::Unchecked
    }
}

/// Selected hub indices (parallel to `per_item_tags`) that already
/// carry `tag`: a Checked chip removes the tag from exactly these
/// items, never from the ones that lack it.
fn indices_with_tag(indices: &[usize], per_item_tags: &[Vec<String>], tag: &str) -> Vec<usize> {
    indices
        .iter()
        .zip(per_item_tags)
        .filter(|(_, tags)| tags.iter().any(|existing| existing == tag))
        .map(|(index, _)| *index)
        .collect()
}

/// Hub indices of an inclusive Shift+click range, in display order:
/// `visible` is the grid's current display order (hub indices) and
/// `anchor`/`target` are positions in that list. Both ends are
/// included; a reversed gesture (target before anchor) returns the
/// same items in ascending display order. An anchor (or target) that
/// is not a position in `visible` yields no range.
fn range_indices(anchor: usize, target: usize, visible: &[usize]) -> Vec<usize> {
    if anchor >= visible.len() || target >= visible.len() {
        return Vec::new();
    }
    let (start, end) = if anchor <= target {
        (anchor, target)
    } else {
        (target, anchor)
    };
    visible[start..=end].to_vec()
}

/// Hub indices a context-menu action applies to: the whole selection
/// when the clicked item is part of it, otherwise the clicked item
/// alone (the menu always opens on a selected item, so the fallback is
/// a guard, not the normal path). Sorted so per-index mutations run in
/// a stable hub order regardless of the selection set's iteration.
fn menu_targets(target: usize, selection: &std::collections::HashSet<usize>) -> Vec<usize> {
    if !selection.contains(&target) {
        return vec![target];
    }
    let mut targets: Vec<usize> = selection.iter().copied().collect();
    targets.sort_unstable();
    targets
}

/// How many of the menu's target indices the current filter hides
/// (targets absent from the visible display order). The delete
/// confirmation warns with this count so selected-but-hidden items
/// are never trashed silently.
fn hidden_target_count(targets: &[usize], visible: &[usize]) -> usize {
    targets
        .iter()
        .filter(|index| !visible.contains(index))
        .count()
}

/// Conservative context-menu box, matching `.context-menu`'s
/// max-width/max-height: the clamp reserves exactly this much room.
const MENU_W: f64 = 300.0;
const MENU_H: f64 = 420.0;

/// Clamp a context-menu origin into the viewport so the whole menu
/// box stays on screen: near the right/bottom edges the menu flips
/// left/up, and a window smaller than the menu pins the origin at 0
/// (never negative). Pure: the handlers pass the pointer (or focused
/// row) coordinates plus the measured viewport size.
fn clamp_menu_pos(x: f64, y: f64, win_w: f64, win_h: f64) -> (f64, f64) {
    (
        x.clamp(0.0, (win_w - MENU_W).max(0.0)),
        y.clamp(0.0, (win_h - MENU_H).max(0.0)),
    )
}

/// What the open context menu targets: the hub index of the clicked
/// (or keyboard-focused) item, the clamped viewport origin, and
/// whether it was opened from the keyboard (Shift+F10 / Menu key).
/// The shell only positions; the menu actions in later tasks read
/// the index.
#[derive(Clone, Copy)]
#[allow(dead_code)] // index/from_keyboard are consumed by later menu actions
struct ContextTarget {
    index: usize,
    x: f64,
    y: f64,
    from_keyboard: bool,
}

/// JSON pair (`[f64, f64]`) out of an eval result, e.g. a viewport
/// size or element origin; malformed results yield `None`.
fn eval_pair(value: &Value) -> Option<(f64, f64)> {
    let pair = value.as_array()?;
    Some((
        pair.first()?.as_f64()?,
        pair.get(1)?.as_f64()?,
    ))
}

/// Viewport size in CSS pixels (the coordinate space pointer events
/// use), read from the webview. A failed eval falls back to a
/// conservative desktop size so the menu still opens on screen.
async fn viewport_size() -> (f64, f64) {
    if let Ok(value) = document::eval("return [window.innerWidth, window.innerHeight];").await {
        if let Some(size) = eval_pair(&value) {
            return size;
        }
    }
    (1280.0, 800.0)
}

/// Origin for a keyboard-opened menu: the focused row's top-left
/// corner in the viewport, nudged down so the menu clears the row
/// edge. No focused element or a failed eval yields (0, 0) - the
/// clamp still keeps the menu on screen.
async fn focused_row_origin() -> (f64, f64) {
    let script = "const el = document.activeElement; \
                  if (!el) return [0, 0]; \
                  const r = el.getBoundingClientRect(); \
                  return [r.left, r.top + 8];";
    if let Ok(value) = document::eval(script).await {
        if let Some(origin) = eval_pair(&value) {
            return origin;
        }
    }
    (0.0, 0.0)
}

/// Clamped origin for an open: pointer client coordinates when
/// given, else the focused row's origin (keyboard route).
async fn clamped_menu_origin(pointer: Option<(f64, f64)>) -> (f64, f64) {
    let (win_w, win_h) = viewport_size().await;
    let (x, y) = match pointer {
        Some(point) => point,
        None => focused_row_origin().await,
    };
    clamp_menu_pos(x, y, win_w, win_h)
}

/// Open the context menu on one hub index: replace the selection
/// with the item when it is not already a member (the menu acts on
/// the whole selection otherwise), point the details/per-item target
/// at it, and store the clamped origin. Shared by the pointer
/// (right-click) and keyboard (Shift+F10 / Menu key) routes.
fn open_context_target(
    mut context_menu: Signal<Option<ContextTarget>>,
    mut tag_selection: Signal<std::collections::HashSet<usize>>,
    mut selected_hash: Signal<Option<String>>,
    index: usize,
    hash: String,
    x: f64,
    y: f64,
    from_keyboard: bool,
) {
    {
        let mut selection = tag_selection.write();
        if !selection.contains(&index) {
            selection.clear();
            selection.insert(index);
        }
    }
    selected_hash.set(Some(hash));
    context_menu.set(Some(ContextTarget {
        index,
        x,
        y,
        from_keyboard,
    }));
}

/// Tag-filter predicate for one grid item (Phase 3 Slice 3, Task 4):
/// exact-token membership over the item's DISPLAY chips, i.e.
/// [`display_tags`] gated by the three source toggles
/// (`manualTags`/`autoFileTags`/`autoFolderTags`, passed in). The
/// union/intersection/exclusion sets apply as-is (empty = pass);
/// they are NOT additionally gated on their settings toggles here —
/// toggle-off clears the set in the Settings gesture and chip
/// clicks auto-enable the toggle, so a toggle-off set is already
/// empty (no double-gating).
pub fn matches_tag_filters_for_item(
    item: &GridItem,
    manual_tags_on: bool,
    auto_file_on: bool,
    auto_folder_on: bool,
    tag_colors: &Value,
    union: &[String],
    intersection: &[String],
    exclusion: &[String],
) -> bool {
    let display = display_tags(
        &item.tags,
        &item.clean_name,
        &item.partial_path,
        manual_tags_on,
        auto_file_on,
        auto_folder_on,
        tag_colors,
    );
    item_matches_tag_filters(&display, union, intersection, exclusion)
}

/// File/notes token-set predicate with the Angular
/// `fileSearchPipe` `/`-prefix shortcut (Task 2 choice, per the
/// Task 1 carry-forward): the shortcut is global per token-set
/// invocation — whenever a set's FIRST token starts with `/`, that
/// set's predicate is the CASE-SENSITIVE `partialPath` prefix test
/// (even for file/notes sets, whose haystack is otherwise
/// `fileName`/`notes`), regardless of mode or remaining tokens.
/// Folder sets use [`folder_token_matches`], which embeds the same
/// rule over `partialPath`.
fn file_notes_token_matches(
    item: &GridItem,
    haystack: &str,
    tokens: &[String],
    mode: TokenMode,
) -> bool {
    if let Some(first) = tokens.first() {
        if first.starts_with('/') {
            return item.partial_path.starts_with(first.as_str());
        }
    }
    token_set_substring_matches(haystack, tokens, mode)
}

/// Compile one regex search pattern once (case-insensitive, per
/// Angular `regexSearchPipe`); empty pattern ⇒ `None` (pass-all,
/// no error). The pipeline compiles at most once per render cycle
/// from the pattern and matches with the compiled form — never
/// per item (Task 1 carry-forward).
fn compile_regex_pattern(pattern: &str) -> Option<regex::Regex> {
    if pattern.is_empty() {
        None
    } else {
        regex::RegexBuilder::new(pattern)
            .case_insensitive(true)
            .build()
            .ok()
    }
}

/// Whether a regex pattern is invalid (non-empty and fails to
/// compile) — the pass-all + error-note condition.
fn regex_pattern_is_invalid(pattern: &str) -> bool {
    !pattern.is_empty() && compile_regex_pattern(pattern).is_none()
}

/// Render one range bound for its numeric input: infinite bounds
/// (`∞`, the pipe-field init right edges) render as EMPTY (the
/// input shows the `∞` placeholder instead); finite bounds render
/// plainly. NaN also renders empty (defensive; never stored).
fn format_bound(value: f64) -> String {
    if value.is_finite() {
        value.to_string()
    } else {
        String::new()
    }
}

/// Parse one range-bound input edit: empty (cleared) restores
/// `empty_default` (∞ for right bounds, 0 or -1 for left bounds
/// per ruling (d)); a parseable number sets that bound; anything
/// else (partialExponent text, NaN) is rejected (`None`, the
/// controlled input keeps the last stored bound).
fn parse_bound(raw: &str, empty_default: f64) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Some(empty_default);
    }
    match trimmed.parse::<f64>() {
        Ok(value) if !value.is_nan() => Some(value),
        _ => None,
    }
}

/// Time-nanos seed for Random-sort reseeding on (re)selection
/// (same source as the App-side initial seed).
fn seed_from_time() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

/// Full media path for an item: inputDirs[inputSource].path +
/// partialPath + fileName, joined through core `hub::video_path`
/// (traversal-safe). `None` when the source is unknown.
pub fn full_path_for(hub_object: &Value, item: &GridItem) -> Option<PathBuf> {
    let base = source_root_for(hub_object, item)?;
    Some(vha_core::hub::video_path(
        Path::new(base),
        &item.partial_path,
        &item.file_name,
    ))
}

/// Source root of an item's input directory
/// (`inputDirs[inputSource].path`): the base every media path is
/// joined onto. `None` when the hub has no entry for the source.
fn source_root_for<'a>(hub_object: &'a Value, item: &GridItem) -> Option<&'a str> {
    hub_object
        .get("inputDirs")?
        .get(item.input_source.to_string().as_str())?
        .get("path")?
        .as_str()
}

/// One `transcription-progress` payload: the item being processed
/// (`done` is its 0-based queue position) out of `total`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TranscriptionProgress {
    pub done: u64,
    pub total: u64,
    pub file_name: String,
}

/// Header progress label for a transcription run
/// (`文字起こし 2/5: clip.mp4`).
pub fn transcription_progress_text(progress: &TranscriptionProgress) -> String {
    let current = (progress.done + 1).min(progress.total.max(1));
    if progress.file_name.is_empty() {
        format!("文字起こし {current}/{}", progress.total)
    } else {
        format!("文字起こし {current}/{}: {}", progress.total, progress.file_name)
    }
}

/// Progress after one queued item finished (done or error): the run
/// row clears once every queued item is accounted for, otherwise it
/// stays for the remaining items.
pub fn transcription_item_finished(
    progress: &Option<TranscriptionProgress>,
) -> Option<TranscriptionProgress> {
    match progress {
        Some(progress) if progress.done + 1 >= progress.total => None,
        other => other.clone(),
    }
}

/// Queue for the toolbar transcription button: `(hash, full media
/// path)` for the batch selection when non-empty, else every filtered
/// item in display order. Photos, items with an unknown source and
/// repeated hashes are skipped.
pub fn transcription_queue(
    items: &[GridItem],
    display_indices: &[usize],
    selection: &std::collections::HashSet<usize>,
    hub_object: &Value,
) -> Vec<(String, PathBuf)> {
    let mut targets: Vec<usize> = if selection.is_empty() {
        display_indices.to_vec()
    } else {
        selection.iter().copied().collect()
    };
    targets.sort_unstable();
    targets.dedup();
    let mut seen_hashes = std::collections::HashSet::new();
    let mut queue = Vec::new();
    for index in targets {
        let Some(item) = items.iter().find(|item| item.index == index) else {
            continue;
        };
        if item.is_photo || !seen_hashes.insert(item.hash.clone()) {
            continue;
        }
        let Some(path) = full_path_for(hub_object, item) else {
            continue;
        };
        queue.push((item.hash.clone(), path));
    }
    queue
}

/// Search index for the open hub: hash -> lowercased transcript full
/// text (core `build_index` over the hub asset folder). A hub whose
/// folder cannot be determined yields an empty index; read errors are
/// returned for the caller to surface.
pub fn transcript_index_for(
    hub_path: &str,
    hub_object: &Value,
) -> Result<std::collections::HashMap<String, String>, String> {
    match hub_asset_folder(hub_path, hub_object) {
        Some(asset_folder) => vha_core::transcript::build_index(&asset_folder),
        None => Ok(std::collections::HashMap::new()),
    }
}

/// Refresh one hash's entry after its transcription finished: reload
/// the sidecar and insert its lowercased text, or drop the entry when
/// the sidecar is gone. An unreadable sidecar or an unknown hub folder
/// leaves the index unchanged.
pub fn refresh_transcript_index(
    index: &mut std::collections::HashMap<String, String>,
    hub_path: &str,
    hub_object: &Value,
    hash: &str,
) {
    let Some(asset_folder) = hub_asset_folder(hub_path, hub_object) else {
        return;
    };
    match vha_core::transcript::load_transcript(&asset_folder, hash) {
        Ok(Some(transcript)) => {
            index.insert(hash.to_string(), transcript.full_text().to_lowercase());
        }
        Ok(None) => {
            index.remove(hash);
        }
        Err(_) => {}
    }
}

/// One video queued for a subtitle export: the transcript sidecar
/// hash and the video file name the subtitle file name derives from.
#[derive(Clone, Debug, PartialEq)]
pub struct SubtitleTarget {
    pub hash: String,
    pub file_name: String,
}

/// Subtitle sidecar formats offered by the toolbar export buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubtitleFormat {
    Srt,
    Vtt,
}

impl SubtitleFormat {
    /// File extension of the sidecar.
    fn extension(self) -> &'static str {
        match self {
            SubtitleFormat::Srt => "srt",
            SubtitleFormat::Vtt => "vtt",
        }
    }

    /// Display label for buttons and status notes.
    fn label(self) -> &'static str {
        match self {
            SubtitleFormat::Srt => "SRT",
            SubtitleFormat::Vtt => "VTT",
        }
    }

    /// The formatted subtitle document for one transcript.
    fn contents(self, transcript: &vha_core::transcript::TranscriptFile) -> String {
        match self {
            SubtitleFormat::Srt => vha_core::subtitles::srt_contents(transcript),
            SubtitleFormat::Vtt => vha_core::subtitles::vtt_contents(transcript),
        }
    }
}

/// Subtitle-export targets: the batch selection when non-empty, else
/// every filtered item in display order. Photos, hashless items and
/// items without a file name are skipped; an unknown hub index is
/// ignored.
pub fn subtitle_targets(
    items: &[GridItem],
    display_indices: &[usize],
    selection: &std::collections::HashSet<usize>,
) -> Vec<SubtitleTarget> {
    let mut indices: Vec<usize> = if selection.is_empty() {
        display_indices.to_vec()
    } else {
        selection.iter().copied().collect()
    };
    indices.sort_unstable();
    indices.dedup();
    indices
        .into_iter()
        .filter_map(|index| items.iter().find(|item| item.index == index))
        .filter(|item| !item.is_photo && !item.hash.is_empty() && !item.file_name.is_empty())
        .map(|item| SubtitleTarget {
            hash: item.hash.clone(),
            file_name: item.file_name.clone(),
        })
        .collect()
}

/// Subtitle sidecar name for one video: its file stem plus the format
/// extension (`clip.mp4` -> `clip.srt`; a name without an extension is
/// kept whole). `disambiguator` is appended before the extension when
/// another target would write the same name (`clip - 1a2b3c4d.srt`).
pub fn subtitle_file_name(
    video_file_name: &str,
    extension: &str,
    disambiguator: Option<&str>,
) -> String {
    let stem = Path::new(video_file_name)
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| video_file_name.to_string());
    match disambiguator {
        Some(token) if !token.is_empty() => format!("{stem} - {token}.{extension}"),
        _ => format!("{stem}.{extension}"),
    }
}

/// Subtitle sidecar names for a batch, one per target in order: the
/// plain name unless two targets share the same base name (compared
/// case-insensitively, like Windows folders), in which case the first
/// eight characters of the target hash disambiguate them.
pub fn subtitle_file_names(targets: &[SubtitleTarget], extension: &str) -> Vec<String> {
    let mut counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for target in targets {
        *counts
            .entry(subtitle_file_name(&target.file_name, extension, None).to_lowercase())
            .or_insert(0) += 1;
    }
    targets
        .iter()
        .map(|target| {
            let plain = subtitle_file_name(&target.file_name, extension, None);
            if counts.get(&plain.to_lowercase()).copied().unwrap_or(0) > 1 {
                let token: String = target.hash.chars().take(8).collect();
                subtitle_file_name(&target.file_name, extension, Some(&token))
            } else {
                plain
            }
        })
        .collect()
}

/// Write one subtitle sidecar per target under `root`, reading each
/// transcript from the hub asset folder. Videos without a readable
/// transcript are skipped and counted; a write error aborts with the
/// failing path. Returns `(written, skipped)`.
fn export_subtitles(
    root: &Path,
    asset_folder: &Path,
    targets: &[SubtitleTarget],
    format: SubtitleFormat,
) -> Result<(usize, usize), String> {
    let mut written = 0;
    let mut skipped = 0;
    let names = subtitle_file_names(targets, format.extension());
    for (target, name) in targets.iter().zip(names) {
        let transcript = match vha_core::transcript::load_transcript(asset_folder, &target.hash) {
            Ok(Some(transcript)) => transcript,
            _ => {
                skipped += 1;
                continue;
            }
        };
        let path = root.join(name);
        std::fs::write(&path, format.contents(&transcript).as_bytes())
            .map_err(|error| format!("{}: {error}", path.display()))?;
        written += 1;
    }
    Ok((written, skipped))
}

/// Status line for a finished subtitle export.
fn subtitle_export_note(format: SubtitleFormat, written: usize, skipped: usize) -> String {
    let label = format.label();
    if written == 0 {
        format!("字幕 ({label}): 文字起こしのある動画がありませんでした")
    } else if skipped > 0 {
        format!("字幕 ({label}) を書き出しました: {written} 件（{skipped} 件は文字起こしなし）")
    } else {
        format!("字幕 ({label}) を書き出しました: {written} 件")
    }
}

/// Start one subtitle export from the toolbar: open the async folder
/// picker (guarded so one dialog is up at a time), then write one
/// sidecar per target below the picked folder. A cancelled dialog does
/// nothing; the outcome lands in the status note.
fn start_subtitle_export(
    format: SubtitleFormat,
    hub: Value,
    hub_path: Signal<String>,
    items: Vec<GridItem>,
    display_indices: Arc<Vec<usize>>,
    selection: Signal<std::collections::HashSet<usize>>,
    mut dialog_open: Signal<bool>,
    mut note: Signal<String>,
) {
    if *dialog_open.read() {
        return;
    }
    dialog_open.set(true);
    let targets = subtitle_targets(&items, &display_indices, &selection.read());
    spawn(async move {
        let picked = rfd::AsyncFileDialog::new().pick_folder().await;
        dialog_open.set(false);
        let Some(handle) = picked else {
            return;
        };
        let Some(asset_folder) = hub_asset_folder(&hub_path.read(), &hub) else {
            note.set("字幕: ハブのフォルダが特定できません".to_string());
            return;
        };
        if targets.is_empty() {
            note.set("字幕: 対象がありません".to_string());
            return;
        }
        match export_subtitles(handle.path(), &asset_folder, &targets, format) {
            Ok((written, skipped)) => note.set(subtitle_export_note(format, written, skipped)),
            Err(error) => note.set(format!(
                "字幕 ({}) の書き出しに失敗しました: {error}",
                format.label()
            )),
        }
    });
}

/// Reveal a file in the OS file manager (the context menu's
/// エクスプローラーで表示): Windows selects the file in Explorer,
/// macOS reveals it in Finder, other platforms open its folder.
/// Best effort - a failed spawn has no UI surface here.
fn reveal_in_file_manager(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // `/select,"<path>"` must reach Explorer as one raw argument:
        // the default arg quoting would wrap the leading `/select,`
        // too and Explorer would treat the whole thing as a path.
        let _ = std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn();
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let folder = path.parent().unwrap_or(path);
        let _ = std::process::Command::new("xdg-open").arg(folder).spawn();
    }
}

/// Focus the details-pane rename editor for one item (the context
/// menu's 名前を変更… action). The pane's input id is
/// `rename-pane-{index}` while Details rows use
/// `rename-row-{index}`, so the menu focuses the pane editor even
/// when the same item is also mounted as a row. A few animation
/// frames of retry cover the pane not having rendered the item yet.
async fn focus_pane_rename(index: usize) {
    let script = format!(
        "const id = 'rename-pane-{index}'; \
         const tick = (tries) => {{ \
           const el = document.getElementById(id); \
           if (el) {{ el.focus(); return; }} \
           if (tries < 10) requestAnimationFrame(() => tick(tries + 1)); \
         }}; \
         tick(0);"
    );
    let _ = document::eval(&script).await;
}

/// Format a duration in seconds as `m:ss` or `h:mm:ss`, rounded to
/// the nearest second. Kept separate from the hub's stored display
/// text (floored) and the persons chip (`m:ss`, no hours rollover).
pub fn format_duration(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return "0:00".to_string();
    }
    let total = seconds.round() as u64;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Format a byte size with binary units, one decimal place. Kept
/// separate from the hub display and the statistics label, which both
/// print MB/GB.
pub fn format_file_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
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
pub(crate) fn folder_files_size_label(folder: &FolderItem) -> String {
    format_file_size_mb(folder.total_size)
}

pub(crate) fn folder_files_duration_label(folder: &FolderItem) -> String {
    format_length_folder(folder.total_duration)
}

/// Spike `ThumbGrid::visible_range`, ported with the windowed-spacer
/// virtualization approach.
pub fn visible_range(
    total: usize,
    first_visible_row: usize,
    visible_rows: usize,
    columns: usize,
) -> (usize, usize) {
    let columns = columns.max(1);
    let start = (first_visible_row * columns).min(total);
    let end = ((first_visible_row + visible_rows) * columns).min(total);
    (start, end.max(start))
}

pub(crate) const TILE_W: f64 = 240.0;
/// Tile-width zoom limits and step (`makeLarger`/`makeSmaller`).
/// The default is `TILE_W`; one press moves one step and the value
/// is clamped into `[TILE_W_MIN, TILE_W_MAX]` (the Angular zoom
/// bounds imgs-per-row instead, this is the equivalent continuous
/// bound for the fixed-width shell).
const TILE_W_MIN: f64 = 160.0;
const TILE_W_MAX: f64 = 480.0;
const TILE_W_STEP: f64 = 40.0;
const GRID_COLUMNS: usize = 4;
/// Tile-grid virtualizer row (px). Whole pixels only: the spacer is
/// `rows * GRID_ROW_H` and the window top is `first * GRID_ROW_H`, so
/// this must equal the rendered row pitch exactly. The tile content
/// is 135 (image) + 19.2 (caption line at fs-sm: 12px * line-height
/// 1.6) + 4 (caption margin) + 2*4 (tile padding, sp-2) + 2*1
/// (border) = 168.2 CSS at 125% DPI, against this 168px row. The
/// 0.2px line-box overflow is subpixel rounding (the glyph ink of the
/// 12px caption sits inside its em box with half-leading, and the
/// tile clips at the padding box 4px lower), so 168 stays the
/// smallest multiple of 8 without visible clipping. The grid style
/// pins `grid-auto-rows` to this constant so the row pitch never
/// follows the fractional text metric (Task 11 rescale; caption
/// metric re-measured in batch 3 Task 6).
const GRID_ROW_H: usize = 168;
const VISIBLE_ROWS: usize = 5;
const FILM_ROW_H: usize = 185;
/// Files rows are single text lines: Angular's `.element-container`
/// is 20px content with 5px padding top/bottom (`file.component.scss`),
/// so the fixed virtualizer row is 30px with one column.
const FILES_ROW_H: usize = 30;

/// Full-view assumed gallery width (px). Angular measures the
/// scroller width at runtime; the shell has no measured-width
/// mechanism, so the width is this fixed constant (recorded
/// deviation in the Slice 10 spec).
const FULL_GALLERY_W: f64 = 1000.0;
/// Full-view strip image height (px): the Filmstrip row image
/// height used by the existing Filmstrip rendering (140px). The
/// 185px `FILM_ROW_H` is that image plus caption/padding, so it
/// is deliberately not reused here.
const FULL_IMG_H: f64 = 140.0;
/// Full-view per-item pad (px): Angular's exact `+30` container
/// allowance (`full.component.html` height `rows * imgHeight + 30`,
/// commented there as the padding for the text). Not scaled:
/// 30px is an absolute text allowance and `FULL_IMG_H` already
/// matches Angular's strip height family.
const FULL_ROW_PAD: f64 = 30.0;
/// Nominal Full block height: one strip row plus pad
/// (140 + 30). Only the placeholder fixed-row tuple value for
/// Full — the variable prefix sums are authoritative there.
const FULL_NOMINAL_ROW_H: usize = 170;
/// Details fixed row height (Phase 3 Slice 11; per-mode heights
/// since the fix wave). Honest budget in CSS px, calibrated on
/// the Task 3 run-2 GUI measurements (125% DPI: text lines pitch
/// 29 physical px ≈ 23 CSS px — NOT the 18px Task 1 assumed —
/// input rects 35 physical px ≈ 28 CSS, notes textarea 76
/// physical px ≈ 61 CSS):
///   wrapper chrome (padding 4×2 + border 1×2)      10
///   rename pitch (input 28 + margin-bottom 4)      31
///   file-name line (ellipsis-capped, 1 line)       23
///   path line (ellipsis-capped, 1 line)            23
///   meta rows duration/size/resolution/
///     times-played 4 × 23                          92
///   year pitch (input 28 + stars margin)           31
///   stars pitch (button line + margins)            27
///   tags pitch (chips line 1× at full width)       32
///   add-tag input                                  28
///   notes (margin-top 6 + textarea 61)             67
///   subtotal                                      364
///   safety (≥ 1 line; also absorbs the selected
///     row's 2px border)                            26
///   = DETAILS_ROW_H                               390
/// Cross-check vs run 2: pre-cap B needed 383 (notes −104
/// physical px); the cap removes B's 2 extra fname/path lines
/// (2 × 23), and the times-played line + safety above cover the
/// remainder. NOT in budget (clip if engaged): optional
/// bitrate/fps rows (+23 each), the transient rename-error note
/// (~20 while shown), the play/replace buttons (hidden in rows).
const DETAILS_ROW_H: usize = 390;
/// Details2 fixed row height (Phase 3 Slice 11 fix wave): same
/// budget as `DETAILS_ROW_H` but the tags pitch is 83, not 32 —
/// at half width the observed fixture item's 7 chips (1 manual +
/// 6 auto-file tokens) wrap to 3 lines (measured label→input
/// pitch 104 physical px ≈ 83 CSS). Subtotal 415 + safety 25
/// (≥ 1 line) = 440. Cross-check vs run 2: pre-cap right-column
/// B needed 574 (notes −342 physical px); the fname/path
/// ellipsis cap removes 7 wrapped lines (fname 4→1, path 5→1;
/// 7 × 23 = 161), landing on this budget. Residual clip risks,
/// documented: >3 chip lines for longer token sets, optional
/// bitrate/fps rows, the transient rename-error note. Overflow
/// hidden clipping beyond the budget remains the recorded
/// deviation from Angular's auto height (spec Goal 3); the
/// details pane is auto-height and unaffected.
const DETAILS2_ROW_H: usize = 440;
/// Full scroll viewport height (px): `VISIBLE_ROWS` nominal
/// blocks (5 * 170), mirroring the fixed modes' 5-row window.
const FULL_VIEWPORT_H: f64 = 850.0;
/// Vertical padding (px, one side) of the shared File-row wrapper
/// (`padding:4px` in its style). Part of the Full height budget:
/// the rendered block must fit `full_row_height` INCLUDING this
/// padding and the wrapper border (see `full_title_height`).
const FULL_WRAPPER_PAD: f64 = 4.0;

/// Tile-grid column count for a measured viewport width: floor
/// division by the tile width, at least one column. Degenerate
/// inputs (no measurement yet, NaN, a non-positive tile width) fall
/// back to one column; the caller substitutes the nominal
/// `GRID_COLUMNS * TILE_W` width when nothing is measured yet.
pub fn grid_columns_for(avail_w: f64, tile_w: f64) -> usize {
    if !avail_w.is_finite() || !tile_w.is_finite() || tile_w <= 0.0 {
        return 1;
    }
    ((avail_w / tile_w).floor() as usize).max(1)
}

/// Next tile width for one zoom press: one `TILE_W_STEP` larger or
/// smaller, clamped into `[TILE_W_MIN, TILE_W_MAX]`. A non-finite
/// current value (never written by the app) restarts from the
/// default `TILE_W`. The shell stores this once in a Signal; it is
/// not persisted (Angular keeps imgs-per-row in memory too).
pub(crate) fn next_tile_width(current: f64, larger: bool) -> f64 {
    let base = if current.is_finite() { current } else { TILE_W };
    let stepped = if larger {
        base + TILE_W_STEP
    } else {
        base - TILE_W_STEP
    };
    stepped.clamp(TILE_W_MIN, TILE_W_MAX)
}

/// Content width of a thumbnail inside a grid tile: the tile width
/// minus the tile's horizontal padding (4px per side at the normal
/// density, none in compact view). Matches the pre-zoom fixed
/// 240 - 8 = 232px exactly at the default tile width.
pub(crate) fn thumbnail_image_width(tile_w: f64, compact_view: bool) -> f64 {
    let pad = if compact_view { 0.0 } else { 4.0 };
    (tile_w - 2.0 * pad).max(1.0)
}

/// Virtualizer row height for the Thumbnail/Clips tile grid. Image
/// height stays the fixed 135px (the screenshot aspect is preserved
/// by `object-fit: cover`, only the width follows the zoom), plus
/// the caption line (fs-sm 12px * line-height 1.6 = 19.2), its 4px
/// margin (0 in compact view), the optional auto-tags line (same
/// 19.2, `showTags`), the tile padding (2*4, 0 compact) and the
/// 1px border pair. Rounded to whole pixels; the default inputs
/// reproduce the pre-existing 168px row exactly (168.2 rounded).
pub(crate) fn thumbnail_row_height(compact_view: bool, show_tags: bool) -> usize {
    let pad: f64 = if compact_view { 0.0 } else { 4.0 };
    let caption_margin: f64 = if compact_view { 0.0 } else { 4.0 };
    let caption: f64 = 19.2;
    let tags: f64 = if show_tags { 19.2 } else { 0.0 };
    (135.0 + caption + caption_margin + tags + 2.0 * pad + 2.0).round() as usize
}

/// Visible virtualizer rows for a measured viewport height: floor
/// division by the row pitch, at least one row. Degenerate inputs
/// (no measurement yet, NaN, a zero row height) fall back to one
/// row; the caller substitutes the nominal `VISIBLE_ROWS * row_h`
/// height when nothing is measured yet.
pub fn visible_rows_for(avail_h: f64, row_h: usize) -> usize {
    if !avail_h.is_finite() || avail_h <= 0.0 || row_h == 0 {
        return 1;
    }
    ((avail_h / row_h as f64).floor() as usize).max(1)
}

/// Scroll-container height for a measured available height: at least
/// one full row (`row_h`), otherwise the measured value. Below one row
/// the page scrolls instead - accepted, since the chrome above the
/// grid can be taller than a small window. NaN falls back to one row.
pub fn grid_viewport_height(avail: f64, row_h: usize) -> f64 {
    let row = row_h.max(1) as f64;
    if !avail.is_finite() {
        return row;
    }
    avail.max(row)
}

/// Fixed-row virtualizer geometry per mode: `(columns, row_height)`.
/// Thumbnail/Clips are the 4-column tile grid, Filmstrip and Files
/// are single-column row lists (Files rows are short text rows).
/// Full is single-column with the nominal minimum block height;
/// its real heights are variable (see `full_prefix_heights`).
/// Details/Details2 are the meta-editor rows (Slice 11): one
/// column, or two at half width, at the per-mode fixed heights
/// `DETAILS_ROW_H` / `DETAILS2_ROW_H` (fix wave).
pub(crate) fn grid_geometry(mode: ViewMode) -> (usize, usize) {
    match mode {
        ViewMode::Thumbnail | ViewMode::Clips => (GRID_COLUMNS, GRID_ROW_H),
        ViewMode::Filmstrip => (1, FILM_ROW_H),
        ViewMode::Files => (1, FILES_ROW_H),
        ViewMode::Full => (1, FULL_NOMINAL_ROW_H),
        ViewMode::Details => (1, DETAILS_ROW_H),
        ViewMode::Details2 => (2, DETAILS2_ROW_H),
    }
}

/// Thumbs per Full strip row: Angular `render()` computes
/// `floor(metaWidth / (imgHeight * 16/9)) || 1` (never zero).
/// With the constants above: `floor(1000 / (140 * 16/9)) = 4`.
pub(crate) fn full_per_row() -> usize {
    ((FULL_GALLERY_W / full_img_w()).floor() as usize).max(1)
}

/// Full strip thumbnail width (px): `FULL_IMG_H * 16/9` (the
/// 16:9 frame of a 140px-tall strip image; 248.888…px).
pub(crate) fn full_img_w() -> f64 {
    FULL_IMG_H * 16.0 / 9.0
}

/// Rendered Full strip width (px): `per_row * img_w` (Angular's
/// `computedWidth`; 4 * 248.888… = 995.555…px). Strip divs are
/// rendered at exactly this width so click fractions divide by a
/// known constant, mirroring the Thumbnail tile's fixed `TILE_W`.
pub(crate) fn full_computed_width() -> f64 {
    full_img_w() * full_per_row() as f64
}

/// Strip rows for one Full item: `ceil(max(screens, 1) / per_row)`
/// (photo screens = 1 and screens = 0 both take one strip row;
/// core copies the photo thumbnail into `filmstrips/<hash>.jpg`,
/// so photos render exactly like videos here).
pub(crate) fn full_strip_rows(screens: u64) -> usize {
    screens.max(1).div_ceil(full_per_row() as u64) as usize
}

/// Height of one Full item block: `rows * FULL_IMG_H +
/// FULL_ROW_PAD`. This is the ONLY height source for Full blocks
/// (the prefix sums and the rendered wrapper height both derive
/// from it) — never `grid_geometry(Full)`'s nominal `(1, 170)` or
/// the fixed-row `row_h`.
pub(crate) fn full_row_height(screens: u64) -> f64 {
    full_strip_rows(screens) as f64 * FULL_IMG_H + FULL_ROW_PAD
}

/// Title-area height (px) inside a rendered Full block, given the
/// wrapper's border width (1px unselected, 2px selected/batch).
/// Height arithmetic (wrapper is `box-sizing: border-box` with
/// `padding: 4px` per side and sits at exactly `full_row_height`):
/// `full_row_height = 2*border + 2*FULL_WRAPPER_PAD (chrome) +
/// rows*FULL_IMG_H (strips) + title`, so the title gets
/// `FULL_ROW_PAD - chrome` = 20px at 1px border, 18px at 2px —
/// the pad was Angular's text allowance, minus our wrapper chrome.
pub(crate) fn full_title_height(border_px: f64) -> f64 {
    FULL_ROW_PAD - (2.0 * FULL_WRAPPER_PAD + 2.0 * border_px)
}

/// Prefix sums over per-item Full heights for a screens list in
/// display order: `prefix[0] = 0.0`, `prefix[i + 1] = prefix[i] +
/// full_row_height(screens[i])`, so `prefix[i]` is item `i`'s top
/// offset and the last entry is the total spacer height. An empty
/// list yields `[0.0]`.
///
/// The caller passes each display row's `screens`. In Full mode
/// the rows are File rows only — the folder stage is inactive
/// (`folder_stage_active` excludes Full), so no Folder/UP
/// synthetic ever needs a height here.
pub(crate) fn full_prefix_heights(screens: &[u64]) -> Vec<f64> {
    let mut prefix = Vec::with_capacity(screens.len() + 1);
    prefix.push(0.0);
    for &screens in screens {
        let next = prefix.last().copied().unwrap_or(0.0) + full_row_height(screens);
        prefix.push(next);
    }
    prefix
}

/// Visible Full window `(start, end)` (end exclusive) for a
/// `scroll_top`/`viewport_h` pixel pair over prefix sums from
/// `full_prefix_heights` (precondition: monotonically increasing,
/// as those sums are). Binary search via `partition_point`: the
/// raw start is the first item with `prefix[i + 1] > scroll_top`,
/// the raw end is the first item whose top is at or past
/// `scroll_top + viewport_h` (items with `prefix[i] <
/// scroll_top + viewport_h`). Both are clamped to the item range
/// (scrolling past the end lands on the last item), and the
/// ±1 overscan is applied HERE — callers must not add it again.
/// Negative/NaN scroll or viewport inputs clamp to 0; an empty
/// prefix (or `[0.0]`) yields `(0, 0)`.
pub(crate) fn full_visible_window(prefix: &[f64], scroll_top: f64, viewport_h: f64) -> (usize, usize) {
    let items = prefix.len().saturating_sub(1);
    if items == 0 {
        return (0, 0);
    }
    let scroll_top = scroll_top.max(0.0);
    let bottom = scroll_top + viewport_h.max(0.0);
    let mut start = prefix[1..].partition_point(|&edge| edge <= scroll_top);
    if start >= items {
        start = items - 1;
    }
    let mut end = prefix.partition_point(|&edge| edge < bottom).min(items);
    if end <= start {
        end = (start + 1).min(items);
    }
    (start.saturating_sub(1), (end + 1).min(items))
}

/// Thumb index for a click on strip row `strip_row` at horizontal
/// fraction `frac_x` of the strip: `strip_row * per_row +
/// floor(frac_x * per_row)`, clamped to `screens - 1` (and
/// `screens == 0` yields 0). `frac_x` is clamped to `[0, 1]`
/// first (the existing scrub handlers clamp the same way), so
/// exactly 1.0 spills to the next strip row's first thumb per
/// the literal formula. Consumed by the Full per-strip
/// Ctrl+Shift+click handlers (Task 2): `strip_row` comes from the
/// handler attached to that strip div, `frac_x` from the click's
/// element-relative x over the strip's fixed computed width.
pub(crate) fn full_thumb_index_at(screens: u64, strip_row: usize, frac_x: f64) -> usize {
    if screens == 0 {
        return 0;
    }
    let per_row = full_per_row() as u64;
    let column = (frac_x.clamp(0.0, 1.0) * per_row as f64).floor() as u64;
    let index = (strip_row as u64)
        .saturating_mul(per_row)
        .saturating_add(column);
    index.min(screens - 1) as usize
}

/// Whether the folder-view stage (Slice 8) applies: `showFolders`
/// on AND the view is one of Angular's folder-capable set
/// (Thumbnail / Files / Clips — `breadcrumbs.component.html` gate).
/// Filmstrip never collapses.
pub(crate) fn folder_stage_active(show_folders: bool, mode: ViewMode) -> bool {
    show_folders && matches!(mode, ViewMode::Thumbnail | ViewMode::Files | ViewMode::Clips)
}

/// Breadcrumb chips for a nav path in core `partialPath` format
/// (`""` = root, `"/sub"`, `"/sub/inner"`): one `(label, prefix)`
/// per non-empty segment, prefixes cumulative (`"/sub"`,
/// `"/sub/inner"`). Root yields no chips (the Home chip alone
/// renders). Clicking a chip sets `folder_path` to its prefix.
pub(crate) fn breadcrumb_chips(nav_path: &str) -> Vec<(String, String)> {
    let mut chips = Vec::new();
    let mut prefix = String::new();
    for segment in nav_path.split('/').filter(|segment| !segment.is_empty()) {
        prefix = format!("{prefix}/{segment}");
        chips.push((segment.to_string(), prefix.clone()));
    }
    chips
}

/// Folder navigation path after a `showFolders` toggle: turning
/// the toggle OFF clears the path (Angular `home.component.ts`
/// showFolders branch; a stale prefix would yield an empty grid
/// once folders collapse again); turning it ON keeps the current
/// path (the toolbar only flips the toggle, so this is normally
/// `""` already).
pub(crate) fn folder_path_after_show_folders_toggle(
    current_path: &str,
    show_folders_next: bool,
) -> String {
    if show_folders_next {
        current_path.to_string()
    } else {
        String::new()
    }
}

/// Hub `images` indices of the real file rows in a display-row
/// slice, in row order. Folder/UP synthetics contribute nothing:
/// they are navigation-only and must never enter batch selection
/// (Select-all-visible target) or any open path.
pub(crate) fn row_file_indices(rows: &[GridRow]) -> Vec<usize> {
    rows.iter()
        .filter_map(|row| match row {
            GridRow::File(item) => Some(item.index),
            GridRow::Folder(_) | GridRow::Up { .. } => None,
        })
        .collect()
}

/// One tag-filter kind row (Phase 3 Slice 3, Task 4): the kind
/// label, the active filter chips (one `×` per token + a clear-all
/// button, shown only while the set is non-empty), and — only
/// while the kind's settings toggle is on — a typed input (local
/// Signal per row): Enter adds the trimmed, deduped token,
/// Backspace on an empty draft pops the last token, Esc clears the
/// draft. The chips row is driven by the App-owned set Signal
/// passed in (union/intersection/exclusion).
#[component]
fn TagFilterRow(
    label: &'static str,
    input_id: &'static str,
    placeholder: &'static str,
    clear_aria: &'static str,
    set: Signal<Vec<String>>,
    toggle_on: bool,
    /// App-owned registry of mounted search inputs, keyed by input id.
    /// Each row inserts its input's handle on mount; HomeView's
    /// one-shot focus effect (shortcut `focusOnFile`/`focusOnMagic`/
    /// `fuzzySearch`) looks the requested id up here.
    mounted_inputs: Signal<std::collections::HashMap<&'static str, std::rc::Rc<MountedData>>>,
    /// When true, Enter splits the draft on whitespace and adds each
    /// piece as its own token (transcript search: whitespace-separated
    /// AND terms). Tag rows keep the whole draft so tags with spaces
    /// stay intact.
    #[props(default)]
    split_whitespace: bool,
) -> Element {
    let set = set;
    let draft = use_signal(String::new);
    let tokens = set.read().clone();
    let draft_now = draft.read().clone();
    let visible = !tokens.is_empty() || toggle_on;
    rsx! {
        div {
            style: if visible {
                "display: flex; gap: 6px; align-items: center; margin-bottom: 4px; flex-wrap: wrap;"
            } else {
                "display: none;"
            },
            if visible {
                span { style: "font-weight: bold; font-size: 12px;", "{label}" }
            }
            if !tokens.is_empty() {
                for token in tokens {
                    {
                        let token_name = token.clone();
                        let remove_aria = format!("remove {token_name}");
                        let mut remove_set = set;
                        rsx! {
                            span {
                                key: "{token_name}",
                                class: "filter-chip",
                                "{token_name}"
                                button {
                                    title: "フィルターを削除",
                                    "aria-label": "{remove_aria}",
                                    class: "btn",
                                    onclick: move |_| {
                                        remove_set.write().retain(|existing| existing != &token_name);
                                    },
                                    "×"
                                }
                            }
                        }
                    }
                }
                {
                    let mut clear_set = set;
                    rsx! {
                        button {
                            title: "このフィルターをすべてクリア",
                            "aria-label": "{clear_aria}",
                            class: "btn",
                            onclick: move |_| clear_set.set(Vec::new()),
                            "クリア"
                        }
                    }
                }
            }
            if toggle_on {
                {
                    let mut input_draft = draft;
                    let mut enter_set = set;
                    let mut enter_draft = draft;
                    let mut mounted_input = mounted_inputs;
                    rsx! {
                        input {
                            id: "{input_id}",
                            "aria-label": "{input_id}",
                            r#type: "text",
                            placeholder: "{placeholder}",
                            onmounted: move |e: MountedEvent| {
                                mounted_input.write().insert(input_id, e.data());
                            },
                            value: "{draft_now}",
                            oninput: move |e: FormEvent| input_draft.set(e.value()),
                            onkeydown: move |e: KeyboardEvent| {
                                match e.key() {
                                    Key::Enter => {
                                        let raw = enter_draft.read().clone();
                                        let mut guard = enter_set.write();
                                        let added = if split_whitespace {
                                            // Every piece attempted (no short-circuit,
                                            // so later pieces still add after a
                                            // duplicate).
                                            raw.split_whitespace().fold(false, |any, piece| {
                                                add_filter_token(&mut guard, piece) || any
                                            })
                                        } else {
                                            add_filter_token(&mut guard, &raw)
                                        };
                                        if added {
                                            drop(guard);
                                            enter_draft.set(String::new());
                                        }
                                    }
                                    Key::Backspace => {
                                        if enter_draft.read().is_empty() {
                                            let mut guard = enter_set.write();
                                            pop_last_filter_token(&mut guard);
                                        }
                                    }
                                    Key::Escape => enter_draft.set(String::new()),
                                    _ => {}
                                }
                            },
                            class: "field search-input",
                        }
                    }
                }
            }
        }
    }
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
fn FolderTile(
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
            "aria-label": "フォルダを開く: {folder_name_key}",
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
fn UpTile(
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
            "aria-label": "上のフォルダへ戻る",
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
fn FolderFilesRow(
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
            "aria-label": "フォルダを開く: {folder_name_key}",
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
fn UpFilesRow(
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
            "aria-label": "上のフォルダへ戻る",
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

/// Reusable metadata editor for one hub item (Phase 3 Slice 11,
/// Task 1: extracted from the slice-9 details pane; Task 2 adds
/// the row `compact` variant). Renders, in pane order: rename
/// input (+ local error note), file-name/path lines, the
/// toggle-gated meta visibility rows, the year input, the stars
/// widget, the tag chips + add-tag input, the notes textarea, the
/// open (play/photo) button, and the thumbnail-replace button.
///
/// FACE STRIP DEVIATION (recorded omission, Slice 11): Angular's
/// details rows embed each item's face strip (`app-meta-item`);
/// this slice renders NO face strip — neither in the pane nor in
/// Details rows (spec Non-goals). Persons remain reachable via
/// the sidebar/persons screen only.
///
/// Props carry the editor state exactly as the pane held it: the
/// item clone, the caller-derived display strings (`path_text`,
/// `chips`, `tag_suggestion`), the shared index-keyed WIP
/// Signals (`year_wip`/`notes_wip`/`rename_wip`/`tag_input`/
/// `tag_note` — `editor_display` shows a WIP only for its own
/// index, so switching items re-seeds every editor with no
/// render-time sync writes), the shared tag-editor Signals, the
/// App mutation callbacks, and the meta-toggle bools. Item-local
/// display text (stars label, rename error note, tag input/note
/// values) is derived here from the item/prop Signals exactly as
/// the pane derived it before the extraction. The rename error
/// note is additionally scoped to the attempting editor instance
/// (`rename_attempt`: item index + row/pane source, Task 2 +
/// fix wave) so sibling rows AND the same-item pane do not echo
/// the same failure.
///
/// `compact` (Task 2 row variant — Details/Details2 rows only;
/// the pane passes `false` and renders exactly as before):
/// resets the UA paragraph margins on the `<p>` meta lines,
/// single-line ellipsis-caps the file-name/path lines (fix wave,
/// so the per-mode fixed row budget is path-length independent),
/// and hides the
/// open (play/photo) + thumbnail-replace buttons — the row's own
/// click/double-click already selects/opens, and
/// thumbnail-replace stays pane-only. `on_open` is still passed
/// in rows but unused while compact.
///
/// Event containment (fix wave 2, final review): every text
/// control (rename/year/tag inputs, notes textarea) stops click
/// AND double-click propagation, and star/chip controls stop
/// double-click — so editing gestures inside a Details row never
/// reach the row wrapper's select/batch-toggle/open handlers
/// (double-clicking a word used to open the item mid-edit;
/// clicking the tag input in batch mode used to toggle that
/// row's selection). Clicks on the thumbnail block and on row
/// text outside controls keep the wrapper behavior (select /
/// batch toggle / dblclick-open). In the pane these stops are
/// harmless (no wrapper ancestor).
#[component]
fn MetaEditor(
    item: GridItem,
    path_text: String,
    chips: Vec<TagChip>,
    tag_suggestion: Option<String>,
    batch_on: bool,
    selection_indices: Vec<usize>,
    /// Index-keyed tag-input WIP (`Some((index, text))` while
    /// that item's add-tag input is being typed into).
    tag_input: Signal<Option<(usize, String)>>,
    /// Index-keyed add-tag note WIP (same pattern as `tag_input`).
    tag_note: Signal<Option<(usize, String)>>,
    picker_tag: Signal<Option<String>>,
    picker_pos: Signal<(f64, f64)>,
    tag_intersection: Signal<Vec<String>>,
    tag_exclusion: Signal<Vec<String>>,
    year_wip: Signal<Option<(usize, String)>>,
    notes_wip: Signal<Option<(usize, String)>>,
    rename_wip: Signal<Option<(usize, String)>>,
    rename_note_cleared: Signal<String>,
    rename_attempts: Signal<u64>,
    /// Attempting editor instance of the last submitted rename
    /// (`Some((hub index, is_row))`, Task 2 + fix wave): scopes
    /// `rename_error_display_for` to that editor instance only
    /// (same item + same row/pane source).
    rename_attempt: Signal<Option<(usize, bool)>>,
    status_note: Signal<String>,
    on_meta_mutate: EventHandler<MetaMutation>,
    on_tag_mutate: EventHandler<TagMutation>,
    on_tag_filter_autoset: EventHandler<TagSort>,
    on_open: EventHandler<(usize, Option<usize>)>,
    /// Row compact-spacing variant (Slice 11, Task 2): `true`
    /// only in Details/Details2 rows — `<p>` margins reset
    /// (file-name/path lines also single-line ellipsis-capped,
    /// fix wave), the open/replace buttons hidden, and this
    /// editor's rename attempts tagged row-sourced (see the
    /// component doc).
    compact: bool,
    manual_tags_on: bool,
    show_video_notes_on: bool,
    meta_show_duration_on: bool,
    meta_show_size_on: bool,
    meta_show_resolution_on: bool,
    meta_show_bitrate_on: bool,
    meta_show_fps_on: bool,
    meta_show_times_played_on: bool,
    meta_show_year_on: bool,
) -> Element {
    // Item-local display derivations moved verbatim from the pane
    // (rename error additionally attempt-instance-scoped: same
    // item + same row/pane source as the attempt, Task 2 + fix wave).
    let status_note_now = status_note.read().clone();
    let rename_error_display = rename_error_display_for(
        &status_note_now,
        &*rename_note_cleared.read(),
        *rename_attempt.read(),
        item.index,
        compact,
    );
    let selected_stars_text = if item.stars >= 5.5 {
        "\u{2665} (\u{304a}\u{6c17}\u{306b}\u{5165}\u{308a})".to_string()
    } else {
        item.stars.to_string()
    };
    // Index-keyed tag WIPs (Task 2): this item sees its own
    // in-progress input/note only; other items derive "" (the
    // `editor_display` stored-fallback with an empty stored text).
    let tag_input_now = editor_display(&tag_input.read(), item.index, "");
    let tag_note_now = editor_display(&tag_note.read(), item.index, "");
    // Compact row variant (Task 2): UA `<p>` margins reset in
    // Details rows only; the pane keeps its default margins
    // (empty style — pane rendering unchanged).
    let meta_p_style = if compact { "margin: 0;" } else { "" };
    // Width-driven wrap cap (fix wave, probe (b)): in compact
    // rows the file-name/path lines are single-line with ellipsis,
    // so the fixed row budget is path-length independent (at
    // Details2 half width an uncapped long path wrapped to 5
    // lines and pushed year/stars/tags/notes out of the row).
    // Pane keeps the uncapped wrapping lines.
    let meta_p_cap_style = if compact {
        "margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;"
    } else {
        ""
    };
    // `display: contents` wrapper (rsx fragments are not
    // available in this Dioxus version): the wrapper generates
    // no box, so the editor's children lay out exactly as they
    // did directly inside the pane div before the extraction.
    rsx! {
        div {
            style: "display: contents;",
            {
                // Rename input (Slice 9, Task 2; Angular
                // meta.component rename field): seeded
                // from cleanName (focus shows the stored
                // value via `editor_display`), Enter sends
                // the FULL new file name (extension
                // preserved by `rename_new_file_name` —
                // never re-appended here), Esc/blur
                // revert with no callback. Click/keydown
                // stop_propagation follows the persons
                // rename precedent.
                let rename_index = item.index;
                let rename_stored = item.clean_name.clone();
                let rename_file_name = item.file_name.clone();
                let rename_display = editor_display(&rename_wip.read(), rename_index, &rename_stored);
                let rename_error_text = rename_error_display.clone();
                let mut rename_input_wip = rename_wip;
                let mut rename_input_cleared = rename_note_cleared;
                let rename_input_status = status_note_now.clone();
                let mut rename_key_wip = rename_wip;
                let mut rename_key_cleared = rename_note_cleared;
                let mut rename_key_attempts = rename_attempts;
                let mut rename_key_attempt = rename_attempt;
                let rename_key_is_row = compact;
                let rename_key_status = status_note_now.clone();
                let rename_key_stored = rename_stored.clone();
                let rename_key_file = rename_file_name.clone();
                let rename_key_meta = on_meta_mutate;
                let mut rename_blur_wip = rename_wip;
                let mut rename_blur_cleared = rename_note_cleared;
                let rename_blur_status = status_note_now.clone();
                let mut rename_focus_cleared = rename_note_cleared;
                let rename_focus_status = status_note_now.clone();
                rsx! {
                    div { style: "margin-bottom: 4px;",
                        input {
                            key: "rename-{rename_index}",
                            // Pane vs row ids: the context menu's
                            // 名前を変更… focuses the pane editor
                            // (`focus_pane_rename`) even when the same
                            // item is also mounted as a Details row.
                            id: if compact {
                                format!("rename-row-{rename_index}")
                            } else {
                                format!("rename-pane-{rename_index}")
                            },
                            "aria-label": "名前を変更",
                            title: "Enter: ファイル名を変更 / Esc・フォーカス外し: キャンセル",
                            r#type: "text",
                            value: "{rename_display}",
                            onclick: move |e: MouseEvent| e.stop_propagation(),
                            // Fix wave 2 (final review): never let a
                            // double-click in a text control bubble to
                            // the row wrapper's dblclick-open.
                            ondoubleclick: move |e: MouseEvent| e.stop_propagation(),
                            onfocus: move |_| rename_focus_cleared.set(rename_focus_status.clone()),
                            oninput: move |e: FormEvent| {
                                rename_input_wip.set(Some((rename_index, e.value())));
                                rename_input_cleared.set(rename_input_status.clone());
                            },
                            onkeydown: move |e: KeyboardEvent| {
                                e.stop_propagation();
                                match e.key() {
                                    Key::Enter => {
                                        let current = editor_display(&rename_key_wip.read(), rename_index, &rename_key_stored);
                                        let trimmed = current.trim().to_string();
                                        if !trimmed.is_empty() && trimmed != rename_key_stored {
                                            let new_file_name = rename_new_file_name(&trimmed, &rename_key_file);
                                            let next_attempt = *rename_key_attempts.read() + 1;
                                            rename_key_attempts.set(next_attempt);
                                            // Scope the coming failure note
                                            // to THIS editor instance: same
                                            // item + same row/pane source
                                            // (Task 2; probe (d) fix wave).
                                            rename_key_attempt.set(Some((rename_index, rename_key_is_row)));
                                            // Sentinel token (never equal to a
                                            // status string): the reply failure
                                            // note shows afresh even when it
                                            // repeats the same errMsg key.
                                            rename_key_cleared.set(format!("\u{1}rename-attempt-{next_attempt}"));
                                            rename_key_wip.set(Some((rename_index, trimmed)));
                                            rename_key_meta.call(MetaMutation::Rename {
                                                index: rename_index,
                                                new_file_name,
                                            });
                                        }
                                    }
                                    Key::Escape => {
                                        rename_key_wip.set(None);
                                        rename_key_cleared.set(rename_key_status.clone());
                                    }
                                    _ => {}
                                }
                            },
                            onblur: move |_| {
                                rename_blur_wip.set(None);
                                rename_blur_cleared.set(rename_blur_status.clone());
                            },
                            style: "width: 100%; box-sizing: border-box; padding: 4px; font-weight: bold;",
                        }
                        if !rename_error_text.is_empty() {
                            div { class: "meta text-danger", style: "margin-top: 2px;", "{rename_error_text}" }
                        }
                    }
                }
            }
            p { style: "{meta_p_cap_style}", strong { "ファイル名: " } "{item.file_name}" }
            p { style: "{meta_p_cap_style}", strong { "パス: " } "{path_text}" }
            if meta_show_duration_on && show_duration_row(&item) {
                p { style: "{meta_p_style}", strong { "長さ: " } "{format_duration(item.duration)} ({item.duration:.1} 秒)" }
            }
            if meta_show_size_on {
                p { style: "{meta_p_style}", strong { "サイズ: " } "{format_file_size(item.file_size)}" }
            }
            if meta_show_resolution_on {
                p { style: "{meta_p_style}", strong { "解像度: " } "{item.width}×{item.height}" }
            }
            if meta_show_bitrate_on {
                p { style: "{meta_p_style}", strong { "ビットレート: " } "{bitrate_label(item.bitrate)}" }
            }
            if meta_show_fps_on && item.fps != 0.0 {
                p { style: "{meta_p_style}", strong { "FPS: " } "{item.fps} fps" }
            }
            if meta_show_times_played_on && item.times_played > 0 {
                p { style: "{meta_p_style}", strong { "再生回数: " } "{item.times_played}" }
            }
            if meta_show_year_on {
                {
                    // Year input (Slice 9, Task 2; Angular
                    // meta.ts validateYear/preventUnwanted-
                    // Keypress/autoFillYear): click on empty
                    // fills "2000" into the input ONLY (not
                    // committed — carry-forward ruling);
                    // `. e - +` keys are prevented; Enter/
                    // blur commit via `validate_year_input`;
                    // Esc reverts to the stored value.
                    let year_index = item.index;
                    let year_stored = item.year.map(|y| y.to_string()).unwrap_or_default();
                    let year_display = editor_display(&year_wip.read(), year_index, &year_stored);
                    let mut year_click_wip = year_wip;
                    let year_click_display = year_display.clone();
                    let mut year_input_wip = year_wip;
                    let mut year_key_wip = year_wip;
                    let year_key_stored = year_stored.clone();
                    let year_key_meta = on_meta_mutate;
                    let mut year_blur_wip = year_wip;
                    let year_blur_meta = on_meta_mutate;
                    rsx! {
                        p { style: "{meta_p_style}", strong { "年: " }
                            input {
                                key: "year-{year_index}",
                                "aria-label": "年",
                                r#type: "text",
                                placeholder: "YYYY",
                                value: "{year_display}",
                                onclick: move |e: MouseEvent| {
                                    e.stop_propagation();
                                    if year_click_display.is_empty() {
                                        year_click_wip.set(Some((year_index, "2000".to_string())));
                                    }
                                },
                                // Fix wave 2: dblclick stops here too
                                // (row wrapper open must not fire).
                                ondoubleclick: move |e: MouseEvent| e.stop_propagation(),
                                oninput: move |e: FormEvent| {
                                    year_input_wip.set(Some((year_index, e.value())));
                                },
                                onkeydown: move |e: KeyboardEvent| {
                                    if year_key_is_blocked(&e.key()) {
                                        e.prevent_default();
                                        return;
                                    }
                                    match e.key() {
                                        Key::Enter => {
                                            let current = editor_display(&year_key_wip.read(), year_index, &year_key_stored);
                                            year_key_meta.call(MetaMutation::SetYear {
                                                index: year_index,
                                                year: validate_year_input(&current),
                                            });
                                            year_key_wip.set(None);
                                        }
                                        Key::Escape => year_key_wip.set(None),
                                        _ => {}
                                    }
                                },
                                onblur: move |_| {
                                    let snapshot = year_blur_wip.read().clone();
                                    if let Some((wip_index, text)) = snapshot {
                                        if wip_index == year_index {
                                            year_blur_meta.call(MetaMutation::SetYear {
                                                index: year_index,
                                                year: validate_year_input(&text),
                                            });
                                            year_blur_wip.set(None);
                                        }
                                    }
                                },
                                style: "width: 80px; padding: 4px;",
                            }
                        }
                    }
                }
            }
            {
                // Stars widget (Slice 9, Task 2; Angular
                // meta.html star buttons 1.5..5.5): lit at
                // `stars > 1..5`; clicking the current
                // rating sends 0.5 (`star_rating_for_click`).
                let stars_index = item.index;
                let stars_current = item.stars;
                let stars_meta = on_meta_mutate;
                let stars_text = selected_stars_text.clone();
                rsx! {
                    div { style: "display: flex; align-items: center; gap: 2px; margin: 4px 0;",
                        strong { "スター: " }
                        for (button_value, threshold) in [(1.5, 1.0), (2.5, 2.0), (3.5, 3.0), (4.5, 4.0), (5.5, 5.0)] {
                            {
                                let lit = star_button_lit(stars_current, threshold);
                                let glyph = if lit { "★" } else { "☆" };
                                let star_class = if lit { "star is-lit" } else { "star" };
                                let click_value = button_value;
                                let click_current = stars_current;
                                let click_index = stars_index;
                                let mutate = stars_meta;
                                // Lit/unlit colors are the --star / --text-muted
                                // tokens (contrast-checked by the token gate).
                                rsx! {
                                    button {
                                        key: "star-{click_value}",
                                        title: "{click_value}",
                                        "aria-label": "スター {click_value}",
                                        class: "icon-btn {star_class}",
                                        onclick: move |e: MouseEvent| {
                                            e.stop_propagation();
                                            mutate.call(MetaMutation::SetStars {
                                                index: click_index,
                                                stars: star_rating_for_click(click_current, click_value),
                                            });
                                        },
                                        // Fix wave 2: rapid double-clicks
                                        // on a star must not reach the row
                                        // wrapper's dblclick-open either.
                                        ondoubleclick: move |e: MouseEvent| e.stop_propagation(),
                                        "{glyph}"
                                    }
                                }
                            }
                        }
                        span { class: "meta", style: "margin-left: 4px;", "{stars_text}" }
                    }
                }
            }
            if !chips.is_empty() {
                div {
                    class: "tray",
                    style: "margin-top: 4px;",
                    strong { "タグ: " }
                    for chip in chips {
                        {
                            let is_manual = chip.source == TagSource::Manual;
                            let chip_title = if is_manual {
                                "クリック: フィルターに追加 / Shift+クリック: 除外に追加 / 右クリック・色ボタン: 色を変更"
                            } else {
                                "クリック: フィルターに追加 / Shift+クリック: 除外に追加"
                            };
                            let removable = chip.removable;
                            let chip_bg = chip.color.clone();
                            let chip_fg = tag_text_color(&chip.color);
                            let chip_name = chip.name.clone();
                            let click_name = chip.name.clone();
                            let context_name = chip.name.clone();
                            let palette_name = chip.name.clone();
                            let remove_name = chip.name.clone();
                            let displayed_index = item.index;
                            let chip_batch = batch_on;
                            let chip_selection = selection_indices.clone();
                            let chip_mutate = on_tag_mutate;
                            let chip_mutate_remove = on_tag_mutate;
                            let chip_autoset = on_tag_filter_autoset;
                            let mut chip_intersection = tag_intersection;
                            let mut chip_exclusion = tag_exclusion;
                            let mut context_picker = picker_tag;
                            let mut context_pos = picker_pos;
                            let mut palette_picker = picker_tag;
                            let mut palette_pos = picker_pos;
                            rsx! {
                                span {
                                    key: "{chip_name}",
                                    title: "{chip_title}",
                                    class: "chip-tag",
                                    // Data-driven tag colors stay inline; shape
                                    // and typography come from `.chip-tag`.
                                    style: format!("background: {chip_bg}; color: {chip_fg};"),
                                    onclick: move |e: MouseEvent| {
                                        e.stop_propagation();
                                        let modifiers = e.modifiers();
                                        // Gesture precedence: batch > Alt-remove-batch >
                                        // Shift-exclusion > plain. In batch mode the
                                        // mutation targets the SELECTION indices.
                                        if chip_batch {
                                            if chip_selection.is_empty() {
                                                return;
                                            }
                                            let mutation = if modifiers.contains(Modifiers::ALT) {
                                                TagMutation::RemoveTag {
                                                    indices: chip_selection.clone(),
                                                    tag: click_name.clone(),
                                                }
                                            } else {
                                                TagMutation::AddTag {
                                                    indices: chip_selection.clone(),
                                                    tag: click_name.clone(),
                                                }
                                            };
                                            chip_mutate.call(mutation);
                                        } else if modifiers.contains(Modifiers::SHIFT) {
                                            chip_autoset.call(TagSort::Exclusion);
                                            let mut set = chip_exclusion.write();
                                            if !set.iter().any(|tag| tag == &click_name) {
                                                set.push(click_name.clone());
                                            }
                                        } else {
                                            chip_autoset.call(TagSort::Intersection);
                                            let mut set = chip_intersection.write();
                                            if !set.iter().any(|tag| tag == &click_name) {
                                                set.push(click_name.clone());
                                            }
                                        }
                                    },
                                    // Fix wave 2: chip dblclick stops at
                                    // the chip (covers the inner ×/色
                                    // buttons, whose own onclick already
                                    // stops); never the row wrapper open.
                                    ondoubleclick: move |e: MouseEvent| e.stop_propagation(),
                                    oncontextmenu: move |e: MouseEvent| {
                                        if is_manual {
                                            e.prevent_default();
                                            e.stop_propagation();
                                            context_pos.set((e.client_coordinates().x, e.client_coordinates().y));
                                            context_picker.set(Some(context_name.clone()));
                                        }
                                    },
                                    "{chip_name}"
                                    if removable {
                                        button {
                                            title: "タグを削除",
                                            class: "btn btn-ghost",
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                chip_mutate_remove.call(TagMutation::RemoveTag {
                                                    indices: vec![displayed_index],
                                                    tag: remove_name.clone(),
                                                });
                                            },
                                            "×"
                                        }
                                    }
                                    if is_manual {
                                        button {
                                            title: "タグ色を変更",
                                            class: "btn btn-ghost",
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                let point = e.client_coordinates();
                                                if palette_picker.read().as_deref() == Some(palette_name.as_str()) {
                                                    palette_picker.set(None);
                                                } else {
                                                    palette_pos.set((point.x, point.y));
                                                    palette_picker.set(Some(palette_name.clone()));
                                                }
                                            },
                                            "色"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if manual_tags_on {
                {
                    let input_value = tag_input_now.clone();
                    let mut input_signal = tag_input;
                    let mut input_note_signal = tag_note;
                    let key_mutate = on_tag_mutate;
                    let key_batch = batch_on;
                    let key_selection = selection_indices.clone();
                    let key_index = item.index;
                    let key_manual = item.tags.clone();
                    let mut key_input = tag_input;
                    let mut key_note = tag_note;
                    let key_suggestion = tag_suggestion.clone();
                    let note_text = tag_note_now.clone();
                    let suggestion_text = tag_suggestion.clone().unwrap_or_default();
                    let has_suggestion = tag_suggestion.is_some();
                    rsx! {
                        div {
                            style: "margin-top: 6px;",
                            div {
                                style: "display: flex; gap: 6px; align-items: center;",
                                input {
                                    r#type: "text",
                                    placeholder: "タグを追加",
                                    value: "{input_value}",
                                    // Fix wave 2 (final review): clicks
                                    // into the tag input must not reach
                                    // the row wrapper — in batch mode
                                    // they toggled that row's selection
                                    // before typing; dblclicks opened
                                    // the item mid-edit.
                                    onclick: move |e: MouseEvent| e.stop_propagation(),
                                    ondoubleclick: move |e: MouseEvent| e.stop_propagation(),
                                    oninput: move |e: FormEvent| {
                                        input_signal.set(Some((key_index, e.value())));
                                        input_note_signal.set(None);
                                    },
                                    onkeydown: move |e: KeyboardEvent| {
                                        match e.key() {
                                            Key::Enter => {
                                                let typed = editor_display(&key_input.read(), key_index, "");
                                                submit_tag_input(key_mutate, &typed, key_batch, &key_selection, key_index, &key_manual, key_input, key_note);
                                            }
                                            Key::Tab => {
                                                if let Some(suggestion) = &key_suggestion {
                                                    e.prevent_default();
                                                    let suggestion = suggestion.clone();
                                                    submit_tag_input(key_mutate, &suggestion, key_batch, &key_selection, key_index, &key_manual, key_input, key_note);
                                                }
                                            }
                                            Key::Escape => {
                                                key_input.set(None);
                                                key_note.set(None);
                                            }
                                            _ => {}
                                        }
                                    },
                                    class: "field",
                                    style: "flex: 1; max-width: 200px;",
                                }
                                if has_suggestion {
                                    span { class: "meta", "{suggestion_text}" }
                                }
                            }
                            if !note_text.is_empty() {
                                div { class: "meta text-danger", "{note_text}" }
                            }
                        }
                    }
                }
            }
            if show_video_notes_on {
                {
                    // Notes textarea (Slice 9, Task 2;
                    // Angular meta saveVideoNotes): seeded
                    // from `notes`, blur commits verbatim.
                    let notes_index = item.index;
                    let notes_stored = item.notes.clone();
                    let notes_display = editor_display(&notes_wip.read(), notes_index, &notes_stored);
                    let mut notes_input_wip = notes_wip;
                    let mut notes_blur_wip = notes_wip;
                    let notes_blur_meta = on_meta_mutate;
                    rsx! {
                        div { style: "margin-top: 6px;",
                            textarea {
                                key: "notes-{notes_index}",
                                "aria-label": "メモ",
                                placeholder: "メモ",
                                value: "{notes_display}",
                                // Fix wave 2: same containment as the
                                // tag input — no wrapper select/batch
                                // toggle on click, no open on dblclick
                                // word-select inside the notes.
                                onclick: move |e: MouseEvent| e.stop_propagation(),
                                ondoubleclick: move |e: MouseEvent| e.stop_propagation(),
                                oninput: move |e: FormEvent| {
                                    notes_input_wip.set(Some((notes_index, e.value())));
                                },
                                onblur: move |_| {
                                    let snapshot = notes_blur_wip.read().clone();
                                    if let Some((wip_index, text)) = snapshot {
                                        if wip_index == notes_index {
                                            notes_blur_meta.call(MetaMutation::SetNotes {
                                                index: notes_index,
                                                notes: text,
                                            });
                                            notes_blur_wip.set(None);
                                        }
                                    }
                                },
                                style: "width: 100%; min-height: 60px; box-sizing: border-box; padding: 4px;",
                            }
                        }
                    }
                }
            }
            // Open + thumbnail-replace buttons (pane only,
            // Task 2): hidden in compact row editors — the
            // Details row's own double-click already opens
            // the item, and thumbnail-replace stays
            // pane-only (budget + single affordance).
            if !compact {
                button {
                    onclick: {
                        let idx = item.index;
                        // Play button: no thumb position (seek time 0).
                        move |_| on_open.call((idx, None))
                    },
                    style: "padding: 8px 16px; font-size: 14px;",
                    // Same on_open for both: for photos the
                    // App routes it to the photo viewer
                    // (no timesPlayed increment, no player).
                    if item.is_photo {
                        "写真を表示"
                    } else {
                        "再生 / 開く"
                    }
                }
                button {
                    // Thumbnail replace (Slice 9 spec Goal 6;
                    // Task 2 brief's Produces list omits the
                    // trigger, but the Task 1 plumbing exists
                    // and Task 4's GUI journey needs it): the
                    // App callback opens the async image
                    // picker and routes the pick to core
                    // `replace_thumbnail`.
                    onclick: {
                        let idx = item.index;
                        let replace_meta = on_meta_mutate;
                        move |e: MouseEvent| {
                            e.stop_propagation();
                            replace_meta.call(MetaMutation::ReplaceThumbnail { index: idx });
                        }
                    },
                    style: "margin-top: 6px; padding: 6px 12px; font-size: 12px;",
                    "サムネイルを置き換える"
                }
            }
        }
    }
}

/// Search/filter pipeline state for [`HomeView`]: the query text,
/// token sets, range bounds, duplicate mode and every filter/sort
/// toggle. Bundled from the former individual props; field names
/// are unchanged.
#[derive(Clone, Copy, PartialEq)]
pub struct FilterProps {
    /// App-owned search query text (Task 2: lifted alongside
    /// `view_mode` so `clearAllFilters` can clear it from the root
    /// dispatcher; the search input writes it here).
    pub search_query: Signal<String>,
    /// App-owned duplicate grouping mode for the panel (captured by
    /// smart bins; independent of the duplicate filter checkboxes).
    pub duplicate_mode: Signal<DupMode>,
    // Tag props (Phase 3 Slice 3): the editor (Task 3) and the
    // filter/batch UI (Task 4) consume these Signals, callbacks,
    // and toggle bools. The blurbs below pin each prop's meaning.
    /// App-owned tag filter set (union: include any).
    pub tag_union: Signal<Vec<String>>,
    /// App-owned tag filter set (intersection: include all).
    pub tag_intersection: Signal<Vec<String>>,
    /// App-owned tag filter set (exclusion: have none).
    pub tag_exclusion: Signal<Vec<String>>,
    /// `buttonSettings.tagUnion.toggled` (default false).
    pub union_on: bool,
    /// `buttonSettings.tagIntersection.toggled` (default false).
    pub intersection_on: bool,
    /// `buttonSettings.tagExclusion.toggled` (default false).
    pub exclusion_on: bool,
    // Query pipeline props (Phase 3 Slice 7, Task 2): App-owned
    // Signals (sort mode + shuffle seed, seven token sets, six
    // range bounds, connected sources, the three search-variant
    // strings + regex error flag) and the settings-toggle bools
    // the pipeline reads at render. Task 3 renders the controls
    // that write the Signals / flip the toggles; its inputs bind
    // `regex_query`/`fuzzy_query`/`starts_with_query` directly.
    /// App-owned sort mode (init/persisted in app.rs).
    pub sort_mode: Signal<SortMode>,
    /// App-owned Random shuffle seed (reseeded by Task 3 on select).
    pub sort_shuffle_seed: Signal<u64>,
    /// App-owned folder token sets (union/intersection/exclusion).
    pub folder_union: Signal<Vec<String>>,
    pub folder_intersection: Signal<Vec<String>>,
    pub folder_exclusion: Signal<Vec<String>>,
    /// App-owned file token sets (union/intersection/exclusion).
    pub file_union: Signal<Vec<String>>,
    pub file_intersection: Signal<Vec<String>>,
    pub file_exclusion: Signal<Vec<String>>,
    /// App-owned notes tokens (intersection mode, Angular filters[9]).
    pub notes_tokens: Signal<Vec<String>>,
    /// App-owned range bounds (pipe-field inits in app.rs,
    /// ruling (d)).
    pub duration_range: Signal<RangeState>,
    pub size_range: Signal<RangeState>,
    pub times_played_range: Signal<RangeState>,
    pub year_range: Signal<RangeState>,
    pub resolution_range: Signal<RangeState>,
    pub star_range: Signal<RangeState>,
    /// App-owned connected input-source numbers (hide-offline).
    pub connected_sources: Signal<std::collections::HashSet<i64>>,
    /// App-owned regex search string (fileName, case-insensitive).
    pub regex_query: Signal<String>,
    /// App-owned fuzzy search string (cleanName, len >= 3 engages).
    pub fuzzy_query: Signal<String>,
    /// App-owned startsWith search string (cleanName words).
    pub starts_with_query: Signal<String>,
    /// App-owned regex compile-error flag (HomeView effect syncs it;
    /// Task 3 styles the note from it).
    pub regex_error: Signal<bool>,
    /// App-owned magic search string (its own pipeline stage,
    /// ruling (a): separate from the main `search_query`, which
    /// always uses the slice-3 fields).
    pub magic_string: Signal<String>,
    /// App-owned settings-toggle callback for the filters-panel
    /// checkboxes: `(buttonSettings key, next value)` persisted
    /// through the App-side settings write (controlled checkboxes
    /// revert when the save fails).
    pub on_query_toggle: EventHandler<(&'static str, bool)>,
    /// `buttonSettings.showOnlyPlaylist.toggled` (default false).
    pub playlist_only_on: bool,
    /// `buttonSettings.showOnlyFavorites.toggled` (default false).
    pub favorites_only_on: bool,
    /// `buttonSettings.hideOffline.toggled` (default false).
    pub hide_offline_on: bool,
    /// `buttonSettings.magic.toggled` (default true): gates the
    /// separate magic input + pipeline stage (ruling (a)).
    pub magic_on: bool,
    /// `buttonSettings.regex.toggled` (default false).
    pub regex_on: bool,
    /// `buttonSettings.fuzzy.toggled` (default true).
    pub fuzzy_on: bool,
    /// `buttonSettings.startsWith.toggled` (default false).
    pub starts_with_on: bool,
    /// Duplicate toggles (defaults false).
    pub dup_length_on: bool,
    pub dup_size_on: bool,
    pub dup_hash_on: bool,
    /// Range-filter toggles (defaults false).
    pub duration_filter_on: bool,
    pub size_filter_on: bool,
    pub times_played_filter_on: bool,
    pub year_filter_on: bool,
    pub resolution_filter_on: bool,
    pub star_filter_on: bool,
    /// Token-set toggles gating the typed rows (defaults:
    /// folder/file intersection true, the rest false; notes =
    /// `videoNotes` false).
    pub folder_union_on: bool,
    pub folder_intersection_on: bool,
    pub folder_exclusion_on: bool,
    pub file_union_on: bool,
    pub file_intersection_on: bool,
    pub file_exclusion_on: bool,
    pub notes_on: bool,
    /// `buttonSettings.sortOrder.toggled` (default true): master
    /// gate for the sort dropdown.
    pub sort_order_on: bool,
    /// Per-mode `sortOption*` gates for dropdown entries
    /// (defaults: alphabetical/modified/size/time true, others
    /// false; `Hash` has no Angular dropdown entry).
    pub sort_opt_alphabetical: bool,
    pub sort_opt_alphabetical2: bool,
    pub sort_opt_aspect_ratio: bool,
    /// `buttonSettings.sortOptionFolderSize.toggled` (default
    /// false): gates the `folderSizeAsc/Desc` dropdown entries
    /// (sort-order.component.html position, after AspectRatio).
    pub sort_opt_folder_size: bool,
    pub sort_opt_created: bool,
    pub sort_opt_fps: bool,
    pub sort_opt_last_played: bool,
    pub sort_opt_modified: bool,
    pub sort_opt_playlist: bool,
    pub sort_opt_size: bool,
    pub sort_opt_star: bool,
    pub sort_opt_tags: bool,
    pub sort_opt_time: bool,
    pub sort_opt_times_played: bool,
    pub sort_opt_year: bool,
}

/// Display state for [`HomeView`]: view mode, tile width, focus
/// requests and the visibility toggles. Bundled from the former
/// individual props; field names are unchanged.
#[derive(Clone, Copy, PartialEq)]
pub struct DisplayProps {
    /// App-owned grid view mode (Phase 3 Slice 6, Task 2: lifted
    /// from a HomeView-local Signal so the root shortcut dispatcher
    /// can switch it; the toolbar buttons set it here too).
    pub view_mode: Signal<ViewMode>,
    /// `buttonSettings.showPersonsSidebar.toggled` gate (App-computed,
    /// default true when absent).
    pub show_persons_sidebar: bool,
    /// `prefers-reduced-motion: reduce` (App-evaluated once at
    /// startup): autoplaying hover/folder preview videos render their
    /// poster image instead when true (UI review HIGH, 2.2.2).
    pub reduced_motion_on: bool,
    // Folder-view props (Phase 3 Slice 8, Task 2): the showFolders
    // gate Signal (init/clear/persistence in app.rs) and the
    // App-computed `randomizeFoldersScreenshots` bool. App reads the
    // settings Signal once per render (the same `get_tag_toggle`
    // pattern as every other toggle bool) and passes plain bools
    // down — HomeView never reads settings itself.
    /// App-owned `buttonSettings.showFolders.toggled` gate
    /// (default false; the toolbar toggle flips this Signal and
    /// the App-side effect persists it).
    pub show_folders: Signal<bool>,
    /// `buttonSettings.randomizeFoldersScreenshots.toggled`
    /// (default true): preview-hash selection mode for
    /// `folder_view` (deterministic seeded-random in query.rs).
    pub randomize_folders_screenshots: bool,
    // Meta-row visibility props (Phase 3 Slice 9, Task 2): App
    // reads the `buttonSettings.metaShow*` / `showVideoNotes`
    // toggles from the settings Signal each render (defaults in
    // app.rs; the Settings UI rows are Task 3) and threads plain
    // bools down — HomeView never reads settings itself.
    /// `buttonSettings.metaShowDuration.toggled` (default true).
    pub meta_show_duration_on: bool,
    /// `buttonSettings.metaShowSize.toggled` (default true).
    pub meta_show_size_on: bool,
    /// `buttonSettings.metaShowResolution.toggled` (default true).
    pub meta_show_resolution_on: bool,
    /// `buttonSettings.metaShowBitrate.toggled` (default false).
    pub meta_show_bitrate_on: bool,
    /// `buttonSettings.metaShowFps.toggled` (default false).
    pub meta_show_fps_on: bool,
    /// `buttonSettings.metaShowTimesPlayed.toggled` (default true).
    pub meta_show_times_played_on: bool,
    /// `buttonSettings.metaShowYear.toggled` (default true).
    pub meta_show_year_on: bool,
    /// `buttonSettings.showVideoNotes.toggled` (default false) —
    /// distinct from the `videoNotes` token-filter toggle above.
    pub show_video_notes_on: bool,
    /// `buttonSettings.showMoreInfo.toggled` (default true;
    /// Angular `showMeta`): gates the Full block's title text.
    /// The title AREA keeps its fixed height either way (Angular's
    /// container height is `rows * imgHeight + 30` regardless), so
    /// toggling it never changes a Full block's height.
    pub show_more_info_on: bool,
    /// `buttonSettings.hoverScrub.toggled` (default true; Slice
    /// 12): gates Filmstrip-row pan rendering only — off keeps
    /// the static `<img>` first frame. The click thumb-index
    /// derivation (Ctrl+Shift gesture + double-click open) is
    /// NOT gated: it always derives from the click's pan
    /// fraction. Thumbnail-tile hover scrub is likewise
    /// ungated (Slice 9 behavior, out of this slice's scope).
    pub hover_scrub_on: bool,
    /// `buttonSettings.hideSidebar.toggled` (default false): hides
    /// the persons side rail while on.
    pub hide_sidebar_on: bool,
    /// `buttonSettings.hideRibbon.toggled` (default false): hides
    /// the top toolbar row (search + view-mode buttons). The
    /// Angular equivalent is `appState.menuHidden`; the shell keeps
    /// it as a buttonSettings toggle so the shortcut write path is
    /// uniform.
    pub hide_ribbon_on: bool,
    /// `buttonSettings.showTags.toggled` (default false): shows the
    /// displayed tags under each Thumbnail/Clips caption
    /// (`showAutoTags` shortcut).
    pub show_tags_on: bool,
    /// `buttonSettings.showTagTray.toggled` (default false): shows
    /// the bottom tag tray with the selected item's tags
    /// (`showTagTray` shortcut).
    pub show_tag_tray_on: bool,
    /// `buttonSettings.compactView.toggled` (default false):
    /// compact tile padding and caption spacing
    /// (`compactView` shortcut).
    pub compact_view_on: bool,
    /// App-owned tile width (default `TILE_W`), stepped by the
    /// `makeLarger`/`makeSmaller` shortcuts and clamped in
    /// `next_tile_width`. Not persisted.
    pub tile_width: Signal<f64>,
    /// App-owned focus request for the search inputs
    /// (`focusOnFile`/`focusOnMagic`/`fuzzySearch`): the named input
    /// (`"fileIntersection"` / `"magic"` / `"fuzzy"`) takes focus
    /// once mounted, then clears the request. Resolved against the
    /// mounted-input registry every search input writes.
    pub focus_request: Signal<Option<&'static str>>,
}

#[component]
pub fn HomeView(
    hub_object: Option<Value>,
    /// Absolute path of the open hub (`.vha2`): playlist items store it as
    /// `hubPath` for display, and the context menu derives the hub asset
    /// folder from its parent plus the hub object's `hubName`.
    hub_path: Signal<String>,
    /// Search/filter pipeline state (queries, token sets, range
    /// bounds, duplicate mode, filter toggles and the sort controls).
    filters: FilterProps,
    /// Display state (view mode, tile width, focus requests and the
    /// visibility toggles).
    display: DisplayProps,
    on_open: EventHandler<(usize, Option<usize>)>,
    /// Open one item at an exact time (transcript timestamp click):
    /// the App seeks the player to that position.
    on_open_at: EventHandler<(usize, f64)>,
    /// Queue videos for transcription (toolbar button): `(hash,
    /// full media path)` pairs.
    on_transcribe: EventHandler<Vec<(String, PathBuf)>>,
    /// Bumped when a transcription finishes; the details-pane
    /// transcript viewer reads it to reload its sidecar.
    transcript_version: Signal<u64>,
    /// App-owned transcript search index (hash -> lowercased full
    /// text), rebuilt on hub open and refreshed per finished
    /// transcription.
    transcript_index: Signal<std::collections::HashMap<String, String>>,
    /// App-owned transcript filter tokens (AND, whitespace-separated
    /// substrings).
    transcript_tokens: Signal<Vec<String>>,
    /// Bumped by the bridge when a scan finishes; media elements
    /// are keyed by it so thumbnails extracted after the tile
    /// first rendered (whose initial request 404'd) re-request.
    media_epoch: u64,
    /// Last slim face-index payload (App-owned Signal); persons are
    /// derived from it each render (no memo required).
    face_index: Signal<Value>,
    /// App-owned home person filter (empty = no filter); sidebar
    /// clicks toggle it here.
    person_filter: Signal<String>,
    /// Sidebar "view all" (すべて表示): navigate to the Persons screen.
    on_view_persons: EventHandler<()>,
    /// Open the hub file picker (the same handler as the header's
    /// 「ハブを開く」 button); used by the no-hub empty state.
    on_open_hub: EventHandler<()>,
    /// App-owned cross-hub playlists (loaded once at startup beside
    /// settings). The panel mutates and persists them through
    /// `persist_playlists`.
    playlists: Signal<crate::playlists::PlaylistsFile>,
    /// True when `playlists.json` failed to load: every playlist save is
    /// refused so a malformed file is never overwritten.
    playlists_load_failed: Signal<bool>,
    /// App-owned playlist panel visibility (the top-bar button toggles
    /// it; Esc or the backdrop closes it).
    playlist_panel_open: Signal<bool>,
    /// App-owned playlist shown in the panel's detail view (`None` =
    /// the playlist list). The back row clears it.
    open_playlist: Signal<Option<String>>,
    /// App-owned hierarchical bins (loaded once at startup beside
    /// settings). The panel mutates and persists them through
    /// `persist_bins`.
    bins: Signal<BinsFile>,
    /// True when `bins.json` failed to load: every bins save is
    /// refused so a malformed file is never overwritten.
    bins_load_failed: Signal<bool>,
    /// App-owned smart bins (loaded once at startup beside settings).
    /// The panel mutates and persists them through
    /// `persist_smart_bins`.
    smart_bins: Signal<SmartBinsFile>,
    /// True when `smart_bins.json` failed to load: every smart-bin save
    /// is refused so a malformed file is never overwritten.
    smart_bins_load_failed: Signal<bool>,
    /// App-owned Smart Bins panel visibility (the toolbar button
    /// toggles it; Esc or the backdrop closes it).
    smart_bins_panel_open: Signal<bool>,
    /// The current filter state, captured on demand by the App when the
    /// panel's save button calls it (a Callback so the shell does not
    /// re-render on every filter change).
    current_filter: Callback<(), FilterSnapshot>,
    /// App-owned apply callback: restores every filter Signal and the
    /// eight settings toggles a smart bin carries.
    on_apply_smart_bin: EventHandler<FilterSnapshot>,
    /// App-owned duplicates panel visibility (the toolbar button
    /// toggles it; Esc or the backdrop closes it).
    duplicate_panel_open: Signal<bool>,
    /// App-owned settings object: the playlist detail reads it once per
    /// gesture to launch an item or the whole playlist (preferred player
    /// and its args template) - the only part of HomeView that does.
    settings: Signal<Value>,
    /// App-owned batch-mode gate (cleared on hub open).
    batch_mode: Signal<bool>,
    /// App-owned batch selection: hub `images` indices (shell
    /// memory only, never persisted; cleared on hub open).
    tag_selection: Signal<std::collections::HashSet<usize>>,
    /// App-owned tag mutation callback (Task 2): applies a
    /// `TagMutation` to the hub and saves once per gesture.
    on_tag_mutate: EventHandler<crate::tags::TagMutation>,
    /// App-owned metadata mutation callback (Phase 3 Slice 9,
    /// Task 1): the details-pane editor (Task 2) emits
    /// `MetaMutation`s here; App applies the JSON variants with
    /// one save per gesture and routes Rename/ReplaceThumbnail
    /// through core.
    on_meta_mutate: EventHandler<crate::home::MetaMutation>,
    /// App-owned tag-filter auto-enable callback (Task 2):
    /// persists the matching `buttonSettings` filter toggle on.
    on_tag_filter_autoset: EventHandler<crate::tags::TagSort>,
    /// `buttonSettings.manualTags.toggled` (default true).
    manual_tags_on: bool,
    /// `buttonSettings.autoFileTags.toggled` (default true).
    auto_file_on: bool,
    /// `buttonSettings.autoFolderTags.toggled` (default false).
    auto_folder_on: bool,
    /// App-owned folder navigation path (`""` = root, else a core
    /// `partialPath` like `"/sub/inner"`).
    folder_path: Signal<String>,
    /// App-owned status note Signal (read-only here): the rename
    /// UI derives its local error note from the bridge arm's
    /// `rename failed: ...` status (`rename_error_from_status`).
    status_note: Signal<String>,
) -> Element {
    // All tag props are consumed below: the editor (Task 3) uses the
    // mutation/autoset callbacks, intersection/exclusion sets,
    // batch/selection Signals, and the three chip-source toggles;
    // the filter/batch UI (Task 4) additionally uses the union set
    // and the three filter-toggle bools (typed-row visibility)/sets.
    let batch_mode = batch_mode;
    let tag_selection = tag_selection;
    let on_tag_mutate = on_tag_mutate;
    let on_meta_mutate = on_meta_mutate;
    let status_note = status_note;
    let on_tag_filter_autoset = on_tag_filter_autoset;
    let mut person_filter = person_filter;
    let folder_path = folder_path;
    let show_folders = display.show_folders;
    // App-owned props (Task 2 lifts): bound under the local names
    // the toolbar/grid code below already uses.
    let mut query = filters.search_query;
    let mut view_mode = display.view_mode;
    let mut selected_hash = use_signal(|| None::<String>);
    // Last plain/Ctrl-clicked hub index: the anchor a Shift+click
    // range extends from. Kept as a hub index (stable across
    // sort/filter changes); the range resolves its display position.
    let selection_anchor = use_signal(|| None::<usize>);
    // In-app context menu (right-click / Shift+F10 / Menu key on a
    // grid tile or row): the target item index, the clamped viewport
    // origin and the keyboard-open flag; None = closed.
    let context_menu = use_signal(|| None::<ContextTarget>);
    // Delete confirmation (Task 6): the target hub indices while the
    // small modal is open; confirming trashes each item through core
    // one call at a time. The `file-deleted` event bridge arm in
    // app.rs marks the hub element deleted and saves.
    let delete_confirm = use_signal(|| None::<Vec<usize>>);
    // Launch-provided sink context (same as the photo viewer/settings
    // children read): the delete confirm calls core
    // `delete_media_file` directly with it.
    let sink = use_context::<Arc<dyn vha_core::EventSink>>();
    // Draft for the context menu's add-tag input (Task 4): Enter
    // submits it to the whole selection and clears it.
    let menu_tag_draft = use_signal(String::new);
    // Save error for the context menu's playlist section (Task 5): kept
    // apart from the global status line so a successful add never
    // clears an unrelated status message.
    let playlist_menu_note = use_signal(String::new);
    let mut hovered = use_signal(|| None::<String>);
    // Scrub fraction (0..1) for the hovered Thumbnail tile, from
    // element-relative mouse coordinates over the fixed-width tile.
    // In Filmstrip mode the same Signal instead carries the row
    // pan fraction (x over the measured row width below), driving
    // both the strip background position and the gesture/open
    // thumb reads.
    let mut scrub = use_signal(|| 0.0f64);
    // Measured Filmstrip row-wrapper width (px, Slice 12):
    // pushed by each Filmstrip row wrapper's ResizeObserver
    // (`onresize`, fix wave — initial callback on activation
    // plus every resize; all rows share the full column
    // width, so the last writer wins harmlessly). 0 until the
    // first push lands — `pan_fraction_from_x` substitutes
    // its nominal fallback for any non-positive width
    // (transient guard only; pushes and derivations are
    // traced under `VHA_FILM_TRACE`).
    let film_row_w = use_signal(|| 0.0f64);
    // Measured grid scroll-container viewport (content width and
    // available height, in CSS px), pushed by a JS ResizeObserver on the
    // scroller (`id="grid-scroller"`). (0, 0) until the first push
    // lands: the render then falls back to the nominal `GRID_COLUMNS` /
    // `VISIBLE_ROWS` geometry. The SAME derived column count feeds the
    // CSS tracks, the spacer height and the visible window, so they can
    // never disagree.
    let grid_viewport = use_signal(|| (0.0f64, 0.0f64));
    {
        let mut grid_viewport_observer = grid_viewport;
        use_hook(move || {
            spawn(async move {
                // Observe the scroller by id and stay pending forever
                // (the final await), so the channel stays open for
                // every later resize push. The retry loop covers the
                // eval running before the element exists.
                let script = r#"
                    // Space below the scroller: bottom margin of the element
                    // itself plus padding/margin/border of every ancestor
                    // (main 24, .app 12 at the current tokens).
                    const bottomReserve = (start) => {
                        let total = 0;
                        for (let n = start; n; n = n.parentElement) {
                            const cs = getComputedStyle(n);
                            total += parseFloat(cs.marginBottom) || 0;
                            if (n !== start) {
                                total += parseFloat(cs.paddingBottom) || 0;
                                total += parseFloat(cs.borderBottomWidth) || 0;
                            }
                        }
                        return total;
                    };
                    const attach = () => {
                        const el = document.getElementById('grid-scroller');
                        if (!el) { setTimeout(attach, 250); return; }
                        const push = () => {
                            const rect = el.getBoundingClientRect();
                            // Document-space top: the height must not grow
                            // when the page itself is scrolled.
                            const top = rect.top + window.scrollY;
                            const clientH = document.documentElement.clientHeight;
                            dioxus.send([el.clientWidth, Math.max(0, clientH - top - bottomReserve(el))]);
                        };
                        const ro = new ResizeObserver(push);
                        ro.observe(el);
                        window.addEventListener('resize', push);
                        push();
                    };
                    attach();
                    await new Promise(() => {});
                "#;
                let mut eval = document::eval(script);
                while let Ok(value) = eval.recv::<Value>().await {
                    if let Some((w, h)) = eval_pair(&value) {
                        let current = *grid_viewport_observer.read();
                        if w.is_finite()
                            && h.is_finite()
                            && w > 0.0
                            && h >= 0.0
                            && ((current.0 - w).abs() > 0.5 || (current.1 - h).abs() > 0.5)
                        {
                            grid_viewport_observer.set((w, h));
                        }
                    }
                }
            });
        });
    }
    let mut first_row = use_signal(|| 0usize);
    // Full-view pixel scroll (Slice 10, Task 1): variable row
    // heights have no fixed row_h to invert `scroll_top` through,
    // so the Full virtualizer branch keeps the raw pixel value
    // here and derives its window from prefix sums. Other modes
    // never read it.
    let full_scroll_top = use_signal(|| 0.0f64);
    // Details-pane tag editor (Task 3): add-tag input text, the
    // duplicate inline note, and the color-picker popover state
    // (tag name + client coordinates of the opening right-click).
    // Since Slice 11, Task 2 the input/note are index-keyed WIPs
    // (`Some((index, text))`, the year/notes pattern): Details
    // rows and the pane share them, and each editor derives only
    // its own item's draft/note via `editor_display`.
    let tag_input = use_signal(|| None::<(usize, String)>);
    let tag_note = use_signal(|| None::<(usize, String)>);
    let picker_tag = use_signal(|| None::<String>);
    let picker_pos = use_signal(|| (0.0f64, 0.0f64));
    // Metadata editor WIPs (Slice 9 details pane, Task 2; passed
    // into `MetaEditor` since Slice 11, Task 1): each is
    // `Some((hub index, text))` only while that item is being
    // edited; the displayed text derives from the stored field
    // otherwise (`editor_display`), so switching the selection
    // re-seeds every editor with no render-time sync writes.
    let year_wip = use_signal(|| None::<(usize, String)>);
    let notes_wip = use_signal(|| None::<(usize, String)>);
    let rename_wip = use_signal(|| None::<(usize, String)>);
    // Rename-error suppression token: rename-input handlers set
    // it to the status text current at interaction time; the
    // local error note shows only while it differs from the
    // current status. A submit bumps `rename_attempts` into a
    // sentinel token (never equal to any status), so a fresh
    // failure — even one repeating the same errMsg key — shows.
    let rename_note_cleared = use_signal(String::new);
    let rename_attempts = use_signal(|| 0u64);
    // Rename attempt instance (Slice 11, Task 2 + fix wave):
    // `(hub index, is_row)` of the last submitted rename; scopes
    // the failure note to that editor instance
    // (`rename_error_display_for`) now that the pane + every
    // Details row can be mounted simultaneously — a row attempt
    // never mirrors into the same item's pane (probe (d)).
    let rename_attempt = use_signal(|| None::<(usize, bool)>);
    // Regex error-flag sync (Task 2): the App-owned `regex_error`
    // Signal mirrors "current pattern is invalid" for Task 3's
    // note styling. The pipeline/toolbar use the same render's
    // local compile result (toggle-gated); this effect keys off
    // the pattern string alone so no prop capture goes stale.
    // The equality guard keeps the write from looping.
    let regex_query_for_effect = filters.regex_query;
    let mut regex_error_for_effect = filters.regex_error;
    use_effect(move || {
        let pattern = regex_query_for_effect.read().clone();
        let invalid = regex_pattern_is_invalid(&pattern);
        if *regex_error_for_effect.read() != invalid {
            regex_error_for_effect.set(invalid);
        }
    });

    let Some(hub_object) = hub_object else {
        return rsx! {
            div { class: "toolbar-row",
                p { "ハブが開かれていません。「ハブを開く」から .vha2 ハブを開いてください。" }
                button {
                    class: "btn",
                    onclick: move |_| on_open_hub.call(()),
                    "ハブを開く"
                }
                PlaylistPanel { playlists, playlists_load_failed, playlist_panel_open, open_playlist, settings, hub: Value::Null }
            }
        };
    };

    let items = map_images(&hub_object);
    // Persons derived from the slim payload each render (model
    // mismatch / missing index simply yields no persons, so the
    // sidebar stays hidden). The per-render `map_images` cost on
    // mousemove (HANDOVER residual) is out of scope here.
    let face_payload = face_index.read().clone();
    let persons = persons_from_payload(&face_payload);
    let person_filter_now = person_filter.read().clone();
    // The side rail is the persons list: shown when that sidebar is
    // enabled, not hidden by the `hideSidebar` shortcut toggle, and
    // there are persons to list.
    let show_sidebar = display.show_persons_sidebar && !display.hide_sidebar_on && !persons.is_empty();
    let sidebar_persons: Vec<PersonVm> = sidebar_person_ids(&persons)
        .iter()
        .filter_map(|id| persons.iter().find(|person| &person.person_id == id).cloned())
        .collect();
    let display_crops = display_crop_face_ids(&face_payload);
    let query_now = query.read().clone();
    // Tag filter sets (App-owned) applied as-is in the pipeline
    // below (empty = pass; no double-gating on the settings
    // toggles — see `matches_tag_filters_for_item`). Read here so
    // the toolbar filter rows below render from the same snapshot.
    let union_now = filters.tag_union.read().clone();
    let intersection_now = filters.tag_intersection.read().clone();
    let exclusion_now = filters.tag_exclusion.read().clone();
    let tag_colors = hub_object
        .get("tagColors")
        .cloned()
        .unwrap_or(Value::Null);
    // --- Query pipeline (Phase 3 Slice 7) ---
    // Order: the pre-existing search/person/tag stage first (the
    // main search ALWAYS uses the slice-3 fields — ruling (a)
    // reverted Task 2's magic semantics switch), then in Angular
    // `home.component.html` order: playlistOnly → favoritesOnly →
    // hideOffline → folder/file token sets → notes tokens → magic
    // (its own stage + string) → regex → fuzzy → startsWith →
    // duplicates (Length→Size→Hash) → ranges → sort. Token sets
    // apply as-is like the tag sets above (empty = pass; the
    // settings toggle-off gesture clears a set — no
    // double-gating here). The magic/regex/fuzzy/startsWith
    // strings are toggle-gated (spec Goal 6; Angular clears
    // magic/fuzzy/startsWith strings on toggle-off).
    let mut filtered: Vec<GridItem> = items
        .iter()
        .filter(|item| {
            matches_search(item, &query_now)
                && matches_person_filter(&item.hash, &person_filter_now, &persons)
                && matches_tag_filters_for_item(
                    item,
                    manual_tags_on,
                    auto_file_on,
                    auto_folder_on,
                    &tag_colors,
                    &union_now,
                    &intersection_now,
                    &exclusion_now,
                )
        })
        .cloned()
        .collect();
    if filters.playlist_only_on {
        filtered.retain(|item| item.playlist.is_some());
    }
    if filters.favorites_only_on {
        filtered.retain(|item| item.stars == 5.5);
    }
    if filters.hide_offline_on {
        let connected = filters.connected_sources.read().clone();
        filtered.retain(|item| connected.contains(&(item.input_source as i64)));
    }
    let folder_union_now = filters.folder_union.read().clone();
    let folder_intersection_now = filters.folder_intersection.read().clone();
    let folder_exclusion_now = filters.folder_exclusion.read().clone();
    let file_union_now = filters.file_union.read().clone();
    let file_intersection_now = filters.file_intersection.read().clone();
    let file_exclusion_now = filters.file_exclusion.read().clone();
    let notes_now = filters.notes_tokens.read().clone();
    filtered.retain(|item| {
        folder_token_matches(&item.partial_path, &folder_union_now, TokenMode::Union)
            && folder_token_matches(
                &item.partial_path,
                &folder_intersection_now,
                TokenMode::Intersection,
            )
            && folder_token_matches(
                &item.partial_path,
                &folder_exclusion_now,
                TokenMode::Exclusion,
            )
            && file_notes_token_matches(item, &item.file_name, &file_union_now, TokenMode::Union)
            && file_notes_token_matches(
                item,
                &item.file_name,
                &file_intersection_now,
                TokenMode::Intersection,
            )
            && file_notes_token_matches(
                item,
                &item.file_name,
                &file_exclusion_now,
                TokenMode::Exclusion,
            )
            && file_notes_token_matches(item, &item.notes, &notes_now, TokenMode::Intersection)
    });
    // Transcript tokens (AND, case-insensitive substrings over the
    // lowercased sidecar text indexed for this hub): an item without a
    // transcript never matches a non-empty token set. The index is
    // rebuilt on hub open and refreshed per finished transcription;
    // reading it here keeps the grid subscribed to those refreshes.
    let transcript_tokens_now = transcript_tokens.read().clone();
    let transcript_index_now = transcript_index.read().clone();
    filtered.retain(|item| {
        transcript_matches(
            transcript_index_now.get(&item.hash).map(String::as_str),
            &transcript_tokens_now,
        )
    });
    // Magic (toggle-gated, ruling (a)): its OWN stage over its own
    // string, independent of the main search above. Person
    // display names per video hash: `persons_from_payload` display
    // names (incl. `Person N` fallback) of every person whose
    // `video_hashes` contains the item hash — the shell's reverse
    // index for Angular's per-item `persons` ids. Built only when
    // magic can engage.
    let magic_now = filters.magic_string.read().clone();
    if filters.magic_on && !magic_now.is_empty() {
        let mut magic_names_by_hash: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        for person in &persons {
            for hash in &person.video_hashes {
                magic_names_by_hash
                    .entry(hash.clone())
                    .or_default()
                    .push(person.display_name.clone());
            }
        }
        let empty_names: Vec<String> = Vec::new();
        filtered.retain(|item| {
            magic_matches(
                &item.partial_path,
                &item.file_name,
                &item.tags,
                magic_names_by_hash.get(&item.hash).unwrap_or(&empty_names),
                transcript_index_now.get(&item.hash).map(String::as_str),
                &magic_now,
            )
        });
    }
    // Regex (toggle-gated): compiled once this render; invalid ⇒
    // pass-all (compiled stays None) with the error note shown at
    // the regex input in the filters panel below.
    let regex_now = filters.regex_query.read().clone();
    let regex_compiled = if filters.regex_on {
        compile_regex_pattern(&regex_now)
    } else {
        None
    };
    let regex_is_error = filters.regex_on && regex_pattern_is_invalid(&regex_now);
    if let Some(compiled) = &regex_compiled {
        filtered.retain(|item| compiled.is_match(&item.file_name));
    }
    // Fuzzy (toggle-gated): when engaged (>= 3 chars, Some), its
    // score order replaces the input order and sorting is skipped
    // below. Later retain stages preserve that order.
    let fuzzy_now = filters.fuzzy_query.read().clone();
    let mut fuzzy_active = false;
    if filters.fuzzy_on && fuzzy_now.chars().count() >= 3 {
        // fuzzy_rank consumes the vec; its None path (query < 3) is
        // excluded by the gate above, so the None arm is unreachable
        // but must still produce a vec for the compiler.
        match fuzzy_rank(filtered, &fuzzy_now) {
            Some(ranked) => {
                filtered = ranked;
                fuzzy_active = true;
            }
            None => filtered = Vec::new(),
        }
    }
    if filters.starts_with_on {
        let needle = filters.starts_with_query.read().clone();
        filtered.retain(|item| starts_with_matches(&item.clean_name, &needle));
    }
    // Duplicates (Angular order Length→Size→Hash when several are
    // on); sorting is skipped while any duplicate toggle is on.
    let any_dup_on = filters.dup_length_on || filters.dup_size_on || filters.dup_hash_on;
    if filters.dup_length_on {
        filtered = apply_duplicate_filter(filtered, DupMode::Length);
    }
    if filters.dup_size_on {
        filtered = apply_duplicate_filter(filtered, DupMode::Size);
    }
    if filters.dup_hash_on {
        filtered = apply_duplicate_filter(filtered, DupMode::Hash);
    }
    // Ranges (only when their toggles are on; strict bounds).
    // timesPlayed's right bound gets +1 per the Angular pipe;
    // a missing year never matches; star uses the pipe's
    // `stars || 0.5` value (0 ⇒ 0.5 sentinel).
    if filters.duration_filter_on {
        let range = *filters.duration_range.read();
        filtered.retain(|item| in_strict_range(item.duration, &range));
    }
    if filters.size_filter_on {
        let range = *filters.size_range.read();
        filtered.retain(|item| in_strict_range(item.file_size as f64, &range));
    }
    if filters.times_played_filter_on {
        let base = *filters.times_played_range.read();
        let range = RangeState {
            left: base.left,
            right: base.right + 1.0,
        };
        filtered.retain(|item| in_strict_range(item.times_played as f64, &range));
    }
    if filters.year_filter_on {
        let range = *filters.year_range.read();
        filtered.retain(|item| {
            item.year
                .map(|year| in_strict_range(year as f64, &range))
                .unwrap_or(false)
        });
    }
    if filters.resolution_filter_on {
        let range = *filters.resolution_range.read();
        filtered.retain(|item| in_strict_range(item.res_bucket, &range));
    }
    if filters.star_filter_on {
        let range = *filters.star_range.read();
        filtered.retain(|item| {
            let value = if item.stars == 0.0 { 0.5 } else { item.stars };
            in_strict_range(value, &range)
        });
    }
    // Toolbar count = filtered length before sorting (Angular
    // countPipe position; sorting never changes the count). The
    // count stays pre-folder-collapse: folder synthetics never
    // change it.
    let filtered_count = filtered.len();
    let mode = *view_mode.read();
    let show_folders_now = *show_folders.read();
    let folder_active = folder_stage_active(show_folders_now, mode);
    let nav_path_now = folder_path.read().clone();
    // Folder stage (Slice 8, Task 2): AFTER the count, BEFORE
    // sorting, only when showFolders is on in a folder-capable
    // view (`folder_stage_active` — the {Thumbnail, Files, Clips}
    // set). Sorting then operates on rows
    // (`sort_rows`, UP pinned first); without folders the existing
    // file sort applies unchanged. Either sort is skipped while
    // any duplicate toggle is on or fuzzy is active (the fuzzy /
    // duplicate order stands).
    let rows: Vec<GridRow> = if folder_active {
        let mut folded = folder_view(filtered, &nav_path_now, display.randomize_folders_screenshots);
        if !any_dup_on && !fuzzy_active {
            let sort_now = *filters.sort_mode.read();
            let seed = *filters.sort_shuffle_seed.read();
            sort_rows(&mut folded, sort_now, seed);
        }
        folded
    } else {
        let mut files = filtered;
        if !any_dup_on && !fuzzy_active {
            let sort_now = *filters.sort_mode.read();
            let seed = *filters.sort_shuffle_seed.read();
            sort_items(&mut files, sort_now, seed);
        }
        files.into_iter().map(GridRow::File).collect()
    };
    // Batch Select-all-visible target: real file indices from the
    // display rows only — folder/UP synthetics are excluded from
    // selection (navigation-only, never batch/open targets). When
    // folders are off this is every filtered item, as before.
    let filtered_indices: Vec<usize> = row_file_indices(&rows);
    // Delete confirmation data (Task 6): the target indices while the
    // modal is open, how many of them the current filter hides (the
    // warning line), and the file name for a single-target delete.
    let delete_now = delete_confirm.read().clone();
    let delete_hidden = delete_now
        .as_ref()
        .map(|targets| hidden_target_count(targets, &filtered_indices))
        .unwrap_or(0);
    let delete_single_name = delete_now
        .as_ref()
        .filter(|targets| targets.len() == 1)
        .and_then(|targets| items.iter().find(|item| item.index == targets[0]))
        .map(|item| item.file_name.clone())
        .unwrap_or_default();
    let selected = selected_hash
        .read()
        .as_ref()
        .and_then(|hash| items.iter().find(|item| &item.hash == hash).cloned());
    let selected_full_path = selected
        .as_ref()
        .and_then(|item| full_path_for(&hub_object, item));
    let selected_path_text = selected_full_path
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "(inputDirs にソースが見つかりません)".to_string());
    // Details-pane transcript viewer: the selected video's sidecar is
    // read on each render; reading `transcript_version` subscribes the
    // view so a finished transcription reloads it. Photos never carry
    // transcripts.
    let selected_transcript = selected
        .as_ref()
        .filter(|item| !item.is_photo)
        .map(|item| {
            let _version = *transcript_version.read();
            match hub_asset_folder(&hub_path.read(), &hub_object) {
                Some(asset_folder) => {
                    vha_core::transcript::load_transcript(&asset_folder, &item.hash)
                }
                None => Err("ハブのフォルダが特定できません".to_string()),
            }
        });
    // Toolbar filter label (clear affordance below): the filtered
    // person's display name, falling back to the raw id.
    let person_filter_label = if person_filter_now.is_empty() {
        String::new()
    } else {
        persons
            .iter()
            .find(|person| person.person_id == person_filter_now)
            .map(|person| person.display_name.clone())
            .unwrap_or_else(|| person_filter_now.clone())
    };
    // (Slice 11, Task 1: the selected item's stars label, the
    // rename local error note — derived from the App status note
    // the bridge arm sets on rename failure, mapped from raw
    // RIGHTCLICK.* keys and suppressed once the user interacts
    // with the rename input — and the tag input/note values are
    // now derived inside `MetaEditor` from the item and the prop
    // Signals passed down below, exactly as computed here before
    // the extraction.)

    // Details-pane tag editor state (Task 3): chips for the selected
    // item, the typeahead suggestion over ALL hub manual tags
    // (recomputed per keystroke from the current input), the sorted
    // batch-selection indices, and the picker popover state.
    let selected_chips = selected
        .as_ref()
        .map(|item| {
            display_tags(
                &item.tags,
                &item.clean_name,
                &item.partial_path,
                manual_tags_on,
                auto_file_on,
                auto_folder_on,
                &tag_colors,
            )
        })
        .unwrap_or_default();
    // Selected item's own keyed tag-input draft (Task 2): the
    // pane suggestion derives from it exactly as before; other
    // rows derive their own drafts at their row sites below.
    let tag_input_now = selected
        .as_ref()
        .map(|item| editor_display(&tag_input.read(), item.index, ""))
        .unwrap_or_default();
    let all_manual_tags: Vec<String> = items
        .iter()
        .flat_map(|item| item.tags.iter().cloned())
        .collect();
    let tag_suggestion = manual_tag_suggestion(&all_manual_tags, tag_input_now.trim());
    let batch_on = *batch_mode.read();
    let selection_set: std::collections::HashSet<usize> = tag_selection.read().clone();
    let selection_indices: Vec<usize> = {
        let mut indices: Vec<usize> = selection_set.iter().copied().collect();
        indices.sort_unstable();
        indices
    };
    let picker_now = picker_tag.read().clone();
    let picker_pos_now = *picker_pos.read();
    let selected_count = selection_indices.len();
    // Context-menu shell state: `context_now` is the open target (None
    // = closed) and the header names how many items the menu acts on
    // (the right-clicked item is always in the selection, so 1 is the
    // floor).
    let context_now = *context_menu.read();
    // Hub indices the menu acts on (Task 5): the whole selection when
    // the opened item is part of it, otherwise just that item. The
    // header count and every bulk action resolve through this list.
    let context_targets: Vec<usize> = context_now
        .map(|target| menu_targets(target.index, &selection_set))
        .unwrap_or_default();
    // The menu's target item, re-derived from the current hub object
    // every render so its star/heart state reflects a just-applied
    // mutation immediately.
    let context_item = context_now.and_then(|target| {
        items
            .iter()
            .find(|item| item.index == target.index)
            .cloned()
    });
    // A group is "favorite" only when every target is (mixed ⇒ the
    // toggle turns all on); the check mark and the next value share it.
    let menu_all_favorite = !context_targets.is_empty()
        && context_targets.iter().all(|index| {
            items
                .iter()
                .find(|item| item.index == *index)
                .is_some_and(file_row_is_favorite)
        });
    let context_count = context_targets.len().max(1);
    // Playlist section (Task 5) is menu-only as well: capture the target
    // items (identity, title, hash) and the open hub's asset folder for
    // their thumbnail copies while the menu is open. A closed menu costs
    // nothing.
    let (menu_playlist_items, menu_asset_folder) = if context_now.is_some() {
        let hub_path_now = hub_path.read().clone();
        let asset_folder = hub_asset_folder(&hub_path_now, &hub_object);
        let added_at = unix_now();
        let targets: Vec<PlaylistItem> = context_targets
            .iter()
            .filter_map(|index| items.iter().find(|item| item.index == *index))
            .filter_map(|item| {
                playlist_item_from_grid_item(item, &hub_path_now, &hub_object, added_at)
            })
            .collect();
        (targets, asset_folder)
    } else {
        (Vec::new(), None)
    };
    // Playlists as of this render: the menu rows derive ✓ from it, and
    // every click re-reads the Signal for the live list before saving.
    let menu_playlists_now = if context_now.is_some() {
        playlists.read().clone()
    } else {
        PlaylistsFile::default()
    };
    let playlists_load_failed_now = *playlists_load_failed.read();
    let playlist_menu_note_now = playlist_menu_note.read().clone();
    // Tag section data (Task 4) is menu-only: computed while the
    // context menu is open, never for a closed menu (a select-all on a
    // large hub would otherwise rescan the whole hub every render).
    // One pass over `items` keeps the selected rows in hub order,
    // paired with their manual tags, and the sorted union feeds the
    // tri-state chips. Recomputed per render while open, so a
    // just-applied mutation updates the marks immediately.
    let (selection_tag_indices, selection_tags, menu_tags) = if context_now.is_some() {
        let selection_tag_rows: Vec<(usize, Vec<String>)> = items
            .iter()
            .filter(|item| selection_set.contains(&item.index))
            .map(|item| (item.index, item.tags.clone()))
            .collect();
        let indices: Vec<usize> = selection_tag_rows.iter().map(|(index, _)| *index).collect();
        // Move the tags out of the rows instead of cloning them again.
        let per_item_tags: Vec<Vec<String>> = selection_tag_rows
            .into_iter()
            .map(|(_, tags)| tags)
            .collect();
        let mut union: Vec<String> = Vec::new();
        for tags in &per_item_tags {
            for tag in tags {
                if !union.contains(tag) {
                    union.push(tag.clone());
                }
            }
        }
        union.sort();
        (indices, per_item_tags, union)
    } else {
        (Vec::new(), Vec::new(), Vec::new())
    };
    // Draft for the menu's add-tag input; Enter submits to every
    // selected index and clears it.
    let mut menu_tag_draft_signal = menu_tag_draft;
    let menu_tag_draft_now = menu_tag_draft.read().clone();
    // Handler-specific copies for the toolbar batch toggle (exit
    // clears mode + selection in that one gesture).
    let mut batch_mode_button = batch_mode;
    let mut batch_selection_button = tag_selection;
    let batch_button_on = batch_on;
    // Handler copies for the showFolders toolbar toggle (Slice 8):
    // flips the App-owned Signal (the App-side effect persists it
    // via the settings commit path), clears the nav path when
    // turning off, and resets the virtualizer scroll.
    let mut show_folders_button = show_folders;
    let mut folder_path_button = folder_path;
    let mut first_row_button = first_row;
    let show_folders_button_on = show_folders_now;
    // Breadcrumb chips for the current nav path (rendered only
    // while the folder stage is active, above the grid).
    let breadcrumb_now = breadcrumb_chips(&nav_path_now);

    // --- Filters panel data (Phase 3 Slice 7, Task 3) ---
    // Sort dropdown entries in Angular `sort-order.component.html`
    // order, gated by the `sortOption*` toggles; `default` and
    // `random` are always present. `hash` has no Angular dropdown
    // entry, so it never appears as a gated entry. If the
    // persisted/current mode has no entry (gated off or hash), it
    // is appended so the select never misreports the active sort.
    let sort_mode_now = *filters.sort_mode.read();
    let mut sort_entries: Vec<(SortMode, &'static str)> =
        vec![(SortMode::Default, "デフォルト")];
    if filters.sort_opt_alphabetical {
        sort_entries.push((SortMode::AlphabetAsc, "名前順 ▲"));
        sort_entries.push((SortMode::AlphabetDesc, "名前順 ▼"));
    }
    if filters.sort_opt_alphabetical2 {
        sort_entries.push((SortMode::AlphabetAsc2, "名前順2 ▲"));
        sort_entries.push((SortMode::AlphabetDesc2, "名前順2 ▼"));
    }
    if filters.sort_opt_time {
        sort_entries.push((SortMode::TimeAsc, "長さ ▲"));
        sort_entries.push((SortMode::TimeDesc, "長さ ▼"));
    }
    if filters.sort_opt_size {
        sort_entries.push((SortMode::SizeAsc, "サイズ ▲"));
        sort_entries.push((SortMode::SizeDesc, "サイズ ▼"));
    }
    if filters.sort_opt_last_played {
        sort_entries.push((SortMode::LastPlayedAsc, "最終再生 ▲"));
        sort_entries.push((SortMode::LastPlayedDesc, "最終再生 ▼"));
    }
    if filters.sort_opt_times_played {
        sort_entries.push((SortMode::TimesPlayedAsc, "再生回数 ▲"));
        sort_entries.push((SortMode::TimesPlayedDesc, "再生回数 ▼"));
    }
    if filters.sort_opt_star {
        sort_entries.push((SortMode::StarAsc, "スター ▲"));
        sort_entries.push((SortMode::StarDesc, "スター ▼"));
    }
    if filters.sort_opt_year {
        sort_entries.push((SortMode::YearAsc, "年 ▲"));
        sort_entries.push((SortMode::YearDesc, "年 ▼"));
    }
    if filters.sort_opt_modified {
        sort_entries.push((SortMode::ModifiedAsc, "更新日 ▲"));
        sort_entries.push((SortMode::ModifiedDesc, "更新日 ▼"));
    }
    if filters.sort_opt_created {
        sort_entries.push((SortMode::CreatedAsc, "作成日 ▲"));
        sort_entries.push((SortMode::CreatedDesc, "作成日 ▼"));
    }
    if filters.sort_opt_tags {
        sort_entries.push((SortMode::TagsAsc, "タグ数 ▲"));
        sort_entries.push((SortMode::TagsDesc, "タグ数 ▼"));
    }
    if filters.sort_opt_aspect_ratio {
        sort_entries.push((SortMode::AspectAsc, "アスペクト比 ▲"));
        sort_entries.push((SortMode::AspectDesc, "アスペクト比 ▼"));
    }
    if filters.sort_opt_folder_size {
        sort_entries.push((SortMode::FolderSizeAsc, "動画数 ▲"));
        sort_entries.push((SortMode::FolderSizeDesc, "動画数 ▼"));
    }
    if filters.sort_opt_fps {
        sort_entries.push((SortMode::FpsAsc, "FPS ▲"));
        sort_entries.push((SortMode::FpsDesc, "FPS ▼"));
    }
    if filters.sort_opt_playlist {
        sort_entries.push((SortMode::PlaylistAsc, "プレイリスト ▲"));
        sort_entries.push((SortMode::PlaylistDesc, "プレイリスト ▼"));
    }
    sort_entries.push((SortMode::Random, "ランダム"));
    if !sort_entries.iter().any(|(mode, _)| *mode == sort_mode_now) {
        sort_entries.push((sort_mode_now, sort_mode_now.to_setting()));
    }
    // Panel handler copies (search-variant inputs bind their
    // App-owned Signals; the sort select sets `sort_mode` — the
    // App-side persistence effect writes `appState.currentSort` —
    // and reseeds the shuffle on Random (re)selection).
    let mut sort_mode_set = filters.sort_mode;
    let mut sort_seed_set = filters.sort_shuffle_seed;
    let mut magic_input = filters.magic_string;
    let mut regex_input = filters.regex_query;
    let mut fuzzy_input = filters.fuzzy_query;
    let mut starts_with_input = filters.starts_with_query;
    let magic_now_text = magic_now.clone();
    // One-shot focus for the search inputs (`focusOnFile` /
    // `focusOnMagic` / `fuzzySearch`): every search input registers its
    // mounted handle by id (TagFilterRow rows, magic, fuzzy), and this
    // effect resolves the pending request once the target exists. The
    // request clears before focusing so a later remount never
    // re-steals focus; reading the registry subscribes the effect to
    // mounts arriving after the request.
    let search_inputs_mounted = use_signal(
        std::collections::HashMap::<&'static str, std::rc::Rc<MountedData>>::new,
    );
    {
        let mut focus_request_effect = display.focus_request;
        let mounted_inputs_effect = search_inputs_mounted;
        use_effect(move || {
            let Some(target) = *focus_request_effect.read() else {
                return;
            };
            let Some(element) = mounted_inputs_effect.read().get(target).cloned() else {
                return;
            };
            focus_request_effect.set(None);
            spawn(async move {
                let _ = element.set_focus(true).await;
            });
        });
    }
    let mut magic_mounted_input = search_inputs_mounted;
    let mut fuzzy_mounted_input = search_inputs_mounted;
    let regex_now_text = regex_now.clone();
    let fuzzy_now_text = fuzzy_now.clone();
    let starts_with_now_text = filters.starts_with_query.read().clone();
    // Range rows: (input-id prefix, label, toggle-on, current
    // bounds, left-clear default, Signal). Left-clear defaults
    // per ruling (d): 0 everywhere except timesPlayed (-1).
    let range_specs: Vec<(
        &'static str,
        &'static str,
        bool,
        RangeState,
        f64,
        Signal<RangeState>,
    )> = vec![
        (
            "duration",
            "長さ",
            filters.duration_filter_on,
            *filters.duration_range.read(),
            0.0,
            filters.duration_range,
        ),
        (
            "size",
            "サイズ",
            filters.size_filter_on,
            *filters.size_range.read(),
            0.0,
            filters.size_range,
        ),
        (
            "timesPlayed",
            "再生回数",
            filters.times_played_filter_on,
            *filters.times_played_range.read(),
            -1.0,
            filters.times_played_range,
        ),
        (
            "year",
            "年",
            filters.year_filter_on,
            *filters.year_range.read(),
            0.0,
            filters.year_range,
        ),
        (
            "resolution",
            "解像度",
            filters.resolution_filter_on,
            *filters.resolution_range.read(),
            0.0,
            filters.resolution_range,
        ),
        (
            "star",
            "スター",
            filters.star_filter_on,
            *filters.star_range.read(),
            0.0,
            filters.star_range,
        ),
    ];

    let (geometry_columns, geometry_row_h) = grid_geometry(mode);
    let is_thumb_grid = matches!(mode, ViewMode::Thumbnail | ViewMode::Clips);
    // Tile-grid zoom and density: the tile width is the App-owned
    // zoom Signal (makeLarger/makeSmaller); the row pitch recomputes
    // from it (image height stays 135) plus the compact/showTags
    // caption budget. Every other mode keeps its fixed geometry row.
    let tile_w = *display.tile_width.read();
    let row_h = if is_thumb_grid {
        thumbnail_row_height(display.compact_view_on, display.show_tags_on)
    } else {
        geometry_row_h
    };
    let thumb_img_w = thumbnail_image_width(tile_w, display.compact_view_on);
    // Both branches name `padding` explicitly: the renderer's style
    // diff restores properties the new style string omits, so the
    // compact `padding:0` would otherwise stick after toggling off.
    let tile_padding_style = if display.compact_view_on { "padding:0;" } else { "padding:4px;" };
    let caption_margin_style = if display.compact_view_on {
        "margin:0;"
    } else {
        "margin:4px 0 0 0;"
    };
    // Measured grid viewport (content width and available height of
    // the scroll container). Before the first ResizeObserver push both
    // values are 0 and the nominal constants stand in; afterwards the
    // SAME derived values feed the CSS tracks, the spacer height and the
    // visible window. A measured width with a 0 height (window smaller
    // than the chrome above the grid) is a real 0 measurement, not
    // "unmeasured": the scroller collapses instead of re-inflating.
    let (grid_view_w, grid_view_h) = *grid_viewport.read();
    let grid_measured = grid_view_w > 0.0;
    let columns = if is_thumb_grid {
        grid_columns_for(
            if grid_measured {
                grid_view_w
            } else {
                GRID_COLUMNS as f64 * tile_w
            },
            tile_w,
        )
    } else {
        geometry_columns
    };
    let visible_rows = if is_thumb_grid {
        visible_rows_for(
            if grid_measured {
                grid_view_h
            } else {
                VISIBLE_ROWS as f64 * row_h as f64
            },
            row_h,
        )
    } else {
        VISIBLE_ROWS
    };
    // The window starts at a partial row (scroll_top is not a row
    // multiple), so one overscan row covers the viewport bottom. The
    // old fixed viewport was exactly 5 rows, which hid this; a
    // measured viewport always has a remainder.
    let window_rows = if is_thumb_grid {
        visible_rows + 1
    } else {
        VISIBLE_ROWS
    };
    let total = rows.len();
    // Full-view variable virtualization (Slice 10, Task 1): only
    // Full derives its window and spacer height from prefix sums
    // over the per-item `screens` counts; every other mode keeps
    // the fixed-row math below byte-identical. The folder stage
    // is inactive in Full (`folder_stage_active` excludes it), so
    // display rows are File rows only; the Folder/UP arms map
    // defensively to one strip row and are unreachable here.
    let is_full = mode == ViewMode::Full;
    let full_screens: Vec<u64> = if is_full {
        rows.iter()
            .map(|row| match row {
                GridRow::File(item) => item.screens,
                GridRow::Folder(_) | GridRow::Up { .. } => 1,
            })
            .collect()
    } else {
        Vec::new()
    };
    let full_prefix: Vec<f64> = if is_full {
        full_prefix_heights(&full_screens)
    } else {
        Vec::new()
    };
    let full_scroll_top_now = *full_scroll_top.read();
    let first = (*first_row.read()).min(total.div_ceil(columns).saturating_sub(1).max(0));
    let (start, end) = if is_full {
        full_visible_window(&full_prefix, full_scroll_top_now, FULL_VIEWPORT_H)
    } else {
        visible_range(total, first, window_rows, columns)
    };
    // In Full the status line reads the window start item (the
    // fixed-row `first` index has no meaning for variable rows).
    let first = if is_full { start } else { first };
    let total_rows = total.div_ceil(columns.max(1));
    let visible: Vec<GridRow> = rows.get(start..end).map(|s| s.to_vec()).unwrap_or_default();
    // Display-ordered hub indices (File rows only, in the grid's
    // current sort/filter order): the Shift+click range spans this
    // order, not raw hub indices. Shared into every tile handler by
    // Arc so a click can slice it without cloning the whole list.
    let display_indices: Arc<Vec<usize>> = Arc::new(
        rows.iter()
            .filter_map(|row| match row {
                GridRow::File(item) => Some(item.index),
                GridRow::Folder(_) | GridRow::Up { .. } => None,
            })
            .collect(),
    );
    // Transcription queue for the toolbar button: the batch selection
    // when non-empty, otherwise every filtered item in display order.
    let transcription_targets =
        transcription_queue(&items, &display_indices, &selection_set, &hub_object);
    let view_height = if is_full {
        FULL_VIEWPORT_H as usize
    } else {
        VISIBLE_ROWS * row_h
    };
    // Scroll container height: the Thumbnail/Clips tile grid is sized to
    // the measured available height, clamped to at least one row (the same
    // numbers the visible rows derive from; below one row the page scrolls
    // - accepted when the chrome above the grid outgrows a small window).
    // The row-list modes keep the fixed nominal viewport.
    let scroller_height_style = if is_thumb_grid {
        if grid_measured {
            format!(
                "height:{}px;",
                grid_viewport_height(grid_view_h, row_h)
            )
        } else {
            format!("height:{}px;", VISIBLE_ROWS * row_h)
        }
    } else {
        format!("height:{view_height}px;")
    };
    // Full spacer/top geometry (prefix-sum total and the window's
    // top offset); zero/unused in the fixed-row modes.
    let full_total_height = full_prefix.last().copied().unwrap_or(0.0);
    let full_top_px = full_prefix.get(start).copied().unwrap_or(0.0);
    // Scroll-handler copies: the Full branch needs the prefix sums
    // to translate raw pixel scroll into an item index.
    let full_prefix_scroll = full_prefix.clone();
    let mut full_scroll_top_scroll = full_scroll_top;
    let full_mode_scroll = is_full;

    // Toolbar exports (CSV / NFO): the dialogs run async exactly like the
    // hub-open picker, and one guard shared by both buttons keeps a second
    // dialog from opening while the first is up. The export work runs in
    // the spawned task once the dialog resolves; a cancelled dialog does
    // nothing and failures land in the status note.
    let mut export_dialog_open = use_signal(|| false);
    let csv_hub = hub_object.clone();
    let nfo_hub = hub_object.clone();
    let csv_export_status = status_note;
    let nfo_export_status = status_note;
    // Contact-sheet export: same async-dialog guard as the CSV/NFO rows
    // (one dialog at a time), composing from the filtered display order.
    let sheet_hub = hub_object.clone();
    let sheet_items = items.clone();
    let sheet_display = display_indices.clone();
    let sheet_status = status_note;
    // Subtitle exports (SRT / VTT): same guard; targets are the batch
    // selection when non-empty, else the filtered display order. The
    // hub value and item list are cloned per button because each
    // onclick closure owns its captures; the Signals are Copy handles.
    let subtitle_hub_srt = hub_object.clone();
    let subtitle_hub_vtt = hub_object.clone();
    let subtitle_items_srt = items.clone();
    let subtitle_items_vtt = items.clone();
    let subtitle_display_srt = display_indices.clone();
    let subtitle_display_vtt = display_indices.clone();
    let subtitle_selection = tag_selection;
    let subtitle_hub_path = hub_path;
    let subtitle_status_srt = status_note;
    let subtitle_status_vtt = status_note;

    rsx! {
        div {
            class: "home-fill",
            style: "width: 100%; flex: 1; min-height: 0; display: flex; flex-direction: column;",
            // `hideRibbon` (toggleMinimalMode): the whole toolbar row
            // stays mounted but hidden, so the search input keeps its
            // text and view-mode handlers keep their Signals. Both
            // branches spell out `display`: the renderer's style diff
            // restores omitted properties, so a restore string without
            // it would keep `display:none`.
            div {
                class: "toolbar-row",
                style: if display.hide_ribbon_on { "display:none;" } else { "display:flex; margin-bottom: 8px;" },
                input {
                    r#type: "text",
                    placeholder: "検索 (名前・ファイル名・パス)",
                    value: "{query_now}",
                    oninput: move |e: FormEvent| query.set(e.value()),
                    class: "field search-input",
                }
                if !person_filter_now.is_empty() {
                    // Clear affordance in the toolbar, shown whenever
                    // a filter is active REGARDLESS of the sidebar
                    // gate (the sidebar may be hidden while a filter
                    // set elsewhere is still narrowing the grid).
                    button {
                        title: "人物フィルターをクリア",
                        onclick: move |_| person_filter.set(String::new()),
                        class: "btn",
                        "人物フィルターをクリア: {person_filter_label} ✕"
                    }
                }
                // Filtered count (pre-sort; Angular countPipe).
                // The regex compile-error note renders at the
                // regex input in the filters panel below.
                span { class: "meta", "{filtered_count} items" }
                // Inactive branches spell out `font-weight: normal`
                // (never ""): the interpreter's style setter
                // restores omitted inline properties, so an empty
                // style would leave a previously-bold button bold
                // forever (fix wave, P2 bold evidence).
                button {
                    onclick: move |_| view_mode.set(ViewMode::Thumbnail),
                    class: "btn",
                    style: if mode == ViewMode::Thumbnail { "font-weight: bold;" } else { "font-weight: normal;" },
                    "サムネイル"
                }
                button {
                    onclick: move |_| view_mode.set(ViewMode::Filmstrip),
                    class: "btn",
                    style: if mode == ViewMode::Filmstrip { "font-weight: bold;" } else { "font-weight: normal;" },
                    "フィルムストリップ"
                }
                button {
                    onclick: move |_| view_mode.set(ViewMode::Clips),
                    class: "btn",
                    style: if mode == ViewMode::Clips { "font-weight: bold;" } else { "font-weight: normal;" },
                    "クリップ"
                }
                button {
                    onclick: move |_| view_mode.set(ViewMode::Files),
                    class: "btn",
                    style: if mode == ViewMode::Files { "font-weight: bold;" } else { "font-weight: normal;" },
                    "テキスト表示"
                }
                button {
                    onclick: move |_| view_mode.set(ViewMode::Full),
                    class: "btn",
                    style: if mode == ViewMode::Full { "font-weight: bold;" } else { "font-weight: normal;" },
                    "全画面"
                }
                // Details/Details2 toolbar buttons (Slice 11,
                // Task 2): labels match the settings shortcut
                // names (showDetails/showDetails2); same
                // active-bold / explicit-normal convention as
                // every other mode button above (slice-6 lesson).
                button {
                    onclick: move |_| view_mode.set(ViewMode::Details),
                    class: "btn",
                    style: if mode == ViewMode::Details { "font-weight: bold;" } else { "font-weight: normal;" },
                    "詳細表示"
                }
                button {
                    onclick: move |_| view_mode.set(ViewMode::Details2),
                    class: "btn",
                    style: if mode == ViewMode::Details2 { "font-weight: bold;" } else { "font-weight: normal;" },
                    "詳細表示（2列）"
                }
                button {
                    "aria-label": "batchModeButton",
                    title: "バッチモード: ONの間はグリッドクリックで選択し、チップ/入力が選択中のアイテムに適用されます",
                    class: "btn",
                    style: if batch_on { "font-weight: bold;" } else { "font-weight: normal;" },
                    onclick: move |_| {
                        let next = !batch_button_on;
                        batch_mode_button.set(next);
                        if !next {
                            batch_selection_button.set(std::collections::HashSet::new());
                        }
                    },
                    "バッチモード"
                }
                button {
                    "aria-label": "showFolders",
                    title: "フォルダ表示の切り替え (サムネイル・テキスト・クリップ表示でのみ適用)",
                    class: "btn",
                    style: if show_folders_button_on { "font-weight: bold;" } else { "font-weight: normal;" },
                    onclick: move |_| {
                        let next = !show_folders_button_on;
                        show_folders_button.set(next);
                        // Nav-path clear rule on toggle-off
                        // (factored + tested); persistence to
                        // settings runs in the App-side effect.
                        let current_path = folder_path_button.read().clone();
                        folder_path_button.set(folder_path_after_show_folders_toggle(
                            &current_path,
                            next,
                        ));
                        first_row_button.set(0);
                    },
                    "フォルダ"
                }
                PlaylistPanel { playlists, playlists_load_failed, playlist_panel_open, open_playlist, settings, hub: hub_object.clone() }
                SmartBinsPanel { smart_bins, smart_bins_load_failed, smart_bins_panel_open, current_filter, on_apply_smart_bin }
                BinsPanel { bins, bins_load_failed, hub_path, hub_object: hub_object.clone(), selection: tag_selection, items: items.clone(), settings }
                DuplicatesPanel { duplicate_panel_open, duplicate_mode: filters.duplicate_mode, items: items.clone(), delete_confirm, on_meta_mutate }
                button {
                    class: "btn",
                    title: "ハブのメタデータを CSV に書き出し",
                    onclick: move |_| {
                        if *export_dialog_open.read() {
                            return;
                        }
                        export_dialog_open.set(true);
                        let hub = csv_hub.clone();
                        let mut open = export_dialog_open;
                        let mut note = csv_export_status;
                        spawn(async move {
                            let picked = rfd::AsyncFileDialog::new()
                                .set_file_name("video-hub-metadata.csv")
                                .add_filter("CSV", &["csv"])
                                .save_file()
                                .await;
                            open.set(false);
                            let Some(handle) = picked else { return };
                            let images = hub
                                .get("images")
                                .and_then(Value::as_array)
                                .cloned()
                                .unwrap_or_default();
                            let csv = metadata_csv(&images, &input_dir_paths(&hub));
                            match std::fs::write(handle.path(), csv.as_bytes()) {
                                Ok(()) => note.set(format!(
                                    "CSV を書き出しました: {}",
                                    handle.path().display()
                                )),
                                Err(error) => {
                                    note.set(format!("CSV の書き出しに失敗しました: {error}"))
                                }
                            }
                        });
                    },
                    "CSV書き出し"
                }
                button {
                    class: "btn",
                    title: "各画像の NFO をフォルダに書き出し",
                    onclick: move |_| {
                        if *export_dialog_open.read() {
                            return;
                        }
                        export_dialog_open.set(true);
                        let hub = nfo_hub.clone();
                        let mut open = export_dialog_open;
                        let mut note = nfo_export_status;
                        spawn(async move {
                            let picked = rfd::AsyncFileDialog::new().pick_folder().await;
                            open.set(false);
                            let Some(handle) = picked else { return };
                            let root = handle.path().to_path_buf();
                            let images = hub
                                .get("images")
                                .and_then(Value::as_array)
                                .cloned()
                                .unwrap_or_default();
                            let mut written = 0usize;
                            for image in &images {
                                if image.get("deleted").and_then(Value::as_bool) == Some(true) {
                                    continue;
                                }
                                let file_name = image
                                    .get("fileName")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default();
                                if file_name.is_empty() {
                                    continue;
                                }
                                let partial_path = image
                                    .get("partialPath")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default();
                                // Keep only normal components: a leading
                                // separator or `..` in partialPath must not
                                // escape the chosen folder.
                                let relative: PathBuf = nfo_relative_path(partial_path, file_name)
                                    .components()
                                    .filter(|part| {
                                        matches!(part, std::path::Component::Normal(_))
                                    })
                                    .collect();
                                let target = root.join(relative);
                                if let Some(parent) = target.parent() {
                                    if let Err(error) = std::fs::create_dir_all(parent) {
                                        note.set(format!(
                                            "NFO の書き出しに失敗しました: {error}"
                                        ));
                                        return;
                                    }
                                }
                                if let Err(error) =
                                    std::fs::write(&target, nfo_for_image(image))
                                {
                                    note.set(format!("NFO の書き出しに失敗しました: {error}"));
                                    return;
                                }
                                written += 1;
                            }
                            note.set(format!("NFO を書き出しました: {written} 件"));
                        });
                    },
                    "NFO書き出し"
                }
                button {
                    class: "btn",
                    title: "表示中のアイテムからコンタクトシート (PNG) を書き出し",
                    onclick: move |_| {
                        if *export_dialog_open.read() {
                            return;
                        }
                        export_dialog_open.set(true);
                        let display = sheet_display.clone();
                        let items_for_sheet = sheet_items.clone();
                        let hub = sheet_hub.clone();
                        let hub_path_now = hub_path.read().clone();
                        let mut open = export_dialog_open;
                        let mut note = sheet_status;
                        spawn(async move {
                            let picked = rfd::AsyncFileDialog::new()
                                .set_file_name("contact-sheet.png")
                                .add_filter("PNG", &["png"])
                                .save_file()
                                .await;
                            open.set(false);
                            let Some(handle) = picked else { return };
                            let Some(asset_folder) = hub_asset_folder(&hub_path_now, &hub) else {
                                note.set("コンタクトシート: ハブのフォルダが特定できません".to_string());
                                return;
                            };
                            let sources =
                                contact_sheet_sources(&items_for_sheet, &display, &asset_folder);
                            let (sources, truncated) = contact_sheet_batch(&sources);
                            let mut tiles = Vec::new();
                            for source in sources {
                                if let Some(tile) =
                                    load_thumbnail(source, SHEET_TILE_W, SHEET_TILE_H)
                                {
                                    tiles.push(tile);
                                }
                            }
                            if tiles.is_empty() {
                                note.set("コンタクトシート: 対象がありません".to_string());
                                return;
                            }
                            let skipped = sources.len() - tiles.len();
                            let sheet = compose_sheet(
                                &tiles,
                                SHEET_COLUMNS,
                                SHEET_TILE_W,
                                SHEET_TILE_H,
                                SHEET_GAP,
                            );
                            let limit_note = if truncated {
                                format!("（先頭 {CONTACT_SHEET_MAX_TILES} 件のみ）")
                            } else {
                                String::new()
                            };
                            match save_sheet(handle.path(), &sheet) {
                                Ok(()) => note.set(if skipped > 0 {
                                    format!(
                                        "コンタクトシートを書き出しました: {} 件（{} 件はサムネイルなし）{limit_note}",
                                        tiles.len(),
                                        skipped
                                    )
                                } else {
                                    format!(
                                        "コンタクトシートを書き出しました: {} 件{limit_note}",
                                        tiles.len()
                                    )
                                }),
                                Err(error) => note.set(format!(
                                    "コンタクトシートの書き出しに失敗しました: {error}"
                                )),
                            }
                        });
                    },
                    "コンタクトシート"
                }
                button {
                    class: "btn",
                    title: "選択中（無ければ表示中）の動画の字幕 (SRT) をフォルダに書き出し",
                    onclick: move |_| {
                        start_subtitle_export(
                            SubtitleFormat::Srt,
                            subtitle_hub_srt.clone(),
                            subtitle_hub_path,
                            subtitle_items_srt.clone(),
                            subtitle_display_srt.clone(),
                            subtitle_selection,
                            export_dialog_open,
                            subtitle_status_srt,
                        );
                    },
                    "字幕 (SRT)"
                }
                button {
                    class: "btn",
                    title: "選択中（無ければ表示中）の動画の字幕 (VTT) をフォルダに書き出し",
                    onclick: move |_| {
                        start_subtitle_export(
                            SubtitleFormat::Vtt,
                            subtitle_hub_vtt.clone(),
                            subtitle_hub_path,
                            subtitle_items_vtt.clone(),
                            subtitle_display_vtt.clone(),
                            subtitle_selection,
                            export_dialog_open,
                            subtitle_status_vtt,
                        );
                    },
                    "字幕 (VTT)"
                }
                button {
                    class: "btn",
                    title: "表示中の動画を文字起こし（選択中があれば選択中のみ）",
                    onclick: {
                        let queue = transcription_targets.clone();
                        move |_| on_transcribe.call(queue.clone())
                    },
                    "文字起こし"
                }
            }
            if !union_now.is_empty()
                || !intersection_now.is_empty()
                || !exclusion_now.is_empty()
                || filters.union_on
                || filters.intersection_on
                || filters.exclusion_on
                || batch_on
            {
                div { class: "toolbar",
                    TagFilterRow {
                        key: "tagUnion",
                        label: "タグ検索(OR)",
                        input_id: "tagUnion",
                        placeholder: "いずれかのタグを入力してEnter",
                        clear_aria: "clear tagUnion",
                        set: filters.tag_union,
                        toggle_on: filters.union_on,
                        mounted_inputs: search_inputs_mounted,
                    }
                    TagFilterRow {
                        key: "tagIntersection",
                        label: "タグ検索(AND)",
                        input_id: "tagIntersection",
                        placeholder: "すべてのタグを入力してEnter",
                        clear_aria: "clear tagIntersection",
                        set: filters.tag_intersection,
                        toggle_on: filters.intersection_on,
                        mounted_inputs: search_inputs_mounted,
                    }
                    TagFilterRow {
                        key: "tagExclusion",
                        label: "除外するタグ",
                        input_id: "tagExclusion",
                        placeholder: "除外するタグを入力してEnter",
                        clear_aria: "clear tagExclusion",
                        set: filters.tag_exclusion,
                        toggle_on: filters.exclusion_on,
                        mounted_inputs: search_inputs_mounted,
                    }
                    if batch_on {
                        {
                            let mut select_all_selection = tag_selection;
                            let select_all_indices = filtered_indices.clone();
                            let mut clear_selection = tag_selection;
                            rsx! {
                                div { style: "display: flex; gap: 8px; align-items: center; margin-top: 4px;",
                                    span { style: "font-weight: bold;", "{selected_count} 件選択中" }
                                    button {
                                        "aria-label": "select all visible",
                                        title: "表示中のフィルターに一致するすべてのアイテムを選択",
                                        class: "btn",
                                        onclick: move |_| {
                                            select_all_selection.set(
                                                select_all_indices.iter().copied().collect(),
                                            );
                                        },
                                        "表示中をすべて選択"
                                    }
                                    button {
                                        "aria-label": "clear batch selection",
                                        title: "選択をクリア (バッチモードは継続)",
                                        class: "btn",
                                        onclick: move |_| clear_selection.set(std::collections::HashSet::new()),
                                        "クリア"
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // Filters panel (Slice 7, Task 3): toolbar-adjacent
            // section under the tag rows. Rows render only while
            // their settings toggle is on (token/TagFilterRow rows
            // self-hide while off+empty); the only-views /
            // duplicate / hide-offline checkboxes always render
            // (controlled by their settings toggles via
            // `on_query_toggle`).
            div { class: "filter-panel",
                if filters.sort_order_on {
                    div { style: "display: flex; gap: 6px; align-items: center; margin-bottom: 6px;",
                        label {
                            "並び替え: "
                            select {
                                "aria-label": "sort",
                                disabled: any_dup_on,
                                onchange: move |e: FormEvent| {
                                    let mode = SortMode::from_setting(&e.value());
                                    sort_mode_set.set(mode);
                                    if mode == SortMode::Random {
                                        sort_seed_set.set(seed_from_time());
                                    }
                                },
                                for (entry_mode, entry_label) in sort_entries {
                                    option {
                                        value: "{entry_mode.to_setting()}",
                                        selected: sort_mode_now == entry_mode,
                                        "{entry_label}"
                                    }
                                }
                            }
                        }
                    }
                }
                if filters.magic_on {
                    div { style: "display: flex; gap: 6px; align-items: center; margin-bottom: 4px;",
                        span { style: "font-weight: bold; font-size: 12px;", "Magic検索" }
                        input {
                            id: "magic",
                            "aria-label": "magic",
                            r#type: "text",
                            placeholder: "Magic検索 (パス・ファイル名・タグ・人物名)",
                            value: "{magic_now_text}",
                            oninput: move |e: FormEvent| magic_input.set(e.value()),
                            onmounted: move |e: MountedEvent| {
                                magic_mounted_input.write().insert("magic", e.data());
                            },
                            class: "field search-input",
                        }
                    }
                }
                if filters.regex_on {
                    div { style: "display: flex; gap: 6px; align-items: center; margin-bottom: 4px;",
                        span { style: "font-weight: bold; font-size: 12px;", "正規表現" }
                        input {
                            "aria-label": "regex",
                            r#type: "text",
                            placeholder: "正規表現 (ファイル名)",
                            value: "{regex_now_text}",
                            oninput: move |e: FormEvent| regex_input.set(e.value()),
                            class: "field search-input",
                        }
                        if regex_is_error {
                            span { class: "meta text-danger", "regex error: invalid pattern" }
                        }
                    }
                }
                if filters.fuzzy_on {
                    div { style: "display: flex; gap: 6px; align-items: center; margin-bottom: 4px;",
                        span { style: "font-weight: bold; font-size: 12px;", "あいまい検索" }
                        input {
                            id: "fuzzy",
                            "aria-label": "fuzzy",
                            r#type: "text",
                            placeholder: "あいまい検索 (3文字以上)",
                            value: "{fuzzy_now_text}",
                            oninput: move |e: FormEvent| fuzzy_input.set(e.value()),
                            onmounted: move |e: MountedEvent| {
                                fuzzy_mounted_input.write().insert("fuzzy", e.data());
                            },
                            class: "field search-input",
                        }
                    }
                }
                if filters.starts_with_on {
                    div { style: "display: flex; gap: 6px; align-items: center; margin-bottom: 4px;",
                        span { style: "font-weight: bold; font-size: 12px;", "前方一致" }
                        input {
                            "aria-label": "startsWith",
                            r#type: "text",
                            placeholder: "前方一致 (名前の単語)",
                            value: "{starts_with_now_text}",
                            oninput: move |e: FormEvent| starts_with_input.set(e.value()),
                            class: "field search-input",
                        }
                    }
                }
                TagFilterRow {
                    key: "folderUnion",
                    label: "フォルダ検索(OR)",
                    input_id: "folderUnion",
                    placeholder: "いずれかのフォルダを入力してEnter",
                    clear_aria: "clear folderUnion",
                    set: filters.folder_union,
                    toggle_on: filters.folder_union_on,
                    mounted_inputs: search_inputs_mounted,
                }
                TagFilterRow {
                    key: "folderIntersection",
                    label: "フォルダ検索(AND)",
                    input_id: "folderIntersection",
                    placeholder: "すべてのフォルダを入力してEnter",
                    clear_aria: "clear folderIntersection",
                    set: filters.folder_intersection,
                    toggle_on: filters.folder_intersection_on,
                    mounted_inputs: search_inputs_mounted,
                }
                TagFilterRow {
                    key: "folderExclusion",
                    label: "除外するフォルダ",
                    input_id: "folderExclusion",
                    placeholder: "除外するフォルダを入力してEnter",
                    clear_aria: "clear folderExclusion",
                    set: filters.folder_exclusion,
                    toggle_on: filters.folder_exclusion_on,
                    mounted_inputs: search_inputs_mounted,
                }
                TagFilterRow {
                    key: "fileUnion",
                    label: "ファイル検索(OR)",
                    input_id: "fileUnion",
                    placeholder: "いずれかのファイルを入力してEnter",
                    clear_aria: "clear fileUnion",
                    set: filters.file_union,
                    toggle_on: filters.file_union_on,
                    mounted_inputs: search_inputs_mounted,
                }
                TagFilterRow {
                    key: "fileIntersection",
                    label: "ファイル検索(AND)",
                    input_id: "fileIntersection",
                    placeholder: "すべてのファイルを入力してEnter",
                    clear_aria: "clear fileIntersection",
                    set: filters.file_intersection,
                    toggle_on: filters.file_intersection_on,
                    mounted_inputs: search_inputs_mounted,
                }
                TagFilterRow {
                    key: "fileExclusion",
                    label: "除外するファイル",
                    input_id: "exclude",
                    placeholder: "除外するファイルを入力してEnter",
                    clear_aria: "clear exclude",
                    set: filters.file_exclusion,
                    toggle_on: filters.file_exclusion_on,
                    mounted_inputs: search_inputs_mounted,
                }
                TagFilterRow {
                    key: "videoNotes",
                    label: "メモ検索(AND)",
                    input_id: "videoNotes",
                    placeholder: "メモを入力してEnter",
                    clear_aria: "clear videoNotes",
                    set: filters.notes_tokens,
                    toggle_on: filters.notes_on,
                    mounted_inputs: search_inputs_mounted,
                }
                TagFilterRow {
                    key: "transcript",
                    label: "文字起こし検索(AND)",
                    input_id: "transcript",
                    placeholder: "文字起こしを入力してEnter (空白区切りでAND)",
                    clear_aria: "clear transcript",
                    set: transcript_tokens,
                    toggle_on: true,
                    split_whitespace: true,
                    mounted_inputs: search_inputs_mounted,
                }
                div { style: "display: flex; gap: 12px; align-items: center; flex-wrap: wrap; margin: 6px 0;",
                    for (toggle_key, toggle_label, toggle_checked) in [
                        ("showOnlyFavorites", "お気に入りのみ", filters.favorites_only_on),
                        ("showOnlyPlaylist", "再生リストのみ", filters.playlist_only_on),
                        ("hideOffline", "オフラインを非表示", filters.hide_offline_on),
                        ("duplicateLength", "重複(長さ)", filters.dup_length_on),
                        ("duplicateSize", "重複(サイズ)", filters.dup_size_on),
                        ("duplicateHash", "重複(ハッシュ)", filters.dup_hash_on),
                    ] {
                        {
                            let next_value = !toggle_checked;
                            let query_toggle_box = filters.on_query_toggle;
                            rsx! {
                                label { style: "font-size: 12px;",
                                    input {
                                        r#type: "checkbox",
                                        "aria-label": "{toggle_key}",
                                        checked: toggle_checked,
                                        onclick: move |_| query_toggle_box.call((toggle_key, next_value)),
                                    }
                                    " {toggle_label}"
                                }
                            }
                        }
                    }
                }
                for (range_id, range_label, range_on, range_now, left_default, range_sig) in range_specs {
                    if range_on {
                        {
                            let mut min_sig = range_sig;
                            let mut max_sig = range_sig;
                            let min_value = format_bound(range_now.left);
                            let max_value = format_bound(range_now.right);
                            let left_placeholder = left_default.to_string();
                            rsx! {
                                div { style: "display: flex; gap: 6px; align-items: center; margin-bottom: 4px;",
                                    span { style: "font-weight: bold; font-size: 12px;", "{range_label}" }
                                    input {
                                        "aria-label": "{range_id} min",
                                        r#type: "number",
                                        step: "any",
                                        placeholder: "{left_placeholder}",
                                        value: "{min_value}",
                                        oninput: move |e: FormEvent| {
                                            if let Some(value) = parse_bound(&e.value(), left_default) {
                                                let current = *min_sig.read();
                                                min_sig.set(RangeState { left: value, right: current.right });
                                            }
                                        },
                                        class: "field", style: "width: 110px;",
                                    }
                                    span { style: "font-size: 12px;", "〜" }
                                    input {
                                        "aria-label": "{range_id} max",
                                        r#type: "number",
                                        step: "any",
                                        placeholder: "∞",
                                        value: "{max_value}",
                                        oninput: move |e: FormEvent| {
                                            if let Some(value) = parse_bound(&e.value(), f64::INFINITY) {
                                                let current = *max_sig.read();
                                                max_sig.set(RangeState { left: current.left, right: value });
                                            }
                                        },
                                        class: "field", style: "width: 110px;",
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // Breadcrumbs bar (Slice 8): above the grid while the
            // folder stage is active. Home resets the path to root;
            // each segment chip sets the path to that prefix. All
            // clicks reset the virtualizer scroll — Angular's
            // scroll-memory restoration on the way back to root is
            // NOT implemented (recorded deviation).
            if folder_active {
                {
                    let mut home_path_click = folder_path;
                    let mut home_first_click = first_row;
                    let segment_path_click = folder_path;
                    let segment_first_click = first_row;
                    rsx! {
                        div { style: "display: flex; gap: 6px; align-items: center; margin-bottom: 8px;",
                            button {
                                onclick: move |_| {
                                    home_path_click.set(String::new());
                                    home_first_click.set(0);
                                },
                                "ホーム"
                            }
                            for (crumb_label, crumb_prefix) in breadcrumb_now {
                                {
                                    let target = crumb_prefix.clone();
                                    let mut chip_path_click = segment_path_click;
                                    let mut chip_first_click = segment_first_click;
                                    rsx! {
                                        button {
                                            key: "{crumb_prefix}",
                                            onclick: move |_| {
                                                chip_path_click.set(target.clone());
                                                chip_first_click.set(0);
                                            },
                                            "{crumb_label}"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div { style: "display: flex; gap: 12px; flex: 1; min-height: 0;",
                if show_sidebar {
                    div { class: "sidebar",
                        div { style: "display: flex; align-items: center; justify-content: space-between; margin-bottom: 8px;",
                            span { style: "font-weight: bold;", "人物" }
                            button {
                                onclick: move |_| on_view_persons.call(()),
                                class: "btn btn-ghost",
                                "すべて表示"
                            }
                        }
                        for person in sidebar_persons {
                            {
                                let is_active = person_filter_now == person.person_id;
                                let row_classes = if is_active {
                                    "person-row is-active"
                                } else {
                                    "person-row"
                                };
                                let thumb_url = if person.representative_face_id.is_empty() {
                                    None
                                } else {
                                    Some(face_crop_url(
                                        &person.representative_face_id,
                                        crop_kind_for(&person.representative_face_id, &display_crops),
                                    ))
                                };
                                let row_id = person.person_id.clone();
                                let filter_now = person_filter_now.clone();
                                let row_id_key = row_id.clone();
                                let filter_now_key = filter_now.clone();
                                let row_name_key = person.display_name.clone();
                                rsx! {
                                    div {
                                        key: "{person.person_id}",
                                        title: "この人物が映るビデオだけを表示",
                                        onclick: move |_| {
                                            if filter_now == row_id {
                                                person_filter.set(String::new());
                                            } else {
                                                person_filter.set(row_id.clone());
                                            }
                                        },
                                        // Keyboard path (UI review HIGH, WCAG
                                        // 2.1.1): Enter/Space toggle the same
                                        // filter as the pointer click.
                                        tabindex: "0",
                                        role: "button",
                                        "aria-label": "人物フィルター: {row_name_key}",
                                        onkeydown: move |e: KeyboardEvent| {
                                            let activate = matches!(e.key(), Key::Enter)
                                                || matches!(&e.key(), Key::Character(text) if text == " ");
                                            if activate {
                                                e.prevent_default();
                                                if filter_now_key == row_id_key {
                                                    person_filter.set(String::new());
                                                } else {
                                                    person_filter.set(row_id_key.clone());
                                                }
                                            }
                                        },
                                        class: "{row_classes}",
                                        match thumb_url {
                                            Some(url) => rsx! {
                                                img { src: "{url}", class: "thumb-sm" }
                                            },
                                            None => rsx! {
                                                span { class: "thumb-sm" }
                                            },
                                        }
                                        span { style: "flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;", "{person.display_name}" }
                                        span { "{person.video_hashes.len()}" }
                                    }
                                }
                            }
                        }
                        if !person_filter_now.is_empty() {
                            div {
                                onclick: move |_| person_filter.set(String::new()),
                                // Keyboard path (UI review HIGH, 2.1.1).
                                tabindex: "0",
                                role: "button",
                                onkeydown: move |e: KeyboardEvent| {
                                    let activate = matches!(e.key(), Key::Enter)
                                        || matches!(&e.key(), Key::Character(text) if text == " ");
                                    if activate {
                                        e.prevent_default();
                                        person_filter.set(String::new());
                                    }
                                },
                                class: "btn btn-ghost", style: "margin-top: 8px;",
                                "人物フィルターをクリア"
                            }
                        }
                    }
                }
                div { style: "flex: 1; min-width: 320px;",
                    p { "rendering {start}..{end} of {total} (first row {first})" }
                    div {
                        id: "grid-scroller",
                        onscroll: move |e: ScrollEvent| {
                            if full_mode_scroll {
                                // Full: keep the raw pixel scroll
                                // (the window derives from prefix
                                // sums at render); `first_row` also
                                // tracks the window start item so a
                                // later mode switch keeps an
                                // approximate single-column index.
                                let scroll_top = e.scroll_top();
                                full_scroll_top_scroll.set(scroll_top);
                                let (window_start, _) = full_visible_window(
                                    &full_prefix_scroll,
                                    scroll_top,
                                    FULL_VIEWPORT_H,
                                );
                                first_row.set(window_start);
                            } else {
                                first_row.set((e.scroll_top() / row_h as f64) as usize);
                            }
                        },
                        style: format!(
                            "{scroller_height_style} overflow-y: scroll; overflow-x: {}; border: 1px solid var(--border);",
                            if is_thumb_grid { "auto" } else { "hidden" }
                        ),
                        div {
                            style: if is_full {
                                format!("position:relative; height:{full_total_height}px;")
                            } else {
                                format!("position:relative; height:{}px;", total_rows * row_h)
                            },
                            div {
                                style: match mode {
                                    ViewMode::Thumbnail | ViewMode::Clips => format!(
                                        "position:absolute; top:{}px; left:0; right:0; display:grid; grid-template-columns: repeat({columns}, {tile_w}px); grid-auto-rows: {row_h}px;",
                                        first * row_h
                                    ),
                                    // Details (Slice 11, Task 2): the
                                    // single-column flex stack (row
                                    // wrappers below carry the per-mode
                                    // fixed heights). Details2: the
                                    // same rows in a 2-column grid
                                    // (`grid_geometry` columns=2 —
                                    // the spacer/top math above is
                                    // column-aware already).
                                    ViewMode::Filmstrip | ViewMode::Files | ViewMode::Details => format!(
                                        "position:absolute; top:{}px; left:0; right:0; display:flex; flex-direction:column;",
                                        first * row_h
                                    ),
                                    ViewMode::Details2 => format!(
                                        "position:absolute; top:{}px; left:0; right:0; display:grid; grid-template-columns: repeat(2, minmax(0, 1fr));",
                                        first * row_h
                                    ),
                                    ViewMode::Full => format!(
                                        "position:absolute; top:{full_top_px}px; left:0; right:0; display:flex; flex-direction:column;"
                                    ),
                                },
                                for row in visible {
                                    match row {
                                        GridRow::File(item) => {
                                        let is_hovered = hovered.read().as_deref() == Some(item.hash.as_str());
                                        let is_selected = selected_hash.read().as_deref() == Some(item.hash.as_str());
                                        let thumb_url = media_url("thumbnails", &item.hash, "jpg");
                                        let film_url = media_url("filmstrips", &item.hash, "jpg");
                                        let clip_url = media_url("clips", &item.hash, "mp4");
                                        let item_hash_enter = item.hash.clone();
                                        let item_hash_click = item.hash.clone();
                                        let item_hash_dbl = item.hash.clone();
                                        let item_index = item.index;
                                        let click_batch = batch_on;
                                        let dbl_batch = batch_on;
                                        // Keyboard activation (UI review HIGH,
                                        // WCAG 2.1.1): Enter opens (the
                                        // double-click action, Play-button
                                        // semantics with no thumb), Space
                                        // selects/toggles exactly like the
                                        // pointer click.
                                        let item_hash_key_enter = item.hash.clone();
                                        let item_hash_key_space = item.hash.clone();
                                        let mut key_selection = tag_selection;
                                        let key_batch = batch_on;
                                        let mut click_selection = tag_selection;
                                        let mut click_anchor = selection_anchor;
                                        let click_display = display_indices.clone();
                                        // Context-menu open captures: the
                                        // pointer route (right-click) and the
                                        // keyboard route (Shift+F10 / Menu key
                                        // in the row keydown below) share the
                                        // same target rules.
                                        let menu_open = context_menu;
                                        let menu_selection = tag_selection;
                                        let menu_hash = selected_hash;
                                        let menu_index = item.index;
                                        let menu_hash_value = item.hash.clone();
                                        let key_menu = context_menu;
                                        let mut key_menu_close = context_menu;
                                        let key_hash = selected_hash;
                                        let key_menu_hash = item.hash.clone();
                                        // Hover start (Slice 9, Task 2; Angular
                                        // thumbnail.ts ngOnInit/mouseLeft
                                        // defaultScreenOffset rule): a stored
                                        // defaultScreen starts the hover scrub
                                        // at its fraction instead of 0.
                                        let enter_fraction =
                                            default_screen_fraction(&item).unwrap_or(0.0);
                                        let item_screens = item.screens;
                                        let scrub_click = scrub;
                                        let scrub_dbl = scrub;
                                        // Filmstrip pan wiring (Slice 12):
                                        // the wrapper's mousemove divides
                                        // its element-relative x by the
                                        // measured row width only in
                                        // Filmstrip mode; the gesture +
                                        // dblclick handlers derive their
                                        // thumb index from the click
                                        // event's own coordinates over
                                        // the same measured width.
                                        let row_is_filmstrip = mode == ViewMode::Filmstrip;
                                        let film_w_move = film_row_w;
                                        let film_w_click = film_row_w;
                                        let film_w_dbl = film_row_w;
                                        let mut film_w_resize = film_row_w;
                                        let dbl_screens = item_screens;
                                        let dbl_is_thumbnail = mode == ViewMode::Thumbnail;
                                        let gesture_meta = on_meta_mutate;
                                        let heart_meta = on_meta_mutate;
                                        let files_heart_stars = item.stars;
                                        let is_batch_selected =
                                            selection_indices.contains(&item.index);
                                        let title = if item.clean_name.is_empty() { item.file_name.clone() } else { item.clean_name.clone() };
                                        // `showTags` shortcut: the displayed tag
                                        // names under the tile caption (thumb
                                        // grid only; the fixed row budget above
                                        // reserves the extra line while on).
                                        let tile_tags = if display.show_tags_on && is_thumb_grid {
                                            let chips = display_tags(
                                                &item.tags,
                                                &item.clean_name,
                                                &item.partial_path,
                                                manual_tags_on,
                                                auto_file_on,
                                                auto_folder_on,
                                                &tag_colors,
                                            );
                                            chips
                                                .into_iter()
                                                .map(|chip| chip.name)
                                                .collect::<Vec<_>>()
                                                .join(", ")
                                        } else {
                                            String::new()
                                        };
                                        // Files-row labels (Task 3): mapped
                                        // display strings with derived
                                        // fallbacks; cloned title so the
                                        // tile caption below keeps its own.
                                        let files_title = title.clone();
                                        let files_resolution = file_row_resolution(&item);
                                        let files_size = file_row_size_label(&item);
                                        let files_duration = file_row_duration_label(&item);
                                        let files_favorite = file_row_is_favorite(&item);
                                        // Full-row geometry (Slice 10, Task 2):
                                        // the block height comes ONLY from
                                        // `full_row_height(item.screens)` —
                                        // never `row_h` / `grid_geometry(Full)`
                                        // nominal. Height budget (wrapper is
                                        // border-box, padding 4px/side):
                                        //   full_height = 2*border (chrome)
                                        //     + 2*FULL_WRAPPER_PAD (chrome)
                                        //     + rows*FULL_IMG_H (strips)
                                        //     + full_title_height(border)
                                        // so strips + title fit exactly inside
                                        // full_row_height minus wrapper chrome
                                        // at either border width (1px plain /
                                        // 2px selected-or-batch-selected).
                                        let full_rows = full_strip_rows(item.screens);
                                        let full_height = full_row_height(item.screens);
                                        let full_border_px = if is_batch_selected || is_selected {
                                            2.0
                                        } else {
                                            1.0
                                        };
                                        let full_title_h = full_title_height(full_border_px);
                                        let full_computed_w = full_computed_width();
                                        let full_title = title.clone();
                                        let full_heart_meta = on_meta_mutate;
                                        let full_heart_stars = item.stars;
                                        let full_favorite = files_favorite;
                                        let row_is_full = mode == ViewMode::Full;
                                        // Single-column modes (Filmstrip/
                                        // Files) stack in a flex column, so
                                        // each row wrapper takes the full
                                        // container width and exactly the
                                        // virtualizer row height (the spacer
                                        // height model assumes row_h per
                                        // row). Grid modes keep the stretch
                                        // default at width:100% of the track.
                                        let row_wrapper_style = if matches!(
                                            mode,
                                            ViewMode::Filmstrip | ViewMode::Files
                                        ) {
                                            format!("width:100%; height:{row_h}px;")
                                        } else if matches!(
                                            mode,
                                            ViewMode::Details | ViewMode::Details2
                                        ) {
                                            // Exactly the fixed per-mode
                                            // row slot (row_h)
                                            // (border-box via the
                                            // wrapper style below);
                                            // overflow hidden clips
                                            // any compact-editor
                                            // excess (recorded
                                            // deviation, spec Goal 3).
                                            format!("width:100%; height:{row_h}px; overflow:hidden;")
                                        } else if mode == ViewMode::Full {
                                            // Exactly the prefix-sum block
                                            // height (border-box: border +
                                            // padding included); relative for
                                            // the absolute heart overlay,
                                            // hidden overflow so inner
                                            // rounding can never stretch it.
                                            format!("width:100%; height:{full_height}px; position:relative; overflow:hidden;")
                                        } else {
                                            // Thumbnail/Clips tile: compact
                                            // view drops the 4px tile
                                            // padding so the image fills
                                            // more of the zoomed track.
                                            format!("width:100%;{tile_padding_style}")
                                        };
                                        let tile_class = if is_batch_selected {
                                            "tile is-batch"
                                        } else if is_selected {
                                            "tile is-selected"
                                        } else {
                                            "tile"
                                        };
                                        let scrub_pct = (*scrub.read() * 100.0).clamp(0.0, 100.0);
                                        // Filmstrip pixel pan (fix wave):
                                        // container = strip content width
                                        // (effective measured row width
                                        // minus wrapper chrome: borders
                                        // 2*full_border_px + padding 8).
                                        let film_container_w = effective_film_row_width(
                                            *film_row_w.read(),
                                        ) - (2.0 * full_border_px + 8.0);
                                        let film_pos_px = filmstrip_bg_pos_x_px(
                                            *scrub.read(),
                                            item.screens,
                                            film_container_w,
                                        );
                                        rsx! {
                                            div {
                                                key: "{item.hash}",
                                                onmouseenter: move |_| {
                                                    hovered.set(Some(item_hash_enter.clone()));
                                                    scrub.set(enter_fraction);
                                                },
                                                onmouseleave: move |_| hovered.set(None),
                                                // Filmstrip row-width
                                                // measurement (Slice 12,
                                                // fix wave; Filmstrip
                                                // rows only — no-op in
                                                // every other mode): the
                                                // ResizeObserver push for
                                                // THIS wrapper element
                                                // lands its border-box
                                                // width on activation and
                                                // every resize, keeping
                                                // `film_row_w` fresh for
                                                // the hover/click
                                                // derivations (traced
                                                // under `VHA_FILM_TRACE`).
                                                // The awaited-query
                                                // alternative is
                                                // unreachable here —
                                                // `onmounted` is never
                                                // delivered to these divs
                                                // in this stack, so no
                                                // element handle exists
                                                // to query (see the
                                                // measurement note by
                                                // `trace_film`).
                                                tabindex: "0",
                                                role: "button",
                                                "aria-label": "{title}",
                                                onkeydown: move |e: KeyboardEvent| {
                                                    match e.key() {
                                                        Key::Enter => {
                                                            e.prevent_default();
                                                            selected_hash.set(Some(
                                                                item_hash_key_enter.clone(),
                                                            ));
                                                            if key_batch {
                                                                let mut guard =
                                                                    key_selection.write();
                                                                toggle_index_selection(
                                                                    &mut guard,
                                                                    item_index,
                                                                );
                                                            } else {
                                                                on_open.call((item_index, None));
                                                            }
                                                        }
                                                        Key::Character(text) if text == " " => {
                                                            e.prevent_default();
                                                            selected_hash.set(Some(
                                                                item_hash_key_space.clone(),
                                                            ));
                                                            if key_batch {
                                                                let mut guard =
                                                                    key_selection.write();
                                                                toggle_index_selection(
                                                                    &mut guard,
                                                                    item_index,
                                                                );
                                                            }
                                                        }
                                                        // Keyboard context-menu route
                                                        // (WAI-ARIA): Shift+F10 and the
                                                        // Menu key open the same menu
                                                        // at the focused row.
                                                        Key::F10
                                                            if e.modifiers()
                                                                .contains(Modifiers::SHIFT)
                                                                && matches!(
                                                                    mode,
                                                                    ViewMode::Thumbnail
                                                                        | ViewMode::Clips
                                                                        | ViewMode::Files
                                                                ) =>
                                                        {
                                                            e.prevent_default();
                                                            let hash_for_open = key_menu_hash.clone();
                                                            spawn(async move {
                                                                let (x, y) =
                                                                    clamped_menu_origin(None)
                                                                        .await;
                                                                open_context_target(
                                                                    key_menu,
                                                                    key_selection,
                                                                    key_hash,
                                                                    item_index,
                                                                    hash_for_open,
                                                                    x,
                                                                    y,
                                                                    true,
                                                                );
                                                            });
                                                        }
                                                        Key::ContextMenu
                                                            if matches!(
                                                                mode,
                                                                ViewMode::Thumbnail
                                                                    | ViewMode::Clips
                                                                    | ViewMode::Files
                                                            ) =>
                                                        {
                                                            e.prevent_default();
                                                            let hash_for_open = key_menu_hash.clone();
                                                            spawn(async move {
                                                                let (x, y) =
                                                                    clamped_menu_origin(None)
                                                                        .await;
                                                                open_context_target(
                                                                    key_menu,
                                                                    key_selection,
                                                                    key_hash,
                                                                    item_index,
                                                                    hash_for_open,
                                                                    x,
                                                                    y,
                                                                    true,
                                                                );
                                                            });
                                                        }
                                                        // Esc closes an open menu even
                                                        // when focus stayed on this row
                                                        // (autofocus fallback); with no
                                                        // menu open it falls through to
                                                        // the view's own handling.
                                                        Key::Escape => {
                                                            let menu_open =
                                                                key_menu_close.read().is_some();
                                                            if menu_open {
                                                                e.stop_propagation();
                                                                key_menu_close.set(None);
                                                            }
                                                        }
                                                        _ => {}
                                                    }
                                                },
                                                oncontextmenu: move |e: MouseEvent| {
                                                    // The in-app menu belongs to the
                                                    // grid views only. Full/Filmstrip
                                                    // and the Details views keep the
                                                    // native webview menu (the Details
                                                    // rows embed text inputs whose edit
                                                    // menu must survive).
                                                    if !matches!(
                                                        mode,
                                                        ViewMode::Thumbnail
                                                            | ViewMode::Clips
                                                            | ViewMode::Files
                                                    ) {
                                                        return;
                                                    }
                                                    // In-app menu owns the gesture: no
                                                    // native webview menu. The item joins
                                                    // the selection when it is not already
                                                    // a member, so the menu always acts on
                                                    // a selection containing it.
                                                    e.prevent_default();
                                                    let point =
                                                        (e.client_coordinates().x, e.client_coordinates().y);
                                                    let hash_for_open = menu_hash_value.clone();
                                                    spawn(async move {
                                                        let (x, y) =
                                                            clamped_menu_origin(Some(point)).await;
                                                        open_context_target(
                                                            menu_open,
                                                            menu_selection,
                                                            menu_hash,
                                                            menu_index,
                                                            hash_for_open,
                                                            x,
                                                            y,
                                                            false,
                                                        );
                                                    });
                                                },
                                                onresize: move |e: ResizeEvent| {
                                                    if row_is_filmstrip {
                                                        if let Ok(size) = e.data().get_border_box_size() {
                                                            let width = size.width;
                                                            trace_film(format!(
                                                                "resize-push width={width}"
                                                            ));
                                                            if width.is_finite()
                                                                && width > 0.0
                                                                && (*film_w_resize.read() - width).abs() > 0.5
                                                            {
                                                                film_w_resize.set(width);
                                                            }
                                                        }
                                                    }
                                                },
                                                onmousemove: move |e: MouseEvent| {
                                                    let x = e.element_coordinates().x;
                                                    if row_is_filmstrip {
                                                        scrub.set(pan_fraction_from_x(
                                                            x,
                                                            *film_w_move.read(),
                                                        ));
                                                    } else {
                                                        scrub.set((x / tile_w).clamp(0.0, 1.0));
                                                    }
                                                },
                                                onclick: move |e: MouseEvent| {
                                                    let modifiers = e.modifiers();
                                                    if click_batch {
                                                        // Batch mode ignores the
                                                        // Ctrl+Shift gesture below:
                                                        // plain batch toggle, exactly
                                                        // as before (Slice 9 carry).
                                                        selected_hash.set(Some(item_hash_click.clone()));
                                                        let mut guard = click_selection.write();
                                                        toggle_index_selection(&mut guard, item_index);
                                                    } else if row_is_full
                                                        && modifiers.contains(Modifiers::CONTROL)
                                                        && modifiers.contains(Modifiers::SHIFT)
                                                    {
                                                        // Full Ctrl+Shift+click is
                                                        // owned by the per-strip
                                                        // handlers below (they
                                                        // stop propagation with
                                                        // the strip-row thumb and
                                                        // never reach here). A
                                                        // Ctrl+Shift+click landing
                                                        // on the title area is
                                                        // inert — Angular emits
                                                        // its click only from
                                                        // strip divs — rather than
                                                        // falling through to the
                                                        // scrub-fraction math,
                                                        // which is Thumbnail-only.
                                                        e.stop_propagation();
                                                    } else if modifiers.contains(Modifiers::CONTROL)
                                                        && modifiers.contains(Modifiers::SHIFT)
                                                    {
                                                        // Ctrl+Shift+click gesture
                                                        // (Slice 9, Task 2): pin the
                                                        // current hover scrub thumb
                                                        // as defaultScreen (toggle
                                                        // semantics live in the App
                                                        // helper). The gesture
                                                        // consumes the click — no
                                                        // select/open side effects.
                                                        // Filmstrip rows (Slice 12)
                                                        // derive the fraction from
                                                        // THIS click's own
                                                        // element-relative x over
                                                        // the measured row width —
                                                        // the same fraction the
                                                        // strip pans by — rather
                                                        // than the hover Signal.
                                                        e.stop_propagation();
                                                        let fraction = if row_is_filmstrip {
                                                            // Width from the
                                                            // wrapper's own
                                                            // ResizeObserver
                                                            // pushes (fix
                                                            // wave; refreshed
                                                            // on activation
                                                            // and resize).
                                                            let click_x = e.element_coordinates().x;
                                                            let stored_w = *film_w_click.read();
                                                            let frac = pan_fraction_from_x(
                                                                click_x, stored_w,
                                                            );
                                                            trace_film(format!(
                                                                "derive gesture index={item_index} x={click_x} widthStored={stored_w} widthUsed={} frac={frac} screens={item_screens}",
                                                                effective_film_row_width(stored_w)
                                                            ));
                                                            frac
                                                        } else {
                                                            *scrub_click.read()
                                                        };
                                                        let thumb_index =
                                                            thumb_index_from_frac(fraction, item_screens);
                                                        if row_is_filmstrip {
                                                            trace_film(format!(
                                                                "derive gesture-result index={item_index} thumb={thumb_index}"
                                                            ));
                                                        }
                                                        gesture_meta.call(MetaMutation::SetDefaultScreen {
                                                            index: item_index,
                                                            thumb_index,
                                                        });
                                                    } else if modifiers.contains(Modifiers::CONTROL)
                                                        || modifiers.contains(Modifiers::META)
                                                    {
                                                        // Ctrl/meta+click toggles this
                                                        // item in the shared selection
                                                        // set (the ring shows outside
                                                        // batch mode too) and moves the
                                                        // Shift-range anchor here.
                                                        click_anchor.set(Some(item_index));
                                                        let mut guard = click_selection.write();
                                                        toggle_index_selection(&mut guard, item_index);
                                                    } else if modifiers.contains(Modifiers::SHIFT) {
                                                        // Shift+click extends the
                                                        // selection over the
                                                        // display-ordered range from
                                                        // the anchor (the last plain/
                                                        // Ctrl click) through this
                                                        // item; with no anchor yet
                                                        // there is no range.
                                                        if let Some(anchor_hub) = *click_anchor.read() {
                                                            let anchor_pos = click_display
                                                                .iter()
                                                                .position(|&index| index == anchor_hub);
                                                            let target_pos = click_display
                                                                .iter()
                                                                .position(|&index| index == item_index);
                                                            if let (Some(anchor_pos), Some(target_pos)) =
                                                                (anchor_pos, target_pos)
                                                            {
                                                                let range = range_indices(
                                                                    anchor_pos,
                                                                    target_pos,
                                                                    &click_display,
                                                                );
                                                                click_selection.write().extend(range);
                                                            }
                                                        }
                                                    } else {
                                                        selected_hash.set(Some(item_hash_click.clone()));
                                                        // Plain click keeps today's
                                                        // single-select behavior and
                                                        // drops any Ctrl/Shift set.
                                                        click_selection.write().clear();
                                                        click_anchor.set(Some(item_index));
                                                    }
                                                },
                                                ondoubleclick: move |e: MouseEvent| {
                                                    // A second Ctrl+Shift+click must
                                                    // not open the item either: the
                                                    // gesture owns both clicks.
                                                    let modifiers = e.modifiers();
                                                    if modifiers.contains(Modifiers::CONTROL)
                                                        && modifiers.contains(Modifiers::SHIFT)
                                                    {
                                                        return;
                                                    }
                                                    if !dbl_batch {
                                                        selected_hash.set(Some(item_hash_dbl.clone()));
                                                        // Thumbnail dblclick carries the
                                                        // current scrub-derived thumb
                                                        // index; Filmstrip dblclick
                                                        // (Slice 12) carries the
                                                        // pan-derived index from
                                                        // THIS event's own x over
                                                        // the measured row width;
                                                        // every other open path
                                                        // (other modes here, Play
                                                        // button above) passes None.
                                                        let thumb = if dbl_is_thumbnail {
                                                            Some(thumb_index_from_frac(
                                                                *scrub_dbl.read(),
                                                                dbl_screens,
                                                            ))
                                                        } else if row_is_filmstrip {
                                                            // Width from the
                                                            // wrapper's
                                                            // ResizeObserver
                                                            // pushes (fix
                                                            // wave; see the
                                                            // gesture branch
                                                            // above).
                                                            let click_x = e.element_coordinates().x;
                                                            let stored_w = *film_w_dbl.read();
                                                            let derived = filmstrip_thumb_index_from_x(
                                                                click_x,
                                                                stored_w,
                                                                dbl_screens,
                                                            );
                                                            trace_film(format!(
                                                                "derive dblclick index={item_index} x={click_x} widthStored={stored_w} widthUsed={} thumb={derived} screens={dbl_screens}",
                                                                effective_film_row_width(stored_w)
                                                            ));
                                                            Some(derived)
                                                        } else {
                                                            None
                                                        };
                                                        on_open.call((item_index, thumb));
                                                    }
                                                },
                                                class: "{tile_class}",
                                                style: "{row_wrapper_style}",
                                                match mode {
                                                    ViewMode::Thumbnail => {
                                                        if is_hovered {
                                                            rsx! {
                                                                div {
                                                                    style: format!(
                                                                        "width:{thumb_img_w}px; height:135px; background-image:url('{film_url}'); background-repeat:no-repeat; background-size:{}% 100%; background-position-x:{scrub_pct}%; background-color:var(--media-bg);",
                                                                        (item.screens + 1) * 100
                                                                    ),
                                                                }
                                                            }
                                                        } else {
                                                            rsx! {
                                                                img { key: "thumb-{media_epoch}-{item.hash}", src: thumb_url.clone(), style: "width:{thumb_img_w}px; height:135px; object-fit:cover; display:block;" }
                                                            }
                                                        }
                                                    }
                                                    ViewMode::Clips => {
                                                        // Photos have no clips/<hash>.mp4:
                                                        // hover keeps the poster image only
                                                        // (no <video> element, no 404 clip
                                                        // request) — see photo_indices.
                                                        // Reduced motion (UI review HIGH,
                                                        // 2.2.2): the poster stands in for
                                                        // the autoplaying hover clip.
                                                        if is_hovered && !item.is_photo && !display.reduced_motion_on {
                                                            rsx! {
                                                                video {
                                                                    key: "clip-{media_epoch}-{item.hash}",
                                                                    src: clip_url.clone(),
                                                                    poster: thumb_url.clone(),
                                                                    autoplay: true,
                                                                    muted: true,
                                                                    loop: true,
                                                                    playsinline: true,
                                                                    style: "width:{thumb_img_w}px; height:135px; object-fit:cover; display:block;",
                                                                }
                                                            }
                                                        } else {
                                                            rsx! {
                                                                img { key: "thumb-{media_epoch}-{item.hash}", src: thumb_url.clone(), style: "width:{thumb_img_w}px; height:135px; object-fit:cover; display:block;" }
                                                            }
                                                        }
                                                    }
                                                    // Filmstrip row (Slice 12;
                                                    // Angular `filmstrip.component`;
                                                    // aspect/pixel-pan reworked in
                                                    // the fix wave): with
                                                    // `hoverScrub` on, the row
                                                    // image is a background div
                                                    // over the same
                                                    // `filmstrips/<hash>.jpg`,
                                                    // sized `auto {FILM_IMG_H}px`
                                                    // so the composite keeps its
                                                    // aspect (each 16:9 frame
                                                    // renders ~249px wide) and
                                                    // panned by PIXEL
                                                    // `background-position-x`
                                                    // (`film_pos_px`, clamped so
                                                    // frac=1 puts the last
                                                    // frame's right edge at the
                                                    // container right — no blank
                                                    // overscroll). The box is
                                                    // exactly the old `<img>`
                                                    // box (100% x 140px), so the
                                                    // fixed row budget is
                                                    // unchanged; like Angular, the
                                                    // offset persists after the
                                                    // cursor leaves (mousemove
                                                    // is the only writer, plus
                                                    // the enter reset above).
                                                    // Photo rows (screens=1)
                                                    // pan no-op naturally (the
                                                    // single frame is narrower
                                                    // than a wide container, so
                                                    // travel clamps to 0).
                                                    // `hoverScrub` off keeps the
                                                    // static first-frame `<img>`
                                                    // verbatim. The epoch key
                                                    // mirrors the `<img>`'s so a
                                                    // media-epoch bump remounts
                                                    // and re-requests the strip.
                                                    ViewMode::Filmstrip => {
                                                        if display.hover_scrub_on {
                                                            rsx! {
                                                                div {
                                                                    key: "film-{media_epoch}-{item.hash}",
                                                                    style: format!(
                                                                        "width:100%; height:{FILM_IMG_H}px; background-image:url('{film_url}'); background-repeat:no-repeat; background-size:auto {FILM_IMG_H}px; background-position-x:{film_pos_px:.2}px; background-color:var(--media-bg);",
                                                                    ),
                                                                }
                                                            }
                                                        } else {
                                                            rsx! {
                                                                img { key: "film-{media_epoch}-{item.hash}", src: film_url.clone(), class: "thumb-lg" }
                                                            }
                                                        }
                                                    }
                                                    ViewMode::Files => rsx! {
                                                        div { style: "display: flex; align-items: baseline; gap: 8px; overflow: hidden; white-space: nowrap; font-size: var(--fs-sm);",
                                                            span { class: "meta-mono", style: "flex: none;", "{files_resolution}" }
                                                            button {
                                                                title: if files_favorite { "お気に入りを取り消す" } else { "お気に入りに追加" },
                                                                "aria-label": if files_favorite { "お気に入りを取り消す" } else { "お気に入りに追加" },
                                                                class: if files_favorite { "icon-btn heart is-on" } else { "icon-btn heart" },
                                                                style: "flex: none;",
                                                                onclick: move |e: MouseEvent| {
                                                                    e.stop_propagation();
                                                                    heart_meta.call(MetaMutation::SetStars {
                                                                        index: item_index,
                                                                        stars: heart_toggle_stars(files_heart_stars),
                                                                    });
                                                                },
                                                                if files_favorite { "♥" } else { "♡" }
                                                            }
                                                            span { class: "tile-caption", style: "flex: 1; min-width: 0;", "{files_title}" }
                                                            span { class: "meta-mono", style: "flex: none;", "{files_size}" }
                                                            span { class: "meta-mono", style: "flex: none;", "{files_duration}" }
                                                        }
                                                    },
                                                    // Full view (Slice 10, Task 2; Angular
                                                    // `full.component`): `full_rows`
                                                    // strip divs over the ONE
                                                    // filmstrip image (`filmstrips/
                                                    // <hash>.jpg`, also for photos —
                                                    // core copies the photo
                                                    // thumbnail there, and
                                                    // screens=1 takes one row),
                                                    // each shifted by a whole
                                                    // strip stride, plus the heart
                                                    // and the title. Heights are
                                                    // budgeted in the preamble:
                                                    // strips are exactly
                                                    // FULL_IMG_H and the title area
                                                    // is `full_title_h`, so the
                                                    // block fills its wrapper —
                                                    // and its `full_row_height`
                                                    // prefix-sum slot — exactly.
                                                    ViewMode::Full => rsx! {
                                                        // Heart overlay (Angular
                                                        // `.heart`: absolute,
                                                        // top-left; the shell has
                                                        // no icon font, so the
                                                        // Files-row ♥/♡ glyph +
                                                        // slice-9 toggle reused
                                                        // verbatim, incl.
                                                        // stop_propagation so the
                                                        // wrapper click never
                                                        // selects. Unconditional
                                                        // like the Files heart —
                                                        // Angular's `favorites`
                                                        // gate is not threaded in
                                                        // the shell, same deviation
                                                        // as Files).
                                                        button {
                                                            title: if full_favorite { "お気に入りを取り消す" } else { "お気に入りに追加" },
                                                            "aria-label": if full_favorite { "お気に入りを取り消す" } else { "お気に入りに追加" },
                                                            class: if full_favorite { "icon-btn heart is-on" } else { "icon-btn heart" },
                                                            style: "position: absolute; top: 4px; left: 4px; z-index: 1;",
                                                            onclick: move |e: MouseEvent| {
                                                                e.stop_propagation();
                                                                full_heart_meta.call(MetaMutation::SetStars {
                                                                    index: item_index,
                                                                    stars: heart_toggle_stars(full_heart_stars),
                                                                });
                                                            },
                                                            if full_favorite { "♥" } else { "♡" }
                                                        }
                                                        for strip_row in 0..full_rows {
                                                            {
                                                                // Per-strip handler (NOT an offsetY
                                                                // computation on the wrapper):
                                                                // the strip divs are leaf elements
                                                                // of a known fixed width
                                                                // (`full_computed_w`), so the
                                                                // handler's element-relative x
                                                                // over that width is a reliable
                                                                // fraction and the handler's own
                                                                // strip_row is exact — no
                                                                // dependence on wrapper padding /
                                                                // (selection-dependent) border /
                                                                // title offsets the way an
                                                                // offsetY-in-block derivation
                                                                // would be. Handler attached
                                                                // per strip ORDER; only the
                                                                // Ctrl+Shift gesture is consumed
                                                                // here (stop_propagation +
                                                                // SetDefaultScreen, batch mode
                                                                // excluded like the other
                                                                // gestures); plain clicks bubble
                                                                // to the wrapper (select / batch
                                                                // toggle) and dblclicks bubble to
                                                                // the wrapper's open handler,
                                                                // exactly as Filmstrip's <img>
                                                                // child behaves today.
                                                                let strip_row_val = strip_row;
                                                                let strip_meta = gesture_meta;
                                                                let strip_batch = click_batch;
                                                                let strip_screens = item_screens;
                                                                let strip_offset = strip_row_val as f64 * full_computed_w;
                                                                let strip_offset_css = if strip_offset == 0.0 {
                                                                    "0px".to_string()
                                                                } else {
                                                                    format!("-{strip_offset:.2}px")
                                                                };
                                                                let strip_style = format!("width:{full_computed_w:.2}px; height:{FULL_IMG_H}px; background-image:url('{film_url}'); background-size:auto {FULL_IMG_H}px; background-position-x:{strip_offset_css};");
                                                                rsx! {
                                                                    div {
                                                                        key: "{strip_row_val}",
                                                                        class: "full-strip",
                                                                        style: "{strip_style}",
                                                                        onclick: move |e: MouseEvent| {
                                                                            let modifiers = e.modifiers();
                                                                            if !strip_batch
                                                                                && modifiers.contains(Modifiers::CONTROL)
                                                                                && modifiers.contains(Modifiers::SHIFT)
                                                                            {
                                                                                e.stop_propagation();
                                                                                let frac_x = (e.element_coordinates().x / full_computed_w).clamp(0.0, 1.0);
                                                                                let thumb_index = full_thumb_index_at(strip_screens, strip_row_val, frac_x);
                                                                                strip_meta.call(MetaMutation::SetDefaultScreen {
                                                                                    index: item_index,
                                                                                    thumb_index,
                                                                                });
                                                                            }
                                                                        },
                                                                    }
                                                                }
                                                            }
                                                        }
                                                        // Title area (`showMeta` in
                                                        // Angular = `showMoreInfo`):
                                                        // fixed height whether or not
                                                        // the text renders (see the
                                                        // `full_title_h` budget), so
                                                        // the toggle never reflows
                                                        // the prefix-sum layout.
                                                        div {
                                                            class: "full-view",
                                                            style: format!("height:{full_title_h}px; line-height:{full_title_h}px;"),
                                                            if display.show_more_info_on {
                                                                "{full_title}"
                                                            }
                                                        }
                                                    },
                                                    // Details/Details2 row
                                                    // (Slice 11, Task 2; Angular
                                                    // details row): left thumbnail
                                                    // block reusing the Thumbnail
                                                    // tile rendering verbatim
                                                    // (hover filmstrip scrub;
                                                    // photos take the same film
                                                    // URL — core copies the photo
                                                    // thumbnail into
                                                    // filmstrips/), right compact
                                                    // `MetaEditor` for this item.
                                                    // FACE STRIP DEVIATION
                                                    // (recorded omission): no
                                                    // per-item face strip is
                                                    // rendered in rows (or the
                                                    // pane) this slice — see the
                                                    // `MetaEditor` doc. The
                                                    // tag-color picker popover
                                                    // stays the single global
                                                    // HomeView instance (fixed
                                                    // position; row chip clicks
                                                    // set the shared picker
                                                    // Signals through MetaEditor
                                                    // — never duplicated per row).
                                                    // Folder stage is inactive
                                                    // here (`folder_stage_active`
                                                    // excludes Details/Details2),
                                                    // so rows are File rows only.
                                                    ViewMode::Details | ViewMode::Details2 => {
                                                        let row_path_text = full_path_for(&hub_object, &item)
                                                            .map(|path| path.display().to_string())
                                                            .unwrap_or_else(|| "(inputDirs にソースが見つかりません)".to_string());
                                                        let row_chips = display_tags(
                                                            &item.tags,
                                                            &item.clean_name,
                                                            &item.partial_path,
                                                            manual_tags_on,
                                                            auto_file_on,
                                                            auto_folder_on,
                                                            &tag_colors,
                                                        );
                                                        let row_tag_suggestion = manual_tag_suggestion(
                                                            &all_manual_tags,
                                                            editor_display(&tag_input.read(), item.index, "").trim(),
                                                        );
                                                        rsx! {
                                                            div { style: "display: flex; gap: 8px; height: 100%; min-height: 0;",
                                                                div { style: "flex: none;",
                                                                    if is_hovered {
                                                                        div {
                                                                            style: format!(
                                                                                "width:{thumb_img_w}px; height:135px; background-image:url('{film_url}'); background-repeat:no-repeat; background-size:{}% 100%; background-position-x:{scrub_pct}%; background-color:var(--media-bg);",
                                                                                (item.screens + 1) * 100
                                                                            ),
                                                                        }
                                                                    } else {
                                                                        img { key: "thumb-{media_epoch}-{item.hash}", src: thumb_url.clone(), style: "width:{thumb_img_w}px; height:135px; object-fit:cover; display:block;" }
                                                                    }
                                                                }
                                                                div { style: "flex: 1; min-width: 0; overflow: hidden;",
                                                                    MetaEditor {
                                                                        item: item.clone(),
                                                                        path_text: row_path_text,
                                                                        chips: row_chips,
                                                                        tag_suggestion: row_tag_suggestion,
                                                                        batch_on,
                                                                        selection_indices: selection_indices.clone(),
                                                                        tag_input,
                                                                        tag_note,
                                                                        picker_tag,
                                                                        picker_pos,
                                                                        tag_intersection: filters.tag_intersection,
                                                                        tag_exclusion: filters.tag_exclusion,
                                                                        year_wip,
                                                                        notes_wip,
                                                                        rename_wip,
                                                                        rename_note_cleared,
                                                                        rename_attempts,
                                                                        rename_attempt,
                                                                        status_note,
                                                                        on_meta_mutate,
                                                                        on_tag_mutate,
                                                                        on_tag_filter_autoset,
                                                                        on_open,
                                                                        compact: true,
                                                                        manual_tags_on,
                                                                        show_video_notes_on: display.show_video_notes_on,
                                                                        meta_show_duration_on: display.meta_show_duration_on,
                                                                        meta_show_size_on: display.meta_show_size_on,
                                                                        meta_show_resolution_on: display.meta_show_resolution_on,
                                                                        meta_show_bitrate_on: display.meta_show_bitrate_on,
                                                                        meta_show_fps_on: display.meta_show_fps_on,
                                                                        meta_show_times_played_on: display.meta_show_times_played_on,
                                                                        meta_show_year_on: display.meta_show_year_on,
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                                if mode != ViewMode::Files
                                                    && mode != ViewMode::Full
                                                    && mode != ViewMode::Details
                                                    && mode != ViewMode::Details2
                                                {
                                                    p { class: "tile-caption", style: "{caption_margin_style}", "{title}" }
                                                    if display.show_tags_on && is_thumb_grid {
                                                        p {
                                                            class: "meta",
                                                            style: "margin:0; font-size: var(--fs-xs); overflow:hidden; text-overflow:ellipsis; white-space:nowrap; color: var(--text-muted);",
                                                            "{tile_tags}"
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        }
                                        GridRow::Folder(folder) => {
                                            let folder_key = folder.partial_path.clone();
                                            if mode == ViewMode::Files {
                                                rsx! {
                                                    FolderFilesRow {
                                                        key: "{folder_key}",
                                                        folder,
                                                        folder_path,
                                                        first_row,
                                                    }
                                                }
                                            } else {
                                                rsx! {
                                                    FolderTile {
                                                        key: "{folder_key}",
                                                        folder,
                                                        mode,
                                                        media_epoch,
                                                        folder_path,
                                                        first_row,
                                                        reduced_motion_on: display.reduced_motion_on,
                                                        tile_w,
                                                    }
                                                }
                                            }
                                        }
                                        GridRow::Up { parent_path } => {
                                            let up_key = format!("up-{parent_path}");
                                            if mode == ViewMode::Files {
                                                rsx! {
                                                    UpFilesRow {
                                                        key: "{up_key}",
                                                        parent_path,
                                                        folder_path,
                                                        first_row,
                                                    }
                                                }
                                            } else {
                                                rsx! {
                                                    UpTile {
                                                        key: "{up_key}",
                                                        parent_path,
                                                        folder_path,
                                                        first_row,
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                div {
                    class: "details-pane",
                    h3 { style: "margin-top: 0;", "詳細" }
                    match selected.as_ref() {
                        Some(item) => rsx! {
                            MetaEditor {
                                item: item.clone(),
                                path_text: selected_path_text.clone(),
                                chips: selected_chips.clone(),
                                tag_suggestion: tag_suggestion.clone(),
                                batch_on,
                                selection_indices: selection_indices.clone(),
                                tag_input,
                                tag_note,
                                picker_tag,
                                picker_pos,
                                tag_intersection: filters.tag_intersection,
                                tag_exclusion: filters.tag_exclusion,
                                year_wip,
                                notes_wip,
                                rename_wip,
                                rename_note_cleared,
                                rename_attempts,
                                rename_attempt,
                                status_note,
                                on_meta_mutate,
                                on_tag_mutate,
                                on_tag_filter_autoset,
                                on_open,
                                compact: false,
                                manual_tags_on,
                                show_video_notes_on: display.show_video_notes_on,
                                meta_show_duration_on: display.meta_show_duration_on,
                                meta_show_size_on: display.meta_show_size_on,
                                meta_show_resolution_on: display.meta_show_resolution_on,
                                meta_show_bitrate_on: display.meta_show_bitrate_on,
                                meta_show_fps_on: display.meta_show_fps_on,
                                meta_show_times_played_on: display.meta_show_times_played_on,
                                meta_show_year_on: display.meta_show_year_on,
                            }
                            if let Some(result) = selected_transcript.clone() {
                                div { class: "section",
                                    h3 { style: "margin-top: 0;", "文字起こし" }
                                    match result {
                                        Ok(Some(transcript)) if transcript.segments.is_empty() => rsx! {
                                            p { class: "meta", "文字起こしは空です。" }
                                        },
                                        Ok(Some(transcript)) => rsx! {
                                            p { class: "meta", "言語: {transcript.language} · モデル: {transcript.model}" }
                                            div { style: "display: flex; flex-direction: column; gap: 4px;",
                                                for (segment_index, segment) in transcript.segments.iter().enumerate() {
                                                    {
                                                        let item_index = item.index;
                                                        let start = segment.start;
                                                        rsx! {
                                                            div {
                                                                key: "transcript-segment-{segment_index}",
                                                                style: "display: flex; gap: 8px; align-items: baseline;",
                                                                button {
                                                                    class: "btn",
                                                                    style: "flex: none;",
                                                                    title: "この位置から再生",
                                                                    onclick: move |_| on_open_at.call((item_index, start)),
                                                                    "{format_duration(segment.start)}"
                                                                }
                                                                span { style: "flex: 1;", "{segment.text}" }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        },
                                        Ok(None) => rsx! {
                                            p { class: "meta", "文字起こしはまだありません。ツールバーの「文字起こし」から作成できます。" }
                                        },
                                        Err(error) => rsx! {
                                            p { class: "text-danger", "文字起こしを読み込めません: {error}" }
                                        },
                                    }
                                }
                            }
                        },
                        None => rsx! {
                            p { class: "meta", "アイテムをクリックすると詳細がここに表示されます" }
                        },
                    }
                    if picker_now.is_some() {
                        {
                            let open_tag = picker_now.clone().unwrap_or_default();
                            let mut overlay_close = picker_tag;
                            let popover_close = picker_tag;
                            let mut popover_close_esc = picker_tag;
                            let reset_tag = open_tag.clone();
                            let reset_mutate = on_tag_mutate;
                            let mut reset_close = picker_tag;
                            rsx! {
                                div {
                                    style: "position: fixed; inset: 0; z-index: 40;",
                                    onclick: move |_| overlay_close.set(None),
                                    div {
                                        class: "popover",
                                        style: format!("position: fixed; left: min({}px, calc(100vw - 180px)); top: {}px; z-index: 50;", picker_pos_now.0, picker_pos_now.1 + 6.0),
                                        tabindex: "0",
                                        autofocus: true,
                                        onclick: move |e: MouseEvent| e.stop_propagation(),
                                        onkeydown: move |e: KeyboardEvent| {
                                            if e.key() == Key::Escape {
                                                popover_close_esc.set(None);
                                            }
                                        },
                                        div {
                                            style: "display: grid; grid-template-columns: repeat(3, 24px); gap: var(--sp-2);",
                                            for hex in TAG_PALETTE {
                                                {
                                                    let pick_tag = open_tag.clone();
                                                    let pick_mutate = on_tag_mutate;
                                                    let mut pick_close = popover_close;
                                                    rsx! {
                                                        button {
                                                            key: "{hex}",
                                                            title: "{hex}",
                                                            class: "swatch",
                                                            style: format!("background: {hex};"),
                                                            onclick: move |e: MouseEvent| {
                                                                e.stop_propagation();
                                                                pick_mutate.call(TagMutation::SetColor {
                                                                    tag: pick_tag.clone(),
                                                                    color: Some(hex.to_string()),
                                                                });
                                                                pick_close.set(None);
                                                            },
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        button {
                                            class: "btn",
                                            style: "margin-top: var(--sp-3); width: 100%;",
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                reset_mutate.call(TagMutation::SetColor {
                                                    tag: reset_tag.clone(),
                                                    color: None,
                                                });
                                                reset_close.set(None);
                                            },
                                            "色をリセット"
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if let Some(target) = context_now {
                        {
                            let mut backdrop_close = context_menu;
                            let mut menu_close_esc = context_menu;
                            rsx! {
                                div {
                                    style: "position: fixed; inset: 0; z-index: 59;",
                                    onclick: move |_| backdrop_close.set(None),
                                    oncontextmenu: move |e: MouseEvent| {
                                        // The backdrop owns the secondary button
                                        // too: a second right-click closes the menu
                                        // (no native webview menu, no retarget).
                                        e.prevent_default();
                                        backdrop_close.set(None);
                                    },
                                }
                                div {
                                    class: "context-menu",
                                    style: format!(
                                        "left: {}px; top: {}px;",
                                        target.x, target.y
                                    ),
                                    role: "menu",
                                    tabindex: "0",
                                    autofocus: true,
                                    onkeydown: move |e: KeyboardEvent| {
                                        // Esc closes only the menu and never leaks
                                        // to the view behind it (full view, details,
                                        // dialogs keep their own handlers).
                                        if e.key() == Key::Escape {
                                            e.stop_propagation();
                                            menu_close_esc.set(None);
                                        }
                                    },
                                    div {
                                        class: "context-menu-header",
                                        "{context_count}件を対象"
                                    }
                                    if let Some(item) = context_item {
                                        {
                                            let menu_index = item.index;
                                            let menu_hash = item.hash.clone();
                                            let menu_stars = item.stars;
                                            // Bulk (Task 5): one target list for
                                            // every group action; rename stays
                                            // per-item and is disabled for a group.
                                            let favorite_targets = context_targets.clone();
                                            let rename_disabled = context_targets.len() > 1;
                                            // The rename editor works on clean names
                                            // (the extension is preserved by the
                                            // submit path), so seed it exactly like
                                            // the pane does - never the full file
                                            // name, which would double the extension
                                            // on an unedited Enter.
                                            let menu_rename_seed = item.clean_name.clone();
                                            let menu_path = full_path_for(&hub_object, &item);
                                            // One close handle per action: every
                                            // item closes the menu except the star
                                            // row, which stays open for repeated
                                            // edits (the tag section does too).
                                            let mut close_play = context_menu;
                                            let mut close_full = context_menu;
                                            let mut close_details = context_menu;
                                            let mut close_favorite = context_menu;
                                            let mut close_rename = context_menu;
                                            let mut close_reveal = context_menu;
                                            let mut close_delete = context_menu;
                                            let mut open_delete = delete_confirm;
                                            let delete_targets = context_targets.clone();
                                            let play_open = on_open;
                                            let favorite_meta = on_meta_mutate;
                                            // Navigation entries switch the global
                                            // view mode and select the clicked item;
                                            // the multi-selection stays intact
                                            // (spec decision 6).
                                            let mut full_mode = view_mode;
                                            let mut full_hash = selected_hash;
                                            let mut details_mode = view_mode;
                                            let mut details_hash = selected_hash;
                                            let full_hash_value = menu_hash.clone();
                                            let details_hash_value = menu_hash.clone();
                                            let rename_hash_value = menu_hash.clone();
                                            let mut rename_action_hash = selected_hash;
                                            let mut rename_action_wip = rename_wip;
                                            let rename_seed = menu_rename_seed.clone();
                                            let reveal_disabled = menu_path.is_none();
                                            let reveal_path = menu_path.clone();
                                            rsx! {
                                                button {
                                                    class: "context-menu-item",
                                                    onclick: move |_| {
                                                        close_play.set(None);
                                                        // Same call as the tile
                                                        // double-click: photos
                                                        // route to the photo
                                                        // viewer inside the App.
                                                        play_open.call((menu_index, None));
                                                    },
                                                    "再生"
                                                }
                                                button {
                                                    class: "context-menu-item",
                                                    onclick: move |_| {
                                                        close_full.set(None);
                                                        full_hash.set(Some(full_hash_value.clone()));
                                                        full_mode.set(ViewMode::Full);
                                                    },
                                                    "フルビューで開く"
                                                }
                                                button {
                                                    class: "context-menu-item",
                                                    onclick: move |_| {
                                                        close_details.set(None);
                                                        details_hash.set(Some(details_hash_value.clone()));
                                                        details_mode.set(ViewMode::Details);
                                                    },
                                                    "詳細を開く"
                                                }
                                                div { class: "context-menu-sep" }
                                                button {
                                                    class: "context-menu-item",
                                                    onclick: move |_| {
                                                        close_favorite.set(None);
                                                        // All favorite ⇒ clear the
                                                        // group; otherwise favorite
                                                        // every target.
                                                        let next = favorite_next(menu_all_favorite);
                                                        for index in favorite_targets.iter().copied() {
                                                            favorite_meta.call(MetaMutation::SetStars {
                                                                index,
                                                                stars: next,
                                                            });
                                                        }
                                                    },
                                                    if menu_all_favorite {
                                                        span { "✓" }
                                                    }
                                                    "お気に入り切替"
                                                }
                                                div { class: "context-menu-stars",
                                                    for (button_value, threshold) in [(1.5, 1.0), (2.5, 2.0), (3.5, 3.0), (4.5, 4.0), (5.5, 5.0)] {
                                                        {
                                                            let lit = star_button_lit(menu_stars, threshold);
                                                            let glyph = if lit { "★" } else { "☆" };
                                                            let star_class = if lit { "is-lit" } else { "" };
                                                            let click_value = button_value;
                                                            let click_current = menu_stars;
                                                            let star_meta = on_meta_mutate;
                                                            let star_targets = context_targets.clone();
                                                            rsx! {
                                                                button {
                                                                    key: "menu-star-{click_value}",
                                                                    title: "{click_value}",
                                                                    "aria-label": "スター {click_value}",
                                                                    class: "{star_class}",
                                                                    // Same click rule as the details
                                                                    // pane's stars for a single item
                                                                    // (clicking the current rating
                                                                    // resets to 0.5); a group click
                                                                    // sets every target to the chosen
                                                                    // star.
                                                                    onclick: move |_| {
                                                                        let next = if star_targets.len() == 1 {
                                                                            star_rating_for_click(click_current, click_value)
                                                                        } else {
                                                                            click_value
                                                                        };
                                                                        for index in star_targets.iter().copied() {
                                                                            star_meta.call(MetaMutation::SetStars {
                                                                                index,
                                                                                stars: next,
                                                                            });
                                                                        }
                                                                    },
                                                                    "{glyph}"
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                                // Tag section (Task 4): tri-state chips for
                                                // the selection's manual-tag union plus an
                                                // add-tag field. Unlike the other entries it
                                                // never closes the menu (controller ruling),
                                                // so repeated edits stay in place.
                                                div { class: "context-menu-tags",
                                                    for tag in menu_tags {
                                                        {
                                                            let tag_name = tag.clone();
                                                            let state = tag_state(&selection_tags, &tag);
                                                            let mark = match state {
                                                                TagState::Checked => "✓ ",
                                                                TagState::Mixed => "− ",
                                                                TagState::Unchecked => "",
                                                            };
                                                            let chip_class = match state {
                                                                TagState::Checked => "chip-tag is-checked",
                                                                TagState::Mixed => "chip-tag is-mixed",
                                                                TagState::Unchecked => "chip-tag",
                                                            };
                                                            let chip_title = match state {
                                                                TagState::Checked => "クリック: 選択中から削除",
                                                                TagState::Mixed => "クリック: 選択中すべてに追加",
                                                                TagState::Unchecked => "クリック: 選択中すべてに追加",
                                                            };
                                                            let chip_all_indices = selection_indices.clone();
                                                            let chip_tag_indices = selection_tag_indices.clone();
                                                            let chip_item_tags = selection_tags.clone();
                                                            let chip_tag = tag.clone();
                                                            let chip_mutate = on_tag_mutate;
                                                            rsx! {
                                                                button {
                                                                    key: "menu-tag-{tag_name}",
                                                                    class: "{chip_class}",
                                                                    title: "{chip_title}",
                                                                    onclick: move |_| {
                                                                        // Checked removes from the items that have
                                                                        // it; Mixed/Unchecked adds to all. No close.
                                                                        let indices = if state == TagState::Checked {
                                                                            indices_with_tag(&chip_tag_indices, &chip_item_tags, &chip_tag)
                                                                        } else {
                                                                            chip_all_indices.clone()
                                                                        };
                                                                        if indices.is_empty() {
                                                                            return;
                                                                        }
                                                                        let tag = chip_tag.clone();
                                                                        let mutation = if state == TagState::Checked {
                                                                            TagMutation::RemoveTag { indices, tag }
                                                                        } else {
                                                                            TagMutation::AddTag { indices, tag }
                                                                        };
                                                                        chip_mutate.call(mutation);
                                                                    },
                                                                    "{mark}{tag_name}"
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                                {
                                                    let menu_add_indices = selection_indices.clone();
                                                    let menu_add_mutate = on_tag_mutate;
                                                    let menu_tag_value = menu_tag_draft_now.clone();
                                                    rsx! {
                                                        div { class: "context-menu-tag-input",
                                                            input {
                                                                r#type: "text",
                                                                class: "field",
                                                                placeholder: "タグを追加",
                                                                value: "{menu_tag_value}",
                                                                oninput: move |e: FormEvent| {
                                                                    menu_tag_draft_signal.set(e.value());
                                                                },
                                                                onkeydown: move |e: KeyboardEvent| {
                                                                    if e.key() == Key::Enter {
                                                                        let tag = menu_tag_draft_signal.read().trim().to_string();
                                                                        menu_tag_draft_signal.set(String::new());
                                                                        if !tag.is_empty() {
                                                                            menu_add_mutate.call(TagMutation::AddTag {
                                                                                indices: menu_add_indices.clone(),
                                                                                tag,
                                                                            });
                                                                        }
                                                                    }
                                                                },
                                                            }
                                                        }
                                                    }
                                                }
                                                // Playlist section (Task 5): one row
                                                // per playlist with ✓ when every
                                                // target is already in it (the
                                                // click adds only the missing
                                                // ones), plus create-and-add.
                                                // Stays open like the tag section
                                                // so repeated adds stay in place.
                                                div { class: "context-menu-sep" }
                                                div { class: "context-menu-header", "プレイリストに追加…" }
                                                for playlist in menu_playlists_now.playlists.iter().cloned() {
                                                    {
                                                        let row_all_in = !menu_playlist_items.is_empty()
                                                            && menu_playlist_items
                                                                .iter()
                                                                .all(|target| contains_path(&playlist.items, &target.path));
                                                        let row_id = playlist.id.clone();
                                                        let row_name = playlist.name.clone();
                                                        let row_targets = menu_playlist_items.clone();
                                                        let row_asset = menu_asset_folder.clone();
                                                        let mut row_playlists = playlists;
                                                        let mut row_note = playlist_menu_note;
                                                        let row_load_failed = playlists_load_failed_now;
                                                        rsx! {
                                                            button {
                                                                key: "menu-playlist-{row_id}",
                                                                class: "context-menu-item",
                                                                onclick: move |_| {
                                                                    let mut next = row_playlists.read().clone();
                                                                    let mut changed = false;
                                                                    for target in &row_targets {
                                                                        changed |= add_item(&mut next, &row_id, target.clone());
                                                                    }
                                                                    if changed {
                                                                        persist_playlists(
                                                                            &next,
                                                                            &mut row_playlists,
                                                                            row_load_failed,
                                                                            &mut row_note,
                                                                        );
                                                                    }
                                                                    copy_playlist_thumbnails(&row_targets, row_asset.as_deref());
                                                                },
                                                                if row_all_in { span { "✓" } }
                                                                "{row_name}"
                                                            }
                                                        }
                                                    }
                                                }
                                                {
                                                    let new_targets = menu_playlist_items.clone();
                                                    let new_asset = menu_asset_folder.clone();
                                                    let mut new_playlists = playlists;
                                                    let mut new_note = playlist_menu_note;
                                                    let new_load_failed = playlists_load_failed_now;
                                                    rsx! {
                                                        button {
                                                            class: "context-menu-item",
                                                            onclick: move |_| {
                                                                let mut next = new_playlists.read().clone();
                                                                let existing: Vec<String> = next
                                                                    .playlists
                                                                    .iter()
                                                                    .map(|playlist| playlist.name.clone())
                                                                    .collect();
                                                                let existing_refs: Vec<&str> =
                                                                    existing.iter().map(String::as_str).collect();
                                                                let name = unique_name("", &existing_refs);
                                                                let id = new_playlist_id(&next.playlists);
                                                                next.playlists.push(Playlist {
                                                                    id: id.clone(),
                                                                    name,
                                                                    pinned: false,
                                                                    items: Vec::new(),
                                                                });
                                                                for target in &new_targets {
                                                                    add_item(&mut next, &id, target.clone());
                                                                }
                                                                persist_playlists(
                                                                    &next,
                                                                    &mut new_playlists,
                                                                    new_load_failed,
                                                                    &mut new_note,
                                                                );
                                                                copy_playlist_thumbnails(&new_targets, new_asset.as_deref());
                                                            },
                                                            "＋ 新規作成"
                                                        }
                                                    }
                                                }
                                                if !playlist_menu_note_now.is_empty() {
                                                    p { class: "playlist-note", "{playlist_menu_note_now}" }
                                                }
                                                button {
                                                    class: "context-menu-item",
                                                    disabled: rename_disabled,
                                                    onclick: move |_| {
                                                        close_rename.set(None);
                                                        rename_action_hash.set(Some(rename_hash_value.clone()));
                                                        // Seed the pane's rename
                                                        // editor with the current
                                                        // clean name, then focus it
                                                        // (autofocus does not
                                                        // refire on an update).
                                                        rename_action_wip.set(Some((
                                                            menu_index,
                                                            rename_seed.clone(),
                                                        )));
                                                        spawn(async move {
                                                            focus_pane_rename(menu_index).await;
                                                        });
                                                    },
                                                    "名前を変更…"
                                                }
                                                div { class: "context-menu-sep" }
                                                button {
                                                    class: "context-menu-item",
                                                    disabled: reveal_disabled,
                                                    onclick: move |_| {
                                                        close_reveal.set(None);
                                                        if let Some(path) = reveal_path.clone() {
                                                            reveal_in_file_manager(&path);
                                                        }
                                                    },
                                                    "エクスプローラーで表示"
                                                }
                                                div { class: "context-menu-sep" }
                                                button {
                                                    class: "context-menu-item is-danger",
                                                    onclick: move |_| {
                                                        // The confirmation owns the
                                                        // next step; the menu closes
                                                        // so only one dialog is up.
                                                        close_delete.set(None);
                                                        open_delete.set(Some(
                                                            delete_targets.clone(),
                                                        ));
                                                    },
                                                    "削除"
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    // Delete confirmation (Task 6): a small modal over the
                    // grid, opened from the context menu's danger item.
                    // Confirming loops core `delete_media_file` per target
                    // (trash by default); app.rs's `file-deleted` arm marks
                    // the hub entry deleted and saves.
                    if let Some(delete_targets) = delete_now.clone() {
                        {
                            let delete_count = delete_targets.len();
                            let hidden_note = if delete_hidden > 0 {
                                format!(
                                    "（うち{delete_hidden}件は現在のフィルターで非表示）"
                                )
                            } else {
                                String::new()
                            };
                            let single_name = delete_single_name.clone();
                            let mut cancel_backdrop = delete_confirm;
                            let mut cancel_button = delete_confirm;
                            let mut esc_close = delete_confirm;
                            let mut confirm_close = delete_confirm;
                            let mut confirm_selection = tag_selection;
                            let mut confirm_menu = context_menu;
                            let mut confirm_status = status_note;
                            let confirm_sink = sink.clone();
                            let confirm_hub = hub_object.clone();
                            let confirm_targets = delete_targets.clone();
                            rsx! {
                                div {
                                    style: "position: fixed; inset: 0; z-index: 70; background: rgba(0,0,0,0.45); display: flex; align-items: center; justify-content: center;",
                                    onclick: move |_| cancel_backdrop.set(None),
                                    div {
                                        class: "popover",
                                        role: "dialog",
                                        "aria-modal": "true",
                                        "aria-label": "動画を削除",
                                        tabindex: "0",
                                        autofocus: true,
                                        style: "width: min(420px, calc(100vw - 48px)); box-shadow: var(--shadow-2);",
                                        onclick: move |e: MouseEvent| e.stop_propagation(),
                                        onkeydown: move |e: KeyboardEvent| {
                                            if e.key() == Key::Escape {
                                                e.stop_propagation();
                                                esc_close.set(None);
                                            }
                                        },
                                        h2 { style: "margin-top: 0;", "動画を削除" }
                                        p { "{delete_count}件の動画をゴミ箱へ移動しますか？{hidden_note}" }
                                        if delete_count == 1 && !single_name.is_empty() {
                                            p { class: "meta", "{single_name}" }
                                        }
                                        div {
                                            style: "display: flex; gap: 8px; justify-content: flex-end; margin-top: var(--sp-4);",
                                            button {
                                                class: "btn",
                                                onclick: move |_| cancel_button.set(None),
                                                "キャンセル"
                                            }
                                            button {
                                                class: "btn btn-danger",
                                                onclick: move |_| {
                                                    // Core's `delete_media_file`
                                                    // prints trash failures to
                                                    // stderr and still returns
                                                    // Ok(()), so the Err branch
                                                    // alone can never report a
                                                    // failed trash: the target
                                                    // path's existence after the
                                                    // call is the only reliable
                                                    // success signal.
                                                    let mut deleted_indices: Vec<usize> = Vec::new();
                                                    let mut failed: Vec<String> = Vec::new();
                                                    {
                                                        let hub = &confirm_hub;
                                                        let grid_items = map_images(hub);
                                                        for index in confirm_targets.iter().copied() {
                                                            let Some(grid_item) = grid_items
                                                                .iter()
                                                                .find(|item| item.index == index)
                                                            else {
                                                                continue;
                                                            };
                                                            let Some(json_item) = hub
                                                                .get("images")
                                                                .and_then(Value::as_array)
                                                                .and_then(|images| images.get(index))
                                                                .cloned()
                                                            else {
                                                                continue;
                                                            };
                                                            let Some(base_path) =
                                                                source_root_for(hub, grid_item)
                                                            else {
                                                                failed.push(format!(
                                                                    "{}: ソースフォルダが見つかりません",
                                                                    grid_item.file_name
                                                                ));
                                                                continue;
                                                            };
                                                            let target = vha_core::hub::video_path(
                                                                std::path::Path::new(base_path),
                                                                &grid_item.partial_path,
                                                                &grid_item.file_name,
                                                            );
                                                            // One item per call: core trashes the
                                                            // file and emits `file-deleted` on
                                                            // success.
                                                            if let Err(error) =
                                                                vha_core::handlers::delete_media_file(
                                                                    &confirm_sink,
                                                                    vec![
                                                                        Value::String(base_path.to_string()),
                                                                        json_item,
                                                                        Value::Bool(false),
                                                                    ],
                                                                )
                                                            {
                                                                failed.push(format!(
                                                                    "{}: {error}",
                                                                    grid_item.file_name
                                                                ));
                                                                continue;
                                                            }
                                                            // The file still being there means
                                                            // the trash did not happen (core
                                                            // swallowed the error).
                                                            if target.exists() {
                                                                failed.push(format!(
                                                                    "ファイルがゴミ箱へ移動されていません。詳細: {}",
                                                                    target.display()
                                                                ));
                                                            } else {
                                                                deleted_indices.push(index);
                                                            }
                                                        }
                                                    }
                                                    if !failed.is_empty() {
                                                        let more = if failed.len() > 1 {
                                                            format!("（ほか{}件）", failed.len() - 1)
                                                        } else {
                                                            String::new()
                                                        };
                                                        confirm_status.set(format!(
                                                            "削除できませんでした: {}{more}",
                                                            failed[0]
                                                        ));
                                                    }
                                                    // Keep the failed items
                                                    // selected (and in the hub)
                                                    // so the user can retry;
                                                    // only the items actually
                                                    // trashed leave the
                                                    // selection.
                                                    {
                                                        let mut selection = confirm_selection.write();
                                                        for index in deleted_indices {
                                                            selection.remove(&index);
                                                        }
                                                    }
                                                    confirm_menu.set(None);
                                                    confirm_close.set(None);
                                                },
                                                "削除"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                // Bottom tag tray (`showTagTray` shortcut): the selected
                // item's displayed tags plus the active tag filter sets,
                // so the tray is useful with or without a selection.
                if display.show_tag_tray_on {
                    div {
                        class: "tag-tray",
                        style: "margin-top: 8px; padding: 6px 8px; border-top: 1px solid var(--border); display: flex; gap: 6px; align-items: center; flex-wrap: wrap;",
                        span { style: "font-weight: bold; font-size: 12px;", "タグトレイ" }
                        if selected_chips.is_empty()
                            && union_now.is_empty()
                            && intersection_now.is_empty()
                            && exclusion_now.is_empty()
                        {
                            span { class: "meta", "選択中のアイテムのタグがここに表示されます" }
                        }
                        for chip in selected_chips.iter() {
                            span {
                                key: "tray-{chip.name}",
                                class: "filter-chip",
                                style: "border-color: {chip.color};",
                                "{chip.name}"
                            }
                        }
                        for token in union_now {
                            span { key: "tray-or-{token}", class: "filter-chip", "OR: {token}" }
                        }
                        for token in intersection_now {
                            span { key: "tray-and-{token}", class: "filter-chip", "AND: {token}" }
                        }
                        for token in exclusion_now {
                            span { key: "tray-not-{token}", class: "filter-chip", "除外: {token}" }
                        }
                    }
                }
            }
        }
    }
}

/// Confirmation copy for deleting a playlist: the media files are kept.
fn playlist_delete_confirm(name: &str) -> String {
    format!("プレイリスト『{name}』を削除しますか？（動画ファイルは削除されません）")
}

/// Index of `path` among `items`, compared case-insensitively like the
/// model's item identity (`playlists::remove_item`). Reorder derives
/// the index from the path at click time, never from the rendered
/// position.
fn playlist_item_index(items: &[PlaylistItem], path: &str) -> Option<usize> {
    let wanted = path.to_lowercase();
    items
        .iter()
        .position(|item| item.path.to_lowercase() == wanted)
}

/// Display name of an item's source hub: the file stem of `hubPath`
/// (`C:\hubs\a.vha2` -> `a`). Split on both separators so the helper
/// behaves the same on every test host.
fn hub_display_name(hub_path: &str) -> String {
    let file = hub_path.rsplit(['\\', '/']).next().unwrap_or(hub_path);
    match file.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_string(),
        _ => file.to_string(),
    }
}

/// Items ▶ can queue: videos whose absolute path still exists (photos
/// and missing files are skipped by `play_playlist` too), so ▶ is
/// disabled exactly when this is 0.
fn playable_video_count(items: &[PlaylistItem]) -> usize {
    items
        .iter()
        .filter(|item| item.kind == "video" && Path::new(&item.path).exists())
        .count()
}

/// A clip length as an optional duration: only finite positive values
/// are kept (a missing or unknown hub length reads as 0).
fn positive_duration(seconds: f64) -> Option<f64> {
    (seconds.is_finite() && seconds > 0.0).then_some(seconds)
}

/// Snapshot of one grid item for a playlist/bin row: identity, title,
/// hash and kind captured at add time (the playlist model's shape).
/// `None` when the item's source directory is unknown
/// (`full_path_for` has no path to store).
fn playlist_item_from_grid_item(
    item: &GridItem,
    hub_path: &str,
    hub_object: &Value,
    added_at: u64,
) -> Option<PlaylistItem> {
    let path = full_path_for(hub_object, item)?;
    Some(PlaylistItem {
        hub_path: hub_path.to_string(),
        partial_path: item.partial_path.clone(),
        file_name: item.file_name.clone(),
        hash: item.hash.clone(),
        path: path.to_string_lossy().to_string(),
        title: if item.clean_name.is_empty() {
            item.file_name.clone()
        } else {
            item.clean_name.clone()
        },
        kind: if item.is_photo {
            "photo".to_string()
        } else {
            "video".to_string()
        },
        added_at,
        duration: positive_duration(item.duration),
    })
}

/// Snapshots for the selected hub indices, in hub index order (the
/// selection is a set, so it is sorted first for a stable result).
/// Unknown indices and items without a resolvable source are skipped.
fn playlist_items_from_selection(
    items: &[GridItem],
    selection: &std::collections::HashSet<usize>,
    hub_path: &str,
    hub_object: &Value,
    added_at: u64,
) -> Vec<PlaylistItem> {
    let mut indices: Vec<usize> = selection.iter().copied().collect();
    indices.sort_unstable();
    indices
        .into_iter()
        .filter_map(|index| items.iter().find(|item| item.index == index))
        .filter_map(|item| playlist_item_from_grid_item(item, hub_path, hub_object, added_at))
        .collect()
}

/// Upper bound on the tiles a contact sheet lays out: all tiles and the
/// composed sheet are held in memory at once, so a huge hub would
/// otherwise load hundreds of thumbnails into one giant image.
const CONTACT_SHEET_MAX_TILES: usize = 200;

/// The first [`CONTACT_SHEET_MAX_TILES`] sources for the sheet, plus
/// whether the list was cut (the status line then says only the first N
/// are shown).
fn contact_sheet_batch(sources: &[PathBuf]) -> (&[PathBuf], bool) {
    let truncated = sources.len() > CONTACT_SHEET_MAX_TILES;
    (
        &sources[..sources.len().min(CONTACT_SHEET_MAX_TILES)],
        truncated,
    )
}

/// Thumbnail files for the contact sheet, in display order:
/// `<asset_folder>/thumbnails/<hash>.jpg` for every display index that
/// still maps to a grid item (photos included; `items` is the
/// `map_images` output, so deleted/hashless entries are already gone).
fn contact_sheet_sources(
    items: &[GridItem],
    display: &[usize],
    asset_folder: &Path,
) -> Vec<PathBuf> {
    let by_index: std::collections::HashMap<usize, &GridItem> =
        items.iter().map(|item| (item.index, item)).collect();
    display
        .iter()
        .filter_map(|index| by_index.get(index).copied())
        .filter(|item| !item.hash.is_empty())
        .map(|item| {
            asset_folder
                .join("thumbnails")
                .join(format!("{}.jpg", item.hash))
        })
        .collect()
}

/// Bins and items removed with bin `id`: (descendant bins, items across
/// the whole subtree including the bin itself). An unknown id yields
/// zeros.
fn bin_subtree_totals(bins: &[Bin], id: &str) -> (usize, usize) {
    let ids = subtree_ids(bins, id);
    let items = bins
        .iter()
        .filter(|bin| ids.iter().any(|candidate| candidate == &bin.id))
        .map(|bin| bin.items.len())
        .sum();
    (ids.len().saturating_sub(1), items)
}

/// Confirmation copy for deleting a bin: names what the subtree delete
/// takes with it, and reassures that media files stay.
fn bin_delete_confirm(name: &str, descendants: usize, items: usize) -> String {
    format!(
        "Bin『{name}』を削除しますか？（子孫 Bin {descendants} 件・アイテム {items} 件も削除されます。メディアファイルは削除されません）"
    )
}


/// Unix seconds for a new item's `addedAt`.
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

/// Asset folder of the open hub (`<hub dir>/vha-<hubName>`), the same
/// rule core `hub::load` uses (the output folder is the .vha2's
/// parent). `None` while the hub path or name is unknown.
fn hub_asset_folder(hub_path: &str, hub_object: &Value) -> Option<PathBuf> {
    if hub_path.is_empty() {
        return None;
    }
    let hub_name = hub_object.get("hubName").and_then(Value::as_str)?;
    Path::new(hub_path)
        .parent()
        .map(|parent| parent.join(format!("vha-{hub_name}")))
}

/// `<config>/playlist-thumbs/<hash>.jpg`: the local thumbnail copies the
/// context menu writes at add time, beside `playlists.json`.
fn playlist_thumb_path(hash: &str) -> Option<PathBuf> {
    let config = crate::app::playlists_config_path().ok()?;
    Some(
        config
            .with_file_name("playlist-thumbs")
            .join(format!("{hash}.jpg")),
    )
}

/// Base64 (RFC 4648, `=` padded) for the inline thumbnail data URL - the
/// one use, so no crate.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0] as u32;
        let b = chunk.get(1).copied().unwrap_or(0) as u32;
        let c = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (a << 16) | (b << 8) | c;
        out.push(ALPHABET[(triple >> 18) as usize & 63] as char);
        out.push(ALPHABET[(triple >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(triple >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[triple as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Inline `data:` URL for a playlist thumbnail copy, so the panel can show
/// it without a media-protocol route into the config dir (the protocol
/// resolves only the open hub). `None` when the copy is missing or
/// unreadable - the row falls back to the placeholder glyph.
fn thumbnail_data_url(hash: &str) -> Option<String> {
    let path = playlist_thumb_path(hash)?;
    let bytes = std::fs::read(path).ok()?;
    Some(format!("data:image/jpeg;base64,{}", base64(&bytes)))
}

/// Store a freshly loaded thumbnail data URL in the render cache. Only a
/// hit is inserted: a persistent miss leaves the map unchanged, and the
/// row takes the write guard only when this can insert, so a miss can
/// never re-mark the row scope and spin it.
fn remember_thumbnail(
    cache: &mut std::collections::HashMap<String, String>,
    hash: &str,
    loaded: Option<String>,
) -> Option<String> {
    if let Some(url) = &loaded {
        cache.insert(hash.to_string(), url.clone());
    }
    loaded
}

/// Best-effort copy of every target's hub thumbnail into the playlist
/// thumbnail store: a missing source or a failed copy just leaves the
/// placeholder, never blocks the add.
fn copy_playlist_thumbnails(targets: &[PlaylistItem], asset_folder: Option<&Path>) {
    let Some(asset_folder) = asset_folder else {
        return;
    };
    let Some(config) = crate::app::playlists_config_path().ok() else {
        return;
    };
    let dest = config.with_file_name("playlist-thumbs");
    for item in targets {
        if item.hash.is_empty() {
            continue;
        }
        let source = asset_folder
            .join("thumbnails")
            .join(format!("{}.jpg", item.hash));
        let _ = copy_thumbnail(&source, &dest, &item.hash);
    }
}

/// Fresh playlist id: time-based with a numeric suffix on a collision
/// with an existing id (same-nanosecond creates).
fn new_playlist_id(existing: &[Playlist]) -> String {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let mut candidate = format!("pl-{stamp}");
    let mut suffix = 2;
    while existing.iter().any(|playlist| playlist.id == candidate) {
        candidate = format!("pl-{stamp}-{suffix}");
        suffix += 1;
    }
    candidate
}

/// Persist one playlist mutation: mirror it into the in-memory Signal
/// first, then save `playlists.json` unless the startup load failed (a
/// malformed file must never be overwritten). A failed save keeps the
/// in-memory state and surfaces the error in the panel note.
fn persist_playlists(
    file: &PlaylistsFile,
    playlists: &mut Signal<PlaylistsFile>,
    load_failed: bool,
    error_note: &mut Signal<String>,
) {
    playlists.set(file.clone());
    if load_failed {
        error_note.set("playlists.json を読み込めなかったため保存できません".to_string());
        return;
    }
    let result = match crate::app::playlists_config_path() {
        Ok(path) => save_playlists(&path, file),
        Err(error) => Err(error),
    };
    match result {
        Ok(()) => error_note.set(String::new()),
        Err(error) => error_note.set(error),
    }
}

/// Apply `change` to a copy of the in-memory playlists and persist it
/// through `persist_playlists` (the one save path every panel action
/// uses).
fn apply_playlist_change(
    change: impl FnOnce(&mut PlaylistsFile),
    mut playlists: Signal<PlaylistsFile>,
    load_failed: bool,
    mut error_note: Signal<String>,
) {
    let mut next = playlists.read().clone();
    change(&mut next);
    persist_playlists(&next, &mut playlists, load_failed, &mut error_note);
}

/// Rename one playlist: trims, ignores an empty name (the rename
/// reverts), and suffixes a duplicate (`unique_name` over the other
/// playlists).
fn commit_playlist_rename(
    id: &str,
    draft: &str,
    playlists: Signal<PlaylistsFile>,
    load_failed: bool,
    error_note: Signal<String>,
) {
    let wanted = draft.trim().to_string();
    if wanted.is_empty() {
        return;
    }
    apply_playlist_change(
        move |file| {
            let existing: Vec<String> = file
                .playlists
                .iter()
                .filter(|other| other.id != id)
                .map(|other| other.name.clone())
                .collect();
            let existing_refs: Vec<&str> = existing.iter().map(String::as_str).collect();
            let name = unique_name(&wanted, &existing_refs);
            if let Some(target) = file.playlists.iter_mut().find(|other| other.id == id) {
                target.name = name;
            }
        },
        playlists,
        load_failed,
        error_note,
    );
}

/// Persist one bins mutation: mirror it into the in-memory Signal
/// first, then save `bins.json` unless the startup load failed (a
/// malformed file must never be overwritten). A failed save keeps the
/// in-memory state and surfaces the error in the panel note.
fn persist_bins(
    file: &BinsFile,
    bins: &mut Signal<BinsFile>,
    load_failed: bool,
    error_note: &mut Signal<String>,
) {
    bins.set(file.clone());
    if load_failed {
        error_note.set("bins.json を読み込めなかったため保存できません".to_string());
        return;
    }
    let result = match crate::app::bins_config_path() {
        Ok(path) => save_bins(&path, file),
        Err(error) => Err(error),
    };
    match result {
        Ok(()) => error_note.set(String::new()),
        Err(error) => error_note.set(error),
    }
}

/// Apply `change` to a copy of the in-memory bins and persist it
/// through `persist_bins` (the one save path every panel action uses).
fn apply_bins_change(
    change: impl FnOnce(&mut BinsFile),
    mut bins: Signal<BinsFile>,
    load_failed: bool,
    mut error_note: Signal<String>,
) {
    let mut next = bins.read().clone();
    change(&mut next);
    persist_bins(&next, &mut bins, load_failed, &mut error_note);
}

/// Rename one bin: trims, ignores an empty name (the rename reverts),
/// and suffixes a duplicate (`tree_unique_name` over the other bins).
fn commit_bin_rename(
    id: &str,
    draft: &str,
    bins: Signal<BinsFile>,
    load_failed: bool,
    error_note: Signal<String>,
) {
    let wanted = draft.trim().to_string();
    if wanted.is_empty() {
        return;
    }
    apply_bins_change(
        move |file| {
            let existing: Vec<String> = file
                .bins
                .iter()
                .filter(|other| other.id != id)
                .map(|other| other.name.clone())
                .collect();
            let existing_refs: Vec<&str> = existing.iter().map(String::as_str).collect();
            let name = tree_unique_name(&wanted, &existing_refs);
            if let Some(target) = file.bins.iter_mut().find(|other| other.id == id) {
                target.name = name;
            }
        },
        bins,
        load_failed,
        error_note,
    );
}

/// Export formats offered by the playlist detail row.
#[derive(Clone, Copy)]
enum PlaylistExportFormat {
    Edl,
    Xml,
    Csv,
    Mpv,
}

impl PlaylistExportFormat {
    /// Save-dialog filter label and default extension for this format.
    fn dialog(self) -> (&'static str, &'static str) {
        match self {
            PlaylistExportFormat::Edl => ("EDL", "edl"),
            PlaylistExportFormat::Xml => ("Final Cut XML", "xml"),
            PlaylistExportFormat::Csv => ("CSV", "csv"),
            PlaylistExportFormat::Mpv => ("MPV EDL", "edl"),
        }
    }

    /// The exported document for `name` and `items`.
    fn contents(self, name: &str, items: &[PlaylistItem]) -> String {
        match self {
            PlaylistExportFormat::Edl => edl_contents(name, items),
            PlaylistExportFormat::Xml => final_cut_xml(name, items),
            PlaylistExportFormat::Csv => playlist_csv(items),
            PlaylistExportFormat::Mpv => mpv_edl(items),
        }
    }
}

/// Save one playlist export: open the async save dialog (the same
/// pattern as the hub-open picker), fill missing item durations from the
/// open hub, then write the chosen format. A cancelled dialog does
/// nothing; a write failure lands in the panel note.
fn export_playlist_file(
    format: PlaylistExportFormat,
    name: &str,
    items: &[PlaylistItem],
    hub: &Value,
    mut note: Signal<String>,
) {
    let name = if name.trim().is_empty() {
        "playlist".to_string()
    } else {
        name.trim().to_string()
    };
    let mut items = items.to_vec();
    let hub = hub.clone();
    spawn(async move {
        let (label, extension) = format.dialog();
        let picked = rfd::AsyncFileDialog::new()
            .set_file_name(format!("{name}.{extension}"))
            .add_filter(label, &[extension])
            .save_file()
            .await;
        let Some(handle) = picked else { return };
        resolve_durations(&mut items, &hub);
        let contents = format.contents(&name, &items);
        match std::fs::write(handle.path(), contents.as_bytes()) {
            Ok(()) => note.set(format!("書き出しました: {}", handle.path().display())),
            Err(error) => note.set(format!("書き出しに失敗しました: {error}")),
        }
    });
}

/// Persist one smart-bins mutation: mirror it into the in-memory Signal
/// first, then save `smart_bins.json` unless the startup load failed (a
/// malformed file must never be overwritten). A failed save keeps the
/// in-memory state and surfaces the error in the panel note.
fn persist_smart_bins(
    file: &SmartBinsFile,
    smart_bins: &mut Signal<SmartBinsFile>,
    load_failed: bool,
    error_note: &mut Signal<String>,
) {
    smart_bins.set(file.clone());
    if load_failed {
        error_note.set("smart_bins.json を読み込めなかったため保存できません".to_string());
        return;
    }
    let result = match crate::app::smart_bins_config_path() {
        Ok(path) => save_smart_bins(&path, file),
        Err(error) => Err(error),
    };
    match result {
        Ok(()) => error_note.set(String::new()),
        Err(error) => error_note.set(error),
    }
}

/// Apply `change` to a copy of the in-memory smart bins and persist it
/// through `persist_smart_bins` (the one save path every panel action
/// uses).
fn apply_smart_bins_change(
    change: impl FnOnce(&mut SmartBinsFile),
    mut smart_bins: Signal<SmartBinsFile>,
    load_failed: bool,
    mut error_note: Signal<String>,
) {
    let mut next = smart_bins.read().clone();
    change(&mut next);
    persist_smart_bins(&next, &mut smart_bins, load_failed, &mut error_note);
}

/// Rename one smart bin: trims, ignores an empty name (the rename
/// reverts), and suffixes a duplicate (`unique_name` over the others).
fn commit_smart_bin_rename(
    id: &str,
    draft: &str,
    smart_bins: Signal<SmartBinsFile>,
    load_failed: bool,
    error_note: Signal<String>,
) {
    let wanted = draft.trim().to_string();
    if wanted.is_empty() {
        return;
    }
    apply_smart_bins_change(
        move |file| {
            let existing: Vec<String> = file
                .bins
                .iter()
                .filter(|other| other.id != id)
                .map(|other| other.name.clone())
                .collect();
            let existing_refs: Vec<&str> = existing.iter().map(String::as_str).collect();
            let name = bin_unique_name(&wanted, &existing_refs);
            if let Some(target) = file.bins.iter_mut().find(|other| other.id == id) {
                target.name = name;
            }
        },
        smart_bins,
        load_failed,
        error_note,
    );
}

/// Smart-bin indices in display order: pinned first, stable within each
/// group (same shape as the playlists' `sorted_indices`).
fn sorted_bin_indices(bins: &[SmartBin]) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..bins.len()).collect();
    indices.sort_by_key(|&index| !bins[index].pinned);
    indices
}

/// Keeper of one duplicate group (hub `images` indices): the stored
/// override while it is still a member, else the group's head (the
/// first item in duplicate order).
fn keeper_for_group(
    group: &[usize],
    overrides: &std::collections::HashMap<usize, usize>,
) -> usize {
    let head = group.first().copied().unwrap_or(0);
    overrides
        .get(&head)
        .copied()
        .filter(|keeper| group.contains(keeper))
        .unwrap_or(head)
}

/// Smart Bins panel: a toolbar button plus the popover listing saved
/// filter snapshots (pinned first). A name click applies the saved
/// filter through the App callback; pin, inline rename and delete
/// mutate `smart_bins.json` through `persist_smart_bins`.
#[component]
fn SmartBinsPanel(
    smart_bins: Signal<SmartBinsFile>,
    smart_bins_load_failed: Signal<bool>,
    smart_bins_panel_open: Signal<bool>,
    current_filter: Callback<(), FilterSnapshot>,
    on_apply_smart_bin: EventHandler<FilterSnapshot>,
) -> Element {
    let mut panel_open = smart_bins_panel_open;
    let error_note = use_signal(String::new);
    let mut anchor = use_signal(|| (0.0f64, 0.0f64));
    let open_now = *panel_open.read();
    let load_failed_now = *smart_bins_load_failed.read();
    let note_now = error_note.read().clone();
    let note_display = if !note_now.is_empty() {
        note_now
    } else if load_failed_now {
        "smart_bins.json を読み込めなかったため保存できません".to_string()
    } else {
        String::new()
    };

    rsx! {
        button {
            class: "btn",
            "aria-label": "スマートBin",
            onclick: move |e: MouseEvent| {
                if *panel_open.read() {
                    panel_open.set(false);
                    return;
                }
                let point = (e.client_coordinates().x, e.client_coordinates().y);
                // Keyboard activation reports (0, 0): fall back to the
                // focused button's origin so the panel opens under it.
                let pointer = if point.0 == 0.0 && point.1 == 0.0 {
                    None
                } else {
                    Some(point)
                };
                spawn(async move {
                    let (x, y) = clamped_menu_origin(pointer).await;
                    anchor.set((x, y + 24.0));
                    panel_open.set(true);
                });
            },
            "スマートBin"
        }
        if open_now {
            {
                let file = smart_bins.read().clone();
                let order = sorted_bin_indices(&file.bins);
                let (anchor_x, anchor_y) = *anchor.read();
                let mut backdrop_close = panel_open;
                let mut esc_close = panel_open;
                let mut save_bins = smart_bins;
                let mut save_note = error_note;
                let save_filter = current_filter;
                rsx! {
                    div {
                        style: "position: fixed; inset: 0; z-index: 40;",
                        onclick: move |_| backdrop_close.set(false),
                    }
                    div {
                        class: "playlist-panel popover",
                        style: "position: fixed; left: {anchor_x}px; top: {anchor_y}px; z-index: 50;",
                        tabindex: "0",
                        autofocus: true,
                        onclick: move |e: MouseEvent| e.stop_propagation(),
                        onkeydown: move |e: KeyboardEvent| {
                            if e.key() == Key::Escape {
                                e.stop_propagation();
                                esc_close.set(false);
                            }
                        },
                        div { class: "playlist-header", "スマートBin" }
                        if file.bins.is_empty() {
                            p { class: "playlist-empty", "まだスマートBinがありません" }
                        }
                        for index in order {
                            {
                                let row = file.bins[index].clone();
                                rsx! {
                                    SmartBinRow {
                                        key: "{row.id}",
                                        bin: row,
                                        smart_bins,
                                        smart_bins_load_failed,
                                        error_note,
                                        smart_bins_panel_open,
                                        on_apply_smart_bin,
                                    }
                                }
                            }
                        }
                        if !note_display.is_empty() {
                            p { class: "playlist-empty", "{note_display}" }
                        }
                        div { class: "playlist-create",
                            button {
                                class: "btn",
                                "aria-label": "現在のフィルタを保存",
                                onclick: move |_| {
                                    // Ask the App for the live filter state, then
                                    // append a uniquely named bin and persist.
                                    let filter = save_filter.call(());
                                    let mut next = save_bins.read().clone();
                                    let existing: Vec<String> =
                                        next.bins.iter().map(|bin| bin.name.clone()).collect();
                                    let existing_refs: Vec<&str> =
                                        existing.iter().map(String::as_str).collect();
                                    let name = bin_unique_name("", &existing_refs);
                                    let id = new_bin_id(&next.bins);
                                    next.bins.push(SmartBin {
                                        id,
                                        name,
                                        pinned: false,
                                        filter,
                                    });
                                    persist_smart_bins(
                                        &next,
                                        &mut save_bins,
                                        load_failed_now,
                                        &mut save_note,
                                    );
                                },
                                "＋ 現在のフィルタを保存"
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One smart bin row inside the panel: pin toggle, name (applies the
/// saved filter and closes the panel), inline rename, and delete with a
/// confirmation modal.
#[component]
fn SmartBinRow(
    bin: SmartBin,
    smart_bins: Signal<SmartBinsFile>,
    smart_bins_load_failed: Signal<bool>,
    error_note: Signal<String>,
    smart_bins_panel_open: Signal<bool>,
    on_apply_smart_bin: EventHandler<FilterSnapshot>,
) -> Element {
    let load_failed = *smart_bins_load_failed.read();
    let mut renaming = use_signal(|| false);
    let mut draft = use_signal(|| bin.name.clone());
    let confirming_delete = use_signal(|| false);

    let id = bin.id.clone();
    let name = bin.name.clone();
    let pinned = bin.pinned;
    let renaming_now = *renaming.read();
    let draft_now = draft.read().clone();
    let confirming_now = *confirming_delete.read();

    let pin_bins = smart_bins;
    let pin_note = error_note;
    let pin_id = id.clone();
    let apply = on_apply_smart_bin;
    let mut close_on_apply = smart_bins_panel_open;
    let apply_filter = bin.filter.clone();
    let name_for_apply = name.clone();
    let mut cancel_rename = renaming;
    let mut rename_enter = renaming;
    let rename_enter_bins = smart_bins;
    let rename_enter_note = error_note;
    let rename_enter_id = id.clone();
    let mut rename_ok = renaming;
    let rename_ok_bins = smart_bins;
    let rename_ok_note = error_note;
    let rename_ok_id = id.clone();
    let mut open_confirm = confirming_delete;
    let mut cancel_backdrop = confirming_delete;
    let mut cancel_button = confirming_delete;
    let mut esc_confirm = confirming_delete;
    let mut close_confirm = confirming_delete;
    let confirm_bins = smart_bins;
    let confirm_note = error_note;
    let confirm_id = id.clone();
    let confirm_text = format!("スマートBin『{name}』を削除しますか？");

    rsx! {
        div {
            class: if pinned { "playlist-row is-pinned" } else { "playlist-row" },
            button {
                class: "btn btn-icon playlist-pin",
                title: if pinned { "ピン留めを解除" } else { "ピン留め" },
                "aria-label": if pinned { "ピン留めを解除" } else { "ピン留め" },
                onclick: move |_| {
                    apply_smart_bins_change(
                        |file| {
                            if let Some(target) =
                                file.bins.iter_mut().find(|other| other.id == pin_id)
                            {
                                target.pinned = !target.pinned;
                            }
                        },
                        pin_bins,
                        load_failed,
                        pin_note,
                    );
                },
                "📌"
            }
            if renaming_now {
                input {
                    class: "field",
                    style: "flex: 1; min-width: 0;",
                    "aria-label": "スマートBin名",
                    value: "{draft_now}",
                    autofocus: true,
                    oninput: move |e: FormEvent| draft.set(e.value()),
                    onkeydown: move |e: KeyboardEvent| {
                        match e.key() {
                            Key::Enter => {
                                e.prevent_default();
                                let wanted = draft.read().clone();
                                commit_smart_bin_rename(
                                    &rename_enter_id,
                                    &wanted,
                                    rename_enter_bins,
                                    load_failed,
                                    rename_enter_note,
                                );
                                rename_enter.set(false);
                            }
                            Key::Escape => {
                                e.stop_propagation();
                                cancel_rename.set(false);
                            }
                            _ => {}
                        }
                    },
                }
                button {
                    class: "btn btn-icon",
                    title: "決定",
                    "aria-label": "決定",
                    onclick: move |_| {
                        let wanted = draft.read().clone();
                        commit_smart_bin_rename(
                            &rename_ok_id,
                            &wanted,
                            rename_ok_bins,
                            load_failed,
                            rename_ok_note,
                        );
                        rename_ok.set(false);
                    },
                    "✓"
                }
            } else {
                button {
                    class: "btn playlist-name",
                    style: "justify-content: flex-start; text-align: left;",
                    title: "フィルタを適用",
                    onclick: move |_| {
                        apply.call(apply_filter.clone());
                        close_on_apply.set(false);
                    },
                    "{name_for_apply}"
                }
                button {
                    class: "btn btn-icon",
                    title: "名前を変更",
                    "aria-label": "名前を変更",
                    onclick: move |_| {
                        draft.set(name.clone());
                        renaming.set(true);
                    },
                    "✎"
                }
                button {
                    class: "btn btn-icon btn-danger",
                    title: "削除",
                    "aria-label": "削除",
                    onclick: move |_| open_confirm.set(true),
                    "🗑"
                }
            }
        }
        if confirming_now {
            div {
                style: "position: fixed; inset: 0; z-index: 70; background: rgba(0,0,0,0.45); display: flex; align-items: center; justify-content: center;",
                onclick: move |_| cancel_backdrop.set(false),
                div {
                    class: "popover",
                    role: "dialog",
                    "aria-modal": "true",
                    "aria-label": "スマートBinを削除",
                    tabindex: "0",
                    autofocus: true,
                    style: "width: min(460px, calc(100vw - 48px)); box-shadow: var(--shadow-2);",
                    onclick: move |e: MouseEvent| e.stop_propagation(),
                    onkeydown: move |e: KeyboardEvent| {
                        if e.key() == Key::Escape {
                            e.stop_propagation();
                            esc_confirm.set(false);
                        }
                    },
                    h2 { style: "margin-top: 0;", "スマートBinを削除" }
                    p { "{confirm_text}" }
                    div {
                        style: "display: flex; gap: 8px; justify-content: flex-end; margin-top: var(--sp-4);",
                        button {
                            class: "btn",
                            onclick: move |_| cancel_button.set(false),
                            "キャンセル"
                        }
                        button {
                            class: "btn btn-danger",
                            onclick: move |_| {
                                apply_smart_bins_change(
                                    |file| file.bins.retain(|other| other.id != confirm_id),
                                    confirm_bins,
                                    load_failed,
                                    confirm_note,
                                );
                                close_confirm.set(false);
                            },
                            "削除"
                        }
                    }
                }
            }
        }
    }
}

/// Duplicates panel: a toolbar toggle plus the popover grouping the
/// hub's near-duplicates by the chosen mode (length / size / hash). Each
/// group lists its copies (thumbnail, name, duration, size, stars) with
/// a keeper radio; merge folds the others' metadata into the keeper,
/// delete routes the other copies through the grid's existing delete
/// confirmation.
#[component]
fn DuplicatesPanel(
    duplicate_panel_open: Signal<bool>,
    duplicate_mode: Signal<DupMode>,
    items: Vec<GridItem>,
    delete_confirm: Signal<Option<Vec<usize>>>,
    on_meta_mutate: EventHandler<MetaMutation>,
) -> Element {
    let mut panel_open = duplicate_panel_open;
    let mut mode = duplicate_mode;
    let mut anchor = use_signal(|| (0.0f64, 0.0f64));
    let keeper_overrides = use_signal(std::collections::HashMap::<usize, usize>::new);
    let open_now = *panel_open.read();
    let mode_now = *mode.read();
    let overrides_now = keeper_overrides.read().clone();
    // Grouping sorts every item: skip it while the panel is closed.
    let groups = if open_now {
        duplicate_groups(&items, mode_now)
    } else {
        Vec::new()
    };

    rsx! {
        button {
            class: "btn",
            "aria-label": "重複",
            style: if open_now { "font-weight: bold;" } else { "font-weight: normal;" },
            onclick: move |e: MouseEvent| {
                if *panel_open.read() {
                    panel_open.set(false);
                    return;
                }
                let point = (e.client_coordinates().x, e.client_coordinates().y);
                let pointer = if point.0 == 0.0 && point.1 == 0.0 {
                    None
                } else {
                    Some(point)
                };
                spawn(async move {
                    let (x, y) = clamped_menu_origin(pointer).await;
                    anchor.set((x, y + 24.0));
                    panel_open.set(true);
                });
            },
            "重複"
        }
        if open_now {
            {
                let (anchor_x, anchor_y) = *anchor.read();
                let mut backdrop_close = panel_open;
                let mut esc_close = panel_open;
                rsx! {
                    div {
                        style: "position: fixed; inset: 0; z-index: 40;",
                        onclick: move |_| backdrop_close.set(false),
                    }
                    div {
                        class: "playlist-panel popover",
                        style: "position: fixed; left: {anchor_x}px; top: {anchor_y}px; z-index: 50; min-width: 360px; max-width: 440px;",
                        tabindex: "0",
                        autofocus: true,
                        onclick: move |e: MouseEvent| e.stop_propagation(),
                        onkeydown: move |e: KeyboardEvent| {
                            if e.key() == Key::Escape {
                                e.stop_propagation();
                                esc_close.set(false);
                            }
                        },
                        div { class: "playlist-header", "重複" }
                        div { style: "display: flex; gap: 12px; align-items: center; margin: 4px 8px 8px;",
                            for (mode_value, mode_label) in [
                                (DupMode::Length, "長さ"),
                                (DupMode::Size, "サイズ"),
                                (DupMode::Hash, "ハッシュ"),
                            ] {
                                label { style: "font-size: 12px;",
                                    {
                                        let mut keeper_reset = keeper_overrides;
                                        rsx! {
                                            input {
                                                r#type: "radio",
                                                name: "duplicate-mode",
                                                checked: mode_now == mode_value,
                                                onchange: move |_| {
                                                    // A new mode regroups everything:
                                                    // drop the keeper choices keyed
                                                    // by the old groups' heads.
                                                    mode.set(mode_value);
                                                    keeper_reset.write().clear();
                                                },
                                            }
                                            " {mode_label}"
                                        }
                                    }
                                }
                            }
                        }
                        if groups.is_empty() {
                            p { class: "playlist-empty", "重複はありません" }
                        }
                        for group in groups {
                            {
                                // duplicate_groups indexes the mapped slice;
                                // the merge/delete targets are hub indices.
                                let group_hub: Vec<usize> =
                                    group.iter().map(|&index| items[index].index).collect();
                                let keeper = keeper_for_group(&group_hub, &overrides_now);
                                let others: Vec<usize> = group_hub
                                    .iter()
                                    .copied()
                                    .filter(|&index| index != keeper)
                                    .collect();
                                let group_key = group_hub.first().copied().unwrap_or(0);
                                let rows: Vec<GridItem> =
                                    group.iter().map(|&index| items[index].clone()).collect();
                                let count = rows.len();
                                let merge = on_meta_mutate;
                                let merge_others = others.clone();
                                let mut open_delete = delete_confirm;
                                let delete_targets = others.clone();
                                rsx! {
                                    div {
                                        key: "dup-group-{group_key}",
                                        style: "border: 1px solid var(--border); border-radius: var(--r-sm); padding: var(--sp-2); margin-bottom: var(--sp-2);",
                                        div { style: "font-size: 12px; font-weight: bold; margin-bottom: 4px;", "{count}件の重複" }
                                        for row in rows {
                                            {
                                                let row_index = row.index;
                                                let mut keeper_click = keeper_overrides;
                                                rsx! {
                                                    label {
                                                        key: "dup-{row_index}",
                                                        style: "display: flex; gap: 8px; align-items: center; margin-bottom: 4px;",
                                                        input {
                                                            r#type: "radio",
                                                            name: "keeper-{group_key}",
                                                            checked: keeper == row_index,
                                                            onchange: move |_| {
                                                                keeper_click.write().insert(group_key, row_index);
                                                            },
                                                        }
                                                        img {
                                                            src: media_url("thumbnails", &row.hash, "jpg"),
                                                            style: "width: 72px; height: 40px; object-fit: cover; border-radius: var(--r-sm);",
                                                            alt: "",
                                                        }
                                                        span { style: "flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;", "{row.file_name}" }
                                                        span { class: "meta", "{file_row_duration_label(&row)}" }
                                                        span { class: "meta", "{file_row_size_label(&row)}" }
                                                        span { class: "meta", "★{row.stars}" }
                                                    }
                                                }
                                            }
                                        }
                                        div { style: "display: flex; gap: 8px; justify-content: flex-end;",
                                            button {
                                                class: "btn",
                                                disabled: others.is_empty(),
                                                onclick: move |_| {
                                                    merge.call(MetaMutation::MergeDuplicates {
                                                        keeper,
                                                        others: merge_others.clone(),
                                                    });
                                                },
                                                "メタデータを統合"
                                            }
                                            button {
                                                class: "btn btn-danger",
                                                disabled: others.is_empty(),
                                                onclick: move |_| open_delete.set(Some(delete_targets.clone())),
                                                "他を削除"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Top-bar 「プレイリスト」 button plus the popover panel it toggles: one
/// row per playlist (sorted pinned-first), create footer, and the
/// load/save note - or, while a playlist is open, its detail view
/// (`PlaylistDetail`). Anchored under the button with the context
/// menu's clamp helper; Esc or the backdrop closes it.
#[component]
fn PlaylistPanel(
    playlists: Signal<PlaylistsFile>,
    playlists_load_failed: Signal<bool>,
    playlist_panel_open: Signal<bool>,
    open_playlist: Signal<Option<String>>,
    settings: Signal<Value>,
    /// The open hub's object (or `Value::Null`): the detail view resolves
    /// missing item durations from it before an NLE export.
    hub: Value,
) -> Element {
    let mut playlist_panel_open = playlist_panel_open;
    let mut open_playlist = open_playlist;
    // Transient panel state (never persisted, local to this view): the
    // last load/save/play error or note and the clamped anchor point.
    let playlist_error = use_signal(String::new);
    let mut playlist_anchor = use_signal(|| (0.0f64, 0.0f64));
    // Render cache for the detail rows' thumbnail data URLs, keyed by hash:
    // any PlaylistsFile mutation re-renders every visible row, but the file
    // read + base64 encode happen once per hash. No eviction in v1 - the
    // set is bounded by the user's playlist items.
    let thumb_cache = use_signal(std::collections::HashMap::<String, String>::new);

    let open_now = *playlist_panel_open.read();
    let open_id_now = open_playlist.read().clone();
    let load_failed_now = *playlists_load_failed.read();
    let note_now = playlist_error.read().clone();
    let note_display = if !note_now.is_empty() {
        note_now
    } else if load_failed_now {
        "playlists.json を読み込めなかったため保存できません".to_string()
    } else {
        String::new()
    };

    rsx! {
        button {
            class: "btn",
            "aria-label": "プレイリスト",
            onclick: move |e: MouseEvent| {
                let open = *playlist_panel_open.read();
                if open {
                    playlist_panel_open.set(false);
                    open_playlist.set(None);
                    return;
                }
                let point = (e.client_coordinates().x, e.client_coordinates().y);
                // Keyboard activation reports (0, 0): fall back to the
                // focused button's origin so the panel still opens under it.
                let pointer = if point.0 == 0.0 && point.1 == 0.0 {
                    None
                } else {
                    Some(point)
                };
                spawn(async move {
                    let (x, y) = clamped_menu_origin(pointer).await;
                    playlist_anchor.set((x, y + 24.0));
                    playlist_panel_open.set(true);
                });
            },
            "プレイリスト"
        }
        if open_now {
            {
                let file = playlists.read().clone();
                let order = sorted_indices(&file.playlists);
                let (anchor_x, anchor_y) = *playlist_anchor.read();
                let mut backdrop_close = playlist_panel_open;
                let mut backdrop_detail = open_playlist;
                let mut esc_close = playlist_panel_open;
                let mut esc_detail = open_playlist;
                let create_playlists = playlists;
                let create_note = playlist_error;
                // Detail only while the open id still names a playlist: a
                // deleted or hand-edited file falls back to the list.
                let detail_id = open_id_now
                    .clone()
                    .filter(|id| file.playlists.iter().any(|playlist| &playlist.id == id));
                rsx! {
                    div {
                        style: "position: fixed; inset: 0; z-index: 40;",
                        onclick: move |_| {
                            backdrop_close.set(false);
                            backdrop_detail.set(None);
                        },
                    }
                    div {
                        class: "playlist-panel popover",
                        style: "position: fixed; left: {anchor_x}px; top: {anchor_y}px; z-index: 50;",
                        tabindex: "0",
                        autofocus: true,
                        onclick: move |e: MouseEvent| e.stop_propagation(),
                        onkeydown: move |e: KeyboardEvent| {
                            if e.key() == Key::Escape {
                                e.stop_propagation();
                                esc_close.set(false);
                                esc_detail.set(None);
                            }
                        },
                        if let Some(id) = detail_id {
                            PlaylistDetail {
                                key: "{id}",
                                playlist_id: id,
                                playlists,
                                playlists_load_failed,
                                error_note: playlist_error,
                                open_playlist,
                                settings,
                                thumb_cache,
                                hub: hub.clone(),
                            }
                        } else {
                            div { class: "playlist-header", "プレイリスト" }
                            if file.playlists.is_empty() {
                                p { class: "playlist-empty", "まだプレイリストがありません" }
                            }
                            for index in order {
                                {
                                    let row = file.playlists[index].clone();
                                    rsx! {
                                        PlaylistRow {
                                            key: "{row.id}",
                                            playlist: row,
                                            playlists,
                                            playlists_load_failed,
                                            error_note: playlist_error,
                                            open_playlist,
                                        }
                                    }
                                }
                            }
                            if !note_display.is_empty() {
                                p { class: "playlist-empty", "{note_display}" }
                            }
                            div { class: "playlist-create",
                                button {
                                    class: "btn",
                                    "aria-label": "新しいプレイリスト",
                                    onclick: move |_| {
                                        apply_playlist_change(
                                            |file| {
                                                let existing: Vec<String> = file
                                                    .playlists
                                                    .iter()
                                                    .map(|playlist| playlist.name.clone())
                                                    .collect();
                                                let existing_refs: Vec<&str> =
                                                    existing.iter().map(String::as_str).collect();
                                                let name = unique_name("", &existing_refs);
                                                let id = new_playlist_id(&file.playlists);
                                                file.playlists.push(Playlist {
                                                    id,
                                                    name,
                                                    pinned: false,
                                                    items: Vec::new(),
                                                });
                                            },
                                            create_playlists,
                                            load_failed_now,
                                            create_note,
                                        );
                                    },
                                    "＋ 新しいプレイリスト"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One playlist row inside the panel: pin toggle, name (inline rename),
/// item count, rename/delete actions, and the delete confirmation modal.
/// Clicking the row opens the playlist detail.
#[component]
fn PlaylistRow(
    playlist: Playlist,
    playlists: Signal<PlaylistsFile>,
    playlists_load_failed: Signal<bool>,
    error_note: Signal<String>,
    open_playlist: Signal<Option<String>>,
) -> Element {
    let load_failed = *playlists_load_failed.read();
    let mut renaming = use_signal(|| false);
    let mut draft = use_signal(|| playlist.name.clone());
    let confirming_delete = use_signal(|| false);

    let id = playlist.id.clone();
    let name = playlist.name.clone();
    let pinned = playlist.pinned;
    let item_count = playlist.items.len();
    let renaming_now = *renaming.read();
    let draft_now = draft.read().clone();
    let confirming_now = *confirming_delete.read();

    let mut open_row = open_playlist;
    let open_row_id = id.clone();
    let pin_playlists = playlists;
    let pin_note = error_note;
    let pin_id = id.clone();
    let name_for_open = name.clone();
    let mut cancel_rename = renaming;
    let mut rename_enter = renaming;
    let rename_enter_playlists = playlists;
    let rename_enter_note = error_note;
    let rename_enter_id = id.clone();
    let mut rename_ok = renaming;
    let rename_ok_playlists = playlists;
    let rename_ok_note = error_note;
    let rename_ok_id = id.clone();
    let mut open_confirm = confirming_delete;
    let mut cancel_backdrop = confirming_delete;
    let mut cancel_button = confirming_delete;
    let mut esc_confirm = confirming_delete;
    let mut close_confirm = confirming_delete;
    let confirm_playlists = playlists;
    let confirm_note = error_note;
    let confirm_id = id.clone();
    let confirm_name = name.clone();
    let confirm_text = playlist_delete_confirm(&confirm_name);

    rsx! {
        div {
            class: if pinned { "playlist-row is-pinned" } else { "playlist-row" },
            onclick: move |_| open_row.set(Some(open_row_id.clone())),
            button {
                class: "btn btn-icon playlist-pin",
                title: if pinned { "ピン留めを解除" } else { "ピン留め" },
                "aria-label": if pinned { "ピン留めを解除" } else { "ピン留め" },
                onclick: move |e: MouseEvent| {
                    e.stop_propagation();
                    apply_playlist_change(
                        |file| {
                            if let Some(target) =
                                file.playlists.iter_mut().find(|other| other.id == pin_id)
                            {
                                target.pinned = !target.pinned;
                            }
                        },
                        pin_playlists,
                        load_failed,
                        pin_note,
                    );
                },
                "📌"
            }
            if renaming_now {
                input {
                    class: "field",
                    style: "flex: 1; min-width: 0;",
                    "aria-label": "プレイリスト名",
                    value: "{draft_now}",
                    autofocus: true,
                    onclick: move |e: MouseEvent| e.stop_propagation(),
                    oninput: move |e: FormEvent| draft.set(e.value()),
                    onkeydown: move |e: KeyboardEvent| {
                        match e.key() {
                            Key::Enter => {
                                e.prevent_default();
                                let wanted = draft.read().clone();
                                commit_playlist_rename(
                                    &rename_enter_id,
                                    &wanted,
                                    rename_enter_playlists,
                                    load_failed,
                                    rename_enter_note,
                                );
                                rename_enter.set(false);
                            }
                            Key::Escape => {
                                e.stop_propagation();
                                cancel_rename.set(false);
                            }
                            _ => {}
                        }
                    },
                }
                button {
                    class: "btn btn-icon",
                    title: "決定",
                    "aria-label": "決定",
                    onclick: move |e: MouseEvent| {
                        e.stop_propagation();
                        let wanted = draft.read().clone();
                        commit_playlist_rename(
                            &rename_ok_id,
                            &wanted,
                            rename_ok_playlists,
                            load_failed,
                            rename_ok_note,
                        );
                        rename_ok.set(false);
                    },
                    "✓"
                }
            } else {
                span { class: "playlist-name", "{name}" }
                span { class: "meta", "{item_count}本" }
                button {
                    class: "btn btn-icon",
                    title: "名前を変更",
                    "aria-label": "名前を変更",
                    onclick: move |e: MouseEvent| {
                        e.stop_propagation();
                        draft.set(name_for_open.clone());
                        renaming.set(true);
                    },
                    "✎"
                }
                button {
                    class: "btn btn-icon btn-danger",
                    title: "削除",
                    "aria-label": "削除",
                    onclick: move |e: MouseEvent| {
                        e.stop_propagation();
                        open_confirm.set(true);
                    },
                    "🗑"
                }
            }
        }
        if confirming_now {
            div {
                style: "position: fixed; inset: 0; z-index: 70; background: rgba(0,0,0,0.45); display: flex; align-items: center; justify-content: center;",
                onclick: move |_| cancel_backdrop.set(false),
                div {
                    class: "popover",
                    role: "dialog",
                    "aria-modal": "true",
                    "aria-label": "プレイリストを削除",
                    tabindex: "0",
                    autofocus: true,
                    style: "width: min(460px, calc(100vw - 48px)); box-shadow: var(--shadow-2);",
                    onclick: move |e: MouseEvent| e.stop_propagation(),
                    onkeydown: move |e: KeyboardEvent| {
                        if e.key() == Key::Escape {
                            e.stop_propagation();
                            esc_confirm.set(false);
                        }
                    },
                    h2 { style: "margin-top: 0;", "プレイリストを削除" }
                    p { "{confirm_text}" }
                    div {
                        style: "display: flex; gap: 8px; justify-content: flex-end; margin-top: var(--sp-4);",
                        button {
                            class: "btn",
                            onclick: move |_| cancel_button.set(false),
                            "キャンセル"
                        }
                        button {
                            class: "btn btn-danger",
                            onclick: move |_| {
                                apply_playlist_change(
                                    |file| file.playlists.retain(|other| other.id != confirm_id),
                                    confirm_playlists,
                                    load_failed,
                                    confirm_note,
                                );
                                close_confirm.set(false);
                            },
                            "削除"
                        }
                    }
                }
            }
        }
    }
}

/// Playlist detail inside the panel: the back row 「‹ 一覧へ」, the name,
/// the ▶ button (disabled when no playable video exists) and one row
/// per item. Everything renders from the stored item data, so switching
/// hubs while the panel is open changes nothing here.
#[component]
fn PlaylistDetail(
    playlist_id: String,
    playlists: Signal<PlaylistsFile>,
    playlists_load_failed: Signal<bool>,
    error_note: Signal<String>,
    open_playlist: Signal<Option<String>>,
    settings: Signal<Value>,
    thumb_cache: Signal<std::collections::HashMap<String, String>>,
    /// The open hub's object (or `Value::Null`): `resolve_durations`
    /// fills missing item durations from it before an NLE export.
    hub: Value,
) -> Element {
    let playlist_now = {
        let file = playlists.read();
        file.playlists
            .iter()
            .find(|playlist| playlist.id == playlist_id)
            .cloned()
    };
    let name = playlist_now
        .as_ref()
        .map(|playlist| playlist.name.clone())
        .unwrap_or_default();
    let items = playlist_now
        .as_ref()
        .map(|playlist| playlist.items.clone())
        .unwrap_or_default();
    let count = items.len();
    let playable = playable_video_count(&items);
    let note = error_note.read().clone();

    let mut back = open_playlist;
    let play_target = playlist_now.clone();
    let play_settings = settings;
    let mut play_note = error_note;
    // Export row: every button gets its own copies (the item list and
    // the hub are not Copy) and calls `export_playlist_file`, which
    // resolves missing durations before writing.
    let export_name = name.clone();
    let export_items = items.clone();
    let export_hub = hub;
    let export_formats = [
        (PlaylistExportFormat::Edl, "EDL", "EDL を書き出し"),
        (PlaylistExportFormat::Xml, "XML", "Final Cut XML を書き出し"),
        (PlaylistExportFormat::Csv, "CSV", "CSV を書き出し"),
        (PlaylistExportFormat::Mpv, "MPV", "MPV EDL を書き出し"),
    ];

    rsx! {
        div { class: "playlist-detail-header",
            button {
                class: "btn",
                title: "一覧へ戻る",
                "aria-label": "一覧へ戻る",
                onclick: move |_| back.set(None),
                "‹ 一覧へ"
            }
            span { class: "playlist-detail-name", "{name}" }
            button {
                class: "btn btn-icon",
                title: "再生",
                "aria-label": "再生",
                disabled: playable == 0,
                onclick: move |_| {
                    let Some(playlist) = play_target.clone() else { return };
                    let settings_now = play_settings.read().clone();
                    match crate::app::play_playlist(&playlist, &settings_now) {
                        Ok(None) => play_note.set(String::new()),
                        Ok(Some(note)) => play_note.set(note),
                        Err(error) => play_note.set(error),
                    }
                },
                "▶"
            }
        }
        if !note.is_empty() {
            p { class: "playlist-note", "{note}" }
        }
        if playlist_now.is_some() {
            div {
                style: "display: flex; gap: 6px; flex-wrap: wrap; margin-bottom: 8px;",
                for (format, label, title) in export_formats {
                    {
                        let name = export_name.clone();
                        let items = export_items.clone();
                        let hub = export_hub.clone();
                        rsx! {
                            button {
                                key: "{label}",
                                class: "btn",
                                title: "{title}",
                                onclick: move |_| export_playlist_file(format, &name, &items, &hub, error_note),
                                "{label}"
                            }
                        }
                    }
                }
            }
        }
        if playlist_now.is_none() {
            p { class: "playlist-empty", "プレイリストが見つかりません" }
        }
        for (index, item) in items.into_iter().enumerate() {
            PlaylistItemRow {
                key: "{item.path}",
                item,
                playlist_id: playlist_id.clone(),
                index,
                count,
                playlists,
                playlists_load_failed,
                error_note,
                settings,
                thumb_cache,
            }
        }
    }
}

/// One item row in the playlist detail: the copied thumbnail (placeholder
/// glyph when no copy exists), title, hub name, a missing note, and ↑ ↓ ✕.
/// The row click launches the stored absolute path; reorder and remove
/// resolve the item by `path`, never by the rendered index.
#[component]
fn PlaylistItemRow(
    item: PlaylistItem,
    playlist_id: String,
    index: usize,
    count: usize,
    playlists: Signal<PlaylistsFile>,
    playlists_load_failed: Signal<bool>,
    error_note: Signal<String>,
    settings: Signal<Value>,
    thumb_cache: Signal<std::collections::HashMap<String, String>>,
) -> Element {
    let load_failed = *playlists_load_failed.read();
    let missing = !Path::new(&item.path).exists();
    // Cache hit: the stored data URL, no file read. Miss: read + encode
    // once, then store it only when a URL exists. `peek` keeps this render
    // from subscribing to the cache, and the write guard is taken only when
    // there is something to insert - dioxus marks subscribers dirty on any
    // write guard drop, so an unconditional write on a persistent miss
    // (no copied thumbnail) would re-render the row forever.
    let cached = thumb_cache.peek().get(&item.hash).cloned();
    let thumb_src = match cached {
        Some(url) => Some(url),
        None => {
            let loaded = thumbnail_data_url(&item.hash);
            if loaded.is_some() {
                let mut cache = thumb_cache.write();
                remember_thumbnail(&mut cache, &item.hash, loaded)
            } else {
                None
            }
        }
    };
    let title = item.title.clone();
    let hub_name = hub_display_name(&item.hub_path);
    let is_photo = item.kind == "photo";
    let path = item.path.clone();
    let first = index == 0;
    let last = index + 1 >= count;

    let launch_settings = settings;
    let launch_item = item.clone();
    let mut launch_note = error_note;
    let up_id = playlist_id.clone();
    let up_path = path.clone();
    let up_playlists = playlists;
    let up_note = error_note;
    let down_id = playlist_id.clone();
    let down_path = path.clone();
    let down_playlists = playlists;
    let down_note = error_note;
    let remove_id = playlist_id.clone();
    let remove_path = path.clone();
    let remove_playlists = playlists;
    let remove_note = error_note;

    rsx! {
        div {
            class: if missing { "playlist-item-row is-missing" } else { "playlist-item-row" },
            onclick: move |_| {
                let settings_now = launch_settings.read().clone();
                match crate::app::launch_playlist_item(&launch_item, &settings_now) {
                    Ok(()) => launch_note.set(String::new()),
                    Err(error) => launch_note.set(error),
                }
            },
            if let Some(src) = thumb_src {
                img {
                    class: "playlist-thumb thumb-sm",
                    src: "{src}",
                    alt: "",
                }
            } else {
                span { class: "playlist-thumb thumb-sm", "aria-hidden": "true",
                    if is_photo { "🖼" } else { "▶" }
                }
            }
            div { class: "playlist-item-text",
                span { class: "playlist-item-title", title: "{title}", "{title}" }
                span { class: "playlist-item-hub meta",
                    "{hub_name}"
                    if missing {
                        span { class: "playlist-missing", " ・見つかりません" }
                    }
                }
            }
            button {
                class: "btn btn-icon",
                title: "上へ移動",
                "aria-label": "上へ移動",
                disabled: first,
                onclick: move |e: MouseEvent| {
                    e.stop_propagation();
                    apply_playlist_change(
                        |file| {
                            let index = file
                                .playlists
                                .iter()
                                .find(|other| other.id == up_id)
                                .and_then(|playlist| playlist_item_index(&playlist.items, &up_path));
                            if let Some(index) = index {
                                move_item(file, &up_id, index, -1);
                            }
                        },
                        up_playlists,
                        load_failed,
                        up_note,
                    );
                },
                "↑"
            }
            button {
                class: "btn btn-icon",
                title: "下へ移動",
                "aria-label": "下へ移動",
                disabled: last,
                onclick: move |e: MouseEvent| {
                    e.stop_propagation();
                    apply_playlist_change(
                        |file| {
                            let index = file
                                .playlists
                                .iter()
                                .find(|other| other.id == down_id)
                                .and_then(|playlist| playlist_item_index(&playlist.items, &down_path));
                            if let Some(index) = index {
                                move_item(file, &down_id, index, 1);
                            }
                        },
                        down_playlists,
                        load_failed,
                        down_note,
                    );
                },
                "↓"
            }
            button {
                class: "btn btn-icon",
                title: "プレイリストから外す",
                "aria-label": "プレイリストから外す",
                onclick: move |e: MouseEvent| {
                    e.stop_propagation();
                    apply_playlist_change(
                        |file| {
                            remove_item(file, &remove_id, &remove_path);
                        },
                        remove_playlists,
                        load_failed,
                        remove_note,
                    );
                },
                "✕"
            }
        }
    }
}

/// Bins panel: a toolbar button plus the popover holding the hierarchical
/// bin tree, or one bin's item list once a bin is opened. The tree is the
/// saved order walked depth-first (`depth_first`) with a 12px indent per
/// level. Every mutation goes through `persist_bins`, so a failed startup
/// load blocks saving and the note says why.
#[component]
fn BinsPanel(
    bins: Signal<BinsFile>,
    bins_load_failed: Signal<bool>,
    hub_path: Signal<String>,
    hub_object: Value,
    selection: Signal<std::collections::HashSet<usize>>,
    items: Vec<GridItem>,
    settings: Signal<Value>,
) -> Element {
    let mut panel_open = use_signal(|| false);
    let mut open_bin = use_signal(|| None::<String>);
    let error_note = use_signal(String::new);
    let mut anchor = use_signal(|| (0.0f64, 0.0f64));
    let open_now = *panel_open.read();
    let open_id_now = open_bin.read().clone();
    let load_failed_now = *bins_load_failed.read();
    let note_now = error_note.read().clone();
    let note_display = if !note_now.is_empty() {
        note_now
    } else if load_failed_now {
        "bins.json を読み込めなかったため保存できません".to_string()
    } else {
        String::new()
    };

    rsx! {
        button {
            class: "btn",
            "aria-label": "Bins",
            onclick: move |e: MouseEvent| {
                if *panel_open.read() {
                    panel_open.set(false);
                    open_bin.set(None);
                    return;
                }
                let point = (e.client_coordinates().x, e.client_coordinates().y);
                // Keyboard activation reports (0, 0): fall back to the
                // focused button's origin so the panel opens under it.
                let pointer = if point.0 == 0.0 && point.1 == 0.0 {
                    None
                } else {
                    Some(point)
                };
                spawn(async move {
                    let (x, y) = clamped_menu_origin(pointer).await;
                    anchor.set((x, y + 24.0));
                    panel_open.set(true);
                });
            },
            "Bins"
        }
        if open_now {
            {
                let file = bins.read().clone();
                let (anchor_x, anchor_y) = *anchor.read();
                let mut backdrop_close = panel_open;
                let mut backdrop_detail = open_bin;
                let mut esc_close = panel_open;
                let mut esc_detail = open_bin;
                // Detail only while the open id still names a bin: a
                // deleted or hand-edited file falls back to the tree.
                let detail_id = open_id_now
                    .clone()
                    .filter(|id| file.bins.iter().any(|bin| &bin.id == id));
                rsx! {
                    div {
                        style: "position: fixed; inset: 0; z-index: 40;",
                        onclick: move |_| {
                            backdrop_close.set(false);
                            backdrop_detail.set(None);
                        },
                    }
                    div {
                        class: "playlist-panel popover",
                        style: "position: fixed; left: {anchor_x}px; top: {anchor_y}px; z-index: 50;",
                        tabindex: "0",
                        autofocus: true,
                        onclick: move |e: MouseEvent| e.stop_propagation(),
                        onkeydown: move |e: KeyboardEvent| {
                            if e.key() == Key::Escape {
                                e.stop_propagation();
                                esc_close.set(false);
                                esc_detail.set(None);
                            }
                        },
                        if let Some(id) = detail_id {
                            BinDetail {
                                key: "{id}",
                                bin_id: id,
                                bins,
                                bins_load_failed,
                                error_note,
                                open_bin,
                                hub_path,
                                hub_object: hub_object.clone(),
                                selection,
                                items: items.clone(),
                                settings,
                            }
                        } else {
                            div { class: "playlist-header", "Bins" }
                            if file.bins.is_empty() {
                                p { class: "playlist-empty", "まだ Bin がありません" }
                            }
                            for (index, depth) in depth_first(&file.bins) {
                                {
                                    let row = file.bins[index].clone();
                                    rsx! {
                                        BinTreeRow {
                                            key: "{row.id}",
                                            bin: row,
                                            depth,
                                            bins,
                                            bins_load_failed,
                                            error_note,
                                            open_bin,
                                        }
                                    }
                                }
                            }
                            if !note_display.is_empty() {
                                p { class: "playlist-empty", "{note_display}" }
                            }
                            div { class: "playlist-create",
                                button {
                                    class: "btn",
                                    "aria-label": "新しいBin",
                                    onclick: move |_| {
                                        apply_bins_change(
                                            |file| {
                                                let existing: Vec<String> = file
                                                    .bins
                                                    .iter()
                                                    .map(|bin| bin.name.clone())
                                                    .collect();
                                                let existing_refs: Vec<&str> =
                                                    existing.iter().map(String::as_str).collect();
                                                let name = tree_unique_name("", &existing_refs);
                                                let id = new_tree_bin_id(&file.bins);
                                                file.bins.push(Bin {
                                                    id,
                                                    name,
                                                    parent_id: None,
                                                    items: Vec::new(),
                                                });
                                            },
                                            bins,
                                            load_failed_now,
                                            error_note,
                                        );
                                    },
                                    "＋ 新しいBin"
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// One bin row in the tree: indented by depth, with the name (opens the
/// bin), add-child, inline rename, parent move (cycle-checked through
/// `can_set_parent`) and the subtree delete confirmation.
#[component]
fn BinTreeRow(
    bin: Bin,
    depth: usize,
    bins: Signal<BinsFile>,
    bins_load_failed: Signal<bool>,
    error_note: Signal<String>,
    open_bin: Signal<Option<String>>,
) -> Element {
    let load_failed = *bins_load_failed.read();
    let mut renaming = use_signal(|| false);
    let mut draft = use_signal(|| bin.name.clone());
    let moving = use_signal(|| false);
    let confirming_delete = use_signal(|| false);

    let id = bin.id.clone();
    let name = bin.name.clone();
    let parent_now = bin.parent_id.clone();
    let item_count = bin.items.len();
    let renaming_now = *renaming.read();
    let draft_now = draft.read().clone();
    let moving_now = *moving.read();
    let confirming_now = *confirming_delete.read();
    let indent = depth * 12;
    let file_now = bins.read().clone();
    let (descendants, subtree_items) = bin_subtree_totals(&file_now.bins, &id);
    let parent_options: Vec<(String, String)> = file_now
        .bins
        .iter()
        .filter(|candidate| can_set_parent(&file_now.bins, &id, Some(candidate.id.as_str())))
        .map(|candidate| (candidate.id.clone(), candidate.name.clone()))
        .collect();
    let confirm_text = bin_delete_confirm(&name, descendants, subtree_items);

    let mut open_row = open_bin;
    let open_row_id = id.clone();
    let add_child = bins;
    let add_child_note = error_note;
    let add_child_id = id.clone();
    let mut cancel_rename = renaming;
    let mut rename_enter = renaming;
    let rename_enter_bins = bins;
    let rename_enter_note = error_note;
    let rename_enter_id = id.clone();
    let mut rename_ok = renaming;
    let rename_ok_bins = bins;
    let rename_ok_note = error_note;
    let rename_ok_id = id.clone();
    let mut open_move = moving;
    let mut close_move = moving;
    let move_bins = bins;
    let move_note = error_note;
    let move_id = id.clone();
    let mut open_confirm = confirming_delete;
    let mut cancel_backdrop = confirming_delete;
    let mut cancel_button = confirming_delete;
    let mut esc_confirm = confirming_delete;
    let mut close_confirm = confirming_delete;
    let delete_bins = bins;
    let delete_note = error_note;
    let delete_id = id.clone();
    let mut close_open_after_delete = open_bin;

    rsx! {
        div {
            class: "playlist-row",
            style: "margin-left: {indent}px;",
            if renaming_now {
                input {
                    class: "field",
                    style: "flex: 1; min-width: 0;",
                    "aria-label": "Bin名",
                    value: "{draft_now}",
                    autofocus: true,
                    oninput: move |e: FormEvent| draft.set(e.value()),
                    onkeydown: move |e: KeyboardEvent| {
                        match e.key() {
                            Key::Enter => {
                                e.prevent_default();
                                let wanted = draft.read().clone();
                                commit_bin_rename(
                                    &rename_enter_id,
                                    &wanted,
                                    rename_enter_bins,
                                    load_failed,
                                    rename_enter_note,
                                );
                                rename_enter.set(false);
                            }
                            Key::Escape => {
                                e.stop_propagation();
                                cancel_rename.set(false);
                            }
                            _ => {}
                        }
                    },
                }
                button {
                    class: "btn btn-icon",
                    title: "決定",
                    "aria-label": "決定",
                    onclick: move |_| {
                        let wanted = draft.read().clone();
                        commit_bin_rename(
                            &rename_ok_id,
                            &wanted,
                            rename_ok_bins,
                            load_failed,
                            rename_ok_note,
                        );
                        rename_ok.set(false);
                    },
                    "✓"
                }
            } else if moving_now {
                select {
                    class: "field",
                    style: "flex: 1; min-width: 0;",
                    "aria-label": "移動先の親Bin",
                    onchange: move |e: FormEvent| {
                        let value = e.value();
                        let next = if value.is_empty() { None } else { Some(value) };
                        apply_bins_change(
                            |file| {
                                if can_set_parent(&file.bins, &move_id, next.as_deref()) {
                                    if let Some(target) =
                                        file.bins.iter_mut().find(|other| other.id == move_id)
                                    {
                                        target.parent_id = next.clone();
                                    }
                                }
                            },
                            move_bins,
                            load_failed,
                            move_note,
                        );
                        close_move.set(false);
                    },
                    option { value: "", selected: parent_now.is_none(), "（ルート）" }
                    for (candidate_id, candidate_name) in parent_options {
                        option {
                            value: "{candidate_id}",
                            selected: parent_now.as_deref() == Some(candidate_id.as_str()),
                            "{candidate_name}"
                        }
                    }
                }
                button {
                    class: "btn btn-icon",
                    title: "移動をやめる",
                    "aria-label": "移動をやめる",
                    onclick: move |_| open_move.set(false),
                    "✕"
                }
            } else {
                button {
                    class: "btn playlist-name",
                    style: "justify-content: flex-start; text-align: left;",
                    title: "Bin を開く",
                    onclick: move |_| open_row.set(Some(open_row_id.clone())),
                    "{name}"
                }
                span { class: "meta", "{item_count}" }
                button {
                    class: "btn btn-icon",
                    title: "子Binを追加",
                    "aria-label": "子Binを追加",
                    onclick: move |_| {
                        apply_bins_change(
                            |file| {
                                let existing: Vec<String> = file
                                    .bins
                                    .iter()
                                    .map(|bin| bin.name.clone())
                                    .collect();
                                let existing_refs: Vec<&str> =
                                    existing.iter().map(String::as_str).collect();
                                let name = tree_unique_name("", &existing_refs);
                                let id = new_tree_bin_id(&file.bins);
                                file.bins.push(Bin {
                                    id,
                                    name,
                                    parent_id: Some(add_child_id.clone()),
                                    items: Vec::new(),
                                });
                            },
                            add_child,
                            load_failed,
                            add_child_note,
                        );
                    },
                    "＋"
                }
                button {
                    class: "btn btn-icon",
                    title: "名前を変更",
                    "aria-label": "名前を変更",
                    onclick: move |_| {
                        draft.set(name.clone());
                        renaming.set(true);
                    },
                    "✎"
                }
                button {
                    class: "btn btn-icon",
                    title: "親Binを変更",
                    "aria-label": "親Binを変更",
                    onclick: move |_| open_move.set(true),
                    "⇄"
                }
                button {
                    class: "btn btn-icon btn-danger",
                    title: "削除",
                    "aria-label": "削除",
                    onclick: move |_| open_confirm.set(true),
                    "🗑"
                }
            }
        }
        if confirming_now {
            div {
                style: "position: fixed; inset: 0; z-index: 70; background: rgba(0,0,0,0.45); display: flex; align-items: center; justify-content: center;",
                onclick: move |_| cancel_backdrop.set(false),
                div {
                    class: "popover",
                    role: "dialog",
                    "aria-modal": "true",
                    "aria-label": "Binを削除",
                    tabindex: "0",
                    autofocus: true,
                    style: "width: min(460px, calc(100vw - 48px)); box-shadow: var(--shadow-2);",
                    onclick: move |e: MouseEvent| e.stop_propagation(),
                    onkeydown: move |e: KeyboardEvent| {
                        if e.key() == Key::Escape {
                            e.stop_propagation();
                            esc_confirm.set(false);
                        }
                    },
                    h2 { style: "margin-top: 0;", "Binを削除" }
                    p { "{confirm_text}" }
                    div {
                        style: "display: flex; gap: 8px; justify-content: flex-end; margin-top: var(--sp-4);",
                        button {
                            class: "btn",
                            onclick: move |_| cancel_button.set(false),
                            "キャンセル"
                        }
                        button {
                            class: "btn btn-danger",
                            onclick: move |_| {
                                let doomed = subtree_ids(&bins.read().bins, &delete_id);
                                if close_open_after_delete
                                    .read()
                                    .as_deref()
                                    .is_some_and(|current| doomed.iter().any(|id| id == current))
                                {
                                    close_open_after_delete.set(None);
                                }
                                apply_bins_change(
                                    |file| {
                                        let doomed = subtree_ids(&file.bins, &delete_id);
                                        file.bins
                                            .retain(|other| !doomed.iter().any(|id| id == &other.id));
                                    },
                                    delete_bins,
                                    load_failed,
                                    delete_note,
                                );
                                close_confirm.set(false);
                            },
                            "削除"
                        }
                    }
                }
            }
        }
    }
}

/// One bin's detail inside the panel: back row, name, ▶ (whole bin) and
/// the item rows. 「選択中の動画を追加」 snapshots the gallery's current
/// multi-selection into the bin; with no selection it does nothing.
#[component]
fn BinDetail(
    bin_id: String,
    bins: Signal<BinsFile>,
    bins_load_failed: Signal<bool>,
    error_note: Signal<String>,
    open_bin: Signal<Option<String>>,
    hub_path: Signal<String>,
    hub_object: Value,
    selection: Signal<std::collections::HashSet<usize>>,
    items: Vec<GridItem>,
    settings: Signal<Value>,
) -> Element {
    let load_failed = *bins_load_failed.read();
    let bin_now = bins
        .read()
        .bins
        .iter()
        .find(|bin| bin.id == bin_id)
        .cloned();
    let name = bin_now
        .as_ref()
        .map(|bin| bin.name.clone())
        .unwrap_or_default();
    let bin_items = bin_now
        .as_ref()
        .map(|bin| bin.items.clone())
        .unwrap_or_default();
    let playable = playable_video_count(&bin_items);
    let note = error_note.read().clone();

    let mut back = open_bin;
    let play_bin = bin_now.clone();
    let play_settings = settings;
    let mut play_note = error_note;
    let add_bins = bins;
    let add_note = error_note;
    let add_id = bin_id.clone();
    let add_hub_path = hub_path;
    let add_hub_object = hub_object;
    let add_selection = selection;
    let add_items = items;

    rsx! {
        div { class: "playlist-detail-header",
            button {
                class: "btn",
                title: "一覧へ戻る",
                "aria-label": "一覧へ戻る",
                onclick: move |_| back.set(None),
                "‹ 一覧へ"
            }
            span { class: "playlist-detail-name", "{name}" }
            button {
                class: "btn btn-icon",
                title: "再生",
                "aria-label": "再生",
                disabled: playable == 0,
                onclick: move |_| {
                    let Some(bin) = play_bin.clone() else { return };
                    // Same playback path as the playlist detail ▶: hand the
                    // bin's items over as a playlist.
                    let playlist = Playlist {
                        id: bin.id,
                        name: bin.name,
                        pinned: false,
                        items: bin.items,
                    };
                    let settings_now = play_settings.read().clone();
                    match crate::app::play_playlist(&playlist, &settings_now) {
                        Ok(None) => play_note.set(String::new()),
                        Ok(Some(note)) => play_note.set(note),
                        Err(error) => play_note.set(error),
                    }
                },
                "▶"
            }
        }
        button {
            class: "btn",
            style: "margin-bottom: 8px;",
            title: "ギャラリーで選択中のアイテムをこの Bin に追加",
            onclick: move |_| {
                let selected = add_selection.read().clone();
                if selected.is_empty() {
                    return;
                }
                let hub_path_now = add_hub_path.read().clone();
                let snapshots = playlist_items_from_selection(
                    &add_items,
                    &selected,
                    &hub_path_now,
                    &add_hub_object,
                    unix_now(),
                );
                if snapshots.is_empty() {
                    return;
                }
                apply_bins_change(
                    |file| {
                        if let Some(target) =
                            file.bins.iter_mut().find(|bin| bin.id == add_id)
                        {
                            for snapshot in snapshots {
                                if !contains_path(&target.items, &snapshot.path) {
                                    target.items.push(snapshot);
                                }
                            }
                        }
                    },
                    add_bins,
                    load_failed,
                    add_note,
                );
            },
            "選択中の動画を追加"
        }
        if !note.is_empty() {
            p { class: "playlist-note", "{note}" }
        }
        if bin_now.is_none() {
            p { class: "playlist-empty", "Binが見つかりません" }
        }
        for item in bin_items {
            BinItemRow {
                key: "{item.path}",
                bin_id: bin_id.clone(),
                item,
                bins,
                bins_load_failed,
                error_note,
                settings,
            }
        }
    }
}

/// One item row in a bin: launch the stored path, remove it from the bin,
/// and show the source hub / missing note. Media files are never touched.
#[component]
fn BinItemRow(
    bin_id: String,
    item: PlaylistItem,
    bins: Signal<BinsFile>,
    bins_load_failed: Signal<bool>,
    error_note: Signal<String>,
    settings: Signal<Value>,
) -> Element {
    let load_failed = *bins_load_failed.read();
    let missing = !Path::new(&item.path).exists();
    let title = item.title.clone();
    let hub_name = hub_display_name(&item.hub_path);
    let is_photo = item.kind == "photo";
    let path = item.path.clone();

    let launch_settings = settings;
    let launch_item = item.clone();
    let mut launch_note = error_note;
    let remove_id = bin_id;
    let remove_path = path;
    let remove_bins = bins;
    let remove_note = error_note;

    rsx! {
        div {
            class: if missing { "playlist-item-row is-missing" } else { "playlist-item-row" },
            onclick: move |_| {
                let settings_now = launch_settings.read().clone();
                match crate::app::launch_playlist_item(&launch_item, &settings_now) {
                    Ok(()) => launch_note.set(String::new()),
                    Err(error) => launch_note.set(error),
                }
            },
            span { class: "playlist-thumb thumb-sm", "aria-hidden": "true",
                if is_photo { "🖼" } else { "▶" }
            }
            div { class: "playlist-item-text",
                span { class: "playlist-item-title", title: "{title}", "{title}" }
                span { class: "playlist-item-hub meta",
                    "{hub_name}"
                    if missing {
                        span { class: "playlist-missing", " ・見つかりません" }
                    }
                }
            }
            button {
                class: "btn btn-icon",
                title: "Bin から外す",
                "aria-label": "Bin から外す",
                onclick: move |e: MouseEvent| {
                    e.stop_propagation();
                    apply_bins_change(
                        |file| {
                            if let Some(target) =
                                file.bins.iter_mut().find(|bin| bin.id == remove_id)
                            {
                                if let Some(index) =
                                    playlist_item_index(&target.items, &remove_path)
                                {
                                    target.items.remove(index);
                                }
                            }
                        },
                        remove_bins,
                        load_failed,
                        remove_note,
                    );
                },
                "✕"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_hub() -> Value {
        json!({
            "hubName": "demo",
            "inputDirs": {
                "0": { "path": "C:\\videos\\main", "watch": false },
                "1": { "path": "D:\\clips", "watch": false }
            },
            "images": [
                {
                    "hash": "abc123", "fileName": "Jeremy Song.mp4",
                    "cleanName": "Jeremy Song", "partialPath": "/music/",
                    "inputSource": 0, "duration": 180.0, "screens": 5,
                    "width": 1920, "height": 1080, "stars": 0.5,
                    "timesPlayed": 3, "fileSize": 52518988, "lastPlayed": 42,
                    "tags": ["music", "live"]
                },
                {
                    "hash": "gone00", "fileName": "Deleted.mp4",
                    "cleanName": "Deleted", "deleted": true
                },
                { "fileName": "NoHash.mp4", "cleanName": "No Hash" },
                {
                    "hash": "def456", "fileName": "Second.mkv",
                    "cleanName": "Second Video", "partialPath": "sub",
                    "inputSource": "1", "duration": 65.0
                }
            ]
        })
    }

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
    fn file_notes_slash_shortcut_uses_partial_path_prefix() {
        // Task 2 invocation-level shortcut: a first token starting
        // with '/' makes even file/notes sets test partialPath.
        let items = map_images(&sample_hub());
        let first = &items[0]; // partialPath "/music/"
        let second = &items[1]; // partialPath "sub"
        assert!(file_notes_token_matches(
            first,
            &first.file_name,
            &["/music".to_string()],
            TokenMode::Union
        ));
        assert!(!file_notes_token_matches(
            first,
            &first.file_name,
            &["/Music".to_string()],
            TokenMode::Union
        ));
        assert!(!file_notes_token_matches(
            second,
            &second.file_name,
            &["/music".to_string()],
            TokenMode::Union
        ));
        // Non-slash tokens keep the haystack substring rule.
        assert!(file_notes_token_matches(
            second,
            &second.file_name,
            &["second".to_string()],
            TokenMode::Union
        ));
        assert!(file_notes_token_matches(
            first,
            &first.notes,
            &[],
            TokenMode::Intersection
        ));
    }

    #[test]
    fn range_bound_format_and_parse_roundtrip_with_infinity() {
        // Infinity renders empty (the ∞ placeholder); finite
        // bounds render plainly.
        assert_eq!(format_bound(f64::INFINITY), "");
        assert_eq!(format_bound(f64::NEG_INFINITY), "");
        assert_eq!(format_bound(0.0), "0");
        assert_eq!(format_bound(-1.0), "-1");
        assert_eq!(format_bound(0.5), "0.5");
        assert_eq!(format_bound(9000.0), "9000");
        // Clearing restores the empty-default: ∞ on the right,
        // 0 / -1 on the left (ruling (d)).
        assert_eq!(parse_bound("", f64::INFINITY), Some(f64::INFINITY));
        assert_eq!(parse_bound("  ", 0.0), Some(0.0));
        assert_eq!(parse_bound("", -1.0), Some(-1.0));
        // Finite edits parse (incl. decimals); junk is rejected.
        assert_eq!(parse_bound("42", 0.0), Some(42.0));
        assert_eq!(parse_bound("0.5", 0.0), Some(0.5));
        assert_eq!(parse_bound("-1", 0.0), Some(-1.0));
        assert_eq!(parse_bound("abc", 0.0), None);
        assert_eq!(parse_bound("NaN", 0.0), None);
        // Roundtrip: format then parse is identity for finite
        // bounds, and the empty ∞ rendering parses back to ∞.
        for value in [0.0, -1.0, 0.5, 123.25] {
            assert_eq!(parse_bound(&format_bound(value), 0.0), Some(value));
        }
        assert_eq!(
            parse_bound(&format_bound(f64::INFINITY), f64::INFINITY),
            Some(f64::INFINITY)
        );
    }

    #[test]
    fn regex_compile_helpers_gate_empty_and_invalid() {
        assert!(compile_regex_pattern("").is_none());
        assert!(!regex_pattern_is_invalid(""));
        assert!(compile_regex_pattern("song").is_some());
        assert!(!regex_pattern_is_invalid("song"));
        assert!(compile_regex_pattern("([unclosed").is_none());
        assert!(regex_pattern_is_invalid("([unclosed"));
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
    fn full_path_joins_input_dir_partial_and_file() {
        let hub = sample_hub();
        let items = map_images(&hub);
        let path = full_path_for(&hub, &items[0]).expect("path");
        assert_eq!(
            path,
            PathBuf::from("C:\\videos\\main").join("music").join("Jeremy Song.mp4")
        );
        let path2 = full_path_for(&hub, &items[1]).expect("path2");
        assert_eq!(
            path2,
            PathBuf::from("D:\\clips").join("sub").join("Second.mkv")
        );
        // Unknown source -> None.
        let mut orphan = items[0].clone();
        orphan.input_source = 99;
        assert!(full_path_for(&hub, &orphan).is_none());
    }

    #[test]
    fn duration_formatter() {
        assert_eq!(format_duration(0.0), "0:00");
        assert_eq!(format_duration(-5.0), "0:00");
        assert_eq!(format_duration(65.0), "1:05");
        assert_eq!(format_duration(180.0), "3:00");
        assert_eq!(format_duration(3661.0), "1:01:01");
        assert_eq!(format_duration(59.6), "1:00");
    }

    #[test]
    fn file_size_formatter() {
        assert_eq!(format_file_size(0), "0 B");
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(1024), "1.0 KiB");
        assert_eq!(format_file_size(52518988), "50.1 MiB");
        assert_eq!(format_file_size(3 * 1024 * 1024 * 1024), "3.0 GiB");
    }

    #[test]
    fn search_predicate_case_insensitive_over_three_fields() {
        let items = map_images(&sample_hub());
        let first = &items[0];
        assert!(matches_search(first, ""));
        assert!(matches_search(first, "jeremy"));
        assert!(matches_search(first, "SONG.MP4"));
        assert!(matches_search(first, "/MUSIC/"));
        assert!(!matches_search(first, "second"));
        assert!(matches_search(&items[1], "second video"));
    }

    #[test]
    fn search_predicate_includes_manual_tags() {
        let items = map_images(&sample_hub());
        let first = &items[0]; // tags: ["music", "live"]
        // Tag-only terms (absent from name/file/path) match,
        // case-insensitive substring over manual tags.
        assert!(matches_search(first, "LIVE"));
        assert!(matches_search(first, "liv"));
        assert!(matches_search(first, "usic"));
        assert!(!matches_search(first, "jazz"));
        // Item without tags is unaffected.
        assert!(!matches_search(&items[1], "live"));
    }

    #[test]
    fn person_filter_predicate_true_false_cases() {
        let persons = persons_from_payload(&json!({
            "index": { "persons": [
                { "personId": "p000001", "name": "Alice", "videoHashes": ["abc123"] },
                { "personId": "p000002", "name": "", "videoHashes": ["def456", "ghi789"] }
            ]},
            "modelMismatch": false
        }));
        assert_eq!(persons.len(), 2);
        // No filter -> everything matches.
        assert!(matches_person_filter("abc123", "", &persons));
        assert!(matches_person_filter("anything", "", &persons));
        // Filtered: only hashes of the selected person match.
        assert!(matches_person_filter("abc123", "p000001", &persons));
        assert!(!matches_person_filter("def456", "p000001", &persons));
        assert!(matches_person_filter("ghi789", "p000002", &persons));
        assert!(!matches_person_filter("abc123", "p000002", &persons));
        // Unknown person id -> nothing matches.
        assert!(!matches_person_filter("abc123", "p999999", &persons));
        // No persons at all: empty filter matches, active filter doesn't.
        assert!(matches_person_filter("abc123", "", &[]));
        assert!(!matches_person_filter("abc123", "p000001", &[]));
    }

    #[test]
    fn tag_filter_pipeline_applies_all_sets_over_source_gated_display() {
        let items = map_images(&sample_hub());
        let first = &items[0]; // manual ["music", "live"], clean "Jeremy Song", path "/music/"
        let colors = Value::Null;
        let none: Vec<String> = Vec::new();
        // Empty sets pass with every source arrangement.
        assert!(matches_tag_filters_for_item(first, true, true, true, &colors, &none, &none, &none));
        assert!(matches_tag_filters_for_item(first, false, false, false, &colors, &none, &none, &none));
        // Intersection on a manual tag matches only while manualTags is on.
        let music = vec!["music".to_string()];
        assert!(matches_tag_filters_for_item(first, true, false, false, &colors, &none, &music, &none));
        assert!(!matches_tag_filters_for_item(first, false, true, false, &colors, &none, &music, &none));
        // ...but the folder source also yields "music" (partialPath "/music/").
        assert!(matches_tag_filters_for_item(first, false, false, true, &colors, &none, &music, &none));
        // Union over an auto-file token ("song" from cleanName).
        let union = vec!["nope".to_string(), "song".to_string()];
        assert!(matches_tag_filters_for_item(first, false, true, false, &colors, &union, &none, &none));
        assert!(!matches_tag_filters_for_item(first, false, false, false, &colors, &union, &none, &none));
        // Exclusion on a present manual tag hides the item; an absent one keeps it.
        let live = vec!["live".to_string()];
        assert!(!matches_tag_filters_for_item(first, true, true, true, &colors, &none, &none, &live));
        let jazz = vec!["jazz".to_string()];
        assert!(matches_tag_filters_for_item(first, true, true, true, &colors, &none, &none, &jazz));
        // All three sets AND-ed: union pass + intersection pass + exclusion pass.
        assert!(matches_tag_filters_for_item(first, true, true, false, &colors, &union, &live, &jazz));
        assert!(!matches_tag_filters_for_item(first, true, true, false, &colors, &union, &live, &music));
    }

    #[test]
    fn filter_tokens_add_trim_dedupe_pop_last() {
        let mut set: Vec<String> = Vec::new();
        assert!(add_filter_token(&mut set, "  rock "));
        assert_eq!(set, vec!["rock".to_string()]);
        // Exact-case duplicate and empty-after-trim are rejected unchanged.
        assert!(!add_filter_token(&mut set, "rock"));
        assert!(!add_filter_token(&mut set, "   "));
        assert!(!add_filter_token(&mut set, ""));
        assert_eq!(set, vec!["rock".to_string()]);
        assert!(add_filter_token(&mut set, "Rock")); // different case is a different token
        assert!(add_filter_token(&mut set, "roll"));
        assert_eq!(
            set,
            vec!["rock".to_string(), "Rock".to_string(), "roll".to_string()]
        );
        // Backspace-pop removes from the end, then reports empty.
        assert!(pop_last_filter_token(&mut set));
        assert_eq!(set, vec!["rock".to_string(), "Rock".to_string()]);
        assert!(pop_last_filter_token(&mut set));
        assert!(pop_last_filter_token(&mut set));
        assert!(!pop_last_filter_token(&mut set));
        assert!(set.is_empty());
    }

    #[test]
    fn range_indices_spans_visible_order_in_both_directions() {
        let visible = vec![10, 30, 20, 40];
        assert_eq!(range_indices(1, 3, &visible), vec![30, 20, 40]);
        assert_eq!(range_indices(3, 1, &visible), vec![30, 20, 40]);
        assert_eq!(range_indices(1, 1, &visible), vec![30]);
        assert!(range_indices(99, 1, &visible).is_empty()); // anchor not visible
    }

    #[test]
    fn clamp_menu_pos_flips_near_edges() {
        assert_eq!(clamp_menu_pos(10.0, 10.0, 1000.0, 800.0), (10.0, 10.0));
        assert_eq!(clamp_menu_pos(990.0, 790.0, 1000.0, 800.0), (700.0, 380.0)); // 300x420 menu
        assert_eq!(clamp_menu_pos(-5.0, -5.0, 1000.0, 800.0), (0.0, 0.0));
    }

    #[test]
    fn menu_targets_uses_the_selection_when_target_is_inside() {
        let sel: std::collections::HashSet<usize> = [2, 0, 5].into();
        assert_eq!(menu_targets(2, &sel), vec![0, 2, 5]);
        assert_eq!(menu_targets(7, &sel), vec![7]);
        assert_eq!(favorite_next(true), 0.5);
        assert_eq!(favorite_next(false), 5.5);
    }

    #[test]
    fn mark_deleted_flags_without_shifting_indices() {
        let mut hub = serde_json::json!({ "images": [ {"fileName": "a.mp4"}, {"fileName": "b.mp4"} ] });
        assert!(mark_deleted(&mut hub, 1));
        assert_eq!(hub["images"][0]["fileName"], "a.mp4"); // index 0 unchanged
        assert_eq!(hub["images"][1]["deleted"], true);
        assert!(!mark_deleted(&mut hub, 9)); // out of range
    }

    #[test]
    fn hidden_target_count_warns_about_filtered_out_selection() {
        let visible = vec![0, 2];
        assert_eq!(hidden_target_count(&[0, 2], &visible), 0);
        assert_eq!(hidden_target_count(&[0, 1, 2, 5], &visible), 2);
        assert_eq!(hidden_target_count(&[], &visible), 0);
    }

    #[test]
    fn tag_state_checked_mixed_unchecked() {
        let a = vec![vec!["x".to_string(), "y".to_string()]];
        let b = vec![vec!["x".to_string()], vec!["x".to_string(), "z".to_string()]];
        assert_eq!(tag_state(&a, "x"), TagState::Checked);
        assert_eq!(tag_state(&a, "q"), TagState::Unchecked);
        assert_eq!(tag_state(&b, "z"), TagState::Mixed);
        assert_eq!(tag_state(&b, "x"), TagState::Checked);
    }

    #[test]
    fn indices_with_tag_keeps_only_tagged_selected_items() {
        let tags = vec![
            vec!["x".to_string(), "y".to_string()],
            vec!["y".to_string()],
            vec!["z".to_string()],
        ];
        assert_eq!(indices_with_tag(&[5, 6, 7], &tags, "y"), vec![5, 6]);
        assert_eq!(indices_with_tag(&[5, 6, 7], &tags, "z"), vec![7]);
        assert!(indices_with_tag(&[5, 6, 7], &tags, "q").is_empty());
        // Rows shorter than the index list are skipped, never mismatched.
        assert_eq!(indices_with_tag(&[5, 6, 7], &tags[..1], "x"), vec![5]);
    }

    #[test]
    fn batch_selection_toggles_by_hub_index() {
        let mut selection = std::collections::HashSet::new();
        toggle_index_selection(&mut selection, 3);
        toggle_index_selection(&mut selection, 7);
        assert!(selection.contains(&3));
        assert!(selection.contains(&7));
        assert_eq!(selection.len(), 2);
        // Second toggle on the same index removes only that index.
        toggle_index_selection(&mut selection, 3);
        assert!(!selection.contains(&3));
        assert!(selection.contains(&7));
        toggle_index_selection(&mut selection, 3);
        assert!(selection.contains(&3));
    }

    #[test]
    fn visible_range_matches_spike() {
        assert_eq!(visible_range(5000, 10, 5, 4), (40, 60));
        assert_eq!(visible_range(5000, 1249, 5, 4), (4996, 5000));
        assert_eq!(visible_range(0, 0, 5, 4), (0, 0));
        assert_eq!(visible_range(3, 9, 5, 4), (3, 3));
        assert_eq!(visible_range(10, 0, 5, 0), (0, 5)); // columns clamp to 1
    }

    #[test]
    fn grid_columns_follow_the_available_width() {
        assert_eq!(grid_columns_for(960.0, 240.0), 4);
        assert_eq!(grid_columns_for(480.0, 240.0), 2);
        assert_eq!(grid_columns_for(100.0, 240.0), 1);
        // Floor division: one pixel short loses a column, exactly
        // one full tile keeps it.
        assert_eq!(grid_columns_for(959.0, 240.0), 3);
        assert_eq!(grid_columns_for(1200.0, 240.0), 5);
        // No measurement yet / degenerate inputs: one column.
        assert_eq!(grid_columns_for(0.0, 240.0), 1);
        assert_eq!(grid_columns_for(f64::NAN, 240.0), 1);
        assert_eq!(grid_columns_for(960.0, 0.0), 1);
    }

    #[test]
    fn visible_rows_follow_the_available_height() {
        assert_eq!(visible_rows_for(840.0, 168), 5);
        assert_eq!(visible_rows_for(100.0, 168), 1);
        // Partial rows do not count.
        assert_eq!(visible_rows_for(167.0, 168), 1);
        assert_eq!(visible_rows_for(335.0, 168), 1);
        assert_eq!(visible_rows_for(336.0, 168), 2);
        // No measurement yet / degenerate inputs: one row.
        assert_eq!(visible_rows_for(0.0, 168), 1);
        assert_eq!(visible_rows_for(f64::NAN, 168), 1);
        assert_eq!(visible_rows_for(840.0, 0), 1);
    }

    #[test]
    fn grid_viewport_height_keeps_at_least_one_row() {
        // Below one row the scroller stays one row tall (the page
        // scrolls instead); at or above it the measurement wins.
        assert_eq!(grid_viewport_height(0.0, 168), 168.0);
        assert_eq!(grid_viewport_height(38.2, 168), 168.0);
        assert_eq!(grid_viewport_height(167.9, 168), 168.0);
        assert_eq!(grid_viewport_height(168.0, 168), 168.0);
        assert_eq!(grid_viewport_height(328.0, 168), 328.0);
        assert_eq!(grid_viewport_height(-5.0, 168), 168.0);
        assert_eq!(grid_viewport_height(f64::NAN, 168), 168.0);
        // A zero row height still yields a positive box.
        assert_eq!(grid_viewport_height(0.0, 0), 1.0);
    }

    #[test]
    fn grid_window_geometry_is_exact_for_every_column_count() {
        // The tile grid, spacer and window all read ONE column count
        // derived from the measured width. Walk widths covering every
        // column count 1..=8 and pin the invariants the virtualizer
        // relies on.
        let row_h = GRID_ROW_H;
        let total = 53usize;
        let widths = [
            240.0, 480.0, 720.0, 960.0, 1200.0, 1440.0, 1680.0, 1920.0,
        ];
        let mut seen = Vec::new();
        for avail_w in widths {
            let columns = grid_columns_for(avail_w, TILE_W);
            seen.push(columns);
            let total_rows = total.div_ceil(columns);
            let spacer_h = total_rows * row_h;
            for first in 0..total_rows {
                // Window top is a row offset inside the spacer, and
                // the window starts at exactly that row's first item.
                let top = first * row_h;
                assert!(top < spacer_h);
                let (start, end) = visible_range(total, first, VISIBLE_ROWS, columns);
                assert_eq!(start, (first * columns).min(total));
                assert!(start <= end && end <= total);
                // Scroll division inverts the window top.
                let scroll_top = top + row_h / 2;
                assert_eq!(scroll_top / row_h, first);
            }
            // At the scroll end the spacer bottom is exactly the last
            // row's bottom and the window reaches the last item.
            let last = total_rows - 1;
            assert_eq!(last * row_h + row_h, spacer_h);
            let (_, end) = visible_range(total, last, VISIBLE_ROWS, columns);
            assert_eq!(end, total);
        }
        // 240..=1920 in 240px steps covers every column count.
        assert_eq!(seen, (1..=8).collect::<Vec<_>>());

        // A measured viewport is rarely a multiple of row_h. With a
        // remainder, floor(viewport / row_h) rows starting at the
        // scroll-end row stop one row short of the last item; the
        // caller renders one overscan row to close that gap.
        let viewport_h = 5.0 * row_h as f64 + 40.0;
        let rows = visible_rows_for(viewport_h, row_h);
        assert_eq!(rows, 5);
        for avail_w in [240.0, 960.0, 1920.0] {
            let columns = grid_columns_for(avail_w, TILE_W);
            let total_rows = total.div_ceil(columns);
            let spacer_h = total_rows * row_h;
            let scroll_top = spacer_h as f64 - viewport_h;
            let first = ((scroll_top / row_h as f64) as usize).min(total_rows - 1);
            let (_, end) = visible_range(total, first, rows, columns);
            assert!(end < total, "columns={columns} first={first}");
            let (_, end) = visible_range(total, first, rows + 1, columns);
            assert_eq!(end, total, "columns={columns} first={first}");
        }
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
    fn folder_stage_active_only_thumbnail_files_and_clips_when_on() {
        assert!(folder_stage_active(true, ViewMode::Thumbnail));
        assert!(folder_stage_active(true, ViewMode::Files));
        assert!(folder_stage_active(true, ViewMode::Clips));
        assert!(!folder_stage_active(true, ViewMode::Filmstrip));
        assert!(!folder_stage_active(true, ViewMode::Details));
        assert!(!folder_stage_active(true, ViewMode::Details2));
        assert!(!folder_stage_active(false, ViewMode::Thumbnail));
        assert!(!folder_stage_active(false, ViewMode::Files));
        assert!(!folder_stage_active(false, ViewMode::Clips));
        assert!(!folder_stage_active(false, ViewMode::Filmstrip));
    }

    #[test]
    fn next_tile_width_steps_and_clamps() {
        // One step per press from the default.
        assert_eq!(next_tile_width(TILE_W, true), 280.0);
        assert_eq!(next_tile_width(TILE_W, false), 200.0);
        // Clamped at both ends, including a partial step.
        assert_eq!(next_tile_width(TILE_W_MAX, true), TILE_W_MAX);
        assert_eq!(next_tile_width(TILE_W_MIN, false), TILE_W_MIN);
        assert_eq!(next_tile_width(TILE_W_MAX - 10.0, true), TILE_W_MAX);
        assert_eq!(next_tile_width(TILE_W_MIN + 10.0, false), TILE_W_MIN);
        // Away from an edge the step is exact.
        assert_eq!(next_tile_width(TILE_W_MAX, false), TILE_W_MAX - TILE_W_STEP);
        assert_eq!(next_tile_width(TILE_W_MIN, true), TILE_W_MIN + TILE_W_STEP);
        // Non-finite current restarts from the default.
        assert_eq!(next_tile_width(f64::NAN, true), TILE_W + TILE_W_STEP);
        assert_eq!(next_tile_width(f64::INFINITY, false), TILE_W - TILE_W_STEP);
        assert_eq!(next_tile_width(f64::NEG_INFINITY, true), TILE_W + TILE_W_STEP);
    }

    #[test]
    fn grid_columns_for_scales_with_tile_width() {
        // Same viewport, narrower tiles -> more columns (zoom in),
        // wider tiles -> fewer (zoom out).
        assert_eq!(grid_columns_for(960.0, 160.0), 6);
        assert_eq!(grid_columns_for(960.0, 240.0), 4);
        assert_eq!(grid_columns_for(960.0, 480.0), 2);
        // A tile wider than the viewport still yields one column.
        assert_eq!(grid_columns_for(100.0, 480.0), 1);
    }

    #[test]
    fn thumbnail_image_width_tracks_zoom_and_compact() {
        // Default zoom matches the pre-zoom fixed 232px image.
        assert_eq!(thumbnail_image_width(TILE_W, false), 232.0);
        // Compact view drops the 4px padding per side.
        assert_eq!(thumbnail_image_width(TILE_W, true), 240.0);
        assert_eq!(thumbnail_image_width(320.0, false), 312.0);
        // Degenerate widths never yield a non-positive image.
        assert_eq!(thumbnail_image_width(4.0, false), 1.0);
    }

    #[test]
    fn thumbnail_row_height_defaults_to_the_pinned_row() {
        // Default density without tags reproduces the pinned row.
        assert_eq!(thumbnail_row_height(false, false), GRID_ROW_H);
        // Compact drops the padding and caption margin.
        assert_eq!(thumbnail_row_height(true, false), 156);
        // The tags line adds one caption line.
        assert_eq!(thumbnail_row_height(false, true), 187);
        assert_eq!(thumbnail_row_height(true, true), 175);
        // Monotone: compact is never taller, tags never shorter.
        assert!(thumbnail_row_height(true, false) < thumbnail_row_height(false, false));
        assert!(thumbnail_row_height(false, true) > thumbnail_row_height(false, false));
    }

    #[test]
    fn grid_geometry_per_mode() {
        // Thumbnail/Clips keep the tile grid; Filmstrip keeps its
        // tall single column; Files is a single column of short
        // 30px text rows (Angular 20px content + 5px×2 padding).
        assert_eq!(grid_geometry(ViewMode::Thumbnail), (GRID_COLUMNS, GRID_ROW_H));
        assert_eq!(grid_geometry(ViewMode::Clips), (GRID_COLUMNS, GRID_ROW_H));
        // Task 11 rescale (measured, 125% DPI; caption metric
        // re-measured in batch 3 Task 6): the tile is the 135px image
        // plus the 19.2px caption line (fs-sm 12px * line-height 1.6),
        // its 4px margin, 4px tile padding per side and the 1px border
        // = 168.2 CSS against the 168px row. The 0.2px line-box
        // overflow is subpixel rounding, not visible clipping (glyph
        // ink is inside; the tile clips at the padding box). The row is
        // locked to the next whole 8px step and the grid pins it with
        // `grid-auto-rows`, so spacer/offset math is exact at every row
        // count (no fractional text metric).
        assert_eq!(GRID_ROW_H, 168);
        assert_eq!(GRID_ROW_H % 8, 0);
        assert_eq!(grid_geometry(ViewMode::Filmstrip), (1, FILM_ROW_H));
        assert_eq!(grid_geometry(ViewMode::Files), (1, 30));
        // Details/Details2 (Slice 11, per-mode heights since the
        // fix wave): meta-editor rows, one column vs two, at
        // distinct fixed heights (half-width wrapping needs more).
        assert_eq!(grid_geometry(ViewMode::Details), (1, DETAILS_ROW_H));
        assert_eq!(grid_geometry(ViewMode::Details2), (2, DETAILS2_ROW_H));
        assert_eq!(DETAILS_ROW_H, 390);
        assert_eq!(DETAILS2_ROW_H, 440);
        assert!(DETAILS2_ROW_H > DETAILS_ROW_H);
    }

    #[test]
    fn full_constants_and_per_row_derivation() {
        // Gallery width is the brief's fixed 1000px (the shell has
        // no measured-width mechanism). Image height is the
        // Filmstrip row image height (140px in the Filmstrip
        // rendering), pad is Angular's exact +30 text allowance.
        assert_eq!(FULL_GALLERY_W, 1000.0);
        assert_eq!(FULL_IMG_H, 140.0);
        assert_eq!(FULL_ROW_PAD, 30.0);
        // floor(1000 / (140 * 16/9)) = floor(4.017...) = 4.
        assert_eq!(full_per_row(), 4);
        // The Full viewport mirrors the fixed modes' 5 visible rows
        // at the minimum (single strip row + pad) block height.
        assert_eq!(FULL_VIEWPORT_H, 850.0);
        assert_eq!(FULL_VIEWPORT_H, VISIBLE_ROWS as f64 * (FULL_IMG_H + FULL_ROW_PAD));
    }

    #[test]
    fn full_row_height_at_screen_edges() {
        // per_row = 4: screens 0/1/4 fit one strip row, 5..=8 two,
        // 9 three; height = rows * 140 + 30.
        assert_eq!(full_row_height(0), 170.0); // max(screens, 1)
        assert_eq!(full_row_height(1), 170.0); // photo screens = 1
        assert_eq!(full_row_height(4), 170.0); // exactly per_row
        assert_eq!(full_row_height(5), 310.0); // per_row + 1
        assert_eq!(full_row_height(8), 310.0);
        assert_eq!(full_row_height(9), 450.0);
        assert_eq!(full_row_height(100), 3530.0); // 25 rows
        assert_eq!(full_row_height(1000), 35030.0); // 250 rows
    }

    #[test]
    fn full_prefix_heights_start_at_zero_and_sum_heights() {
        // Prefix sums start at 0.0; prefix[i] is item i's top and
        // the last entry is the total spacer height.
        assert_eq!(full_prefix_heights(&[]), vec![0.0]);
        assert_eq!(full_prefix_heights(&[1]), vec![0.0, 170.0]);
        assert_eq!(full_prefix_heights(&[0, 1]), vec![0.0, 170.0, 340.0]);
        assert_eq!(
            full_prefix_heights(&[1, 5, 9]),
            vec![0.0, 170.0, 480.0, 930.0]
        );
        assert_eq!(
            full_prefix_heights(&[4, 4, 4]),
            vec![0.0, 170.0, 340.0, 510.0]
        );
    }

    #[test]
    fn full_visible_window_boundaries_overscan_and_clamping() {
        // Heights [170, 310, 170, 450] -> prefix below. The
        // returned window already includes +-1 overscan, clamped
        // to the item range.
        let prefix = full_prefix_heights(&[1, 5, 1, 9]);
        assert_eq!(prefix, vec![0.0, 170.0, 480.0, 650.0, 1100.0]);
        // Top: viewport covers items 0..2 raw, overscan extends end.
        assert_eq!(full_visible_window(&prefix, 0.0, 340.0), (0, 3));
        assert_eq!(full_visible_window(&prefix, 0.0, 170.0), (0, 2));
        // Exactly on a boundary: the item ending there is out, the
        // item starting there is in (raw), overscan widens both.
        assert_eq!(full_visible_window(&prefix, 170.0, 310.0), (0, 3));
        assert_eq!(full_visible_window(&prefix, 480.0, 170.0), (1, 4));
        // Inside an item.
        assert_eq!(full_visible_window(&prefix, 200.0, 170.0), (0, 3));
        assert_eq!(full_visible_window(&prefix, 650.0, 170.0), (2, 4));
        // Near / at / past the end clamps to the last items.
        assert_eq!(full_visible_window(&prefix, 1099.0, 170.0), (2, 4));
        assert_eq!(full_visible_window(&prefix, 1100.0, 170.0), (2, 4));
        assert_eq!(full_visible_window(&prefix, 99999.0, 850.0), (2, 4));
        // Negative scroll behaves as 0.
        assert_eq!(full_visible_window(&prefix, -500.0, 170.0), (0, 2));
        // Zero-height viewport still yields the item at scroll_top
        // (plus overscan).
        assert_eq!(full_visible_window(&prefix, 170.0, 0.0), (0, 3));
        // Empty inputs.
        assert_eq!(full_visible_window(&[], 0.0, 850.0), (0, 0));
        assert_eq!(full_visible_window(&[0.0], 0.0, 850.0), (0, 0));
        // Single item always covers the whole (one-item) range.
        assert_eq!(full_visible_window(&[0.0, 170.0], 0.0, 850.0), (0, 1));
        assert_eq!(full_visible_window(&[0.0, 170.0], 500.0, 850.0), (0, 1));
    }

    #[test]
    fn full_thumb_index_at_maps_strip_row_and_fraction_with_clamping() {
        // screens = 0 always yields 0.
        assert_eq!(full_thumb_index_at(0, 0, 0.5), 0);
        assert_eq!(full_thumb_index_at(0, 3, 1.0), 0);
        // A single screen clamps every column/row back to 0.
        assert_eq!(full_thumb_index_at(1, 0, 0.99), 0);
        assert_eq!(full_thumb_index_at(1, 5, 0.9), 0);
        // per_row = 4: row 0 columns by quarter fraction.
        assert_eq!(full_thumb_index_at(20, 0, 0.0), 0);
        assert_eq!(full_thumb_index_at(20, 0, 0.24), 0);
        assert_eq!(full_thumb_index_at(20, 0, 0.25), 1);
        assert_eq!(full_thumb_index_at(20, 0, 0.99), 3);
        // Later strip rows offset by whole per_row strides.
        assert_eq!(full_thumb_index_at(20, 1, 0.0), 4);
        assert_eq!(full_thumb_index_at(20, 1, 0.5), 6);
        assert_eq!(full_thumb_index_at(20, 1, 0.99), 7);
        assert_eq!(full_thumb_index_at(20, 2, 0.75), 11);
        // frac_x = 1.0 exactly spills to the next row's first thumb
        // (the brief's literal floor formula).
        assert_eq!(full_thumb_index_at(20, 1, 1.0), 8);
        // Out-of-range fractions clamp to [0, 1] first.
        assert_eq!(full_thumb_index_at(20, 1, -0.5), 4);
        assert_eq!(full_thumb_index_at(20, 0, 1.5), 4);
        // Partial last rows and far rows clamp to screens - 1.
        assert_eq!(full_thumb_index_at(10, 2, 0.99), 9);
        assert_eq!(full_thumb_index_at(10, 2, 0.5), 9);
        assert_eq!(full_thumb_index_at(20, 99, 0.5), 19);
        assert_eq!(full_thumb_index_at(5, 1, 0.99), 4);
    }

    #[test]
    fn full_mode_geometry_and_folder_stage_exclusion() {
        // Full is single-column; its fixed-geometry tuple carries
        // the nominal minimum block height (one strip row + pad)
        // for stray fixed-row arithmetic only — the variable
        // prefix sums are authoritative in the Full branch.
        assert_eq!(grid_geometry(ViewMode::Full), (1, 170));
        // Angular disables folder synthetics in Full view: the
        // stage gate must stay off regardless of showFolders.
        assert!(!folder_stage_active(true, ViewMode::Full));
        assert!(!folder_stage_active(false, ViewMode::Full));
    }

    #[test]
    fn full_block_height_budget_matches_prefix_sum_model() {
        // The rendered Full block (border-box wrapper: border +
        // 4px padding per side, strips at FULL_IMG_H, fixed title
        // area) must total EXACTLY `full_row_height(screens)` at
        // both border widths the wrapper uses (1px plain, 2px
        // selected), or the prefix-sum spacer math drifts.
        assert_eq!(FULL_WRAPPER_PAD, 4.0);
        assert_eq!(full_title_height(1.0), 20.0); // 30 - (8 + 2)
        assert_eq!(full_title_height(2.0), 18.0); // 30 - (8 + 4)
        for screens in [0u64, 1, 4, 5, 8, 9, 100] {
            for border_px in [1.0f64, 2.0] {
                let rendered = 2.0 * border_px
                    + 2.0 * FULL_WRAPPER_PAD
                    + full_strip_rows(screens) as f64 * FULL_IMG_H
                    + full_title_height(border_px);
                assert_eq!(rendered, full_row_height(screens), "screens={screens} border={border_px}");
            }
        }
        // Strip geometry: 16:9 at 140px tall, 4 per row, rendered
        // strip width = 4 strides; strip row r shifts by r strides.
        assert!((full_img_w() - 140.0 * 16.0 / 9.0).abs() < 1e-9);
        assert!((full_computed_width() - 995.5555555555555).abs() < 1e-9);
        assert_eq!(full_strip_rows(0), 1);
        assert_eq!(full_strip_rows(1), 1);
        assert_eq!(full_strip_rows(4), 1);
        assert_eq!(full_strip_rows(5), 2);
        assert_eq!(full_strip_rows(9), 3);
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
    fn breadcrumb_chips_cumulative_prefixes_and_root() {
        assert!(breadcrumb_chips("").is_empty());
        assert_eq!(
            breadcrumb_chips("/sub"),
            vec![("sub".to_string(), "/sub".to_string())]
        );
        assert_eq!(
            breadcrumb_chips("/sub/inner"),
            vec![
                ("sub".to_string(), "/sub".to_string()),
                ("inner".to_string(), "/sub/inner".to_string()),
            ]
        );
        // Trailing/leading slashes and empty segments never chip.
        assert_eq!(
            breadcrumb_chips("/sub/"),
            vec![("sub".to_string(), "/sub".to_string())]
        );
    }

    #[test]
    fn folder_path_toggle_off_clears_toggle_on_keeps() {
        // Toggle-off clears the nav path wherever it points.
        assert_eq!(folder_path_after_show_folders_toggle("/sub/inner", false), "");
        assert_eq!(folder_path_after_show_folders_toggle("/sub", false), "");
        assert_eq!(folder_path_after_show_folders_toggle("", false), "");
        // Toggle-on keeps the current path unchanged.
        assert_eq!(
            folder_path_after_show_folders_toggle("/sub", true),
            "/sub"
        );
        assert_eq!(folder_path_after_show_folders_toggle("", true), "");
    }

    #[test]
    fn row_file_indices_excludes_folder_and_up_synthetics() {
        let items = map_images(&sample_hub());
        let folder = FolderItem {
            name: "sub".to_string(),
            partial_path: "/sub".to_string(),
            count: 2,
            total_duration: 0.0,
            total_size: 0,
            stars_avg: 0.5,
            times_played_max: 0.0,
            last_played_max: 0.0,
            mtime_max: 0.0,
            birthtime_min: 0.0,
            preview_hashes: vec!["abc123".to_string()],
        };
        let rows = vec![
            GridRow::Up {
                parent_path: String::new(),
            },
            GridRow::Folder(folder),
            GridRow::File(items[0].clone()),
            GridRow::File(items[1].clone()),
        ];
        assert_eq!(row_file_indices(&rows), vec![items[0].index, items[1].index]);
        assert!(row_file_indices(&[]).is_empty());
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

    #[test]
    fn set_stars_sets_overwrites_and_reports_no_change() {
        let mut hub = json!({ "images": [{ "hash": "h1", "stars": 0.5 }, { "hash": "h2" }] });
        assert!(set_stars(&mut hub, 0, 4.5));
        assert_eq!(hub["images"][0]["stars"], json!(4.5));
        // Reset rule input (0.5) is stored as-is; the click-current
        // rating decision lives in the Task 2 UI, not this helper.
        assert!(set_stars(&mut hub, 0, 0.5));
        assert_eq!(hub["images"][0]["stars"], json!(0.5));
        assert!(set_stars(&mut hub, 1, 5.5));
        assert_eq!(hub["images"][1]["stars"], json!(5.5));
        // Same value stores nothing new.
        assert!(!set_stars(&mut hub, 1, 5.5));
        // Bad targets.
        assert!(!set_stars(&mut hub, 9, 3.0));
        let mut no_images = json!({ "hubName": "x" });
        assert!(!set_stars(&mut no_images, 0, 3.0));
        let mut non_object = json!({ "images": [42] });
        assert!(!set_stars(&mut non_object, 0, 3.0));
    }

    #[test]
    fn validate_year_input_mirrors_angular_matrix() {
        // Angular meta validateYear: NaN/empty ⇒ undefined (remove);
        // <1800 or >3000 ⇒ 2000; else the value.
        assert_eq!(validate_year_input(""), None);
        assert_eq!(validate_year_input("   "), None);
        assert_eq!(validate_year_input("NaN"), None);
        assert_eq!(validate_year_input("abc"), None);
        assert_eq!(validate_year_input("1799"), Some(2000));
        assert_eq!(validate_year_input("1800"), Some(1800));
        assert_eq!(validate_year_input("1999"), Some(1999));
        assert_eq!(validate_year_input(" 2020 "), Some(2020));
        assert_eq!(validate_year_input("3000"), Some(3000));
        assert_eq!(validate_year_input("3001"), Some(2000));
        assert_eq!(validate_year_input("0"), Some(2000));
        assert_eq!(validate_year_input("-5"), Some(2000));
        // Fractional input truncates toward the i64 year type.
        assert_eq!(validate_year_input("2000.9"), Some(2000));
    }

    #[test]
    fn set_year_sets_and_removes_field() {
        let mut hub = json!({ "images": [{ "hash": "h1" }, { "hash": "h2", "year": 1990 }] });
        assert!(set_year(&mut hub, 0, Some(2021)));
        assert_eq!(hub["images"][0]["year"], json!(2021));
        assert!(!set_year(&mut hub, 0, Some(2021))); // unchanged
        assert!(set_year(&mut hub, 0, None));
        assert!(hub["images"][0].get("year").is_none());
        assert!(!set_year(&mut hub, 0, None)); // already absent
        assert!(set_year(&mut hub, 1, None));
        assert!(hub["images"][1].get("year").is_none());
        assert!(!set_year(&mut hub, 9, Some(2000)));
    }

    #[test]
    fn set_notes_stores_text_as_is_including_empty() {
        // Angular saveVideoNotes writes the textarea value verbatim
        // (empty string included) via HandleEmission/updateElementAt,
        // so an empty blur leaves `notes: ""` present rather than
        // removing the field. Pinned here.
        let mut hub = json!({ "images": [{ "hash": "h1" }, { "hash": "h2", "notes": "old" }] });
        assert!(set_notes(&mut hub, 0, "hello"));
        assert_eq!(hub["images"][0]["notes"], json!("hello"));
        assert!(set_notes(&mut hub, 1, ""));
        assert_eq!(hub["images"][1]["notes"], json!(""));
        assert!(hub["images"][1].get("notes").is_some());
        assert!(!set_notes(&mut hub, 1, "")); // unchanged
        assert!(!set_notes(&mut hub, 9, "x"));
    }

    #[test]
    fn set_default_screen_toggles_set_replace_clear() {
        // Angular sheet setDefaultScreenshot: same index ⇒
        // undefined (field removed), otherwise the index.
        let mut hub = json!({ "images": [{ "hash": "h1" }] });
        assert!(set_default_screen(&mut hub, 0, 2));
        assert_eq!(hub["images"][0]["defaultScreen"], json!(2));
        assert!(set_default_screen(&mut hub, 0, 2)); // toggle clears
        assert!(hub["images"][0].get("defaultScreen").is_none());
        assert!(set_default_screen(&mut hub, 0, 3));
        assert_eq!(hub["images"][0]["defaultScreen"], json!(3));
        // Index 0 stores 0 (the thumbnail hover rule treats 0 as
        // falsy in Angular, but storage/toggle semantics match).
        assert!(set_default_screen(&mut hub, 0, 0));
        assert_eq!(hub["images"][0]["defaultScreen"], json!(0));
        assert!(set_default_screen(&mut hub, 0, 0));
        assert!(hub["images"][0].get("defaultScreen").is_none());
        assert!(!set_default_screen(&mut hub, 9, 1));
    }

    #[test]
    fn rename_new_file_name_preserves_extension_exactly() {
        assert_eq!(rename_new_file_name("New Name", "old.mp4"), "New Name.mp4");
        assert_eq!(rename_new_file_name("  Trimmed  ", "a.MP4"), "Trimmed.MP4");
        assert_eq!(rename_new_file_name("wip", "archive.tar.gz"), "wip.gz");
        assert_eq!(rename_new_file_name("my.video", "a.mkv"), "my.video.mkv");
        // No extension ⇒ just the (trimmed) name, no trailing dot
        // and no Angular split-pop filename-as-extension artifact.
        assert_eq!(rename_new_file_name("wip", "noext"), "wip");
        assert_eq!(rename_new_file_name("wip", "video."), "wip");
        // Empty/whitespace wip ⇒ old name unchanged (caller also
        // guards, mirroring Angular's length check).
        assert_eq!(rename_new_file_name("", "old.mp4"), "old.mp4");
        assert_eq!(rename_new_file_name("   ", "old.mp4"), "old.mp4");
    }

    #[test]
    fn apply_rename_success_updates_names_only_on_old_match() {
        // Angular replaceFileNameInFinalArray: only when the stored
        // fileName still equals oldFileName; cleanName drops the
        // extension at the last dot.
        let mut hub = json!({
            "images": [{ "hash": "h1", "fileName": "old.mp4", "cleanName": "old" }]
        });
        assert!(apply_rename_success(&mut hub, 0, "new.name.mp4", "old.mp4"));
        assert_eq!(hub["images"][0]["fileName"], json!("new.name.mp4"));
        assert_eq!(hub["images"][0]["cleanName"], json!("new.name"));
        // Stale response (fileName moved on) leaves the element.
        assert!(!apply_rename_success(&mut hub, 0, "other.mp4", "old.mp4"));
        assert_eq!(hub["images"][0]["fileName"], json!("new.name.mp4"));
        assert!(!apply_rename_success(&mut hub, 9, "x.mp4", "new.name.mp4"));
        // No-dot renameTo keeps the whole name as cleanName.
        let mut hub2 = json!({
            "images": [{ "hash": "h2", "fileName": "plain", "cleanName": "plain" }]
        });
        assert!(apply_rename_success(&mut hub2, 0, "renamed", "plain"));
        assert_eq!(hub2["images"][0]["cleanName"], json!("renamed"));
    }

    #[test]
    fn star_widget_click_and_lit_rules_mirror_angular() {
        // Click current rating resets to 0.5; otherwise sets button
        // (meta.ts setStarRating).
        assert_eq!(star_rating_for_click(0.5, 1.5), 1.5);
        assert_eq!(star_rating_for_click(4.5, 4.5), 0.5);
        assert_eq!(star_rating_for_click(4.5, 5.5), 5.5);
        assert_eq!(star_rating_for_click(0.0, 1.5), 1.5);
        // Lit thresholds are `stars > 1..5` (meta.html star buttons).
        assert!(!star_button_lit(0.5, 1.0));
        assert!(star_button_lit(1.5, 1.0));
        assert!(!star_button_lit(1.5, 2.0));
        assert!(star_button_lit(4.5, 4.0));
        assert!(!star_button_lit(4.5, 5.0));
        assert!(star_button_lit(5.5, 5.0));
        // Heart toggle (toggleHeart/setHeart): 5.5 ↔ 0.5.
        assert_eq!(heart_toggle_stars(5.5), 0.5);
        assert_eq!(heart_toggle_stars(0.5), 5.5);
        assert_eq!(heart_toggle_stars(3.5), 5.5);
    }

    #[test]
    fn year_key_blocklist_mirrors_angular_prevent_unwanted_keypress() {
        for ch in [".", "e", "-", "+"] {
            assert!(year_key_is_blocked(&Key::Character(ch.to_string())), "{ch}");
        }
        assert!(!year_key_is_blocked(&Key::Character("2".to_string())));
        // Angular compares `event.key === 'e'` exactly (case-sensitive).
        assert!(!year_key_is_blocked(&Key::Character("E".to_string())));
        assert!(!year_key_is_blocked(&Key::Enter));
        assert!(!year_key_is_blocked(&Key::Backspace));
    }

    #[test]
    fn scrub_thumb_index_floors_and_clamps() {
        assert_eq!(scrub_thumb_index(0.0, 10), 0);
        assert_eq!(scrub_thumb_index(0.25, 10), 2);
        assert_eq!(scrub_thumb_index(0.99, 10), 9);
        assert_eq!(scrub_thumb_index(1.0, 10), 9); // clamped to last screen
        assert_eq!(scrub_thumb_index(0.5, 0), 0); // no screens
        assert_eq!(scrub_thumb_index(f64::NAN, 10), 0);
    }

    #[test]
    fn thumb_index_from_frac_boundaries() {
        assert_eq!(thumb_index_from_frac(0.0, 10), 0);
        assert_eq!(thumb_index_from_frac(0.25, 10), 2);
        assert_eq!(thumb_index_from_frac(0.99, 10), 9);
        assert_eq!(thumb_index_from_frac(1.0, 10), 9); // clamped to last screen
        assert_eq!(thumb_index_from_frac(1.5, 10), 9);
        assert_eq!(thumb_index_from_frac(-0.5, 10), 0);
        assert_eq!(thumb_index_from_frac(0.5, 0), 0); // no screens
        assert_eq!(thumb_index_from_frac(f64::NAN, 10), 0);
    }

    #[test]
    fn filmstrip_pan_fraction_and_thumb_index() {
        // Fraction = element-relative mouse x / row width, clamped
        // to 0..1 (Slice 12 pan derivation).
        assert_eq!(pan_fraction_from_x(0.0, 800.0), 0.0);
        assert_eq!(pan_fraction_from_x(400.0, 800.0), 0.5);
        assert_eq!(pan_fraction_from_x(800.0, 800.0), 1.0);
        assert_eq!(pan_fraction_from_x(1600.0, 800.0), 1.0);
        assert_eq!(pan_fraction_from_x(-5.0, 800.0), 0.0);
        // Unmeasured / invalid width falls back to the nominal
        // row-width constant (1000px here).
        assert_eq!(pan_fraction_from_x(500.0, 0.0), 0.5);
        assert_eq!(pan_fraction_from_x(500.0, -800.0), 0.5);
        assert_eq!(pan_fraction_from_x(500.0, f64::NAN), 0.5);
        // Non-finite mouse x reads as the strip start.
        assert_eq!(pan_fraction_from_x(f64::NAN, 800.0), 0.0);
        assert_eq!(pan_fraction_from_x(f64::INFINITY, 800.0), 0.0);
        // Pixel pan (fix wave): background-position-x =
        // -clamp(frac,0,1) * max(0, totalW - containerW) with
        // totalW = screens * (140*16/9). frac=0 aligns frame 1;
        // frac=1 aligns the last frame's right edge with the
        // container right (no blank overscroll).
        let frame_w = FILM_IMG_H * 16.0 / 9.0;
        let total10 = 10.0 * frame_w;
        assert_eq!(filmstrip_bg_pos_x_px(0.0, 10, 1000.0), 0.0);
        assert_eq!(filmstrip_bg_pos_x_px(1.0, 10, 1000.0), -(total10 - 1000.0));
        assert_eq!(filmstrip_bg_pos_x_px(0.5, 10, 1000.0), -((total10 - 1000.0) / 2.0));
        // Fraction clamps at both ends.
        assert_eq!(filmstrip_bg_pos_x_px(1.5, 10, 1000.0), -(total10 - 1000.0));
        assert_eq!(filmstrip_bg_pos_x_px(-0.5, 10, 1000.0), 0.0);
        assert_eq!(filmstrip_bg_pos_x_px(f64::NAN, 10, 1000.0), 0.0);
        // totalW <= containerW never pans (screens 1 photo, and
        // screens 0 floored to one frame inside a wide row).
        assert_eq!(filmstrip_bg_pos_x_px(1.0, 1, 1000.0), 0.0);
        assert_eq!(filmstrip_bg_pos_x_px(1.0, 0, 1000.0), 0.0);
        assert_eq!(filmstrip_bg_pos_x_px(0.75, 2, 1000.0), 0.0);
        // One frame in a narrow container pans by frameW-container.
        assert_eq!(filmstrip_bg_pos_x_px(1.0, 1, 100.0), -(frame_w - 100.0));
        assert_eq!(filmstrip_bg_pos_x_px(1.0, 0, 100.0), -(frame_w - 100.0));
        // Click thumb index = thumb_index_from_frac(pan, screens).
        assert_eq!(filmstrip_thumb_index_from_x(0.0, 800.0, 10), 0);
        assert_eq!(filmstrip_thumb_index_from_x(400.0, 800.0, 10), 5);
        assert_eq!(filmstrip_thumb_index_from_x(799.0, 800.0, 10), 9);
        assert_eq!(filmstrip_thumb_index_from_x(800.0, 800.0, 10), 9);
        assert_eq!(filmstrip_thumb_index_from_x(400.0, 800.0, 1), 0);
        assert_eq!(filmstrip_thumb_index_from_x(400.0, 800.0, 0), 0);
    }

    #[test]
    fn pixels_rect_deserializes_interpreter_shape() {
        // The desktop interpreter's getClientRect returns
        // {type:"GetClientRect", origin:[x,y], size:[w,h]}; the
        // fork's scripted getter deserializes it as
        // Option<PixelsRect>. Pin that contract: the Slice 12
        // fix-wave measurement depends on it (Task 3 GUI run
        // showed the mount-time query never landing a width).
        let value = serde_json::json!({
            "type": "GetClientRect",
            "origin": [12.0, 34.0],
            "size": [1089.0, 140.0],
        });
        let rect: Option<dioxus::html::geometry::PixelsRect> =
            serde_json::from_value(value).expect("interpreter rect shape deserializes");
        let rect = rect.expect("rect present");
        assert_eq!(rect.size.width, 1089.0);
        assert_eq!(rect.size.height, 140.0);
        assert_eq!(rect.origin.x, 12.0);
        assert_eq!(rect.origin.y, 34.0);
    }

    #[test]
    fn seek_time_for_thumb_matrix() {
        // Angular openVideo: thumbIndex 0 is falsy ⇒ time 0; absent
        // thumb (Play button) also 0.
        assert_eq!(seek_time_for_thumb(110.0, 10, None), 0.0);
        assert_eq!(seek_time_for_thumb(110.0, 10, Some(0)), 0.0);
        // No screens to divide by ⇒ 0.
        assert_eq!(seek_time_for_thumb(110.0, 0, Some(3)), 0.0);
        assert_eq!(seek_time_for_thumb(110.0, 0, None), 0.0);
        // duration / (screens + 1) * (thumb + 1)
        assert_eq!(seek_time_for_thumb(110.0, 10, Some(4)), 50.0);
        assert_eq!(seek_time_for_thumb(110.0, 10, Some(9)), 100.0);
        assert_eq!(seek_time_for_thumb(60.0, 1, Some(1)), 60.0);
        assert_eq!(seek_time_for_thumb(0.0, 10, Some(4)), 0.0);
    }

    #[test]
    fn default_screen_mapping_and_hover_fraction() {
        let hub = json!({ "images": [
            { "hash": "h1", "screens": 4, "defaultScreen": 2 },
            { "hash": "h2", "screens": 4 },
            { "hash": "h3", "screens": 4, "defaultScreen": 0 },
            { "hash": "h4", "screens": 0, "defaultScreen": 1 },
            { "hash": "h5", "screens": 4, "defaultScreen": 1.5 },
            { "hash": "h6", "screens": 4, "defaultScreen": -1 }
        ]});
        let items = map_images(&hub);
        assert_eq!(items[0].default_screen, Some(2));
        assert_eq!(default_screen_fraction(&items[0]), Some(0.5));
        assert_eq!(items[1].default_screen, None);
        assert_eq!(default_screen_fraction(&items[1]), None);
        // Index 0 is a real stored value; its fraction is the 0 start
        // (Angular's falsy init check is observationally the same).
        assert_eq!(items[2].default_screen, Some(0));
        assert_eq!(default_screen_fraction(&items[2]), Some(0.0));
        assert_eq!(default_screen_fraction(&items[3]), None); // no screens
        assert_eq!(items[4].default_screen, None); // fractional rejected
        assert_eq!(items[5].default_screen, None); // negative rejected
    }

    #[test]
    fn rename_error_messages_map_known_keys_and_keep_unknown_raw() {
        // ja.json RIGHTCLICK strings verbatim (handlers.rs errMsg values).
        assert_eq!(
            rename_error_message("RIGHTCLICK.errorFileNameExists"),
            "同じ名前のファイルが既に存在します。"
        );
        assert_eq!(
            rename_error_message("RIGHTCLICK.errorFileNotFound"),
            "元のファイルが見つかりません。"
        );
        assert_eq!(
            rename_error_message("RIGHTCLICK.errorSomeError"),
            "名前を変更できませんでした。使用できない文字（\\ / : * ? \" < > |）が含まれていないか、\
             同じ名前のファイルが無いか確認してください。"
        );
        assert_eq!(
            rename_error_message("RIGHTCLICK.unknownThing"),
            "RIGHTCLICK.unknownThing"
        );
        // Derived from the App status note the bridge arm sets.
        assert_eq!(
            rename_error_from_status("rename failed: RIGHTCLICK.errorFileNameExists").as_deref(),
            Some("同じ名前のファイルが既に存在します。")
        );
        assert_eq!(rename_error_from_status("renamed: a.mp4 -> b.mp4"), None);
        assert_eq!(rename_error_from_status("rename failed: "), None);
        assert_eq!(rename_error_from_status(""), None);
    }

    #[test]
    fn bitrate_label_uses_angular_value_plus_unit_suffix() {
        assert_eq!(bitrate_label(1.5), "1.5 mb/s");
        assert_eq!(bitrate_label(2.0), "2 mb/s");
        assert_eq!(bitrate_label(0.0), "0 mb/s");
    }

    #[test]
    fn editor_display_derives_stored_until_edited_for_index() {
        assert_eq!(editor_display(&None, 3, "stored"), "stored");
        assert_eq!(editor_display(&Some((3, "wip".into())), 3, "stored"), "wip");
        assert_eq!(editor_display(&Some((4, "other".into())), 3, "stored"), "stored");
    }

    #[test]
    fn rename_error_display_scoped_to_attempting_editor_instance() {
        // Slice 11, Task 2 + fix wave (probe (d)): with the pane +
        // Details rows mounted simultaneously, a rename failure
        // shows ONLY in the editor instance that attempted it —
        // same item AND same row/pane source — never in sibling
        // rows and never mirrored into the same item's other
        // editor. The cleared-token suppression still applies.
        let status = "rename failed: RIGHTCLICK.errorFileNameExists";
        let msg = "同じ名前のファイルが既に存在します。";
        // Row attempt on item 3: shows in item 3's ROW editor…
        assert_eq!(
            rename_error_display_for(status, "", Some((3, true)), 3, true),
            msg
        );
        // …NOT in item 3's pane editor (probe (d) mirror)…
        assert_eq!(
            rename_error_display_for(status, "", Some((3, true)), 3, false),
            ""
        );
        // …and pane attempt conversely shows only in the pane.
        assert_eq!(
            rename_error_display_for(status, "", Some((3, false)), 3, false),
            msg
        );
        assert_eq!(
            rename_error_display_for(status, "", Some((3, false)), 3, true),
            ""
        );
        // Sibling item (same source) stays silent; no attempt silent.
        assert_eq!(
            rename_error_display_for(status, "", Some((3, true)), 4, true),
            ""
        );
        assert_eq!(rename_error_display_for(status, "", None, 3, true), "");
        // Cleared-token suppression and non-failure statuses unchanged.
        assert_eq!(
            rename_error_display_for(status, status, Some((3, true)), 3, true),
            ""
        );
        assert_eq!(
            rename_error_display_for("renamed: a.mp4 -> b.mp4", "", Some((3, true)), 3, true),
            ""
        );
    }

    #[test]
    fn tag_wip_display_is_index_keyed_like_other_editors() {
        // Slice 11, Task 2: tag_input/tag_note share the same
        // index-keyed WIP pattern — an editor derives only its
        // own item's in-progress text/note (empty stored fallback),
        // never a sibling row's or the pane's draft.
        assert_eq!(editor_display(&Some((3, "music".into())), 3, ""), "music");
        assert_eq!(editor_display(&Some((3, "music".into())), 4, ""), "");
        assert_eq!(editor_display(&None, 3, ""), "");
        assert_eq!(
            editor_display(&Some((4, "既に存在します".into())), 3, ""),
            ""
        );
    }

    #[test]
    fn playlist_delete_confirm_names_the_playlist_and_keeps_the_videos() {
        assert_eq!(
            playlist_delete_confirm("旅行動画"),
            "プレイリスト『旅行動画』を削除しますか？（動画ファイルは削除されません）"
        );
    }

    fn bin(id: &str, pinned: bool) -> SmartBin {
        SmartBin {
            id: id.into(),
            name: id.into(),
            pinned,
            filter: FilterSnapshot::default(),
        }
    }

    #[test]
    fn sorted_bin_indices_pins_first_and_stays_stable() {
        let bins = vec![bin("a", false), bin("b", true), bin("c", false), bin("d", true)];
        // Pinned entries keep their mutual order, then the rest in
        // their original order (stable sort, same as playlists).
        assert_eq!(sorted_bin_indices(&bins), vec![1, 3, 0, 2]);
        assert!(sorted_bin_indices(&[]).is_empty());
    }

    #[test]
    fn keeper_for_group_defaults_to_head_and_keeps_valid_overrides() {
        let group = [4, 9, 12];
        let empty = std::collections::HashMap::new();
        assert_eq!(keeper_for_group(&group, &empty), 4);
        let mut overrides = std::collections::HashMap::new();
        overrides.insert(4, 9);
        assert_eq!(keeper_for_group(&group, &overrides), 9);
        // A stale override (the keeper left the group) falls back to
        // the head.
        overrides.insert(4, 7);
        assert_eq!(keeper_for_group(&group, &overrides), 4);
        // Overrides key off the group's head, not other members.
        let mut other = std::collections::HashMap::new();
        other.insert(9, 12);
        assert_eq!(keeper_for_group(&group, &other), 4);
    }

    #[test]
    fn new_playlist_id_is_unique_against_existing_ids() {
        let existing = vec![Playlist {
            id: "pl-1".into(),
            name: "A".into(),
            pinned: false,
            items: vec![],
        }];
        let first = new_playlist_id(&existing);
        assert!(!existing.iter().any(|playlist| playlist.id == first));
        let mut more = existing;
        more.push(Playlist {
            id: first.clone(),
            name: "B".into(),
            pinned: false,
            items: vec![],
        });
        let second = new_playlist_id(&more);
        assert_ne!(first, second);
    }

    fn item_at(path: &str, kind: &str) -> PlaylistItem {
        PlaylistItem {
            hub_path: "C:\\hubs\\a.vha2".into(),
            partial_path: "v".into(),
            file_name: "x.mp4".into(),
            hash: "k".into(),
            path: path.into(),
            title: path.into(),
            kind: kind.into(),
            added_at: 0,
            duration: None,
        }
    }

    #[test]
    fn playlist_item_index_matches_the_path_case_insensitively() {
        let items = vec![item_at("C:\\v\\one.mp4", "video"), item_at("C:\\v\\two.mp4", "video")];
        assert_eq!(playlist_item_index(&items, "c:\\v\\TWO.MP4"), Some(1));
        assert_eq!(playlist_item_index(&items, "C:\\v\\missing.mp4"), None);
        assert_eq!(playlist_item_index(&[], "C:\\v\\one.mp4"), None);
    }

    #[test]
    fn hub_display_name_is_the_hub_file_stem() {
        assert_eq!(hub_display_name("C:\\hubs\\旅行.vha2"), "旅行");
        assert_eq!(hub_display_name("D:/other/my hub.vha2"), "my hub");
        assert_eq!(hub_display_name("plain"), "plain");
    }

    #[test]
    fn playable_video_count_keeps_only_existing_videos() {
        let dir = std::env::temp_dir()
            .join("opencode")
            .join(format!("vha-playable-count-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let present = dir.join("present.mp4");
        std::fs::write(&present, b"x").unwrap();
        let present = present.to_string_lossy().to_string();
        let missing = dir.join("missing.mp4").to_string_lossy().to_string();
        let photo = dir.join("photo.jpg");
        std::fs::write(&photo, b"x").unwrap();
        let photo = photo.to_string_lossy().to_string();
        let items = vec![
            item_at(&present, "video"),
            item_at(&missing, "video"),
            item_at(&photo, "photo"),
        ];
        assert_eq!(playable_video_count(&items), 1);
        assert_eq!(playable_video_count(&[]), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hub_asset_folder_is_the_hub_dir_plus_the_hub_name() {
        let hub = json!({ "hubName": "demo" });
        assert_eq!(
            hub_asset_folder("C:\\hubs\\demo.vha2", &hub),
            Some(PathBuf::from("C:\\hubs\\vha-demo"))
        );
        // Unknown path or name: no folder to copy thumbnails from.
        assert_eq!(hub_asset_folder("", &hub), None);
        assert_eq!(hub_asset_folder("C:\\hubs\\demo.vha2", &json!({})), None);
    }

    #[test]
    fn playlist_item_from_grid_item_captures_identity_and_skips_unknown_source() {
        let hub = sample_hub();
        let items = map_images(&hub);
        let first = &items[0];
        let expected_path = full_path_for(&hub, first).unwrap().to_string_lossy().to_string();
        let snapshot =
            playlist_item_from_grid_item(first, "C:\\hubs\\demo.vha2", &hub, 7).unwrap();
        assert_eq!(snapshot.hub_path, "C:\\hubs\\demo.vha2");
        assert_eq!(snapshot.path, expected_path);
        assert_eq!(snapshot.partial_path, first.partial_path);
        assert_eq!(snapshot.file_name, first.file_name);
        assert_eq!(snapshot.hash, first.hash);
        assert_eq!(snapshot.title, "Jeremy Song");
        assert_eq!(snapshot.kind, "video");
        assert_eq!(snapshot.added_at, 7);
        assert_eq!(snapshot.duration, Some(180.0));
        // No inputDirs entry for this source: no path to store.
        let orphan = GridItem {
            input_source: 99,
            ..first.clone()
        };
        assert_eq!(playlist_item_from_grid_item(&orphan, "h", &hub, 0), None);
    }

    #[test]
    fn playlist_items_from_selection_is_hub_ordered_and_skips_unknown() {
        let hub = sample_hub();
        let items = map_images(&hub);
        let selection: std::collections::HashSet<usize> =
            [items[1].index, items[0].index, 999].into_iter().collect();
        let snapshots = playlist_items_from_selection(&items, &selection, "h", &hub, 3);
        assert_eq!(snapshots.len(), 2);
        assert_eq!(snapshots[0].hash, items[0].hash);
        assert_eq!(snapshots[1].hash, items[1].hash);
        assert!(snapshots.iter().all(|snapshot| snapshot.added_at == 3));
        assert!(
            playlist_items_from_selection(
                &items,
                &std::collections::HashSet::new(),
                "h",
                &hub,
                0
            )
            .is_empty()
        );
    }

    #[test]
    fn contact_sheet_sources_follows_display_order_and_includes_photos() {
        let hub = sample_hub();
        let items = map_images(&hub);
        // A photo tile: the sheet includes every media kind.
        let photo = GridItem {
            index: 50,
            hash: "photo1".into(),
            is_photo: true,
            ..items[0].clone()
        };
        let mut all = items.clone();
        all.push(photo);
        let display = vec![items[1].index, 12345, items[0].index, 50];
        let folder = PathBuf::from("C:\\hubs\\vha-demo");
        assert_eq!(
            contact_sheet_sources(&all, &display, &folder),
            vec![
                folder
                    .join("thumbnails")
                    .join(format!("{}.jpg", items[1].hash)),
                folder
                    .join("thumbnails")
                    .join(format!("{}.jpg", items[0].hash)),
                folder.join("thumbnails").join("photo1.jpg"),
            ]
        );
        assert!(contact_sheet_sources(&all, &[], &folder).is_empty());
    }

    #[test]
    fn contact_sheet_batch_caps_at_the_tile_limit() {
        let sources: Vec<PathBuf> = (0..CONTACT_SHEET_MAX_TILES + 5)
            .map(|n| PathBuf::from(format!("{n}.jpg")))
            .collect();
        let (batch, truncated) = contact_sheet_batch(&sources);
        assert_eq!(batch.len(), CONTACT_SHEET_MAX_TILES);
        assert!(truncated);
        assert_eq!(batch[0], PathBuf::from("0.jpg"));
        assert_eq!(
            batch[CONTACT_SHEET_MAX_TILES - 1],
            PathBuf::from(format!("{}.jpg", CONTACT_SHEET_MAX_TILES - 1))
        );
        // Exactly at the limit is not a truncation.
        let (batch, truncated) = contact_sheet_batch(&sources[..CONTACT_SHEET_MAX_TILES]);
        assert_eq!(batch.len(), CONTACT_SHEET_MAX_TILES);
        assert!(!truncated);
        let (batch, truncated) = contact_sheet_batch(&sources[..3]);
        assert_eq!(batch.len(), 3);
        assert!(!truncated);
        assert!(contact_sheet_batch(&[]).0.is_empty());
    }

    fn tree_bin(id: &str, parent: Option<&str>, items: usize) -> Bin {
        Bin {
            id: id.into(),
            name: id.into(),
            parent_id: parent.map(str::to_string),
            items: (0..items)
                .map(|n| item_at(&format!("C:\\v\\{id}-{n}.mp4"), "video"))
                .collect(),
        }
    }

    #[test]
    fn bin_subtree_totals_counts_descendants_and_every_item() {
        let bins = vec![
            tree_bin("r", None, 1),
            tree_bin("a", Some("r"), 2),
            tree_bin("b", Some("a"), 3),
            tree_bin("x", None, 0),
        ];
        // Descendants exclude the bin itself; items cover the whole subtree.
        assert_eq!(bin_subtree_totals(&bins, "r"), (2, 6));
        assert_eq!(bin_subtree_totals(&bins, "a"), (1, 5));
        assert_eq!(bin_subtree_totals(&bins, "b"), (0, 3));
        assert_eq!(bin_subtree_totals(&bins, "x"), (0, 0));
        assert_eq!(bin_subtree_totals(&bins, "missing"), (0, 0));
    }

    #[test]
    fn bin_delete_confirm_names_counts_and_keeps_media() {
        assert_eq!(
            bin_delete_confirm("旅行", 2, 5),
            "Bin『旅行』を削除しますか？（子孫 Bin 2 件・アイテム 5 件も削除されます。メディアファイルは削除されません）"
        );
    }

    #[test]
    fn base64_pads_partial_chunks() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn remember_thumbnail_stores_hits_and_never_a_miss() {
        let mut cache = std::collections::HashMap::new();
        // A loaded URL is stored and returned.
        assert_eq!(
            remember_thumbnail(&mut cache, "abc", Some("data:image/jpeg;base64,eA==".into()))
                .as_deref(),
            Some("data:image/jpeg;base64,eA==")
        );
        assert_eq!(
            cache.get("abc").map(String::as_str),
            Some("data:image/jpeg;base64,eA==")
        );
        // A persistent miss (no copied thumbnail) inserts nothing: the
        // cache stays byte-for-byte unchanged, so the row's guarded write
        // can never re-mark the scope and spin it.
        let before = cache.clone();
        assert_eq!(remember_thumbnail(&mut cache, "gone", None), None);
        assert_eq!(remember_thumbnail(&mut cache, "gone", None), None);
        assert_eq!(cache, before);
        assert!(!cache.contains_key("gone"));
    }

    #[test]
    fn transcription_queue_prefers_selection_and_skips_photos_and_duplicates() {
        let hub = json!({
            "hubName": "demo",
            "inputDirs": { "0": { "path": "C:\\videos" } },
            "images": [
                { "hash": "aaa", "fileName": "one.mp4", "partialPath": "", "inputSource": 0 },
                { "hash": "photo", "fileName": "still.jpg", "kind": "photo", "inputSource": 0 },
                { "hash": "ccc", "fileName": "two.mp4", "partialPath": "sub", "inputSource": 0 },
                { "hash": "aaa", "fileName": "one.mp4", "partialPath": "copy", "inputSource": 0 }
            ]
        });
        let items = map_images(&hub);
        let display = vec![0, 1, 2, 3];

        // No selection: every filtered video, photos skipped and the
        // repeated hash kept once.
        let all = transcription_queue(&items, &display, &std::collections::HashSet::new(), &hub);
        assert_eq!(
            all,
            vec![
                ("aaa".to_string(), PathBuf::from("C:\\videos\\one.mp4")),
                (
                    "ccc".to_string(),
                    PathBuf::from("C:\\videos\\sub\\two.mp4")
                ),
            ]
        );

        // A selection wins over the display order, even when it is
        // outside it (selection is not filtered).
        let selection = std::collections::HashSet::from([2]);
        assert_eq!(
            transcription_queue(&items, &display, &selection, &hub),
            vec![(
                "ccc".to_string(),
                PathBuf::from("C:\\videos\\sub\\two.mp4")
            )]
        );
        // A photo-only selection queues nothing.
        let photos = std::collections::HashSet::from([1]);
        assert!(transcription_queue(&items, &display, &photos, &hub).is_empty());
        // Unknown indices and items whose source is missing are skipped.
        let unknown = std::collections::HashSet::from([99]);
        assert!(transcription_queue(&items, &display, &unknown, &hub).is_empty());
        let no_source = json!({ "images": [{ "hash": "h", "fileName": "x.mp4" }] });
        let no_source_items = map_images(&no_source);
        assert!(transcription_queue(
            &no_source_items,
            &[0],
            &std::collections::HashSet::new(),
            &no_source
        )
        .is_empty());
    }

    #[test]
    fn transcription_progress_text_and_finish_lifecycle() {
        let progress = TranscriptionProgress {
            done: 1,
            total: 3,
            file_name: "clip.mp4".to_string(),
        };
        assert_eq!(transcription_progress_text(&progress), "文字起こし 2/3: clip.mp4");
        // The first item and an empty file name.
        assert_eq!(
            transcription_progress_text(&TranscriptionProgress {
                done: 0,
                total: 3,
                file_name: String::new(),
            }),
            "文字起こし 1/3"
        );
        // done is clamped to total (a full run never prints 4/3).
        assert_eq!(
            transcription_progress_text(&TranscriptionProgress {
                done: 4,
                total: 3,
                file_name: String::new(),
            }),
            "文字起こし 3/3"
        );

        // One finished item keeps the row; the last one clears it.
        let first = Some(progress.clone());
        assert_eq!(
            transcription_item_finished(&first),
            Some(TranscriptionProgress { done: 1, ..progress.clone() })
        );
        let last = Some(TranscriptionProgress {
            done: 2,
            total: 3,
            file_name: "last.mp4".to_string(),
        });
        assert_eq!(transcription_item_finished(&last), None);
        assert_eq!(transcription_item_finished(&None), None);
    }

    #[test]
    fn subtitle_file_name_strips_the_video_extension() {
        assert_eq!(subtitle_file_name("clip.mp4", "srt", None), "clip.srt");
        assert_eq!(subtitle_file_name("clip.tar.mp4", "vtt", None), "clip.tar.vtt");
        assert_eq!(subtitle_file_name("制作メモ.mkv", "srt", None), "制作メモ.srt");
        assert_eq!(subtitle_file_name("no-extension", "srt", None), "no-extension.srt");
        assert_eq!(
            subtitle_file_name("clip.mp4", "srt", Some("1a2b3c4d")),
            "clip - 1a2b3c4d.srt"
        );
    }

    #[test]
    fn subtitle_file_names_disambiguate_only_duplicate_stems() {
        // Unique stems keep the plain names.
        let unique = vec![
            SubtitleTarget {
                hash: "aaaa1111ffff".to_string(),
                file_name: "one.mp4".to_string(),
            },
            SubtitleTarget {
                hash: "bbbb2222ffff".to_string(),
                file_name: "two.mkv".to_string(),
            },
        ];
        assert_eq!(
            subtitle_file_names(&unique, "srt"),
            vec!["one.srt".to_string(), "two.srt".to_string()]
        );
        // Same stem from different folders: only these get a hash suffix,
        // and the extension of the source file does not matter.
        let duplicates = vec![
            SubtitleTarget {
                hash: "1a2b3c4d5555".to_string(),
                file_name: "clip.mp4".to_string(),
            },
            SubtitleTarget {
                hash: "9f8e7d6c5555".to_string(),
                file_name: "clip.mkv".to_string(),
            },
        ];
        assert_eq!(
            subtitle_file_names(&duplicates, "vtt"),
            vec![
                "clip - 1a2b3c4d.vtt".to_string(),
                "clip - 9f8e7d6c.vtt".to_string()
            ]
        );
        // The comparison is case-insensitive (Windows folders are), and
        // a short hash keeps whatever it has.
        let case = vec![
            SubtitleTarget {
                hash: "abc".to_string(),
                file_name: "Clip.mp4".to_string(),
            },
            SubtitleTarget {
                hash: "def".to_string(),
                file_name: "clip.mp4".to_string(),
            },
        ];
        assert_eq!(
            subtitle_file_names(&case, "srt"),
            vec!["Clip - abc.srt".to_string(), "clip - def.srt".to_string()]
        );
    }

    #[test]
    fn subtitle_targets_prefer_selection_and_skip_photos() {
        let hub = json!({
            "hubName": "demo",
            "images": [
                { "hash": "aaa", "fileName": "one.mp4" },
                { "hash": "photo", "fileName": "still.jpg", "kind": "photo" },
                { "hash": "ccc", "fileName": "two.mp4" }
            ]
        });
        let items = map_images(&hub);
        let display = vec![0, 1, 2];
        assert_eq!(
            subtitle_targets(&items, &display, &std::collections::HashSet::new()),
            vec![
                SubtitleTarget { hash: "aaa".to_string(), file_name: "one.mp4".to_string() },
                SubtitleTarget { hash: "ccc".to_string(), file_name: "two.mp4".to_string() },
            ]
        );
        // A selection wins over the display order; photos in it are skipped.
        let selection = std::collections::HashSet::from([1, 2]);
        assert_eq!(
            subtitle_targets(&items, &display, &selection),
            vec![SubtitleTarget { hash: "ccc".to_string(), file_name: "two.mp4".to_string() }]
        );
        // Unknown indices are ignored.
        let unknown = std::collections::HashSet::from([99]);
        assert!(subtitle_targets(&items, &display, &unknown).is_empty());
    }

    #[test]
    fn export_subtitles_writes_files_and_skips_missing_transcripts() {
        let root = std::env::temp_dir().join(format!("vha-subtitle-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("root");
        let asset = root.join("vha-demo");
        let transcript = vha_core::transcript::TranscriptFile {
            segments: vec![vha_core::transcript::Segment {
                start: 0.0,
                end: 1.5,
                text: "こんにちは".to_string(),
                words: Vec::new(),
            }],
            ..Default::default()
        };
        vha_core::transcript::save_transcript(&asset, "aaa", &transcript).expect("save");
        let targets = vec![
            SubtitleTarget { hash: "aaa".to_string(), file_name: "one.mp4".to_string() },
            SubtitleTarget { hash: "missing".to_string(), file_name: "two.mp4".to_string() },
        ];
        let out = root.join("out");
        std::fs::create_dir_all(&out).expect("out");

        let (written, skipped) =
            export_subtitles(&out, &asset, &targets, SubtitleFormat::Srt).expect("export");
        assert_eq!((written, skipped), (1, 1));
        assert_eq!(
            std::fs::read_to_string(out.join("one.srt")).expect("read srt"),
            vha_core::subtitles::srt_contents(&transcript)
        );
        assert!(!out.join("two.srt").exists());

        let (written, skipped) =
            export_subtitles(&out, &asset, &targets, SubtitleFormat::Vtt).expect("export vtt");
        assert_eq!((written, skipped), (1, 1));
        assert_eq!(
            std::fs::read_to_string(out.join("one.vtt")).expect("read vtt"),
            vha_core::subtitles::vtt_contents(&transcript)
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn subtitle_export_note_reports_counts() {
        assert_eq!(
            subtitle_export_note(SubtitleFormat::Srt, 2, 0),
            "字幕 (SRT) を書き出しました: 2 件"
        );
        assert_eq!(
            subtitle_export_note(SubtitleFormat::Vtt, 2, 1),
            "字幕 (VTT) を書き出しました: 2 件（1 件は文字起こしなし）"
        );
        assert_eq!(
            subtitle_export_note(SubtitleFormat::Srt, 0, 3),
            "字幕 (SRT): 文字起こしのある動画がありませんでした"
        );
    }

    #[test]
    fn transcript_index_builds_and_refreshes_from_hub_sidecars() {
        let dir = std::env::temp_dir().join(format!("vha-transcript-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let hub = json!({ "hubName": "demo" });
        let hub_path = dir.join("demo.vha2").to_string_lossy().to_string();
        let asset = dir.join("vha-demo");
        let transcript = vha_core::transcript::TranscriptFile {
            segments: vec![vha_core::transcript::Segment {
                text: "Hello World".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        vha_core::transcript::save_transcript(&asset, "aaa", &transcript).expect("save");

        let index = transcript_index_for(&hub_path, &hub).expect("index");
        assert_eq!(index.get("aaa").map(String::as_str), Some("hello world"));

        // A finished transcription refreshes one entry in place.
        let updated = vha_core::transcript::TranscriptFile {
            segments: vec![vha_core::transcript::Segment {
                text: "Updated Text".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        vha_core::transcript::save_transcript(&asset, "aaa", &updated).expect("save updated");
        let mut index = index;
        refresh_transcript_index(&mut index, &hub_path, &hub, "aaa");
        assert_eq!(index.get("aaa").map(String::as_str), Some("updated text"));

        // A removed sidecar drops the entry.
        std::fs::remove_file(vha_core::transcript::transcript_path(&asset, "aaa"))
            .expect("remove sidecar");
        refresh_transcript_index(&mut index, &hub_path, &hub, "aaa");
        assert!(index.is_empty());

        // An unknown hub folder leaves the index unchanged.
        let mut untouched = std::collections::HashMap::from([("keep".to_string(), "x".to_string())]);
        refresh_transcript_index(&mut untouched, "", &hub, "aaa");
        assert_eq!(untouched.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
