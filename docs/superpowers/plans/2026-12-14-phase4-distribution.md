# Phase 4 — Distribution Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Produce distributable Windows builds of the Dioxus shell: payload assembly (release exe + ffmpeg/ORT sidecars), portable-layout detection, `.vha2` association (cold + warm open), single-instance forwarding, and window-state persistence — no format changes, fork untouched.

**Architecture:** Build script assembles `dist/payload/` from the release exe + fetched sidecars; shell-side glue in `main.rs`/`app.rs` handles portable detection (env set before `VhaState::new()`), argv cold-open stash, named-mutex + named-pipe forwarding, and `window-state.json` next to settings. NSIS script wraps the payload with per-user install + ProgID registration.

**Tech Stack:** Rust / Dioxus 0.7.10 / NSIS (makensis if present; script committed regardless) / PowerShell packaging scripts

**Spec:** `docs/superpowers/specs/2026-12-14-phase4-distribution-design.md`

## Global Constraints

- Dioxus **0.7.10** fixed; fork untouched; build only via `--manifest-path apps/vha-desktop/Cargo.toml` from the repo tree (never copy `apps/` alone).
- Baselines: desktop 274 passed; root workspace 65 passed / 2 ignored; exactly 2 baseline warnings. (Core Cargo.toml may gain the `Win32_System_Threading` feature on the existing `windows-sys` dep — feature-only change, no logic.)
- Data formats unchanged; new file `window-state.json` is shell-written only, next to `settings.json`.
- GUI verification on copies only; never scan `Downloads\aniota`; original SHAs guarded.
- Disk check before builds (~44 GB free; sidecars ~350 MiB).
- No package-wide `cargo fmt`; commits via `git -c user.name="JamesBond000000-0" -c user.email="yuusei1998@gmail.com"`.

## Review Focus

- Portable detection misfiring on installed layouts (settings.json beside exe must be the only trigger; APPDATA layout untouched when absent).
- Single-instance mutex created after window/state init (race → two live instances racing on settings/hub saves).
- Warm-open forwarding opening the hub twice or not at all (core `handle_external_hub_path` ready/not-ready branches).
- Window-state restore placing the window off-screen (clamp to monitor bounds; corrupt JSON ⇒ defaults).
- Payload missing a sidecar that only fails at runtime (ffmpeg import, ORT load) — payload smoke must exercise both.

---

### Task 1: Release profile + payload assembly + portable detection

**Files:**
- Modify: `apps/vha-desktop/Cargo.toml` (`[profile.release]` strip = true; keep debug = true off — measure size in report)
- Create: `apps/vha-desktop/packaging/build-payload.ps1` (builds release, copies exe + sidecars from `src-tauri/binaries` + `src-tauri/resources` into `dist/payload/`, writes `portable` marker handling per design, prints sizes + SHA256s)
- Modify: `apps/vha-desktop/src/main.rs` (portable detection before `VhaState::new()`: if `settings.json` exists beside exe or `portable` marker exists → set `PORTABLE_EXECUTABLE_DIR` to exe dir; `Config::with_data_directory(<exe_dir>/webview2-data)` in portable mode only)

**Interfaces:**
- Consumes: sidecars at `src-tauri/binaries/ffmpeg-x86_64-pc-windows-msvc.exe`, `ffprobe-…exe`; `src-tauri/resources/onnxruntime*.dll` (verify exact on-disk names/paths at implementation; script fails loudly if missing).
- Produces: `dist/payload/` with `vha-desktop.exe`, `ffmpeg.exe`, `ffprobe.exe`, `onnxruntime.dll`, `onnxruntime_providers_shared.dll`; portable detection functions:
  - `fn portable_exe_dir() -> Option<PathBuf>` in main.rs (exe dir when marker `portable` file OR `settings.json` sits beside exe; else None) — unit-tested with temp dirs (marker/settings/neither cases).

- [ ] **Step 1: Write failing tests** for `portable_exe_dir` (temp-dir fixtures).
- [ ] **Step 2: Implement** profile + detection + script. Run payload build; record sizes.
- [ ] **Step 3: Run both suites** green.
- [ ] **Step 4: Commit** — `feat(desktop): add release payload assembly and portable detection`.

### Task 2: `.vha2` cold-open argv glue + exe icon + NSIS installer

**Files:**
- Create: `apps/vha-desktop/packaging/VideoHubApp.nsi` (per-user NSIS: installs payload to `$LOCALAPPDATA\VideoHubApp3`, registers ProgID `VideoHubApp3.vha2` (ext `vha2`, icon from installed exe), Start-menu shortcut, uninstaller)
- Modify: `apps/vha-desktop/src/main.rs` (argv parse via core `launch_file_from_args` before/without breaking portable detection order; stash via `VhaState::set_launch_file`; window/tray icon from `src-tauri/icons/icon.ico` bytes via existing Config API — verify exact API in vendored fork)

**Interfaces:**
- Consumes: core `launch_file_from_args` + `set_launch_file` + `handle_external_hub_path` (verify signatures in handlers.rs/state.rs).
- Produces: cold-open behavior — at startup after UI ready, if a launch file was stashed, open that hub **instead of** the settings-restored hub (find the current restore path in app.rs and branch exactly there); icon set on window + tray.

- [ ] **Step 1: Implement** glue + icon. Run suites.
- [ ] **Step 2: Build installer** if `makensis` is available (script must still be committed if not; record availability in report). Run suites.
- [ ] **Step 3: Commit** — `feat(desktop): add .vha2 cold-open and NSIS installer packaging`.

