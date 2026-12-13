# Phase 3 Slice 2 — Persons / Face UI (Dioxus Desktop) Design

Date: 2026-12-14
Branch: `dioxus-migration-wip`
Spec basis: `docs/superpowers/specs/2026-12-13-dioxus-desktop-migration-design.md` §7 item 3,
`docs/HANDOVER.md` Phase 3 order item 2, `tools/dioxus-spike/GATE_RESULTS.md` Phase 2 completion record.

## Intent

Phase 2 shipped the Dioxus MVP shell (home grid, wizard/import, settings, close-save).
The remaining parity gap with the Tauri/Angular app is the persons/face feature:
today every `face-*` event emitted by vha-core falls into the desktop shell's
unhandled-drop arm, so no person data is ever visible in the Dioxus app.
This slice ports the full Angular persons/face UI onto the existing core
handlers, which already implement all business logic. The Dioxus work is
shell wiring + views only.

## Approaches considered

- **A — Split (2a read/scan/rename, then 2b detected-faces/merge/split).**
  Smaller PRs, but two design/plan cycles and the media-protocol gap must be
  solved in 2a anyway. Rejected by the user in favor of one coherent slice.
- **B — All at once (chosen).** Sidebar + persons screen + detected-faces
  viewer + face settings section (incl. model download) in one slice.
  Larger, but the core handlers and payloads are already unified, and the
  pieces share the same event wiring. Verification is phased inside the plan.
- **C — Minimal (sidebar list + filter only).** Fastest, but a hub without a
  face index shows an empty sidebar, so the user-visible value is near zero
  until scan controls exist. Rejected.

Sub-choices (builder calls, recorded here):

- **Home person filtering derives membership from the face index**
  (`persons[].videoHashes`), mirroring Angular's visible behavior without
  performing Angular's `element.persons` cache write-back into the hub object.
  Rationale: avoids mutating/saving the hub on every index receipt; the
  Phase 2 shell already treats the in-memory hub object as precious.
  Consequence: if core later relies on `element.persons` for other features,
  that write-back must be added then (semantics documented in code).
- **Media protocol gains two kinds:** `facecrops` → `<asset>/faces/crops/<faceId>.jpg`
  and `facealigned` → `<asset>/faces/aligned/<faceId>.jpg`, via a kind→subdirectory
  mapping inside the existing single resolver (`media_resolver.rs`). Rejected
  alternative: serving by absolute path (breaks the canonical-containment
  single-entry design, entry condition 6).
- **Persons "modal" becomes a full screen** (`Screen::Persons`) instead of an
  overlay dialog. Dioxus has no existing modal host in this shell; a screen is
  simpler, reachable from the header nav, and deep-link-equivalent for Esc
  handling (back button). Detected-faces viewer is a panel inside the Persons
  screen opened by a per-card button (Angular uses right-click; a button is
  discoverable and automation-friendly).
- **Card hover-cycling through group representative crops is deferred.**
  Cards show the pinned representative crop statically (with the group count
  visible in the Groups panel). The 800ms cycler + reduced-motion handling is
  polish left to a later pass; everything else from the Angular card is kept.

## Goals

1. **Event wiring.** The desktop shell handles all five face channels:
   `face-index-returning`, `face-person-faces-returning`, `face-model-status-returning`,
   `face-download-progress`, `face-index-updated` (→ re-request index).
   On hub open/create, request `face-get-index` and `face-get-model-status`
   (same trigger points as Angular/`face.service.ts`).
2. **Persons sidebar** in Home (left column): gate
   `buttonSettings.showPersonsSidebar.toggled` (default true) && persons
   non-empty; top 10 by `videoHashes.length` desc then `faceCount` desc,
   hidden excluded; row = representative crop thumbnail, name (or
   `PERSONS.unnamed {num}` — see i18n note), video count; click toggles the
   home person filter; clear-row while active; "view all" navigates to the
   Persons screen. Hidden persons never appear.
