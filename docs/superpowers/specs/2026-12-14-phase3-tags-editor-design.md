# Phase 3 Slice 3 — Tags Editor (Dioxus Desktop) Design

Date: 2026-12-14
Branch: `dioxus-migration-wip`
Spec basis: `docs/superpowers/specs/2026-12-13-dioxus-desktop-migration-design.md` §7 item 3,
`docs/HANDOVER.md` Phase 3 order item 3.

## Intent

Tags are a frontend concept: vha-core has no tag handlers and treats `images[].tags`,
`tagColors`, `addTags`, `removeTags` as opaque JSON that round-trips through
`hub::save` (`prepare_for_save` strips only the seven TEMPORARY_IMAGE_FIELDS,
including `selected`). The Angular app owns all tag logic in the renderer.
The Dioxus desktop currently only renders tags read-only in the details pane.

This slice ports the **core** tag workflow (user-approved scope B): editing tags
in the details pane, tag chips, the three tag filters, batch tagging, the tag
color picker, and the related settings toggles. The word-cloud modal, the
draggable tag tray, and `addTags`/`removeTags` management stay for the next
slice.

## Approaches considered

- **A — Full port (word cloud + tray + filters + batch + colors).** Largest;
  the word cloud needs a frequency worker-equivalent and virtualization.
  Deferred by the user in favor of B.
- **B — Core (chosen):** details-pane editing + chips, three filters, batch
  mode, color picker, settings toggles. Daily tag work is complete; the word
  cloud can land independently later.
- **C — Minimal:** edit + simple filter. Rejected: batch tagging and colors
  are cheap once the chip/selection model exists.

Sub-choices (builder calls, recorded):

- **Batch selection is shell memory, not hub data.** Angular toggles
  `images[].selected`, but core strips `selected` on save, so it can never
  persist. The Dioxus shell keeps `selection: Signal<HashSet<usize>>`
  (indices into the current images array) instead of writing hub fields.
- **Color changes are persisted.** Angular fails to mark the hub dirty on a
  color-only edit (known behavior, not intended); the port saves
  `tagColors` immediately through the existing `save_hub_object` path.
- **Chips include auto tags, the word cloud does not.** When
  `autoFileTags`/`autoFolderTags` are on, the chip row shows derived file
  tags (word split of `cleanName` per `/[\p{L}\d]+/u`, min length 3) and
  folder tags (`partialPath` split on `/`), matching `tag-display.pipe.ts`.
  Frequency analysis and the 1-/2-word cloud remain next-slice.
- **Batch gestures (tray is out of scope):** while batch mode is on,
  clicking a chip in the details pane adds that tag to every selected item;
  Alt+click removes it from every selected item; submitting the add-tag
  input adds to all selected. Grid item click toggles selection instead of
  opening the video.
- **Right-click opens the color picker** for manual-tag chips (Angular
  parity). The picker is a small inline popover with Angular's exact 3×3
  palette (`#FFADAD #FFD6A5 #FDFFB6 #CAFFBF #9BF6FF #A0C4FF #BDB2FF #FFC6FF #FFFFFF`)
  and a Reset-to-default action. Correction from builder check: slice 2
  proved Ctrl/Meta modifiers at card level, NOT right-click; `oncontextmenu`
  is probed early in the plan, with the pre-decided fallback of a small
  palette button on the chip (recorded in the report if used).
- **Selection identity is `GridItem.index`** (position in the hub `images`
  array, gaps included), never filtered/rendered position. Selection lives
  in an App-owned Signal cleared in the same arm as the person filter;
  batch mode state clears with it. "Select all visible" means all
  *filtered* items. Grid click in batch mode also sets the details item;
  double-click-open is suppressed in batch mode; chip `×` stops propagation.
  Batch chip/input gestures apply to the selection; `×` removes from the
  displayed item only; Alt+click chip removes from all selected.
- **`manualTags` gates all three surfaces** (Angular parity): hides manual
  chips, hides the add-tag input, and removes manual tags from the filter
  matching set.
- **Chip derivation follows `tag-display.pipe.ts` verbatim:** manual tags
  sorted; then auto-file tokens (from `cleanName`, lowercased, min 3 chars,
  deduped case-sensitively across sources); then folder segments
  (`partialPath` with its first `.` stripped, split on `/`, min 3 chars).
  `sortAutoTags` ordering stays out of scope. Object-form tags
  (`{name}`/`{tag}`) are normalized to plain strings on first mutation.

## Goals

1. **Details-pane tag editor** (`home.rs`): chips colored by source —
   manual `#f5f5f5` default (or `tagColors[tag]`), auto-file `#a8bffb`,
   auto-folder `#fec02f`, with Angular's luminance text-contrast rule; an
   add-tag input (Enter adds, Esc clears, Tab submits the typeahead
   suggestion, duplicate rejected with a short note), and a per-chip `×`
   remove button on manual chips only. Tag edits persist immediately via the
   existing `save_hub_object` snapshot helper through an App-owned mutation
   callback (the `on_open` precedent: optimistic UI, one save per gesture,
   error dialog + status note on failure, snapshot keeps dirty for
   close-retry).
2. **Chip click semantics (Angular parity):** plain click auto-enables the
   interaction filter toggle (persisted to settings.json immediately through
   the existing save-on-change path), then adds the tag; Shift+click does
   the same for exclusion. Batch mode takes precedence over both (see
   Goal 4). Sets render as clearable filter chips in the toolbar. Filters
   apply AND-ed with the existing search and person filters.
