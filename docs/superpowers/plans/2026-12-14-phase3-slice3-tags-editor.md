# Phase 3 Slice 3 — Tags Editor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port the core Angular tag workflow to the Dioxus desktop shell: details-pane tag editing with colored chips, three exact-match tag filters (chip gestures + typed inputs), batch tagging, the tag color picker, and the six tag settings toggles — persisting through the existing whole-hub/settings save paths with zero core changes.

**Architecture:** New pure-logic module `tags.rs` (chip derivation, colors, filter predicate, hub-JSON mutations, typeahead). `app.rs` owns tag Signals (three filter sets, batch mode, selection) and an App-owned `TagMutation` callback that validates, mutates the hub Signal, and saves via the existing snapshot helper (the `on_open` precedent). `home.rs` renders chips/editor/filters/batch bar; `settings.rs` gains per-key toggle helpers used by both the Settings screen and chip auto-enable.

**Tech Stack:** Rust / Dioxus 0.7.10 (fork untouched) / serde_json / vha-core hub::save (unchanged)

**Spec:** `docs/superpowers/specs/2026-12-14-phase3-tags-editor-design.md` (incl. Builder-check amendments — binding)

## Global Constraints

- Dioxus **0.7.10** fixed; `third_party/dioxus-desktop` untouched. **Zero `crates/vha-core` changes.**
- Test videos: only the designated 2 copies in `dioxus-spike-videos`; never scan `Downloads\aniota`. GUI fixture copies have `inputDirs` rewritten to `dioxus-spike-videos` before opening. Original hub read-only (SHA-256 `2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`; settings SHA `49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F`); Downloads path preferred when present, TEMP copy otherwise (task9/10 precedent, path logged).
- Baselines: root `cargo test --workspace` 65 passed / 2 ignored; desktop `cargo test --manifest-path apps/vha-desktop/Cargo.toml` 96 passed. Exactly 2 baseline warnings.
- Disk check before builds; delete only regenerable `target/debug/build`/`incremental`.
- Commits: `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com"`.
- No package-wide `cargo fmt` (repo is not rustfmt-clean; hand-format only your changes).
- Save rules: tag edits → hub object via `save_hub_object` (immediately, one save per gesture); toggles/auto-enable → settings.json via `save_settings_edit`. Color-only edits DO save (recorded deviation from Angular).
- Tag identity is exact-case everywhere. Selection identity is `GridItem.index` (hub `images` array position).

## Review Focus

- Batch add/remove mutating the wrong images (filtered-position vs `GridItem.index` confusion) — disk verification matches by hash.
- Chip auto-enable writing the wrong settings file or clobbering sibling keys (must use the merge-preserving `save_settings_edit`).
- Filter toggles desyncing: toggle-off must clear its set in the same gesture, or the grid keeps filtering invisibly.
- Color reset indistinguishable from explicit white (default manual color is `#f5f5f5`, palette white `#FFFFFF` is a stored value).
- Object-form tags (`{name}`/`{tag}`) surviving a mutation un-normalized, making removal silently miss.

---

### Task 1: tags.rs pure helpers (chips, predicate, mutations, typeahead)

**Files:**
- Create: `apps/vha-desktop/src/tags.rs` (helpers + tests)
- Modify: `apps/vha-desktop/src/main.rs` (module declaration)

