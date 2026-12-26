# Playlist Header Screen Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a header `プレイリスト` entry that opens a list-and-editor screen, while keeping the Home toolbar playlist popover and letting a row's right-click menu hand off to that popover.

**Architecture:** Extract the existing playlist list/rows/detail out of the Home popover into reusable components (`PlaylistList`, `PlaylistDetail`) that both the popover and the new `PlaylistsScreen` render. App owns the new screen variant and selection signal; persistence and core model stay untouched.

**Tech Stack:** Rust, Dioxus 0.7.10 (`apps/vha-desktop` standalone workspace), `dioxus-ssr` for UI tests, embedded JSON i18n catalogs.

**Spec:** `docs/superpowers/specs/2026-12-26-playlist-header-screen-design.md`

## Global Constraints

- Do not change `playlists.json` format, `crates/vha-core` playlist model/store, playback behavior, or export formats.
- Home toolbar `プレイリスト` button and popover behavior stay as they are today (no row right-click menu in the popover).
- Right-click on a playlist row in the new screen opens a menu; it never opens the popover by itself. Only the menu item `ポップオーバーで開く` does.
- New UI copy goes in both `apps/vha-desktop/i18n/ja.json` and `i18n/en.json` (identical key sets are test-enforced).
- Follow AGENTS.md: no silent catch-all matches; commits state 変更点 and 追加点; use the worktree git identity `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com" commit`.
- Desktop tests require `LIBTORCH` set (see `docs/HANDOVER.md`); command is `cargo test --manifest-path apps/vha-desktop/Cargo.toml`. Never use `cargo test -p vha-desktop` from root.

## Review Focus

- No hub open: header screen still lists/edits playlists; NLE export from the screen passes `Value::Null` hub without panicking.
- Selected playlist disappears (deleted in another path / hand-edited id): detail area falls back to the selection hint instead of showing stale rows or panicking.
- `playlists.json` failed to load: screen shows the load-failed note and refuses saves exactly like the popover (in-memory edits still render).
- Menu near viewport edges and keyboard-only use: clamped inside viewport; Esc/backdrop closes the menu only; ContextMenu/Shift+F10 opens it from the row's name button.
- Popover handoff while on Home with no hub: choosing `ポップオーバーで開く` lands on Home with the popover showing that playlist's detail, not an empty panel.

---

### Task 1: Extract reusable playlist list/detail and add the row context menu

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (module visibility at line 62; `clamped_menu_origin` at line 821)
- Modify: `apps/vha-desktop/src/home/playlists_panel.rs`

**Interfaces:**
- Consumes: existing `PlaylistsFile`, `sorted_indices`, `persist_playlists`, `apply_playlist_change`, `PlaylistDetail`/row logic in `playlists_panel.rs`.
- Produces (all `pub(crate)` in `crate::home::playlists_panel`):
  - `#[derive(Clone, Debug, PartialEq)] pub struct PlaylistRowMenuRequest { pub id: String, pub name: String, pub x: f64, pub y: f64 }`
  - `#[component] pub fn PlaylistList(playlists: Signal<PlaylistsFile>, playlists_load_failed: Signal<bool>, error_note: Signal<String>, selected: Signal<Option<String>>, #[props(default)] on_open_popover: Option<EventHandler<String>>) -> Element`
  - `#[component] pub fn PlaylistDetail(playlist_id: String, playlists: Signal<PlaylistsFile>, playlists_load_failed: Signal<bool>, error_note: Signal<String>, #[props(default)] show_back: bool, #[props(default)] on_back: Option<EventHandler<()>>, settings: Signal<Value>, thumb_cache: Signal<HashMap<String, String>>, hub: Value) -> Element`
  - private `#[component] fn PlaylistRowContextMenu(request: PlaylistRowMenuRequest, on_open_popover: EventHandler<String>, on_rename: EventHandler<()>, on_delete: EventHandler<()>, on_close: EventHandler<()>) -> Element`
