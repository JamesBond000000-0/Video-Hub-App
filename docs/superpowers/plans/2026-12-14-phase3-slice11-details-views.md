# Phase 3 Slice 11 — Details & Details2 Views Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Extract the slice-9 details-pane meta editor into a reusable `MetaEditor` component and render it per-row in new Details (1 column) and Details2 (2 columns) view modes.

**Architecture:** `home.rs` refactor: editor controls become a component keyed by image index, consumed by both the details pane and Details rows. `grid_geometry` gains Details `(1, DETAILS_ROW_H)` and Details2 `(2, DETAILS_ROW_H)`; folder stage stays inactive in both. Dispatch arms `showDetails`/`showDetails2` wired in `app.rs`.

**Tech Stack:** Rust / Dioxus 0.7.10 / serde_json

**Spec:** `docs/superpowers/specs/2026-12-14-phase3-slice11-details-views-design.md` (Angular: `src/app/components/views/details/*`, `meta/meta.component.*`)

## Global Constraints

- Dioxus **0.7.10** fixed; fork untouched; **zero `crates/vha-core` changes**.
- Baselines: desktop 265 passed; root workspace 65 passed / 2 ignored; exactly 2 baseline warnings.
- GUI on copies only (fresh wizard hub from designated copies; editor round-trips disk-checked); original SHAs guarded (`2BBF4BD6…04B` hub, `49386FF0…24F` settings; TEMP precedent); never scan `Downloads\aniota`.
- Disk check before builds; no package-wide `cargo fmt`; commits via `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com"`.

## Review Focus

- Extraction changing details-pane behavior (seeding, WIP keying, commit triggers must be identical — slice-9 tests + GUI spot re-check).
- Two editors for the same item (pane + row) fighting over WIP state (single source: hub object + per-editor local WIP keyed by index; last commit wins is acceptable and must be documented).
- Details2 half-width clipping meta controls unusably (fixed height + overflow hidden).
- Folder synthetics leaking into Details modes (stage must stay inactive).

---

### Task 1: Extract MetaEditor component + Details geometries

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (component extraction, `ViewMode::Details/Details2` variants, `grid_geometry` arms, constants)

**Interfaces:**
- Consumes: slice-9 details-pane editor code (read it fully first) and its tests.
- Produces:
  - `MetaEditor` component in `home.rs`: props carry the item's index-keyed editor state exactly as the pane uses today (same Signals/callbacks: `on_meta_mutate`, `on_tag_mutate`, meta toggle bools, hub item `GridItem` clone or index+hub read — follow the pane's current data flow, document the prop shape in the report). Behavior identical: stars widget, year input, notes, rename, tags editor, thumbnail-replace button, meta visibility rows, face strip read-only when face payload present (persons.rs group derivation reuse; time chips play via slice-9 persons play path if already factored — otherwise omit chips and document).
  - Details pane refactored to render `MetaEditor` for the selected item (no behavior change; existing slice-9 tests must pass unmodified except mechanical prop plumbing).
  - `DETAILS_ROW_H` constant (choose from content needs; document derivation — must fit stars+year+notes+tags blocks at compact spacing) and `grid_geometry` arms: Details `(1, DETAILS_ROW_H)`, Details2 `(2, DETAILS_ROW_H)`.

- [ ] **Step 1: Extract** with no behavior change; run suites (must stay green at 265+).
- [ ] **Step 2: Commit** — `refactor(desktop): extract reusable meta editor component`.

### Task 2: Details/Details2 row rendering + mode wiring

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (row rendering for both modes, toolbar buttons)
- Modify: `apps/vha-desktop/src/app.rs` (`showDetails`/`showDetails2` dispatch arms)

**Interfaces:**
- Consumes: Task 1 `MetaEditor` + geometry; existing thumbnail rendering (hover scrub incl. photo branch) and selection/open handlers.
- Produces:
  - Details row: left thumbnail block (reuse Thumbnail-mode tile rendering incl. hover scrub + photo rules), right `MetaEditor` for that item. Row kinds: files only (folder stage inactive — verify via `folder_stage_active`).
  - Details2: same row in 2-column geometry.
  - Toolbar buttons for both modes (labels per shell convention; active-bold + explicit `font-weight: normal` inactive per slice-6 lesson).
  - Dispatch arms set `view_mode` accordingly.

- [ ] **Step 1: Implement.** Run both suites.
- [ ] **Step 2: Commit** — `feat(desktop): add details and details2 view modes`.

### Task 3: GUI verification + record

**Files:**
- Create: `apps/vha-desktop/gate-regression/task19-details-views.ps1`
- Modify: `tools/dioxus-spike/GATE_RESULTS.md` (Phase 3 slice-11 record)

**Interfaces:**
- Consumes: Tasks 1–2 exe; fresh 2-video wizard hub (designated copies); settings COPY.

- [ ] **Step 1: Write + run**: Details via toolbar (and Ctrl+4 if feasible): both rows show thumb + editor; set stars via ROW editor ⇒ disk stars; Details2 via Ctrl+5: 2 columns visible (both items on one row band); back to Thumbnail; details PANE spot-check: set year via pane ⇒ disk (extraction regression); clean ×; SHA guards. Screenshot evidence for layout/clipping observations.
- [ ] **Step 2: Record + commit** — `docs(spike): record phase 3 details views verification`.

## Self-Review

- Spec coverage: Goals 1–4 → Tasks 1–2, verification Task 3.
- Step scan: extraction-first ordering keeps behavior risk in its own gated commit.
- Type consistency: `MetaEditor` produced Task 1, consumed Task 2 verbatim.
- Review Focus: pane regression (existing tests + Task 3 spot-check), WIP keying (existing tests), folder-stage exclusion (existing stage test extended), half-width fit (Task 3 screenshot).
