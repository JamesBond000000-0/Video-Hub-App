# Home geometry - final values (Task 11)

Measured in the running app at 125% DPI (UIA physical px / 1.25 = CSS px) on
a 45-item fixture. The full measurement log lives in the workspace notes
(`.superpowers/sdd/2026-12-15-desktop-ui-redesign/geometry-notes.md`).

## Final constants (`apps/vha-desktop/src/home.rs`)

| Constant | Value | Why |
|---|---|---|
| `TILE_W` | 240.0 | Tile track is 240; the 232px image fits inside the 1px border (eats 2px of the 4px padding, pre-existing). Unchanged. |
| `GRID_COLUMNS` | 4 | 4*240 = 960 fits the grid column at the tested and minimum window widths. Unchanged. |
| `GRID_ROW_H` | **168** (was 195) | Tile content is 165.6 CSS (135 image + 16.6 caption + 4 margin + 8 padding + 2 border). 168 is the smallest 8px step that contains it; the grid pins `grid-auto-rows: 168px` so the row pitch equals the virtualizer row exactly. |
| `VISIBLE_ROWS` | 5 | Unchanged; viewport is now 5*168 = 840. |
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
