# Phase 3 Slice 9 — Metadata Editing Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port Angular's meta editor (stars, year, notes, cleanName rename via core, defaultScreen, thumbnail replace via picker) into the Dioxus details pane, with meta-row visibility toggles in Settings.

**Architecture:** Pure mutation helpers in `home.rs` operating on hub JSON by image index; App-owned `MetaMutation` callback (tags precedent) applying + `save_hub_object` once per gesture; rename/thumbnail-replace go through existing core handlers with new event arms (`rename-file-response`, `thumbnail-replaced`) updating state. `settings.rs` gains the eight meta toggles.

**Tech Stack:** Rust / Dioxus 0.7.10 / core handlers `rename_media_file`, `replace_thumbnail` (unchanged)

**Spec:** `docs/superpowers/specs/2026-12-14-phase3-slice9-metadata-editing-design.md`

## Global Constraints

- Dioxus **0.7.10** fixed; fork untouched; **zero `crates/vha-core` changes**.
- Baselines: desktop 242 passed; root workspace 65 passed / 2 ignored; exactly 2 baseline warnings.
- GUI on copies only (rename/replace act on copy-hub files; spike originals never moved/renamed); original SHAs guarded; never scan `Downloads\aniota`.
- Disk check before builds; no package-wide `cargo fmt`; commits via `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com"`.

## Review Focus

- Rename constructing a path with directory separators or wrong extension (core guards plain filenames — UI must not bypass by editing `fileName` directly in JSON).
- Year validation accepting out-of-range or leaving `0` instead of removing the field.
- Stars reset rule inverted (clicking a non-current rating must set it, current resets to 0.5).
- Thumbnail replace picker result applied to the wrong hub index after list changes.
- Meta toggles hiding rows but the underlying values still filtering/sorting differently (visibility only — no pipeline impact).

---

### Task 1: Meta mutation helpers + App callback + rename/thumbnail event arms

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (GridItem `bitrate` mapping + pure mutation helpers + tests)
- Modify: `apps/vha-desktop/src/app.rs` (`MetaMutation` handling, `rename-file-response` + `thumbnail-replaced` arms, picker spawn for thumbnail replace, HomeView props)

