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

use crate::bins::BinsFile;
use crate::contact_sheet::{
    SHEET_COLUMNS, SHEET_GAP, SHEET_TILE_H, SHEET_TILE_W, compose_sheet, load_thumbnail, save_sheet,
};
use crate::export::csv::{input_dir_paths, metadata_csv};
use crate::export::nfo::{nfo_export_note, write_nfo_files};
use crate::i18n::{t, t_args};
use crate::metadata_write::{
    metadata_targets, metadata_write_note, output_dir_is_source_dir, write_metadata_targets,
};
use crate::persons::{
    PersonVm, crop_kind_for, display_crop_face_ids, persons_from_payload, sidebar_person_ids,
};
use crate::playlists::{
    Playlist, PlaylistItem, PlaylistsFile, add_item, contains_path, unique_name,
};
use crate::protocol::{face_crop_url, media_url};
use crate::query::{
    DupMode, GridRow, RangeState, SortMode, TokenMode, apply_duplicate_filter,
    folder_token_matches, folder_view, fuzzy_rank, in_strict_range, magic_matches, sort_items,
    sort_rows, starts_with_matches, token_set_substring_matches, transcript_matches,
};
use crate::smart_bins::{FilterSnapshot, SmartBinsFile};
use crate::tags::{
    TagMutation, display_tags, item_matches_tag_filters, manual_tag_suggestion,
};

mod bins_panel;
mod duplicates_panel;
mod export_ui;
mod filters;
mod grid;
mod lookup_panel;
mod meta_editor;
mod playlists_panel;
mod semantic_ui;
mod series_panel;
mod smart_bins_panel;
mod tiles;

