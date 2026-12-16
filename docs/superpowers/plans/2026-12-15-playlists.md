# Cross-Hub Playlists Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Named, pinnable, reorderable playlists that span hubs, listed from a top-bar button, filled from the context menu, and played one item at a time or as a .pls handed to the external player.

**Architecture:** A new `apps/vha-desktop/src/playlists.rs` module owns the model, storage (atomic `playlists.json` beside settings) and pure helpers. `app.rs` owns the playlist signals and threads them into `home.rs`, which renders a popover panel in the top bar and the context-menu section. Playback reuses the preferred-player launch logic through a small absolute-path helper.

**Tech Stack:** Rust, Dioxus 0.7.10 (desktop), serde_json, plain CSS tokens, PowerShell gate scripts.

**Spec:** `docs/superpowers/specs/2026-12-15-playlists-design.md`

**Dependency:** Task 5 integrates with the context menu, so the context-menu plan (`docs/superpowers/plans/2026-12-15-context-menu-multiselect.md`) must be complete first. Tasks 1-4 and 6 of this plan stand alone.

## Global Constraints

- Applies to `apps/vha-desktop` only; the Angular app in `src/` is untouched.
- No new crates.
- `playlists.json` lives beside `settings.json` (the core `settings_directory` resolution, portable mode included), is written atomically with a `.bak` backup, and is never overwritten after a failed load.
- Item identity is the absolute `path` (case-insensitive); duplicates are no-ops.
- Thumbnails are copied at add time into `<config>/playlist-thumbs/<hash>.jpg`; no foreign-hub reads at display time.
- Copy rules: removing an entry is 「プレイリストから外す」; deleting a playlist is 「プレイリストを削除」 with 「（動画ファイルは削除されません）」 in the confirmation; media deletion is not offered here.
- Launch-only playback: no `timesPlayed`/`lastPlayed` updates.
- ▶ writes UTF-8 .pls; if the external player cannot read a Japanese name, the documented fallback is a UTF-8 .m3u8 (manual check step in Task 3).
- New UI strings are Japanese, like the rest of the desktop UI.
- Styling only through app.css classes and tokens.

## Review Focus

1. **Data loss on a malformed playlists.json** - a failed load must block saving. Pinned by Task 1's `load_failed_blocks_save` behavior test.
2. **Japanese file names in .pls** - encoding breaks only with non-ASCII paths. Pinned by Task 3's `pls_contents` unit test with a Japanese path and its manual player check step.
3. **Duplicate entries via two hubs** - identity by path. Pinned by Task 1's dedupe test.
2. **Index drift in the item list** - reorder/remove by index after a sort. Pinned by Task 2's reorder-by-id helper test.
5. **Playlist panel leaking state across hub switches** - thumbnails are local copies so nothing depends on the open hub; the panel must still not hold stale Rust indices. Pinned by Task 4's manual hub-switch check.

---

### Task 1: Model, storage and pure helpers

**Files:**
- Create: `apps/vha-desktop/src/playlists.rs`
- Modify: `apps/vha-desktop/src/main.rs` (add `mod playlists;`)

