# Phase 3 Slice 2 — Persons / Face UI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port the full Angular persons/face UI (sidebar + filter, Persons screen with groups/merge/split/move, detected-faces viewer, face settings section incl. model download) onto the Dioxus desktop shell, wiring the existing vha-core `face_*` handlers without changing core logic or formats.

**Architecture:** New `persons.rs` module holds pure view-model helpers (payload → persons/groups, orderings, labels, crop-kind selection, seek args, settings defaults) plus the Persons screen and detected-faces viewer. `app.rs` owns the face Signals and event arms; `home.rs` gains the sidebar and person filter; `settings.rs` gains the face section. Face crops are served by extending the single media resolver with `facecrops`/`facealigned` kinds. All core calls go through existing handlers (edits/scan/download spawn their own worker threads in core, so UI-side calls return promptly).

**Tech Stack:** Rust / Dioxus 0.7.10 (vendored fork untouched) / vha-core handlers / serde_json

**Spec:** `docs/superpowers/specs/2026-12-14-phase3-persons-face-ui-design.md` (incl. Builder-check amendments — binding)

## Global Constraints

- Dioxus **0.7.10** fixed; `third_party/dioxus-desktop` untouched. No core handler/payload/format changes (`handlers.rs`, `face.rs` payloads, `.vha2`/`index.json`/`settings.json` layouts unchanged). Resolver kind extension in `media_resolver.rs` is the only core-crate change.
- Test videos: only the two designated copies in `dioxus-spike-videos`. NEVER scan `Downloads\aniota`. A `visual-check2` copy whose `inputDirs` points at aniota must NEVER be opened; GUI verification rewrites the COPY's `inputDirs` to `dioxus-spike-videos` first and aligns its `faceSettings.modelPack` with the fixture index `modelId` (`buffalo_l-r50`) before any edit check.
- Original hub read-only: SHA-256 `2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B` before/after (Downloads path if present, else `%TEMP%\opencode\visual-check2` per task9 precedent, path recorded).
- Model download authorized for **light pack only**, during Task 7 verification, strictly after read/edit GUI checks and on a separate throwaway hub copy for any Scan-now run. Downloads write to real `%APPDATA%\Video Hub App 3\face-models`.
- Suites: root `cargo test --workspace` = 61 passed / 2 ignored; desktop `cargo test --manifest-path apps/vha-desktop/Cargo.toml` = 66 passed (executed baselines). Exactly the 2 baseline warnings allowed.
- Disk: check free space before builds; delete only regenerable `target/debug/build`/`incremental`.
- Commits: `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com" commit ...`
- Scan/recluster/attributes args[0] = `hub_object["images"]` **verbatim** (never `map_images` items).
- Face-settings edits: whole-object patch via `face-settings-updated`, defaults-filled (`autoScanNew` default **true**); then hub-object `faceSettings` save-immediately; hub-save failure ⇒ status note, core in-memory patch stands. `showPersonsSidebar` writes settings.json `buttonSettings` only.

## Review Focus

- Opening the fixture copy must never trigger a scan of `Downloads\aniota` (rewritten `inputDirs` preflight + app-side open does not scan).
- A stale `face-index-returning` from the previous hub arriving after a hub switch must not resurrect the previous hub's persons (Signals cleared on `final-object-returning`; payloads carry no hub id, so ordering discipline is the only guard).
- Merge/split two-click arms must reset when the selection changes, the screen is left, or a new index payload lands — a stale arm must never execute on a different selection.
- Face-settings persistence targets the right file: faceSettings → hub `.vha2`; `showPersonsSidebar` → settings.json. A swap is silent data corruption.
- New `facecrops`/`facealigned` kinds must not escape `<asset>/faces/` (traversal faceIds, junction escape, second-hub switch) — resolver tests pin all three.

---

### Task 1: Face-crop media kinds in resolver + protocol URLs

