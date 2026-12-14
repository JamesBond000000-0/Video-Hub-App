# Phase 3 Slice 6 — Keyboard Shortcuts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port Angular's shortcut storage format, settings editor, and dispatch (for actions with existing Dioxus targets) to the desktop shell, with zero core changes.

**Architecture:** New pure module `shortcuts.rs` (defaults table, read/write semantics over settings JSON, dispatch resolution). `app.rs` lifts `view_mode` to an App-owned Signal and adds a root `onkeydown` dispatcher (autofocus container pattern) for the six wired action groups. `settings.rs` gains the editor section using the established commit pattern.

**Tech Stack:** Rust / Dioxus 0.7.10 / serde_json

**Spec:** `docs/superpowers/specs/2026-12-14-phase3-shortcuts-design.md`

## Global Constraints

- Dioxus **0.7.10** fixed; fork untouched; **zero `crates/vha-core` changes**.
- Baselines: desktop 159 passed; root workspace 65 passed / 2 ignored; exactly 2 baseline warnings.
- GUI on copies only (settings COPY via `PORTABLE_EXECUTABLE_DIR`; original settings SHA `49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F` and hub SHA `2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B` guarded; TEMP-copy precedent, path logged). No external player launches in tests (no Ctrl+Space leg). `Ctrl+Q/W` exercised last.
- Disk check before builds; no package-wide `cargo fmt`; commits via `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com"`.

## Review Focus

- Defaults resurrecting user-removed bindings (present-partial object must be honored as-is; only absent key falls back to defaults).
- Uppercase/Ctrl+Shift keystrokes matching bindings (must require exact lowercase char from `Key::Character`).
- Root dispatcher double-firing with element handlers (photo Esc, persons Esc, picker Esc) — precedence: existing element-local handlers keep working; dispatcher must not quit/close on plain Esc (only Ctrl+Q/W).
- Editor capture swallowing keys the user needs (capture ends on ANY key, Angular parity — including Esc, which must cancel capture without side effects beyond ending it).
- Quit bypassing the veto save-check (must go through `desktop.close()`, never a direct exit).

---

### Task 1: shortcuts.rs pure module (defaults, read/write semantics, dispatch resolution)

**Files:**
- Create: `apps/vha-desktop/src/shortcuts.rs`
- Modify: `apps/vha-desktop/src/main.rs` (mod decl)

