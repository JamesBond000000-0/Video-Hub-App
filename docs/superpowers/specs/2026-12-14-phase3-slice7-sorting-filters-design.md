# Phase 3 Slice 7 — Sorting & Filter Pipes Parity (Dioxus Desktop) Design

Date: 2026-12-14
Branch: `dioxus-migration-wip`
Spec basis: `docs/HANDOVER.md` Phase 3 order item 4 (first sub-slice, user-approved order A).

## Intent

Angular's home gallery is a 35-stage pipe chain ending in sorting. The Dioxus
shell today: search substring + person filter + tag filters, hub order, no
sorting. This slice ports the chain's **pure predicates and sort modes**
(folder/file/notes token sets, favorites/playlist-only, hide-offline,
magic/regex/fuzzy/startsWith searches, duplicate finders, six range filters)
plus the settings toggles and minimal UI controls. Folder-view synthetics,
the word-frequency side effect, similarity reorder, and the playlist
side-effect array belong to the folder-view slice and are out of scope here.

## Approaches within the slice (settled calls)

- **Range filters are numeric min/max inputs, not sliders/histograms.**
  Angular's slider+histogram components are the large part of this feature;
  bounds semantics (strict inequalities, init from data min/max) are kept,
  presentation is simplified. Recorded deviation.
- **Fuzzy search uses the `fuzzy-matcher` crate** (Skim V2) instead of
  porting Fuse.js: cleanName only, active at query length ≥ 3, threshold
  approximated by matcher score > 0, results in score order, sorting skipped
  while active (Angular interplay). Recorded deviation; `fuzzy` toggle
  defaults true but the input only engages at len ≥ 3.
- **Regex search adds the `regex` crate** to the desktop app (first new
  dependency of the slice): `fileName` only, case-insensitive, invalid
  pattern matches all + error note (Angular quirk preserved).
- **Magic search replaces the main search field's semantics while its
  toggle is on** (Angular has a separate input; the shell has one search
  box): fields become partialPath + fileName + manual tags + person display
  names, no cleanName. Toggle off restores current behavior.
- **Random sort** shuffles when the mode is (re)selected using a
  time-nanos-seeded LCG shuffle (no `rand` crate); re-selecting reshuffles.
- **`folderSize` sort mode is deferred** to the folder-view slice (it
  compares synthetic folder counts; meaningless without synthetics).
  The dropdown simply omits it until then.
- **Hide-offline** derives the connected set at hub open via core
  `hub::connected_sources` (verify signature; shell-side wiring only).
  Folder-view slice will revisit live reconnection.

## Goals

1. **GridItem extensions:** `birthtime, mtime, fps, playlist: Option<f64>,
   year: Option<i64>, res_bucket: f64, notes: String` mapped from hub JSON
   (all already present in the loaded hub object; mapping-only change).
2. **Sort modes:** all Angular modes except folderSize — `default`
   (hub order), alphabetical asc/desc (fileName lowercase),
   alphabetical2 (natural digit-chunk order), aspectRatio, created
   (birthtime), fps, hash (only meaningful with duplicate modes — kept for
   parity), lastPlayed, modified (mtime), playlist (timestamp presence/
   value), size, star (0.5 ⇒ 0 asc / ∞ desc), tags (count), time
   (duration), timesPlayed, year (missing ⇒ 0 asc / ∞ desc), random.
   Persisted in `appState.currentSort`. Sorting skipped when any duplicate
   toggle is on or fuzzy is active (len ≥ 3), per Angular. The sort control
   is disabled while any duplicate mode is on.
3. **Token-set filters:** folder/file/notes sets (union/intersection/
   exclusion modes per `filters.ts` order), applied with Angular
   `fileSearchPipe` semantics incl. the leading-`/` partialPath prefix
   shortcut. Reuse the slice-3 `TagFilterRow` pattern generalized to token
   sets; toggles `folderUnion` (F), `folderIntersection` (T), `folderExclusion`
   (F), `fileUnion` (F), `fileIntersection` (T), `exclude` (F — file
   exclusion), `videoNotes` (T? verify default in settings-buttons) —
   defaults copied from `settings-buttons.ts` at implementation time.
   Toggle-off clears the set (same rule as tag filters).
4. **Only-views:** `showOnlyFavorites` (stars == 5.5), `showOnlyPlaylist`
   (playlist present) — pipe stages 1–2.
5. **Hide-offline** (`hideOffline` toggle, default false).
6. **Search variants:** magic (toggle-gated field switch), regex (own
   input, toggle-gated), fuzzy (own input, toggle-gated), startsWith
   (own input, toggle-gated; needle case quirk preserved: words lowercased,
   needle raw).
7. **Duplicate finders:** `duplicateLength` (|Δduration| < 1), 
   `duplicateSize` (|ΔfileSize| < 500), `duplicateHash` (equal hash),
   each keeping adjacent near-duplicates after sorting by that feature.
8. **Range filters:** duration/size/timesPlayed/year/resolution/star with
   strict-bound semantics (timesPlayed right bound +1 per pipe), bounds
   initialized from hub data (max / max+3 / min−1..max / 0..4 / 0..6 per
   Angular), numeric min/max inputs. Toggles default false.
9. **Count display:** filtered item count in the toolbar (the `countPipe`
   side effect, pre-folder-collapse count since folder view is next slice).
10. **Settings toggles** for all of the above (buttonSettings keys with
    Angular defaults), grouped in a Filters section; `sortOrder` master
    toggle gates the sort dropdown visibility; `sortOption*` keys gate
    individual dropdown entries (default + random always present).
11. **`clearAllFilters` extended** to reset the new sets/inputs/bounds and
    only-views toggles' runtime state (Angular `clearAllFilters` parity);
    the Ctrl+0 shortcut from slice 6 inherits this automatically.

## Non-goals

- Folder synthetics / folderView pipe and breadcrumbs (next slice) —
  including folderSize sort and the word-frequency side effect.
- Similarity reorder, playlist side-effect array.
- Slider/histogram UI for range filters (numeric inputs instead).
- Any core change (connected_sources is an existing core helper).

## Constraints

- Dioxus 0.7.10 fixed; fork untouched; zero `crates/vha-core` changes.
- New desktop dependencies allowed: `regex`, `fuzzy-matcher` (pin major
  versions current at implementation; keep the standalone workspace lockfile
  coherent).
- Baselines: desktop 190 passed; root workspace 65 passed / 2 ignored;
  exactly 2 baseline warnings.
- GUI verification on copies only (designated 2 videos; subfolder fixture
  `root/A.mp4 + sub/B.mp4` optional for folder-filter checks; original SHA
  guards per precedent). Never scan `Downloads\aniota`.
- Disk check before builds; mandated `-c` commit identity; no
  package-wide `cargo fmt`.

## Verification shape

- Unit tests: each predicate (truth tables incl. `/`-prefix shortcut,
  toggle-off-clears-set is UI-level, bounds strictness, duplicate adjacency),
  each sort mode (incl. star/year sentinel rules, natural-order chunks,
  random determinism under seed), GridItem field mapping.
- GUI: scripted checks on a 2-video hub — sort by size descending reverses
  grid order; folder token filter `/sub` narrows; favorites-only hides all
  (stars 0.5); regex `comethru` matches 1; fuzzy `jrmy` gets ≥1 result;
  duplicate-hash off (no dup hashes); count text matches grid; settings
  toggles persist to the settings COPY.
