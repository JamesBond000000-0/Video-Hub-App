# Phase 3 Slice 12 — Timestamp Seek & Filmstrip Scrub (Dioxus Desktop) Design

Date: 2026-12-14
Branch: `dioxus-migration-wip`
Spec basis: `docs/HANDOVER.md` Phase 3 order item 4, sub-slice ⑤ (seek + filmstrip-row scrub), closing the HANDOVER residual "preferred-player timestamp seek args dropped (opens at 0)".

## Intent

Two small home behaviors remain: (1) clicking a thumbnail/filmstrip position
should open the preferred player **at that timestamp** (Angular
`getVideoPlayerArgs` gated by `openAtTimestamp`), and (2) Filmstrip rows
should pan/scrub on hover like Angular's filmstrip view. The Dioxus shell
currently drops the seek token entirely (`open_hub_item` passes the raw
`videoPlayerArgs` template) and renders Filmstrip rows as static images.
The seek-arg construction (`seek_args_for_player` + `join_player_args`)
already exists from the Persons slice and is reused.

## Goals

1. **Thumb-index threading:** grid open paths carry an optional thumb index:
   - Thumbnail dblclick: index from current hover scrub fraction
     (`floor(frac × screens)`, clamped).
   - Filmstrip click: index from pan fraction (Goal 2).
   - Details-pane Play button / keyboard open: no index (time 0, current
     behavior).
   The `on_open` callback signature gains the thumb index
   (`EventHandler<(usize, Option<usize>)>` or equivalent); persons/photo
   paths unchanged.
2. **Seek computation (Angular parity):**
   `time = if thumb_index > 0 { duration / (screens + 1) × (thumb_index + 1) } else { 0 }`
   (thumbIndex 0 is falsy in Angular ⇒ 0 — preserved).
   When `openAtTimestamp` toggle is on AND a preferred player is set:
   args = `seek_args_for_player(player, videoPlayerArgs, time)` joined via
   existing `join_player_args`. When the toggle is off: template args only
   (today's behavior). No preferred player ⇒ default-app path unchanged.
   `timesPlayed` increment semantics unchanged (home Play/dblclick path).
3. **Filmstrip-row scrub:** Filmstrip rows render as background-div strips
   (like the Thumbnail hover trick): `background-size: {screens × 100}% 100%`
   relative pan by hover fraction — `background-position-x: {frac}%` —
   gated by the `hoverScrub` toggle (default true; when off, static first
   frame). Pan fraction derives from `element_coordinates().x` relative to
   the row element (no measured container width needed; recorded deviation
   from Angular's pixel formula, visually equivalent pan).
   Click thumb index = `floor(frac × screens)` clamped (Angular
   `indexToShow` formula).
4. **Settings:** `openAtTimestamp` (default false) and `hoverScrub`
   (default true) toggle rows in Settings (existing commit pattern);
   reads threaded to App/Home like other toggles. `returnToFirstScreenshot`
   and `thumbAutoAdvance` remain unimplemented (documented; slice-11 hover
   already resets on enter).

## Non-goals

- Changing Persons face-chip seek (already always-seeks, correct as-is).
- VLC/MPC-specific GUI argv verification (unit-tested arg construction +
  launched-file proof instead; see Verification).
- Any core change (`open_media_at_timestamp` already accepts the args string).

## Constraints

- Dioxus 0.7.10 fixed; fork untouched; zero `crates/vha-core` changes.
- Baselines: desktop 267 passed; root workspace 65 passed / 2 ignored;
  exactly 2 baseline warnings.
- GUI verification on copies only; launching the machine's VLC on a
  designated copy is acceptable open-proof (closed immediately after);
  original SHAs guarded; never scan `Downloads\aniota`.
- Disk check before builds; mandated `-c` commit identity; no
  package-wide `cargo fmt`.

## Verification shape

- Unit tests: time computation (thumb 0 ⇒ 0, thumb>0 formula, screens 0/1
  guards), seek gating matrix (toggle on/off × player set/unset),
  thumb-index-from-fraction clamping, Filmstrip pan fraction math.
- GUI: Filmstrip hover right side ⇒ strip pans (pixel diff) and
  Ctrl+Shift+click there sets `defaultScreen` to the expected index
  (disk); with `openAtTimestamp` ON and preferred player = VLC (found on
  PATH/machine), dblclick right side of a thumbnail ⇒ VLC opens the right
  file (title) and is closed by the script; toggle OFF ⇒ still opens
  (template-only path); Thumbnail regression intact.