- `crate::home::clamped_menu_origin` becomes `pub(crate) async fn clamped_menu_origin(pointer: Option<(f64, f64)>) -> (f64, f64)`.
- `PlaylistPanel` keeps its current props and external behavior; its list branch renders `PlaylistList` with `selected: open_playlist, on_open_popover: None`, and its detail branch renders `PlaylistDetail` with `show_back: true` and `on_back` clearing `open_playlist`.

- [ ] **Step 1: Write the failing SSR tests in `playlists_panel.rs`**

Add a test harness component (`use_signal` inside render, like `apps/vha-desktop/src/home/filters.rs` tests) and these tests:
```rust
// PlaylistsFile with playlists: id "a" name "Alpha" pinned true items [item_at("C:\\v\\one.mp4", "video")],
// id "b" name "Beta" pinned false items [].
#[test]
fn playlist_list_renders_rows_and_marks_the_selected_one() {
    // render PlaylistList with selected = Some("a")
    // html contains "Alpha", "Beta", `playlist-row is-pinned`, `playlist-row is-selected`,
    // and the name button for "Alpha" has `aria-pressed="true"`.
}

#[test]
fn playlist_detail_hides_back_button_when_show_back_is_false() {
    // render PlaylistDetail twice (show_back false / true, on_back None / Some no-op)
    // back button (title/aria-label t("common.backToList")) appears only in the true case.
}

#[test]
fn playlist_row_context_menu_lists_the_three_actions() {
    // render PlaylistRowContextMenu with a request at (10, 10) and no-op handlers
    // html contains t("home.playlists.openInPopover"), t("common.rename"), t("common.delete"),
    // and the delete button carries `context-menu-item is-danger`.
}
```

- [ ] **Step 2: Run the playlist tests to verify they fail**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml playlist_`
Expected: FAIL/compile error because `PlaylistList` / `PlaylistRowContextMenu` do not exist yet.

- [ ] **Step 3: Extract and implement**

- In `home.rs`: change `mod playlists_panel;` to `pub(crate) mod playlists_panel;` and make `clamped_menu_origin` `pub(crate)`.
- In `playlists_panel.rs`:
  - Move the popover list branch (empty message, sorted rows, note, create footer) into `PlaylistList`; Popover's own `playlist-header` stays in `PlaylistPanel`.
  - Lift row state needed by the menu into `PlaylistList`: `renaming_id: Signal<Option<String>>`, `rename_draft: Signal<String>`, `confirming_id: Signal<Option<String>>`, plus a local `menu: Signal<Option<PlaylistRowMenuRequest>>`.
  - Row click and the row's name button both set `selected.set(Some(id))`; the name becomes a `button` with `aria-pressed` for the selected state, and the row div gets class `is-selected` when selected.
  - Row `oncontextmenu` (only when `on_open_popover.is_some()`) prevents default, clamps `(client x, client y)` via `crate::home::clamped_menu_origin`, and stores `PlaylistRowMenuRequest { id, name, x, y }` — nothing else. The focused name button handles `Key::ContextMenu` and Shift+F10 the same way with `clamped_menu_origin(None)`.
  - `PlaylistRowContextMenu` renders a fixed backdrop (click and right-click close, `e.prevent_default()` on right-click) and `.context-menu` at `left/top` with `role="group"`, `tabindex="0"`, `autofocus`, Esc close, and three `.context-menu-item` buttons: `home.playlists.openInPopover` → `on_open_popover.call(request.id)`; `common.rename` → `on_rename`; `common.delete` (`is-danger`) → `on_delete`; every item also calls `on_close`.
  - Wire menu actions in `PlaylistList`: open-popover calls the prop callback; rename sets `renaming_id = Some(id)` and `rename_draft = name`; delete sets `confirming_id = Some(id)`.
  - `PlaylistDetail`: replace `open_playlist` prop with `show_back: bool` + `on_back: Option<EventHandler<()>>`; render the back row only when `show_back` and the handler exists.
  - Keep existing helper tests green; adjust imports (`clamped_menu_origin`, i18n keys).

- [ ] **Step 4: Run the playlist tests to verify they pass**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml playlist_`
Expected: PASS (new 3 tests + existing `playlists` unit tests).

- [ ] **Step 5: Commit**

