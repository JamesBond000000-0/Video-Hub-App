# Phase 3 Slice 10 — Full View Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add Angular's Full view (all screenshots per video as stacked filmstrip rows) to the Dioxus shell via variable-height virtualization scoped to that mode.

**Architecture:** Pure geometry helpers in `home.rs` (per-item heights, prefix sums, visible window, thumb-index-from-click) with unit tests; Full rendering branch in the existing row renderer; `ViewMode::Full` + toolbar + `showFullView` dispatch arm. Other modes keep the fixed-row virtualizer byte-identical.

**Tech Stack:** Rust / Dioxus 0.7.10 / serde_json

**Spec:** `docs/superpowers/specs/2026-12-14-phase3-slice10-full-view-design.md` (Angular: `src/app/components/views/full/full.component.{ts,html}`)

## Global Constraints

- Dioxus **0.7.10** fixed; fork untouched; **zero `crates/vha-core` changes**.
- Baselines: desktop 258 passed; root workspace 65 passed / 2 ignored; exactly 2 baseline warnings.
- GUI on copies only (fresh wizard hub from designated copies; expectations computed from copy `.vha2` `screens` values); original SHAs guarded; never scan `Downloads\aniota`.
- Disk check before builds; no package-wide `cargo fmt`; commits via `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com"`.

## Review Focus

- Variable-height math breaking scroll (wrong total height, items unreachable, or window selection skipping items at boundaries).
- Fixed-row modes regressing (Thumbnail/Filmstrip/Clips/Files geometry must be byte-identical).
- Folder synthetics appearing in Full view (stage must stay excluded).
- Thumb index from click computed off-by-one (affects defaultScreen + future seek).

---

### Task 1: Full-view geometry helpers + variable virtualization

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (geometry helpers, `ViewMode::Full` variant, virtualization branch for Full mode only)

**Interfaces:**
- Consumes: existing `grid_geometry` / `visible_range` fixed-row machinery (read first; Full branch must not alter other modes' math).
- Produces:
  - Constants: `FULL_GALLERY_W: f64 = 1000.0`, `FULL_IMG_H: f64` (document derivation from existing geometry, e.g. Filmstrip image height), `FULL_ROW_PAD: f64` (Angular's +30 allowance scaled/documented).
  - `pub(crate) fn full_row_height(screens: u64) -> f64` — `per_row = max(1, floor(FULL_GALLERY_W / (FULL_IMG_H*16/9)))`; `rows = ceil(max(screens,1)/per_row)`; returns `rows*FULL_IMG_H + FULL_ROW_PAD`.
  - `pub(crate) fn full_prefix_heights(rows: &[GridRow-or-screens-list]) -> Vec<f64>` — prefix sums starting at 0.0 (signature over `&[u64]` screens list is acceptable if documented; rows variant must handle File rows only — Full mode folder stage is inactive so rows are files; assert/document).
  - `pub(crate) fn full_visible_window(prefix: &[f64], scroll_top: f64, viewport_h: f64) -> (usize, usize)` — binary search first item with `prefix[i+1] > scroll_top`, last with `prefix[i] < scroll_top+viewport_h`, clamped; overscan ±1 applied by caller or here (document).
  - `pub(crate) fn full_thumb_index_at(screens: u64, strip_row: usize, frac_x: f64) -> usize` — `strip_row*per_row + floor(frac_x*per_row)` clamped to `screens-1` (screens 0 ⇒ 0).
  - Virtualization: when `view_mode == Full`, spacer/total height from prefix sums and window from `full_visible_window`; other modes unchanged.

- [ ] **Step 1: Write failing tests** (row heights for screens 1/per_row/per_row+1/large, prefix sums, window at boundaries 0/middle/end/empty, thumb index clamping).
- [ ] **Step 2: Run, confirm failure.**
- [ ] **Step 3: Implement** helpers + Full virtualization branch.
- [ ] **Step 4: Run both suites** green.
- [ ] **Step 5: Commit** — `feat(desktop): add full-view variable height geometry`.

### Task 2: Full row rendering + mode wiring

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (Full row component, toolbar button)
- Modify: `apps/vha-desktop/src/app.rs` (`showFullView` dispatch arm)

**Interfaces:**
- Consumes: Task 1 geometry; existing selection/open handlers, `media_url("filmstrips", hash, "jpg")`, slice-9 heart toggle helper.
- Produces:
  - Full row: title (cleanName when `showMoreInfo`-equivalent prop on — reuse the existing meta visibility threading if present, else document), `rows_i` strip divs (`background-image` filmstrip URL, `background-size: auto {FULL_IMG_H}px`, `background-position-x: -{row*img_w}px`, height FULL_IMG_H), heart button (stop_propagation, toggles via existing meta mutation).
  - Interactions: click selects (existing), dblclick opens item (existing on_open), Ctrl+Shift+click ⇒ `SetDefaultScreen` with `full_thumb_index_at` from click fraction (slice-9 gesture reuse; batch mode ignores like other gestures).
  - Toolbar Full button (label per shell convention, e.g. `全画面` — check existing button labels for view names and mirror style); active-bold convention incl. explicit `font-weight: normal` inactive (slice-6 style-restore lesson).
  - Dispatcher: `showFullView` arm sets `view_mode = Full` (arm exists in map; verify current inert `_` arm replaced).

- [ ] **Step 1: Implement.** Run both suites.
- [ ] **Step 2: Commit** — `feat(desktop): render full view filmstrip rows`.

### Task 3: GUI verification + record

**Files:**
- Create: `apps/vha-desktop/gate-regression/task18-full-view.ps1`
- Modify: `tools/dioxus-spike/GATE_RESULTS.md` (Phase 3 slice-10 record)

**Interfaces:**
- Consumes: Tasks 1–2 exe; fresh wizard hub from 2 designated copies with screenshot settings producing screens > per_row for at least one item (script reads copy `.vha2` screens and computes expected row counts from the same constants — constants read from home.rs by the script author, documented in script header).

- [ ] **Step 1: Write + run**: activate Full (toolbar or Ctrl+3) → both items show stacked strip rows (screenshot; row count via UIA heights ≥ expected), scroll reaches second item, click selects, dblclick opens (player launch may occur — designated copies only; if the default player would launch, instead assert via Play button state change OR accept launch+close of player as the open proof and record it), Ctrl+Shift+click sets defaultScreen (disk), back to Thumbnail unchanged; SHAs guarded.
- [ ] **Step 2: Record + commit** — `docs(spike): record phase 3 full view verification`.

## Self-Review

- Spec coverage: Goals 1–4 → Tasks 1–2, verification Task 3.
- Step scan: constants and signatures pinned; helper derivations documented where the shell lacks measured width.
- Type consistency: helper names defined Task 1, consumed Task 2 verbatim.
- Review Focus: boundary tests in Task 1; fixed-mode regression covered by existing suite + Task 3 return-to-Thumbnail leg.