### Task 3: Single-instance mutex + pipe forwarding

**Files:**
- Modify: `crates/vha-core/Cargo.toml` (add `Win32_System_Threading` feature to existing `windows-sys` dep only)
- Create: `apps/vha-desktop/src/single_instance.rs` (mutex guard + pipe server thread + client forward fn + tests for pure parts)
- Modify: `apps/vha-desktop/src/main.rs` (acquire before `VhaState::new()`/window; duplicate ⇒ forward argv then exit 0)
- Modify: `apps/vha-desktop/src/app.rs` (pipe-received path → core `handle_external_hub_path` via sink)

**Interfaces:**
- Consumes: core `handle_external_hub_path` (verify signature), existing `ChannelSink`.
- Produces:
  - `pub(crate) fn try_acquire_single_instance() -> Option<SingleInstanceGuard>` — named mutex `Local\\VideoHubApp3` (per-session scope); `None` when already held (ERROR_ALREADY_EXISTS).
  - `pub fn forward_launch_file(path: &str) -> bool` — named-pipe client (`\\.\pipe\VideoHubApp3`), writes the path (+ newline), returns success.
  - Server: spawned thread in the primary process accepting one connection per launch, reading the path, emitting through the sink so `handle_external_hub_path` runs on the existing event loop (no Signal writes off-runtime).
  - Pure helpers unit-tested: pipe name constant, forward payload encode/decode (path with spaces/Japanese round-trip).

- [ ] **Step 1: Write failing tests** for payload encode/decode + mutex-name uniqueness logic as factored.
- [ ] **Step 2: Implement.** Run both suites.
- [ ] **Step 3: Commit** — `feat(desktop): add single-instance guard with launch forwarding`.

### Task 4: Window-state sidecar persistence

**Files:**
- Create: `apps/vha-desktop/src/window_state.rs` (load/save + clamping, pure + tests)
- Modify: `apps/vha-desktop/src/main.rs` (apply at launch via WindowBuilder)
- Modify: `apps/vha-desktop/src/app.rs` (save on close-veto path success + tray quit; read via window handle APIs)

**Interfaces:**
- Consumes: `settings.json` dir resolution (same helper the portable detection/State uses — factor ONE `settings_dir()` helper in main.rs/window_state.rs and reuse; do not duplicate resolution logic).
- Produces:
  - `pub(crate) struct WindowStateData { width: u32, height: u32, x: i32, y: i32, maximized: bool }` + `load(path) -> Option<WindowStateData>` (corrupt/missing ⇒ None), `save(path, &data) -> io::Result<()>` (atomic-ish write via existing core storage helper if suitable — else temp+rename in-module), `clamp_to_visible(data, monitors) -> WindowStateData` (pure; if the rect intersects no monitor, drop position keep size).
  - Launch: apply size/position/maximized when data present (tao WindowBuilder methods per recon §5 — verify exact vendored API names).
  - Save: on successful close-save (veto allow) and tray quit, capture `outer_position`/`inner_size`/`is_maximized` from the window handle and write the sidecar **before** the close completes. Failure to save is non-fatal (status note only).

- [ ] **Step 1: Write failing tests** (roundtrip, corrupt JSON, off-screen clamp cases, missing fields).
- [ ] **Step 2: Implement.** Run both suites.
- [ ] **Step 3: Commit** — `feat(desktop): persist window state beside settings`.

### Task 5: GUI verification of packaged layouts + record

**Files:**
- Create: `apps/vha-desktop/gate-regression/task21-distribution.ps1`
- Modify: `tools/dioxus-spike/GATE_RESULTS.md` (Phase 4 record)

**Interfaces:**
- Consumes: Tasks 1–4 payload. Script uses ONLY temp dirs + the payload copy (never installs over the guarded originals; NSIS install test into a temp target dir if makensis available, else payload-folder runs only + script inspection recorded).

- [ ] **Step 1: Write + run**: (a) portable payload folder: launch from payload copy with `settings.json` seeded beside exe ⇒ settings locality verified (change a setting, re-read payload settings.json; APPDATA settings untouched by SHA), import a designated copy ⇒ thumbnails generate via bundled ffmpeg (asset files appear), face-status reads ORT beside exe (settings screen shows provider info without error); (b) cold open: launch payload exe with a temp-copy `.vha2` argv ⇒ that hub opens; (c) single instance: second launch with another `.vha2` ⇒ first process opens it, second exits (process list assertions); (d) window state: resize/move window, close, relaunch ⇒ geometry restored (UIA rect compare); (e) installer (if built): silent install to temp target ⇒ exe+sidecars present, ProgID registered (registry read), uninstall cleans up. SHA guards throughout.
- [ ] **Step 2: Record + commit** — `docs(spike): record phase 4 distribution verification`.

## Self-Review

- Spec coverage: Decisions 1–6 → Tasks 1–4, verification Task 5.
- Step scan: exact signatures flagged verify-first where core/fork APIs are involved; NSIS availability fallback explicit.
- Type consistency: `forward_launch_file`, `WindowStateData`, `portable_exe_dir`, `settings_dir` defined once in owning tasks.
- Review Focus: each failure mode has an owning test or GUI leg (payload smoke, mutex ordering in main flow, forward both branches via core, clamp unit tests, portable locality SHA checks).
