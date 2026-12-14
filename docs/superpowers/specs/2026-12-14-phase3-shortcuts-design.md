# Phase 3 Slice 6 — Keyboard Shortcuts (Dioxus Desktop) Design

Date: 2026-12-14
Branch: `dioxus-migration-wip`
Spec basis: `docs/HANDOVER.md` Phase 3 order item 3 (shortcuts last of the four).

## Intent

Angular shortcuts are frontend-only: a `key → action` map persisted in
settings.json (`shortcuts` object), triggered by Ctrl/Cmd+key at document
level, editable from a Settings tab. Core has no shortcut logic (opaque JSON
round-trip only). The Dioxus shell currently has no global key handling and
no shortcuts editor (the key is preserved verbatim by merge-preserving
saves). This slice ports the storage format, the editor, and dispatch for
the actions that have Dioxus targets today.

## Scope (user-approved option A)

- **Storage/mapping (full parity):** pure `shortcuts.rs` module.
  - Defaults: the exact 25-entry table from `shortcuts.service.ts:36-62`
    (single chars `0-9a-z`, `q`/`w` → `quit`).
  - Read semantics: if `settings["shortcuts"]` is a present object, it is
    the whole map (missing action = unbound; removals stick). Only when the
    key is absent entirely do the defaults apply. `'0' → clearAllFilters`
    is forced when absent (Angular quirk, `shortcuts.service.ts:108-114`).
  - Write semantics (`setNewKeyBinding` parity): key must match
    `[0-9a-z]` (single lowercase char, no normalization — `Ctrl+Shift+D`
    must NOT match); `q`/`w` always rejected; rebinding steals the key from
    its previous action (victim becomes unbound, no warning); rebinding an
    action deletes its old key; pressing the currently-bound key removes
    the binding.
  - Persistence: Dioxus save-on-change (immediate) instead of Angular's
    save-at-close — recorded deviation forced by the shell-wide convention;
    the on-disk format is identical.
- **Dispatch (wired actions only):** root-level `onkeydown` in `App`
  (autofocus `tabindex` pattern from the photo viewer), Ctrl/Meta+key via
  `KeyboardEvent::modifiers()`, `is_composing()` guard (recorded safety
  deviation from Angular, which has none). Wired now:
  `1/2/7` view modes (view_mode lifted from HomeView-local to App-owned),
  `d` dark mode (existing toggle path), `o` settings screen toggle
  (with previous-screen memory), `n` wizard screen, `0` clear all filters
  (search query + person filter + three tag sets), `q`/`w` quit through
  the existing veto close (`desktop.close()`).
  All other mapped actions are stored/editable but inert until their target
  features exist (Full/Files/Details views, minimal/compact modes, zoom,
  shuffle, auto-tags tray, magic/fuzzy/file focus inputs).
  `Ctrl+Space` random play (hardcoded in Angular, gated by
  `spacePlaysRandom`) is **not** wired in this slice: it launches an
  external player and has no Dioxus precedent; recorded as deferred.
  Auto-repeat: held-key repeats re-fire toggles (Angular behavior, no
  guard) — accepted as parity.
- **Editor UI:** Settings section listing all 24 actions in Angular's fixed
  display order with current keys (`-` when unbound; `quit` shown as two
  disabled rows `w`/`q`). Click a key chip → capture next keypress anywhere
  in the section (any key ends capture, Angular parity); valid key applies
  the write semantics above and saves immediately; same-key press removes.
  No reset button (Angular has none for shortcuts).

## Non-goals

- Wiring actions whose target UI does not exist yet.
- `Ctrl+Space` random play; global OS-wide hotkeys (`use_global_shortcut`
  rejected — wrong semantics); layout-independent `code()` matching
  (Angular uses layout-dependent `key()`, parity kept).
- Any core change.

## Constraints

- Dioxus 0.7.10 fixed; fork untouched; zero `crates/vha-core` changes.
- Baselines: desktop 159 passed; root workspace 65 passed / 2 ignored;
  exactly 2 baseline warnings.
- GUI verification on copies only (settings COPY via
  `PORTABLE_EXECUTABLE_DIR`; fixture hub copy per precedent; original
  settings SHA guarded). `Ctrl+Q/W` quit is destructive — exercised last
  in the script. Never launch external players in tests (no
  Ctrl+Space leg).
- Disk check before builds; mandated `-c` commit identity; no
  package-wide `cargo fmt`.

## Verification shape

- Unit tests: defaults table exactness, absent-key vs present-partial read,
  forced `0`, steal/remove/reject rules, sibling preservation on write,
  dispatch mapping for wired actions (key+modifiers → action, incl.
  uppercase non-match and composing guard decisions where factored).
- GUI: on a settings copy — Ctrl+D flips dark mode + persists; Ctrl+1/2/7
  switch views; Ctrl+O toggles Settings; Ctrl+0 clears a set query;
  editor rebind (`d`→`e` style free key) persists immediately to the copy
  and the new binding fires; same-key press removes; `q` rebind rejected;
  Ctrl+W last quits cleanly. Original settings SHA unchanged.
