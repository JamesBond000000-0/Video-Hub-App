# Phase 3 Slice 8 — Files View & Folder Synthetics (Dioxus Desktop) Design

Date: 2026-12-14
Branch: `dioxus-migration-wip`
Spec basis: `docs/HANDOVER.md` Phase 3 order item 4, sub-slice ② (user-approved order A).

## Intent

Angular generates `*FOLDER*` synthetic rows at render time (`folderViewPipe`)
when `showFolders` is on in Thumbnail/Files/Clips views: files group by
first subfolder below the current navigation path, folder rows aggregate
count/duration/size/stars and show up to 4 preview thumbnails, an `*UP*`
row navigates to the parent, and breadcrumbs expose the path. The Dioxus
shell has no synthetics, no Files view, and no navigation state. This slice
ports both, plus the `folderSize` sort modes that only make sense with
synthetics. Core is untouched (synthetics are shell-side, exactly as in
Angular; core import never creates them).

## Goals

1. **Pure folder-view stage** (`query.rs`): given filtered real items and a
   navigation path (`""` = root), produce display rows:
   - `GridRow::Up { path }` first when inside a folder (`path` = parent).
   - `GridRow::Folder(FolderItem)` per first-segment subfolder:
     `{ name, partial_path, count, total_duration, total_size, stars_avg,
     times_played_max, last_played_max, mtime_max, birthtime_min,
     preview_hashes }` — aggregation mirroring
     `determineFolderProperties` (star average over files with `stars != 0.5`?
     — copy the Angular rule exactly from `folder-view.pipe.ts:32-79` at
     implementation; preview hashes = first 4 files' hashes, or a
     deterministic pseudo-random 4 (seeded by folder path + count, stable
     across renders) when `randomizeFoldersScreenshots` is on and count > 4 —
     recorded deviation from Angular's per-render `Math.random`).
   - `GridRow::File(GridItem)` for files directly in the current folder.
   Subset rule: items whose `partialPath` equals the nav path or starts
   with `nav_path + "/"` (root: everything; direct files are those with no
   further `/` segment below the prefix).
2. **Pipeline placement:** after count (count text stays pre-collapse),
   before sorting — exact Angular position. Sorting operates on rows:
   `*UP*` pinned first always; other modes compare per-row keys (folder
   aggregates for the mapped properties); `folderSizeAsc/Desc` compare
   folder file counts (files compare by their mapped count field per
   Angular's `parseInt(fileSizeDisplay)` — for files that is the display
   size string; implement via the same field the Angular pipe reads:
   folder rows carry count, file rows carry their `fileSizeDisplay`
   string — see Goal 4 mapping).
3. **Files view:** text rows (resolution label, cleanName, `(fileSizeDisplay)`,
   duration right-aligned, heart for stars 5.5) fitting the existing
   fixed-row virtualizer with its own row height; `ViewMode::Files` +
   toolbar button + Ctrl+6 shortcut wiring (the shortcut action exists
   since slice 6 and now gains a target). Folder rows in Files view:
   folder marker, name, count, total size (`fileSizePipe`), total duration
   (`lengthPipe:'folder'` — already ported); `*UP*` chevron row.
4. **GridItem display strings:** map `durationDisplay`, `fileSizeDisplay`,
   `resolution` from hub JSON (core-inserted on load) for Files/meta use;
   absent ⇒ derive (`format_duration`, `format_file_size` equivalents
   without changing existing details-pane formatting).
5. **Folder rendering in Thumbnail/Clips modes:** Thumbnail — single
   preview full-bleed when count==1, else 2×2 preview grid; count badge
   (`folderSizePipe`: ≥1000 ⇒ `Nk`); title = folder name; duration/size
   badges from aggregates. Clips — up to 4 mini `<video>` (muted, loop,
   poster = thumbnail) + `[N files]` title suffix. Folder rows are not
   selectable/batch-targetable and ignore right-click (no-op).
6. **Navigation:** App-owned `folder_path: Signal<String>` cleared on hub
   open and when `showFolders` is toggled off; folder/UP clicks set it
   (scroll resets to top — scroll-memory restoration from Angular is
   deferred, recorded deviation); breadcrumbs bar (Home + segments)
   rendered when `showFolders` on and view ∈ {Thumbnail, Files, Clips}.
7. **Settings:** `showFolders` (default false) as a Home toolbar toggle
   persisted via the settings commit path; `randomizeFoldersScreenshots`
   (default true) as a Settings toggle row. View toggles for Full/Details
   remain next-slice work.

## Non-goals

- Full/Details/Details2 views (next sub-slice).
- Scroll-position memory on folder navigation.
- Any core change.

## Constraints

- Dioxus 0.7.10 fixed; fork untouched; zero `crates/vha-core` changes.
- Baselines: desktop 221 passed; root workspace 65 passed / 2 ignored;
  exactly 2 baseline warnings.
- GUI fixture: temp source layout from the 2 designated copies only
  (`root/A.mp4`, `sub/B.mp4`, optionally `sub/inner/A-copy.mp4` — copies of
  designated files) imported into a fresh temp hub; `Downloads\aniota`
  never scanned; original SHAs guarded (TEMP-copy precedent).
- Disk check before builds; mandated `-c` commit identity; no
  package-wide `cargo fmt`.

## Verification shape

- Unit tests: grouping/subset rules, UP presence/parent path, every
  aggregate incl. star-average edge cases, preview-hash selection
  (first-4 vs seeded-random, stability), row sorting (UP pinned,
  folderSize modes, aggregate keys), `folderSizePipe` Nk formatting,
  display-string mapping defaults.
- GUI: root view shows file + folder(sub) rows in Files and Thumbnail;
  enter sub shows UP + file; breadcrumb Home returns; folderSize sort
  orders rows; toggle off flattens; counts on disk hub unchanged
  (synthetics never persisted — copy `.vha2` re-read has no `*FOLDER*`).