**Interfaces:**
- Produces (exact names):
  - `pub(crate) const DEFAULT_SHORTCUTS: &[(&str, &str)]` — the 25 entries from `shortcuts.service.ts:36-62` verbatim (key → action), incl. `("q","quit"), ("w","quit"), ("0","clearAllFilters")`.
  - `pub(crate) const ACTION_DISPLAY_ORDER: &[&str]` — 23 editable actions in `shortcuts.component.ts:29-61` order (quit excluded; rendered separately as two disabled rows).
  - `pub(crate) fn shortcuts_map(settings: &Value) -> std::collections::HashMap<String, String>` — if `settings["shortcuts"]` is an object: use string→string entries as-is, then force `"0" → "clearAllFilters"` when `"0"` absent; else (absent/non-object) return defaults. (Order of iteration must not matter to callers.)
  - `pub(crate) fn set_key_binding(settings: &mut Value, key: &str, action: &str) -> bool` — Angular `setNewKeyBinding` semantics on the plain object: reject (false) unless key is exactly one char matching `[0-9a-z]` and key ∉ {`q`,`w`}; remove any existing entry for `action` (old key) and for `key` (steal); if `key` was already bound to `action`, net removal (delete after set — implement as: capture was_same, delete old entries, insert unless was_same); create `shortcuts` object when absent/non-object (starting from the CURRENT effective map? No — when absent, first materialize defaults into the object, then apply (so the editor's first edit persists the full effective map); when present, edit in place). Returns true iff the object changed.
  - `pub(crate) fn resolve_shortcut(key_char: &str, ctrl_or_meta: bool, composing: bool, map: &HashMap<String,String>) -> Option<String>` — None when !ctrl_or_meta or composing or key_char is not exactly one `[0-9a-z]` char; else `map.get(key_char).cloned()`.

- [ ] **Step 1: Write failing tests** — defaults exactness (25 entries spot-checked incl. q/w/0), absent vs present-partial read, forced `0`, steal, same-key removal, q/w rejection, uppercase/symbol rejection, sibling preservation, resolve (no-modifier ⇒ None, composing ⇒ None, uppercase ⇒ None, hit/miss).
- [ ] **Step 2: Run, confirm failure.**
- [ ] **Step 3: Implement** per Interfaces, reading `shortcuts.service.ts:36-140` for exact semantics.
- [ ] **Step 4: Run both suites** green.
- [ ] **Step 5: Commit** — `feat(desktop): add shortcuts map semantics module`.

### Task 2: Root dispatch wiring (lift view_mode, wired actions)

**Files:**
- Modify: `apps/vha-desktop/src/app.rs` (view_mode Signal lifted + passed to HomeView; root container `tabindex`/`autofocus` + `onkeydown`; previous-screen Signal)
- Modify: `apps/vha-desktop/src/home.rs` (consume App-owned view_mode prop instead of local signal; keep local fallback only if the prop pattern in this codebase requires it — follow existing prop patterns for Signals)

**Interfaces:**
- Consumes: Task 1 `shortcuts_map`, `resolve_shortcut`; existing dark-mode toggle path in settings.rs (find the App-side callback it uses; reuse), existing tag/person clear paths, `desktop.close()` quit path (app.rs tray/close wiring).
- Produces: dispatch behavior —
  - `showThumbnails|showFilmstrip|showClips` → set App `view_mode` Signal.
  - `darkMode` → same write path as the Settings dark-mode toggle (settings.json `buttonSettings.darkMode.toggled` via existing helper + Signal mirror).
  - `toggleSettings` → if current screen is Settings, return to previous screen (Signal<Option<Screen>> recorded whenever Settings is entered via nav or shortcut; default Home); else record current screen and go Settings. Suppressed while on Wizard screen (Angular parity).
  - `startWizard` → go Wizard screen (from anywhere except already there).
  - `clearAllFilters` → clear search query (HomeView-local — lift query to App-owned Signal if needed for this; otherwise route through a HomeView-exposed clear via callback prop — choose the smaller change and document), person filter, and the three tag sets.
  - `quit` → existing close request path (`desktop.close()` equivalent already used by tray Quit).
  - All other actions: resolved but inert (no-op).
  - Handler precedence: root handler ignores keys when `is_composing()`; plain Esc untouched (element handlers own it); Ctrl+letter during editor capture is Task 3's concern (capture consumes first — coordinate flag: Task 3 adds `shortcut_capture: Signal<Option<String>>` in App; dispatcher checks it and defers to the editor section handler — if that complicates, the editor section's own capture handler with `stop_propagation` on keydown is acceptable: document choice).

- [ ] **Step 1: Implement** lift + dispatch. Run both suites.
- [ ] **Step 2: Commit** — `feat(desktop): wire global shortcut dispatch for supported actions`.

### Task 3: Settings shortcuts editor section

**Files:**
- Modify: `apps/vha-desktop/src/settings.rs` (editor section + capture state)
- Modify: `apps/vha-desktop/src/app.rs` (thread capture Signal if the Task-2 coordination chose App-owned capture)

**Interfaces:**
- Consumes: Task 1 `shortcuts_map`, `set_key_binding`, `ACTION_DISPLAY_ORDER`, `DEFAULT_SHORTCUTS`; existing `save_settings_edit` commit pattern (`commit_tag_toggle` precedent).
- Produces: section listing 23 actions in display order (label text: follow the shell's Japanese-label convention using `i18n/ja.json` SHORTCUTS strings where present — list choices in report), current key or `-`; `quit` as two disabled rows (`w`, `q`). Click chip ⇒ capture mode for that action (visual highlight); next keydown (section-level handler, stop_propagation) ends capture on ANY key: valid `[0-9a-z]` (not q/w) ⇒ `set_key_binding` + save via commit pattern; same-key ⇒ removal semantics inside the helper; invalid/q/w/Esc ⇒ no change. Disabled entirely while `settings_load_failed`.

- [ ] **Step 1: Implement** editor. Run both suites.
- [ ] **Step 2: Commit** — `feat(desktop): add shortcuts editor to settings screen`.

### Task 4: GUI verification on copies + record

**Files:**
- Create: `apps/vha-desktop/gate-regression/task14-shortcuts.ps1`
- Modify: `tools/dioxus-spike/GATE_RESULTS.md` (Phase 3 slice-6 record)

**Interfaces:**
- Consumes: Tasks 1–3 exe; settings COPY (PORTABLE) seeded from guarded settings; fixture hub copy (inputDirs rewritten). Key injection via the established SendKeys/keybd_event helpers from task11/13.

- [ ] **Step 1: Write + run**: open hub copy on Home → Ctrl+2 (Filmstrip active) → Ctrl+1 back → Ctrl+D (dark flips; settings COPY `buttonSettings.darkMode.toggled` persisted) → Ctrl+O (Settings opens) → Ctrl+O again (returns) → type query text into search → Ctrl+0 (query cleared) → Settings editor: click `darkMode` chip, press `e` (free key) ⇒ settings COPY `shortcuts` object has `e→darkMode` and no `d`; press Ctrl+E ⇒ dark flips (new binding fires, old Ctrl+D now inert — verify no flip) → rebind attempt `q` on `darkMode` rejected (unchanged) → click `darkMode` chip press `e` (same-key) ⇒ binding removed → Ctrl+W LAST (clean exit through veto; settings COPY on disk contains full shortcuts object) → SHA guards before/after on originals.
- [ ] **Step 2: Record + commit** — `docs(spike): record phase 3 shortcuts verification`.

## Self-Review

- Spec coverage: storage/editor/dispatch Goals map to Tasks 1–3; verification in Task 4 incl. quit-last ordering.
- Step scan: signatures and precedence decisions pinned; the two coordination choices (query lift vs callback, capture ownership) explicitly delegated with documentation duty.
- Type consistency: names defined in Task 1, consumed verbatim later.
- Review Focus: defaults-resurrection (Task 1 present-partial test), uppercase non-match (resolve tests), Esc precedence (Task 2 design constraint), capture cancel (Task 3), quit-through-veto (Task 2 reuse + Task 4 clean-exit assertion).
