# Phase 3 Slice 5 — Photo Viewer (Dioxus Desktop) Design

Date: 2026-12-14
Branch: `dioxus-migration-wip`
Spec basis: `docs/HANDOVER.md` Phase 3 order item 3 (photo viewer support).

## Intent

Photos (`kind:"photo"` elements) are first-class in core: metadata extraction,
thumbnail/filmstrip/preview generation, and the `previews` protocol kind all
exist. The Dioxus shell drops `kind` in `map_images`, so photos render as
broken videos (Clips hover requests a nonexistent mp4), show `0:00` duration,
launch in the preferred video player with a `timesPlayed` increment, and have
no viewer. This slice ports Angular's built-in photo lightbox and corrects
the photo-specific shell behaviors. No core changes are needed.

## Goals

1. **Kind plumbing:** `GridItem` gains `is_photo: bool` from `element.kind ==
   "photo"` in `map_images` (unit-tested with JSON literals).
2. **Photo lightbox** (`photo_viewer.rs` overlay in the shell, opened from
   the grid):
   - Image source `previews/<hash>.jpg` via the existing protocol kind.
   - Click toggles zoom: fit-to-window ⇄ actual size (stage scrolls).
   - Prev/next buttons + ArrowLeft/ArrowRight over **all hub photos**
     (`kind=="photo" && !deleted`, master `images` order, wrap-around);
     navigation resets zoom. Position label `"{i+1} / {n}"`.
   - Close: Esc, backdrop click, Close button. Metadata: fileName,
     `width × height`, position.
   - "Open in default app" button via core `open_media_file` on the full
     source path (never the preferred video player).
   - Disconnected-source check is **not** ported (Angular blocks even though
     the preview is hub-local; recorded deviation — the hub-local preview
     needs no source connection).
3. **Open behavior:** `open_hub_item` gains a photo branch *before* the
   Play increment: photos open the lightbox, never increment
   `timesPlayed`/`lastPlayed`, never use the preferred player. The details
   pane Play button for a photo opens the viewer as well.
4. **Grid/details corrections:** Clips-mode hover renders no `<video>` for
   photos (poster image only); details pane hides the duration row for
   photos (and hides the Play-oriented affordances that don't apply).
   Thumbnail/Filmstrip modes need no change (core already produces the
   needed assets).
5. **Settings toggle:** `photoSettings.enabled` checkbox in Settings,
   written via core `photo_settings_updated` + hub-object save (same
   pattern as face settings), disabled without an open hub. Toggling does
   not rescan (next import picks it up — label note), matching Angular.

## Non-goals

- Full/Files/Details view modes (deferred from Phase 2 as before).
- EXIF metadata display, fullscreen API, wheel zoom/pan gestures beyond
  click-toggle zoom.
- Any core/protocol change.

## Constraints

- Dioxus 0.7.10 fixed; fork untouched; zero `crates/vha-core` changes.
- Baselines: desktop 149 passed; root workspace 65 passed / 2 ignored;
  exactly 2 baseline warnings.
- GUI verification asset: ONE still JPEG frame-extracted with ffmpeg from a
  designated-copy mp4 into a **separate** temp folder (user-approved
  2026-12-14; `dioxus-spike-videos` itself stays at exactly 2 mp4s). The
  photo hub is built by importing that still (plus the 2 mp4s) into a fresh
  temp hub with `photoSettings.enabled=true` seeded in the wizard settings
  copy so core import accepts the photo. `Downloads\aniota` never scanned;
  original hub SHA-256 `2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`
  guarded (TEMP-copy precedent).
- Disk check before builds; mandated `-c` commit identity; no
  package-wide `cargo fmt`.

## Verification shape

- Unit tests: `kind` mapping (photo/video/absent), photo-list derivation
  (order, deleted skip, wrap-around index), open-branch decision helper
  (photo ⇒ viewer, no increment), duration-row visibility rule.
- GUI: import still+2 videos → photo appears in grid; hover in Clips mode
  shows no broken video; open photo → lightbox with preview, position
  `1 / 1`, zoom toggle, Esc closes; details shows no `0:00`; `timesPlayed`
  unchanged on disk after viewing; Settings toggle persists to copy
  `.vha2` `photoSettings.enabled`.
