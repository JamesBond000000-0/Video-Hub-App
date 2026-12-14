# Phase 3 Slice 4 — Statistics Screen Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a read-only Statistics screen (`Screen::Statistics`) to the Dioxus desktop shell showing Angular's hub metric tables (folders/files, extraction settings, video lengths, file sizes) computed from the in-memory hub object.

**Architecture:** New pure module `statistics.rs` (aggregation + Angular pipe-format ports, unit-tested) and a `StatisticsView` component rendering tables from `hub_object`/`hub_path` Signals. `app.rs` gains the `Screen::Statistics` variant + `統計` header nav button. No core changes.

**Tech Stack:** Rust / Dioxus 0.7.10 / serde_json

**Spec:** `docs/superpowers/specs/2026-12-14-phase3-statistics-design.md`

## Global Constraints

- Dioxus **0.7.10** fixed; fork untouched; **zero `crates/vha-core` changes**.
- Baselines: desktop 136 passed; root workspace 65 passed / 2 ignored; exactly 2 baseline warnings.
- GUI on copies only (inputDirs rewritten pre-launch; never scan `Downloads\aniota`); original hub SHA-256 `2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B` guarded (TEMP copy fallback per task9–11 precedent, path logged).
- Disk check before builds; no package-wide `cargo fmt`; commits via `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com"`.

## Review Focus

- Average rounding diverging from JS `Math.round` on `.5` (lengths: 295.5 → 296).
- Empty hub rendering NaN/0 artifacts instead of `-`.
- `numOfFolders` read from settings.json (does not exist there) instead of the hub object.
- Deleted elements leaking into counts (must skip `deleted==true`, mirroring `map_images`).
- Clip rows appearing when `clipSnippets == 0` (Angular hides them).

---

### Task 1: statistics.rs helpers + Statistics screen

**Files:**
- Create: `apps/vha-desktop/src/statistics.rs` (helpers, view, tests)
- Modify: `apps/vha-desktop/src/app.rs` (`Screen::Statistics`, nav button `統計`, render arm)
- Modify: `apps/vha-desktop/src/main.rs` (module declaration)

**Interfaces:**
- Produces (exact names):
  - `pub(crate) struct HubStats { pub file_count: u64, pub duration_min: Option<f64>, pub duration_max: Option<f64>, pub duration_total: f64, pub duration_avg: f64, pub size_min: Option<u64>, pub size_max: Option<u64>, pub size_total: u64, pub size_avg: u64 }`
  - `pub(crate) fn compute_hub_stats(images: &Value) -> HubStats` — iterates the array, skips entries that are not objects or have `deleted == true`; `duration`/`fileSize` non-numeric ⇒ 0; min/max `None` iff count==0; avg = `(total / n as f64).round()` (duration f64; size rounded to u64 via `round()`).
  - `pub(crate) fn format_length_folder(secs: f64) -> String` — exact port of `lengthPipe:'folder'` (`src/app/pipes/length.pipe.ts:52-65`) — read it and copy thresholds/formatting verbatim.
  - `pub(crate) fn format_file_size_mb(bytes: u64) -> String` — exact port of `fileSizePipe` Windows branch (`src/app/pipes/file-size.pipe.ts:24-66`, base 1,048,576) — read and copy rounding/unit thresholds verbatim.
  - `pub(crate) fn num_of_folders(hub: &Value) -> u64` — `hub["numOfFolders"]` if a non-negative integer, else distinct `partialPath` count over non-deleted images, else 0.
  - `pub(crate) fn screenshot_settings_view(hub: &Value) -> ScreenshotSettingsView` with `pub(crate) struct ScreenshotSettingsView { pub height: f64, pub fixed: bool, pub n_per_video: f64, pub clip_snippets: f64, pub clip_height: f64, pub clip_snippet_length: f64 }` — defaults `{height:288, fixed:false, n:5, clipHeight:144, clipSnippetLength:1, clipSnippets:0}` filling missing/non-numeric keys.
  - `StatisticsView` component props: `hub_object: Signal<Option<Value>>`, `hub_path: Signal<String>` (match `app.rs` Signal types).

- [ ] **Step 1: Write failing tests** — aggregation on synthetic images (min/max/total/avg incl. 295.5→296, deleted skip, non-object/missing-field entries, empty ⇒ None min/max, photo entry counted), both formatters (threshold boundaries copied from the pipes' own logic), num_of_folders fallback, screenshot defaults fill.
- [ ] **Step 2: Run, confirm failure** — `cargo test --manifest-path apps/vha-desktop/Cargo.toml -- statistics::`.
- [ ] **Step 3: Implement** helpers + view: heading (hubName + hub_path), source folder list (inputDirs sorted by numeric key; path text; `watch` marker text when true), left table (General: folders/files; Extraction settings rows with clip rows only when `clip_snippets > 0`, formatted `"{height}px"` / `"{n} per video"` vs `"one every {n} minutes"` / `"{clipSnippets} per video"` vs `"do not extract"` / `"{clipSnippetLength} seconds"`), right table (Video lengths + File sizes, `-` when None). No hub ⇒ empty-state text. Labels: follow the shell's existing Japanese-label convention where a precedent exists in `home.rs`/`settings.rs` details (e.g. 長さ/サイズ), English key names otherwise — keep consistent within the view and list choices in the report.
- [ ] **Step 4: Run both suites** green, no new warnings.
- [ ] **Step 5: Commit** — `feat(desktop): add statistics screen with hub metrics`.

### Task 2: GUI verification on copies + record

**Files:**
- Create: `apps/vha-desktop/gate-regression/task12-statistics.ps1`
- Modify: `tools/dioxus-spike/GATE_RESULTS.md` (Phase 3 slice-4 record)

**Interfaces:**
- Consumes: Task 1 build; fixture copies per Global Constraints (visual-check2 copy with rewritten inputDirs; fresh 2-video wizard hub from `dioxus-spike-videos` copies). Expected values computed by the script from each copy's on-disk `.vha2` (durations, fileSizes, numOfFolders, screenshotSettings) using the same rounding rules — not hardcoded.

- [ ] **Step 1: Write + run** (rebuild exe; disk check): open copy1 → Statistics screen asserts folders/files rows + extraction rows + length/size rows equal script-computed expectations → close; wizard-create hub2 from the 2 designated copies → Statistics asserts distinct min/max/total/average values → clean × exits; original SHA before/after. Evidence in `task12-out/` (uncommitted ok).
- [ ] **Step 2: Record + commit** — `docs(spike): record phase 3 statistics verification`.

## Self-Review

- Spec coverage: all display rows and settled deviations (deleted-skip, empty `-`, no kind filter) have owning steps/tests.
- Step scan: exact signatures/commands pinned; formatter thresholds delegated to the cited Angular pipe lines (reading them is the implementer's one unavoidable lookup, with the source line given).
- Type consistency: names defined in Task 1, consumed in Task 2 script expectations.
- Review Focus: rounding (Step 1 test), empty hub (Step 1), numOfFolders source (helper), deleted-skip (Step 1), clip-row conditional (Step 1 + GUI).
