# UI Polish Batch 3 Implementation Plan (structure and geometry)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the desktop UI hold up at any window size: wrapping toolbars, clamped side rails, a grid whose column count and visible rows follow the viewport, a persons view that fills its flex container, no inherited centering, headings on the type scale, and 12px minimum text - with the virtualizer math, unit tests and dimension-hardcoding gates updated together.

**Architecture:** Most work is `app.css`; the grid measurement extends the `home.rs` virtualizer preamble with a resize-measured viewport (the Filmstrip already uses a ResizeObserver), so the constants become fallbacks and the geometry unit tests get explicit viewport cases. `--fs-xs` moves to 12px in the token layer, and the four gates that hardcode dimensions are re-baselined in the same final task.

**Tech Stack:** Rust, Dioxus 0.7.10, plain CSS tokens, PowerShell gate scripts.

**Spec:** `docs/superpowers/specs/2026-12-15-ui-cross-cutting-review.md` (Batch 3 section)

## Global Constraints

- Applies to `apps/vha-desktop` only.
- No new dependencies; no JS beyond the existing `document::eval` pattern.
- Geometry changes update constants, spacer math and unit tests in the same task, then re-baseline the gates that hardcode dimensions (task16/18/19/20) with baseline comparisons.
- Do not change functional behavior (what is clickable, what opens).
- Styling through tokens; new values as tokens.
- Keep the Japanese copy from batches 1-2 intact.

## Review Focus

1. **Virtualizer drift after a viewport-derived column count** - spacer offsets must stay exact for every column count (1..8). Pinned by Task 5's unit tests over multiple viewport widths.
2. **Nested scrollbars** - the page and the grid both scrolling. Pinned by Task 5's manual scroll check.
3. **Clipped toolbar controls at minimum width** - pinned by Task 1's screenshot at 800x600.
4. **Rails squeezing the grid to zero** - pinned by Task 4's 800x600 screenshot.
5. **Text clipping after --fs-xs 12px** - pinned by Task 6's row-budget recheck and full suite.

---

### Task 1: Toolbar wrapping and flex hygiene

**Files:**
- Modify: `apps/vha-desktop/assets/app.css`

**Interfaces:**
- Produces: `.toolbar-row { flex-wrap: wrap; }`, `.btn { flex: none; white-space: nowrap; }`, `.search-input { min-width: 0; }`, `.photo-toolbar` wrapping with a shrinkable filename span.

- [ ] **Step 1: Apply the rules**

```css
.toolbar-row { flex-wrap: wrap; row-gap: var(--sp-2); }
.btn { flex: none; white-space: nowrap; }
.search-input { min-width: 0; }
.photo-toolbar { flex-wrap: wrap; }
```

- [ ] **Step 2: Verify**

Run: `cargo build --manifest-path apps/vha-desktop/Cargo.toml`, then the app at 800x600: every toolbar control is reachable, nothing clipped; the 30px Files rows keep their height. Light+dark screenshots into `ui-redesign/batch3-toolbar-800x600.png`.

- [ ] **Step 3: Commit**

```bash
git add apps/vha-desktop/assets/app.css
git commit -m "feat(desktop-ui): wrap toolbar rows and pin button labels"
```

---

### Task 2: Main alignment and headings on the scale

**Files:**
- Modify: `apps/vha-desktop/src/app.rs` (`main` inline style with `text-align: center`)
- Modify: `apps/vha-desktop/assets/app.css` (heading rules)

**Interfaces:**
- Produces: `h2 { font-size: var(--fs-xl); line-height: 1.25; }`, `h3 { font-size: var(--fs-lg); }`, `.panel-title { font-size: var(--fs-lg); }`.

- [ ] **Step 1: Remove the inherited centering**

In `app.rs`, drop `text-align: center` from `main`'s style. The empty states that wanted centering already set it themselves (verify with a grep for `text-align` in `app.css`).

- [ ] **Step 2: Map the headings**

Add the h2/h3 rules to the base layer and give `.panel-title` a size. Do not change heading margins beyond what the scale needs.

- [ ] **Step 3: Verify**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml` (321). Then the app: home captions and sidebar labels are left-aligned; the empty state stays centered; the persons/settings/statistics headings are consistent in size. Screenshots.

- [ ] **Step 4: Commit**

```bash
git add apps/vha-desktop/src/app.rs apps/vha-desktop/assets/app.css
git commit -m "feat(desktop-ui): base alignment and heading scale"
```

---

### Task 3: Persons fills its flex container

**Files:**
- Modify: `apps/vha-desktop/assets/app.css` or `apps/vha-desktop/src/persons.rs` (the `height: calc(100vh - 170px)` line)

**Interfaces:**
- Consumes: nothing new.
- Produces: `main` as a full-height flex column; the persons container `flex: 1; min-height: 0; overflow-y: auto;` (the persons root keeps its grid layout).

- [ ] **Step 1: Find the exact site**

Run: `Select-String -Path apps/vha-desktop/src/persons.rs -Pattern '100vh'`
Expected: one hit with the magic `170px`.

- [ ] **Step 2: Replace the magic height**

Remove the calc and give the container `flex: 1; min-height: 0; overflow-y: auto;` (a class if one exists, or keep the inline minimal change). Make sure `main` in `app.rs` is `display: flex; flex-direction: column; min-height: 0;` - add only what is missing.

- [ ] **Step 3: Verify**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml` (321). Then the app: the persons screen fills the window with one scrollbar; resize small and large. Screenshot.

- [ ] **Step 4: Commit**

```bash
git add apps/vha-desktop/src/persons.rs apps/vha-desktop/src/app.rs
git commit -m "fix(desktop-ui): persons fills the window instead of a magic height"
```

