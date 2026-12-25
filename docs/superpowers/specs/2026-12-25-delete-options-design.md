# Delete options (hub-only vs original file) — Design

## Intent

When deleting videos from the gallery, let the user choose whether to remove
only the hub entry or also delete the original file. Multi-select deletes use
the same dialog. Original-file deletion goes to the OS trash when possible.

## Goals

- Delete confirmation offers two explicit actions: remove from hub only, or
  remove from hub and move the original files to the trash.
- Works for one item and for a multi-selection (context menu, duplicates
  panel, and a new batch-mode button).
- Original-file deletion uses the OS trash; no permanent-delete option.
- Failed trash operations keep the affected items in the hub and in the
  selection, with an error status.
- Hidden selected items stay covered by the existing hidden-count warning.

## Non-goals

- Undo for hub-only removal.
- Permanent deletion (bypassing trash).
- Deleting generated thumbnails/filmstrips or editing playlists on removal.

## Constraints

- Existing hub mutation path: `MetaMutation` → App applies and saves once.
- Existing file deletion path: core `delete_media_file` with
  `dangerous = false` → `file-deleted` event → App marks deleted and saves.
- Dialog keeps `role="dialog"`, `aria-modal`, Escape close, and `FocusTrap`.
- Copy uses the existing Japanese/English dictionaries; keys must match.
- UI copy: verb-first button labels, explicit consequences, calm destructive
  tone; dialog buttons wrap on narrow widths.

## Approaches

1. **Two action buttons in the confirmation dialog (chosen).** Cancel,
   "ハブから削除", "元ファイルも削除（ゴミ箱へ）". One click after the
   confirmation; consequences are in the button labels and hint text.
2. Radio choice + one confirm button. More steps and a generic button label;
   easier to misread which option is selected.
3. Two separate context-menu entries. Avoids the dialog but hides the count
   and hidden-item warning; does not cover duplicates/batch cleanly.

## Decisions

- Dialog body states the count and asks the user to choose; a muted hint
  explains the two outcomes. `aria-describedby` points at the hint.
- "ハブから削除" emits `MetaMutation::RemoveFromHub { indices }`; the App
  marks each entry deleted and saves once.
- "元ファイルも削除（ゴミ箱へ）" keeps the current per-target core trash
  loop and existing failure reporting.
- Batch mode's selection row gains a "選択を削除…" button, disabled when the
  selection is empty.
- Hub-only removal clears the affected indices from the batch selection.

## Open items for the builder

- Keep dialog width flexible enough for the longer Japanese/English labels;
  let the action row wrap.
- Verify with a temp hub copy in the real app that hub-only leaves the file
  on disk, and that the dialog focus trap still cycles through all buttons.
