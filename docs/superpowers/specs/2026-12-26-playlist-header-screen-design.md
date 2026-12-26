# Playlist Header Screen Design

Date: 2026-12-26
Applies to: `apps/vha-desktop` (UI only; `crates/vha-core` model/store and
`playlists.json` format unchanged).

## Intent

Playlists already work from the Home toolbar popover. The user wants a
top-level `プレイリスト` entry in the app header, like 設定 / 人物 / 統計,
that opens a dedicated list-and-editor screen. Choosing a playlist there
shows its items for editing. The existing Home toolbar button and popover
stay as a second entry point.

## Goals

- Header nav gains `プレイリスト` → new `Screen::Playlists`.
- The screen shows the playlist list and the selected playlist's detail
  side by side (list left, editor right), reusing the existing list row,
  detail, export, play, reorder, remove, rename, delete and create logic.
- Works without an open hub (playlists are cross-hub); hub is passed only
  when available for duration resolution on NLE export.
- Right-clicking a playlist row opens a context menu with
  `ポップオーバーで開く`, `名前を変更`, `削除`. Only choosing
  `ポップオーバーで開く` opens the existing Home playlist popover, with
  that playlist in its detail view. Right-click alone opens no popover.

## Non-goals

- No new playlist data, persistence or playback behavior.
- No drag reorder; no new export formats.
- No change to the Home popover's own behavior (including the right-click
  menu on Home video tiles and its add-to-playlist flow).

## Approaches considered

- **A. Header screen + keep Home popover (chosen).** Dedicated
  `Screen::Playlists` with list + detail, Home button kept, row right-click
  menu can hand off to the existing popover.
- **B. Move the popover button to the header only.** Less work, but keeps
  the cramped popover as the only editor.
- **C. Replace the Home popover with the screen.** Single entry point, but
  the user explicitly wants the Home button kept.

## Design

### Navigation

- Add `Screen::Playlists` to `Screen`.
- Header adds a `プレイリスト` button beside `統計`; active state announced
  with `aria-current="page"` on the current screen button.
- `main` gets the same fill layout class used by `Persons` so the screen
  can use the available height.

### Screen layout

```
┌────────────────────────────────────────────────────────────┐
│ プレイリスト           (header nav: 開く 新規 設定 人物 統計 …) │
├───────────────────────┬────────────────────────────────────┤
│ [📌 お気に入り集  12本] │ お気に入り集   ▶   [EDL][XML]...   │
│ [📌 あとで見る    34本] │ ▶ thumb  タイトル / ハブ   ↑ ↓ ✕  │
│ [   旅行動画        8本] │                                   │
│ …                      │                                    │
│ [＋ 新しいプレイリスト]  │                                    │
└───────────────────────┴────────────────────────────────────┘
```

- Left: existing playlist rows (pin, inline rename, delete confirm,
  item count) plus the create button; selected row marked and clickable
  with a keyboard-reachable button.
- Right: selected playlist detail (name, ▶, export buttons, item rows).
  When nothing is selected (or the selected id disappeared), show a short
  hint instead of an empty panel.
- Selection lives in a new app-owned signal beside `playlists`,
  `playlist_panel_open` and `open_playlist`, so it survives screen
  switches like the existing panel state.

### Row right-click menu

- `oncontextmenu` on a row records the target playlist id and opens a
  small `.popover` menu at the pointer (reusing the existing context-menu
  clamp helper). It does not open the playlist popover by itself.
- Keyboard: `ContextMenu` / Shift+F10 on the focused row opens the same
  menu anchored to the row.
- Items: `ポップオーバーで開く`, `名前を変更`, `削除` (delete keeps the
  existing confirmation). Esc/backdrop closes the menu.
- `ポップオーバーで開く` sets `open_playlist = Some(id)`,
  `playlist_panel_open = true`, and switches to `Screen::Home`, where the
  existing Home popover opens in detail view. If no hub is open, the Home
  empty-hub branch also renders the popover (already present).

### Files touched (estimate)

- `apps/vha-desktop/src/app.rs`: `Screen::Playlists`, header button,
  screen wiring, new selection signal (~60 lines).
- `apps/vha-desktop/src/playlists_screen.rs` (new): list + detail screen,
  row context menu (~250 lines), reusing `home/playlists_panel.rs` helpers
  (made `pub(crate)`) rather than duplicating rename/delete/reorder logic.
- `apps/vha-desktop/assets/app.css`: screen layout and context-menu styles
  (~30 lines).
- `apps/vha-desktop/i18n/ja.json`, `i18n/en.json`: `header.playlists` and a
  few screen strings.
- Tests: SSR/unit tests for header button, screen list/detail rendering,
  context-menu open/close and popover handoff; update
  `gate-regression/task23-playlists.ps1` if its Home popover needles shift.

## Gates and tests

- Unit/SSR: header shows プレイリスト; clicking selects Screen::Playlists;
  screen lists pinned-first order and selects a row; right-click menu is
  not auto-open on selection and `ポップオーバーで開く` sets both signals
  and navigates Home.
- Existing playlist persistence tests stay green.
- `cargo test --manifest-path apps/vha-desktop/Cargo.toml` with LIBTORCH.
- Manual/gate: open playlist screen without a hub, rename/delete/reorder,
  right-click → popover handoff, Home popover still works.

## Calls made (open to correction)

- Right-click target is the playlist row in the new screen (confirmed with
  user as "そんなかんじ").
- Right-click menu offers `ポップオーバーで開く`, `名前を変更`, `削除`;
  pin stays the row button.
- Detail view on the screen has no back row (list is always visible).
