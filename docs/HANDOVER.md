# Handover — Dioxus migration (2026-12-14)

Next session: start here, then read `tools/dioxus-spike/GATE_RESULTS.md`
(entry conditions 1–11 + Phase 2 completion record) and
`docs/superpowers/specs/2026-12-13-dioxus-desktop-migration-design.md`.

## Where things stand

- Local branch **`dioxus-migration-wip`** (not pushed; no PR created).
  All work below is committed on it. The Electron and Tauri shells are
  untouched behaviorally and still build.
- **Phase 0 (spike)** — done. `tools/dioxus-spike/` proves Dioxus Desktop
  viable (`SPIKE_RESULTS.md`: Conditional Go).
- **Phase 1A (entry gates)** — done. Close-save evidence, tray Quit,
  resolver proof, save inventory (`GATE_RESULTS.md`).
- **Phase 1B (core extraction)** — done. `crates/vha-core` (13 modules:
  face, face_cluster, face_infer, handlers, hub, media, media_resolver,
  model_download, photo, settings, sleep, state, storage) in a root Cargo
  workspace with `src-tauri` as shell. Shell boundaries are the
  `EventSink` / `AssetAccess` / `JobCtx` traits in
  `crates/vha-core/src/lib.rs`. All ipc handler bodies live in core
  `handlers.rs`; Tauri `ipc.rs` is adapters only.
- **Phase 2 (MVP shell)** — done. `apps/vha-desktop` (standalone workspace,
  see below) implements: forked close-veto, tray Quit, media protocol
  (Range), home grid (Thumbnail/Filmstrip/Clips, hover scrub/video,
  details, Play), new-hub wizard + import, settings screen with
  save-on-change. Verified end-to-end on hub copies.

## Build / test commands (important quirks)

- Root workspace (core + Tauri shell): `cargo test --workspace`
  → **61 passed / 0 failed / 2 ignored** (ignored exactly
  `face_infer::tests::manual_probe_with_downloaded_sample`,
  `model_download::tests::download_light_pack_end_to_end`).
- Desktop app is a **standalone workspace** (root `[patch]` cannot resolve:
  dioxus-desktop 0.7.10 → wry 0.53.5 pins `webkit2gtk = "=2.0.1"`, conflicting
  with the Tauri stack in one lockfile). Root `Cargo.toml` excludes
  `apps/vha-desktop` and `tools/dioxus-spike`. Always use:
  `cargo build/test --manifest-path apps/vha-desktop/Cargo.toml`
  → desktop tests **62 passed**. `cargo build -p vha-desktop` from root fails.
- All tests in one command: `pwsh scripts/test-all.ps1` runs the root
  workspace, then the desktop workspace, and aggregates the exit codes.
  When `LIBTORCH` is unset it skips the desktop run with a clear message
  instead of failing obscurely.
- Workspace merge re-checked 2026-12-18: still impossible. Adding
  `apps/vha-desktop` to the root workspace makes cargo resolution fail
  with `links` conflicts on **gtk-3** (rfd 0.18 → gtk-sys 0.19 vs
  muda 0.17 → gtk 0.18 → gtk-sys 0.18) and on **webkit2gtk**
  (2.0.1 vs 3.1.0). Cargo resolves the graph for every target, so this
  fails on Windows too, not just Linux.
- UI tests: `dioxus-ssr` 0.7.10 is a dev-dependency of
  `apps/vha-desktop`, so rsx can be rendered to an HTML string and
  asserted without a window. Signal-taking components need a small
  harness component that creates the signals with `use_signal` inside
  the render (see
  `tag_filter_row_renders_chips_and_input_only_when_relevant` in
  `apps/vha-desktop/src/home/filters.rs`).
