//! Home screen (Phase 2 Task 4): hub item grid (Thumbnail /
//! Filmstrip / Clips view modes, virtualized), search filter, and the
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
//! Deferred (recorded in the Task 4 report): filmstrip scrubbing in
//! Filmstrip rows (full-width rows have no cheap element width),
//! Full/Files/Details2 views, folder synthetic items, metadata
//! editing, sorting UI.

use std::path::{Path, PathBuf};

use dioxus::prelude::*;
use serde_json::Value;

use crate::persons::{
    PersonVm, crop_kind_for, display_crop_face_ids, persons_from_payload, sidebar_person_ids,
};
use crate::protocol::{face_crop_url, media_url};
use crate::tags::{
    TagMutation, TagSort, TagSource, display_tags, item_matches_tag_filters,
    manual_tag_suggestion, tag_text_color,
};

/// Angular's exact 3×3 manual-tag color palette (spec Goal 5), in
/// row order.
const TAG_PALETTE: [&str; 9] = [
    "#FFADAD", "#FFD6A5", "#FDFFB6", "#CAFFBF", "#9BF6FF", "#A0C4FF", "#BDB2FF", "#FFC6FF",
    "#FFFFFF",
];

/// Add-tag submit glue for the details-pane input (Enter submits the
/// typed tag, Tab submits the typeahead suggestion): trims, rejects
/// empty input silently, and — outside batch mode — rejects an
/// exact-case duplicate of the displayed item's manual tags with the
/// inline `already exists` note and NO callback. In batch mode the
/// mutation targets every selected index and per-item duplicates are
/// skipped silently by the App callback (`add_manual_tag` no-ops per
/// item). A fired callback clears the input and the note.
fn submit_tag_input(
    on_tag_mutate: EventHandler<TagMutation>,
    raw_tag: &str,
    batch_on: bool,
    selection: &[usize],
    displayed_index: usize,
    displayed_manual_tags: &[String],
    mut tag_input: Signal<String>,
    mut tag_note: Signal<String>,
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
        tag_note.set("already exists".to_string());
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
    tag_input.set(String::new());
    tag_note.set(String::new());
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
    pub width: u64,
    pub height: u64,
    pub stars: f64,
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Thumbnail,
    Filmstrip,
    Clips,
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
            width: num_field(obj, "width") as u64,
            height: num_field(obj, "height") as u64,
            stars: num_field(obj, "stars"),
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

/// Full media path for an item: inputDirs[inputSource].path +
/// partialPath + fileName, joined through core `hub::video_path`
/// (traversal-safe). `None` when the source is unknown.
pub fn full_path_for(hub_object: &Value, item: &GridItem) -> Option<PathBuf> {
    let base = hub_object
        .get("inputDirs")?
        .get(item.input_source.to_string().as_str())?
        .get("path")?
        .as_str()?;
    Some(vha_core::hub::video_path(
        Path::new(base),
        &item.partial_path,
        &item.file_name,
    ))
}

/// Format a duration in seconds as `m:ss` or `h:mm:ss`.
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

/// Format a byte size with binary units, one decimal place.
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

const TILE_W: f64 = 240.0;
const GRID_COLUMNS: usize = 4;
const GRID_ROW_H: usize = 195;
const VISIBLE_ROWS: usize = 5;
const FILM_ROW_H: usize = 185;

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
                                style: "display: inline-flex; align-items: center; gap: 2px; background: #e8e8e8; border: 1px solid #999; border-radius: 10px; padding: 2px 8px; font-size: 12px;",
                                "{token_name}"
                                button {
                                    title: "フィルターを削除",
                                    "aria-label": "{remove_aria}",
                                    style: "background: transparent; border: none; cursor: pointer; padding: 0 2px; font-size: 12px;",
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
                            style: "padding: 2px 8px; font-size: 12px;",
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
                    rsx! {
                        input {
                            id: "{input_id}",
                            "aria-label": "{input_id}",
                            r#type: "text",
                            placeholder: "{placeholder}",
                            value: "{draft_now}",
                            oninput: move |e: FormEvent| input_draft.set(e.value()),
                            onkeydown: move |e: KeyboardEvent| {
                                match e.key() {
                                    Key::Enter => {
                                        let raw = enter_draft.read().clone();
                                        let mut guard = enter_set.write();
                                        if add_filter_token(&mut guard, &raw) {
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
                            style: "flex: 1; max-width: 240px; padding: 4px;",
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn HomeView(
    hub_object: Option<Value>,
    on_open: EventHandler<usize>,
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
    /// App-owned grid view mode (Phase 3 Slice 6, Task 2: lifted
    /// from a HomeView-local Signal so the root shortcut dispatcher
    /// can switch it; the toolbar buttons set it here too).
    view_mode: Signal<ViewMode>,
    /// App-owned search query text (Task 2: lifted alongside
    /// `view_mode` so `clearAllFilters` can clear it from the root
    /// dispatcher; the search input writes it here).
    search_query: Signal<String>,
    /// `buttonSettings.showPersonsSidebar.toggled` gate (App-computed,
    /// default true when absent).
    show_persons_sidebar: bool,
    /// Sidebar "view all" (すべて表示): navigate to the Persons screen.
    on_view_persons: EventHandler<()>,
    // Tag props (Phase 3 Slice 3): the editor (Task 3) and the
    // filter/batch UI (Task 4) consume these Signals, callbacks,
    // and toggle bools. The blurbs below pin each prop's meaning.
    /// App-owned tag filter set (union: include any).
    tag_union: Signal<Vec<String>>,
    /// App-owned tag filter set (intersection: include all).
    tag_intersection: Signal<Vec<String>>,
    /// App-owned tag filter set (exclusion: have none).
    tag_exclusion: Signal<Vec<String>>,
    /// App-owned batch-mode gate (cleared on hub open).
    batch_mode: Signal<bool>,
    /// App-owned batch selection: hub `images` indices (shell
    /// memory only, never persisted; cleared on hub open).
    tag_selection: Signal<std::collections::HashSet<usize>>,
    /// App-owned tag mutation callback (Task 2): applies a
    /// `TagMutation` to the hub and saves once per gesture.
    on_tag_mutate: EventHandler<crate::tags::TagMutation>,
    /// App-owned tag-filter auto-enable callback (Task 2):
    /// persists the matching `buttonSettings` filter toggle on.
    on_tag_filter_autoset: EventHandler<crate::tags::TagSort>,
    /// `buttonSettings.manualTags.toggled` (default true).
    manual_tags_on: bool,
    /// `buttonSettings.autoFileTags.toggled` (default true).
    auto_file_on: bool,
    /// `buttonSettings.autoFolderTags.toggled` (default false).
    auto_folder_on: bool,
    /// `buttonSettings.tagUnion.toggled` (default false).
    union_on: bool,
    /// `buttonSettings.tagIntersection.toggled` (default false).
    intersection_on: bool,
    /// `buttonSettings.tagExclusion.toggled` (default false).
    exclusion_on: bool,
) -> Element {
    // All tag props are consumed below: the editor (Task 3) uses the
    // mutation/autoset callbacks, intersection/exclusion sets,
    // batch/selection Signals, and the three chip-source toggles;
    // the filter/batch UI (Task 4) additionally uses the union set
    // and the three filter-toggle bools (typed-row visibility)/sets.
    let batch_mode = batch_mode;
    let tag_selection = tag_selection;
    let on_tag_mutate = on_tag_mutate;
    let on_tag_filter_autoset = on_tag_filter_autoset;
    let mut person_filter = person_filter;
    // App-owned props (Task 2 lifts): bound under the local names
    // the toolbar/grid code below already uses.
    let mut query = search_query;
    let mut view_mode = view_mode;
    let mut selected_hash = use_signal(|| None::<String>);
    let mut hovered = use_signal(|| None::<String>);
    // Scrub fraction (0..1) for the hovered Thumbnail tile, from
    // element-relative mouse coordinates over the fixed-width tile.
    let mut scrub = use_signal(|| 0.0f64);
    let mut first_row = use_signal(|| 0usize);
    // Details-pane tag editor (Task 3): add-tag input text, the
    // duplicate inline note, and the color-picker popover state
    // (tag name + client coordinates of the opening right-click).
    let tag_input = use_signal(String::new);
    let tag_note = use_signal(String::new);
    let picker_tag = use_signal(|| None::<String>);
    let picker_pos = use_signal(|| (0.0f64, 0.0f64));

    let Some(hub_object) = hub_object else {
        return rsx! {
            p { "no hub loaded yet — use 「ハブを開く」 to open a .vha2 hub" }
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
    let show_sidebar = show_persons_sidebar && !persons.is_empty();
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
    let union_now = tag_union.read().clone();
    let intersection_now = tag_intersection.read().clone();
    let exclusion_now = tag_exclusion.read().clone();
    let tag_colors = hub_object
        .get("tagColors")
        .cloned()
        .unwrap_or(Value::Null);
    let filtered: Vec<GridItem> = items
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
    // ALL filtered indices (batch Select-all-visible target — every
    // filtered item, not just the virtualized window).
    let filtered_indices: Vec<usize> = filtered.iter().map(|item| item.index).collect();
    let mode = *view_mode.read();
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
    let selected_stars_text = selected
        .as_ref()
        .map(|item| {
            if item.stars >= 5.5 {
                "♥ (お気に入り)".to_string()
            } else {
                item.stars.to_string()
            }
        })
        .unwrap_or_default();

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
    let tag_input_now = tag_input.read().clone();
    let all_manual_tags: Vec<String> = items
        .iter()
        .flat_map(|item| item.tags.iter().cloned())
        .collect();
    let tag_suggestion = manual_tag_suggestion(&all_manual_tags, tag_input_now.trim());
    let tag_note_now = tag_note.read().clone();
    let batch_on = *batch_mode.read();
    let selection_indices: Vec<usize> = {
        let mut indices: Vec<usize> = tag_selection.read().iter().copied().collect();
        indices.sort_unstable();
        indices
    };
    let picker_now = picker_tag.read().clone();
    let picker_pos_now = *picker_pos.read();
    let selected_count = selection_indices.len();
    // Handler-specific copies for the toolbar batch toggle (exit
    // clears mode + selection in that one gesture).
    let mut batch_mode_button = batch_mode;
    let mut batch_selection_button = tag_selection;
    let batch_button_on = batch_on;

    let (columns, row_h) = match mode {
        ViewMode::Thumbnail | ViewMode::Clips => (GRID_COLUMNS, GRID_ROW_H),
        ViewMode::Filmstrip => (1, FILM_ROW_H),
    };
    let total = filtered.len();
    let first = (*first_row.read()).min(total.div_ceil(columns).saturating_sub(1).max(0));
    let (start, end) = visible_range(total, first, VISIBLE_ROWS, columns);
    let total_rows = total.div_ceil(columns.max(1));
    let visible: Vec<GridItem> = filtered.get(start..end).map(|s| s.to_vec()).unwrap_or_default();
    let view_height = VISIBLE_ROWS * row_h;

    rsx! {
        div { style: "width: 100%;",
            div { style: "display: flex; gap: 8px; align-items: center; margin-bottom: 8px;",
                input {
                    r#type: "text",
                    placeholder: "検索 (名前・ファイル名・パス)",
                    value: "{query_now}",
                    oninput: move |e: FormEvent| query.set(e.value()),
                    style: "flex: 1; max-width: 420px; padding: 6px;",
                }
                if !person_filter_now.is_empty() {
                    // Clear affordance in the toolbar, shown whenever
                    // a filter is active REGARDLESS of the sidebar
                    // gate (the sidebar may be hidden while a filter
                    // set elsewhere is still narrowing the grid).
                    button {
                        title: "人物フィルターをクリア",
                        onclick: move |_| person_filter.set(String::new()),
                        "人物フィルターをクリア: {person_filter_label} ✕"
                    }
                }
                // Inactive branches spell out `font-weight: normal`
                // (never ""): the interpreter's style setter
                // restores omitted inline properties, so an empty
                // style would leave a previously-bold button bold
                // forever (fix wave, P2 bold evidence).
                button {
                    onclick: move |_| view_mode.set(ViewMode::Thumbnail),
                    style: if mode == ViewMode::Thumbnail { "font-weight: bold;" } else { "font-weight: normal;" },
                    "サムネイル"
                }
                button {
                    onclick: move |_| view_mode.set(ViewMode::Filmstrip),
                    style: if mode == ViewMode::Filmstrip { "font-weight: bold;" } else { "font-weight: normal;" },
                    "フィルムストリップ"
                }
                button {
                    onclick: move |_| view_mode.set(ViewMode::Clips),
                    style: if mode == ViewMode::Clips { "font-weight: bold;" } else { "font-weight: normal;" },
                    "クリップ"
                }
                button {
                    "aria-label": "batchModeButton",
                    title: "バッチモード: ONの間はグリッドクリックで選択し、チップ/入力が選択中のアイテムに適用されます",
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
            }
            if !union_now.is_empty()
                || !intersection_now.is_empty()
                || !exclusion_now.is_empty()
                || union_on
                || intersection_on
                || exclusion_on
                || batch_on
            {
                div { style: "margin-bottom: 8px;",
                    TagFilterRow {
                        key: "tagUnion",
                        label: "タグ検索(OR)",
                        input_id: "tagUnion",
                        placeholder: "いずれかのタグを入力してEnter",
                        clear_aria: "clear tagUnion",
                        set: tag_union,
                        toggle_on: union_on,
                    }
                    TagFilterRow {
                        key: "tagIntersection",
                        label: "タグ検索(AND)",
                        input_id: "tagIntersection",
                        placeholder: "すべてのタグを入力してEnter",
                        clear_aria: "clear tagIntersection",
                        set: tag_intersection,
                        toggle_on: intersection_on,
                    }
                    TagFilterRow {
                        key: "tagExclusion",
                        label: "除外するタグ",
                        input_id: "tagExclusion",
                        placeholder: "除外するタグを入力してEnter",
                        clear_aria: "clear tagExclusion",
                        set: tag_exclusion,
                        toggle_on: exclusion_on,
                    }
                    if batch_on {
                        {
                            let mut select_all_selection = tag_selection;
                            let select_all_indices = filtered_indices.clone();
                            let mut clear_selection = tag_selection;
                            rsx! {
                                div { style: "display: flex; gap: 8px; align-items: center; margin-top: 4px;",
                                    span { style: "font-weight: bold;", "{selected_count} selected" }
                                    button {
                                        "aria-label": "select all visible",
                                        title: "表示中のフィルターに一致するすべてのアイテムを選択",
                                        style: "padding: 4px 12px;",
                                        onclick: move |_| {
                                            select_all_selection.set(
                                                select_all_indices.iter().copied().collect(),
                                            );
                                        },
                                        "Select all visible"
                                    }
                                    button {
                                        "aria-label": "clear batch selection",
                                        title: "選択をクリア (バッチモードは継続)",
                                        style: "padding: 4px 12px;",
                                        onclick: move |_| clear_selection.set(std::collections::HashSet::new()),
                                        "Clear"
                                    }
                                }
                            }
                        }
                    }
                }
            }
            div { style: "display: flex; gap: 12px; align-items: flex-start;",
                if show_sidebar {
                    div {
                        style: "width: 220px; flex: none; border: 1px solid #999; padding: 10px; box-sizing: border-box; text-align: left;",
                        div { style: "display: flex; align-items: center; justify-content: space-between; margin-bottom: 8px;",
                            span { style: "font-weight: bold;", "人物" }
                            button {
                                onclick: move |_| on_view_persons.call(()),
                                "すべて表示"
                            }
                        }
                        for person in sidebar_persons {
                            {
                                let is_active = person_filter_now == person.person_id;
                                let row_style = if is_active {
                                    "display: flex; align-items: center; gap: 8px; padding: 4px; cursor: pointer; background: #cfe3f5; border: 1px solid #06c;"
                                } else {
                                    "display: flex; align-items: center; gap: 8px; padding: 4px; cursor: pointer; border: 1px solid transparent;"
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
                                        style: "{row_style}",
                                        match thumb_url {
                                            Some(url) => rsx! {
                                                img { src: "{url}", style: "width: 36px; height: 36px; object-fit: cover; flex: none;" }
                                            },
                                            None => rsx! {
                                                span { style: "display: inline-block; width: 36px; height: 36px; flex: none;" }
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
                                style: "margin-top: 8px; cursor: pointer; color: #06c;",
                                "人物フィルターをクリア"
                            }
                        }
                    }
                }
                div { style: "flex: 1; min-width: 0;",
                    p { "rendering {start}..{end} of {total} (first row {first})" }
                    div {
                        onscroll: move |e: ScrollEvent| {
                            first_row.set((e.scroll_top() / row_h as f64) as usize);
                        },
                        style: format!("height:{view_height}px; overflow-y: scroll; overflow-x: hidden; border: 1px solid #999;"),
                        div {
                            style: format!("position:relative; height:{}px;", total_rows * row_h),
                            div {
                                style: match mode {
                                    ViewMode::Thumbnail | ViewMode::Clips => format!(
                                        "position:absolute; top:{}px; left:0; right:0; display:grid; grid-template-columns: repeat({GRID_COLUMNS}, {TILE_W}px);",
                                        first * row_h
                                    ),
                                    ViewMode::Filmstrip => format!(
                                        "position:absolute; top:{}px; left:0; right:0;",
                                        first * row_h
                                    ),
                                },
                                for item in visible {
                                    {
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
                                        let mut click_selection = tag_selection;
                                        let is_batch_selected =
                                            batch_on && selection_indices.contains(&item.index);
                                        let title = if item.clean_name.is_empty() { item.file_name.clone() } else { item.clean_name.clone() };
                                        let border = if is_batch_selected {
                                            "2px solid #2e7d32;"
                                        } else if is_selected {
                                            "2px solid #06c;"
                                        } else {
                                            "1px solid #ccc;"
                                        };
                                        let scrub_pct = (*scrub.read() * 100.0).clamp(0.0, 100.0);
                                        rsx! {
                                            div {
                                                key: "{item.hash}",
                                                onmouseenter: move |_| {
                                                    hovered.set(Some(item_hash_enter.clone()));
                                                    scrub.set(0.0);
                                                },
                                                onmouseleave: move |_| hovered.set(None),
                                                onmousemove: move |e: MouseEvent| {
                                                    let x = e.element_coordinates().x;
                                                    scrub.set((x / TILE_W).clamp(0.0, 1.0));
                                                },
                                                onclick: move |_| {
                                                    selected_hash.set(Some(item_hash_click.clone()));
                                                    if click_batch {
                                                        let mut guard = click_selection.write();
                                                        toggle_index_selection(&mut guard, item_index);
                                                    }
                                                },
                                                ondoubleclick: move |_| {
                                                    if !dbl_batch {
                                                        selected_hash.set(Some(item_hash_dbl.clone()));
                                                        on_open.call(item_index);
                                                    }
                                                },
                                                style: format!("border:{border}; padding:4px; box-sizing:border-box; cursor:pointer;"),
                                                match mode {
                                                    ViewMode::Thumbnail => {
                                                        if is_hovered {
                                                            rsx! {
                                                                div {
                                                                    style: format!(
                                                                        "width:{TILE_W}px; height:135px; background-image:url('{film_url}'); background-repeat:no-repeat; background-size:{}% 100%; background-position-x:{scrub_pct}%; background-color:#111;",
                                                                        (item.screens + 1) * 100
                                                                    ),
                                                                }
                                                            }
                                                        } else {
                                                            rsx! {
                                                                img { key: "thumb-{media_epoch}-{item.hash}", src: thumb_url.clone(), style: "width:232px; height:135px; object-fit:cover; display:block;" }
                                                            }
                                                        }
                                                    }
                                                    ViewMode::Clips => {
                                                        // Photos have no clips/<hash>.mp4:
                                                        // hover keeps the poster image only
                                                        // (no <video> element, no 404 clip
                                                        // request) — see photo_indices.
                                                        if is_hovered && !item.is_photo {
                                                            rsx! {
                                                                video {
                                                                    key: "clip-{media_epoch}-{item.hash}",
                                                                    src: clip_url.clone(),
                                                                    poster: thumb_url.clone(),
                                                                    autoplay: true,
                                                                    muted: true,
                                                                    loop: true,
                                                                    playsinline: true,
                                                                    style: "width:232px; height:135px; object-fit:cover; display:block;",
                                                                }
                                                            }
                                                        } else {
                                                            rsx! {
                                                                img { key: "thumb-{media_epoch}-{item.hash}", src: thumb_url.clone(), style: "width:232px; height:135px; object-fit:cover; display:block;" }
                                                            }
                                                        }
                                                    }
                                                    ViewMode::Filmstrip => {
                                                        rsx! {
                                                            img { key: "film-{media_epoch}-{item.hash}", src: film_url.clone(), style: "width:100%; height:140px; object-fit:cover; display:block;" }
                                                        }
                                                    }
                                                }
                                                p { style: "margin:4px 0 0 0; font-size:12px; word-break:break-all;", "{title}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                div {
                    style: "width: 320px; flex: none; border: 1px solid #999; padding: 10px; box-sizing: border-box;",
                    h3 { style: "margin-top: 0;", "詳細" }
                    match selected.as_ref() {
                        Some(item) => rsx! {
                            div {
                                p { strong { "名前: " } "{item.clean_name}" }
                                p { strong { "ファイル名: " } "{item.file_name}" }
                                p { strong { "パス: " } "{selected_path_text}" }
                                if show_duration_row(item) {
                                    p { strong { "長さ: " } "{format_duration(item.duration)} ({item.duration:.1} 秒)" }
                                }
                                p { strong { "サイズ: " } "{format_file_size(item.file_size)}" }
                                p { strong { "解像度: " } "{item.width}×{item.height}" }
                                p { strong { "再生回数: " } "{item.times_played}" }
                                p { strong { "スター: " } "{selected_stars_text}" }
                                if !selected_chips.is_empty() {
                                    div {
                                        style: "margin-top: 4px;",
                                        strong { "タグ: " }
                                        for chip in selected_chips {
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
                                                        style: format!("display: inline-flex; align-items: center; gap: 2px; background: {chip_bg}; color: {chip_fg}; border-radius: 10px; padding: 2px 8px; margin: 2px 4px 2px 0; cursor: pointer; font-size: 12px;"),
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
                                                                style: "background: transparent; border: none; cursor: pointer; color: inherit; padding: 0 2px; font-size: 12px;",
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
                                                                style: "background: transparent; border: none; cursor: pointer; color: inherit; padding: 0 2px; font-size: 12px;",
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
                                                        oninput: move |e: FormEvent| {
                                                            input_signal.set(e.value());
                                                            input_note_signal.set(String::new());
                                                        },
                                                        onkeydown: move |e: KeyboardEvent| {
                                                            match e.key() {
                                                                Key::Enter => {
                                                                    let typed = key_input.read().clone();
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
                                                                    key_input.set(String::new());
                                                                    key_note.set(String::new());
                                                                }
                                                                _ => {}
                                                            }
                                                        },
                                                        style: "flex: 1; max-width: 200px; padding: 4px;",
                                                    }
                                                    if has_suggestion {
                                                        span {
                                                            style: "color: #666; font-size: 12px;",
                                                            "{suggestion_text}"
                                                        }
                                                    }
                                                }
                                                if !note_text.is_empty() {
                                                    div {
                                                        style: "color: #b00020; font-size: 12px; margin-top: 2px;",
                                                        "{note_text}"
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                button {
                                    onclick: {
                                        let idx = item.index;
                                        move |_| on_open.call(idx)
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
                            }
                        },
                        None => rsx! {
                            p { "アイテムをクリックすると詳細がここに表示されます" }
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
                                        style: format!("position: fixed; left: min({}px, calc(100vw - 180px)); top: {}px; z-index: 50; background: #fff; border: 1px solid #999; padding: 8px; box-shadow: 0 2px 8px rgba(0,0,0,0.3);", picker_pos_now.0, picker_pos_now.1 + 6.0),
                                        tabindex: "0",
                                        autofocus: true,
                                        onclick: move |e: MouseEvent| e.stop_propagation(),
                                        onkeydown: move |e: KeyboardEvent| {
                                            if e.key() == Key::Escape {
                                                popover_close_esc.set(None);
                                            }
                                        },
                                        div {
                                            style: "display: grid; grid-template-columns: repeat(3, 26px); gap: 4px;",
                                            for hex in TAG_PALETTE {
                                                {
                                                    let pick_tag = open_tag.clone();
                                                    let pick_mutate = on_tag_mutate;
                                                    let mut pick_close = popover_close;
                                                    rsx! {
                                                        button {
                                                            key: "{hex}",
                                                            title: "{hex}",
                                                            style: format!("width: 26px; height: 26px; background: {hex}; border: 1px solid #999; cursor: pointer; padding: 0; margin: 0;"),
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
                                            style: "margin-top: 6px; width: 100%;",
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
                }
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
}
