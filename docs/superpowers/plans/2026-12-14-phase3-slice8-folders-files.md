# Phase 3 Slice 8 — Files View & Folder Synthetics Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port Angular's folder synthetics (grouped folder rows, `*UP*`, breadcrumbs, navigation) for Thumbnail/Files/Clips views, add the Files text-row view, and enable the `folderSize` sort modes — shell-side only, zero core changes.

**Architecture:** Pure folder-view stage in `query.rs` (`GridRow` enum + `folder_view` grouping/aggregation + row sorting incl. UP pinning). `home.rs` renders rows per view mode and owns navigation interactions; `app.rs` owns `folder_path` + `show_folders` Signals (settings-backed); `settings.rs` gains the `randomizeFoldersScreenshots` toggle row.

**Tech Stack:** Rust / Dioxus 0.7.10 / serde_json

**Spec:** `docs/superpowers/specs/2026-12-14-phase3-slice8-folders-files-design.md` (Angular source: `src/app/pipes/folder-view.pipe.ts`, `src/app/components/views/file/*`, `thumbnail.component.html` folder branch, `breadcrumbs.component.html`)

## Global Constraints

- Dioxus **0.7.10** fixed; fork untouched; **zero `crates/vha-core` changes**.
- Baselines: desktop 221 passed; root workspace 65 passed / 2 ignored; exactly 2 baseline warnings.
- GUI fixture: temp source layout built from copies of the 2 designated mp4s only (`root/A.mp4`, `sub/B.mp4`, optional `sub/inner/` third copy of A); never scan `Downloads\aniota`; original SHAs guarded (hub `2BBF4BD6…04B`, settings `49386FF0…24F`; TEMP-copy precedent).
- Disk check before builds; no package-wide `cargo fmt`; commits via `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com"`.

## Review Focus

- Folder stage running before filters/count (count must stay pre-collapse; filters apply to real files only).
- Synthetics leaking into selection/batch/photo lists or persisted into hub JSON on save (rows are display-only; hub object untouched).
- UP row not pinned first under every sort mode (incl. random).
- Navigation path not cleared on hub open / `showFolders` off (stale prefix yields empty grid).
- Preview-hash selection unstable across renders (flickering thumbs) when randomize is on.

---

### Task 1: query.rs folder stage + row sorting + GridItem display strings

**Files:**
- Modify: `apps/vha-desktop/src/query.rs` (GridRow/FolderItem/folder_view/row sort + FolderSize modes)
- Modify: `apps/vha-desktop/src/home.rs` (`GridItem` display-string fields + mapping)