```bash
git add apps/vha-desktop/src/home.rs apps/vha-desktop/src/home/playlists_panel.rs
git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com" commit -m "refactor(desktop): プレイリスト一覧/詳細を共有コンポーネント化" -m "変更点: ポップオーバー内の一覧・詳細を PlaylistList/PlaylistDetail に抽出し、行の名前を選択可能なボタンにした。\n追加点: 共有一覧向けの行右クリックメニュー（ポップオーバーで開く/名前を変更/削除）と SSR テストを追加。"
```

---

### Task 2: Add the playlist screen module

**Files:**
- Create: `apps/vha-desktop/src/playlists_screen.rs`
- Modify: `apps/vha-desktop/src/main.rs` (add `mod playlists_screen;` beside `mod playlists;`)

**Interfaces:**
- Consumes: `crate::home::playlists_panel::{PlaylistList, PlaylistDetail}` from Task 1; `crate::playlists::PlaylistsFile`; `crate::i18n::t`.
- Produces: `#[component] pub fn PlaylistsScreen(playlists: Signal<PlaylistsFile>, playlists_load_failed: Signal<bool>, selected: Signal<Option<String>>, settings: Signal<Value>, hub: Value, on_open_popover: EventHandler<String>) -> Element`

- [ ] **Step 1: Write the failing SSR tests in `playlists_screen.rs`**

```rust
// fixture: PlaylistsFile with "p1" named "Alpha" (item_at("C:\\v\\one.mp4", "video")) and "p2" "Beta".
#[test]
fn playlists_screen_shows_hint_when_nothing_is_selected() {
    // selected None, hub serde_json::Value::Null
    // html contains "Alpha", "Beta", t("home.playlists.selectHint"), and not `playlist-detail-header`.
}

#[test]
fn playlists_screen_shows_the_selected_playlist_detail() {
    // selected Some("p1")
    // html contains `playlist-detail-header` and the item title `C:\v\one.mp4`;
    // does not contain t("home.playlists.selectHint").
}

#[test]
fn playlists_screen_falls_back_to_hint_when_selected_id_is_gone() {
    // selected Some("gone")
    // html contains t("home.playlists.selectHint") and not `playlist-detail-header`.
}
```

- [ ] **Step 2: Run the screen tests to verify they fail**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml playlists_screen_`
Expected: FAIL/compile error (`playlists_screen` module missing).

- [ ] **Step 3: Implement `PlaylistsScreen`**

- Screen-local `error_note = use_signal(String::new)`.
- Root `div { class: "playlists-screen" }`:
  - left `div { class: "playlists-screen-list" }`: `div { class: "playlist-header", {t("home.playlists.title")} }` then `PlaylistList { playlists, playlists_load_failed, error_note, selected, on_open_popover: Some(EventHandler::new(move |id: String| on_open_popover.call(id))) }`.
  - right `div { class: "playlists-screen-detail" }`: if `selected` is `Some(id)` and the file still has that playlist, render `PlaylistDetail { key: "{id}", playlist_id: id, playlists, playlists_load_failed, error_note, show_back: false, settings, thumb_cache, hub }` (local thumb cache signal like the popover's); otherwise `p { class: "playlist-empty", {t("home.playlists.selectHint")} }`.
- Register the module in `main.rs`.

- [ ] **Step 4: Run the screen tests to verify they pass**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml playlists_screen_`
Expected: PASS (3 tests).

- [ ] **Step 5: Commit**

```bash
git add apps/vha-desktop/src/playlists_screen.rs apps/vha-desktop/src/main.rs
git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com" commit -m "feat(desktop): プレイリスト画面を追加" -m "変更点: 一覧と詳細を並べた PlaylistsScreen を新設した。\n追加点: 未選択・選択中・選択解除済みの SSR テスト。"
```

---

### Task 3: Wire the header button, screen variant, i18n, and popover handoff

**Files:**
- Modify: `apps/vha-desktop/src/app.rs` (`Screen` enum at line 53; signals near line 1058; header at line 3456; `hub_now` at line 2704; main class at line 3541; screen match at line 3543; tests near line 4103)
- Modify: `apps/vha-desktop/src/i18n.rs` (header key list and asserts near lines 198–237)
- Modify: `apps/vha-desktop/i18n/ja.json`
- Modify: `apps/vha-desktop/i18n/en.json`