3. **Home person filter** intersected with the existing search filter:
   an item is shown iff its hash ∈ selected person's `videoHashes`
   (hashes are the videoHashes keys; membership derived per sub-choice above).
4. **Persons screen:**
   - Header: Recluster button (always); Recalculate attributes (only when
     `attributesEnabled`); Merge-people toggle (only when >1 person).
   - Ordering: visible persons first (hidden last, dimmed), then videos desc,
     then faces desc. Cards windowed at 200 (scroll-near-bottom grows by 200).
   - Card: representative crop (display crop if present else aligned, via the
     new protocol kinds; broken-image tolerance), name (inline rename on
     click: Enter/blur commits if changed, Esc cancels), `videos/faces`
     counts, earliest group time, attributes label when present
     (`♂/♀ · {10y band} · {agreement}%`, "estimated" marker per Angular),
     Hide/Unhide button, Groups button, Detected-faces button.
     Plain crop click = apply person filter and go Home; Ctrl/Meta+click =
     merge selection.
   - Groups panel (per person): one checkbox row per group (cropped thumb,
     `hash8… · faces N, first time`, up to 20 time chips that play the video
     at that timestamp through the existing open-at-timestamp core path,
     `+N` overflow), Representative badge or one-click "Set representative".
     With a selection: Move-to select (new person = split, unassigned, or any
     other person) with two-click arm→confirm; split requires a proper subset.
   - Unassigned panel: groups from the slim index whose `personId` is empty;
     shared target select; per-group immediate Move (single click).
   - Merge mode: checkboxes on cards + merge bar with count; two-click
     arm→confirm, disabled below 2 selected.
   - Detected-faces viewer (per person): fetches `face-get-person-faces`;
     per-face aligned crop, excluded badge, time label, ★ for group
     representative, ring for the person's representative. Plain click pins
     as representative (non-excluded only); Ctrl/Meta+click multi-selects;
     actions: Mark false detection / Restore (one core call per face),
     Use as thumbnail (single, non-excluded).
5. **Face settings section** (Settings screen):
   - Toggles: `enabled`, `autoScanNew`, `attributesEnabled`; selects: model
     pack (`quality|light|lvface`), provider (`auto|cuda|directml|coreml|cpu`);
     number: `clusterThreshold` (0.1–0.9, clamped/rounded as Angular);
     `showPersonsSidebar` checkbox (writes `buttonSettings` in settings.json
     via the existing save-on-change path, NOT faceSettings).
   - Model block from `face-model-status-returning`: ready/missing, models
     dir, per-file ✓/✗, genderage status when attributes enabled, provider
     block (effective vs requested, failed attempts, CUDA libs presence,
     ort bin dir), model-mismatch note.
   - Download UI when not ready: Download button (pack size hints as in
     Angular), progress bar + received/total + Cancel while running, error
     stage message. Uses `face-download-models` / `face-download-cancel` /
     `face-download-progress`.
   - Stats line: scannedVideos / totalFaces / totalPersons.
   - Scan now (disabled unless `enabled` && model ready) and Recluster
     (disabled unless `enabled`) buttons.
   - Persistence: `face-settings-updated` patch to core on every change AND
     the new faceSettings written into the hub object + saved immediately
     through the existing hub save-on-change helper (Phase 2 adoption).
     Threshold/attributes changes while enabled also trigger recluster
     (Angular parity). No hub open ⇒ face section edits are disabled/no-op
     with a status note (core seeds faceSettings from the open hub).
6. **Media protocol extension** for face crops (sub-choice above), preserving
   canonical containment, hub-switch isolation, and Range behavior; covered
   by resolver unit tests (new kinds, traversal/junction escape, second-hub).

## Non-goals

- Changing any core handler, payload shape, `.vha2`/`index.json`/`settings.json`
  format, or generated-media layout. `groups` derivation for the Persons
  screen comes from the slim index's per-video `groups[]` — no core change.
