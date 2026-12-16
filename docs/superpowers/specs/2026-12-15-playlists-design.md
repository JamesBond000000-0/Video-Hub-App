# Cross-Hub Playlists (Dioxus Desktop) Design

Date: 2026-12-15
Branch: stacked on `ui-redesign`
Applies to: `apps/vha-desktop` and (storage path only) `crates/vha-core`.

## Intent

Named playlists that span hubs - a "favorites collection" the user builds
from any open hub, lists from a button in the top bar, reorders, pins, and
plays: one video by clicking it, or the whole playlist in order by handing a
.pls to the external player. Today "playlist" means only a per-video numeric
field and a one-shot `create_playlist` helper.

## Goals

- Create, rename, delete playlists; pin them; reorder their items.
- Add videos to a playlist from the context menu (existing playlist or new)
  and remove them from the playlist view.
- View the playlist list from a button in the top bar at the height of the
  hub buttons; open a playlist to see its items.
- Click an item -> open that video externally. ▶ -> write the whole
  playlist as a .pls and hand it to the external player (sequential).
- Works across hubs: a playlist can mix videos from different hubs.
- Pinned playlists sort first; within a group the manual order holds.

## Non-goals

- No built-in video player.
- No playlist sharing/import of foreign playlist formats beyond the .pls
  export used for playback (an .m3u import can come later).
- No per-playlist cover art.
- No sync to a server.

## Anti-goals

- Losing playlist data on a hub move: a broken path must degrade to a
  dimmed row, never a crash or a silent removal.
- Writing into `.vha2` hub files: playlists are global, hub files stay
  untouched (Electron/Angular compatibility).

## Constraints