**Interfaces:**
- Consumes: `PlaylistsScreen` from Task 2.
- Produces: `Screen::Playlists`; helper `fn aria_current(current: Screen, target: Screen) -> &'static str` (`"page"` when equal else `"false"`); app signal `playlist_screen_selected: Signal<Option<String>>`; callback `on_open_playlist_popover: EventHandler<String>`.

- [ ] **Step 1: Write the failing tests**

- `i18n.rs`: add `"header.playlists"`, `"home.playlists.openInPopover"`, `"home.playlists.selectHint"` to the required-key list; assert `lookup(&embedded, "ja", "header.playlists") == "プレイリスト"` and `lookup(&embedded, "en", "header.playlists") == "Playlists"`.
- `app.rs` tests:
```rust
#[test]
fn toggle_settings_from_playlists_returns_to_playlists() {
    assert_eq!(
        toggle_settings_transition(Screen::Playlists, None),
        (Screen::Settings, Some(Screen::Playlists))
    );
    assert_eq!(
        toggle_settings_transition(Screen::Settings, Some(Screen::Playlists)),
        (Screen::Playlists, Some(Screen::Playlists))
    );
}

#[test]
fn aria_current_marks_only_the_active_screen() {
    assert_eq!(aria_current(Screen::Playlists, Screen::Playlists), "page");
    assert_eq!(aria_current(Screen::Home, Screen::Playlists), "false");
}
```

