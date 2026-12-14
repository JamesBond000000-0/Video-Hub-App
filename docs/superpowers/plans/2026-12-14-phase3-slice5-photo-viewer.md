# Phase 3 Slice 5 — Photo Viewer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port Angular's photo lightbox to the Dioxus desktop shell and correct photo handling in the grid/details/open paths, plus the `photoSettings` settings toggle — with zero core changes.

**Architecture:** `home.rs` carries `kind` through `GridItem` and fixes Clips hover + details duration; `app.rs` `open_hub_item` gains a photo branch into a new `photo_viewer.rs` overlay component (previews kind, zoom toggle, prev/next over the hub photo list); `settings.rs` gains the photo toggle using the core `photo_settings_updated` handler + hub save (face-settings precedent).

**Tech Stack:** Rust / Dioxus 0.7.10 / core handlers `open_media_file`, `photo_settings_updated` (unchanged)

**Spec:** `docs/superpowers/specs/2026-12-14-phase3-photo-viewer-design.md`

## Global Constraints

- Dioxus **0.7.10** fixed; fork untouched; **zero `crates/vha-core` changes**.
- Baselines: desktop 149 passed; root workspace 65 passed / 2 ignored; exactly 2 baseline warnings.
- GUI asset: one still JPEG frame-extracted via ffmpeg from a designated-copy mp4 into a **separate** temp folder (user-approved). `dioxus-spike-videos` stays at exactly 2 mp4s — never add the JPEG there. Never scan `Downloads\aniota`; fixture copies only; original hub SHA-256 `2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B` guarded (TEMP precedent, path logged).
- Disk check before builds; no package-wide `cargo fmt`; commits via `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com"`.

## Review Focus

- Photo open incrementing `timesPlayed` or launching the preferred player (must open viewer only).
- Clips hover emitting `<video src="clips/<hash>.mp4">` for a photo (404 poster flicker).
- Prev/next cycling including videos/deleted/folder-synthetic entries (list must be photos-only, master order, wrap).
- Viewer Esc/backdrop close also triggering grid handlers underneath (propagation).
- Photo toggle writing settings.json instead of the hub `.vha2` `photoSettings` (or vice versa).

---

### Task 1: kind plumbing + photo corrections in grid/details/open path

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (`GridItem.is_photo`, Clips hover, details duration/play button)
- Modify: `apps/vha-desktop/src/app.rs` (`open_hub_item` photo branch)

**Interfaces:**
- Produces:
  - `GridItem { ..., is_photo: bool }` — `map_images` sets it from `element["kind"] == "photo"` (string compare; absent/other ⇒ false).
  - Pure helper in `home.rs`: `pub(crate) fn photo_indices(images: &Value) -> Vec<usize>` — positions in the `images` array whose element is an object with `kind=="photo"` and `deleted != true`, in array order. (Consumed by Task 2 viewer navigation.)
  - `open_hub_item` photo branch FIRST (before any increment): if the item `is_photo`, set the photo-viewer state (Task 2 Signal `photo_viewer_open: Signal<Option<usize>>` holding the index into `photo_indices` — this task declares the Signal in App and the branch sets it; Task 2 renders the overlay) and return without touching `timesPlayed`/launch. Signature of `open_hub_item` gains the viewer Signal param.
  - Details pane: duration row hidden when `is_photo`; Play button label/behavior for photos calls the same `on_open` (which now routes to viewer).
  - Clips hover: when `is_photo`, render poster `<img thumbnails>` only (no `<video>` element).

- [ ] **Step 1: Write failing tests** — `map_images` kind mapping (photo/video/absent/non-string kind), `photo_indices` (order, deleted skip, non-object skip), duration-row visibility predicate if factored.
- [ ] **Step 2: Run, confirm failure.**
- [ ] **Step 3: Implement** per Interfaces. Viewer Signal declared in App; overlay itself is Task 2 (compile with a temporary placeholder render arm if needed — prefer landing Task 1 with the overlay stub rendering nothing but the Signal wiring complete).
- [ ] **Step 4: Run both suites** green.
- [ ] **Step 5: Commit** — `feat(desktop): carry photo kind and route photo opens to viewer state`.

### Task 2: Photo lightbox overlay + photoSettings toggle

**Files:**
- Create: `apps/vha-desktop/src/photo_viewer.rs` (overlay component + tests for pure helpers)
- Modify: `apps/vha-desktop/src/app.rs` (render overlay when Signal is Some)
- Modify: `apps/vha-desktop/src/main.rs` (mod decl)
- Modify: `apps/vha-desktop/src/settings.rs` (photo toggle)

