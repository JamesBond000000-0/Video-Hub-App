# Delete Options Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let users choose between removing videos from the hub only or also moving original files to the trash, for single and multi-selection deletes.

**Architecture:** Add a `RemoveFromHub` metadata mutation that marks hub entries deleted and saves once through the existing App mutation path. Replace the delete dialog's single confirm button with explicit hub-only and file-delete actions, keep the existing core trash loop for file deletion, and add a batch-mode delete button that opens the same dialog.

**Tech Stack:** Rust, Dioxus 0.7 desktop, serde_json, vha-core trash handler.

**Spec:** `docs/superpowers/specs/2026-12-25-delete-options-design.md`

## Global Constraints

- Original-file deletion uses OS trash only; no permanent-delete option.
- Failed trash keeps items in the hub and selection and reports an error.
- Dialog keeps `role="dialog"`, `aria-modal="true"`, Escape close, `FocusTrap`, and an `aria-describedby` hint.
- Japanese and English i18n keys stay identical; button labels are verb-first.
- Desktop tests: `cargo test --manifest-path apps/vha-desktop/Cargo.toml --offline` with `$env:LIBTORCH` set to the cached torch; baseline 570 passed.

## Review Focus

- Removing from hub when the source folder is missing must still work (no file path needed).
- File-delete failures must not clear selection or remove the hub entry.
- Multi-select with hidden items keeps the existing hidden-count warning.
- Dialog action row must wrap instead of clipping long Japanese/English labels.
- Batch delete button must not open a dialog with zero targets.

---

### Task 1: Hub-only removal mutation

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (`MetaMutation`, `mark_deleted_many` helper + test)
- Modify: `apps/vha-desktop/src/app.rs` (App mutation handler)
- Modify: `apps/vha-desktop/i18n/ja.json`, `apps/vha-desktop/i18n/en.json` (`app.removedFromHub`)

**Interfaces:**
- Produces: `pub(crate) fn mark_deleted_many(hub: &mut Value, indices: &[usize]) -> usize` in `home.rs`.
- Produces: `MetaMutation::RemoveFromHub { indices: Vec<usize> }`.
- Consumes: existing `mark_deleted` and `save_hub_object` path.

- [ ] **Step 1: Write the failing test** in `home.rs` tests: mark two valid indices plus one out-of-range; expect return `2`, both entries `deleted == true`, invalid index untouched.
- [ ] **Step 2: Run the test and confirm it fails to compile (function missing).**
- [ ] **Step 3: Implement `mark_deleted_many` and add `RemoveFromHub` to `MetaMutation`; handle it in `app.rs` by marking deleted, counting changes, setting `app.removedFromHub` status, and saving through the existing common save path.**
- [ ] **Step 4: Run `cargo test --manifest-path apps/vha-desktop/Cargo.toml --offline`; expect all tests pass.**
- [ ] **Step 5: Commit.**

### Task 2: Delete dialog with two actions

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (delete confirm dialog markup and handlers)
- Modify: `apps/vha-desktop/i18n/ja.json`, `apps/vha-desktop/i18n/en.json` (delete copy keys)

**Interfaces:**
- Consumes: `MetaMutation::RemoveFromHub`, existing `on_meta_mutate`, `delete_confirm`, `context_menu`, `tag_selection`, `status_note`.
- Produces: dialog buttons `home.delete.hubOnly` and `home.delete.fileToo`; body/hint keys `home.delete.confirm`, `home.delete.hint`.

- [ ] **Step 1: Add copy keys** (ja/en): title remains `home.delete.title`; `home.delete.confirm` asks how to delete `{count}` videos plus `{note}`; `home.delete.hint` explains hub-only keeps files and file-delete moves to trash; buttons `home.delete.hubOnly` = "ハブから削除"/"Remove from hub", `home.delete.fileToo` = "元ファイルも削除（ゴミ箱へ）"/"Delete originals (to trash)".
- [ ] **Step 2: Update dialog markup**: add `aria-describedby` on the dialog pointing at the hint paragraph; add `flex-wrap: wrap` to the action row; add the hub-only button before the danger file-delete button; keep Cancel first.
- [ ] **Step 3: Implement hub-only handler**: call `confirm_meta.call(MetaMutation::RemoveFromHub { indices: confirm_targets.clone() })`, remove those indices from `confirm_selection`, close menu and dialog. Keep existing file-delete loop unchanged except label key.
- [ ] **Step 4: Verify compile/tests; commit.**

### Task 3: Batch-mode delete button

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (batch controls block)
- Modify: `apps/vha-desktop/i18n/ja.json`, `apps/vha-desktop/i18n/en.json` (`home.batch.deleteSelected`, `home.batch.deleteTitle`)

**Interfaces:**
- Consumes: `delete_confirm`, `selection_indices`, `selected_count`.
- Produces: button that sets `delete_confirm` to `Some(selection_indices.clone())`.

- [ ] **Step 1: Add copy keys**: ja "選択を削除…"/"選択中のアイテムを削除", en "Delete selected…"/"Delete the selected items".
- [ ] **Step 2: Add the button next to Select all/Clear**: `disabled: selected_count == 0`, opens the delete dialog with the selected indices.
- [ ] **Step 3: Run tests; commit.**

### Task 4: Real-machine GUI check and docs

**Files:**
- Modify: `docs/HANDOVER.md`, `docs/STATUS.md`, `docs/DEBT.md` if needed.

- [ ] **Step 1: Build and launch with the temp hub copy; open delete dialog; verify three buttons, focus trap cycling, and wrapping at a narrow width.**
- [ ] **Step 2: Select two items, choose "ハブから削除"; verify grid drops them and original files still exist in the temp video folder.**
- [ ] **Step 3: With another temp item, choose "元ファイルも削除（ゴミ箱へ）"; verify it leaves the grid and the file leaves the folder (trash).**
- [ ] **Step 4: Update HANDOVER/STATUS with the result; run tests and contrast gate; commit.**
