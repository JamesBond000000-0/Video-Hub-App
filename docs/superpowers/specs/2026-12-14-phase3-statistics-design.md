# Phase 3 Slice 4 — Statistics Screen (Dioxus Desktop) Design

Date: 2026-12-14
Branch: `dioxus-migration-wip`
Spec basis: `docs/HANDOVER.md` Phase 3 order item 3 (statistics after tags).

## Intent

Angular's Statistics component is Settings-modal tab 3 ("Current hub"): pure
frontend aggregation over the loaded hub object, no core handler. The Dioxus
shell has no statistics surface at all. This slice adds a read-only
Statistics screen (`Screen::Statistics`, header nav `統計`) showing the same
metric tables. Folder-management actions stay out of scope (user-approved
option A): the folder list is display-only here, and the existing Settings
watch toggles remain the only folder mutation path.

## What is shown (Angular parity)

- Heading: hub name + `.vha2` path.
- Source folders list (display-only): each `inputDirs` entry sorted by
  numeric key, path, and a "watch folder" marker on watched entries.
- Left table — General: number of folders (`hub.numOfFolders`, falling back
  to the distinct-`partialPath` count), number of files (non-deleted image
  count).
- Left table — Extraction settings (from `hub.screenshotSettings`, defaults
  `{height:288, fixed:false, n:5, clipHeight:144, clipSnippetLength:1,
  clipSnippets:0}` filling missing keys): screenshot height px; thumbnails
  (`{n} per video` when fixed, else `one every {n} minutes`); clip rows only
  when `clipSnippets > 0` (clip height, `{clipSnippets} per video` or
  `do not extract`, snippet length seconds).
- Right table — Video lengths (shortest/longest/total/average) formatted
  with Angular's `lengthPipe:'folder'`; File sizes
  (smallest/largest/total/average) formatted with `fileSizePipe` (Windows
  MB base 1,048,576).

## Computed how (settled details)

- Aggregation iterates the hub object's `images`, **skipping `deleted ==
  true`** (mirrors the shell's `map_images`), over `duration` (seconds) and
  `fileSize` (bytes); missing/non-numeric values count as 0. No `kind`
  filtering (photos count, Angular parity). Averages use `round(total/n)`.
- Empty hub (0 files): min/max/total/average render as `-` (recorded
  deviation; Angular produces NaN/0 artifacts).
- Formatting helpers are ports: `lengthPipe:'folder'` thresholds and
  `fileSizePipe` rounding copied exactly from the Angular pipes
  (`src/app/pipes/length.pipe.ts`, `file-size.pipe.ts`) in pure unit-tested
  functions. The shell's existing details-pane formatters are untouched.
- No hub open: empty-state message. No new Signal plumbing beyond reading
  the existing `hub_object`/`hub_path` Signals; recomputation on open is
  automatic because the screen renders from the hub object (Angular
  remounts; equivalent).

## Non-goals

- Folder management actions (rescan/remove/add folder, add-missing/clean
  thumbnails, server section): deferred; watch toggles stay in Settings.
- Charts, per-folder/per-resolution/played-count breakdowns (Angular has
  none in this view).
- Any core change (none needed — verified by recon: no statistics handler
  exists or is required).

## Constraints

- Dioxus 0.7.10 fixed; fork untouched; zero `crates/vha-core` changes.
- Baselines: desktop 136 passed; root workspace 65 passed / 2 ignored;
  exactly 2 baseline warnings.
- GUI verification on copies only (inputDirs rewritten pre-launch;
  `Downloads\aniota` never scanned; original hub SHA-256
  `2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B` guarded).
  Expected values are computed by the script from the copy's on-disk `.vha2`
  (durations/sizes/screenshotSettings), not hardcoded.
- Disk check before builds; commits via the mandated `-c` identity.

## Verification shape

- Unit tests: aggregation (min/max/total/round-average incl. `.5` case),
  length formatting thresholds, file-size formatting, deleted-skip,
  screenshotSettings defaults fill + clip-row conditionals.
- GUI: fixture copy with 1 image (all rows equal) and a fresh 2-video wizard
  hub (distinct min/max/total/average), asserted against values computed
  from the copy `.vha2` on disk.