3. **Three tag filters:** union (include any), intersection (include all),
   exclusion (have none), each a set of exact tag strings. Matching is
   **exact-token membership over the displayed chip set** (manual tags when
   `manualTags` on + auto-file tokens when `autoFileTags` on + folder tokens
   when `autoFolderTags` on) — a recorded simplification of Angular's
   substring pipe. Each filter also gets a simple typed input (shown while
   its toggle is on): Enter adds, Backspace pops the last token, chips
   remove individually. Toggling a filter **off clears its set** (Angular
   parity); chip clicks auto-enable as in Goal 2. Overlapping sets
   (same tag in intersection + exclusion) are allowed.
4. **Batch mode:** toolbar toggle; grid clicks select/deselect; a bar shows
   `{n} selected`, Select-all-visible and Clear; chip clicks (and the add
   input) apply to the selection as in sub-choices; exiting batch mode clears
   the selection.
5. **Tag color picker** per sub-choices, writing `tagColors.<tag>` (hub
   object, saved immediately).
6. **Settings toggles** (`settings.rs`): `buttonSettings.manualTags`
   (manual chips + editor + filter-source visibility, Angular parity),
   `autoFileTags`, `autoFolderTags` (chip auto tags and filter sources),
   `tagUnion`, `tagIntersection`, `tagExclusion` (typed-input row visibility
   and set clearing on toggle-off; chip auto-enable writes these too). Defaults exactly as `settings-buttons.ts` (`manualTags` true,
   `autoFileTags` true, `autoFolderTags` false, three filters false). All
   written through the existing settings.json save-on-change path.
7. **Search includes tags** in `matches_search` (Angular `magic-search.pipe.ts`
   searches tags), so the search box finds tagged items.

## Non-goals

- Word-cloud modal (`tags.component`), the draggable tag tray, and
  `addTags`/`removeTags` editing (next slice).
- `sortTagsByFrequency`, 2-word auto tags, and the Web-Worker frequency
  service.
- Playlist tags, per-tag color in the word cloud, drag-and-drop of chips.
- Changing any core handler, payload, or on-disk format: tags ride the
  existing whole-hub save path only.

## Constraints (binding)

- Dioxus **0.7.10** fixed; `third_party/dioxus-desktop` untouched.
- No changes to `crates/vha-core` (verified: nothing tag-related exists there).
- Test videos: only the designated 2 copies. The `visual-check2` original is
  read-only (hub SHA `2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`,
  settings SHA `49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F`);
  GUI verification uses fresh copies whose `inputDirs` is rewritten to
  `dioxus-spike-videos` before opening. Never scan `Downloads\aniota`.
- Test baselines: root `cargo test --workspace` 65 passed / 2 ignored;
  desktop `cargo test --manifest-path apps/vha-desktop/Cargo.toml` 96 passed.
  Exactly the 2 baseline warnings.
- Disk check before builds; commits via
  `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com"`.

## Verification shape (detail in the plan)

- Unit tests: tag-set filter predicate (union/intersection/exclusion, toggle
  off keeps set but not applied, empty semantics), auto-tag extraction
  (file word split min length 3, folder split), chip color resolution,
  add-tag validation (duplicate/empty/trim), selection mutation (add/remove
  across selection), search-includes-tags.
- Suites stay green (baselines above; growth only by intended additions).
- GUI (copies only): open rewritten fixture copy → add tag to the image →
  chip appears with color after picker → filter intersection narrows to 0
  when non-matching, exclusion hides, union shows → batch mode select the
  image, add tag via chip, verify both tags on disk → remove via Alt-click →
  close app and re-read copy `.vha2` on disk to confirm tags/tagColors
  persisted → original SHA unchanged.

## What existing code this touches (preview)

- `apps/vha-desktop/src/home.rs` — chip row, add input, filter chips, batch
  bar, selection Signal, search-includes-tags.
- `apps/vha-desktop/src/app.rs` — tag filter Signals, selection Signal,
  threading to Home/Settings, save calls through the existing snapshot.
- `apps/vha-desktop/src/settings.rs` — six tag toggles.
- No core, protocol, or fork changes.

## Builder-check amendments (2026-12-14, user-approved)

User decisions: (T1) Angular-parity filter toggles — chip click auto-enables
(persisted immediately), toggle-off clears the set; (T2) simple typed inputs
for all three filters are in scope; (T3) exact-token matching over the
displayed chip set (recorded simplification of Angular's substring pipe);
(T4, controller-settled) `manualTags` gates chips, editor, and filter
source. The doc's earlier "kept-but-inactive" toggle semantics and "white
when absent" color were incorrect and are superseded above.

Settled implementation details:

- Auto-tag word split is hand-rolled (no regex crate in the desktop
  workspace): `char::is_alphabetic() || is_ascii_digit()`, min length 3
  **chars**; ASCII + Japanese cases tested. The slight widening vs JS
  `\d`/`\p{L}` is recorded.
- Tag identity is exact-case everywhere (dedupe, `tagColors` keys,
  typeahead prefix, filter sets). Trim-only on entry; internal spaces
  allowed. Typeahead: most-frequent case-sensitive prefix over all manual
  tags in the hub (first-seen tiebreak, recomputed per keystroke); Tab
  submits it immediately (Angular), suggestion rendered as adjacent text.
- Removing the last tag leaves `tags: []`; resetting the last color deletes
  the key leaving `tagColors: {}` (object created on demand). No-op color
  reset skips the save. Batch gestures save once after mutating all
  selected items.
- Mutation plumbing is App-owned (validate + mutate hub object + Signal +
  `save_hub_object`, error dialog + status note on failure — the
  `on_open` precedent). Selection/batch/filter Signals are App-owned and
  cleared in the `final-object-returning` arm (recorded deviation: Angular
  keeps tag filters across hub open; Dioxus clears them like the person
  filter).
- Search-in-tags matches any manual tag as a case-insensitive substring
  (recorded simplification of Angular's comma-joined form).
