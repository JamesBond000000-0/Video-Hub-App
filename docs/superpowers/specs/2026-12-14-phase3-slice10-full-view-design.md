# Phase 3 Slice 10 — Full View (Dioxus Desktop) Design

Date: 2026-12-14
Branch: `dioxus-migration-wip`
Spec basis: `docs/HANDOVER.md` Phase 3 order item 4, sub-slice ④a (split from Full/Details for reviewability; Details/Details2 views follow as slice 11).

## Intent

Angular's Full view lays out **all screenshots of each video** as stacked
filmstrip rows (`full.component`: per-row `background-position-x` offsets over
`filmstrips/<hash>.jpg`). The Dioxus virtualizer assumes fixed row heights;
Full view needs variable per-item heights. This slice adds the Full view
mode with variable-height virtualization for that mode only, reusing the
existing row pipeline (filters/sort/folder stage apply unchanged — Angular
disables folder synthetics in Full view).

## Goals

1. **Variable-height virtualization:** per-item row height computed from
   `screens` count:
   - Assumed gallery width constant `FULL_GALLERY_W = 1000` px (shell has no
     measured-width mechanism; recorded deviation from Angular's measured
     scroller width).
   - Row image height constant derived from existing geometry
     (`img_h = 140` matching Filmstrip row image height family — pick the
     value the implementation documents from `grid_geometry`).
   - `img_w = img_h * 16/9`; `per_row = max(1, floor(FULL_GALLERY_W / img_w))`;
     `rows_i = ceil(screens_i / per_row)` (photo screens=1 ⇒ 1 row);
     `height_i = rows_i * img_h + FULL_ROW_PAD` (pad constant matching
     Angular's `+30` container allowance, scaled/documented).
   - Prefix-sum offsets over the filtered rows; visible window from
     `scroll_top` via binary search; overscan 1 item. Only Full mode uses
     variable heights — other modes keep the fixed-row model byte-identical.
2. **Full row rendering:** block per item: title row (cleanName when
   `showMoreInfo`), then `rows_i` strip divs with
   `background-image: filmstrips/<hash>.jpg`,
   `background-size: auto {img_h}px`,
   `background-position-x: -{row * img_w}px` (last row may show padding past
   the strip end — Angular same), heart button (stars 5.5 toggle, slice-9
   helper reuse). Folder/UP rows do not occur (folder stage inactive in
   Full per Angular).
3. **Interactions:** row click selects (existing selection), double-click
   opens (`on_open` with thumb index = clicked strip row × per_row + column
   fraction — compute `thumb_index` from click x fraction like Angular
   filmstrip click; thread through existing open path so preferred-player
   seek (slice 11) can consume it later — this slice just needs select/open
   parity: open at the item, seek wiring is slice 11).
   Ctrl+Shift+click sets `defaultScreen` to that thumb index (slice-9
   gesture reuse).
4. **Mode wiring:** `ViewMode::Full`, toolbar button, `showFullView`
   shortcut dispatch arm (exists in map since slice 6, currently inert),
   `showFolders` stage excluded in Full (existing stage condition).

## Non-goals

- Details/Details2 views (slice 11).
- Measured gallery width / zoom (`imgsPerRow`): fixed constants instead
  (recorded deviation).
- Rows reflow on window resize (constants by design).

## Constraints

- Dioxus 0.7.10 fixed; fork untouched; zero `crates/vha-core` changes.
- Baselines: desktop 258 passed; root workspace 65 passed / 2 ignored;
  exactly 2 baseline warnings.
- GUI verification on copies only (fresh 2-video hub; `screens` values from
  wizard settings in the copy determine expected row counts — script
  computes expectations from the copy `.vha2` on disk). Original SHAs
  guarded; never scan `Downloads\aniota`.
- Disk check before builds; mandated `-c` commit identity; no
  package-wide `cargo fmt`.

## Verification shape

- Unit tests: per-row counts (screens 1/5/per_row/per_row+1 edge), prefix
  offsets, visible-window selection at boundaries, thumb-index-from-click
  computation, Full-mode folder-stage exclusion.
- GUI: hub with differing `screens` per item (wizard screenshot count
  settings produce e.g. n=10 ⇒ multi-row Full blocks): Full view shows
  stacked strips, scroll reaches second item, click selects, dblclick
  opens, Ctrl+6/toolbar activation, back to Thumbnail unchanged.