use self::bins_panel::BinsPanel;
use self::lookup_panel::LookupPanel;
use self::series_panel::SeriesPanel;
use self::duplicates_panel::DuplicatesPanel;
pub(crate) use self::export_ui::{
    EngineClick, EngineLoadState, TranscriptionEvent, TranscriptionProgress, engine_click,
    engine_load_finished, refresh_transcript_index, transcript_index_for,
    transcription_event_applied, transcription_progress_text,
};
pub(crate) use self::semantic_ui::{
    SemanticEvent, SemanticProgress, refresh_semantic_index, semantic_event_applied,
    semantic_index_for, semantic_progress_text,
};
use self::semantic_ui::{
    active_semantic_vector, semantic_queue, semantic_scores, similar_target_label,
    sort_by_similarity,
};
use self::export_ui::{
    CONTACT_SHEET_MAX_TILES, SubtitleFormat, contact_sheet_batch, contact_sheet_sources,
    reveal_in_file_manager, start_subtitle_export, transcription_queue,
};
use self::filters::TagFilterRow;
pub(crate) use self::grid::ViewMode;
pub(crate) use self::grid::{TILE_W, next_tile_width, seek_time_for_thumb};
use self::grid::{
    FILM_IMG_H, FULL_IMG_H, FULL_VIEWPORT_H, GRID_COLUMNS, VISIBLE_ROWS, default_screen_fraction,
    effective_film_row_width, filmstrip_bg_pos_x_px, filmstrip_thumb_index_from_x,
    folder_stage_active, full_computed_width, full_prefix_heights, full_row_height,
    full_strip_rows, full_thumb_index_at, full_title_height, full_visible_window, grid_columns_for,
    grid_geometry, grid_viewport_height, pan_fraction_from_x, row_file_indices,
    thumb_index_from_frac, thumbnail_image_width, thumbnail_row_height, trace_film, visible_range,
    visible_rows_for,
};
use self::meta_editor::{ExtendedPropertiesEditor, MetaEditor};
use self::playlists_panel::{
    PlaylistPanel, copy_playlist_thumbnails, new_playlist_id, persist_playlists,
    playlist_item_from_grid_item,
};
pub(crate) use self::playlists_panel::hub_asset_folder;
use self::smart_bins_panel::SmartBinsPanel;
pub use self::tiles::{GridItem, map_images};
pub(crate) use self::tiles::photo_indices;
use self::tiles::{
    FolderFilesRow, FolderTile, UpFilesRow, UpTile, file_row_duration_label, file_row_is_favorite,
    file_row_resolution, file_row_size_label,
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
        tag_note.set(Some((displayed_index, t("home.meta.tagExists"))));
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
    /// One star value for several hub indices (bulk favorite toggle
    /// and the menu's group star buttons): the App applies all of
    /// them to one hub clone and saves once.
    SetStarsMany { indices: Vec<usize>, stars: f64 },
    SetYear { index: usize, year: Option<i64> },
    SetNotes { index: usize, notes: String },
    SetDefaultScreen { index: usize, thumb_index: usize },
    Rename { index: usize, new_file_name: String },
    ReplaceThumbnail { index: usize },
    /// Merge tag/star/play-count/notes metadata of duplicate copies
    /// into one keeper (hub `images` indices), then save once.
    MergeDuplicates { keeper: usize, others: Vec<usize> },
    /// Metadata lookup apply: the catalogue title (clean name) and year
    /// for one hub element, applied together and saved once.
    SetLookupMetadata { index: usize, clean_name: String, year: Option<i64> },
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

/// Apply one star value to every index in `indices` on the same hub
/// value (bulk favorite/star gestures). Out-of-range and non-object
/// indices are ignored exactly like [`set_stars`]. Returns true when
/// at least one element changed.
pub(crate) fn set_stars_many(hub: &mut Value, indices: &[usize], stars: f64) -> bool {
    let mut changed = false;
    for &index in indices {
        changed |= set_stars(hub, index, stars);
    }
    changed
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

/// Store `cleanName` on `hub.images[image_index]` (the metadata
/// lookup apply: the catalogue title without touching the file name).
/// Returns true only when the stored value changed; bad targets are
/// no-ops.
pub(crate) fn set_clean_name(hub: &mut Value, image_index: usize, clean_name: &str) -> bool {
    let Some(image) = meta_image_object_mut(hub, image_index) else {
        return false;
    };
    if image.get("cleanName").and_then(Value::as_str) == Some(clean_name) {
        return false;
    }
    image.insert(
        "cleanName".to_string(),
        Value::String(clean_name.to_string()),
    );
    true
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
        "RIGHTCLICK.errorFileNameExists" => t("home.rename.errorExists"),
        "RIGHTCLICK.errorFileNotFound" => t("home.rename.errorNotFound"),
        // Core emits one generic key for every remaining fs error, so
        // the copy names the two causes a user can actually act on
        // instead of a bare generic failure (UI review HIGH: an
        // error that names no way to recover).
        "RIGHTCLICK.errorSomeError" => t("home.rename.errorSome"),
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

/// --- Query pipeline (Phase 3 Slice 7, extracted Task 5) ---
/// Order: the pre-existing search/person/tag stage first (the main
/// search ALWAYS uses the slice-3 fields — ruling (a) reverted
/// Task 2's magic semantics switch), then in Angular
/// `home.component.html` order: playlistOnly → favoritesOnly →
/// hideOffline → folder/file token sets → notes tokens → magic
/// (its own stage + string) → regex → fuzzy → startsWith →
/// duplicates (Length→Size→Hash) → ranges → sort. Token sets apply
/// as-is like the tag sets (empty = pass; the settings toggle-off
/// gesture clears a set — no double-gating here). The
/// magic/regex/fuzzy/startsWith strings are toggle-gated (spec
/// Goal 6; Angular clears magic/fuzzy/startsWith strings on
/// toggle-off). This is the verbatim render body, parametrized by
/// [`QueryPipelineInput`] so each stage is unit-testable without a
/// component; `query.rs` predicates/sort stay where they are.
pub(crate) struct QueryPipelineInput<'a> {
    pub items: &'a [GridItem],
    pub query: &'a str,
    pub person_filter: &'a str,
    pub persons: &'a [PersonVm],
    pub manual_tags_on: bool,
    pub auto_file_on: bool,
    pub auto_folder_on: bool,
    pub tag_colors: &'a Value,
    pub tag_union: &'a [String],
    pub tag_intersection: &'a [String],
    pub tag_exclusion: &'a [String],
    pub playlist_only_on: bool,
    pub favorites_only_on: bool,
    pub hide_offline_on: bool,
    pub connected_sources: &'a std::collections::HashSet<i64>,
    pub folder_union: &'a [String],
    pub folder_intersection: &'a [String],
    pub folder_exclusion: &'a [String],
    pub file_union: &'a [String],
    pub file_intersection: &'a [String],
    pub file_exclusion: &'a [String],
    pub notes_tokens: &'a [String],
    pub transcript_tokens: &'a [String],
    pub transcript_index: &'a std::collections::HashMap<String, String>,
    pub extended_properties: &'a crate::extended_properties::ExtendedPropertiesFile,
    pub extended_tokens: &'a [String],
    pub magic_on: bool,
    pub magic_string: &'a str,
    pub regex_on: bool,
    pub regex_query: &'a str,
    pub fuzzy_on: bool,
    pub fuzzy_query: &'a str,
    pub starts_with_on: bool,
    pub starts_with_query: &'a str,
    pub dup_length_on: bool,
    pub dup_size_on: bool,
    pub dup_hash_on: bool,
    pub duration_filter_on: bool,
    pub duration_range: RangeState,
    pub size_filter_on: bool,
    pub size_range: RangeState,
    pub times_played_filter_on: bool,
    pub times_played_range: RangeState,
    pub year_filter_on: bool,
    pub year_range: RangeState,
    pub resolution_filter_on: bool,
    pub resolution_range: RangeState,
    pub star_filter_on: bool,
    pub star_range: RangeState,
    pub semantic_on: bool,
    pub semantic_query: &'a str,
    pub similar_target: Option<&'a str>,
    pub semantic_embedding: Option<&'a (String, Arc<Vec<f32>>)>,
    pub semantic_index: &'a std::collections::HashMap<String, vha_core::semantic::SemanticEntry>,
    pub sort_mode: SortMode,
    pub sort_shuffle_seed: u64,
    pub mode: ViewMode,
    pub show_folders: bool,
    pub randomize_folders_screenshots: bool,
    pub nav_path: &'a str,
}

pub(crate) struct QueryPipelineOutput {
    /// Display rows after every stage including the folder stage and
    /// the sort; the exact `rows` value the render consumed before.
    pub rows: Vec<GridRow>,
    /// `filtered.len()` before sorting (Angular countPipe position;
    /// sorting never changes the count).
    pub filtered_count: usize,
    /// Whether the folder stage applied; the render gates the
    /// breadcrumb affordances on it.
    pub folder_active: bool,
    /// `filters.regex_on && regex_pattern_is_invalid(...)`: drives
    /// the regex input error note (and repeats the `use_effect` sync
    /// from `filters.regex_query`, unchanged).
    pub regex_is_error: bool,
    /// Any duplicate toggle on; the toolbar sort control is disabled
    /// while this holds.
    pub any_dup_on: bool,
}

pub(crate) fn run_query_pipeline(input: &QueryPipelineInput<'_>) -> QueryPipelineOutput {
    let mut filtered: Vec<GridItem> = input
        .items
        .iter()
        .filter(|item| {
            matches_search(item, input.query)
                && matches_person_filter(&item.hash, input.person_filter, input.persons)
                && matches_tag_filters_for_item(
                    item,
                    input.manual_tags_on,
                    input.auto_file_on,
                    input.auto_folder_on,
                    input.tag_colors,
                    input.tag_union,
                    input.tag_intersection,
                    input.tag_exclusion,
                )
        })
        .cloned()
        .collect();
    if input.playlist_only_on {
        filtered.retain(|item| item.playlist.is_some());
    }
    if input.favorites_only_on {
        filtered.retain(|item| item.stars == 5.5);
    }
    if input.hide_offline_on {
        filtered.retain(|item| input.connected_sources.contains(&(item.input_source as i64)));
    }
    filtered.retain(|item| {
        folder_token_matches(&item.partial_path, input.folder_union, TokenMode::Union)
            && folder_token_matches(
                &item.partial_path,
                input.folder_intersection,
                TokenMode::Intersection,
            )
            && folder_token_matches(
                &item.partial_path,
                input.folder_exclusion,
                TokenMode::Exclusion,
            )
            && file_notes_token_matches(item, &item.file_name, input.file_union, TokenMode::Union)
            && file_notes_token_matches(
                item,
                &item.file_name,
                input.file_intersection,
                TokenMode::Intersection,
            )
            && file_notes_token_matches(
                item,
                &item.file_name,
                input.file_exclusion,
                TokenMode::Exclusion,
            )
            && file_notes_token_matches(item, &item.notes, input.notes_tokens, TokenMode::Intersection)
    });
    // Transcript tokens (AND, case-insensitive substrings over the
    // lowercased sidecar text indexed for this hub): an item without a
    // transcript never matches a non-empty token set.
    filtered.retain(|item| {
        transcript_matches(
            input.transcript_index.get(&item.hash).map(String::as_str),
            input.transcript_tokens,
        )
    });
    // Extended properties (`key=value` AND tokens over the open hub's
    // sidecar entries): an item with no properties only matches an
    // empty token set (see `filter_matches`).
    filtered.retain(|item| {
        crate::extended_properties::filter_matches(
            input.extended_properties.for_hash(&item.hash),
            input.extended_tokens,
        )
    });
    // Magic (toggle-gated, ruling (a)): its OWN stage over its own
    // string, independent of the main search above. Person display
    // names per video hash: `persons_from_payload` display names
    // (incl. `Person N` fallback) of every person whose
    // `video_hashes` contains the item hash — the shell's reverse
    // index for Angular's per-item `persons` ids. Built only when
    // magic can engage.
    if input.magic_on && !input.magic_string.is_empty() {
        let mut magic_names_by_hash: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        for person in input.persons {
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
                input.transcript_index.get(&item.hash).map(String::as_str),
                input.magic_string,
            )
        });
    }
    // Regex (toggle-gated): compiled once per call; invalid ⇒
    // pass-all (compiled stays None) with the error note shown at
    // the regex input in the filters panel below.
    let regex_compiled = if input.regex_on {
        compile_regex_pattern(input.regex_query)
    } else {
        None
    };
    let regex_is_error = input.regex_on && regex_pattern_is_invalid(input.regex_query);
    if let Some(compiled) = &regex_compiled {
        filtered.retain(|item| compiled.is_match(&item.file_name));
    }
    // Fuzzy (toggle-gated): when engaged (>= 3 chars, Some), its
    // score order replaces the input order and sorting is skipped
    // below. Later retain stages preserve that order.
    let mut fuzzy_active = false;
    if input.fuzzy_on && input.fuzzy_query.chars().count() >= 3 {
        // fuzzy_rank consumes the vec; its None path (query < 3) is
        // excluded by the gate above, so the None arm is unreachable
        // but must still produce a vec for the compiler.
        match fuzzy_rank(filtered, input.fuzzy_query) {
            Some(ranked) => {
                filtered = ranked;
                fuzzy_active = true;
            }
            None => filtered = Vec::new(),
        }
    }
    if input.starts_with_on {
        filtered.retain(|item| starts_with_matches(&item.clean_name, input.starts_with_query));
    }
    // Duplicates (Angular order Length→Size→Hash when several are
    // on); sorting is skipped while any duplicate toggle is on.
    let any_dup_on = input.dup_length_on || input.dup_size_on || input.dup_hash_on;
    if input.dup_length_on {
        filtered = apply_duplicate_filter(filtered, DupMode::Length);
    }
    if input.dup_size_on {
        filtered = apply_duplicate_filter(filtered, DupMode::Size);
    }
    if input.dup_hash_on {
        filtered = apply_duplicate_filter(filtered, DupMode::Hash);
    }
    // Ranges (only when their toggles are on; strict bounds).
    // timesPlayed's right bound gets +1 per the Angular pipe;
    // a missing year never matches; star uses the pipe's
    // `stars || 0.5` value (0 ⇒ 0.5 sentinel).
    if input.duration_filter_on {
        filtered.retain(|item| in_strict_range(item.duration, &input.duration_range));
    }
    if input.size_filter_on {
        filtered.retain(|item| in_strict_range(item.file_size as f64, &input.size_range));
    }
    if input.times_played_filter_on {
        let range = RangeState {
            left: input.times_played_range.left,
            right: input.times_played_range.right + 1.0,
        };
        filtered.retain(|item| in_strict_range(item.times_played as f64, &range));
    }
    if input.year_filter_on {
        let range = input.year_range;
        filtered.retain(|item| {
            item.year
                .map(|year| in_strict_range(year as f64, &range))
                .unwrap_or(false)
        });
    }
    if input.resolution_filter_on {
        filtered.retain(|item| in_strict_range(item.res_bucket, &input.resolution_range));
    }
    if input.star_filter_on {
        let range = input.star_range;
        filtered.retain(|item| {
            let value = if item.stars == 0.0 { 0.5 } else { item.stars };
            in_strict_range(value, &range)
        });
    }
    // Semantic search (embedding-based): the active query vector is the
    // context-menu similar target when set, else the cached text
    // embedding (only while it still matches the input). Items without a
    // stored embedding are excluded while a query is active; an empty
    // query passes everything (AND with the filters above).
    let semantic_vector_now = if input.semantic_on {
        active_semantic_vector(
            input.semantic_query,
            input.similar_target,
            input.semantic_embedding,
            input.semantic_index,
        )
    } else {
        None
    };
    let semantic_scores_now: Option<std::collections::HashMap<String, f64>> = semantic_vector_now
        .as_deref()
        .map(|query| semantic_scores(query, input.semantic_index));
    if let Some(scores) = &semantic_scores_now {
        filtered.retain(|item| scores.contains_key(&item.hash));
        // Similarity sort is meaningful only with a query; without one
        // the sort stage keeps the traditional order (Similarity is a
        // no-op there, like Default).
        if input.sort_mode == SortMode::Similarity {
            sort_by_similarity(&mut filtered, scores);
        }
    }
    // Toolbar count = filtered length before sorting (Angular
    // countPipe position; sorting never changes the count). The
    // count stays pre-folder-collapse: folder synthetics never
    // change it.
    let filtered_count = filtered.len();
    let folder_active = folder_stage_active(input.show_folders, input.mode);
    // Folder stage (Slice 8, Task 2): AFTER the count, BEFORE
    // sorting, only when showFolders is on in a folder-capable
    // view (`folder_stage_active` — the {Thumbnail, Files, Clips}
    // set). Sorting then operates on rows
    // (`sort_rows`, UP pinned first); without folders the existing
    // file sort applies unchanged. Either sort is skipped while
    // any duplicate toggle is on or fuzzy is active (the fuzzy /
    // duplicate order stands).
    let rows: Vec<GridRow> = if folder_active {
        let mut folded = folder_view(filtered, input.nav_path, input.randomize_folders_screenshots);
        if !any_dup_on && !fuzzy_active {
            sort_rows(&mut folded, input.sort_mode, input.sort_shuffle_seed);
        }
        folded
    } else {
        let mut files = filtered;
        if !any_dup_on && !fuzzy_active {
            sort_items(&mut files, input.sort_mode, input.sort_shuffle_seed);
        }
        files.into_iter().map(GridRow::File).collect()
    };
    QueryPipelineOutput {
        rows,
        filtered_count,
        folder_active,
        regex_is_error,
        any_dup_on,
    }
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
    /// `appState.semanticSearchEnabled` gate for the semantic filter row
    /// and the similar-video menu entry.
    pub semantic_on: bool,
    /// App-owned semantic search text; its embedding is computed by the
    /// App (debounced) and cached in `semantic_embedding`.
    pub semantic_query: Signal<String>,
    /// App-owned similar-to target hash (context menu). Kept apart from
    /// the text so its saved vector is used with no inference.
    pub similar_target: Signal<Option<String>>,
    /// App-owned cached query embedding `(text it was computed from,
    /// vector)`; a cache whose text no longer matches is ignored.
    pub semantic_embedding: Signal<Option<(String, Arc<Vec<f32>>)>>,
    /// Reports semantic input edits to the App (debounced embedding).
    pub on_semantic_query: EventHandler<String>,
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
    /// transcription. Behind an Arc so passing it around is cheap.
    transcript_index: Signal<Arc<std::collections::HashMap<String, String>>>,
    /// App-owned transcript filter tokens (AND, whitespace-separated
    /// substrings).
    transcript_tokens: Signal<Vec<String>>,
    /// App-owned semantic embedding index (hash -> saved embedding),
    /// rebuilt on hub open and refreshed per indexed item. Behind an
    /// Arc so passing it around is cheap.
    semantic_index: Signal<Arc<std::collections::HashMap<String, vha_core::semantic::SemanticEntry>>>,
    /// Queue a semantic embedding index run (toolbar button):
    /// `(hash, thumbnail file)` pairs.
    on_semantic_index: EventHandler<Vec<(String, PathBuf)>>,
    /// App-owned extended properties for the open hub (sidecar-backed,
    /// hash-keyed): the filter stage, the details-pane editor and the
    /// CSV export read it.
    extended_properties: Signal<crate::extended_properties::ExtendedPropertiesFile>,
    /// App-owned extended-property filter tokens (`key=value`, AND).
    extended_property_tokens: Signal<Vec<String>>,
    /// App-owned callback for one editor gesture: `(hash, key,
    /// Some(value))` stores or replaces a property, `None` removes it;
    /// the App applies it to the sidecar and saves once.
    on_extended_properties_set: EventHandler<(String, String, Option<String>)>,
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
    /// App-owned series hierarchy (loaded once at startup beside
    /// settings). The Series panel and the metadata lookup mutate and
    /// persist it through `series_panel::apply_series_change`.
    series: Signal<crate::series::SeriesFile>,
    /// True when `series.json` failed to load: every series save is
    /// refused so a malformed file is never overwritten.
    series_load_failed: Signal<bool>,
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
                //
                // Dioxus cannot tell the JS side when the Rust `Eval`
                // is dropped, so a remount's old observer would leak.
                // Instead each eval takes a generation number, the
                // previous generation's cleanup (observer + resize
                // listener) runs before the new one attaches, and the
                // generation flag stops stale pushes and retry timers.
                // shortcut: an observer whose component is discarded
                // without a remount is never disconnected (cleanup
                // runs only when the next generation starts), upgrade
                // if evals ever get a drop hook.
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
                    const generation = (window.__vhaGridViewportGeneration || 0) + 1;
                    window.__vhaGridViewportGeneration = generation;
                    const isCurrent = () => window.__vhaGridViewportGeneration === generation;
                    if (window.__vhaGridViewportCleanup) {
                        window.__vhaGridViewportCleanup();
                        window.__vhaGridViewportCleanup = null;
                    }
                    const attach = () => {
                        if (!isCurrent()) { return; }
                        const el = document.getElementById('grid-scroller');
                        if (!el) { setTimeout(attach, 250); return; }
                        const push = () => {
                            if (!isCurrent()) { return; }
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
                        window.__vhaGridViewportCleanup = () => {
                            ro.disconnect();
                            window.removeEventListener('resize', push);
                        };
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
    // Bins-panel open state lives here (not inside BinsPanel) so the
    // panel's hub prop is cloned only while the panel is open: props
    // are built eagerly on every Home render.
    let bins_panel_open = use_signal(|| false);
    // Series-panel open state (same shape as the Bins panel) and the
    // metadata lookup target: `Some(hub index)` while its dialog is up,
    // set by the context-menu item or the details-pane button.
    let series_panel_open = use_signal(|| false);
    let lookup_target = use_signal(|| None::<usize>);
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
                p { {t("home.noHubOpen")} }
                button {
                    class: "btn",
                    onclick: move |_| on_open_hub.call(()),
                    {t("home.openHub")}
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
    // Query pipeline snapshot (Task 5): every Signal the render
    // body read is cloned HERE, in the original read order, and the
    // pure `run_query_pipeline` runs the verbatim stage sequence
    // (see its doc comment). The locals the toolbar/grid still use
    // (`union_now`, `extended_properties_now`, `semantic_index_now`,
    // `transcript_index_now`, `nav_path_now`) were read at their
    // original sites and are now read once here and shared — a
    // Signal read is idempotent within one render, so sharing the
    // snapshot changes nothing.
    let mode = *view_mode.read();
    let show_folders_now = *show_folders.read();
    let nav_path_now = folder_path.read().clone();
    let folder_union_now = filters.folder_union.read().clone();
    let folder_intersection_now = filters.folder_intersection.read().clone();
    let folder_exclusion_now = filters.folder_exclusion.read().clone();
    let file_union_now = filters.file_union.read().clone();
    let file_intersection_now = filters.file_intersection.read().clone();
    let file_exclusion_now = filters.file_exclusion.read().clone();
    let notes_now = filters.notes_tokens.read().clone();
    let transcript_tokens_now = transcript_tokens.read().clone();
    let transcript_index_now = transcript_index.read().clone();
    let extended_tokens_now = extended_property_tokens.read().clone();
    let extended_properties_now = extended_properties.read().clone();
    let magic_now = filters.magic_string.read().clone();
    let regex_now_text_snapshot = filters.regex_query.read().clone();
    let fuzzy_now_text_snapshot = filters.fuzzy_query.read().clone();
    let starts_with_now_text_snapshot = filters.starts_with_query.read().clone();
    // Hide-offline only: clone the connected set solely when the
    // toggle would retain on it (an always-clone also subscribes
    // the component to the Signal every render). Off ⇒ empty set,
    // which the pipeline only consults under the same toggle.
    let connected_now = if filters.hide_offline_on {
        filters.connected_sources.read().clone()
    } else {
        std::collections::HashSet::new()
    };
    let semantic_text_now = filters.semantic_query.read().clone();
    let similar_now = filters.similar_target.read().clone();
    let semantic_embedding_now = filters.semantic_embedding.read().clone();
    let semantic_index_now = semantic_index.read().clone();
    let sort_mode_now = *filters.sort_mode.read();
    let sort_shuffle_seed_now = *filters.sort_shuffle_seed.read();
    let duration_range_now = *filters.duration_range.read();
    let size_range_now = *filters.size_range.read();
    let times_played_range_now = *filters.times_played_range.read();
    let year_range_now = *filters.year_range.read();
    let resolution_range_now = *filters.resolution_range.read();
    let star_range_now = *filters.star_range.read();
    let pipeline_out = run_query_pipeline(&QueryPipelineInput {
        items: &items,
        query: &query_now,
        person_filter: &person_filter_now,
        persons: &persons,
        manual_tags_on,
        auto_file_on,
        auto_folder_on,
        tag_colors: &tag_colors,
        tag_union: &union_now,
        tag_intersection: &intersection_now,
        tag_exclusion: &exclusion_now,
        playlist_only_on: filters.playlist_only_on,
        favorites_only_on: filters.favorites_only_on,
        hide_offline_on: filters.hide_offline_on,
        connected_sources: &connected_now,
        folder_union: &folder_union_now,
        folder_intersection: &folder_intersection_now,
        folder_exclusion: &folder_exclusion_now,
        file_union: &file_union_now,
        file_intersection: &file_intersection_now,
        file_exclusion: &file_exclusion_now,
        notes_tokens: &notes_now,
        transcript_tokens: &transcript_tokens_now,
        transcript_index: &transcript_index_now,
        extended_properties: &extended_properties_now,
        extended_tokens: &extended_tokens_now,
        magic_on: filters.magic_on,
        magic_string: &magic_now,
        regex_on: filters.regex_on,
        regex_query: &regex_now_text_snapshot,
        fuzzy_on: filters.fuzzy_on,
        fuzzy_query: &fuzzy_now_text_snapshot,
        starts_with_on: filters.starts_with_on,
        starts_with_query: &starts_with_now_text_snapshot,
        dup_length_on: filters.dup_length_on,
        dup_size_on: filters.dup_size_on,
        dup_hash_on: filters.dup_hash_on,
        duration_filter_on: filters.duration_filter_on,
        duration_range: duration_range_now,
        size_filter_on: filters.size_filter_on,
        size_range: size_range_now,
        times_played_filter_on: filters.times_played_filter_on,
        times_played_range: times_played_range_now,
        year_filter_on: filters.year_filter_on,
        year_range: year_range_now,
        resolution_filter_on: filters.resolution_filter_on,
        resolution_range: resolution_range_now,
        star_filter_on: filters.star_filter_on,
        star_range: star_range_now,
        semantic_on: filters.semantic_on,
        semantic_query: &semantic_text_now,
        similar_target: similar_now.as_deref(),
        semantic_embedding: semantic_embedding_now.as_ref(),
        semantic_index: &semantic_index_now,
        sort_mode: sort_mode_now,
        sort_shuffle_seed: sort_shuffle_seed_now,
        mode,
        show_folders: show_folders_now,
        randomize_folders_screenshots: display.randomize_folders_screenshots,
        nav_path: &nav_path_now,
    });
    let rows = pipeline_out.rows;
    let filtered_count = pipeline_out.filtered_count;
    let folder_active = pipeline_out.folder_active;
    let regex_is_error = pipeline_out.regex_is_error;
    let any_dup_on = pipeline_out.any_dup_on;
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
        .unwrap_or_else(|| t("home.inputSourceMissing"));
    // Metadata lookup dialog target: re-derived every render so a hub
    // mutation (title/year apply) refreshes its item.
    let lookup_item = lookup_target
        .read()
        .and_then(|index| items.iter().find(|item| item.index == index).cloned());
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
                None => Err(t("home.hubFolderUnknown")),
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
    let mut sort_entries: Vec<(SortMode, String)> =
        vec![(SortMode::Default, t("home.sort.default"))];
    if filters.sort_opt_alphabetical {
        sort_entries.push((SortMode::AlphabetAsc, t("home.sort.nameAsc")));
        sort_entries.push((SortMode::AlphabetDesc, t("home.sort.nameDesc")));
    }
    if filters.sort_opt_alphabetical2 {
        sort_entries.push((SortMode::AlphabetAsc2, t("home.sort.name2Asc")));
        sort_entries.push((SortMode::AlphabetDesc2, t("home.sort.name2Desc")));
    }
    if filters.sort_opt_time {
        sort_entries.push((SortMode::TimeAsc, t("home.sort.lengthAsc")));
        sort_entries.push((SortMode::TimeDesc, t("home.sort.lengthDesc")));
    }
    if filters.sort_opt_size {
        sort_entries.push((SortMode::SizeAsc, t("home.sort.sizeAsc")));
        sort_entries.push((SortMode::SizeDesc, t("home.sort.sizeDesc")));
    }
    if filters.sort_opt_last_played {
        sort_entries.push((SortMode::LastPlayedAsc, t("home.sort.lastPlayedAsc")));
        sort_entries.push((SortMode::LastPlayedDesc, t("home.sort.lastPlayedDesc")));
    }
    if filters.sort_opt_times_played {
        sort_entries.push((SortMode::TimesPlayedAsc, t("home.sort.timesPlayedAsc")));
        sort_entries.push((SortMode::TimesPlayedDesc, t("home.sort.timesPlayedDesc")));
    }
    if filters.sort_opt_star {
        sort_entries.push((SortMode::StarAsc, t("home.sort.starAsc")));
        sort_entries.push((SortMode::StarDesc, t("home.sort.starDesc")));
    }
    if filters.sort_opt_year {
        sort_entries.push((SortMode::YearAsc, t("home.sort.yearAsc")));
        sort_entries.push((SortMode::YearDesc, t("home.sort.yearDesc")));
    }
    if filters.sort_opt_modified {
        sort_entries.push((SortMode::ModifiedAsc, t("home.sort.modifiedAsc")));
        sort_entries.push((SortMode::ModifiedDesc, t("home.sort.modifiedDesc")));
    }
    if filters.sort_opt_created {
        sort_entries.push((SortMode::CreatedAsc, t("home.sort.createdAsc")));
        sort_entries.push((SortMode::CreatedDesc, t("home.sort.createdDesc")));
    }
    if filters.sort_opt_tags {
        sort_entries.push((SortMode::TagsAsc, t("home.sort.tagsAsc")));
        sort_entries.push((SortMode::TagsDesc, t("home.sort.tagsDesc")));
    }
    if filters.sort_opt_aspect_ratio {
        sort_entries.push((SortMode::AspectAsc, t("home.sort.aspectAsc")));
        sort_entries.push((SortMode::AspectDesc, t("home.sort.aspectDesc")));
    }
    if filters.sort_opt_folder_size {
        sort_entries.push((SortMode::FolderSizeAsc, t("home.sort.folderCountAsc")));
        sort_entries.push((SortMode::FolderSizeDesc, t("home.sort.folderCountDesc")));
    }
    if filters.sort_opt_fps {
        sort_entries.push((SortMode::FpsAsc, t("home.sort.fpsAsc")));
        sort_entries.push((SortMode::FpsDesc, t("home.sort.fpsDesc")));
    }
    if filters.sort_opt_playlist {
        sort_entries.push((SortMode::PlaylistAsc, t("home.sort.playlistAsc")));
        sort_entries.push((SortMode::PlaylistDesc, t("home.sort.playlistDesc")));
    }
    sort_entries.push((SortMode::Similarity, t("home.sort.similarity")));
    sort_entries.push((SortMode::Random, t("home.sort.random")));
    if !sort_entries.iter().any(|(mode, _)| *mode == sort_mode_now) {
        sort_entries.push((sort_mode_now, sort_mode_now.to_setting().to_string()));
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
    let regex_now_text = regex_now_text_snapshot.clone();
    let fuzzy_now_text = fuzzy_now_text_snapshot.clone();
    let starts_with_now_text = starts_with_now_text_snapshot.clone();
    // Range rows: (input-id prefix, label, toggle-on, current
    // bounds, left-clear default, Signal). Left-clear defaults
    // per ruling (d): 0 everywhere except timesPlayed (-1).
    let range_specs: Vec<(
        &'static str,
        String,
        bool,
        RangeState,
        f64,
        Signal<RangeState>,
    )> = vec![
        (
            "duration",
            t("home.range.duration"),
            filters.duration_filter_on,
            *filters.duration_range.read(),
            0.0,
            filters.duration_range,
        ),
        (
            "size",
            t("home.range.size"),
            filters.size_filter_on,
            *filters.size_range.read(),
            0.0,
            filters.size_range,
        ),
        (
            "timesPlayed",
            t("home.range.timesPlayed"),
            filters.times_played_filter_on,
            *filters.times_played_range.read(),
            -1.0,
            filters.times_played_range,
        ),
        (
            "year",
            t("home.range.year"),
            filters.year_filter_on,
            *filters.year_range.read(),
            0.0,
            filters.year_range,
        ),
        (
            "resolution",
            t("home.range.resolution"),
            filters.resolution_filter_on,
            *filters.resolution_range.read(),
            0.0,
            filters.resolution_range,
        ),
        (
            "star",
            t("home.range.star"),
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
    // Semantic index button inputs: the queue is built on click (it
    // stats every thumbnail, so it must not run per render). The item
    // list sits behind an Arc so the handler capture is a pointer clone.
    let semantic_items = Arc::new(items.clone());
    let semantic_hub = hub_object.clone();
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
    let csv_extended = extended_properties;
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
    // Metadata write: same dialog guard and selection-or-display
    // targets as the subtitle exports; the source path per item comes
    // from the hub snapshot cloned here.
    let metadata_hub = hub_object.clone();
    let metadata_items = items.clone();
    let metadata_display = display_indices.clone();
    let metadata_selection = selection_set.clone();
    let metadata_status = status_note;

    // The popover panels use the hub only in their open view, so clone it
    // only while open (their props are built eagerly every render). The
    // reads also subscribe Home to the open toggles: the panel re-renders
    // itself on open, but only a Home re-render rebuilds this prop.
    let playlist_panel_hub = playlist_panel_open
        .read()
        .then(|| hub_object.clone())
        .unwrap_or(Value::Null);
    let bins_panel_hub = bins_panel_open
        .read()
        .then(|| hub_object.clone())
        .unwrap_or(Value::Null);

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
                    placeholder: t("home.searchPlaceholder"),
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
                        title: t("home.personFilterClear"),
                        onclick: move |_| person_filter.set(String::new()),
                        class: "btn",
                        {t_args("home.personFilterClearLabel", &[("name", &person_filter_label)])}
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
                    {t("home.view.thumbnail")}
                }
                button {
                    onclick: move |_| view_mode.set(ViewMode::Filmstrip),
                    class: "btn",
                    style: if mode == ViewMode::Filmstrip { "font-weight: bold;" } else { "font-weight: normal;" },
                    {t("home.view.filmstrip")}
                }
                button {
                    onclick: move |_| view_mode.set(ViewMode::Clips),
                    class: "btn",
                    style: if mode == ViewMode::Clips { "font-weight: bold;" } else { "font-weight: normal;" },
                    {t("home.view.clips")}
                }
                button {
                    onclick: move |_| view_mode.set(ViewMode::Files),
                    class: "btn",
                    style: if mode == ViewMode::Files { "font-weight: bold;" } else { "font-weight: normal;" },
                    {t("home.view.files")}
                }
                button {
                    onclick: move |_| view_mode.set(ViewMode::Full),
                    class: "btn",
                    style: if mode == ViewMode::Full { "font-weight: bold;" } else { "font-weight: normal;" },
                    {t("home.view.full")}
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
                    {t("home.view.details")}
                }
                button {
                    onclick: move |_| view_mode.set(ViewMode::Details2),
                    class: "btn",
                    style: if mode == ViewMode::Details2 { "font-weight: bold;" } else { "font-weight: normal;" },
                    {t("home.view.details2")}
                }
                button {
                    "aria-label": "batchModeButton",
                    title: t("home.batch.title"),
                    class: "btn",
                    style: if batch_on { "font-weight: bold;" } else { "font-weight: normal;" },
                    onclick: move |_| {
                        let next = !batch_button_on;
                        batch_mode_button.set(next);
                        if !next {
                            batch_selection_button.set(std::collections::HashSet::new());
                        }
                    },
                    {t("home.batch.label")}
                }
                button {
                    "aria-label": "showFolders",
                    title: t("home.folders.title"),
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
                    {t("home.folders.label")}
                }
                PlaylistPanel { playlists, playlists_load_failed, playlist_panel_open, open_playlist, settings, hub: playlist_panel_hub }
                SmartBinsPanel { smart_bins, smart_bins_load_failed, smart_bins_panel_open, current_filter, on_apply_smart_bin }
                BinsPanel { bins, bins_load_failed, panel_open: bins_panel_open, hub_path, hub_object: bins_panel_hub, selection: tag_selection, items: items.clone(), settings }
                SeriesPanel { series, series_load_failed, panel_open: series_panel_open, items: items.clone(), on_open }
                DuplicatesPanel { duplicate_panel_open, duplicate_mode: filters.duplicate_mode, items: items.clone(), delete_confirm, on_meta_mutate }
                button {
                    class: "btn",
                    title: t("home.csv.title"),
                    onclick: move |_| {
                        if *export_dialog_open.read() {
                            return;
                        }
                        export_dialog_open.set(true);
                        let hub = csv_hub.clone();
                        let extended = csv_extended.read().clone();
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
                            let path = handle.path().to_path_buf();
                            let (tx, rx) = tokio::sync::oneshot::channel();
                            std::thread::spawn(move || {
                                let images = hub
                                    .get("images")
                                    .and_then(Value::as_array)
                                    .cloned()
                                    .unwrap_or_default();
                                let csv = metadata_csv(&images, &input_dir_paths(&hub), &extended);
                                let note_text = match std::fs::write(&path, csv.as_bytes()) {
                                    Ok(()) => t_args(
                                        "home.csv.exported",
                                        &[("path", &path.display().to_string())],
                                    ),
                                    Err(error) => t_args(
                                        "home.csv.failed",
                                        &[("error", &error.to_string())],
                                    ),
                                };
                                let _ = tx.send(note_text);
                            });
                            if let Ok(note_text) = rx.await {
                                note.set(note_text);
                            }
                        });
                    },
                    {t("home.csv.button")}
                }
                button {
                    class: "btn",
                    title: t("home.nfo.title"),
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
                            let (tx, rx) = tokio::sync::oneshot::channel();
                            std::thread::spawn(move || {
                                let images = hub
                                    .get("images")
                                    .and_then(Value::as_array)
                                    .cloned()
                                    .unwrap_or_default();
                                let note_text = match write_nfo_files(&root, &images) {
                                    Ok((written, skipped)) => {
                                        nfo_export_note(written, skipped)
                                    }
                                    Err(error) => {
                                        t_args("home.nfo.failed", &[("error", &error.to_string())])
                                    }
                                };
                                let _ = tx.send(note_text);
                            });
                            if let Ok(note_text) = rx.await {
                                note.set(note_text);
                            }
                        });
                    },
                    {t("home.nfo.button")}
                }
                button {
                    class: "btn",
                    title: t("home.metadata.title"),
                    onclick: move |_| {
                        if *export_dialog_open.read() {
                            return;
                        }
                        export_dialog_open.set(true);
                        let hub = metadata_hub.clone();
                        let items_now = metadata_items.clone();
                        let display = metadata_display.clone();
                        let selected = metadata_selection.clone();
                        let mut open = export_dialog_open;
                        let mut note = metadata_status;
                        spawn(async move {
                            let picked = rfd::AsyncFileDialog::new().pick_folder().await;
                            open.set(false);
                            let Some(handle) = picked else { return };
                            let root = handle.path().to_path_buf();
                            let (tx, rx) = tokio::sync::oneshot::channel();
                            std::thread::spawn(move || {
                                let targets =
                                    metadata_targets(&root, &hub, &items_now, &display, &selected);
                                let note_text = if targets.is_empty() {
                                    t("home.metadata.noTargets")
                                } else if targets
                                    .iter()
                                    .any(|target| output_dir_is_source_dir(&target.input, &root))
                                {
                                    t("home.metadata.sameFolder")
                                } else {
                                    let summary = write_metadata_targets(&targets);
                                    metadata_write_note(
                                        summary.written,
                                        summary.skipped,
                                        summary.failed,
                                    )
                                };
                                let _ = tx.send(note_text);
                            });
                            if let Ok(note_text) = rx.await {
                                note.set(note_text);
                            }
                        });
                    },
                    {t("home.metadata.button")}
                }
                button {
                    class: "btn",
                    title: t("home.contactSheet.title"),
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
                                note.set(t("home.contactSheet.noAssetFolder"));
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
                                note.set(t("home.contactSheet.noTargets"));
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
                                t_args(
                                    "home.contactSheet.truncated",
                                    &[("limit", &CONTACT_SHEET_MAX_TILES.to_string())],
                                )
                            } else {
                                String::new()
                            };
                            match save_sheet(handle.path(), &sheet) {
                                Ok(()) => note.set(if skipped > 0 {
                                    t_args(
                                        "home.contactSheet.exportedSkipped",
                                        &[
                                            ("written", &tiles.len().to_string()),
                                            ("skipped", &skipped.to_string()),
                                            ("limit", &limit_note),
                                        ],
                                    )
                                } else {
                                    t_args(
                                        "home.contactSheet.exported",
                                        &[
                                            ("written", &tiles.len().to_string()),
                                            ("limit", &limit_note),
                                        ],
                                    )
                                }),
                                Err(error) => note.set(t_args(
                                    "home.contactSheet.failed",
                                    &[("error", &error.to_string())],
                                )),
                            }
                        });
                    },
                    {t("home.contactSheet.button")}
                }
                button {
                    class: "btn",
                    title: t("home.subtitles.srtTitle"),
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
                    {t("home.subtitles.srt")}
                }
                button {
                    class: "btn",
                    title: t("home.subtitles.vttTitle"),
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
                    {t("home.subtitles.vtt")}
                }
                button {
                    class: "btn",
                    title: t("home.transcribe.title"),
                    onclick: {
                        let queue = transcription_targets.clone();
                        move |_| on_transcribe.call(queue.clone())
                    },
                    {t("home.transcribe.button")}
                }
                button {
                    class: "btn",
                    title: t("home.semantic.title"),
                    onclick: {
                        let queue_items = semantic_items.clone();
                        let queue_hub = semantic_hub.clone();
                        let queue_hub_path = hub_path;
                        move |_| {
                            let queue = hub_asset_folder(&queue_hub_path.read(), &queue_hub)
                                .map(|folder| semantic_queue(queue_items.as_slice(), &folder))
                                .unwrap_or_default();
                            on_semantic_index.call(queue);
                        }
                    },
                    {t("home.semantic.button")}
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
                        label: t("home.filters.tagUnion"),
                        input_id: "tagUnion",
                        placeholder: t("home.filters.tagUnionPlaceholder"),
                        clear_aria: "clear tagUnion",
                        set: filters.tag_union,
                        toggle_on: filters.union_on,
                        mounted_inputs: search_inputs_mounted,
                    }
                    TagFilterRow {
                        key: "tagIntersection",
                        label: t("home.filters.tagIntersection"),
                        input_id: "tagIntersection",
                        placeholder: t("home.filters.tagIntersectionPlaceholder"),
                        clear_aria: "clear tagIntersection",
                        set: filters.tag_intersection,
                        toggle_on: filters.intersection_on,
                        mounted_inputs: search_inputs_mounted,
                    }
                    TagFilterRow {
                        key: "tagExclusion",
                        label: t("home.filters.tagExclusion"),
                        input_id: "tagExclusion",
                        placeholder: t("home.filters.tagExclusionPlaceholder"),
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
                                    span { style: "font-weight: bold;", {t_args("home.batch.selected", &[("count", &selected_count.to_string())])} }
                                    button {
                                        "aria-label": "select all visible",
                                        title: t("home.batch.selectAllTitle"),
                                        class: "btn",
                                        onclick: move |_| {
                                            select_all_selection.set(
                                                select_all_indices.iter().copied().collect(),
                                            );
                                        },
                                        {t("home.batch.selectAll")}
                                    }
                                    button {
                                        "aria-label": "clear batch selection",
                                        title: t("home.batch.clearTitle"),
                                        class: "btn",
                                        onclick: move |_| clear_selection.set(std::collections::HashSet::new()),
                                        {t("home.batch.clear")}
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
                            {t("home.filters.sort")} " "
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
                        span { style: "font-weight: bold; font-size: 12px;", {t("home.filters.magic")} }
                        input {
                            id: "magic",
                            "aria-label": "magic",
                            r#type: "text",
                            placeholder: t("home.filters.magicPlaceholder"),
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
                        span { style: "font-weight: bold; font-size: 12px;", {t("home.filters.regex")} }
                        input {
                            "aria-label": "regex",
                            r#type: "text",
                            placeholder: t("home.filters.regexPlaceholder"),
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
                        span { style: "font-weight: bold; font-size: 12px;", {t("home.filters.fuzzy")} }
                        input {
                            id: "fuzzy",
                            "aria-label": "fuzzy",
                            r#type: "text",
                            placeholder: t("home.filters.fuzzyPlaceholder"),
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
                        span { style: "font-weight: bold; font-size: 12px;", {t("home.filters.startsWith")} }
                        input {
                            "aria-label": "startsWith",
                            r#type: "text",
                            placeholder: t("home.filters.startsWithPlaceholder"),
                            value: "{starts_with_now_text}",
                            oninput: move |e: FormEvent| starts_with_input.set(e.value()),
                            class: "field search-input",
                        }
                    }
                }
                TagFilterRow {
                    key: "folderUnion",
                    label: t("home.filters.folderUnion"),
                    input_id: "folderUnion",
                    placeholder: t("home.filters.folderUnionPlaceholder"),
                    clear_aria: "clear folderUnion",
                    set: filters.folder_union,
                    toggle_on: filters.folder_union_on,
                    mounted_inputs: search_inputs_mounted,
                }
                TagFilterRow {
                    key: "folderIntersection",
                    label: t("home.filters.folderIntersection"),
                    input_id: "folderIntersection",
                    placeholder: t("home.filters.folderIntersectionPlaceholder"),
                    clear_aria: "clear folderIntersection",
                    set: filters.folder_intersection,
                    toggle_on: filters.folder_intersection_on,
                    mounted_inputs: search_inputs_mounted,
                }
                TagFilterRow {
                    key: "folderExclusion",
                    label: t("home.filters.folderExclusion"),
                    input_id: "folderExclusion",
                    placeholder: t("home.filters.folderExclusionPlaceholder"),
                    clear_aria: "clear folderExclusion",
                    set: filters.folder_exclusion,
                    toggle_on: filters.folder_exclusion_on,
                    mounted_inputs: search_inputs_mounted,
                }
                TagFilterRow {
                    key: "fileUnion",
                    label: t("home.filters.fileUnion"),
                    input_id: "fileUnion",
                    placeholder: t("home.filters.fileUnionPlaceholder"),
                    clear_aria: "clear fileUnion",
                    set: filters.file_union,
                    toggle_on: filters.file_union_on,
                    mounted_inputs: search_inputs_mounted,
                }
                TagFilterRow {
                    key: "fileIntersection",
                    label: t("home.filters.fileIntersection"),
                    input_id: "fileIntersection",
                    placeholder: t("home.filters.fileIntersectionPlaceholder"),
                    clear_aria: "clear fileIntersection",
                    set: filters.file_intersection,
                    toggle_on: filters.file_intersection_on,
                    mounted_inputs: search_inputs_mounted,
                }
                TagFilterRow {
                    key: "fileExclusion",
                    label: t("home.filters.fileExclusion"),
                    input_id: "exclude",
                    placeholder: t("home.filters.fileExclusionPlaceholder"),
                    clear_aria: "clear exclude",
                    set: filters.file_exclusion,
                    toggle_on: filters.file_exclusion_on,
                    mounted_inputs: search_inputs_mounted,
                }
                TagFilterRow {
                    key: "videoNotes",
                    label: t("home.filters.videoNotes"),
                    input_id: "videoNotes",
                    placeholder: t("home.filters.videoNotesPlaceholder"),
                    clear_aria: "clear videoNotes",
                    set: filters.notes_tokens,
                    toggle_on: filters.notes_on,
                    mounted_inputs: search_inputs_mounted,
                }
                TagFilterRow {
                    key: "transcript",
                    label: t("home.filters.transcript"),
                    input_id: "transcript",
                    placeholder: t("home.filters.transcriptPlaceholder"),
                    clear_aria: "clear transcript",
                    set: transcript_tokens,
                    toggle_on: true,
                    split_whitespace: true,
                    mounted_inputs: search_inputs_mounted,
                }
                if filters.semantic_on {
                    div { style: "display: flex; gap: 6px; align-items: center; margin-bottom: 4px; flex-wrap: wrap;",
                        span { style: "font-weight: bold; font-size: 12px;", {t("home.filters.semantic")} }
                        input {
                            "aria-label": "semantic search",
                            r#type: "text",
                            placeholder: t("home.filters.semanticPlaceholder"),
                            value: "{semantic_text_now}",
                            oninput: {
                                let mut text_input = filters.semantic_query;
                                let mut similar_clear = filters.similar_target;
                                let report = filters.on_semantic_query;
                                move |e: FormEvent| {
                                    let value = e.value();
                                    text_input.set(value.clone());
                                    // Typing replaces the similar-to mode.
                                    similar_clear.set(None);
                                    report.call(value);
                                }
                            },
                            class: "field search-input",
                        }
                        if let Some(target) = similar_now.clone() {
                            {
                                let label = similar_target_label(&items, &target);
                                let mut similar_clear = filters.similar_target;
                                let mut text_clear = filters.semantic_query;
                                rsx! {
                                    span { class: "meta", {t_args("home.filters.similarTo", &[("label", &label)])} }
                                    button {
                                        class: "btn",
                                        title: t("home.filters.clearSimilar"),
                                        onclick: move |_| {
                                            similar_clear.set(None);
                                            text_clear.set(String::new());
                                        },
                                        "✕"
                                    }
                                }
                            }
                        } else if !semantic_text_now.trim().is_empty()
                            && semantic_embedding_now
                                .as_ref()
                                .is_none_or(|(text, _)| text != &semantic_text_now)
                        {
                            span { class: "meta", {t("home.filters.embedding")} }
                        }
                    }
                }
                TagFilterRow {
                    key: "extendedProperties",
                    label: t("home.filters.extendedProperties"),
                    input_id: "extendedProperties",
                    placeholder: t("home.filters.extendedPropertiesPlaceholder"),
                    clear_aria: "clear extendedProperties",
                    set: extended_property_tokens,
                    toggle_on: true,
                    mounted_inputs: search_inputs_mounted,
                }
                div { style: "display: flex; gap: 12px; align-items: center; flex-wrap: wrap; margin: 6px 0;",
                    for (toggle_key, toggle_label, toggle_checked) in [
                        ("showOnlyFavorites", t("home.filters.favoritesOnly"), filters.favorites_only_on),
                        ("showOnlyPlaylist", t("home.filters.playlistOnly"), filters.playlist_only_on),
                        ("hideOffline", t("home.filters.hideOffline"), filters.hide_offline_on),
                        ("duplicateLength", t("home.filters.duplicateLength"), filters.dup_length_on),
                        ("duplicateSize", t("home.filters.duplicateSize"), filters.dup_size_on),
                        ("duplicateHash", t("home.filters.duplicateHash"), filters.dup_hash_on),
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
                                {t("home.breadcrumb.root")}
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
                            span { style: "font-weight: bold;", {t("home.sidebar.persons")} }
                            button {
                                onclick: move |_| on_view_persons.call(()),
                                class: "btn btn-ghost",
                                {t("home.sidebar.viewAll")}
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
                                        title: t("home.sidebar.personTitle"),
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
                                        "aria-label": t_args("home.sidebar.personFilterAria", &[("name", &row_name_key)]),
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
                                {t("home.personFilterClear")}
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
                                                                title: if files_favorite { t("home.heart.remove") } else { t("home.heart.add") },
                                                                "aria-label": if files_favorite { t("home.heart.remove") } else { t("home.heart.add") },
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
                                                            title: if full_favorite { t("home.heart.remove") } else { t("home.heart.add") },
                                                            "aria-label": if full_favorite { t("home.heart.remove") } else { t("home.heart.add") },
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
                                                            .unwrap_or_else(|| t("home.inputSourceMissing"));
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
                    h3 { style: "margin-top: 0;", {t("home.details.title")} }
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
                            if !item.is_photo {
                                {
                                    // Metadata lookup entry point: the
                                    // context-menu item has the same action.
                                    let mut open_lookup = lookup_target;
                                    let lookup_index = item.index;
                                    rsx! {
                                        button {
                                            class: "btn",
                                            style: "margin-bottom: 8px;",
                                            onclick: move |_| open_lookup.set(Some(lookup_index)),
                                            {t("home.lookup.title")}
                                        }
                                    }
                                }
                            }
                            {
                                // Extended-properties editor (pane only):
                                // the selected item's sidecar entries plus
                                // every key already used in this hub as
                                // datalist suggestions. Each gesture goes
                                // through the App callback, which saves
                                // the sidecar once.
                                let item_hash = item.hash.clone();
                                let item_properties = extended_properties_now
                                    .for_hash(&item_hash)
                                    .map(|props| {
                                        props
                                            .iter()
                                            .map(|(key, value)| (key.clone(), value.clone()))
                                            .collect::<Vec<_>>()
                                    })
                                    .unwrap_or_default();
                                let key_suggestions = extended_properties_now.all_keys();
                                rsx! {
                                    ExtendedPropertiesEditor {
                                        hash: item_hash,
                                        properties: item_properties,
                                        suggestions: key_suggestions,
                                        on_set: on_extended_properties_set,
                                    }
                                }
                            }
                            if let Some(result) = selected_transcript.clone() {
                                div { class: "section",
                                    h3 { style: "margin-top: 0;", {t("home.transcript.title")} }
                                    match result {
                                        Ok(Some(transcript)) if transcript.segments.is_empty() => rsx! {
                                            p { class: "meta", {t("home.transcript.empty")} }
                                        },
                                        Ok(Some(transcript)) => rsx! {
                                            p { class: "meta", {t_args("home.transcript.meta", &[("language", &transcript.language), ("model", &transcript.model)])} }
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
                                                                    title: t("home.transcript.playFromHere"),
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
                                            p { class: "meta", {t("home.transcript.none")} }
                                        },
                                        Err(error) => rsx! {
                                            p { class: "text-danger", {t_args("home.transcript.loadFailed", &[("error", &error)])} }
                                        },
                                    }
                                }
                            }
                        },
                        None => rsx! {
                            p { class: "meta", {t("home.details.noSelection")} }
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
                                            {t("home.chip.resetColor")}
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
                                        {t_args("home.menu.targetCount", &[("count", &context_count.to_string())])}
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
                                            let mut close_lookup = context_menu;
                                            let mut lookup_target_menu = lookup_target;
                                            let mut close_reveal = context_menu;
                                            let mut close_delete = context_menu;
                                            let mut open_delete = delete_confirm;
                                            let delete_targets = context_targets.clone();
                                            let mut close_similar = context_menu;
                                            let similar_hash = menu_hash.clone();
                                            let semantic_index_menu = semantic_index_now.clone();
                                            let mut similar_set = filters.similar_target;
                                            let mut semantic_text_set = filters.semantic_query;
                                            let mut sort_similarity = filters.sort_mode;
                                            let mut similar_status = status_note;
                                            let semantic_on_menu = filters.semantic_on;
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
                                                    {t("common.play")}
                                                }
                                                button {
                                                    class: "context-menu-item",
                                                    onclick: move |_| {
                                                        close_full.set(None);
                                                        full_hash.set(Some(full_hash_value.clone()));
                                                        full_mode.set(ViewMode::Full);
                                                    },
                                                    {t("home.menu.openFull")}
                                                }
                                                button {
                                                    class: "context-menu-item",
                                                    onclick: move |_| {
                                                        close_details.set(None);
                                                        details_hash.set(Some(details_hash_value.clone()));
                                                        details_mode.set(ViewMode::Details);
                                                    },
                                                    {t("home.menu.openDetails")}
                                                }
                                                if semantic_on_menu {
                                                    button {
                                                        class: "context-menu-item",
                                                        onclick: move |_| {
                                                            close_similar.set(None);
                                                            if semantic_index_menu.contains_key(&similar_hash) {
                                                                // Similar mode is its own filter
                                                                // state, not a marker inside the
                                                                // text field: the saved vector is
                                                                // used directly (no inference) and
                                                                // the text input stays empty.
                                                                semantic_text_set.set(String::new());
                                                                similar_set.set(Some(similar_hash.clone()));
                                                                sort_similarity.set(SortMode::Similarity);
                                                            } else {
                                                                similar_status.set(
                                                                    t("home.menu.noEmbedding"),
                                                                );
                                                            }
                                                        },
                                                        {t("home.menu.findSimilar")}
                                                    }
                                                }
                                                div { class: "context-menu-sep" }
                                                button {
                                                    class: "context-menu-item",
                                                    onclick: move |_| {
                                                        close_favorite.set(None);
                                                        // All favorite ⇒ clear the
                                                        // group; otherwise favorite
                                                        // every target, in one
                                                        // mutation (one save).
                                                        let next = favorite_next(menu_all_favorite);
                                                        favorite_meta.call(MetaMutation::SetStarsMany {
                                                            indices: favorite_targets.clone(),
                                                            stars: next,
                                                        });
                                                    },
                                                    if menu_all_favorite {
                                                        span { "✓" }
                                                    }
                                                    {t("home.menu.toggleFavorite")}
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
                                                                    "aria-label": t_args("home.meta.starAria", &[("value", &click_value.to_string())]),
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
                                                                        star_meta.call(MetaMutation::SetStarsMany {
                                                                            indices: star_targets.clone(),
                                                                            stars: next,
                                                                        });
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
                                                                TagState::Checked => t("home.menu.tagRemove"),
                                                                TagState::Mixed => t("home.menu.tagAdd"),
                                                                TagState::Unchecked => t("home.menu.tagAdd"),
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
                                                                placeholder: t("home.meta.addTagPlaceholder"),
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
                                                div { class: "context-menu-header", {t("home.menu.addToPlaylist")} }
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
                                                            {t("home.menu.newPlaylist")}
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
                                                    {t("home.menu.rename")}
                                                }
                                                if !item.is_photo {
                                                    button {
                                                        class: "context-menu-item",
                                                        onclick: move |_| {
                                                            close_lookup.set(None);
                                                            lookup_target_menu.set(Some(menu_index));
                                                        },
                                                        {t("home.lookup.title")}
                                                    }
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
                                                    {t("home.menu.reveal")}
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
                                                    {t("common.delete")}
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
                                t_args(
                                    "home.delete.hiddenNote",
                                    &[("count", &delete_hidden.to_string())],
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
                                        "aria-label": t("home.delete.title"),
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
                                        h2 { style: "margin-top: 0;", {t("home.delete.title")} }
                                        p { {t_args("home.delete.confirm", &[("count", &delete_count.to_string()), ("note", &hidden_note)])} }
                                        if delete_count == 1 && !single_name.is_empty() {
                                            p { class: "meta", "{single_name}" }
                                        }
                                        div {
                                            style: "display: flex; gap: 8px; justify-content: flex-end; margin-top: var(--sp-4);",
                                            button {
                                                class: "btn",
                                                onclick: move |_| cancel_button.set(None),
                                                {t("common.cancel")}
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
                                                                failed.push(t_args(
                                                                    "home.delete.sourceMissing",
                                                                    &[("name", &grid_item.file_name)],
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
                                                                failed.push(t_args(
                                                                    "home.delete.notTrashed",
                                                                    &[("path", &target.display().to_string())],
                                                                ));
                                                            } else {
                                                                deleted_indices.push(index);
                                                            }
                                                        }
                                                    }
                                                    if !failed.is_empty() {
                                                        let more = if failed.len() > 1 {
                                                            t_args(
                                                                "home.delete.more",
                                                                &[("count", &(failed.len() - 1).to_string())],
                                                            )
                                                        } else {
                                                            String::new()
                                                        };
                                                        confirm_status.set(t_args(
                                                            "home.delete.failed",
                                                            &[("error", &failed[0]), ("more", &more)],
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
                                                {t("common.delete")}
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if let Some(lookup_item) = lookup_item {
                    LookupPanel {
                        key: "{lookup_item.index}",
                        item: lookup_item,
                        hub_path,
                        settings,
                        series,
                        series_load_failed,
                        open: lookup_target,
                        on_meta_mutate,
                        on_tag_mutate,
                        on_extended_properties_set,
                    }
                }
                // Bottom tag tray (`showTagTray` shortcut): the selected
                // item's displayed tags plus the active tag filter sets,
                // so the tray is useful with or without a selection.
                if display.show_tag_tray_on {
                    div {
                        class: "tag-tray",
                        style: "margin-top: 8px; padding: 6px 8px; border-top: 1px solid var(--border); display: flex; gap: 6px; align-items: center; flex-wrap: wrap;",
                        span { style: "font-weight: bold; font-size: 12px;", {t("home.tray.title")} }
                        if selected_chips.is_empty()
                            && union_now.is_empty()
                            && intersection_now.is_empty()
                            && exclusion_now.is_empty()
                        {
                            span { class: "meta", {t("home.tray.empty")} }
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
                            span { key: "tray-not-{token}", class: "filter-chip", {t_args("home.tray.exclusion", &[("token", &token)])} }
                        }
                    }
                }
            }
        }
    }
}














/// Unix seconds for a new item's `addedAt`.
fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

































#[cfg(test)]
pub(crate) fn sample_hub() -> Value {
    use serde_json::json;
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

#[cfg(test)]
pub(crate) fn item_at(path: &str, kind: &str) -> PlaylistItem {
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;


    // --- Task 5: run_query_pipeline stage-interaction pins ---
    // The fixture mirrors `sample_hub` (items[0]=abc123 Jeremy Song
    // /music/ source 0; items[1]=def456 Second Video "sub" source 1)
    // with deterministic per-item fields the stages key on, and a
    // no-filter default input (all toggles off, empty sets, wide
    // ranges) so each test flips exactly the stages under test.

    fn pipeline_fixture_items() -> Vec<GridItem> {
        let mut items = map_images(&sample_hub());
        // items[0]: abc123 "Jeremy Song.mp4" /music/ source 0, 180s,
        // 52518988 bytes, 3 plays, 0.5 stars, tags music+live.
        items[0].duration = 180.0;
        items[0].file_size = 52_518_988;
        items[0].times_played = 3;
        items[0].year = Some(2020);
        items[0].res_bucket = 1080.0;
        // items[1]: def456 "Second.mkv" "sub" source 1, 65s.
        items[1].duration = 65.0;
        items[1].file_size = 1_000_000;
        items[1].times_played = 0;
        items[1].year = Some(2019);
        items[1].res_bucket = 720.0;
        items[1].stars = 0.0;
        items
    }

    fn pipeline_base<'a>(
        items: &'a [GridItem],
        persons: &'a [PersonVm],
        tag_colors: &'a Value,
        connected: &'a std::collections::HashSet<i64>,
        empty_tokens: &'a [String],
        empty_transcript: &'a std::collections::HashMap<String, String>,
        extended: &'a crate::extended_properties::ExtendedPropertiesFile,
        empty_semantic: &'a std::collections::HashMap<String, vha_core::semantic::SemanticEntry>,
    ) -> QueryPipelineInput<'a> {
        QueryPipelineInput {
            items,
            query: "",
            person_filter: "",
            persons,
            manual_tags_on: true,
            auto_file_on: true,
            auto_folder_on: true,
            tag_colors,
            tag_union: empty_tokens,
            tag_intersection: empty_tokens,
            tag_exclusion: empty_tokens,
            playlist_only_on: false,
            favorites_only_on: false,
            hide_offline_on: false,
            connected_sources: connected,
            folder_union: empty_tokens,
            folder_intersection: empty_tokens,
            folder_exclusion: empty_tokens,
            file_union: empty_tokens,
            file_intersection: empty_tokens,
            file_exclusion: empty_tokens,
            notes_tokens: empty_tokens,
            transcript_tokens: empty_tokens,
            transcript_index: empty_transcript,
            extended_properties: extended,
            extended_tokens: empty_tokens,
            magic_on: true,
            magic_string: "",
            regex_on: false,
            regex_query: "",
            fuzzy_on: true,
            fuzzy_query: "",
            starts_with_on: false,
            starts_with_query: "",
            dup_length_on: false,
            dup_size_on: false,
            dup_hash_on: false,
            duration_filter_on: false,
            duration_range: RangeState { left: 0.0, right: f64::INFINITY },
            size_filter_on: false,
            size_range: RangeState { left: 0.0, right: f64::INFINITY },
            times_played_filter_on: false,
            times_played_range: RangeState { left: 0.0, right: f64::INFINITY },
            year_filter_on: false,
            year_range: RangeState { left: 0.0, right: f64::INFINITY },
            resolution_filter_on: false,
            resolution_range: RangeState { left: 0.0, right: f64::INFINITY },
            star_filter_on: false,
            star_range: RangeState { left: 0.0, right: f64::INFINITY },
            semantic_on: false,
            semantic_query: "",
            similar_target: None,
            semantic_embedding: None,
            semantic_index: empty_semantic,
            sort_mode: SortMode::Default,
            sort_shuffle_seed: 0,
            mode: ViewMode::Thumbnail,
            show_folders: false,
            randomize_folders_screenshots: true,
            nav_path: "",
        }
    }

    fn pipeline_hashes(out: &QueryPipelineOutput) -> Vec<String> {
        out.rows
            .iter()
            .filter_map(|row| match row {
                GridRow::File(item) => Some(item.hash.clone()),
                GridRow::Folder(_) | GridRow::Up { .. } => None,
            })
            .collect()
    }

    #[test]
    fn pipeline_search_and_folder_token_sets_and_together() {
        // Search narrows first (cleanName "Jeremy Song" hits abc123
        // only); the folder union token then ANDs on top of search,
        // so a search hit outside the folder token drops out — and
        // with no folder tokens the search result stands alone.
        let items = pipeline_fixture_items();
        let persons: Vec<PersonVm> = Vec::new();
        let tag_colors = Value::Null;
        let connected = std::collections::HashSet::new();
        let empty: Vec<String> = Vec::new();
        let empty_transcript = std::collections::HashMap::new();
        let extended = crate::extended_properties::ExtendedPropertiesFile::default();
        let empty_semantic = std::collections::HashMap::new();
        let mut input = pipeline_base(
            &items,
            &persons,
            &tag_colors,
            &connected,
            &empty,
            &empty_transcript,
            &extended,
            &empty_semantic,
        );
        input.query = "jeremy";
        let out = run_query_pipeline(&input);
        assert_eq!(pipeline_hashes(&out), vec!["abc123".to_string()]);
        assert_eq!(out.filtered_count, 1);
        // Folder token set pointing elsewhere ("sub") empties the
        // search hit: stages AND, never OR.
        let sub_token = vec!["sub".to_string()];
        input.folder_union = &sub_token;
        let out = run_query_pipeline(&input);
        assert_eq!(pipeline_hashes(&out), Vec::<String>::new());
        assert_eq!(out.filtered_count, 0);
        // The "/music" slash shortcut still matches abc123's path.
        input.query = "";
        let music_token = vec!["/music".to_string()];
        input.folder_union = &music_token;
        let out = run_query_pipeline(&input);
        assert_eq!(pipeline_hashes(&out), vec!["abc123".to_string()]);
    }

    #[test]
    fn pipeline_regex_invalid_is_pass_all_but_flagged() {
        let items = pipeline_fixture_items();
        let persons: Vec<PersonVm> = Vec::new();
        let tag_colors = Value::Null;
        let connected = std::collections::HashSet::new();
        let empty: Vec<String> = Vec::new();
        let empty_transcript = std::collections::HashMap::new();
        let extended = crate::extended_properties::ExtendedPropertiesFile::default();
        let empty_semantic = std::collections::HashMap::new();
        let mut input = pipeline_base(
            &items,
            &persons,
            &tag_colors,
            &connected,
            &empty,
            &empty_transcript,
            &extended,
            &empty_semantic,
        );
        // Invalid pattern: pass-all + error flag (the toolbar note).
        input.regex_on = true;
        input.regex_query = "([unclosed";
        let out = run_query_pipeline(&input);
        assert_eq!(
            pipeline_hashes(&out),
            vec!["abc123".to_string(), "def456".to_string()]
        );
        assert!(out.regex_is_error);
        // Valid pattern filters fileName case-insensitively.
        input.regex_query = r"second\.mkv$";
        let out = run_query_pipeline(&input);
        assert_eq!(pipeline_hashes(&out), vec!["def456".to_string()]);
        assert!(!out.regex_is_error);
        // Toggle off: pattern ignored entirely, no error either.
        input.regex_on = false;
        input.regex_query = "([unclosed";
        let out = run_query_pipeline(&input);
        assert_eq!(out.filtered_count, 2);
        assert!(!out.regex_is_error);
    }

    #[test]
    fn pipeline_fuzzy_ranks_and_skips_sort() {
        // Fuzzy (>=3 chars) replaces input order with score order
        // and suppresses the sort stage: even an AlphabetDesc sort
        // request must not re-order the fuzzy result.
        let mut scattered = pipeline_fixture_items()[0].clone();
        scattered.hash = "zzscatter".to_string();
        scattered.clean_name = "Jxxexxrxexmxxxy".to_string();
        scattered.file_name = "Jxxexxrxexmxxxy.mp4".to_string();
        let mut exact = pipeline_fixture_items()[0].clone();
        exact.hash = "aajermy".to_string();
        exact.clean_name = "Jeremy".to_string();
        exact.file_name = "Jeremy.mp4".to_string();
        let mut other = pipeline_fixture_items()[0].clone();
        other.hash = "mmother".to_string();
        other.clean_name = "Completely Different".to_string();
        other.file_name = "Different.mp4".to_string();
        // Input order: scattered (weak), exact (best), other (no hit).
        let items = vec![scattered, exact, other];
        let persons: Vec<PersonVm> = Vec::new();
        let tag_colors = Value::Null;
        let connected = std::collections::HashSet::new();
        let empty: Vec<String> = Vec::new();
        let empty_transcript = std::collections::HashMap::new();
        let extended = crate::extended_properties::ExtendedPropertiesFile::default();
        let empty_semantic = std::collections::HashMap::new();
        let mut input = pipeline_base(
            &items,
            &persons,
            &tag_colors,
            &connected,
            &empty,
            &empty_transcript,
            &extended,
            &empty_semantic,
        );
        input.fuzzy_on = true;
        input.fuzzy_query = "jeremy";
        input.sort_mode = SortMode::AlphabetDesc;
        let out = run_query_pipeline(&input);
        assert_eq!(
            pipeline_hashes(&out),
            vec!["aajermy".to_string(), "zzscatter".to_string()]
        );
        // Toggle off: fuzzy ignored and the sort runs (alphabetical
        // ASC by cleanName: Completely, Jeremy, Jxx...).
        input.fuzzy_on = false;
        input.sort_mode = SortMode::AlphabetAsc;
        let out = run_query_pipeline(&input);
        assert_eq!(
            pipeline_hashes(&out),
            vec!["mmother".to_string(), "aajermy".to_string(), "zzscatter".to_string()]
        );
    }

    #[test]
    fn pipeline_duplicate_filter_on_off_and_sort_skip() {
        // Near-duration pair (180.0 vs 180.4) survives the Length dup
        // filter; the unrelated item drops. With dup off everything
        // passes and the requested sort applies; with dup on the
        // sort stage is skipped (dup-sorted order stands).
        let mut a = pipeline_fixture_items()[0].clone();
        a.hash = "h180a".to_string();
        a.duration = 180.0;
        a.clean_name = "Alpha".to_string();
        a.file_name = "Alpha.mp4".to_string();
        let mut b = pipeline_fixture_items()[0].clone();
        b.hash = "h180b".to_string();
        b.duration = 180.4;
        b.clean_name = "Beta".to_string();
        b.file_name = "Beta.mp4".to_string();
        let mut c = pipeline_fixture_items()[0].clone();
        c.hash = "h065".to_string();
        c.duration = 65.0;
        c.clean_name = "Gamma".to_string();
        c.file_name = "Gamma.mp4".to_string();
        let items = vec![a, b, c];
        let persons: Vec<PersonVm> = Vec::new();
        let tag_colors = Value::Null;
        let connected = std::collections::HashSet::new();
        let empty: Vec<String> = Vec::new();
        let empty_transcript = std::collections::HashMap::new();
        let extended = crate::extended_properties::ExtendedPropertiesFile::default();
        let empty_semantic = std::collections::HashMap::new();
        let mut input = pipeline_base(
            &items,
            &persons,
            &tag_colors,
            &connected,
            &empty,
            &empty_transcript,
            &extended,
            &empty_semantic,
        );
        // Dup off + AlphabetDesc: Gamma, Beta, Alpha.
        input.sort_mode = SortMode::AlphabetDesc;
        let out = run_query_pipeline(&input);
        assert_eq!(
            pipeline_hashes(&out),
            vec!["h065".to_string(), "h180b".to_string(), "h180a".to_string()]
        );
        assert!(!out.any_dup_on);
        // Dup Length on: keeps the pair in dup-order (duration desc:
        // 180.4 then 180.0), sort skipped despite AlphabetDesc.
        input.dup_length_on = true;
        let out = run_query_pipeline(&input);
        assert!(out.any_dup_on);
        assert_eq!(
            pipeline_hashes(&out),
            vec!["h180b".to_string(), "h180a".to_string()]
        );
        assert_eq!(out.filtered_count, 2);
    }

    #[test]
    fn pipeline_sort_modes_through_folder_stage() {
        // show_folders on + Thumbnail: folder_view collapses the
        // two sample folders ("/music/" and "sub"); at root the
        // rows are Folder("music"), Folder("sub") — sort_modes
        // order the folder rows, and filtered_count stays the
        // pre-collapse file count (2).
        let items = pipeline_fixture_items();
        let persons: Vec<PersonVm> = Vec::new();
        let tag_colors = Value::Null;
        let connected = std::collections::HashSet::new();
        let empty: Vec<String> = Vec::new();
        let empty_transcript = std::collections::HashMap::new();
        let extended = crate::extended_properties::ExtendedPropertiesFile::default();
        let empty_semantic = std::collections::HashMap::new();
        let mut input = pipeline_base(
            &items,
            &persons,
            &tag_colors,
            &connected,
            &empty,
            &empty_transcript,
            &extended,
            &empty_semantic,
        );
        input.show_folders = true;
        input.mode = ViewMode::Thumbnail;
        input.sort_mode = SortMode::Default;
        let out = run_query_pipeline(&input);
        assert!(out.folder_active);
        assert_eq!(out.rows.len(), 2);
        assert_eq!(out.filtered_count, 2);
        let labels: Vec<String> = out
            .rows
            .iter()
            .map(|row| match row {
                GridRow::Folder(folder) => folder.name.clone(),
                GridRow::File(item) => format!("file:{}", item.hash),
                GridRow::Up { .. } => "up".to_string(),
            })
            .collect();
        assert_eq!(labels, vec!["music".to_string(), "sub".to_string()]);
        // Descending alphabetical flips the folder rows.
        input.sort_mode = SortMode::AlphabetDesc;
        let out = run_query_pipeline(&input);
        let labels: Vec<String> = out
            .rows
            .iter()
            .map(|row| match row {
                GridRow::Folder(folder) => folder.name.clone(),
                GridRow::File(item) => format!("file:{}", item.hash),
                GridRow::Up { .. } => "up".to_string(),
            })
            .collect();
        assert_eq!(labels, vec!["sub".to_string(), "music".to_string()]);
        // Filmstrip never collapses, even with show_folders on.
        input.mode = ViewMode::Filmstrip;
        input.sort_mode = SortMode::Default;
        let out = run_query_pipeline(&input);
        assert!(!out.folder_active);
        assert_eq!(
            pipeline_hashes(&out),
            vec!["abc123".to_string(), "def456".to_string()]
        );
    }

    #[test]
    fn pipeline_ranges_are_strict_and_star_uses_sentinel() {
        // Duration (100, 200) keeps only abc123 (180). The star
        // sentinel (stars 0.0 reads as 0.5) means a 0-star item
        // PASSES a mid range — asserted explicitly below.
        let items = pipeline_fixture_items();
        let persons: Vec<PersonVm> = Vec::new();
        let tag_colors = Value::Null;
        let connected = std::collections::HashSet::new();
        let empty: Vec<String> = Vec::new();
        let empty_transcript = std::collections::HashMap::new();
        let extended = crate::extended_properties::ExtendedPropertiesFile::default();
        let empty_semantic = std::collections::HashMap::new();
        let mut input = pipeline_base(
            &items,
            &persons,
            &tag_colors,
            &connected,
            &empty,
            &empty_transcript,
            &extended,
            &empty_semantic,
        );
        input.duration_filter_on = true;
        input.duration_range = RangeState { left: 100.0, right: 200.0 };
        let out = run_query_pipeline(&input);
        assert_eq!(pipeline_hashes(&out), vec!["abc123".to_string()]);
        // Strict bounds: 180 is excluded when it equals the edge.
        input.duration_range = RangeState { left: 180.0, right: 200.0 };
        let out = run_query_pipeline(&input);
        assert_eq!(pipeline_hashes(&out), Vec::<String>::new());
        // Star sentinel: def456 (stars 0.0) reads as 0.5 and so
        // passes (0.2, 0.6) right alongside abc123 (0.5).
        input.duration_filter_on = false;
        input.star_filter_on = true;
        input.star_range = RangeState { left: 0.2, right: 0.6 };
        let out = run_query_pipeline(&input);
        assert_eq!(
            pipeline_hashes(&out),
            vec!["abc123".to_string(), "def456".to_string()]
        );
        // ...but a range starting at 0.5 excludes both (strict).
        input.star_range = RangeState { left: 0.5, right: 0.6 };
        let out = run_query_pipeline(&input);
        assert_eq!(pipeline_hashes(&out), Vec::<String>::new());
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
    fn set_stars_many_applies_every_index_and_ignores_out_of_range() {
        let mut hub = json!({
            "images": [{ "hash": "h1" }, { "hash": "h2" }, { "hash": "h3" }]
        });
        // Every listed index is applied on the same hub value.
        assert!(set_stars_many(&mut hub, &[2, 0], 5.5));
        assert_eq!(hub["images"][0]["stars"], json!(5.5));
        assert_eq!(hub["images"][2]["stars"], json!(5.5));
        assert_eq!(hub["images"][1].get("stars"), None);
        // Out-of-range indices are ignored; nothing changed ⇒ false.
        assert!(!set_stars_many(&mut hub, &[9, 0, 2], 5.5));
        // One changed index among out-of-range ones still reports true.
        assert!(set_stars_many(&mut hub, &[9, 1], 3.0));
        assert_eq!(hub["images"][1]["stars"], json!(3.0));
        // Empty target list and a non-finite rating are no-ops.
        assert!(!set_stars_many(&mut hub, &[], 1.0));
        assert!(!set_stars_many(&mut hub, &[0, 1], f64::NAN));
        assert_eq!(hub["images"][0]["stars"], json!(5.5));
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
    fn set_clean_name_sets_overwrites_and_reports_no_change() {
        let mut hub = json!({ "images": [{ "hash": "h1" }, { "hash": "h2", "cleanName": "old" }] });
        assert!(set_clean_name(&mut hub, 0, "New Title"));
        assert_eq!(hub["images"][0]["cleanName"], json!("New Title"));
        assert!(!set_clean_name(&mut hub, 0, "New Title")); // unchanged
        assert!(set_clean_name(&mut hub, 1, "other"));
        assert_eq!(hub["images"][1]["cleanName"], json!("other"));
        assert!(!set_clean_name(&mut hub, 9, "x"));
        // The file name is never touched.
        assert!(hub["images"][0].get("fileName").is_none());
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



























}