- [ ] **Step 2: Run the app/i18n tests to verify they fail**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml toggle_settings_from_playlists` and `cargo test --manifest-path apps/vha-desktop/Cargo.toml aria_current_marks`
Expected: FAIL/compile error (`Screen::Playlists` / `aria_current` / keys absent).

- [ ] **Step 3: Implement**

- Add `Screen::Playlists`; add `let playlist_screen_selected = use_signal(|| None::<String>);` beside `open_playlist` (comments explain it is the screen selection, separate from the popover detail id).
- Add the callback before the render:
```rust
let on_open_playlist_popover = EventHandler::new(move |id: String| {
    let mut panel_open = playlist_panel_open;
    let mut detail = open_playlist;
    let mut target_screen = screen;
    detail.set(Some(id));
    panel_open.set(true);
    target_screen.set(Screen::Home);
});
```
- Header: add `プレイリスト` button after 統計 → `screen.set(Screen::Playlists)`. Add `aria-current` using `aria_current(*screen.read(), Screen::...)` to the Settings, Persons, Statistics and Playlists screen buttons.
- `hub_now`: include `Screen::Playlists` in the `matches!` so the screen gets the hub when one is open (still `None` → `Value::Null` without a hub).
- `main` class: `matches!(screen_now, Screen::Persons | Screen::Playlists)`.
- Screen match arm:
```rust
Screen::Playlists => rsx! {
    crate::playlists_screen::PlaylistsScreen {
        playlists,
        playlists_load_failed,
        selected: playlist_screen_selected,
        settings,
        hub: hub_now.clone().unwrap_or(Value::Null),
        on_open_popover: on_open_playlist_popover,
    }
},
```
- i18n keys (ja / en):
  - `"header.playlists"`: `"プレイリスト"` / `"Playlists"`
  - `"home.playlists.openInPopover"`: `"ポップオーバーで開く"` / `"Open in popover"`
  - `"home.playlists.selectHint"`: `"プレイリストを選んでください"` / `"Select a playlist"`

- [ ] **Step 4: Run the app/i18n tests to verify they pass**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml toggle_settings_from_playlists`, `cargo test --manifest-path apps/vha-desktop/Cargo.toml aria_current_marks`, `cargo test --manifest-path apps/vha-desktop/Cargo.toml i18n`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add apps/vha-desktop/src/app.rs apps/vha-desktop/src/i18n.rs apps/vha-desktop/i18n/ja.json apps/vha-desktop/i18n/en.json
git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com" commit -m "feat(desktop): ヘッダーにプレイリスト画面の導線を追加" -m "変更点: Screen::Playlists とヘッダーボタン・ポップオーバーへの受け渡しを配線し、現在画面の aria-current を付けた。\n追加点: 画面遷移・aria-current・i18n キーのテストと文言。"
```

---

### Task 4: Styles, gate finder update, docs, and full verification

**Files:**
- Modify: `apps/vha-desktop/assets/app.css` (playlist section ending at line 1142)
- Modify: `apps/vha-desktop/gate-regression/task23-playlists.ps1` (lines 713–742)
- Modify: `docs/HANDOVER.md`
- Modify: `docs/DEBT.md` only if a `shortcut:` comment is introduced (update HANDOVER always with current state/residuals)

**Interfaces:**
- Consumes: class names from Tasks 1–2 (`playlists-screen`, `playlists-screen-list`, `playlists-screen-detail`, `playlist-row is-selected`).
- Produces: two-column layout CSS and an unambiguous Home toolbar playlist button lookup in the gate script.

- [ ] **Step 1: Add CSS**

Append to `app.css`:
- `.playlists-screen`: full-width two-column grid (`grid-template-columns: minmax(220px, 320px) minmax(0, 1fr)`), gap `var(--sp-3)`, flex fill (`flex: 1; min-height: 0;`), text-align left.
- `.playlists-screen-list`, `.playlists-screen-detail`: `background: var(--surface); border: 1px solid var(--border); border-radius: var(--r-md); padding: var(--sp-2); overflow-y: auto; min-width: 0;`
- `.playlist-row.is-selected { background: var(--surface-2); }` (selection is also announced by the name button's `aria-pressed`, not color alone).

- [ ] **Step 2: Update the gate script finder**

There are now two exact `プレイリスト` buttons on Home (header + toolbar). In `task23-playlists.ps1` add a helper `Get-ToolbarPlaylistButton` returning the bottommost `Find-ButtonsByNameExact ... $BtnPlaylists` match (sorted by `BoundingRectangle.Y` descending, first); use it in `Open-Panel` (line 719) and `Close-Panel` fallback (line 737). Update the nearby comment to say the header screen button also carries the same name. Keep the retry polling pattern.

- [ ] **Step 3: Run full desktop tests and verify**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml` (with `LIBTORCH` set per HANDOVER)
Expected: all pass, 0 failed (previously 419 passed / 4 ignored plus the new tests).
Also run: `cargo test -p vha-core` (root workspace; expected unchanged 342 passed / 5 ignored).
If LIBTORCH is unavailable, record the desktop suite as unverified in HANDOVER instead of claiming a pass.
Review the new screen against the better-interface triggers in source: every control has an accessible name, the row selection and context menu are keyboard reachable, selected state is not color-only, menu closes on Esc/backdrop, and no fixed width overflows narrow windows.

- [ ] **Step 4: Update HANDOVER**

Record the feature (header `プレイリスト` screen, Home popover kept, row right-click handoff), measured test counts, and any unrun gate script (`task23-playlists.ps1` needs a real GUI run for the new screen; note it as unrun if not executed). Add a DEBT row only if a `shortcut:` was needed.

- [ ] **Step 5: Commit**

```bash
git add apps/vha-desktop/assets/app.css apps/vha-desktop/gate-regression/task23-playlists.ps1 docs/HANDOVER.md docs/DEBT.md
git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com" commit -m "feat(desktop): プレイリスト画面のレイアウトと gate 探索を整備" -m "変更点: 2カラムのスタイルを追加し、gate のプレイリストボタン探索をヘッダー追加後も一意にした。\n追加点: 実測テスト結果と残課題を HANDOVER に記録。"
```

---

## Self-review notes

- Spec coverage: header nav / screen layout / kept Home popover / row right-click menu with 3 items / keyboard route / unchanged data — each mapped to Tasks 1–4.
- Context-menu tests cover rendering and keyboard/Esc paths via component state; actual pointer handoff is verified in the GUI gate/manual step because SSR cannot fire events.
- `PlaylistDetail` call sites: popover (Task 1) and screen (Task 2) both pass the new `show_back`/`on_back` props.
