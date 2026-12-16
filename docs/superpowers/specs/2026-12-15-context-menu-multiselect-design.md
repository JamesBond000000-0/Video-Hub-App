# Context Menu and Multi-Select (Dioxus Desktop) Design

Date: 2026-12-15
Branch: stacked on `ui-redesign` (the redesign branch is complete but unmerged)
Applies to: `apps/vha-desktop` only.

## Intent

Grid tiles currently have no right-click menu, and multi-select exists only
behind the batch-mode button. Add the standard selection gestures
(Ctrl+click to toggle, Shift+click for a range - the batch-mode button
stays) and a right-click context menu that acts on the clicked item, or on
the whole selection when several items are selected, so a user can
favorite, rate, tag or delete a group in one go.

## Goals

- `Ctrl+click` toggles a tile in the selection set; `Shift+click` extends a
  range from the anchor; plain click keeps today's behavior (single select,
  or toggle while batch mode is ON). The batch-mode button is kept.
- Right-click on a grid tile or file row opens an in-app context menu at the
  cursor (see contents below).
- Multi-target actions: when more than one item is selected, the menu shows
  a "N件を対象" header and applies favorite / star / tag / delete to all of
  them. Rename, notes and year are per-item and are disabled in that case.
- Menu contents:
  - 再生, フルビューで開く, 詳細を開く
  - ─ separator
  - お気に入り切替 (check state)
  - 星評価（既存の 1.5〜5.5 ハーフステップスケールを再利用。5.5 = お気に入り）
  - タグを追加… (inline tag list with toggle + new-tag input)
  - 名前を変更…
  - ─ separator
  - エクスプローラーで表示
  - ─ separator
  - 削除 (danger; moves to the trash after confirmation)
- Menu closes on Esc or an outside click, and flips position near screen
  edges.
- The keyboard route `Shift+F10` / the Menu key on a focused tile opens the
  same menu at the tile.

## Non-goals

- No menu on the filmstrip, full view or details rows in this pass (the
  same component can be attached there later).
- No permanent-delete UI (the trash path only; core's `dangerous` flag is
  not exposed).
- No submenu framework; the tag list is a flat section inside the menu.
- No removal or redesign of batch mode.
- No drag-select or rubber-band selection.

## Anti-goals

- A menu that drifts from the real actions: every item must call the same
  mutation path the details pane uses, not a copy of the logic.
- Breaking Esc handling elsewhere (full view, details, dialogs) by adding a
  global key listener.
- Deleting files without a confirmation that names the count.

## Constraints

- Reuse existing mutation paths: the favorite toggle, index-based tag
  mutations (`TagMutation` takes `indices: Vec<usize>`), star/year/notes
  metadata updates, and `vha_core::handlers::delete_media_file` (one item
  per call, trash by default, emits `file-deleted`).
- The app does not handle `file-deleted` today (grep: no matches), and there
  is no generic confirm dialog. Both are part of this work.
- Selection is hub-index based and shared with batch mode (one source of
  truth), so the two entry points compose.
- Esc is already meaningful in other views; the menu's handler must only
  act while the menu is open and must stop propagation there.
- All styling uses the existing token classes (`.btn`, `.popover`, `.chip`,
  `--danger`, `--shadow-1` / `--shadow-2`, `--r-md`).

## Approaches considered

- **A. In-webview menu component (chosen).** A Dioxus component rendered at
  the HomeView root, positioned fixed at the cursor, styled with the design
  tokens. Full control of content (stars, tag list, header), testable with
  the existing UIA gates.
- **B. Native OS menu (muda/rfd).** Native feel and keyboard behavior for
  free, but no custom content (stars, tag list), no token styling, extra
  platform code and a new dependency. Rejected.
- **C. HTML `<dialog>`.** Overkill for a small anchored popover and gives
  modal semantics the menu does not need. Rejected.

## Design

### State

```
struct ContextTarget { index: usize, x: f64, y: f64, from_keyboard: bool }
context_menu: Signal<Option<ContextTarget>>
selection:    HashSet<usize>   // existing batch selection, shared
anchor:       Option<usize>    // last plain/ctrl click, for Shift ranges
```

- Tile `oncontextmenu`: `prevent_default`; if the tile is not in the
  selection, replace the selection with it; set the target.
- Tile click: if `ctrl` (or `meta`) -> `toggle_index_selection`; else if
  `shift` -> range from anchor through the clicked index (adds to the set);
  else existing behavior (single select / batch toggle), anchor = index.
- The menu backdrop is a transparent fixed layer; click closes. The menu
  container gets `autofocus` and `onkeydown` for Esc (stop propagation).

### Positioning

Fixed at `(x, y)`, clamped with conservative constants (`max-width 300px`,
`max-height 420px`) against the window size; flip left/up when overflowing.
No measurement round-trip in v1.

### Bulk semantics

- Favorite: if every selected item is already favorite, turn all off;
  otherwise turn all on.
