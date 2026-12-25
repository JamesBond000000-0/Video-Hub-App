# Handover — Dioxus migration (2026-12-14)

Next session: start here, then read the gate record
(`GATE_RESULTS.md`: entry conditions 1–11 + Phase 2 completion record) and
`docs/superpowers/specs/2026-12-13-dioxus-desktop-migration-design.md`.
The spike was deleted in Task 30 and is preserved on the archive ref
`archive-pre-evacuation-2026-12-25` (branch `archive/pre-evacuation-2026-12-25`,
tag `archive-pre-evacuation-2026-12-25`, both at the pre-deletion commit):
`git show archive-pre-evacuation-2026-12-25:tools/dioxus-spike/GATE_RESULTS.md`.

## Where things stand

- Local branch **`dioxus-migration-wip`** (not pushed; no PR created).
  All work below is committed on it. The Tauri shell was deleted in
  Task 32 (the Electron shell in Task 31); the Dioxus desktop app is
  the only remaining shell. Both deleted lines live on the archive ref
  `archive-pre-evacuation-2026-12-25`;
  `git show archive-pre-evacuation-2026-12-25:src-tauri/Cargo.toml`.
- **Phase 0 (spike)** — done. `tools/dioxus-spike/` proves Dioxus Desktop
  viable (`SPIKE_RESULTS.md`: Conditional Go).
- **Phase 1A (entry gates)** — done. Close-save evidence, tray Quit,
  resolver proof, save inventory (`GATE_RESULTS.md`).
- **Phase 1B (core extraction)** — done. `crates/vha-core` (13 modules:
  face, face_cluster, face_infer, handlers, hub, media, media_resolver,
  model_download, photo, settings, sleep, state, storage) in a root Cargo
  workspace (the `src-tauri` shell was removed in Task 32; it lives on
  the archive ref). Shell boundaries are the
  `EventSink` / `AssetAccess` / `JobCtx` traits in
  `crates/vha-core/src/lib.rs`. All ipc handler bodies live in core
  `handlers.rs`; Tauri `ipc.rs` was adapters only.
- **Phase 2 (MVP shell)** — done. `apps/vha-desktop` (standalone workspace,
  see below) implements: forked close-veto, tray Quit, media protocol
  (Range), home grid (Thumbnail/Filmstrip/Clips, hover scrub/video,
  details, Play), new-hub wizard + import, settings screen with
  save-on-change. Verified end-to-end on hub copies.

## Build / test commands (important quirks)

- Root workspace (**core only** since Task 32; the Tauri shell member
  was removed): `cargo test --workspace` (== `cargo test -p vha-core`)
  → vha-core measured 2026-12-26 (Task 33, `cargo test -p vha-core`):
  **342 passed / 0 failed / 5 ignored** (ignored exactly
  `face_infer::tests::manual_probe_with_downloaded_sample`,
  `model_download::tests::download_asr_model_end_to_end`,
  `model_download::tests::download_light_pack_end_to_end`,
  `model_download::tests::download_semantic_model_end_to_end`,
  `semantic::tests::semantic_engine_real_model_probe`).
- Desktop app is a **standalone workspace** (root `[patch]` cannot resolve:
  dioxus-desktop 0.7.10 → wry 0.53.5 pins `webkit2gtk = "=2.0.1"`, conflicting
  with the Tauri stack in one lockfile). Root `Cargo.toml` excludes
  `apps/vha-desktop` (the spike was removed in Task 30; see the archive
  ref at the top). Always use:
  `cargo build/test --manifest-path apps/vha-desktop/Cargo.toml`
  → desktop tests 未実行（LIBTORCH未設定、2026-12-25 時点で未検証）。
  `cargo build -p vha-desktop` from root fails.
- All tests in one command: `pwsh scripts/test-all.ps1` runs the root
  workspace (core only), then the desktop workspace, and aggregates the
  exit codes. When `LIBTORCH` is unset it skips the desktop run with a
  clear message instead of failing obscurely; `-Strict` (or
  `VHA_TEST_ALL_STRICT=1`) makes a skipped runnable suite (desktop skip)
  fail. The fork suite (`third_party/dioxus-desktop`) stays listed as
  NOT RUN but does not fail strict mode (Task 32: fork tests launch real
  hidden windows; it is a vendored dependency, not a repo suite).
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
- Release payloads fetch their sidecars with
  `apps/vha-desktop/packaging/fetch-ort.sh` and
  `apps/vha-desktop/packaging/fetch-ffmpeg.sh` into
  `apps/vha-desktop/packaging/sidecars/` (gitignored), consumed by
  `apps/vha-desktop/packaging/build-payload.ps1`. Moved here from the
  deleted Tauri shell in Task 32 (both scripts are preserved on the
  archive ref at `src-tauri/fetch-ort.sh` etc.). Run them with Git Bash
  (`C:\Program Files\Git\bin\bash.exe`; the `bash` on PATH is WSL).
  The old worktree placeholder sidecars were cleaned with the deleted
  tree in Task 32, so runtime tests in this worktree need a real fetch
  first (no placeholder payloads remain).
