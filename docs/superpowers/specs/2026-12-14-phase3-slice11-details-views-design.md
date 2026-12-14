# Phase 3 Slice 11 — Details & Details2 Views (Dioxus Desktop) Design

Date: 2026-12-14
Branch: `dioxus-migration-wip`
Spec basis: `docs/HANDOVER.md` Phase 3 order item 4, sub-slice ④b (Details views after Full).

## Intent

Angular's Details and Details2 are the same row component (thumbnail with
hover scrub on the left, the full meta editor on the right); Details2 only
differs by two-column layout at half width. Slice 9 already built the meta
editor inside the Dioxus details pane. This slice extracts that editor into
a reusable component and renders it per-row in the two new view modes,
completing the seven Angular view modes in the shell.

## Goals

1. **MetaEditor extraction:** the slice-9 details-pane editor (stars, year,
   notes, rename, tags, thumbnail-replace button, meta visibility rows)
   becomes a reusable component keyed by item index, used by both the
   details pane and Details rows. Behavior must be identical in the pane
   (existing GUI-proven paths); extraction is a refactor with the slice-9
   GUI legs as regression coverage in Task 3.
2. **Details view:** one row per item at fixed row height
   (`DETAILS_ROW_H` from `grid_geometry`): left thumbnail (existing
   Thumbnail-mode rendering incl. hover scrub and photo handling), right
   `MetaEditor`. Folder stage inactive (Angular parity — folderViewPipe
   only applies to Thumbnails/Files/Clips).
3. **Details2 view:** same row at half width, 2 columns in the fixed-row
   virtualizer (`grid_geometry` columns=2). Meta editor content must fit
   the fixed height (compact spacing; overflow hidden is acceptable —
   recorded deviation from Angular's auto height).
4. **Mode wiring:** toolbar buttons, `showDetails`/`showDetails2` shortcut
   dispatch arms (Ctrl+4/Ctrl+5 map entries exist since slice 6), persisted
   view restore unchanged (default Thumbnail).

## Non-goals

- Measured/auto row heights (fixed geometry like other modes).
- Face strip inside meta rows (exists in Persons screen; not ported here —
  Angular details rows embed it, recorded deviation if dropped: check
  recon — meta face strip is part of app-meta-item; decide at plan time
  whether to include the strip read-only with time-chip play, reusing
  persons.rs group derivation. Default: include read-only strip when face
  payload present, since data is already in the shell.)
- Any core change.

## Constraints

- Dioxus 0.7.10 fixed; fork untouched; zero `crates/vha-core` changes.
- Baselines: desktop 265 passed; root workspace 65 passed / 2 ignored;
  exactly 2 baseline warnings.
- GUI verification on copies only (fresh 2-video hub; details editor
  round-trips re-verified through Details rows); original SHAs guarded;
  never scan `Downloads\aniota`.
- Disk check before builds; mandated `-c` commit identity; no
  package-wide `cargo fmt`.

## Verification shape

- Unit tests: meta-toggle visibility composition in extracted component
  (factored predicates), Details2 column geometry, editor keying by index
  (selection-switch seeding behavior preserved).
- GUI: Details view shows thumb + editable stars (disk round-trip via a
  row editor), Details2 shows 2 columns, Ctrl+4/Ctrl+5 dispatch, back to
  Thumbnail regression, details pane still works (slice-9 spot re-check:
  stars set via pane persists).
