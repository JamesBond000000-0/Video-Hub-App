# Tauri migration

> Archived line: saved at ref `archive/pre-evacuation-2026-12-25` / tag `archive-pre-evacuation-2026-12-25` @ `8d282a87`. For current build/test procedures, see `docs/HANDOVER.md`.

This repository contains an **experimental Tauri 2 runtime alongside Electron**. Electron is still the supported runtime and `npm start` / `npm run electron` are unchanged.

> **Migration status: existing hubs can be restored and saved, new hubs can be scanned and imported, photos can be imported, and face recognition (model downloads, scanning, clustering, persons editing) is ported. FFmpeg/FFprobe and ONNX Runtime are bundled as sidecars/resources (fetch them first, see below).** Continuous folder watching (per-source `watch` toggle), sleep prevention during long jobs, single-instance/.vha2 file associations, window-state persistence, and .vha2 drag-and-drop are implemented. Still missing: the remote-control server, dragging videos out to other apps, and macOS signing/notarization. Test Tauri with copies of important hubs until native cross-platform testing is complete.

## Run the Tauri target

Install the JavaScript dependencies as usual:

```sh
npm install --legacy-peer-deps
```

Install Rust 1.90 or newer and the [Tauri platform prerequisites](https://v2.tauri.app/start/prerequisites/), then fetch the bundled native libraries (required before any `tauri dev/build` or `cargo test` — the Tauri build script fails without them):

```sh
bash src-tauri/fetch-ort.sh      # ONNX Runtime -> src-tauri/resources/
bash src-tauri/fetch-ffmpeg.sh   # ffmpeg/ffprobe -> src-tauri/binaries/
```

Then run:

```sh
npm run tauri:dev
```

Create a production frontend and platform bundle with:

```sh
npm run tauri:build
```

Useful additional commands:

```sh
npm run build:renderer       # Angular frontend only
npm run build:renderer-prod  # optimized Angular frontend only
npx tauri info               # inspect the local Rust/WebView toolchain
cargo test --manifest-path src-tauri/Cargo.toml
```

## Architecture

The Angular application continues to use the API previously exposed by `node/preload.js`:

```ts
window.myElectron.sendToMain(channel, ...args);
window.myElectron.receiveFromMain(channel, callback);
```

`src/main.ts` installs `src/desktop/tauri-bridge.ts` only when it detects a Tauri WebView. Electron therefore continues to use its existing preload bridge.

The Tauri message flow is:

1. `sendToMain` calls the Rust `ipc_send` command with a channel and an argument array, or routes through an official Tauri plugin.
2. `src-tauri/src/ipc.rs` routes backend channels.
3. Rust emits frontend events using the original channel name and an array payload.
4. `receiveFromMain` spreads that payload into the existing Angular callback.

The bridge also tags and restores `Map` values because Electron IPC preserves them but Tauri uses JSON serialization. Event registration is awaited before outgoing messages to avoid losing immediate responses during startup. Multiple Angular subscribers share one Tauri event subscription per channel.

### Rust modules

- `state.rs`: compatible settings location, current hub, localized messages, and shutdown state
- `settings.rs`: settings loading and saving
- `hub.rs`: VHA2-to-VHA3 upgrade, display metadata, source connectivity, and hub serialization
- `media.rs`: recursive scanning, FFprobe metadata, compatible hashing, and FFmpeg extraction jobs
- `storage.rs`: tagged-Map conversion, backups, and atomic file replacement
- `ipc.rs`: Electron-compatible channel routing and user-facing error events
- `face.rs` / `face_cluster.rs` / `face_infer.rs`: face index store, clustering (TS-parity), and the ONNX engine (SCRFD + ArcFace/LVFace + GenderAge) with provider ladder
- `model_download.rs`: one-click face model pack downloads (progress/cancel, integrity-checked)
- `photo.rs`: photo import settings and extension handling

## Implemented

### Shell and IPC

- Tauri 2 project metadata, application icon, and Windows/macOS/Linux bundling configuration
- Existing borderless Angular UI, including native Tauri title-bar dragging
- Minimize, maximize, restore, zoom, and WebView browsing-data clearing
- Explicit errors for IPC channels whose backend has not been ported
- Electron and Tauri dependencies and build paths kept separate

### Settings and hubs

- Restores the existing Electron `settings.json`, including portable-mode placement
- Restores the current hub at startup and opens `.vha2` files through a native picker
- Upgrades version-2 hubs and computes the temporary fields expected by Angular
- Saves changed hub metadata and settings on close, or before opening another hub
- Removes deleted/temporary entries, sorts and deduplicates images, and updates folder counts on save
- Creates `<filename>.bak` before replacing existing settings or hub files
- Uses atomic replacement for new data and backups
- Keeps the application open and shows an error when a close-time save fails
- Converts the shortcut `Map` back to the plain JSON object used by Electron

### Directory scanning and media import

- Creates a version-3 `.vha2` and its `vha-<hubName>` asset directories before importing
- Rejects duplicate hub names and uses the same atomic/backed-up persistence as existing hubs
- Recursively scans all supported video extensions plus the user's additional extensions
- Skips directories beginning with `vha-` so generated clips are not imported as source videos
- Emits the existing scan, metadata, and import-progress events expected by Angular
- Marks files missing during a rescan through the existing `all-files-found-in-dir` Map event
- Extracts duration, dimensions, frame rate, timestamps, and file size with FFprobe
- Reuses Electron's sampled MD5 algorithm, so existing generated-media hashes remain compatible
- Generates `<hash>.jpg` thumbnails and filmstrips, plus optional `<hash>.mp4` and `<hash>.jpg` clips
- Generates missing media on demand and skips files which are already present
- Runs metadata and extraction sequentially, with timeouts and cancellation of the active child process
- Invalidates old jobs when another hub is opened so late events cannot populate the wrong hub

Tauri bundles `ffmpeg`/`ffprobe` as `externalBin` sidecars (fetched by `fetch-ffmpeg.sh`) and ONNX Runtime as a bundle resource (`fetch-ort.sh`). Lookup order is `VHA_FFMPEG_PATH`/`VHA_FFPROBE_PATH` env override, then the bundled sidecar next to the app, then `PATH`.

A source whose `watch` flag is enabled receives an initial scan when its hub opens, manual rescans are supported, and the folder is then watched continuously (notify-based debouncer, 2s quiet period): settled changes rescan just that source. The per-source watch toggle in Statistics starts/stops watching (`start-watching-folder` with `persistent=false` remains a one-off rescan and does not clear an existing watch flag). Long-running media/face job threads hold a sleep-prevention assertion (`src-tauri/src/sleep.rs`: Windows `SetThreadExecutionState`, macOS `caffeinate`, Linux `systemd-inhibit`; best-effort no-op elsewhere).

### Native integration and media

- Native input, output, reconnect, executable, and hub file pickers
- Opens videos with the operating system default application
- Opens external URLs and reveals files in the system file explorer
- Converts generated thumbnails, filmstrips, and clips to Tauri `asset:` URLs
- Starts with an empty asset scope and grants only user-selected paths and each opened hub's `vha-<hubName>` media directory; it does not enable a blanket filesystem scope
- Native close requests use Angular's save flow
- Initial and subsequent OS theme changes use the existing dark-mode event
- File deletion (trash/recycle bin, or permanent when requested), rename, playlist (`.pls`) creation, thumbnail replacement, and orphan-thumbnail cleanup
- Preferred-player playback with timestamp/user arguments (spawned directly, no shell)
- A restrictive CSP is set in `tauri.conf.json` (self + asset/blob/media sources; inline styles for Angular)

### Face recognition and photos

- One-click model pack downloads (quality/light/lvface) with progress, cancellation, size verification, and atomic extraction
- Background face scanning after imports (`autoScanNew`) and on demand, with progress events; all face-store writes are serialized on one lock
- Clustering, person rename/hide/merge/split/move, representative selection, and optional gender/age attributes
- Photo import with EXIF-aware thumbnails/previews and a built-in viewer

## Still to migrate

- Dragging videos out to external editors (Electron `startDrag` has no WebView equivalent) and non-.vha2 native drag-and-drop paths (thumbnail replacement via drop needs the target element, which native drop events do not supply)
- Express/WebSocket remote-control server (its Statistics section is hidden under Tauri)
- Recent-documents jump-list clearing, shutdown notifications, and Touch Bar
- Portable bundle variants and macOS signing/notarization (test bundles are unsigned); `.vha2` file associations are registered in `tauri.conf.json` and take effect on installed bundles (single-instance forwards a second launch's hub to the running window; a first-launch hub is pulled via `get_launch_file` at startup; window size/position/state persistence uses `tauri-plugin-window-state`)
- Windows, macOS, and Linux feature-parity testing before removing Electron

## Verification status

Verified (2026-12, branch `integration/tauri-face-recognition`):

- `cargo test` (src-tauri) passes on Windows/MSVC (27 tests) and runs in CI on push/PR (`.github/workflows/tauri-check.yml`)
- `npm run build:renderer-prod` completes (existing CommonJS optimization warnings only)
- Face-detection numeric parity against the TypeScript implementation is gated by the environment-gated golden test in `face_infer.rs` (needs `FACE_SPIKE_DIR` + models + ORT; see `docs/TAURI_FACE_PORT_DESIGN.md`)

Still unverified / incomplete:

- Full native startup/dialog/asset-protocol exercise on macOS and Linux (CI compiles and tests there; interactive WebView behavior needs a local run)
- Real-hub end-to-end upgrades and rescans on every platform with the packaged app
- macOS Gatekeeper acceptance of unsigned test bundles

## Manual test checklist

These are **acceptance tests to perform, not tests which have already passed**. Use disposable copies of hubs and source videos. Record the OS, FFmpeg/FFprobe versions, test data, and result for each run.

### Build and startup

- [ ] Run `cargo check --manifest-path src-tauri/Cargo.toml` and `cargo test --manifest-path src-tauri/Cargo.toml` without errors.
- [ ] Start `npm run tauri:dev`, open a copy of an existing hub, and confirm that its thumbnails and filmstrips display through scoped `asset:` URLs.
- [ ] Verify that FFmpeg and FFprobe are found through `PATH`, then repeat with `VHA_FFMPEG_PATH` and `VHA_FFPROBE_PATH` overrides.
- [ ] Set an invalid executable path and confirm that a visible error appears, the progress state returns to `done`, and the application remains usable.
- [ ] Confirm that the existing Electron development and production paths still start and build independently of Tauri.

### New hub creation and directory scanning

- [ ] Create a new hub and confirm that a version-3 `.vha2`, `vha-<hubName>/thumbnails`, `filmstrips`, and `clips` exist before media extraction finishes.
- [ ] Attempt to create another hub with the same output path and name; confirm that no files are overwritten and the name-correction event is shown.
- [ ] Import nested folders containing lowercase and uppercase video extensions, non-video files, and a custom additional extension.
- [ ] Place a video inside a directory beginning with `vha-` and confirm that it is not imported.
- [ ] Verify root and nested `partialPath` values, source indexes, and paths containing spaces and non-ASCII characters.
- [ ] Confirm event order: scan start, complete file Map, per-video metadata, screenshot progress, then `done`, without zero-division or stale progress indicators.
- [ ] Add a source, manually rescan it, reconnect a disconnected source, and confirm that subsequent scans use the new path.
- [ ] Confirm that `watch=true` performs the documented initial scan; do not treat continuous watching as implemented.

### Metadata and generated media

- [ ] Compare duration, dimensions, FPS, timestamps, file size, resolution labels, and screenshot counts with Electron for the same videos.
- [ ] Compare generated hashes with Electron for files below, at, and above the 128 KiB sampling threshold.
- [ ] Confirm names and locations: `thumbnails/<hash>.jpg`, `filmstrips/<hash>.jpg`, `clips/<hash>.mp4`, and `clips/<hash>.jpg`.
- [ ] Reuse a hub with Electron-generated assets and confirm that matching files are not regenerated.
- [ ] Test short videos, long videos, SD/HD/4K sources, variable frame rates, multiple video streams, and videos with missing stream duration metadata.
- [ ] Import with clips disabled and enabled; verify snippet count, snippet duration, clip scaling, and clip poster generation.
- [ ] Delete selected generated files, run missing-thumbnail generation, and confirm that only missing outputs are recreated.
- [ ] Test corrupt videos and videos without audio; confirm that one failure does not stall the queue or prevent later videos from being processed.

### Cancellation, failures, and data safety

- [ ] Cancel during FFprobe, thumbnail, filmstrip, and clip extraction; confirm that the active child exits and no later events advance the canceled job.
- [ ] Open another hub during import and confirm that old metadata, progress, and generated files cannot enter the new hub.
- [ ] Close the application during extraction and confirm that no FFmpeg/FFprobe process is left running.
- [ ] Make a source directory unreadable or disconnect it during scanning; confirm that other sources continue and existing videos are not marked deleted because of an incomplete scan.
- [ ] Remove a video, perform a complete successful rescan, and confirm that only the genuinely missing entry is marked deleted.
- [ ] Reject hub names containing separators or traversal segments and confirm that no output is written outside the selected directory.
- [ ] Simulate a close-time save failure and confirm that the application stays open, reports the error, and preserves the previous hub and `.bak` files.

### Persistence and platform coverage

- [ ] Open, upgrade, modify, save, and reopen version-2 and version-3 hub copies; compare their persisted fields with Electron.
- [ ] Save settings containing shortcut Maps and confirm that they remain plain JSON objects compatible with Electron.
- [ ] Verify portable settings placement, native close-to-save, save-before-open, and restart restoration.
- [ ] Repeat the core import and save tests on Windows, macOS, and Linux, including non-ASCII and long paths.
- [ ] Build platform bundles and verify the documented executable discovery, generated-media loading, file pickers, opening videos with the operating system default application, and application shutdown from each packaged app.

## Recommended next stage

Validate the scanner and media pipeline on Windows, macOS, and Linux with real videos, then port continuous directory watching. Keep the Electron runtime until all data-writing paths and platform-specific media behavior have regression coverage. Run the Rust unit tests and exercise cancellation, corrupt media, missing executables, and save failures with copies of real hubs before using Tauri as the primary runtime.