- Disk: `target/` dirs are huge and regrow. Deleting regenerable
  `target/debug/build` and `target/debug/incremental` is safe and was
  needed repeatedly. Check free space before clean builds.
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
- Core count re-measured 2026-12-26 (Task 32): `cargo test -p vha-core`
  **342 passed / 0 failed / 5 ignored** (the same 5 ignored probes).
  Root workspace is core-only since Task 32, so `cargo test --workspace`
  at the root is the same suite. Desktop suite remains LIBTORCH-unverified
  in this env.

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
   (Done in Task 31/32 of the full-refactor plan below; see the
   completion block at the end of this file.)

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
the gate/spike records on the archive ref
`archive-pre-evacuation-2026-12-25` (`tools/dioxus-spike/GATE_RESULTS.md`:
entry conditions 1–11 + Phase 1B/2 completion records;
`tools/dioxus-spike/SPIKE_RESULTS.md`), `TAURI_MIGRATION.md`.

## Full-code audit vs new AGENTS policy (2026-12-25)

- `AGENTS.md` gained a 設計方針 section: separation of concerns, MVC mapped
  to this stack (Model=`vha-core`, View=Dioxus render+forward, Controller=
  desktop handlers/signals, shells=adapters only), DRY (identical→one
  procedure, similar→parameterized; otherwise `shortcut:`+DEBT), tests pin
  identical behavior for behavior-preserving changes, and tasks split to
  <200k context. (The Tauri shell was deleted in Task 32; the adapter
  audit subject now is `apps/vha-desktop` only.)
  Angular/Electron + spike are the frozen reference frame.
- Method: 6 fresh read-only subagents (core / big desktop screens /
  panels+domain / platform+query+metadata / shells+fork+spike / legacy
  frame), grep + targeted reads, no builds/tests run. Controller
  spot-verified load-bearing claims (core `settings.rs` 0 tests,
  `shortcut:` absent in core, OS IO in `handlers.rs`, `query.rs`→`GridItem`).
- Headline gaps: Model logic stranded in desktop (`query.rs` coupled to
  View type `GridItem`, domain half of `metadata_lookup.rs`,
  persons VM conversions, tags/playlists/bins/series/smart_bins/
  duplicates/statistics model+stores); god components (`HomeView` ~4170
  lines, `App` ~2827 + `handle_event` ~862); core `handlers.rs` does OS IO
  (explorer/player/trash/ffmpeg) with no Opener trait; `state.rs` god-state
  (domain + child processes + watchers + embedded i18n); DRY clusters
  (`unique_name`×4, panel `persist_*`/`apply_*`×4, `commit_*`×6 despite
  generic `commit_edit`, `string_field` across crates, sidecar save
  duplicated in transcript/semantic bypassing `storage::write_atomic`,
  tool resolution×3, `window_state` own atomic save).
- Tests: attribute counts core 161 / desktop 578 / `src-tauri` 0 / legacy
  0 spec files — the 61/62 counts above are Phase-2-era and stale; pass
  status unverified (desktop needs `LIBTORCH`). Holes: core handlers
  security branches (rename guard, trash delete, non-media refusal),
  core `settings.rs` (0), `face_cluster` (~1010 lines, 1 test),
  `meta_editor`/`duplicates_panel` (0), only 1 SSR test across
  home/app/settings.rs, `json_store` failure branches, `query.rs`
  dead-code predicates tested while production regex path lives in
  `home.rs` (divergence risk).
- Shells: Tauri `just_started` is still a handler body in the shell
  (`ipc.rs:116-166`); desktop `AssetAccess` is a no-op vs Tauri's real
  grant (contract divergence); `scripts/test-all.ps1` default run exits 0 when the
  desktop suite is skipped (fork/spike listed as not covered; `-Strict`
  fails on any skip); desktop icon now shared at
  `apps/vha-desktop/assets/icon.ico`.