**Interfaces:**
- Consumes: nothing from later tasks. `GridItem` is NOT imported; helpers take plain params.
- Produces (exact names; Tasks 2–4 consume verbatim):
  - `pub(crate) enum TagSource { Manual, AutoFile, AutoFolder }` (`#[derive(Clone, Copy, PartialEq, Eq, Debug)]`)
  - `pub(crate) struct TagChip { pub name: String, pub source: TagSource, pub color: String, pub removable: bool }`
  - `pub(crate) fn display_tags(manual: &[String], clean_name: &str, partial_path: &str, show_manual: bool, show_file: bool, show_folder: bool, tag_colors: &Value) -> Vec<TagChip>`
    Order: manual sorted ascending (exact-case sort), then auto-file tokens in occurrence order, then folder tokens; dedupe case-sensitively across sources (first wins); auto tokens lowercased; `removable` true only for Manual. Colors: manual → `tag_colors[name]` if a string else `#f5f5f5`; auto-file `#a8bffb`; auto-folder `#fec02f`.
  - `pub(crate) fn auto_file_tokens(clean_name: &str) -> Vec<String>` — split on runs of chars where `is_alphabetic() || is_ascii_digit()`, lowercase, keep len ≥ 3 **chars**.
  - `pub(crate) fn auto_folder_tokens(partial_path: &str) -> Vec<String>` — strip the **first** `.` in the string, split on `/`, keep segments len ≥ 3 chars (no lowercasing — read `tag-display.pipe.ts:58-70` and mirror exactly, noting this).
  - `pub(crate) fn tag_text_color(bg_hex: &str) -> &'static str` — Angular luminance rule from `view-tags.component.ts:133-156` (copy the rule; return `"#000000"`/`"#ffffff"` as that code does).
  - `pub(crate) fn item_matches_tag_filters(display: &[TagChip], union: &[String], intersection: &[String], exclusion: &[String]) -> bool` — exact name membership over chip names: union empty or any-match; intersection all present; exclusion none present.
  - `pub(crate) fn manual_tag_suggestion(all_manual: &[String], prefix: &str) -> Option<String>` — candidates with `starts_with(prefix)` (case-sensitive), most frequent wins, first-seen tiebreak (iterate in given order, count via ordered Vec — no HashMap iteration nondeterminism).
  - `pub(crate) fn add_manual_tag(hub: &mut Value, image_index: usize, tag: &str) -> bool` — trims; false if empty/duplicate (exact-case vs normalized existing); normalizes existing entries (`{name}`/`{tag}` objects → strings) before checking; creates `tags: []` when absent; appends.
  - `pub(crate) fn remove_manual_tag(hub: &mut Value, image_index: usize, tag: &str) -> bool` — normalizes first; removes all exact matches; leaves `tags: []` when emptied.
  - `pub(crate) fn set_tag_color(hub: &mut Value, tag: &str, color: Option<&str>) -> bool` — `Some(hex)` sets (creating `tagColors` object if absent/non-object), `None` deletes the key; false when no-op (same value already / key absent on reset).

- [ ] **Step 1: Write failing tests** for every function (ordering/toggles-off/dedupe across sources, Japanese min-length, folder first-dot rule, predicate truth table incl. empty sets, suggestion frequency/tiebreak, mutation normalize/duplicate/no-op cases, color set/reset/no-op).
- [ ] **Step 2: Run, confirm failure** — `cargo test --manifest-path apps/vha-desktop/Cargo.toml -- tags::`.
- [ ] **Step 3: Implement** per Interfaces; read the Angular sources cited in the spec amendments where referenced.
- [ ] **Step 4: Run both suites** green, no new warnings.
- [ ] **Step 5: Commit** — `feat(desktop): add tags view-model and mutation helpers`.

### Task 2: App-owned tag Signals, mutation callback, settings toggle helpers

**Files:**
- Modify: `apps/vha-desktop/src/app.rs` (Signals, clear-on-open, mutation + auto-enable callbacks, HomeView props)
- Modify: `apps/vha-desktop/src/settings.rs` (per-key toggle helpers + Settings face-adjacent Tags section wiring is Task 4 — this task adds helpers and the six controls minimally? No: helpers only here; controls land in Task 4)
- Modify: `apps/vha-desktop/src/tags.rs` (add `TagMutation` enum below)