**Files:**
- Modify: `crates/vha-core/src/media_resolver.rs` (kind allowlist ×2 sites + kind→subdir mapping)
- Modify: `apps/vha-desktop/src/protocol.rs` (URL builder)
- Test: existing test modules in both files

**Interfaces:**
- Consumes: existing `current_hub_media` single-entry resolver and its containment tests.
- Produces:
  - Resolver kinds `facecrops` → `<asset>/faces/crops/<faceId>.jpg`, `facealigned` → `<asset>/faces/aligned/<faceId>.jpg` (both `.jpg` only; faceId charset = existing hash charset).
  - `pub fn face_crop_url(face_id: &str, aligned: bool) -> String` in `protocol.rs` returning `vha-media://facealigned/<faceId>.jpg` or `vha-media://facecrops/<faceId>.jpg` (match the existing `media_url` host form exactly — read it first).

- [ ] **Step 1: Write failing tests** — resolver: both kinds resolve under a hub with `faces/crops|aligned` files; traversal faceId (`../x`, `a/b`) rejected; junction/symlink escape rejected (follow existing test patterns); second-hub switch: previous hub's face crop does not resolve after switch (mirror existing second-hub test). Protocol: `face_crop_url("abc-0001", true/false)` exact strings.
- [ ] **Step 2: Run, confirm failure** — `cargo test --manifest-path apps/vha-desktop/Cargo.toml -- face` and `cargo test -p vha-core -- face` (adjust filter to your test names; expect compile/assert failures).
- [ ] **Step 3: Implement** the kind mapping in both allowlist sites (check they stay consistent), keeping the two-segment `[kind, "<id>.jpg"]` URL shape.
- [ ] **Step 4: Run both suites** — desktop and root green, no new warnings.
- [ ] **Step 5: Commit** — `feat(desktop): serve face crops through facecrops/facealigned media kinds`.

### Task 2: Face event wiring, Signals, and pure view-model helpers

**Files:**
- Create: `apps/vha-desktop/src/persons.rs` (helpers + tests; views come in Tasks 4–5 — this task is helpers only plus the module declaration)
- Modify: `apps/vha-desktop/src/app.rs` (Signals, event arms, hub-open requests, module decl; check `main.rs` module list too)