- Legacy frame: `src/` is dual-use (Electron + Tauri spike hunks), IPC
  contract scattered 4 ways; face/extract function-name parity with core
  is exact (good reference); face-settings defaults exist 3×.
- Suggested order (each task <200k, characterization tests first):
  1) pin untested security/save branches + SSR harness for the HomeView
  pipeline; 2) low-risk DRY (`string_field`, `unique_name`, sidecar
  helper, time seed); 3) panel persist/popover generalization and
  `commit_*` onto `commit_edit`; 4) move query predicates, metadata
  domain half, persons VM, and domain stores into core behind DTOs;
  5) split god files (home/settings/app, handlers Opener trait,
  `face_infer` image_ops, `state` watchers/children); 6) shell fixes
  (`just_started`→core, AssetAccess contract test, test-all strict mode,
  shared icon path); 7) legacy parity-doc (channel/function-pair tables,
  do-not-copy security list) and spike probe retirement.
- Not done: no code fixes beyond AGENTS/HANDOVER text and one
  `shortcut:` comment alignment (`model_download.rs`, matching DEBT.md).
  No tests were run during this audit.

## Full refactor execution (2026-12-25, branch `full-refactor-2026-12-25`)

- Tasks 1–27 implemented + reviewed per `docs/superpowers/plans/2026-12-25-full-refactor-and-evacuation.md`
  (SDD briefs/reports under `.superpowers/sdd/2026-12-25-full-refactor-and-evacuation/`).
  Core baseline `cargo test -p vha-core`: 340 passed / 0 failed / 5 ignored
  (measured at Task 28 start; the 5 ignored are the model-download/ASR probes
  listed above). Desktop suite remains LIBTORCH-unverifiable in this env.
- Task 28 (state watcher/child-process separation): new `crates/vha-core/src/infra.rs`
  owns the child registry, per-source folder watchers, and the background-work
  generation; `VhaState` keeps domain state and delegates, `JobCtx` carries the
  shared `Arc<Infra>`, `tools::run_tool`'s job seam takes `&Infra`. i18n
  `include_str!` left in place (`shortcut:` + DEBT row) — injection touches
  ~10 construction sites across both shells and tests, not low-cost.
- Tasks 29–33 (final): desktop channel/panel refactors landed (Task 29);
  spike deleted (Task 30); Electron legacy deleted (Task 31); Tauri shell
  deleted and root workspace made core-only (Task 32); final verification
  sweep + record updates (Task 33, this block). All deleted lines are on
  the archive ref `archive-pre-evacuation-2026-12-25` (branch
  `archive/pre-evacuation-2026-12-25`, both at `8d282a87`); retrieve any
  deleted file with
  `git show archive-pre-evacuation-2026-12-25:<path>`.
  Final measured counts (Task 33): core **342 passed / 0 failed /
  5 ignored**; `pwsh scripts/test-all.ps1` exits 0 (desktop skipped,
  LIBTORCH unset) and `-Strict` exits 1 by design. Desktop compile/tests
  remain **未検証** (LIBTORCH absent in this env) — do not upgrade that
  claim until a real run passes.
- Remaining unverified items: (1) desktop compile + tests under
  LIBTORCH; (2) first desktop-release run exercising the relocated
  `apps/vha-desktop/packaging/fetch-*.sh` scripts; (3) `-Strict` green
  once LIBTORCH is present. (`apps/vha-desktop/Cargo.lock` already
  contains the `trash 5.4.1` package entry, but the `vha-desktop`
  package's dependency list omits `trash`; fix on the first desktop
  cargo run under LIBTORCH — a lock-only regeneration in this env
  rewrote unrelated pins, so it was reverted.)
- Carried-minor dispositions (Task 33): `set_resource_dir_hint` deleted
  (zero callers; its once-set hint was never consumed); unconsumed
  desktop `with_context(opener)` provision dropped (no
  `use_context::<Arc<dyn Opener>>` exists); `scripts/test-all.ps1`
  header qualified (no longer claims every suite); placeholder
  sidecars confirmed gone with the deleted tree (see the fetch note
  above); DEBT line references repointed to current sites (query
  folder-token row now cites core `query.rs`, home `showTags`/filter
  rows repointed; the two pre-existing DEBT rows that had no
  `shortcut:` comment — nle EDL ×2, window_state — gained comments).
