//! Grid and row geometry: view modes, tile/row dimensions, the
//! virtualizer window math and filmstrip film-row positioning.

use crate::query::GridRow;

use super::GridItem;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ViewMode {
    Thumbnail,
    Filmstrip,
    Clips,
    Files,
    Full,
    Details,
    Details2,
}

/// Thumbnail index for a hover scrub fraction (Slice 9, Task 2):
/// `floor(frac * screens)`, clamped to the last screen; no
/// screens (or a non-finite fraction) yields 0.
pub(super) fn scrub_thumb_index(fraction: f64, screens: u64) -> usize {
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
pub(super) fn thumb_index_from_frac(frac: f64, screens: u64) -> usize {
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
pub(super) fn pan_fraction_from_x(x: f64, row_width: f64) -> f64 {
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
pub(super) fn effective_film_row_width(row_width: f64) -> f64 {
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
pub(super) const FILM_IMG_H: f64 = 140.0;

/// One filmstrip frame's rendered width (px) at
/// [`FILM_IMG_H`]: `140 * 16/9` (Angular's hardcoded 16:9).
fn film_frame_w() -> f64 {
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
pub(super) fn filmstrip_bg_pos_x_px(frac: f64, screens: u64, container_w: f64) -> f64 {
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
pub(super) fn filmstrip_thumb_index_from_x(x: f64, row_width: f64, screens: u64) -> usize {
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

pub(super) fn trace_film(line: String) {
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
pub(super) fn default_screen_fraction(item: &GridItem) -> Option<f64> {
    if item.screens == 0 {
        return None;
    }
    item.default_screen
        .map(|index| (index as f64 / item.screens as f64).clamp(0.0, 1.0))
}

/// Spike `ThumbGrid::visible_range`, ported with the windowed-spacer
/// virtualization approach.
pub(super) fn visible_range(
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
pub(super) const TILE_W_MIN: f64 = 160.0;

pub(super) const TILE_W_MAX: f64 = 480.0;

pub(super) const TILE_W_STEP: f64 = 40.0;

pub(super) const GRID_COLUMNS: usize = 4;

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
pub(super) const GRID_ROW_H: usize = 168;

pub(super) const VISIBLE_ROWS: usize = 5;

pub(super) const FILM_ROW_H: usize = 185;

/// Files rows are single text lines: Angular's `.element-container`
/// is 20px content with 5px padding top/bottom (`file.component.scss`),
/// so the fixed virtualizer row is 30px with one column.
pub(super) const FILES_ROW_H: usize = 30;

/// Full-view assumed gallery width (px). Angular measures the
/// scroller width at runtime; the shell has no measured-width
/// mechanism, so the width is this fixed constant (recorded
/// deviation in the Slice 10 spec).
pub(super) const FULL_GALLERY_W: f64 = 1000.0;

/// Full-view strip image height (px): the Filmstrip row image
/// height used by the existing Filmstrip rendering (140px). The
/// 185px `FILM_ROW_H` is that image plus caption/padding, so it
/// is deliberately not reused here.
pub(super) const FULL_IMG_H: f64 = 140.0;

/// Full-view per-item pad (px): Angular's exact `+30` container
/// allowance (`full.component.html` height `rows * imgHeight + 30`,
/// commented there as the padding for the text). Not scaled:
/// 30px is an absolute text allowance and `FULL_IMG_H` already
/// matches Angular's strip height family.
pub(super) const FULL_ROW_PAD: f64 = 30.0;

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
pub(super) const DETAILS_ROW_H: usize = 390;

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
pub(super) const DETAILS2_ROW_H: usize = 440;

/// Full scroll viewport height (px): `VISIBLE_ROWS` nominal
/// blocks (5 * 170), mirroring the fixed modes' 5-row window.
pub(super) const FULL_VIEWPORT_H: f64 = 850.0;

/// Vertical padding (px, one side) of the shared File-row wrapper
/// (`padding:4px` in its style). Part of the Full height budget:
/// the rendered block must fit `full_row_height` INCLUDING this
/// padding and the wrapper border (see `full_title_height`).
pub(super) const FULL_WRAPPER_PAD: f64 = 4.0;

/// Tile-grid column count for a measured viewport width: floor
/// division by the tile width, at least one column. Degenerate
/// inputs (no measurement yet, NaN, a non-positive tile width) fall
/// back to one column; the caller substitutes the nominal
/// `GRID_COLUMNS * TILE_W` width when nothing is measured yet.
pub(super) fn grid_columns_for(avail_w: f64, tile_w: f64) -> usize {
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
pub(super) fn thumbnail_image_width(tile_w: f64, compact_view: bool) -> f64 {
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
pub(super) fn thumbnail_row_height(compact_view: bool, show_tags: bool) -> usize {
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
pub(super) fn visible_rows_for(avail_h: f64, row_h: usize) -> usize {
    if !avail_h.is_finite() || avail_h <= 0.0 || row_h == 0 {
        return 1;
    }
    ((avail_h / row_h as f64).floor() as usize).max(1)
}

/// Scroll-container height for a measured available height: at least
/// one full row (`row_h`), otherwise the measured value. Below one row
/// the page scrolls instead - accepted, since the chrome above the
/// grid can be taller than a small window. NaN falls back to one row.
pub(super) fn grid_viewport_height(avail: f64, row_h: usize) -> f64 {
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
/// ARIA role for one grid/display row wrapper. Rows that contain real
/// controls (a favorite button in Files/Full, the metadata editor's
/// inputs in Details/Details2) use `group`: ARIA makes a `button`'s
/// entire subtree presentational, which would hide those controls
/// (WCAG 4.1.2). Media-only rows stay buttons.
pub(super) fn row_role_for(mode: ViewMode) -> &'static str {
    match mode {
        ViewMode::Files | ViewMode::Full | ViewMode::Details | ViewMode::Details2 => "group",
        ViewMode::Thumbnail | ViewMode::Clips | ViewMode::Filmstrip => "button",
    }
}

pub(super) fn grid_geometry(mode: ViewMode) -> (usize, usize) {    match mode {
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
pub(super) fn full_per_row() -> usize {
    ((FULL_GALLERY_W / full_img_w()).floor() as usize).max(1)
}

/// Full strip thumbnail width (px): `FULL_IMG_H * 16/9` (the
/// 16:9 frame of a 140px-tall strip image; 248.888…px).
pub(super) fn full_img_w() -> f64 {
    FULL_IMG_H * 16.0 / 9.0
}

/// Rendered Full strip width (px): `per_row * img_w` (Angular's
/// `computedWidth`; 4 * 248.888… = 995.555…px). Strip divs are
/// rendered at exactly this width so click fractions divide by a
/// known constant, mirroring the Thumbnail tile's fixed `TILE_W`.
pub(super) fn full_computed_width() -> f64 {
    full_img_w() * full_per_row() as f64
}

/// Strip rows for one Full item: `ceil(max(screens, 1) / per_row)`
/// (photo screens = 1 and screens = 0 both take one strip row;
/// core copies the photo thumbnail into `filmstrips/<hash>.jpg`,
/// so photos render exactly like videos here).
pub(super) fn full_strip_rows(screens: u64) -> usize {
    screens.max(1).div_ceil(full_per_row() as u64) as usize
}

/// Height of one Full item block: `rows * FULL_IMG_H +
/// FULL_ROW_PAD`. This is the ONLY height source for Full blocks
/// (the prefix sums and the rendered wrapper height both derive
/// from it) — never `grid_geometry(Full)`'s nominal `(1, 170)` or
/// the fixed-row `row_h`.
pub(super) fn full_row_height(screens: u64) -> f64 {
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
pub(super) fn full_title_height(border_px: f64) -> f64 {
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
pub(super) fn full_prefix_heights(screens: &[u64]) -> Vec<f64> {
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
pub(super) fn full_visible_window(prefix: &[f64], scroll_top: f64, viewport_h: f64) -> (usize, usize) {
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
pub(super) fn full_thumb_index_at(screens: u64, strip_row: usize, frac_x: f64) -> usize {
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
pub(super) fn folder_stage_active(show_folders: bool, mode: ViewMode) -> bool {
    show_folders && matches!(mode, ViewMode::Thumbnail | ViewMode::Files | ViewMode::Clips)
}

/// Hub `images` indices of the real file rows in a display-row
/// slice, in row order. Folder/UP synthetics contribute nothing:
/// they are navigation-only and must never enter batch selection
/// (Select-all-visible target) or any open path.
pub(super) fn row_file_indices(rows: &[GridRow]) -> Vec<usize> {
    rows.iter()
        .filter_map(|row| match row {
            GridRow::File(item) => Some(item.index),
            GridRow::Folder(_) | GridRow::Up { .. } => None,
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::{map_images, sample_hub};
    use crate::query::FolderItem;
    use serde_json::json;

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
    fn row_role_is_group_only_for_rows_holding_real_controls() {
        // A button role would make the Files/Full heart and the Details
        // editor inputs presentational (WCAG 4.1.2).
        assert_eq!(row_role_for(ViewMode::Files), "group");
        assert_eq!(row_role_for(ViewMode::Full), "group");
        assert_eq!(row_role_for(ViewMode::Details), "group");
        assert_eq!(row_role_for(ViewMode::Details2), "group");
        // Media-only rows keep full button semantics.
        assert_eq!(row_role_for(ViewMode::Thumbnail), "button");
        assert_eq!(row_role_for(ViewMode::Clips), "button");
        assert_eq!(row_role_for(ViewMode::Filmstrip), "button");
    }

    #[test]
    fn grid_geometry_per_mode() {        // Thumbnail/Clips keep the tile grid; Filmstrip keeps its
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
}