**Interfaces:**
- Consumes: existing `save_hub_object`, `media_epoch` Signal; core `rename_media_file` and `replace_thumbnail` (verify exact signatures/args in `crates/vha-core/src/handlers.rs` before calling — rename args `[sourceFolder, partialPath, fileName, newFileName, index]`, replace args `[imagePath, item]` per recon; verify item shape).
- Produces:
  - `GridItem.bitrate: f64` mapped from element `bitrate` (missing ⇒ 0.0).
  - Pure helpers in `home.rs`:
    - `pub(crate) fn set_stars(hub: &mut Value, image_index: usize, stars: f64) -> bool`
    - `pub(crate) fn validate_year_input(raw: &str) -> Option<i64>` — Angular matrix: empty/unparseable ⇒ None (remove field); <1800 or >3000 ⇒ Some(2000); else Some(value). (Read meta.ts:229-241 first and mirror; the click-fills-2000 behavior is UI-side in Task 2.)
    - `pub(crate) fn set_year(hub: &mut Value, image_index: usize, year: Option<i64>) -> bool`
    - `pub(crate) fn set_notes(hub: &mut Value, image_index: usize, notes: &str) -> bool` (empty string removes the field? — mirror Angular: notes saved as-is incl. empty; verify in meta.ts saveVideoNotes and pin chosen behavior in test)
    - `pub(crate) fn set_default_screen(hub: &mut Value, image_index: usize, thumb_index: usize) -> bool` — toggles: if current `defaultScreen == thumb_index` remove field else set it (verify against sheet semantics from recon; document).
    - `pub(crate) fn rename_new_file_name(clean_wip: &str, old_file_name: &str) -> String` — `"{trimmed wip}.{ext(old)}"` preserving extension exactly (no extension ⇒ just name); empty wip ⇒ old name unchanged handled by caller.
  - `MetaMutation` enum in `home.rs`: `{ SetStars { index: usize, stars: f64 }, SetYear { index: usize, year: Option<i64> }, SetNotes { index: usize, notes: String }, SetDefaultScreen { index: usize, thumb_index: usize }, Rename { index: usize, new_file_name: String }, ReplaceThumbnail { index: usize } }` — App callback applies JSON mutations (Set* variants) with one `save_hub_object`; Rename goes through core handler with args `[source_folder_path, partial_path, file_name, new_file_name, index]` (source folder resolved via existing `full_path_for`-adjacent logic — find how current code derives an element's source folder path; if none exists, derive from `inputDirs[inputSource].path` in the hub object); ReplaceThumbnail opens the async picker in App (rfd pattern from wizard/open-hub code) then calls core `replace_thumbnail` with `[picked_path, item_json_clone]`.
  - Event arms: `rename-file-response` args `[index, success, renameTo, oldFileName, errMsg?]` — on success update element `fileName`/`cleanName` from renameTo (strip extension for cleanName) + `save_hub_object`; on failure status note with errMsg. `thumbnail-replaced` — bump `media_epoch`.

- [ ] **Step 1: Write failing tests** for every pure helper (incl. year matrix boundaries 1799/1800/3000/3001/NaN/empty, rename extension preservation/no-extension, defaultScreen toggle set/clear, stars set).
- [ ] **Step 2: Run, confirm failure.**
- [ ] **Step 3: Implement** helpers + callback + arms. Verify handler signatures in core first.
- [ ] **Step 4: Run both suites** green.
- [ ] **Step 5: Commit** — `feat(desktop): add metadata mutation plumbing and rename/thumbnail events`.

### Task 2: Details-pane editor UI (stars, year, notes, rename, defaultScreen gesture)

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (details pane editor controls; Files-row heart click; Ctrl+Shift+click gesture; thumbnail hover start at defaultScreen)
- Modify: `apps/vha-desktop/src/app.rs` (thread `on_meta_mutate` prop; any Signal additions)

**Interfaces:**
- Consumes: Task 1 helpers/callback; existing details pane structure.
- Produces:
  - Stars widget: 5 buttons labelled 1.5–5.5 (visible glyphs per shell text conventions, e.g. `★` filled/empty by `stars >= n`); click button n: if current stars == n value ⇒ send 0.5 else send n. (Read meta.ts:173-182 for the exact current-reset rule and mirror.)
  - Year input (visible when `metaShowYear` on): text input seeded with year or empty; click on empty fills `2000` into the input (not yet committed); keydown filter blocks `. e - +` characters (prevent_default, Angular parity); Enter/blur commits via `validate_year_input`; Esc reverts to stored value.
  - Notes textarea (visible when `showVideoNotes` on): seeded from `notes`, blur commits `SetNotes`.
  - Rename input: seeded with cleanName on focus; Enter ⇒ `Rename` mutation if changed and non-empty after trim; Esc/blur ⇒ revert (no callback). While renaming, other click handlers suppressed by stop_propagation like persons rename precedent.
  - Heart in Files rows: button toggling 5.5 ↔ 0.5 via `SetStars` (stop_propagation so row click doesn't also fire).
  - Grid thumbnail Ctrl+Shift+click: `SetDefaultScreen{index, thumb_index}` where thumb_index = current hover scrub index (derive from existing scrub fraction × screens, floor).
  - Thumbnail hover: when tile becomes hovered, initial scrub position starts at `defaultScreen` fraction if present (verify Angular return-to-first/defaultScreen semantics in thumbnail.component.ts and mirror observable behavior; document).
  - Meta row visibility: duration/size/resolution/timesPlayed rows gated by respective `metaShow*` props (threaded from App settings reads); bitrate/fps rows added gated by `metaShowBitrate`/`metaShowFps` (values: bitrate `"{:.2} mb/s"`-style per Angular meta row — read meta.html format; fps raw).

- [ ] **Step 1: Implement** editor UI. Run both suites (existing tests green; add tests for factored predicates if any).
- [ ] **Step 2: Commit** — `feat(desktop): add details-pane metadata editor controls`.

### Task 3: Settings meta toggles

**Files:**
- Modify: `apps/vha-desktop/src/settings.rs` (eight toggle rows)
- Modify: `apps/vha-desktop/src/app.rs` (thread toggle bools to HomeView if not already via settings reads)

**Interfaces:**
- Consumes: Task 2 visibility reads (same `get_tag_toggle`-style helpers with keys/defaults: `metaShowDuration` T, `metaShowSize` T, `metaShowResolution` T, `metaShowBitrate` F, `metaShowFps` F, `metaShowTimesPlayed` T, `metaShowYear` T, `showVideoNotes` F).
- Produces: Settings rows bound through the standard commit pattern (success-gated mirror, disabled on load_failed) under a Metadata grouping; HomeView reads the same settings Signal (no new plumbing if visibility reads already consume the Signal — verify and document the actual flow).

- [ ] **Step 1: Implement.** Run both suites.
- [ ] **Step 2: Commit** — `feat(desktop): add metadata visibility toggles to settings`.

### Task 4: GUI verification on copies + record

**Files:**
- Create: `apps/vha-desktop/gate-regression/task17-metadata.ps1`
- Modify: `tools/dioxus-spike/GATE_RESULTS.md` (Phase 3 slice-9 record)

**Interfaces:**
- Consumes: Tasks 1–3 exe; fresh 2-video wizard hub from designated copies (temp source layout); settings COPY.

- [ ] **Step 1: Write + run**: stars set 4.5 (disk re-read), click 4.5 again ⇒ 0.5 (disk); year 1999 (disk), clear ⇒ field absent (disk); notes text (disk); rename cleanName `RenamedTest` (source file renamed on disk in temp layout + hub JSON fileName updated), collision rename (same target) ⇒ error note + unchanged; Ctrl+Shift+click tile ⇒ `defaultScreen` on disk; thumbnail replace via picker (choose the hub's own thumbnail copy file as picker input via keyboard path typing — disk asset mtime/content change + tile refresh); metaShowBitrate ON in Settings ⇒ bitrate row visible; clean ×; SHA guards (originals + spike listing).
- [ ] **Step 2: Record + commit** — `docs(spike): record phase 3 metadata editing verification`.

## Self-Review

- Spec coverage: Goals 1–7 → Tasks 1–3, verification Task 4.
- Step scan: exact signatures pinned; two verify-before-calling items (core handler args, source-folder derivation) explicitly flagged with sources.
- Type consistency: `MetaMutation` defined Task 1, consumed verbatim in Task 2.
- Review Focus: each failure mode has an owning test or GUI disk check.