- Speech-to-text (the `transcribe` feature, enabled by the desktop app)
  needs libtorch: set `$env:LIBTORCH` to a libtorch distribution before
  building or testing `apps/vha-desktop` (the build cannot link
  without it). Dev runs also need `$env:LIBTORCH\lib` on `PATH` so the
  DLLs load; the packaged payload copies them beside the exe instead.
  The ASR model (~0.9 GB) is not bundled: download it from the
  settings screen (stored under
  `<userData>\asr-models\cohere-transcribe-2.0-nano\`), or place the
  four files (`config.json`, `processor_config.json`,
  `tokenizer.json`, `model.safetensors`) there manually.
- Tauri shell build needs the fetched binaries once:
  `bash src-tauri/fetch-ort.sh` and `bash src-tauri/fetch-ffmpeg.sh`
  (use Git Bash: `C:\Program Files\Git\bin\bash.exe`; the `bash` on PATH is WSL).
- Disk: `target/` dirs are huge and regrow. Deleting regenerable
  `target/debug/build`, `target/debug/incremental`, and
  `tools/dioxus-spike/target` is safe and was needed repeatedly.
  Check free space before clean builds.
- Git identity is not configured in this worktree. Commit with:
  `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com" commit ...`

## Decisions that must not be relitigated silently

- **Fork close-veto adopted; hide-to-tray rejected.** Dioxus stays pinned
  at 0.7.10. The vendored patch lives in `third_party/dioxus-desktop/`
  (only `src/app.rs` consultation + `catch_unwind` hardening, and
  `src/desktop_context.rs` handler slot/setter vs pristine 0.7.10).
  Any Dioxus upgrade must re-verify: close-event ordering, muda routing
  (`use_muda_event_handler` is the working path on 0.7.10;
  `use_tray_menu_event_handler` is dead due to muda's write-once handler
  cell), and protocol URL host forms.
- **Tray Quit**: namespaced id (`vha.quit`), normal `MenuItem::with_id`
  only — never the predefined Quit (bypasses the save check).
- **Save-on-change adopted** (Phase 2 shell): settings edits, Play
  increment, and watch toggles save immediately; scan accumulation
  (`new-video-meta`) is the documented snapshot-only exception —
  shutdown loss there persists until close/flush and is accepted as
  rescan-recoverable; debounced scan save is the recommended first
  Phase 3 data-path item.
- **Distribution**: personal use, unsigned (Phase 4). No signing/updater.
- **Test-asset constraints (hard rule from the user)**: videos are ONLY
  the two files in `C:\Users\match\Downloads\aniota\` (Gerrardon
  "Magic Bar" and Jeremy Zucker "comethru", both 1080p h264). For video
  tests, copy ONLY those two into the empty folder
  `C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos\` and
  scan that folder only. Never scan `Downloads\aniota` itself.
  Ask the user before using any additional video.
- **Original test hub is read-only**: `visual-check2\gerrardon.vha2`
  SHA-256 must stay `2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B`.
  Its `inputDirs` points at the wide `aniota` folder — never rescan it;
  verify only against copies (`dioxus-spike-hub`, fresh temp copies).

## 2026-12-25 a11y review fixes

- HIGH 5 findings fixed in `16e2d3b9..1ba93211` (root `lang`, real buttons for
  pointer-only rows/cards/chips, row role `group` where rows hold controls,
  accessible names from visible labels, `aria-pressed`/`aria-current` state).
- MEDIUM/LOW follow-ups fixed after `dd34b6a8`: live regions for progress,
  status and errors; 24px chip action hit areas; language select shows
  translated names; delete confirmation wording matches the delete button;
  filtered-zero empty state with clear-filters action; minimum window size;
  context menu `role="group"`; `.field` on settings selects; full-width
  header rule; narrow-window details-pane cue; toolbar groups; narrow/short
  Home internal scroll and grid height measured against the Home column;
  modal focus trap + focus restore; localized count/range/status/regex
  strings (gates updated to match).
- Remaining (tracked in `docs/DEBT.md`): `aria-current` provisional role on
  grid rows; 320px/200% runtime checks, live keyboard/SR walk, full GUI gate
  re-run.

## 2026-12-25 delete options

- Delete confirmation now offers "ハブから削除" (marks the hub entries
  deleted and saves once via `MetaMutation::RemoveFromHub`; original files
  stay) and "元ファイルも削除（ゴミ箱へ）" (existing core trash loop).
- Multi-select works through the context menu, duplicates panel, and a new
  batch-mode "選択を削除…" button (disabled at zero selection).
- Verified in the real app with a temp copy: hub-only dropped the grid count
  while the mp4 stayed; multi-select file delete moved both temp mp4s to the
  trash and left the remaining item.
- `task22-context-menu.ps1` updated for the new confirmation text and
  original-file button label; gate scripts parse (not executed).
- Desktop tests need `$env:LIBTORCH` pointed at the uv-cached torch
  (`...\uv\cache\archive-v0\<hash>\torch`); `cargo test --manifest-path
  apps/vha-desktop/Cargo.toml --offline` then passes (570).
- Real-machine GUI check (2026-12-25, temp copy in
  `%TEMP%\opencode\a11y-check`, window-only screenshots): empty-filter
  state + clear action, 24px chip hit areas, translated language names and
  `.field` selects, language switch via keyboard, delete confirmation
  wording, context menu, header rule, narrow-window details cue all
  verified. Found and fixed: CSS rule order initially hid the cue; toolbar
  buttons are now grouped; short/narrow Home scrolls internally and the grid
  height is measured against the Home column so the status line no longer
  overlaps.

## Known residuals / deferred minors (Phase 3 inputs)

From the Phase 1A/1B/2 final reviews; details in each phase's
`GATE_RESULTS.md` addenda and commit history:

- **AV residual**: the original cancel→open APPCRASH (0xc0000005, muda
  borrow) was never reproduced after the async-dialog fix (panic form
  fixed and verified; AV form unproven either way). Re-run the
  cancel→open journey after any tray/menu/dialog-touching change;
  dump-symbolicate first if it reproduces.
- Picker races: wizard folder-dialog guard is view-local (remount
  resets it); results applied without screen/importing recheck;
  second open-hub click while dialog open doesn't navigate Home.
- Home grid: no overscan row; `first_row` not reset on search/mode
  change; selection/hover keyed by `hash` (identical copies highlight
  together); thumbnail hover has no video fallback when filmstrip
  missing; `map_images` re-runs per mousemove (memoize at scale).
- Play increments `timesPlayed` before launchability is verified;
  preferred-player timestamp seek args dropped (opens at 0);
  `please-open-wizard` still unhandled; rfd `set_directory` ignored
  (dialog opens at Documents — automation types full paths).
- Scan-accumulation race family: elements appended between
  flush-before-switch/close-save and bridge processing can miss the
  previous hub's file (rescan-recoverable); `media_epoch` remounts on
  every "done" progress; accumulation drops are silent when hub
  object is missing.
- Settings: wizard keystrokes save per keystroke (`.bak` erosion —
  debounce in Phase 3); text drafts go stale after failed commits;
  extensions core-before-persist ordering asymmetry; watch-toggle
  silent no-op branch; `settings-returning` mirror bypasses the
  guarded helper (guarded by the load-failed flag inside the helper).
- Protocol/sink: text/416 responses lack `Content-Length`; multi-range
  collapses to 416; sink tests assert channel names not payloads;
  receiver-once slot exits silently on future remounts.
- Fork: panicking veto handler is silent (stderr only, invisible in
  GUI builds); prototype 200ms status watcher remains (paint only).
- `record_hub_opened` retains previous `hub_path` on empty-path calls
  (unreachable from current emitters; assert non-empty or clear when
  Phase 3 touches hub-open).
- Shell `Cargo.toml` still declares ~13 now-unused deps
  (prune at Phase 3 kickoff); extract the fork delta as a standalone
  `.patch` against pristine 0.7.10 before any Dioxus upgrade.

## Suggested Phase 3 order (spec §7 item 3)

1. Scan-accumulation debounced save (closes the accepted exception and
   the switch/close tail races).
2. Persons/face UI on top of existing core `face_*` handlers
   (sidebar list, scan/recluster, rename/merge/split, representative).
3. Tags editor, statistics, photo viewer support, shortcuts.
4. Remaining home features: Full/Files views, folder synthetics,
   sorting/filter/search pipes parity, metadata editing, preferred-
   player timestamp seek, filmstrip-row scrub.
5. Phase 4 (distribution) only after parity: installer vs portable
   choice, sidecar bundling, `.vha2` association, single-instance,
   window-state; Electron/Tauri removal is a separate later decision.

## How work was done (user preference)

The user wants **subagents for implementation with the controller
supervising**: per task, one fresh implementer subagent, then a fresh
reviewer subagent, fix loops as needed, whole-phase final review.
Workflows used: brainstorming → writing-plans (`docs/superpowers/plans/`)
→ subagent-driven-development (per-task briefs/reports in a per-plan
SDD workspace under `.superpowers/sdd/<plan>/`, since deleted at each
phase finish — git history + GATE_RESULTS.md are the durable record)
→ finishing-a-development-branch. GUI verification patterns that work:
stored-HWND `IsWindowVisible` assertions (never `ShowWindow` before
checks), UIA Invoke for buttons, moving the rfd dialog window when it
opens behind the main window, and the committed scripts in
`tools/dioxus-spike/gate-regression/` and
`apps/vha-desktop/gate-regression/`.

Key documents: `docs/superpowers/specs/2026-12-13-dioxus-desktop-migration-design.md`,
`tools/dioxus-spike/GATE_RESULTS.md` (entry conditions 1–11 + Phase 1B/2
completion records), `tools/dioxus-spike/SPIKE_RESULTS.md`,
`TAURI_MIGRATION.md`.
