# Context Menu and Multi-Select Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add Ctrl/Shift multi-select and a right-click context menu (favorite, stars, tags, rename, navigation, reveal, delete) that acts on the clicked item or the whole selection in the Dioxus desktop app.

**Architecture:** All UI work lands in `apps/vha-desktop/src/home.rs` (tile handlers, menu component near the existing color-picker popover, helpers beside `toggle_index_selection`) plus a new `app.css` section; delete reuses `vha_core::handlers::delete_media_file` one item at a time, and the new `file-deleted` handling lives in the `app.rs` event loop that already routes sink events.

**Tech Stack:** Rust, Dioxus 0.7.10 (desktop), plain CSS tokens, PowerShell gate scripts.

**Spec:** `docs/superpowers/specs/2026-12-15-context-menu-multiselect-design.md`

## Global Constraints

- Applies to `apps/vha-desktop` only; the Angular app in `src/` is untouched.
- No new dependencies; no CSS framework.
- Reuse existing mutation paths: `MetaMutation` (SetStars/SetYear/SetNotes/Rename...), `TagMutation` (`indices: Vec<usize>`), `set_stars(hub, index, stars)` and the existing play/reveal handlers. Do not copy their logic into the menu.
- The existing Ctrl+Shift+click pin-default-screen gesture must keep working.
- Stars use the existing 1.5-5.5 half-step scale (favorite = 5.5); no new scale.
- Delete marks the hub entry `deleted: true` (never splices `hub.images`), moves files to the trash, and warns about selected items hidden by filters.
- The menu closes on Esc and outside click; Esc must not leak to other views.
- Styling only through `app.css` classes and tokens (`.btn`, `.popover`, `.chip`, `--danger`, `--shadow-2`, `--r-md`).
- Keep behavior unchanged where the spec does not ask: no copy changes, no handler rewrites.
- stylelint is NOT part of verification.

## Review Focus

1. **Ctrl+Shift pin gesture regression** - thumbnail mode pins a default screen on Ctrl+Shift+click; a naive "ctrl first" branch loses it. Pinned by Task 1's explicit test step for the pin path.
2. **Trashing files the user cannot see** - selected items hidden by the current filter would be deleted silently. Pinned by Task 5's confirm-count helper test and Task 6's confirm text step.
3. **Star scale mismatch** - storing 5.0 lights only four stars and never counts as favorite (threshold is `> 1.5..5.5`). Pinned by Task 4's unit test against `heart_toggle_stars`.
4. **Index instability after delete** - splicing `hub.images` shifts every index-based state (selection, anchor, context target, details item). Pinned by Task 6's `mark_deleted` unit test.
5. **Esc leaking out of the menu** - the full view and details handlers also listen for keys. Pinned by Task 2's manual Esc check while the full view is open.

---

### Task 1: Selection gestures (Ctrl toggle, Shift range, batch ring visibility)

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (helper near `toggle_index_selection` ~872-885; tile/row click handlers ~4024-4200; tile class ~3994; tests in the `#[cfg(test)]` module)
- Modify: `apps/vha-desktop/assets/app.css` only if a new class is needed (expected: none)

**Interfaces:**
- Consumes: `toggle_index_selection(selection, index)` (exists), `tag_selection: Signal<HashSet<usize>>` (exists), `selected_hash: Signal<Option<String>>` (exists).
- Produces: `fn range_indices(anchor: usize, target: usize, visible: &[usize]) -> Vec<usize>` (pure; inclusive range in display order, works reversed) and `selection_anchor: Signal<Option<usize>>` used by later tasks.

- [ ] **Step 1: Write the failing test**

In the home.rs test module:

```rust
#[test]
fn range_indices_spans_visible_order_in_both_directions() {
    let visible = vec![10, 30, 20, 40];
    assert_eq!(range_indices(1, 3, &visible), vec![30, 20, 40]);
    assert_eq!(range_indices(3, 1, &visible), vec![30, 20, 40]);
    assert_eq!(range_indices(1, 1, &visible), vec![30]);
    assert!(range_indices(99, 1, &visible).is_empty()); // anchor not visible
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml range_indices`
Expected: FAIL - `range_indices` not defined.