**Interfaces:**
- Consumes: `GridItem` (post slice-7 fields).
- Produces:
  - `GridItem` new fields: `duration_display: String, file_size_display: String, resolution: String` (from element JSON keys of the same names; missing ⇒ `""`). Existing details-pane formatting unchanged.
  - `pub(crate) struct FolderItem { pub name: String, pub partial_path: String, pub count: u64, pub total_duration: f64, pub total_size: u64, pub stars_avg: f64, pub times_played_max: f64, pub last_played_max: f64, pub mtime_max: f64, pub birthtime_min: f64, pub preview_hashes: Vec<String> }`
  - `pub(crate) enum GridRow { File(GridItem), Folder(FolderItem), Up { parent_path: String } }` (derive Clone; GridItem already Clone).
  - `pub(crate) fn folder_view(items: Vec<GridItem>, nav_path: &str, randomize: bool) -> Vec<GridRow>` — subset = items whose `partial_path == nav_path` or starts with `nav_path + "/"` (root `""`: all items; a direct file's remainder after the prefix contains no `/`); group remainder-first-segment; `""` remainder ⇒ File rows in input order; each non-empty segment ⇒ FolderItem aggregated per `determineFolderProperties` (copy its exact rules incl. star average from `folder-view.pipe.ts:32-79`); preview hashes: first 4 in encounter order, or when `randomize && count > 4` a deterministic pseudo-random 4 (LCG seeded from FNV-1a of folder partial_path XOR count — stable across renders); `Up` first when nav_path non-empty, `parent_path` = nav_path up to last `/` (`""` at top level). Order before sorting: UP, then folders/files interleaved as encountered? Angular preserves first-appearance order of groups relative to files via its push order — read the pipe and mirror its row order exactly.
  - `SortMode::FolderSizeAsc/FolderSizeDesc` variants + `from_setting`/`to_setting` (`folderSizeAsc`/`folderSizeDesc`).
  - `pub(crate) fn sort_rows(rows: &mut Vec<GridRow>, mode: SortMode, shuffle_seed: u64)` — UP pinned first (extract, sort rest, prepend); Folder rows compare by mapped aggregate keys (size=`total_size`, time=`total_duration`, tags=`count`?? — NO: read sorting.pipe semantics for synthetics: generic property compare on the synthetic element's fields — duration=sum, fileSize=sum, timesPlayed=max, lastPlayed=max, mtime=max, birthtime=min, stars=avg, fps=0, tags count = ??? synthetics have no tags array (treat 0), hash = colon-joined previews string compare, alphabet = fileName = folder name, aspect = 0/0 NaN-equal, folderSize = count for Folder rows and `parseInt(file_size_display)` for File rows); File rows use existing `sort_items` key logic — refactor: extract the per-item compare into a shared key function used by both `sort_items` (files only) and `sort_rows` so modes can't drift.
  - `pub(crate) fn format_folder_count(count: u64) -> String` — `folderSizePipe`: `>= 1000 ⇒ "{count/1000}k"` (check exact rounding in `folder-size.pipe.ts` and mirror).

- [ ] **Step 1: Write failing tests** (grouping at root and nested prefix, UP parent computation incl. top-level, every aggregate incl. star-average rule, preview selection first-4 + randomize stability/determinism, row order mirroring, UP pinning under asc/desc/random, folderSize compare file-vs-folder, format_folder_count boundaries, display-string mapping defaults).
- [ ] **Step 2: Run, confirm failure.**
- [ ] **Step 3: Implement** (read `folder-view.pipe.ts` fully first; mirror aggregation exactly).
- [ ] **Step 4: Run both suites** green.
- [ ] **Step 5: Commit** — `feat(desktop): add folder synthetics grouping and row sorting`.

### Task 2: Home integration — folder rendering, navigation, breadcrumbs

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (row rendering per view mode, folder/UP clicks, breadcrumbs bar)
- Modify: `apps/vha-desktop/src/app.rs` (`folder_path` + `show_folders` Signals, clear rules, pipeline stage insertion, HomeView props)

**Interfaces:**
- Consumes: Task 1 `folder_view`/`sort_rows`/`GridRow`; existing filtered `Vec<GridItem>` pipeline point (post-count, pre-sort).
- Produces:
  - App Signals: `folder_path: Signal<String>` (init `""`, cleared on `final-object-returning` and when `show_folders` turns off), `show_folders: Signal<bool>` (init from settings `buttonSettings.showFolders` default false; toggle writes back via commit path).
  - Pipeline: count text computed pre-folder-stage (existing); when `show_folders && view ∈ {Thumbnail, Files, Clips}` apply `folder_view(filtered, &folder_path, randomize_on)` then `sort_rows`; else rows = files via existing `sort_items`.
  - Rendering: Thumbnail folder tile — count==1: single preview img full-bleed; else 2×2 grid of preview thumbs (`media_url("thumbnails", hash, "jpg")`); count badge via `format_folder_count`; title = folder name; badges = total duration (`format_duration`) + total size (`format_file_size`). Clips folder tile — up to 4 `<video muted loop autoplay poster=thumbnail>` mini players + `{name} [{count} files]`. UP tile — chevron text `⌃` + `..` label (shell has no icon font; text glyph acceptable, document). File rows unchanged.
  - Clicks: folder row click ⇒ `folder_path.set(item.partial_path)` + scroll reset (existing scroll Signal reset mechanism — reuse); UP click ⇒ `folder_path.set(parent_path)`; folder rows ignore dblclick/right-click (no handlers); batch mode: folder rows not selectable (click still navigates — Angular parity: batch check happens in video click path only; document).
  - Breadcrumbs bar above grid when `show_folders` and view ∈ set: `Home` + one chip per path segment; click segment ⇒ set path to that prefix; Home ⇒ `""`.
  - Toolbar `showFolders` toggle button (label `フォルダ` — follow shell label conventions) reflecting/writing the Signal + settings persistence.

- [ ] **Step 1: Implement** integration. Run both suites (existing tests must stay green; add tests for path clear rules where factored).
- [ ] **Step 2: Commit** — `feat(desktop): render folder synthetics with navigation and breadcrumbs`.

### Task 3: Files view + Ctrl+6 wiring + randomize setting

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (`ViewMode::Files` variant, toolbar button, Files row rendering, row-height geometry per mode)
- Modify: `apps/vha-desktop/src/app.rs` (dispatcher `showFiles` arm sets view_mode)
- Modify: `apps/vha-desktop/src/settings.rs` (`randomizeFoldersScreenshots` toggle row)

**Interfaces:**
- Consumes: Tasks 1–2 rows; existing virtualization (fixed row height per mode — Files rows are short text rows; choose a constant and document).
- Produces:
  - `ViewMode::Files` + toolbar button `Files` (label per shell convention) + `showFiles` dispatch arm. Persisted view restore is out of scope (view_mode already App-owned, default Thumbnail — unchanged).
  - Files row (file): resolution label (GridItem.resolution else derived bucket label from res_bucket? use mapped `resolution` string, fallback `{width}×{height}`), cleanName, `({file_size_display})`, duration right (`duration_display` mapped else `format_duration`), heart `♥` when stars == 5.5. Folder row: marker `📁`-free text glyph (e.g. `▸`), name, count (`format_folder_count`), total size via `format_file_size_mb` (slice-4 statistics helper — reuse), total duration via `format_length_folder`. UP row: chevron only.
  - Row click/dblclick semantics identical to grid (select/open via existing handlers; folders navigate).
  - Settings toggle `randomizeFoldersScreenshots` (default true) via existing commit pattern.

- [ ] **Step 1: Implement.** Run both suites.
- [ ] **Step 2: Commit** — `feat(desktop): add files view with folder rows`.

### Task 4: GUI verification on subfolder fixture + record

**Files:**
- Create: `apps/vha-desktop/gate-regression/task16-folders-files.ps1`
- Modify: `tools/dioxus-spike/GATE_RESULTS.md` (Phase 3 slice-8 record)

**Interfaces:**
- Consumes: Tasks 1–3 exe. Script builds temp source layout `root/A.mp4` + `sub/B.mp4` (+ `sub/inner/A-copy.mp4` from the same designated copy) by copying designated files, wizard-imports into fresh temp hub, settings COPY with `showFolders` on.

- [ ] **Step 1: Write + run**: Files view root leg (A file row + `sub` folder row with count/total), Thumbnail folder tile visible (screenshot), enter sub (UP + B + inner folder), breadcrumb Home returns, folderSizeDesc sort orders `sub` (count 2 incl. inner) before `A` file-row per Angular semantics as implemented (assert observed order matches script expectation derived from its own layout), toggle showFolders off ⇒ flat list, clean ×; disk re-read copy `.vha2`: no `*FOLDER*` cleanName persisted; SHA guards before/after.
- [ ] **Step 2: Record + commit** — `docs(spike): record phase 3 folders files verification`.

## Self-Review

- Spec coverage: Goals 1–7 → Tasks 1–3, verification Task 4.
- Step scan: exact types/signatures pinned; Angular aggregation delegated to cited pipe lines with mirror duty stated.
- Type consistency: `GridRow`/`FolderItem` defined Task 1, consumed verbatim later; `sort_items` refactor shared-key requirement prevents drift.
- Review Focus: count pre-collapse (Task 2 stage placement), synthetic leakage (display-only rows; Task 4 disk check), UP pinning (Task 1 tests), nav clear rules (Task 2), preview stability (Task 1 seeded-random test).