- The .vha2 format is not modified.
- Storage lives beside `settings.json` in the core config dir
  (`VhaState::new`'s `settings_directory`), file `playlists.json`, atomic
  write, backup like any other app data.
- Portable mode (if the env var is set) moves it with settings - reuse the
  same directory resolution.
- ▶ writes the .pls itself and launches it through a new small helper that
  mirrors `open_hub_item`'s preferred-player logic for an absolute path.
  `create_playlist` is not reusable: it takes source indices, re-derives
  paths from the open hub, writes a fixed `temp.pls`, and
  `open_with_default_app` is private.
- .pls encoding: write UTF-8. Before shipping, verify with a Japanese file
  name in a manual step; if the external player cannot read it, fall back to
  a UTF-8 `.m3u8` written next to it (same launcher).
- All styling through `app.css` tokens/classes; the panel follows the
  `.popover` pattern.
- Thumbnails are copied (best effort) into the app config dir at add time
  (`playlist-thumbs/<hash>.jpg`), because the media protocol only resolves
  the open hub (`protocol.rs`, `media_resolver.rs`). A failed copy shows a
  placeholder tile.

## Approaches considered

- **A. Global `playlists.json` in the config dir (chosen).** Cross-hub by
  construction, survives hub moves as stale-path rows, no format changes.
- **B. Playlists inside each hub (.vha2).** Cannot cross hubs; rejected by
  the requirement.
- **C. One .pls file per playlist.** Player-readable and simple, but .pls
  carries no pin flag, no notes, weak editing, and the list UI would parse
  files. Rejected as storage; .pls stays the playback export.

## Design

### Data

```
playlists.json
{
  "version": 1,
  "playlists": [
    {
      "id": "<uuid-ish string>",
      "name": "お気に入り集",
      "pinned": false,
      "items": [
        { "hubPath": "C:\\hubs\\a.vha2", "partialPath": "videos",
          "fileName": "clip.mp4", "hash": "abc...", "addedAt": 1700000000,
          "path": "D:\\videos\\clip.mp4", "title": "clip.mp4",
          "kind": "video" }
      ]
    }
  ]
}
```

- Item identity = the absolute `path` (case-insensitive on Windows). The
  hub context (`hubPath`, `hash`, `title`) of the first add is kept for
  display. Adding an existing item is a no-op (the menu entry shows ✓).
- `path` (absolute media path), `title` (display name) and `kind`
  (`video` / `photo`) are captured at add time, while the hub is open -
  nothing re-reads foreign hub files to render or play a row.
- `hash` lets the list find `<hub dir>/vha-<hubName>/thumbnails/<hash>.jpg`.
- Missing media: the row renders dimmed with a "見つかりません" note and
  is skipped by ▶ (with a count in the confirmation note).

### UI

Top bar, next to the hub buttons (same height, `.btn`):
`プレイリスト ▾` opens a popover panel:

```
┌─────────────────────────────┐
│ プレイリスト                    │
│ ─────────────────────────── │
│ 📌 ★ お気に入り集    12本  ▶ ✎ 🗑 │
│    📌 あとで見る      34本  ▶ ✎ 🗑 │
│      旅行動画         8本  ▶ ✎ 🗑 │
│ ─────────────────────────── │
│ ＋ 新しいプレイリスト             │
└─────────────────────────────┘
```

- Row click opens the playlist detail (same panel, back header): item rows
  with thumbnail, title, hub name, ↑ ↓ ✕ per row, and the same ▶.
- 📌 toggles pinned; pinned rows sort first, then by manual order.
- ✎ renames inline (`.field`), 🗑 deletes with a confirm.
- ▶ plays the playlist; disabled when empty.

Context menu integration: a プレイリストに追加… section listing playlists
with ✓ state (added to all selected items), plus ＋ 新規作成.

### Copy

- Removing one entry from a playlist is 「プレイリストから外す」 - it never
  deletes the media file.
- Deleting a playlist is 「プレイリストを削除」 with the confirmation
  「プレイリスト『{name}』を削除しますか？（動画ファイルは削除されません）」.
- Media deletion is not offered from the playlist screen (a non-goal); the
  context menu keeps its own clearly labeled 「削除」 for that.

### Behavior

- Click item -> launch the stored absolute `path` externally (preferred
  player when configured, else the OS handler). Launch-only: no play
  counters are updated. Photos use the OS handler.
- ▶ -> collect absolute paths of found items in order -> .pls -> external
  player. Confirmation note when items were skipped.
- Reorder: ↑/↓ buttons swap items (drag is a later enhancement).
- Playlists load once at startup and save on every mutation (atomic write).

### CSS

New section: `.playlist-panel` (reuses `.popover`), `.playlist-row`
(flex, pinned first via order), `.playlist-row.is-missing` (opacity .6),
`.playlist-item-row`, `.playlist-thumb` (`.thumb-sm` reuse), `.playlist-pin`
(icon button; `.is-pinned` `--accent`), `.playlist-empty`.

### Gates and tests

- Unit tests for the pure model: add dedupe, remove, reorder (clamp at the
  ends), pin sort, missing-path filtering for ▶, .pls line generation.
- Gate `task23-playlists.ps1`: create a playlist, add two videos from two
  hub copies, pin it, reorder, play (assert the .pls file content), delete.

## Slices

1. Model + storage (`playlists.json`, pure helpers, unit tests).
2. Panel shell: top-bar button, list, pin, create/rename/delete.
3. Playlist detail: items, remove, reorder, play ▶ and single click.
4. Context-menu integration (add to playlist / new).
5. Thumbnails + missing-path handling.
6. Gate + screenshots.

## Decisions from the builder check (controller rulings)

1. **Item resolution.** The item record stores everything needed at add
   time (`path`, `title`, `kind`, `hash`, `hubPath`, `partialPath`,
   `fileName`). No foreign hub file is re-read for rendering or playing;
   "missing" means the absolute `path` no longer exists.
2. **Click semantics.** Both single click and ▶ are launch-only: no
   `timesPlayed` / `lastPlayed` mutation and no hub save (the
   `play_group_at` precedent). Single click uses the preferred player when
   configured, else the OS handler. ▶ writes the .pls and hands it to the
   same launcher. Photos play through the OS handler and are skipped by ▶
   with a count note.
3. **Storage failures mirror settings.** A failed load sets a flag that
   blocks saving (a malformed file is never overwritten) and shows the
   error in the panel; viewing keeps working from in-memory state. A failed
   save keeps the in-memory state and surfaces the error.
4. **Stacked on the context menu.** The playlists plan executes after the
   context-menu plan and reuses its `ContextTarget`, menu and confirm
   dialog; slice 4 assumes the menu exists.

## Decisions from the gap check (controller rulings)

1. **State ownership.** The playlist signals live in `app.rs` beside the
   other app state and are threaded into `home.rs` like the rest; the
   startup load happens in `app.rs`.
2. **Name rules.** Names are trimmed; empty names are rejected (rename to
   empty reverts). Duplicate names get a " (2)" suffix. No length or size
   caps in v1.
3. **Concurrency.** The app is single-instance (forwarding exists); a
   hand-edited file is last-writer-wins - documented, not locked.
4. **Keyboard.** The panel is reachable by Tab through its button; Esc
   closes it. Arrow-key navigation is deferred.
5. **Hub switch** keeps the panel open: thumbnails are local copies, so
   nothing depends on the open hub.
6. **Hub move/relink** is deferred: rows stay dimmed until the path exists
   again (the stored `hubPath` is display metadata only).
7. **Photo-only playlist:** ▶ is disabled when no playable video exists.
8. **Localization:** new strings are Japanese, like the rest of the desktop UI.
9. **"Missing"** means the absolute `path` does not exist; a missing
   thumbnail is only a placeholder, never "missing".

## What is left to the builder

- Exact popover sizing/clamping (reuse the context menu's clamp helper).
- Backup naming and lock strategy for the atomic `playlists.json` write.