- [ ] **Step 3: Implement `range_indices(anchor: usize, target: usize, visible: &[usize]) -> Vec<usize>`**

Return an empty vec when the anchor is not in `visible`; otherwise the inclusive slice between the two positions, normalized so target-before-anchor returns the same set in ascending display order.

- [ ] **Step 4: Wire the click handlers**

In the tile/row click path: `ctrl`(or `meta`) -> `toggle_index_selection`; `shift` -> extend `tag_selection` with `range_indices`; plain -> today's behavior and `selection_anchor.set(Some(item_index))`. Keep the existing Ctrl+Shift pin branch before the new selection branch (see Review Focus 1). Also set `selected_hash` to the clicked item on plain click (today's path) and on right-click (Task 2).

- [ ] **Step 5: Batch ring visibility**

Change the tile class condition at ~3994 from `batch_on && selection.contains(index)` to `selection.contains(index)` so Ctrl selections are visible outside batch mode (batch mode keeps its plain-click toggle).

- [ ] **Step 6: Run the tests**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml`
Expected: PASS, including the new test and the pre-existing pin-gesture tests.

- [ ] **Step 7: Manual check**

Run the app: Ctrl+click toggles two tiles (ring visible), Shift+click spans from the anchor, Ctrl+Shift+click still pins a default screen, plain click clears the set.

- [ ] **Step 8: Commit**

```bash
git add apps/vha-desktop/src/home.rs
git commit -m "feat(desktop-ui): ctrl/shift multi-select on grid tiles"
```

---

### Task 2: Context menu shell (state, positioning, Esc, keyboard open)

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (signals near `selected_hash` ~2716 and the color-picker popover ~4780-4840; row wrapper ~4024-4060)
- Modify: `apps/vha-desktop/assets/app.css` (new Context menu section)

**Interfaces:**
- Consumes: `tag_selection`, `selected_hash`, `full_path_for` (exists in home.rs).
- Produces: `#[derive(Clone, Copy)] struct ContextTarget { index: usize, x: f64, y: f64, from_keyboard: bool }`; `context_menu: Signal<Option<ContextTarget>>`; `fn clamp_menu_pos(x: f64, y: f64, win_w: f64, win_h: f64) -> (f64, f64)` (pure); CSS `.context-menu`, `.context-menu-item`, `.context-menu-item.is-danger`, `.context-menu-sep`, `.context-menu-header`, `.context-menu-stars`, `.context-menu-tags`.

- [ ] **Step 1: Write the failing clamp test**

```rust
#[test]
fn clamp_menu_pos_flips_near_edges() {
    assert_eq!(clamp_menu_pos(10.0, 10.0, 1000.0, 800.0), (10.0, 10.0));
    assert_eq!(clamp_menu_pos(990.0, 790.0, 1000.0, 800.0), (700.0, 380.0)); // 300x420 menu
    assert_eq!(clamp_menu_pos(-5.0, -5.0, 1000.0, 800.0), (0.0, 0.0));
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml clamp_menu_pos`
Expected: FAIL - not defined.

- [ ] **Step 3: Implement `clamp_menu_pos`**

Constants `MENU_W: f64 = 300.0`, `MENU_H: f64 = 420.0`; clamp x to `[0, win_w - MENU_W]` and y to `[0, win_h - MENU_H]`, never negative (guard small windows by `max(0.0)`).

- [ ] **Step 4: Add the CSS section**

`.context-menu` (fixed via inline left/top only, background `var(--surface)`, border `1px solid var(--border)`, radius `var(--r-md)`, shadow `var(--shadow-2)`, padding `var(--sp-1)`, min-width 240px, z-index above the popover), `.context-menu-item` (flex row, gap `var(--sp-2)`, padding `var(--sp-1) var(--sp-3)`, radius `var(--r-sm)`, cursor pointer, `:hover` `var(--surface-2)`, `[disabled]` opacity .5, cursor default), `.context-menu-item.is-danger` (`color: var(--danger)`), `.context-menu-sep` (1px `var(--border)`, margin `var(--sp-1) 0`), `.context-menu-header` (`var(--text-muted)`, `var(--fs-sm)`, padding), `.context-menu-stars` (5 icon buttons; `.is-lit` `var(--star)`), `.context-menu-tags` (wrap chips).