**Interfaces:**
- Consumes: Task 1 mutation helpers; existing `save_hub_object`, `save_settings_edit`, `on_open` error-surface pattern.
- Produces:
  - In `tags.rs`: `pub(crate) enum TagMutation { AddTag { indices: Vec<usize>, tag: String }, RemoveTag { indices: Vec<usize>, tag: String }, SetColor { tag: String, color: Option<String> } }`
  - App Signals: `tag_union: Signal<Vec<String>>`, `tag_intersection: Signal<Vec<String>>`, `tag_exclusion: Signal<Vec<String>>`, `batch_mode: Signal<bool>`, `tag_selection: Signal<std::collections::HashSet<usize>>` — all cleared (sets/mode/selection) in the `final-object-returning` arm alongside `face_person_filter`.
  - App callback `on_tag_mutate: EventHandler<TagMutation>` (passed to HomeView in Task 3): clones hub Signal value, applies helper per index (AddTag/RemoveTag skip duplicates silently per item), sets Signal, calls `save_hub_object`; SetColor with helper `false` (no-op) skips save. On save error: error dialog + status note (copy `on_open`'s surface), snapshot keeps dirty (existing helper semantics — do not revert the Signal).
  - App callback `on_tag_filter_autoset: EventHandler<TagSort>` where `TagSort` is a new enum in tags.rs `{ Union, Intersection, Exclusion }`: writes `buttonSettings.<tagUnion|tagIntersection|tagExclusion>.toggled = true` via `save_settings_edit` (preserving siblings/`hidden`), updates settings Signal on success; failure ⇒ status note only (chip click still adds to the in-memory set — document).
  - `settings.rs` helpers: `pub(crate) fn get_tag_toggle(settings: &Value, key: &str, default: bool) -> bool` (pointer `/buttonSettings/<key>/toggled`) and `pub(crate) fn set_tag_toggle_value(settings: &mut Value, key: &str, on: bool)` (creates buttonSettings/key objects preserving siblings). Six keys/defaults: `manualTags`/true, `autoFileTags`/true, `autoFolderTags`/false, `tagUnion`/false, `tagIntersection`/false, `tagExclusion`/false.
  - HomeView new props (consumed in Tasks 3–4): the five Signals above, `on_tag_mutate`, `on_tag_filter_autoset`, and tag toggle bools read from the settings Signal in App (`manual_tags_on`, `auto_file_on`, `auto_folder_on`, `union_on`, `intersection_on`, `exclusion_on`).

- [ ] **Step 1: Write failing tests** for `get/set_tag_toggle_value` (absent→default, sibling preservation, non-object intermediate values).
- [ ] **Step 2: Run, confirm failure.**
- [ ] **Step 3: Implement** Signals/callbacks/helpers. `handle_event` final-object arm: clear the five new Signals next to the existing face clears.
- [ ] **Step 4: Run both suites** green.
- [ ] **Step 5: Commit** — `feat(desktop): add app-owned tag signals and mutation plumbing`.

### Task 3: Details-pane tag editor + color picker

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (details pane chips/input/picker; search includes tags)

**Interfaces:**
- Consumes: Task 1 `display_tags`, `tag_text_color`, `manual_tag_suggestion`, `TagMutation`; Task 2 props (`on_tag_mutate`, toggle bools, batch/selection Signals for gesture precedence — batch *actions* land in Task 4, but gesture precedence must be correct here: batch first).
- Produces:
  - Details pane: chip row from `display_tags` capped to the selected item (manual chips show `×` when `manualTags` on; click/Shift/Alt gestures per spec precedence batch > Alt-remove-batch > Shift-exclusion > plain — exhibition of filter *effect* arrives in Task 4, but clicks must call `on_tag_filter_autoset` + write the App Signals now).
  - Add-tag input (only when `manualTags` on): Enter ⇒ `AddTag{indices:[selected.index]}` (or selection indices when batch on — Task 4 owns batch UI but the input must already target selection when batch on); Tab ⇒ submit suggestion immediately via `manual_tag_suggestion` over all hub manual tags; Esc clears; duplicate ⇒ inline note `already exists` (local Signal) and no callback.
  - Color picker: probe `oncontextmenu` on manual chips early; right-click (or palette-button fallback if probe fails — record outcome in report) opens a popover at the chip listing Angular's 3×3 palette + Reset; selection ⇒ `SetColor` mutation; Reset ⇒ `SetColor{color:None}`; picking/dismissing stops propagation; nested `×` button `stop_propagation` (persons.rs precedent).
  - `matches_search`: also true when any manual tag contains the query (case-insensitive substring).
  - Chip text color via `tag_text_color(chip.color)` as inline style.

- [ ] **Step 1: Probe** `oncontextmenu` + coordinates with the build; record outcome.
- [ ] **Step 2: Implement** editor/picker/search change. Run both suites.
- [ ] **Step 3: Commit** — `feat(desktop): add details-pane tag editor and color picker`.

### Task 4: Tag filters (chips + typed inputs) + batch mode + Settings toggles

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (toolbar filter chips/inputs, batch bar, grid-click behavior)
- Modify: `apps/vha-desktop/src/settings.rs` (six toggle controls in the Settings screen)

**Interfaces:**
- Consumes: Tasks 1–3. Filter predicate `item_matches_tag_filters` over `display_tags(...)` computed per item with the App toggle bools.
- Produces:
  - Toolbar filter chips for union/intersection/exclusion sets (label + per-token `×` + clear-all per kind), visible when the set is non-empty.
  - Typed input rows, one per filter kind, rendered only while that toggle is on: Enter adds trimmed token (dedupe), Backspace on empty input pops the last token; input is a local Signal per row.
  - Grid filtering pipeline: search AND person AND (all three tag predicates). Predicate inputs: the item's display chips (source-gated by toggles).
  - Batch mode: toolbar toggle button (`batchModeButton` label style); while on, grid click toggles `tag_selection` by `GridItem.index` and sets the details item; double-click-open suppressed; batch bar shows `{n} selected` + Select-all-visible (all *filtered* items) + Clear; chip clicks in batch ⇒ `AddTag{selection}`; Alt+click chip ⇒ `RemoveTag{selection}`; `×` still removes from displayed item only; add-input submits to selection; exiting batch clears mode+selection.
  - Settings screen Tags section: six toggles bound via Task 2 helpers + `save_settings_edit`; turning a filter toggle **off clears its App set Signal in the same gesture** (prop available in SettingsView — thread it); `manualTags`/`autoFileTags`/`autoFolderTags` are display/source gates only. Disabled while `settings_load_failed` (existing pattern).
  - Chip auto-enable already lands in Task 3; verify here that the Settings toggle reflects the auto-enabled state (same settings Signal).

- [ ] **Step 1: Implement** filters/batch/Settings controls. Run both suites (add predicate-integration test if a seam exists in home.rs).
- [ ] **Step 2: Commit** — `feat(desktop): add tag filters, batch mode, and tag settings toggles`.

### Task 5: GUI verification on fixture copies + record

**Files:**
- Create: `apps/vha-desktop/gate-regression/task11-tags.ps1`
- Modify: `tools/dioxus-spike/GATE_RESULTS.md` (Phase 3 slice-3 record)

**Interfaces:**
- Consumes: Tasks 1–4 exe; fresh copies of `%TEMP%\opencode\visual-check2` with `inputDirs` rewritten to `dioxus-spike-videos` (asserted pre-launch) and a **second** fresh copy for the to-2-items construction below. Portable settings COPY via `PORTABLE_EXECUTABLE_DIR`.
- Produces: journey (task9/10 patterns): open copy1 (1 image) → add manual tag `task11test` in details (disk `.vha2` re-read: tag present) → set its color via picker (disk `tagColors` present; Reset removes key) → Shift+click chip (exclusion auto-enables: settings copy `tagExclusion.toggled==true`, grid → 0 items) → clear exclusion chip (grid back) → plain-click chip (intersection; grid 1 item) → union typed input add `nomatchtag` (grid 0) then Backspace-pop (grid back) → build 2-item hub from the 2 designated copies (wizard, output fresh temp) → batch mode: select both, add `batchtag` via input (disk: both images carry it, matched by hash on re-read) → Alt+click `batchtag` chip removes from both (disk) → toggle `manualTags` off in Settings (chips/editor gone; on→ back) → clean ×, reopen copy1: tag persists on disk → SHA guards before/after (original hub + settings). Evidence `task11-out/` uncommitted.

- [ ] **Step 1: Write + run** (rebuild first; disk check).
- [ ] **Step 2: Record + commit** — `docs(spike): record phase 3 tags editor verification`.

## Self-Review

- Spec coverage: Goals 1–7 → Tasks 3 (editor), 4 (filters/batch/settings), 2 (plumbing/search), 1 (derivation), 5 (verification). Non-goals honored (no word cloud/tray/addTags-removeTags).
- Step scan: every step names files, exact signatures, and commands; undecided choices were settled in the spec amendments rather than left to implementers.
- Type consistency: `TagChip`/`TagSource`/`TagMutation`/`TagSort` and Signal names defined in Tasks 1–2, consumed verbatim in 3–5.
- Review Focus: wrong-image batch mutation (Task 5 hash-matched disk check + Task 1 index-based helpers), settings-file targeting (Task 2 helper tests), toggle-off clearing (Task 4), color default vs white (Task 1 tests), object-form normalization (Task 1 tests).
- Proportion: helpers-first split keeps each task reviewable; only Task 3/4 are UI-large, both gated by the Task 5 disk-backed journey.
