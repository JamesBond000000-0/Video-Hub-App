# Phase 3 Slice 9 — Metadata Editing (Dioxus Desktop) Design

Date: 2026-12-14
Branch: `dioxus-migration-wip`
Spec basis: `docs/HANDOVER.md` Phase 3 order item 4, sub-slice ③ (user-approved order A).
Inventory source: Angular `meta.component` recon (slice-7 recon §4).

## Intent

The Dioxus details pane is read-only for stars/year/notes and has no rename,
default-screenshot, or thumbnail-replace affordances. Angular's meta editor
mutates hub JSON fields (`stars`, `year`, `notes`, `defaultScreen`,
`cleanName`/`fileName`) flagged for save, plus two real core actions
(`rename_media_file`, `replace_thumbnail`). This slice ports the editor
fields to the details pane using the established App-owned mutation callback
pattern from tags (one save per gesture via `save_hub_object`).

## Goals

1. **Stars:** five-button rating (1.5–5.5, lit state per Angular rule);
   clicking the current rating resets to 0.5. Heart toggles in Files rows
   (click ♥/♡) flip 5.5 ↔ 0.5. Persisted immediately.
2. **Year:** numeric input shown when the `metaShowYear` toggle is on.
   Angular rules copied exactly: click on empty fills 2000; blocked keys
   `. e - +`; commit validation: <1800 or >3000 ⇒ 2000, NaN/empty ⇒ field
   removed. Persisted immediately.
3. **Notes:** textarea shown when `showVideoNotes` is on; blur commits.
   Persisted immediately.
4. **Rename (cleanName):** inline input in the details pane seeded with
   `cleanName`; Enter commits through core `rename_media_file`
   (`[sourceFolder, partialPath, fileName, newFileName, index]` — verify
   signature), Esc/blur reverts without calling. On success the hub element
   `fileName`/`cleanName` update and save; failure (exists/invalid) shows
   the error from the `rename-file-response` event (new event arm) and
   leaves the element unchanged. File-system rename only through core.
5. **defaultScreen:** Ctrl+Shift+click on a grid thumbnail sets that
   thumbnail index as `defaultScreen` (field present, integer); clicking
   again with the same index clears it (Angular sheet semantics adapted to
   the gallery gesture — read `sheet.component.ts` + `home.component.ts:1380`
   rules at implementation). Thumbnail hover scrub starts from
   `defaultScreen` (placeholder return behavior per
   `thumbnail.component.ts` — copy the observable rule).
6. **Thumbnail replace:** details-pane button opens an async image picker
   (rfd, same pattern as other pickers); chosen image goes through core
   `replace_thumbnail` handler (verify signature); on
   `thumbnail-replaced` event, bump media epoch to refresh the tile.
   No JSON change (media-only, core writes the hub asset).
7. **Meta row visibility toggles:** Settings rows for `metaShowDuration`
   (T), `metaShowSize` (T), `metaShowResolution` (T), `metaShowBitrate`
   (F), `metaShowFps` (F), `metaShowTimesPlayed` (T), `metaShowYear` (T),
   `showVideoNotes` (F) — details pane reads them each render; bitrate/fps
   rows render when enabled (values from GridItem `bitrate` — add mapping —
   and existing `fps`).

## Non-goals

- Thumbnail sheet overlay and face strip in the details pane (Persons
  screen already covers faces; sheet is a separate view-mode concern).
- Playlist toggle UI (field already mapped/read by filters; editing is a
  small follow-up, not this slice).
- File drag-and-drop thumbnail replace (picker instead — recorded deviation).
- Any core change (both handlers exist).

## Constraints

- Dioxus 0.7.10 fixed; fork untouched; zero `crates/vha-core` changes.
- Baselines: desktop 242 passed; root workspace 65 passed / 2 ignored;
  exactly 2 baseline warnings.
- GUI verification on copies only: rename acts on a COPY of a designated
  mp4 inside a temp hub source layout (disk rename checked on the copy;
  spike originals never moved); thumbnail replace writes only the copy
  hub's asset folder; original SHAs guarded (TEMP-copy precedent).
  Never scan `Downloads\aniota`.
- Disk check before builds; mandated `-c` commit identity; no
  package-wide `cargo fmt`.

## Verification shape

- Unit tests: JSON mutations (set stars incl. reset rule inputs, year
  validate/clamp/remove matrix, notes set, defaultScreen set/clear),
  year-input key filter predicate, rename newFileName construction
  (extension preservation, plain-filename guard inputs), meta-row
  visibility resolution from settings defaults.
- GUI: on a 2-video copy hub — set stars 4.5 (disk), reset to 0.5 via
  current-rating click (disk), set year 1999 (disk), clear year (field
  gone), notes text (disk), rename cleanName (source file renamed on disk +
  hub JSON updated), rename collision rejected with note, replace
  thumbnail (tile pixels change / epoch refresh), Ctrl+Shift+click sets
  defaultScreen (disk), meta toggles hide rows.