**Interfaces:**
- Produces:
  - `pub struct PlaylistItem { pub hub_path: String, pub partial_path: String, pub file_name: String, pub hash: String, pub path: String, pub title: String, pub kind: String, pub added_at: u64 }` (serde, camelCase field names matching the spec's JSON)
  - `pub struct Playlist { pub id: String, pub name: String, pub pinned: bool, pub items: Vec<PlaylistItem> }`
  - `pub struct PlaylistsFile { pub version: u32, pub playlists: Vec<Playlist> }` with `impl Default` (version 1, empty)
  - `pub fn playlists_path(settings_dir: &Path) -> PathBuf`
  - `pub fn load_playlists(path: &Path) -> Result<PlaylistsFile, String>` (missing file = default; parse error = Err)
  - `pub fn save_playlists(path: &Path, data: &PlaylistsFile) -> Result<(), String>` (atomic: write `.tmp`, back up the previous file to `.bak`, replace)
  - `pub fn add_item(file: &mut PlaylistsFile, playlist_id: &str, item: PlaylistItem) -> bool`
  - `pub fn remove_item(file: &mut PlaylistsFile, playlist_id: &str, path: &str) -> bool`
  - `pub fn move_item(file: &mut PlaylistsFile, playlist_id: &str, index: usize, delta: isize) -> bool`
  - `pub fn sorted_indices(playlists: &[Playlist]) -> Vec<usize>` (pinned first, stable)
  - `pub fn unique_name(wanted: &str, existing: &[&str]) -> String` (trim; empty -> "プレイリスト"; duplicates -> " (2)")

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn add_dedupes_by_path_case_insensitive() {
    let mut f = PlaylistsFile::default();
    let p = Playlist { id: "a".into(), name: "A".into(), pinned: false, items: vec![] };
    f.playlists.push(p);
    let item = |path: &str| PlaylistItem { hub_path: "h".into(), partial_path: "v".into(), file_name: "x.mp4".into(), hash: "k".into(), path: path.into(), title: "x".into(), kind: "video".into(), added_at: 0 };
    assert!(add_item(&mut f, "a", item("C:\\v\\x.mp4")));
    assert!(!add_item(&mut f, "a", item("c:\\v\\X.MP4"))); // same file, different case
    assert_eq!(f.playlists[0].items.len(), 1);
}

#[test]
fn move_item_clamps_at_the_ends() {
    let mut f = PlaylistsFile::default();
    f.playlists.push(Playlist { id: "a".into(), name: "A".into(), pinned: false, items: vec![] });
    for n in ["1", "2", "3"] { add_item(&mut f, "a", item_with_path(n)); }
    assert!(!move_item(&mut f, "a", 0, -1));
    assert!(move_item(&mut f, "a", 2, -1));
    assert_eq!(paths(&f), vec!["1", "3", "2"]);
    assert!(!move_item(&mut f, "a", 2, 1));
}

#[test]
fn sorted_indices_pins_first_stably() {
    let a = Playlist { id: "a".into(), name: "a".into(), pinned: false, items: vec![] };
    let b = Playlist { id: "b".into(), name: "b".into(), pinned: true, items: vec![] };
    let c = Playlist { id: "c".into(), name: "c".into(), pinned: false, items: vec![] };
    assert_eq!(sorted_indices(&[a.clone(), b.clone(), c.clone()]), vec![1, 0, 2]);
}

#[test]
fn unique_name_trims_and_suffixes() {
    assert_eq!(unique_name("  ", &[]), "プレイリスト");
    assert_eq!(unique_name(" A ", &["A"]), "A (2)");
}

#[test]
fn load_missing_is_default_and_malformed_is_err() {
    let dir = std::env::temp_dir().join("vha-playlists-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("playlists.json");
    let _ = std::fs::remove_file(&path);
    assert_eq!(load_playlists(&path).unwrap().playlists.len(), 0);
    std::fs::write(&path, "{not json").unwrap();
    assert!(load_playlists(&path).is_err());
}

#[test]
fn save_keeps_a_backup_and_roundtrips() {
    let dir = std::env::temp_dir().join("vha-playlists-test2");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("playlists.json");
    let mut f = PlaylistsFile::default();
    f.playlists.push(Playlist { id: "a".into(), name: "A".into(), pinned: true, items: vec![] });
    save_playlists(&path, &f).unwrap();
    save_playlists(&path, &f).unwrap();
    assert!(path.with_extension("json.bak").exists());
    assert_eq!(load_playlists(&path).unwrap().playlists[0].name, "A");
}
```

(`item_with_path`/`paths` are tiny local test helpers.)

- [ ] **Step 2: Run them to verify they fail**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml playlists`
Expected: FAIL - module not found / functions undefined.

- [ ] **Step 3: Implement the module**

Serde structs with `#[serde(rename_all = "camelCase")]`; `add_item` compares `path.to_lowercase()`; `move_item` swaps when both indices are in range; `save_playlists` copies the old file to `<name>.json.bak` before replacing via a temp file + rename; `load_playlists` returns `Default` for a missing file and `Err(format!("playlists.json を読み込めませんでした: {e}"))` on parse errors.

- [ ] **Step 4: Run the tests**

Run: `cargo test --manifest-path apps/vha-desktop/Cargo.toml playlists`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add apps/vha-desktop/src/playlists.rs apps/vha-desktop/src/main.rs
git commit -m "feat(desktop): playlist model, storage and pure helpers"
```

---

### Task 2: Playlist signals and panel shell

**Files:**
- Modify: `apps/vha-desktop/src/app.rs` (state near the settings signals ~940-1000; event routing is not involved)
- Modify: `apps/vha-desktop/src/home.rs` (top bar ~3350-3450; panel render near the color-picker popover)
- Modify: `apps/vha-desktop/assets/app.css` (new Playlists section)

**Interfaces:**
- Consumes: `playlists::{PlaylistsFile, load_playlists, save_playlists, playlists_path, sorted_indices, unique_name}` (Task 1).
- Produces: `playlists: Signal<PlaylistsFile>`, `playlists_load_failed: Signal<bool>`, `playlist_panel_open: Signal<bool>`; CSS `.playlist-panel`, `.playlist-row`, `.playlist-row.is-pinned`, `.playlist-empty`, `.playlist-header`; the top-bar button `プレイリスト`.

- [ ] **Step 1: Load at startup (app.rs)**

After the settings load, resolve the settings directory the way `VhaState` does (portable env var else `dirs::config_dir().join("video-hub-app-2")` - read `crates/vha-core/src/state.rs:58-66`), then `load_playlists(&playlists_path(&dir))`: on Ok set the signal, on Err set `playlists_load_failed` and keep the default.

- [ ] **Step 2: CSS**

`.playlist-panel` (compose `.popover` values: surface, border, `--r-md`, `--shadow-2`, padding `--sp-2`, min-width 280px), `.playlist-row` (flex row, gap `--sp-2`, padding `--sp-1 var(--sp-2)`, radius `--r-sm`, `:hover` `--surface-2`), `.playlist-row.is-pinned` (pin icon `--accent`), `.playlist-header` (muted, `--fs-sm`), `.playlist-empty` (muted italic).

- [ ] **Step 3: Top-bar button and list**

`button { class: "btn", onclick: toggle playlist_panel_open, "プレイリスト" }` beside the hub buttons. When open, render `.playlist-panel` anchored under it (reuse the clamp helper from the context-menu work if available, otherwise a fixed offset): one row per `sorted_indices` entry showing 📌 when pinned, the name, the item count (「{n}本」), and buttons: pin toggle, rename (inline `.field`), delete (confirm dialog 「プレイリスト『{name}』を削除しますか？（動画ファイルは削除されません）」), open (Task 4). A footer row 「＋ 新しいプレイリスト」 creates one with `unique_name("", existing)`.

- [ ] **Step 4: Persist every mutation**

One helper `fn persist_playlists(file: &PlaylistsFile, playlists: &mut Signal<PlaylistsFile>, load_failed: bool, error_note: &mut Signal<String>)`: if `load_failed` set the error note 「playlists.json を読み込めなかったため保存できません」; else `save_playlists` and surface a failure in the note. Every mutation calls it.

- [ ] **Step 5: Verify**

Run: `cargo check --manifest-path apps/vha-desktop/Cargo.toml` then `cargo test --manifest-path apps/vha-desktop/Cargo.toml`
Expected: PASS.
Manual: create a playlist, pin it (moves to the top), rename it, delete it (confirm text mentions the videos are kept), restart the app - it persists.

- [ ] **Step 6: Commit**

```bash
git add apps/vha-desktop/src/app.rs apps/vha-desktop/src/home.rs apps/vha-desktop/assets/app.css
git commit -m "feat(desktop): playlist panel with pin, rename and delete"
```

---

### Task 3: Absolute-path launcher and .pls playback

**Files:**
- Modify: `apps/vha-desktop/src/app.rs` (extract from `open_hub_item` ~840-871)
- Create/modify: `apps/vha-desktop/src/playlists.rs` (`pls_contents` + test)

**Interfaces:**
- Produces: `pub(crate) fn launch_media_path(settings: &Value, path: &str, args_template: &str) -> Result<(), String>` in app.rs; `pub fn pls_contents(paths: &[String]) -> String` in playlists.rs (`[playlist]\nNumberOfEntries=N\nFile1=...\nVersion=2\n`).

- [ ] **Step 1: Failing .pls test**

```rust
#[test]
fn pls_contents_keeps_japanese_paths_in_order() {
    let s = pls_contents(&["C:\\動画\\あ.mp4".to_string(), "D:\\b.mp4".to_string()]);
    assert!(s.starts_with("[playlist]"));
    assert!(s.contains("NumberOfEntries=2"));
    assert!(s.contains("File1=C:\\動画\\あ.mp4"));
    assert!(s.contains("File2=D:\\b.mp4"));
    assert!(s.contains("Version=2"));
}
```

- [ ] **Step 2: Run it to verify it fails** - `cargo test --manifest-path apps/vha-desktop/Cargo.toml pls_contents` → FAIL, not defined.

- [ ] **Step 3: Implement `pls_contents`** - join lines with `\r\n`, UTF-8 output.

- [ ] **Step 4: Extract `launch_media_path`**

Move the preferred-player / OS-handler branch from `open_hub_item` into the helper (same behavior, same settings pointers `/appState/preferredVideoPlayer`, `/appState/videoPlayerArgs`), have `open_hub_item` call it, and keep the counter update in `open_hub_item` only.

- [ ] **Step 5: Write the .pls and launch**

`fn play_playlist(playlist: &Playlist, settings: &Value) -> Result<(), String>`: collect existing paths, write `<config>/playlist-play.pls` (UTF-8), call `launch_media_path(settings, pls_path, args_template)`, return a note when items were skipped.

- [ ] **Step 6: Verify**

Run: full suite. Manual: with a playlist of 2 videos, ▶ opens the external player with both queued; a Japanese-named video plays (if not, the documented fallback is .m3u8).

- [ ] **Step 7: Commit**

```bash
git add apps/vha-desktop/src/app.rs apps/vha-desktop/src/playlists.rs
git commit -m "feat(desktop): launch absolute media paths and playlist .pls"
```

---

### Task 4: Playlist detail view (items, remove, reorder, play)

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (panel render from Task 2)
- Modify: `apps/vha-desktop/assets/app.css`

**Interfaces:**
- Consumes: `playlists::{remove_item, move_item, ...}`, `play_playlist` (Task 3), `launch_media_path` (Task 3).
- Produces: `open_playlist: Signal<Option<String>>`; CSS `.playlist-item-row`, `.playlist-thumb`, `.playlist-missing`.

- [ ] **Step 1: Detail render**

When `open_playlist` is `Some(id)`: a back row 「‹ 一覧へ」, the playlist name, and the ▶ button (disabled when no playable video), then one row per item: thumbnail (Task 5), title, hub name (file stem of `hubPath`), and buttons ↑ ↓ ✕ (`title: "プレイリストから外す"`). Clicking the row launches the item (`launch_media_path` with the stored absolute path).
Item rows and reorder/remove act by `path`, not by list index.

- [ ] **Step 2: CSS** - as in the spec section.

- [ ] **Step 3: Verify**

Run: full suite.
Manual: add 3 items, reorder with ↑↓, click one (external player opens it), remove one ✕ (「プレイリストから外す」 tooltip; the file still exists), press ▶ (2 queued), switch hubs while the panel is open (rows still render).

- [ ] **Step 4: Commit**

```bash
git add apps/vha-desktop/src/home.rs apps/vha-desktop/assets/app.css
git commit -m "feat(desktop): playlist detail with reorder, remove and play"
```

---

### Task 5: Add to playlist from the context menu + thumbnail copy

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (context menu section from the context-menu plan)
- Modify: `apps/vha-desktop/src/playlists.rs` (`copy_thumbnail` helper)
- Modify: `apps/vha-desktop/assets/app.css` if needed

**Interfaces:**
- Consumes: `context_menu: Signal<Option<ContextTarget>>` (context-menu plan Task 2), `menu_targets` (its Task 5), `playlists`, `add_item`, `persist_playlists`.
- Produces: `pub fn copy_thumbnail(source: &Path, dest_dir: &Path, hash: &str) -> Result<PathBuf, String>`.

- [ ] **Step 1: Failing test for `copy_thumbnail`**

```rust
#[test]
fn copy_thumbnail_writes_under_the_dest_dir() {
    let dir = std::env::temp_dir().join("vha-playlist-thumb");
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("s.jpg");
    std::fs::write(&src, b"x").unwrap();
    let dest = dir.join("out");
    let p = copy_thumbnail(&src, &dest, "abc").unwrap();
    assert_eq!(p, dest.join("abc.jpg"));
    assert!(p.exists());
    assert!(copy_thumbnail(&dir.join("missing.jpg"), &dest, "abc").is_err());
}
```

- [ ] **Step 2: Run it to verify it fails** → not defined.

- [ ] **Step 3: Implement `copy_thumbnail`** - `create_dir_all(dest)`, `fs::copy(source, dest.join(format!("{hash}.jpg")))`, skip when the destination already exists.

- [ ] **Step 4: Menu section**

In the context menu below the tags: header 「プレイリストに追加…」, one row per playlist with ✓ when every target's path is already in it (click adds the missing ones via `add_item`), and 「＋ 新規作成」 creating a playlist and adding. On add, for each target resolve the source thumbnail `<hub asset folder>/thumbnails/<hash>.jpg` (the asset folder is `state.current_hub()?.asset_folder` at that moment) and `copy_thumbnail` it best-effort.

- [ ] **Step 5: Verify**

Run: full suite. Manual: right-click a video → add it to a playlist → it appears in the panel with its thumbnail; adding it twice is a no-op with ✓ shown.

- [ ] **Step 6: Commit**

```bash
git add apps/vha-desktop/src/home.rs apps/vha-desktop/src/playlists.rs
git commit -m "feat(desktop): add videos to playlists from the context menu"
```

---

### Task 6: Gate script and screenshots

**Files:**
- Create: `apps/vha-desktop/gate-regression/task23-playlists.ps1`

**Interfaces:**
- Consumes: the built exe, a hub copy (follow `task17-metadata.ps1`), `%APPDATA%\video-hub-app-2\playlists.json`.

- [ ] **Step 1: Write the gate**

Back up any real `playlists.json` first and restore it in `finally`. Then: open the hub, right-click a tile, add to a new playlist, open the panel, assert the row shows 「1本」, pin it, add a second video, reorder, click ▶ and assert the generated `playlist-play.pls` lists two files in order, remove one item, delete the playlist (assert the files still exist), and capture light+dark screenshots to `gate-regression/ui-redesign/task23-playlists-light.png` / `-dark.png`.

- [ ] **Step 2: Run it**

Run: `cargo build --manifest-path apps/vha-desktop/Cargo.toml` then `pwsh -File apps/vha-desktop/gate-regression/task23-playlists.ps1`
Expected: PASS (`SUMMARY pass=True`) and the user's real `playlists.json` restored byte-identical.

- [ ] **Step 3: Commit**

```bash
git add apps/vha-desktop/gate-regression/task23-playlists.ps1 apps/vha-desktop/gate-regression/ui-redesign/task23-playlists-light.png apps/vha-desktop/gate-regression/ui-redesign/task23-playlists-dark.png
git commit -m "test(desktop): playlists gate and screenshots"
```