- Model inference quality / provider behavior (core-owned, untouched).
- i18n application: Phase 2 already stores the language code without applying
  translations. This slice uses the same literal strings as the existing
  desktop shell (English UI labels like Angular keys resolve to names; the
  unnamed-person label and dialog texts follow the shell's current convention).
  Applying translations remains a separate later item.
- Card hover-cycling (deferred per sub-choice), overscan/virtualization of
  the Persons screen beyond the 200-card window, and non-Windows behavior
  (entry condition 10 still open).

## Constraints (binding, from plan Global Constraints lineage)

- Dioxus **0.7.10** fixed; `third_party/dioxus-desktop` fork untouched.
- Test videos: only the two designated copies in `dioxus-spike-videos`.
  `Downloads\aniota` is never scanned. The `visual-check2` original is
  read-only (SHA-256 `2BBF4BD6…04B`); verification runs against copies only.
- A copy of `visual-check2` whose `inputDirs` still points at `aniota` must
  never be opened by the app (background directory connection could scan it).
  For GUI verification the *copy's* `inputDirs` is rewritten to
  `dioxus-spike-videos` before opening; the copy's `faces/` asset folder
  (index.json, embeddings.bin, aligned/, crops/) is preserved as the fixture.
- No face models are present on this machine (`%APPDATA%\Video Hub App 3\face-models`
  is empty). Therefore: scan/recluster/attributes *inference* cannot be
  end-to-end verified without downloading a model pack. The plan treats the
  model download (light pack preferred for verification size) as an explicit,
  optional verification step, and the scan buttons' wiring is verified by
  unit/integration-level evidence plus GUI state (disabled states, status
  display). Read paths and direct edits (rename/hidden/representative/
  exclude/merge/split/move — recluster over existing `embeddings.bin`, no
  inference) are fully GUI-verifiable against the fixture copy.
- GATE_RESULTS Phase 3 input: face-index save cost must be measured before
  large-hub face work. With only the allowed fixture (4.4KB index) the
  measurement is trivially cheap; a production-scale measurement is recorded
  as deferred (needs a large hub the user must designate).
- Disk: check free space before builds (~49GB free at slice start); delete
  only regenerable `target/debug/build`/`incremental` if needed.
- Commits use `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com"`.

## Verification shape (detail in the plan)

- Unit tests: resolver kinds/containment/second-hub; sidebar ordering and
  persons-screen ordering helpers; filter membership; payload→view-model
  mapping (unnamed label number source, attributes label); settings patch
  construction/clamping.
- Suites must stay green: root `cargo test --workspace` 61 passed / 2 ignored;
  desktop `cargo test --manifest-path apps/vha-desktop/Cargo.toml` 66 passed
  (both grow only by intended additions; exactly the 2 baseline warnings).
- GUI (copies only, per constraints): open the rewritten-inputDirs fixture
  copy → sidebar lists persons with crops; filter narrows grid; Persons
  screen cards/groups render from slim index; rename, hide/unhide, set
  representative, exclude/restore, merge, split persist to the copy's
  `faces/index.json`; settings face section toggles persist into the copy's
  `.vha2` faceSettings; original hub SHA unchanged.

## What existing code this touches (preview for the plan)

- `apps/vha-desktop/src/app.rs` — `Screen::Persons`, header nav entry, five
  new event arms, hub-open face requests, face Signals.
- `apps/vha-desktop/src/home.rs` — sidebar column + person filter.
- New `apps/vha-desktop/src/persons.rs` — Persons screen + detected-faces viewer.
- `apps/vha-desktop/src/settings.rs` — face settings section.
- `crates/vha-core/src/media_resolver.rs` + `apps/vha-desktop/src/protocol.rs` —
  `facecrops`/`facealigned` kinds.
- No changes to `handlers.rs`, `face.rs` payloads, or the fork.

## Builder-check amendments (2026-12-14, user-approved)

Fixture inventory (read-only count of the temp copy's `faces/index.json`):
modelId `buffalo_l-r50`; 2 persons (`p000001`: 10 faces / 1 group;
`p000004`: 11 faces / 3 groups); 21 faces total; `embeddings.bin` present
(43008 bytes = 21×2048); 0 unassigned groups initially (the unassigned
panel is verified after a move-to-unassigned operation creates one).
This is sufficient for merge, split (proper subset of p000004's groups),
move, representative pinning, and exclude/restore GUI checks.
Preflight before GUI edits: align the copy's `.vha2` `faceSettings.modelPack`
with the index `modelId` so the copy is not in model-mismatch state
(mismatch makes core writers silently no-op, and Scan-now on mismatch
resets face data — verification order must rule mismatch out first).

Model download for verification: **authorized (light pack only)** by the
user. Downloads write to the real `%APPDATA%\Video Hub App 3\face-models`;
any Scan-now inference runs only on a separate throwaway copy, strictly
after the read/edit GUI checks against the fixture copy.

Settled implementation details:

- `face-scan-request` / `face-recluster` / `face-attributes-request` receive
  `hub_object["images"]` **verbatim** (never `map_images` GridItems).
- Time chips port Angular's `playVideoAt` seek-arg construction
  (VLC/MPC/PotPlayer/mpv forms, default-app fallback) and do NOT increment
  `timesPlayed` (chip playback is navigation, not a Play).
- Display-crop presence is derived: a faceId has a display crop iff it is
  some slim group's `representativeFaceId`; otherwise use the aligned crop.
  Groups with empty `representativeFaceId` still render a row (no thumb) so
  move/split remain possible. Same rule for sidebar and cards, with an
  empty-representative guard.
- Detected-faces viewer uses selection-toolbar buttons (no right-click menu
  dependency). The viewer does NOT clear its faces cache on index receipt
  (Angular's clear would blank the viewer after pin/merge, which emit only
  the index); badges/rings refresh from the index instead.
- Person-filter Signal lives in `App` (survives screen switches), is passed
  to Home/Persons, and clears on hub open (`final-object-returning`).
  `handle_event` gains the sink handle so that arm can request
  `face-get-index` + `face-get-model-status`. Stale face Signals clear on
  hub switch until the new payload lands. Persons-local state (expanded
  panels, viewer, selections) resets on unmount — accepted.
- Face-settings edits send a whole-object patch (Angular parity) after
  filling core defaults over sparse/absent `faceSettings`
  (`autoScanNew` default is **true**). Order: core patch first, then hub
  save; if the hub save fails, the in-memory core patch stands (next hub
  open re-seeds from disk) and the status line reports the unsaved edit.
  Threshold/attributes changes trigger recluster only when the value
  actually changed and `enabled` is true (previous-value snapshot).
  `settings_load_failed` disables only the `showPersonsSidebar` checkbox;
  the face section writes the hub file, not settings.json.
- Model-mismatch parity with Angular: show the note, do not gate controls;
  core no-ops are surfaced via the refreshed index/status only.
- Download-progress state machine: `downloading` (percent when total>0,
  else indeterminate received bytes), `extracting` (indeterminate),
  `done`/`error`/`cancelled` terminal (message shown; progress state
  auto-clears after ~6s per Angular).
- Parity details: Persons empty-state Scan now button; groups panels
  windowed at 100 rows with show-more; time chips deduped+sorted;
  rename input seeds empty with the unnamed label as placeholder (core
  trims); Persons screen-level Esc returns Home; header Persons nav is
  always visible but the screen shows an empty state with no hub open;
  model status is requested on hub open only (block hidden while unknown).
  Ctrl/Meta-click and input-Esc plumbing in Dioxus 0.7.10 is probed early
  in the plan (fallback: explicit toggle buttons if modifier plumbing
  proves unreliable).
- Test baselines are the controller's executed numbers on this tree
  (desktop 66 passed; root workspace 61 passed / 2 ignored), not source
  `#[test]` counts.
