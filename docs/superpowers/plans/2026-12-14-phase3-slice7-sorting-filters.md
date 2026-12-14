# Phase 3 Slice 7 — Sorting & Filter Pipes Parity Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port Angular's home pipe chain (sorting modes, token-set filters, only-views, hide-offline, magic/regex/fuzzy/startsWith searches, duplicate finders, six range filters) to the Dioxus shell as a pure `query.rs` pipeline plus minimal UI controls, with zero core changes.

**Architecture:** New pure module `query.rs` (sort modes, token predicates, duplicate filters, fuzzy ranking, range init) operating on extended `GridItem`s. `app.rs` owns sort/range/token Signals initialized from settings + hub data; `home.rs` applies the pipeline in Angular order and renders controls; `settings.rs` gains the filter/sort toggle rows. Two new desktop deps: `regex`, `fuzzy-matcher`.

**Tech Stack:** Rust / Dioxus 0.7.10 / serde_json / regex / fuzzy-matcher

**Spec:** `docs/superpowers/specs/2026-12-14-phase3-slice7-sorting-filters-design.md` (incl. recon §3 chain semantics — read `home.component.html:917-1020` chain and each pipe file cited there)

## Global Constraints

- Dioxus **0.7.10** fixed; fork untouched; **zero `crates/vha-core` changes** (connected_sources is an existing read-only helper — call it, don't modify).
- New deps allowed ONLY: `regex = "1"`, `fuzzy-matcher = "0.3"` in `apps/vha-desktop/Cargo.toml`.
- Baselines: desktop 190 passed; root workspace 65 passed / 2 ignored; exactly 2 baseline warnings.
- GUI on copies only (designated 2 videos; never scan `Downloads\aniota`); original SHAs guarded (hub `2BBF4BD6…04B`, settings `49386FF0…24F`; TEMP-copy precedent).
- Disk check before builds; no package-wide `cargo fmt`; commits via `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com"`.

## Review Focus

- Sorting silently not applied (Signal not threaded, or fuzzy-active skip leaking into normal mode).
- Token-set `/`-prefix shortcut applied to file/notes sets (Angular: folder only, case-sensitive).
- Range bounds using ≥/≤ instead of Angular's strict inequalities (boundary items flip visibility).
- Duplicate finder dropping the first of each pair or including non-adjacent matches.
- Settings toggles for sort options not gating dropdown entries (or gating `default`/`random`, which are always present).

---

### Task 1: GridItem extensions + query.rs pure pipeline

**Files:**
- Create: `apps/vha-desktop/src/query.rs`
- Modify: `apps/vha-desktop/src/home.rs` (`GridItem` new fields + `map_images` mapping)
- Modify: `apps/vha-desktop/src/main.rs` (mod decl)
- Modify: `apps/vha-desktop/Cargo.toml` (add `regex`, `fuzzy-matcher`)

**Interfaces:**
- Consumes: `crate::home::GridItem` (after extension).
- Produces:
  - `GridItem` new fields: `birthtime: f64, mtime: f64, fps: f64, playlist: Option<f64>, year: Option<i64>, res_bucket: f64, notes: String` (from element JSON; missing ⇒ 0/None/empty; `year` only integer-valued numbers; `notes` via `as_str().unwrap_or("")`).
  - `pub(crate) enum SortMode { Default, AlphabetAsc, AlphabetDesc, AlphabetAsc2, AlphabetDesc2, AspectAsc, AspectDesc, CreatedAsc, CreatedDesc, FpsAsc, FpsDesc, Hash, LastPlayedAsc, LastPlayedDesc, ModifiedAsc, ModifiedDesc, PlaylistAsc, PlaylistDesc, Random, SizeAsc, SizeDesc, StarAsc, StarDesc, TagsAsc, TagsDesc, TimeAsc, TimeDesc, TimesPlayedAsc, TimesPlayedDesc, YearAsc, YearDesc }` with `from_setting(&str) -> SortMode` (unknown ⇒ Default) and `to_setting(&self) -> &'static str` using Angular's exact strings (`default, alphabetAsc, ...` from sorting.pipe.ts).
  - `pub(crate) fn sort_items(items: &mut Vec<GridItem>, mode: SortMode, shuffle_seed: u64)` — semantics per recon §3 (fileName lowercase compare; natural chunk compare for *2 modes; star 0.5⇒0 asc/∞ desc; year missing None⇒0 asc/∞ desc; playlist None treated as 0 asc / ∞ desc following the generic missing pattern — verify against sorting.pipe generic fallback; Random = Fisher-Yates with LCG seeded by `shuffle_seed`, skipping nothing (no folder synthetics in this slice)).
  - `pub(crate) enum TokenMode { Union, Intersection, Exclusion }`
  - `pub(crate) fn token_set_substring_matches(haystack_lower_source: &str, tokens: &[String], mode: TokenMode) -> bool` — empty tokens ⇒ true; else lowercase substring counts: Union >0, Intersection == len, Exclusion == 0. (Caller lowercases haystack fields per pipe.)
  - `pub(crate) fn folder_token_matches(partial_path: &str, tokens: &[String], mode: TokenMode) -> bool` — Angular shortcut: if first token starts with `/`, case-sensitive `partial_path.starts_with(first)` regardless of mode/other tokens; else substring rule above over partialPath.
  - `pub(crate) fn magic_matches(partial_path: &str, file_name: &str, tags: &[String], person_names: &[String], needle: &str) -> bool` — empty needle ⇒ true; else any field lowercase-contains needle lowercase.
  - `pub(crate) fn starts_with_matches(clean_name: &str, needle: &str) -> bool` — any whitespace-split word of lowercased clean_name starts_with needle (needle NOT lowercased — Angular quirk).
  - `pub(crate) enum DupMode { Length, Size, Hash }`; `pub(crate) fn apply_duplicate_filter(items: Vec<GridItem>, mode: DupMode) -> Vec<GridItem>` — sort by feature (duration / fileSize / hash), keep items that have an adjacent near-duplicate (|Δduration| < 1.0, |ΔfileSize| < 500, hash ==), preserving sorted order.
  - `pub(crate) struct RangeState { pub left: f64, pub right: f64 }`; `pub(crate) fn in_strict_range(v: f64, r: &RangeState) -> bool` (`v > left && v < right`).
  - `pub(crate) fn duration_bounds(durations: &[f64]) -> RangeState` — left 0, right = outlier cutoff `min(Q3 + 3*IQR, max)` (Angular formula — read home.component.ts:2626-2632,2661-2671 and mirror; empty ⇒ {0, ∞}).
  - `pub(crate) fn fuzzy_rank(items: Vec<GridItem>, query: &str) -> Option<Vec<GridItem>>` — None (passthrough) when query chars < 3; else SkimMatcherV2 fuzzy_match(clean_name) keeping score > 0 sorted desc. (Score threshold approximation recorded in spec.)
  - `pub(crate) fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering` — digit-chunk-aware compare for Alphabet2 modes.

- [ ] **Step 1: Write failing tests** for every item (sort modes incl. sentinels/natural/random-seed determinism, token modes incl. `/`-prefix case-sensitivity, magic fields, startsWith needle-case quirk, duplicate adjacency incl. chain A≈B≈C all kept, strict range boundaries, duration cutoff formula on a fixture list, fuzzy ≥3 gate + ordering, GridItem mapping defaults).
- [ ] **Step 2: Run, confirm failure.**
- [ ] **Step 3: Implement** (read the Angular pipes cited; `cargo update -p` not needed — just add deps and build).
- [ ] **Step 4: Run both suites** green.
- [ ] **Step 5: Commit** — `feat(desktop): add query pipeline pure logic and sort modes`.

### Task 2: App Signals + pipeline integration in HomeView

**Files:**
- Modify: `apps/vha-desktop/src/app.rs` (sort_mode + token-set + range Signals; init on hub open; clearAllFilters extension; connected sources)
- Modify: `apps/vha-desktop/src/home.rs` (pipeline application in Angular order; count text)

**Interfaces:**
- Consumes: Task 1 `query.rs`; existing search/person/tag filters; core `hub::connected_sources` (verify exact signature at `crates/vha-core/src/hub.rs:429-446` before calling).
- Produces:
  - App Signals: `sort_mode: Signal<SortMode>` (init from `appState.currentSort` via `SortMode::from_setting`, persisted back on change through the settings commit path), token sets `folder_union/folder_intersection/folder_exclusion`, `file_union/file_intersection/file_exclusion`, `notes_tokens: Signal<Vec<String>>` (all `Vec<String>`, cleared on hub open like tag sets), ranges `duration_range/size_range/times_played_range/year_range/resolution_range/star_range: Signal<RangeState>` (initialized in `final-object-returning` from hub data via Task 1 bound helpers; year init min−1/max over positive integer years, resolution {0,4}, star {0,6} per recon), `connected_sources: Signal<std::collections::HashSet<i64>>` (from `hub::connected_sources` at open; empty when unavailable).
  - Pipeline in HomeView (after existing search/person/tags): playlistOnly (settings toggle read) → favoritesOnly → hideOffline (connected set) → folder/file/notes token sets → magic (main search box semantics switch when `magic` toggle on: replace `matches_search` fields; person names from face payload display names incl. `Person N` fallback — persons.rs helpers) → regex (own Signal compiled with `regex::RegexBuilder::case_insensitive`, invalid ⇒ pass-all + error note Signal) → fuzzy (own Signal; when active ≥3 chars, fuzzy_rank replaces order and sorting skipped) → startsWith → duplicates (any of three toggles ⇒ apply in Angular order Length→Size→Hash; sorting skipped while any dup on) → ranges (only when their toggles on; timesPlayed right bound +1) → sort (skipped per above) .
  - Toolbar count text: `{filtered_count}` items (pre-sort count = filtered len).
  - `clearAllFilters` (Ctrl+0 + any button): also clears token sets, magic/regex/fuzzy/startsWith inputs (Signals lifted to App if they live in HomeView — lift the four search-variant strings to App-owned Signals), resets ranges to their hub-init values, and clears person/tag (existing).

- [ ] **Step 1: Implement** Signals + pipeline (no new UI controls beyond count text; controls are Task 3). Run both suites.
- [ ] **Step 2: Commit** — `feat(desktop): wire query pipeline into home grid`.

### Task 3: Filter/sort controls UI + Settings toggles

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (sort dropdown, filter rows, range inputs, search-variant inputs, only-views + duplicate checkboxes)
- Modify: `apps/vha-desktop/src/settings.rs` (toggle rows)
- Modify: `apps/vha-desktop/src/app.rs` (thread any new Signals to HomeView)

**Interfaces:**
- Consumes: Task 2 Signals; slice-3 TagFilterRow pattern (generalize or copy a token-row component into home.rs).
- Produces:
  - Sort dropdown (native `select`): entries gated by `sortOrder` master toggle (hidden when off) and per-mode `sortOption*` toggles; `default` and `random` always present; disabled while any duplicate toggle on. Changing writes `appState.currentSort` (settings commit; creating appState object if absent — sibling-preserving helper) and reshuffles seed for Random (time nanos).
  - Filters panel (in the left column under the persons sidebar, or toolbar-adjacent section — follow existing layout; visible rows only while their toggle is on): token rows for folder ×3 modes, file ×3 modes, notes (intersection); only-views checkboxes bound directly to settings toggles (`showOnlyFavorites`, `showOnlyPlaylist`); duplicate toggles (`duplicateLength/Size/Hash`); hideOffline toggle.
  - Search-variant inputs: regex input (with error note when invalid), fuzzy input, startsWith input — each rendered only while its toggle (`regex`/`fuzzy`/`startsWith`) is on; main search box label notes magic mode when `magic` toggle on.
  - Range rows: min/max numeric inputs per enabled range filter (`durationFilter` etc.), writing the RangeState Signals.
  - Settings toggles (all via existing commit pattern, defaults from settings-buttons.ts — copy exact defaults): the seven token-set keys, `magic`(T), `regex`(F), `fuzzy`(T), `startsWith`(F), six range toggles (F), `hideOffline`(F), `showOnlyFavorites`(F), `showOnlyPlaylist`(F), `duplicateLength/Size/Hash`(F), `sortOrder`(T), `sortOption*` ×15 with Angular defaults (alphabetical T, modified T, size T, time T; others F per recon §7).
  - Toggle-off for token sets clears the corresponding Signal set (same gesture, success-gated like tag toggles).

- [ ] **Step 1: Implement** controls. Run both suites.
- [ ] **Step 2: Commit** — `feat(desktop): add sort and filter controls with settings toggles`.

### Task 4: GUI verification on copies + record

**Files:**
- Create: `apps/vha-desktop/gate-regression/task15-sorting-filters.ps1`
- Modify: `tools/dioxus-spike/GATE_RESULTS.md` (Phase 3 slice-7 record)

**Interfaces:**
- Consumes: Tasks 1–3 exe; fresh 2-video wizard hub (designated copies) + settings COPY; optional subfolder layout via copying the two mp4s into root/sub in a temp source folder scenario created by the script's wizard source (script-created temp source dir with copies — reading spike originals only).

- [ ] **Step 1: Write + run**: sort by size desc (grid order by fileName/title assertions from UIA) → back to default; folder token `/` prefix filter narrows (subfolder scenario) → clear; favorites-only on (grid 0) → off; regex `comethru` (1 result) + invalid `[` (pass-all + error note visible); fuzzy `jrmy` (≥1 result, sort skipped); range duration min>1000 (grid 0) → reset; duplicate-hash on (grid 0 — hashes differ); count text matches visible grid count; settings toggles persist to settings COPY; Ctrl+0 clears query+filters; clean ×; SHA guards.
- [ ] **Step 2: Record + commit** — `docs(spike): record phase 3 sorting filters verification`.

## Self-Review

- Spec coverage: Goals 1–11 map to Tasks 1–3; folderSize/similarity/word-frequency deferred explicitly.
- Step scan: signatures pinned; Angular sources cited per pipe; defaults delegated to settings-buttons.ts lines given in recon.
- Type consistency: `SortMode`/`TokenMode`/`DupMode`/`RangeState` defined in Task 1, consumed verbatim later.
- Review Focus: each mode has unit tests (Task 1), folder-prefix case-sensitivity test, strict-boundary tests, duplicate adjacency tests; GUI covers the user-visible end-to-end paths.