- [ ] **Step 5: Wire opening**

On the row wrapper `oncontextmenu`: `prevent_default`; if `!tag_selection.contains(index)` replace the selection with `{index}`; set `selected_hash` to the item hash; set `context_menu` to the clamped position. In the same handler add `onkeydown` for `Shift+F10` and the Menu key when the row is focused: open at the row's coordinates (`from_keyboard: true`).

- [ ] **Step 6: Render the shell**

After the color-picker popover, render when `context_menu` is `Some`: a transparent fixed backdrop (`position: fixed; inset: 0` via inline or a `.context-backdrop` class) whose click closes, then the `.context-menu` div at `left/top` (inline, clamped) containing only the header for now (`1件を対象` / `N件を対象`). Container gets `autofocus` and `onkeydown` for Esc that closes and calls `stop_propagation`.

- [ ] **Step 7: Run the tests**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml`
Expected: PASS.

- [ ] **Step 8: Manual check**

Right-click a tile: the menu opens at the cursor and closes on Esc and outside click. Open the full view first, open the menu, press Esc: only the menu closes (Review Focus 5).

- [ ] **Step 9: Commit**

```bash
git add apps/vha-desktop/src/home.rs apps/vha-desktop/assets/app.css
git commit -m "feat(desktop-ui): context menu shell with positioning and Esc"
```

---

### Task 3: Single-item menu actions

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (menu render from Task 2; reuse paths at ~1999, ~2152, ~2267, ~4431-4490, play/reveal handlers)

**Interfaces:**
- Consumes: `MetaMutation::SetStars { index, stars }`, `heart_toggle_stars(stars)`, `view_mode: Signal<ViewMode>`, `selected_hash`, the existing play/reveal handlers, `rename_wip: Signal<Option<(usize, String)>>`.
- Produces: the menu item rows 再生 / フルビューで開く / 詳細を開く / お気に入り切替 / 星評価 / 名前を変更… / エクスプローラーで表示.

- [ ] **Step 1: Add the items**

Each item is a `button { class: "context-menu-item", onclick: ... }`:
- 再生: the same call the tile double-click uses (open with the preferred/default player); for photos open the photo viewer.
- フルビューで開く: `view_mode.set(ViewMode::Full)` after selecting the item.
- 詳細を開く: `view_mode.set(ViewMode::Details)` after selecting it.
- お気に入り切替: `MetaMutation::SetStars { index, stars: heart_toggle_stars(current) }`; show ✓ when the item is favorite (reuse `file_row_is_favorite`-style check).
- 星評価: five buttons calling `SetStars` with the same values as the details-pane stars (1.5..5.5).
- 名前を変更…: select the item and set `rename_wip` to its current file name (the details pane's existing rename editor gets focus - if autofocus does not refire, focus it with `document::eval` on the element id).
- エクスプローラーで表示: the existing reveal handler.
Close the menu after every action except stars.

- [ ] **Step 2: Verify against the details pane**

Run the app: each menu action produces exactly the same result as doing it in the details pane (favorite, star N, rename, reveal, play).

- [ ] **Step 3: Run the tests**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml`
Expected: PASS.

- [ ] **Step 4: Commit**

```bash
git add apps/vha-desktop/src/home.rs
git commit -m "feat(desktop-ui): single-item context menu actions"
```

---

### Task 4: Tag section with tri-state list

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (menu render; helper near `toggle_index_selection`; tests)

