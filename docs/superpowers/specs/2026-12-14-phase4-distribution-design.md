# Phase 4 — Distribution (Dioxus Desktop) Design

Date: 2026-12-15
Branch: `dioxus-migration-wip`
Spec basis: `docs/HANDOVER.md` Phase 3 order item 5; migration design §7 Phase 4
(unsigned, personal use, no updater — settled).

## Intent

Phase 3 reached feature parity on the Dioxus shell. Phase 4 makes the app
distributable: a release payload (exe + ffmpeg/ffprobe + ORT runtime),
an installer that registers the `.vha2` association, single-instance
behavior with warm-open forwarding, and window-state persistence. The
vendored fork and core formats stay untouched; core changes only where a
portable-layout helper is unavoidable (none planned — shell-side glue only).

## Decisions (recommendations for approval)

1. **Formats: both.** One payload folder is produced by a build script;
   an NSIS installer wraps it (per-user install, no admin, `.vha2`
   association + Start-menu entry), and the same folder zipped is the
   portable edition. Precedent: Electron shipped nsis+portable; Tauri CI
   shipped nsis+msi. MSI is dropped (no Tauri bundler anymore).
2. **Sidecars bundled beside the exe** (zero code change — core resolves
   `<exe_dir>/ffmpeg.exe` first): ffmpeg + ffprobe from
   `src-tauri/fetch-ffmpeg.sh` outputs (BtbN GPL static, ~330 MiB — the
   dominant payload cost; a minimized build swap is a one-line follow-up,
   not this phase), `onnxruntime.dll` +
   `onnxruntime_providers_shared.dll` from `fetch-ort.sh` (pinned
   1.31.0 + SHA). Face model packs stay download-on-click (existing core
   flow, APPDATA cache). GPU provider libs stay user-dropped beside ORT
   (existing settings guidance).
3. **Portable detection in the shell:** if `settings.json` exists beside
   the exe (or a `portable` marker file the zip ships), the shell sets
   `PORTABLE_EXECUTABLE_DIR` to the exe dir **before** `VhaState::new()`
   and points WebView2's data directory beside the exe
   (`Config::with_data_directory`). Face models remain in APPDATA even in
   portable mode (core `face_models_root()` is config-dir based; recorded
   deviation — models are a machine-wide cache, settings/hubs stay local).
4. **`.vha2` association:** NSIS registers ProgID + icon (reuse
   `src-tauri/icons/icon.ico`). Cold open: shell parses argv with the
   existing core `launch_file_from_args`, stashes via
   `set_launch_file`, and opens that hub at startup instead of (not in
   addition to) the settings-restored hub. Warm open: single-instance
   forwarding (below) → core `handle_external_hub_path`.
5. **Single instance:** named mutex (`CreateMutexW` via `windows-sys`
   `Win32_System_Threading` added to the existing vha-core dependency —
   a core Cargo.toml feature addition, no logic change) created before
   window/state init; a duplicate process forwards its `.vha2` argv over a
   named pipe (`\\.\pipe\VideoHubApp3`) to the running instance and exits;
   the instance reads the pipe on a spawned thread and routes through the
   existing sink/core handlers. No new crate.
6. **Window state:** shell-owned sidecar `window-state.json` next to
   `settings.json` (same dir resolution incl. portable): applied at launch
   via tao `WindowBuilder` (inner size / position / maximized), saved on
   the close-veto/tray-quit path and periodically on move/resize if the
   fork exposes events cheaply (otherwise close-only is acceptable for
   v1). Upstream debug-only persistence is not used (release-inert).

## Slices

- **P4-1 Payload build:** `[profile.release]` decision (strip symbols;
  LTO off initially — measure), build script assembling
  `dist/` payload (release exe + sidecars + icon), portable detection +
  WebView2 data dir in shell. Verified: payload from a clean folder runs
  (import a video → thumbnails generate via bundled ffmpeg), settings
  stay local in portable mode.
- **P4-2 Association + cold open:** argv stash/pull glue; NSIS script
  (per-user, association, uninstaller); verified: double-click `.vha2`
  with no instance running opens that hub; installer installs/uninstalls
  cleanly.
- **P4-3 Single instance + window state:** mutex + pipe forwarding;
  window-state save/restore; verified: second launch forwards hub-open
  and exits; window position/size/maximized survive restart (installed
  and portable layouts).

## Non-goals

- Code signing, updater, MSI, macOS/Linux packaging (Windows-first;
  non-Windows remains unverified per entry condition 10).
- Electron/Tauri shell removal (separate later decision).
- Bundling face model packs or GPU provider DLLs.

## Constraints

- Dioxus 0.7.10 fixed; fork delta untouched (packaging must build the
  whole tree via `--manifest-path apps/vha-desktop/Cargo.toml`, never copy
  `apps/` alone).
- Data formats unchanged (`settings.json`, `.vha2`, sidecar JSON new file
  `window-state.json` is app-written only).
- Baselines: desktop 274 passed; root workspace 65 passed / 2 ignored;
  exactly 2 baseline warnings. GUI verification on copies only; original
  SHAs guarded; never scan `Downloads\aniota`.
- Disk check before builds (~44 GB free — release builds + 330 MiB
  sidecars fit; clean regenerable `target` artifacts if needed).
- Mandated `-c` commit identity; no package-wide `cargo fmt`.