- Stars: clicking N sets all selected items to N.
- Tags: the menu lists the union of the selection's manual tags, each with
  a checked / mixed / unchecked state. Clicking a checked tag removes it
  from every selected item that has it; clicking an unchecked or mixed tag
  adds it to every selected item. The input adds a new tag to all.
- Rename / notes / year: hidden-disabled when the selection size is > 1.
- Delete: a confirm dialog "N件の動画をゴミ箱へ移動しますか？" (N = 1 uses the
  file name). On confirm, loop `delete_media_file` per selected index; the
  new `file-deleted` sink handler removes each from the hub object and
  clears it from the selection.

### Interaction details

- Right-click while the filmstrip hover-scrub is active: the menu wins; the
  tile's context target is set from the row wrapper.
- After any action, the menu closes except for the tag list and stars
  (which stay open for repeated edits).
- The menu is re-rendered from the current hub object, so it reflects
  changes immediately.

### CSS

New section in `app.css`: `.context-menu` (surface, border, `--r-md`,
`--shadow-2`, padding `--sp-1`, min-width 240px), `.context-menu-item`
(flex row, gap, padding, hover `--surface-2`, `[disabled]` opacity),
`.context-menu-item.is-danger` (`--danger`), `.context-menu-sep`,
`.context-menu-header` (muted, `--fs-sm`), `.context-menu-stars` (5 buttons
with `--star` when lit), `.context-menu-tags` (wrap chips).

### Gates and tests

- Unit tests for the pure helpers: shift-range computation, favorite
  resolution (mixed -> all on), and tag add/remove index filtering.
- Gate: a new `task22-context-menu.ps1` following the existing gate
  conventions (hub copy, right-click a tile, assert the menu appears, toggle
  favorite, add a tag to 2 selected tiles, cancel a delete, confirm a
  delete on a copy). Screenshots light+dark into `ui-redesign/`.
- Existing `task10-persons.ps1` (uses batch mode) must keep working.

## Slices

1. **Selection gestures** - Ctrl/Shift click + anchor + unit tests;
   batch-mode interplay.
2. **Menu shell** - state, backdrop, positioning/clamping, Esc, keyboard
   open, empty menu with the header.
3. **Single-item actions** - play / full / details / favorite / stars /
   rename / reveal, wired to the existing paths.
4. **Tag section** - list with tri-state, toggle, add input.
5. **Bulk actions** - resolution helpers + apply across selection.
6. **Delete** - confirm dialog, core loop, `file-deleted` handling.
7. **Gate + screenshots** - `task22-context-menu.ps1`, light/dark captures,
   final pass over task10.

## Decisions from the builder check (controller rulings)

1. **Selection model.** The two existing sets stay distinct:
   `tag_selection` (hub indices, drives bulk actions and the batch ring)
   and `selected_hash` (drives the details pane and per-item editors).
   Right-click also sets `selected_hash` to the context item, so per-item
   entries always target what the menu was opened on. Ctrl/Shift clicks
   update `tag_selection`; a plain click clears it (today's behavior).
   Tiles show the batch ring whenever `tag_selection` contains the index
   (not only while batch mode is ON); batch mode keeps its plain-click
   toggle behavior.
2. **Delete.** Mark the hub entry `deleted: true` (the existing model;
   `map_images` filters it and `hub::save` drops it from disk) instead of
   splicing `hub.images`, so indices stay stable. Save the hub object.
   When the trash call fails, keep the item and surface the error in the
   status bar. The confirm dialog shows the count and warns about items
   hidden by the current filters: "N件（うちM件は現在のフィルターで非表示）".
3. **Stars.** Reuse the existing half-step scale (1.5-5.5; favorite =
   5.5). Clicking star N in the menu applies exactly the value the details
   pane's star N applies. No new 1-5 scale.
4. **Ctrl+Shift+click.** The existing pin-default-screen gesture keeps its
   precedence in thumbnail mode. Selection therefore uses Ctrl+click
   (without Shift) to toggle and Shift+click for the range - the
   implementer must not regress the pin gesture or its tests.
5. **Shift range** spans the visible display order, not raw hub indices.
   Bulk actions and delete apply to the whole selection; the confirmation
   names how many selected items are currently hidden.
6. **Navigation entries.** フルビューで開く switches to Full view mode and
   selects the item; 詳細を開く switches to Details view mode and selects
   it; both act on the clicked item and leave the selection intact. 再生 on
   a photo opens the photo viewer instead of an external player. With a
   multi-selection these three act on the clicked item only.
7. **No notes/year entries in v1.** 名前を変更… selects the item and
   focuses the existing details-pane rename editor - no new modal.

## What is left to the builder

- Exact clamping constants and menu dimensions (refine against screenshots).
- The precise favorite/star mutation call sites (they are the same ones the
  details pane uses - find them in home.rs).
- Whether the tag section reuses `submit_tag_input` or calls the mutation
  path directly.
- The confirm dialog's shape (reuse the error-dialog pattern or a dedicated
  small modal).