**Interfaces:**
- Consumes: `TagMutation::{AddTag, RemoveTag}` with `indices: Vec<usize>` (existing), the selection's per-item manual tags.
- Produces:
  `#[derive(PartialEq)] enum TagState { Checked, Mixed, Unchecked }` and
  `fn tag_state(per_item_tags: &[Vec<String>], tag: &str) -> TagState`.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn tag_state_checked_mixed_unchecked() {
    let a = vec![vec!["x".to_string(), "y".to_string()]];
    let b = vec![vec!["x".to_string()], vec!["x".to_string(), "z".to_string()]];
    assert_eq!(tag_state(&a, "x"), TagState::Checked);
    assert_eq!(tag_state(&a, "q"), TagState::Unchecked);
    assert_eq!(tag_state(&b, "z"), TagState::Mixed);
    assert_eq!(tag_state(&b, "x"), TagState::Checked);
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml tag_state`
Expected: FAIL - not defined.

- [ ] **Step 3: Implement `tag_state`**

Present in every item -> Checked; in some -> Mixed; in none -> Unchecked.

- [ ] **Step 4: Render and wire the section**

Below the stars: the union of the selection's manual tags as `.chip-tag` buttons showing checked/mixed marks; click a Checked tag -> `RemoveTag` for every selected index that has it; click Mixed/Unchecked -> `AddTag` for all indices. Under them a `.field` input with Enter -> `AddTag` for all selected indices (trim, ignore empty, clear on submit).

- [ ] **Step 5: Run the tests**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml`
Expected: PASS.

- [ ] **Step 6: Manual check**

Select two tiles, open the menu, add a tag to both, remove it from one via its chip in the details pane, reopen: the chip shows the mixed state; clicking it applies to both.

- [ ] **Step 7: Commit**

```bash
git add apps/vha-desktop/src/home.rs apps/vha-desktop/assets/app.css
git commit -m "feat(desktop-ui): tri-state tag section in the context menu"
```

---

### Task 5: Bulk resolution and per-item gating

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (menu header and items; helpers; tests)

**Interfaces:**
- Consumes: `tag_selection`, `context_menu`.
- Produces: `fn menu_targets(target: usize, selection: &HashSet<usize>) -> Vec<usize>` (sorted; the target alone when it is not in the selection) and `fn favorite_next(all_favorite: bool) -> f64` (`0.5` when all favorite, else `5.5`).

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn menu_targets_uses_the_selection_when_target_is_inside() {
    let sel: std::collections::HashSet<usize> = [2, 0, 5].into();
    assert_eq!(menu_targets(2, &sel), vec![0, 2, 5]);
    assert_eq!(menu_targets(7, &sel), vec![7]);
    assert_eq!(favorite_next(true), 0.5);
    assert_eq!(favorite_next(false), 5.5);
}
```

- [ ] **Step 2: Run them to verify they fail**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml menu_targets`
Expected: FAIL.

- [ ] **Step 3: Implement both helpers**

- [ ] **Step 4: Use them in the menu**

Favorite and stars apply `favorite_next` / the chosen star to every `menu_targets` index. Header shows `N件を対象` when N > 1. Disable 名前を変更… when N > 1.

- [ ] **Step 5: Run the tests**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml`
Expected: PASS.

- [ ] **Step 6: Commit**

```bash
git add apps/vha-desktop/src/home.rs
git commit -m "feat(desktop-ui): bulk resolution for context menu actions"
```

---

### Task 6: Delete with confirmation and `file-deleted` handling

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (confirm state + dialog render; menu danger item; helper next to `set_stars` ~336)
- Modify: `apps/vha-desktop/src/app.rs` (event routing: where `file-deleted` arrives)
- Test: home.rs test module

**Interfaces:**
- Consumes: `vha_core::handlers::delete_media_file(sink, vec![base_path, item, Value::Bool(false)])` (exists), `full_path_for` (exists), `map_images` filtering of `deleted: true` (exists).
- Produces: `pub(crate) fn mark_deleted(hub: &mut Value, image_index: usize) -> bool` and `delete_confirm: Signal<Option<Vec<usize>>>`.

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn mark_deleted_flags_without_shifting_indices() {
    let mut hub = serde_json::json!({ "images": [ {"fileName": "a.mp4"}, {"fileName": "b.mp4"} ] });
    assert!(mark_deleted(&mut hub, 1));
    assert_eq!(hub["images"][0]["fileName"], "a.mp4"); // index 0 unchanged
    assert_eq!(hub["images"][1]["deleted"], true);
    assert!(!mark_deleted(&mut hub, 9)); // out of range
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml mark_deleted`
Expected: FAIL.

- [ ] **Step 3: Implement `mark_deleted`**

Follow the `set_stars` shape: mutate the item object, insert `deleted: true`, return whether the index existed.

- [ ] **Step 4: Menu item and confirmation**

The danger item 削除 opens `delete_confirm` with the target indices and renders a small modal: title `動画を削除`, body `N件の動画をゴミ箱へ移動しますか？` plus, when some selected items are hidden by the current filter, `（うちM件は現在のフィルターで非表示）`, file name when N == 1, and キャンセル / 削除 buttons.

- [ ] **Step 5: Perform the delete**

On confirm: for each index, read the item from `hub_object.images[index]`, compute `base_path` from `inputDirs[inputSource].path` (the same way `full_path_for` does), and call `delete_media_file` with `(&sink, vec![...])`. On a handler error, keep the item and write the error into the status note. Clear the selection and close both dialogs.

- [ ] **Step 6: Handle `file-deleted` in app.rs**

Where sink events are routed, on `file-deleted` with the item: find its index in `hub_object.images` by `fileName`/`partialPath`, call `mark_deleted`, drop it from `tag_selection`, and save the hub object through the existing save path. (The event carries the item; the index lookup keeps the app aligned with core.)

- [ ] **Step 7: Run the tests**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml`
Expected: PASS.

- [ ] **Step 8: Manual check on a copied hub**

Open a hub copy, delete one video (it disappears from the grid, the file is in the recycle bin), delete two selected of which one is filtered out (the confirm warns about the hidden one).

- [ ] **Step 9: Commit**

```bash
git add apps/vha-desktop/src/home.rs apps/vha-desktop/src/app.rs
git commit -m "feat(desktop-ui): delete from the context menu with confirmation"
```

---

### Task 7: Gate script and screenshots

**Files:**
- Create: `apps/vha-desktop/gate-regression/task22-context-menu.ps1`

**Interfaces:**
- Consumes: the built exe at `apps/vha-desktop/target/debug/vha-desktop.exe`, a hub copy (follow the pattern of `task17-metadata.ps1`), UIA helpers copied from an existing gate (do not invent new ones).

- [ ] **Step 1: Write the gate**

Follow `task17-metadata.ps1`'s skeleton: copy a hub, launch the exe, open the hub, then:
1. Right-click a tile -> assert the menu appears (find the 削除 text).
2. Toggle favorite -> assert the heart state changed.
3. Ctrl+click two tiles, right-click -> assert the header contains 2件.
4. Add a tag -> assert both items' tags changed in the hub JSON.
5. Open delete, press キャンセル -> assert the file still exists.
6. Delete one item -> assert the file is gone (or in the recycle bin) and the grid count dropped.
Capture light and dark screenshots into `gate-regression/ui-redesign/` (`task22-menu-light.png`, `task22-menu-dark.png`).

- [ ] **Step 2: Run it**

Run: `cargo build --manifest-path apps/vha-desktop/Cargo.toml` then `pwsh -File apps/vha-desktop/gate-regression/task22-context-menu.ps1`
Expected: PASS (`SUMMARY pass=True`).

- [ ] **Step 3: Cross-check the existing gates**

Run: `pwsh -File apps/vha-desktop/gate-regression/task10-persons.ps1`
Expected: same baseline status as before this branch (no new failures).

- [ ] **Step 4: Commit**

```bash
git add apps/vha-desktop/gate-regression/task22-context-menu.ps1 apps/vha-desktop/gate-regression/ui-redesign/task22-menu-light.png apps/vha-desktop/gate-regression/ui-redesign/task22-menu-dark.png
git commit -m "test(desktop): context menu gate and screenshots"
```
