# Phase 3 Slice 12 — Timestamp Seek & Filmstrip Scrub Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Thread thumbnail position through the home open path so preferred-player launches seek (gated by `openAtTimestamp`), and add hover pan scrubbing to Filmstrip rows.

**Architecture:** `on_open` carries `(index, Option<usize>)` thumb index from scrub/pan fractions; App computes seek time with Angular's formula and reuses `persons.rs` `seek_args_for_player`/`join_player_args` when the toggle is on. Filmstrip rows switch from static `<img>` to the background-div pan trick gated by `hoverScrub`.

**Tech Stack:** Rust / Dioxus 0.7.10 / core `open_media_at_timestamp` (unchanged)

**Spec:** `docs/superpowers/specs/2026-12-14-phase3-slice12-seek-scrub-design.md`

## Global Constraints

- Dioxus **0.7.10** fixed; fork untouched; **zero `crates/vha-core` changes**.
- Baselines: desktop 267 passed; root workspace 65 passed / 2 ignored; exactly 2 baseline warnings.
- GUI on copies only; VLC launch on a designated copy is acceptable open-proof (closed immediately); original SHAs guarded; never scan `Downloads\aniota`.
- Disk check before builds; no package-wide `cargo fmt`; commits via `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com"`.

## Review Focus

- Seek applied when `openAtTimestamp` is off, or with the wrong formula (thumb 0 must yield 0; divisor is `screens + 1`).
- Thumb index from fraction off-by-one at boundaries (frac 1.0 clamps to last).
- Persons/photo open paths changed by the `on_open` signature change (must stay byte-behavior identical).
- Filmstrip pan breaking click-to-open or Ctrl+Shift defaultScreen on strips.

---

### Task 1: Thumb-index threading + seek gating

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (on_open signature + call sites: thumbnail dblclick passes scrub index, Play button passes None)
- Modify: `apps/vha-desktop/src/app.rs` (`open_hub_item` signature + seek computation + toggle read)

**Interfaces:**
- Consumes: `persons.rs` `seek_args_for_player(player, template, t_secs) -> Vec<String>` and `join_player_args` (verify exact names/signatures); existing `open_media_at_timestamp` call shape.
- Produces:
  - `pub(crate) fn seek_time_for_thumb(duration: f64, screens: u64, thumb: Option<usize>) -> f64` in `home.rs` (or app.rs — pick home.rs next to scrub helpers and document): None or Some(0) ⇒ 0.0; screens==0 ⇒ 0.0; else `duration / (screens+1) * (thumb+1)`.
  - `on_open: EventHandler<(usize, Option<usize>)>` threaded HomeView→App; details Play button sends `(index, None)`; thumbnail dblclick sends current scrub-derived index (`scrub_thumb_index` — reuse existing fraction→index helper if present, else add `thumb_index_from_frac(frac, screens)` clamped, unit-tested incl. frac=1.0).
  - App `open_hub_item(index, thumb)`: preferred-player branch computes `t = seek_time_for_thumb(...)`; args string = if `openAtTimestamp` toggle on (read from settings Signal via existing toggle helper, default false) → `join_player_args(seek_args_for_player(player, template, t))` else template verbatim. Photo branch and default-app branch unchanged. Persons `play_group_at` untouched.

- [ ] **Step 1: Write failing tests** (seek_time matrix incl. thumb0/screens0, thumb_index_from_frac boundaries, gating decision helper if factored).
- [ ] **Step 2: Run, confirm failure.**
- [ ] **Step 3: Implement** threading + gating.
- [ ] **Step 4: Run both suites** green.
- [ ] **Step 5: Commit** — `feat(desktop): seek preferred player to clicked thumbnail position`.

### Task 2: Filmstrip-row scrub + toggle reads

**Files:**
- Modify: `apps/vha-desktop/src/home.rs` (Filmstrip row background pan + hoverScrub gate)
- Modify: `apps/vha-desktop/src/settings.rs` (`openAtTimestamp`, `hoverScrub` rows)
- Modify: `apps/vha-desktop/src/app.rs` (thread toggle bools if App reads them)

**Interfaces:**
- Consumes: Task 1 thumb-index plumbing (Filmstrip click passes pan-derived index).
- Produces:
  - Filmstrip rows: background div with `filmstrips/<hash>.jpg`, `background-size: {screens*100}% 100%` when `hoverScrub` on (else static first-frame sizing matching current `<img>`), `background-position-x: {frac*100}%` from row-hover fraction (`element_coordinates().x / row_width` — row width via element-relative x clamped 0..1; document the fraction derivation). Photo rows: single frame, pan no-op naturally (screens=1).
  - Filmstrip click thumb index = `thumb_index_from_frac(frac, screens)`; Ctrl+Shift+click uses the same fraction (existing gesture wiring).
  - Settings rows: `openAtTimestamp` (default false), `hoverScrub` (default true) via existing commit pattern; App reads threaded like other toggles.

- [ ] **Step 1: Implement.** Run both suites (add pan-fraction tests if factored).
- [ ] **Step 2: Commit** — `feat(desktop): add filmstrip hover scrub and seek toggles`.

### Task 3: GUI verification + record

**Files:**
- Create: `apps/vha-desktop/gate-regression/task20-seek-scrub.ps1`
- Modify: `tools/dioxus-spike/GATE_RESULTS.md` (Phase 3 slice-12 record)

**Interfaces:**
- Consumes: Tasks 1–2 exe; fresh wizard hub (designated copies); VLC expected on machine (task18 launched it — script locates vlc.exe via PATH/registry/common paths and records path; if absent, leg records SKIP-ENV honestly).

- [ ] **Step 1: Write + run**: Filmstrip view: hover right side ⇒ strip pans (pixel diff vs left-hover screenshot); Ctrl+Shift+click right side ⇒ disk `defaultScreen` equals expected index from fraction (script computes from click coords); seek leg: Settings COPY sets `preferredVideoPlayer`=vlc path + `openAtTimestamp` ON ⇒ dblclick right side of thumbnail ⇒ VLC window titled with the item appears (close it; timesPlayed incremented on disk); toggle OFF ⇒ dblclick still opens VLC (template path) — record both; Thumbnail regression; clean ×; SHA guards.
- [ ] **Step 2: Record + commit** — `docs(spike): record phase 3 seek scrub verification`.

## Self-Review

- Spec coverage: Goals 1–4 → Tasks 1–2, verification Task 3.
- Step scan: signatures pinned; VLC-location fallback explicit.
- Type consistency: `seek_time_for_thumb`/`thumb_index_from_frac` defined Task 1, consumed Task 2.
- Review Focus: formula tests (Task 1), gating matrix tests, pan observation + defaultScreen disk proof (Task 3), persons/photo paths untouched (existing suites).
