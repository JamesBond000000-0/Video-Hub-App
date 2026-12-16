# Home geometry - final values (Task 11)

Measured in the running app at 125% DPI (UIA physical px / 1.25 = CSS px) on
a 45-item fixture. The full measurement log lives in the workspace notes
(`.superpowers/sdd/2026-12-15-desktop-ui-redesign/geometry-notes.md`).

## Final constants (`apps/vha-desktop/src/home.rs`)

| Constant | Value | Why |
|---|---|---|
| `TILE_W` | 240.0 | Tile track is 240; the 232px image fits inside the 1px border (eats 2px of the 4px padding, pre-existing). Unchanged. |
| `GRID_COLUMNS` | 4 (fallback) | Runtime now: `grid_columns_for` derives the column count from the ResizeObserver-measured scroller width; the constant is only the pre-measurement fallback. At the tested widths 4*240 = 960 fit the grid column. |
| `GRID_ROW_H` | **168** (was 195) | Tile content is **168.2** CSS by the measured fs-sm caption metric (135 image + 19.2 caption + 4 margin + 8 padding + 2 border); the 0.2px is subpixel rounding of the line box, clipped at the padding box. The earlier 165.6 figure used a 16.6px caption metric and is superseded - see "12px minimum text (batch 3, Task 6)" below. 168 stays the smallest 8px step without visible clipping; the grid pins `grid-auto-rows: 168px` so the row pitch equals the virtualizer row exactly. |
| `VISIBLE_ROWS` | 5 (fallback) | Runtime now: `visible_rows_for` derives the visible rows from the measured available height; the constant is only the pre-measurement fallback (nominal viewport 5*168 = 840). |
| `FILM_ROW_H` | 185 | Row wrapper is exactly row_h; content is 170.6. Unchanged. |
| `FILES_ROW_H` | 30 | Row wrapper is exactly row_h; one text line is 26.6. Unchanged. |
| `FULL_GALLERY_W` / `FULL_IMG_H` / `FULL_ROW_PAD` / `FULL_NOMINAL_ROW_H` / `FULL_VIEWPORT_H` / `FULL_WRAPPER_PAD` | 1000 / 140 / 30 / 170 / 850 / 4 | UIA shows Full blocks of exactly rows*140+30 (450.4 CSS for screens=10, 310.4 for screens=5) and exact block pitch; the prefix-sum spacer does not drift. Unchanged. |
| `DETAILS_ROW_H` | 390 | Wrapper is exactly 390; measured content ends 132 CSS above the row bottom (even with notes + optional rows). Unchanged. |
| `DETAILS2_ROW_H` | 440 | Wrapper is exactly 440; 182 CSS slack at half width. Unchanged. |

## Gate scripts

No hardcoded dimension changed, so no script edit was needed. All four were
rerun against the final build and fail exactly as on the stashed baseline
(pre-existing UIA text-exposure limits, verified by stash/rebuild/rerun/pop):

- task16: files-root-leg, files-row-layout (`sub` anchor not exposed)
- task18: Full titles not exposed (11 gates/observations)
- task19: early journey exception (tile title not matched via UIA)
- task20: filmstrip item0 geometry not exposed

## 12px minimum text (batch 3, Task 6)

`--fs-xs` 11px -> **12px** is the only change (`--fs-sm` was already 12px;
every inline `font-size` in `src/` is 12px or larger, so 12px is now the
floor). Measured in the running app over WebView2 CDP at 125% DPI (CSS px,
1486x783 viewport, gerrardon fixture with a folder tile):

| Element | Before (fs-xs 11) | After (fs-xs 12) | Row budget |
|---|---|---|---|
| Thumbnail tile (video) | 240x168; caption line 19.2 (fs-sm), content budget 135 + 19.2 + 4 = 158.2 vs the 158 content box (168 - 2*4 padding - 2*1 border): a 0.2px line-box overflow; measured caption bottom 565 = content-box bottom | identical - the caption uses `--fs-sm`, unchanged | `GRID_ROW_H` 168: the 0.2px is subpixel rounding of the 19.2 line box, the 12px glyph ink sits inside with half-leading, and the tile clips at the padding box (4px lower), so nothing visible is cut |
| Thumbnail folder meta line | 17.6 line box, bottom 617 vs tile border-box bottom 602.4 (14.6px overflow) | 19.2 line box, bottom 618.6 (16.2px overflow) | Pre-existing, outside the row budget (which counts the caption line); the count badge is inside the image area. Not a regression: the delta is exactly the 1.6px fs-xs line-height increase. |
| Files row | row 30 (20px content box); meta-mono line 17.6, span bottom 426.8 vs content-box bottom 427.8 (1.0px slack) | row 30; meta-mono line 19.2, span bottom 460.0 vs content-box bottom 460.2 (0.2px slack) | `FILES_ROW_H` 30 still contains it |
| Details rows | 390 / 440 wrappers, 132+ CSS slack | same wrappers; vertical-clipping audit found nothing | `DETAILS_ROW_H` / `DETAILS2_ROW_H` unchanged |

Rect measurements are border-box; the row budget is the content box
(168 - 2*4 padding - 2*1 border = 158). The Task 11 table's 165.6 figure for
the tile content used a 16.6px caption metric; the measured fs-sm caption
line is 19.2px, so the correct total is 168.2 (0.2px over the 168 row).

A vertical-clipping audit (every leaf text node against its nearest
overflow ancestor) on the final build reports only the pre-existing folder
meta overflow in Thumbnail, nothing in Files, nothing in Details. No row
constant changed: `home.rs` keeps `GRID_ROW_H` 168 (only its comments were
corrected to the measured metric) and its unit tests are untouched; the
full suite is 325 passed.

The four dimension-hardcoding gates were rerun on the final build: every leg
is identical to its baseline (same PASS/FAIL set, same early exceptions) -
task16 (hub-inputdirs-exact PASS, files-root-leg/files-row-layout FAIL, then
the same journey exception), task18 (14 legs identical), task19
(early journey exception), task20 (10 legs identical, seek + thumbnail legs
PASS). No gate script was re-baselined because no hardcoded dimension moved.