**Interfaces:**
- Consumes: Task 1 `face_crop_url`; core wire shapes (slim payload `{index:{persons[],videos{hash:{groups[]}}}, modelMismatch, stats}`; person-faces `[personId, faces[]]`).
- Produces (exact names; later tasks consume these verbatim):
  - `pub(crate) struct PersonVm { person_id: String, name: String, display_name: String, video_hashes: Vec<String>, face_count: u64, hidden: bool, representative_face_id: String, attributes_label: Option<String> }` where `display_name` = name if non-empty else `Person {num}` with `num = personId.strip_prefix('p').parse::<u64>().unwrap_or(0)`.
  - `pub(crate) fn persons_from_payload(payload: &Value) -> Vec<PersonVm>` (empty for Null/missing/mismatch-zeroed shapes; payload `index:null` ⇒ empty).
  - `pub(crate) fn sidebar_person_ids(persons: &[PersonVm]) -> Vec<String>` — hidden excluded, `video_hashes.len()` desc, `face_count` desc, take 10.
  - `pub(crate) fn screen_person_ids(persons: &[PersonVm]) -> Vec<String>` — visible first, then hidden; within each: videos desc, faces desc.
  - `pub(crate) struct GroupVm { video_hash: String, group_id: i64, person_id: String, representative_face_id: String, face_count: u64, times: Vec<f64> }` (times deduped + sorted ascending).
  - `pub(crate) fn groups_for_person(payload: &Value, person_id: &str) -> Vec<GroupVm>` and `pub(crate) fn unassigned_groups(payload: &Value) -> Vec<GroupVm>` (from slim `videos{}.groups[]`; `personId==""` = unassigned).
  - `pub(crate) fn display_crop_face_ids(payload: &Value) -> std::collections::HashSet<String>` — union of all groups' non-empty `representativeFaceId`.
  - `pub(crate) fn crop_kind_for(face_id: &str, display_crops: &HashSet<String>) -> bool` — returns `aligned` (true) when face_id ∉ display set, else false (crops). (Name the bool param/return clearly in code: `use_aligned`.)
  - `pub(crate) fn attributes_label(person: &Value) -> Option<String>` — from `person.attributes {sex, sexAgreement, ageMedian}`: `♂`/`♀` + ` · {floor(ageMedian/10)*10}s · {round(sexAgreement*100)}%` (+ Angular's estimated marker wording as implemented in persons.component.ts:355-364 — read it).
  - `pub(crate) fn with_face_defaults(settings: &Value) -> Value` — fill missing keys from core defaults (`enabled:false, modelPack:"quality", maxFramesPerVideo:60, sampleIntervalSec:30, minFaceSizePx:40, clusterThreshold:0.5, autoScanNew:true, attributesEnabled:false, attributeSamplesPerGroup:5, provider:"auto"`); non-object ⇒ defaults object.
  - App Signals: `face_index: Signal<Value>` (last payload, `Value::Null` initially), `face_model_status: Signal<Value>`, `face_person_filter: Signal<String>` (App-owned, passed to Home/Persons in later tasks), `face_faces: Signal<Value>` + `face_faces_person: Signal<String>` (viewer cache; NOT cleared on index receipt).
  - `handle_event` gains `sink: &Arc<dyn EventSink>`; new arms: `face-index-returning` → set `face_index`; `face-model-status-returning` → set status; `face-person-faces-returning` → set faces+person; `face-download-progress` → set a `face_download: Signal<Value>`; `face-index-updated` → sink-emit `face-get-index`. In `final-object-returning`: clear all face Signals + filter, then emit `face-get-index` and `face-get-model-status` through the sink.

- [ ] **Step 1: Write failing tests** in `persons.rs` for every helper above (ordering ties, hidden handling, unnamed numbering incl. odd ids, empty/mismatch payloads, times dedupe/sort, defaults fill incl. `autoScanNew:true`, crop-kind derivation).
- [ ] **Step 2: Run, confirm failure.**
- [ ] **Step 3: Implement** helpers + wiring exactly as specified. Threading note: `handle_event` runs in the Dioxus `use_future` recv loop; sink emits from there are the established pattern.
- [ ] **Step 4: Run both suites** green, no new warnings.
- [ ] **Step 5: Commit** — `feat(desktop): wire face events and persons view-model helpers`.

### Task 3: Home sidebar + person filter

**Files:**
- Modify: `apps/vha-desktop/src/app.rs` (pass new props; `Screen` unchanged)
- Modify: `apps/vha-desktop/src/home.rs` (sidebar column, filter intersection)

**Interfaces:**
- Consumes: Task 2 `persons_from_payload`, `sidebar_person_ids`, `crop_kind_for`, `display_crop_face_ids`, `face_crop_url`; App Signals `face_index`, `face_person_filter`.
- Produces:
  - `HomeView` props extended with `face_index: Signal<Value>` (or `ReadOnlySignal<Value>` if that's the local convention — match `home.rs` existing prop types), `person_filter: Signal<String>`, `show_persons_sidebar: bool`, `on_view_persons: EventHandler<()>` (navigates to Persons screen — Task 4 adds the screen; this task wires the callback to a new `Screen::Persons` variant + header nav button labeled `人物` rendering a placeholder view so the task compiles and is reviewable standalone).
  - Sidebar (left column in the existing flex row, only when `show_persons_sidebar && !persons.is_empty()`): heading + `view all` button (`on_view_persons`), rows in `sidebar_person_ids` order — thumb (`crop_kind_for` + `face_crop_url`, representative empty ⇒ no img), display_name, `video_hashes.len()`; active row highlight; click toggles filter (same id ⇒ clear); clear-row rendered only while a filter is active.
  - Grid filtering: existing search predicate AND (filter empty OR item hash ∈ selected person's `video_hashes`). Derivation is from the payload each render (no memo required; note the HANDOVER `map_images` per-mousemove residual is out of scope).

- [ ] **Step 1: Implement** (no new unit tests required for view code; the pure helpers are pinned in Task 2 — but add one test if `home.rs` has a filtering-predicate test seam: person-filter predicate true/false cases).
- [ ] **Step 2: Run both suites** green.
- [ ] **Step 3: Commit** — `feat(desktop): add persons sidebar and home person filter`.

### Task 4: Persons screen — cards, rename/hide, groups, merge/split/move, time chips

**Files:**
- Create: contents of `apps/vha-desktop/src/persons.rs` views (`PersonsView` component + sub-views; helpers from Task 2)
- Modify: `apps/vha-desktop/src/app.rs` (render `Screen::Persons` with props: `face_index`, `face_person_filter`, `hub_object`, `settings`, `state`, `sink`, `on_navigate_home`, `on_apply_filter`)
- Modify: `apps/vha-desktop/src/home.rs` (replace placeholder from Task 3)

**Interfaces:**
- Consumes: all Task 2 helpers; core handlers `face_rename_person(state,sink,[personId,name])`, `face_set_person_hidden`, `face_merge_persons([ids])`, `face_split_person([personId, groupKeys])`, `face_move_groups([groupKeys, targetId|null])`, `face_set_person_representative`, `face_recluster([images])`, `face_attributes_request([images])`, `face_scan_request([images])` — verify exact signatures in `handlers.rs` before calling; `images` = `hub_object["images"]` verbatim.
- Produces:
  - `pub(crate) fn seek_args_for_player(player: &str, args_template: &str, t_secs: f64) -> Vec<String>` in `persons.rs` — pure port of Angular `playVideoAt` arg construction (read `face.service.ts:412-430` first; VLC `--start-time=`, MPC `/start` ms, PotPlayer `/seek=`, mpv `--start=`), with unit tests per player form.
  - Time-chip playback: find element by hash in `hub_object["images"]`, launch via the existing core open path **carrying the seek args**, without incrementing `timesPlayed`. If no existing core path carries custom args, report BLOCKED with evidence instead of inventing a process launch.
  - Header: Recluster always; Recalculate attributes iff faceSettings.attributesEnabled; Merge-people toggle iff persons > 1; Scan now button in the empty state (no persons) — all scan-family calls pass `hub_object["images"]` verbatim.
  - Cards in `screen_person_ids` order, windowed 200 (+200 near bottom): crop (static representative via crop-kind rule; empty representative ⇒ placeholder box), display_name with inline rename (click name → input seeded empty with display_name as placeholder; Enter/blur commits if trimmed-nonempty-and-changed; Esc cancels), `{videos} videos · {faces} faces`, earliest group time when available, `attributes_label`, Hide/Unhide button, Groups button (expand panel), Detected-faces button (Task 5 fills the panel target; this task renders the button wired to a `face_faces_person` set + `face-get-person-faces` emit, panel itself arrives in Task 5 — if that ordering is awkward, keep Task 4's button emitting and Task 5 replacing the panel slot).
  - Card click: plain ⇒ set `face_person_filter` + navigate Home; Ctrl/Meta+click ⇒ toggle merge-selection (probe Dioxus 0.7.10 modifier plumbing early; if unreliable, fall back to explicit merge-mode checkboxes on cards and record the deviation in the report — merge mode already has checkboxes in Angular's merge flow).
  - Groups panel: rows from `groups_for_person` windowed 100 (+show more): thumb (empty representative ⇒ no img), `{hash8}… · faces {n}, {first-time}`, up to 20 time chips (click ⇒ seek-play above), `+N` overflow text, Representative badge or Set-representative button; checkbox selection; Move-to select (`__new__`=split, `__none__`=unassigned, else personId) with two-click arm→confirm; split arm only enabled for a proper non-empty subset.
  - Unassigned panel: `unassigned_groups` rows (same row shape), shared target select, per-group immediate Move button (single click).
  - Merge bar (merge mode): selected count, two-click arm→confirm ⇒ `face_merge_persons`; exiting merge mode or any index-payload change resets selection + arm.
  - All two-click arms reset on: selection change, panel close, screen leave, new `face_index` payload.
  - Screen-level Esc ⇒ navigate Home (when not renaming).

- [ ] **Step 1: Probe** Dioxus modifier-click + Esc plumbing with a minimal build; record outcome in the report (fallback per above if broken).
- [ ] **Step 2: Implement** seek helper + tests first (red→green), then the view. Run both suites.
- [ ] **Step 3: Commit** — `feat(desktop): add persons screen with groups, merge/split/move`.

### Task 5: Detected-faces viewer

**Files:**
- Modify: `apps/vha-desktop/src/persons.rs` (viewer panel)

**Interfaces:**
- Consumes: Task 2 `face_faces`/`face_faces_person` Signals; core `face_set_face_excluded(state,sink,[faceId, excluded])` per face, `face_set_person_representative`; `face_crop_url(face_id, true)` (aligned always).
- Produces: viewer panel for the selected person: header (person display_name + close), hint text, grid of face buttons (aligned crop, `excluded` badge when `excluded==true`, time label, ★ when face is its group's representative per slim groups, ring when faceId == person's `representativeFaceId`); selection via plain click (selects; if non-excluded also pins representative) and Ctrl/Meta+click multi-select (same modifier fallback as Task 4 if probing failed — toolbar buttons then); toolbar actions: Mark false detection / Restore (one core call per selected face), Use as thumbnail (enabled iff exactly one selected && non-excluded). Panel survives index receipts (badges/rings recomputed from `face_index`; faces list itself not cleared). Closing panel or hub switch clears viewer selection.

- [ ] **Step 1: Implement** (+ unit test any new pure helper, e.g. representative-ring/group-rep derivation from payloads).
- [ ] **Step 2: Run both suites** green.
- [ ] **Step 3: Commit** — `feat(desktop): add detected-faces viewer with exclude and pin`.

### Task 6: Face settings section + model download UI

**Files:**
- Modify: `apps/vha-desktop/src/settings.rs` (face section; follow existing managed-key/save patterns)
- Modify: `apps/vha-desktop/src/app.rs` (pass `face_model_status`, `face_download`, hub faceSettings signals/props as needed)

**Interfaces:**
- Consumes: Task 2 `with_face_defaults`; core `face_settings_updated(state,sink,[patch])`, `face_download_models([pack])`, `face_download_cancel`, `face_scan_request`, `face_recluster`; existing `save_hub_object` snapshot helper for `.vha2` persistence; existing `save_settings_edit` for `showPersonsSidebar`.
- Produces:
  - Section (visible when model status known OR hub open; follow Angular gating from settings.component.html:244-406 — read it): toggles `enabled`/`autoScanNew`/`attributesEnabled`; selects pack/provider; `clusterThreshold` number (clamp 0.1–0.9, round 2dp — reuse Angular clamp logic with tests if factored into a helper); `showPersonsSidebar` checkbox → settings.json `buttonSettings.showPersonsSidebar.toggled` via existing save path, disabled when `settings_load_failed`.
  - Every faceSettings edit: build whole-object patch = `with_face_defaults(current)` with the key replaced ⇒ `face_settings_updated` ⇒ merge same object into hub snapshot object (`faceSettings` key) via `save_hub_object`; hub-save failure ⇒ status note `face settings not saved: {error}` (core patch stands). Threshold/attributes change while `enabled` ⇒ also emit `face_recluster` with verbatim images (previous-value comparison).
  - Model block: ready/✗ per file, `modelsDir`, genderage line when attributesEnabled, provider block (effective vs pending, failed attempts, CUDA libs present/missing + ortBinDir), mismatch note when `modelMismatch`.
  - Download UI when `!ready`: pack size hints (quality ~289MB, light ~15MB, lvface ~77MB+detector); progress from `face_download` Signal with state machine: `downloading` (percent if total>0 else received-MB indeterminate), `extracting` (indeterminate), terminal `done`/`error`/`cancelled` (message; auto-clear ~6s via spawned sleep like Angular — outliving the screen is acceptable, it only clears a Signal copy guardedly).
  - Stats line: `scannedVideos · totalFaces · totalPersons` from payload `stats`.
  - Scan now (disabled unless enabled && ready) / Recluster (disabled unless enabled) buttons, verbatim images arg.
  - No hub open: inputs disabled + explanatory note.

- [ ] **Step 1: Implement** (pure helpers where factored — clamp, patch-build — with tests).
- [ ] **Step 2: Run both suites** green, no new warnings.
- [ ] **Step 3: Commit** — `feat(desktop): add face settings section with model download`.

### Task 7: GUI verification on fixture copies + record

**Files:**
- Create: `apps/vha-desktop/gate-regression/task10-persons.ps1`
- Modify: `tools/dioxus-spike/GATE_RESULTS.md` (Phase 3 slice-2 completion record)

**Interfaces:**
- Consumes: Tasks 1–6 build; fixture = NEW temp copy of `%TEMP%\opencode\visual-check2` (hub + `vha-gerrardon\faces\` preserved), its `.vha2` rewritten in the copy only: `inputDirs` → `dioxus-spike-videos` only, `faceSettings.modelPack` aligned to index `modelId` `buffalo_l-r50` per core pack→modelId mapping (read `face.rs`).
- Produces: scripted journey (task8/task9 patterns; stored-HWND, no ShowWindow): open fixture copy → sidebar shows 2 persons with crops → filter narrows grid → Persons screen: rename p000001 (persisted in copy `faces/index.json`), hide→unhide, viewer: pin representative + exclude/restore a face, split one p000004 group to new person, move a group to unassigned, merge (last, destructive) — each verified by re-reading the copy's `faces/index.json` on disk → Settings: toggle `enabled` on (copy `.vha2` faceSettings persisted while running) → back Home, filter cleared on hub switch (open second copy hub, assert no stale persons) → clean close. Evidence JSONL+screenshots in `task10-out/` (uncommitted).
- Optional labeled step (after core PASS): with light pack download via Settings UI (authorized), Scan now on a SEPARATE fresh fixture copy; record outcome honestly (network failure ⇒ recorded as step-failed, core journey still PASS — do not fake).

- [ ] **Step 1: Write + run** the script (rebuild exe first; disk check).
- [ ] **Step 2: Verify** original hub SHA before/after equal to the recorded value; no aniota scan anywhere (script asserts source/inputDirs strings).
- [ ] **Step 3: Record + commit** GATE_RESULTS slice-2 entry (incl. hover-cycle deferral, modifier fallback outcome if any, download-step outcome) — `docs(spike): record phase 3 persons/face UI verification`.

## Self-Review

- Spec coverage: Goals 1–6 map to Tasks 2 (wiring), 3 (sidebar/filter), 4 (Persons screen), 5 (viewer), 6 (settings), 1 (protocol/differs), 7 (verification). Non-goals honored (no core logic/format changes; hover-cycle deferred; i18n untouched).
- Step scan: every step names files, exact function names/signatures from earlier tasks, and a verification command; no step leaves a values-level choice open (labels, thresholds, orderings, pack hints all pinned or pointed at the Angular source line to copy).
- Type consistency: `PersonVm`/`GroupVm`/helper names and Signal names are defined in Task 2 and consumed verbatim in Tasks 3–6; `face_crop_url` from Task 1 used in 3–5.
- Review Focus: all five failure modes have an owning task/test (Task 7 preflight + Task 2 clear-on-open + Task 4 arm resets + Task 6 persistence split + Task 1 resolver tests).
- Proportion: plan is longer than a transcript concern warrants deleting — the file count is small (5 files) and most text is interface pinning, which is the point for fresh-subagent execution.