**Interfaces:**
- Consumes: Task 1 `photo_indices`, `photo_viewer_open` Signal, `hub_object` Signal, `protocol::media_url("previews", hash, "jpg")`, core `open_media_file(state, sink, [full_path])` (verify signature in handlers.rs) and `photo_settings_updated(state, sink, [patch])`.
- Produces:
  - `pub(crate) fn next_photo_index(current: usize, count: usize, forward: bool) -> usize` — wrap-around step (count>0 precondition; count==0 ⇒ 0).
  - `PhotoViewer` component: backdrop (click closes, stop-propagation inside panel), toolbar (fileName, `{w} × {h}`, `{i+1} / {n}`, Close button, Open-in-default-app button), image (`previews` URL; click toggles zoomed Signal: fit `object-fit: contain` ⇄ actual-size with scrollable stage), prev/next buttons, ArrowLeft/ArrowRight + Esc via keydown on a focusable container (autofocus pattern from slice 3 picker; backdrop click is the robust close path). Navigation resets zoom. Open-externally: full path via existing `full_path_for`-equivalent logic (find the home.rs helper; reuse), calls `open_media_file` directly (handler-direct, shell precedent), no timesPlayed change.
  - Settings toggle: checkbox bound to hub `photoSettings.enabled` (defaults-filled `{enabled:false}`), on change: `photo_settings_updated` with whole patch → merge into hub object `photoSettings` → `save_hub_object` (face-settings edit flow); disabled without hub; helper note that it applies from next import (Angular parity). Failure ⇒ status note.

- [ ] **Step 1: Write failing tests** for `next_photo_index` (wrap both directions, single, zero-count guard) and any factored open-external path helper.
- [ ] **Step 2: Run, confirm failure.**
- [ ] **Step 3: Implement** overlay + toggle per Interfaces.
- [ ] **Step 4: Run both suites** green.
- [ ] **Step 5: Commit** — `feat(desktop): add photo lightbox viewer and photo settings toggle`.

### Task 3: GUI verification with frame-derived still + record

**Files:**
- Create: `apps/vha-desktop/gate-regression/task13-photo-viewer.ps1`
- Modify: `tools/dioxus-spike/GATE_RESULTS.md` (Phase 3 slice-5 record)

**Interfaces:**
- Consumes: Tasks 1–2 exe. Script generates the still itself: `ffmpeg -y -ss 5 -i <designated copy in dioxus-spike-videos> -frames:v 1 <tempdir>/photo-test.jpg` (separate temp source folder, NOT inside dioxus-spike-videos; assert spike folder still contains exactly 2 mp4s afterwards in-script by listing count before/after — listing only). Creates fresh hub importing still + 2 mp4s with the settings copy's hub-seed... (photo import gating: core reads `photoSettings` from state seeded from the NEW hub's template — wizard creates hub without photoSettings ⇒ core default `enabled:false` ⇒ photo may be skipped on import. Script must handle this honestly: after wizard creation, enable the toggle in Settings (persisted to copy `.vha2`), then rescan/reimport path if the photo was skipped — use the app's own flows only; if import of the photo cannot be achieved through UI flows, record that and fall back to verifying grid/viewer via a hand-seeded copy hub (element with kind photo + generated thumbs/preview via ffmpeg in the copy asset folder) labeled as such.)

- [ ] **Step 1: Write + run**: photo in grid (thumb renders); Clips-mode hover on photo shows no broken video (screenshot/DOM text); double-click/Play opens lightbox (`1 / 1`, fileName, dimensions); click toggles zoom (style/state change observable); Esc closes; details pane has no `0:00`; copy `.vha2` disk re-read: photo `timesPlayed` still 0 after viewing; Settings toggle persisted to copy `.vha2`; clean ×; original SHA before/after.
- [ ] **Step 2: Record + commit** — `docs(spike): record phase 3 photo viewer verification`.

## Self-Review

- Spec coverage: Goals 1–5 → Tasks 1 (kind/corrections/open branch), 2 (lightbox/toggle), 3 (verification incl. asset generation rule).
- Step scan: signatures and signals pinned; the import-gating uncertainty is handled explicitly in Task 3 with an honest fallback label.
- Type consistency: `photo_indices`, `next_photo_index`, `photo_viewer_open` defined once (Tasks 1–2) and consumed verbatim later.
- Review Focus: each failure mode has an owning test or GUI check (open branch unit+GUI timesPlayed disk check, Clips hover GUI, navigation list helper test, propagation in overlay code, toggle target file in GUI disk check).