---

### Task 4: Clamped side rails

**Files:**
- Modify: `apps/vha-desktop/assets/app.css`

**Interfaces:**
- Produces: `.sidebar { width: clamp(160px, 16vw, 220px); }`, `.details-pane { width: clamp(240px, 26vw, 320px); }`, and a real `min-width` on the grid column.

- [ ] **Step 1: Apply**

```css
.sidebar { width: clamp(160px, 16vw, 220px); }
.details-pane { width: clamp(240px, 26vw, 320px); }
```

and give the middle column (find its class/wrapper in `home.rs`) `min-width: 320px;`.

- [ ] **Step 2: Verify**

The app at 800x600: the grid is still usable (with Task 1's wrapping and the grid's horizontal scroll); at 1920 the rails are at their max. Screenshot both sizes.

- [ ] **Step 3: Commit**

```bash
git add apps/vha-desktop/assets/app.css apps/vha-desktop/src/home.rs
git commit -m "feat(desktop-ui): clamp the side rails"
```

---

### Task 5: Viewport-derived grid columns and visible rows

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (constants ~1107-1187, `grid_geometry` ~1197-1206, window/spacer math ~3282-3327, grid render ~3899, tests)
- Modify: `apps/vha-desktop/assets/app.css` if the grid tracks use a class

**Interfaces:**
- Consumes: the Filmstrip's ResizeObserver pattern in home.rs.
- Produces: `fn grid_columns_for(avail_w: f64, tile_w: f64) -> usize` (at least 1) and `fn visible_rows_for(avail_h: f64, row_h: usize) -> usize` (at least 1), both pure and tested; `grid_viewport: (f64, f64)` state measured from the scroll container.

- [ ] **Step 1: Failing tests**

```rust
#[test]
fn grid_columns_follow_the_available_width() {
    assert_eq!(grid_columns_for(960.0, 240.0), 4);
    assert_eq!(grid_columns_for(480.0, 240.0), 2);
    assert_eq!(grid_columns_for(100.0, 240.0), 1);
}

#[test]
fn visible_rows_follow_the_available_height() {
    assert_eq!(visible_rows_for(840.0, 168), 5);
    assert_eq!(visible_rows_for(100.0, 168), 1);
}
```

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml grid_columns_for` -> FAIL.

- [ ] **Step 2: Implement the pure helpers**

Floor division, minimum 1, with the existing constants as the fallback when no measurement exists yet.

- [ ] **Step 3: Wire the measurement**

Reuse the existing ResizeObserver/eval approach in home.rs to read the grid scroll container's client width/height into a signal; feed `grid_columns_for`/`visible_rows_for` into the CSS `grid-template-columns` (inline computed string is allowed geometry), the spacer math and the visible window instead of `GRID_COLUMNS`/`VISIBLE_ROWS`.

- [ ] **Step 4: Update the geometry tests**

`grid_geometry_per_mode`, `visible_range_matches_spike` and the full-view tests must pass with the constants unchanged (they stay as fallbacks); add the two new tests above. Run the full suite -> 323+ pass.

- [ ] **Step 5: Manual scroll check**

The app at 1920x1080 and 800x600: no gap/overlap at the scroll end in Thumbnail mode, the last row clickable, and the page itself does not scroll (only the grid).

- [ ] **Step 6: Gate comparison**

`cargo build ...` then task20-seek-scrub.ps1 and task18-full-view.ps1: the hardcoded `TILE_W=240` and full-view dimensions are unchanged by this task (the tile width does not change), so the expected outcome is baseline-identical. If any leg changes status, stop and report.

- [ ] **Step 7: Commit**

```bash
git add apps/vha-desktop/src/home.rs apps/vha-desktop/assets/app.css
git commit -m "feat(desktop-ui): grid columns and rows follow the viewport"
```

---

### Task 6: 12px minimum text and the final gate re-baseline

**Files:**
- Modify: `apps/vha-desktop/assets/app.css` (type tokens)
- Modify: `apps/vha-desktop/src/home.rs` (only if a row budget must change - with its tests)
- Modify: `apps/vha-desktop/gate-regression/task16-folders-files.ps1`, `task18-full-view.ps1`, `task19-details-views.ps1`, `task20-seek-scrub.ps1` (only if dimensions changed)

**Interfaces:**
- Consumes: everything above.
- Produces: `--fs-xs: 12px`; a recorded measurement note in `ui-redesign/geometry-notes.md`.

- [ ] **Step 1: Measure the current budgets**

Run the app at 125% DPI, open Thumbnail and Files modes and the Details rows; note the caption/meta heights (the row-budget comments in home.rs say the caption line box is ~19.2 at fs-sm and the tile content budget is 165.6 for GRID_ROW_H 168).

- [ ] **Step 2: Change the token**

`--fs-xs: 12px` (from 11px). Do not change the other sizes this batch.

- [ ] **Step 3: Recheck the budgets**

Run the full suite. Then the app: no clipped caption or badge in Thumbnail/Files/Details. If a row clips, adjust the affected constant (GRID_ROW_H / FILES_ROW_H) with its unit test, and record the new values in geometry-notes.md.

- [ ] **Step 4: Re-baseline the gates that hardcode dimensions**

Only the ones whose dimensions actually changed. For each, run it on the stashed baseline first, record both summaries, then update the script and rerun.

- [ ] **Step 5: Commit**

```bash
git add apps/vha-desktop/assets/app.css apps/vha-desktop/src/home.rs apps/vha-desktop/gate-regression
git commit -m "feat(desktop-ui): 12px minimum text and gate re-baseline"
```
