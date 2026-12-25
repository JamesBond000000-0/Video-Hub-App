//! Phase 2 desktop shell: startup wiring (`VhaState` + event bridge
//! channel supplied as LaunchBuilder contexts), the `vha-media`
//! protocol registration (real handler in `protocol.rs`, Task 3), and
//! the App frame in `app.rs`.
//!
//! The close-veto snapshot lives in `close_state.rs`: the veto
//! handler registered in `app.rs` and the tray Quit path both run
//! the shared save-check (`close_state::run_close_save`, backed by
//! core `handlers::close_with_save`) against that snapshot.

mod app;
mod bins;
mod close_state;
mod contact_sheet;
mod duplicates;
mod export;
mod extended_properties;
mod helpers;
mod home;
mod i18n;
mod json_store;
mod lookup_search;
mod metadata_lookup;
mod metadata_write;
mod path_resolve;
mod persons;
mod photo_viewer;
mod playlists;
mod protocol;
mod query;
mod series;
mod settings;
mod shortcuts;
mod single_instance;
mod sink;
mod smart_bins;
mod statistics;
mod statistics_view;
mod tags;
mod window_state;
mod wizard;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dioxus::prelude::*;
use vha_core::state::VhaState;

/// Application icon (`.ico` container) embedded for the window and
/// tray icons. The fork's icon APIs take decoded RGBA
/// (`Config::with_icon` takes a tao `Icon`; `init_tray_icon` takes a
/// `tray_icon::Icon`), so the largest PNG entry is extracted from
/// the container and handed to the fork's `icon_from_memory`
/// decoder (see `window_icon` / `tray_icon`).
const APP_ICON_BYTES: &[u8] = include_bytes!("../../../src-tauri/icons/icon.ico");

/// Extract the largest PNG-compressed image entry from an `.ico`
/// container. Entries whose image data is not PNG (BMP/DIB-based
/// icons) are skipped, as are entries pointing outside the buffer;
/// returns `None` when no PNG entry fits (callers then fall back
/// to the fork's default icon). Width/height bytes of 0 mean 256.
fn largest_png_from_ico(bytes: &[u8]) -> Option<&[u8]> {
    // Header: reserved u16, type u16 (1 = icon), count u16.
    let count = u16::from_le_bytes([*bytes.get(4)?, *bytes.get(5)?]) as usize;
    let mut best: Option<(u32, usize, &[u8])> = None;
    for index in 0..count {
        let entry = 6 + index * 16;
        // A dimension byte of 0 encodes 256.
        let width = match bytes.get(entry)? {
            0 => 256,
            byte => *byte as u32,
        };
        let height = match bytes.get(entry + 1)? {
            0 => 256,
            byte => *byte as u32,
        };
        let size = u32::from_le_bytes([
            *bytes.get(entry + 8)?,
            *bytes.get(entry + 9)?,
            *bytes.get(entry + 10)?,
            *bytes.get(entry + 11)?,
        ]) as usize;
        let offset = u32::from_le_bytes([
            *bytes.get(entry + 12)?,
            *bytes.get(entry + 13)?,
            *bytes.get(entry + 14)?,
            *bytes.get(entry + 15)?,
        ]) as usize;
        let Some(image) = bytes
            .get(offset..offset.checked_add(size)?)
            .filter(|image| image.starts_with(b"\x89PNG\r\n\x1a\n"))
        else {
            continue;
        };
        let area = width * height;
        if best.is_none_or(|(best_area, best_size, _)| {
            area > best_area || (area == best_area && size > best_size)
        }) {
            best = Some((area, size, image));
        }
    }
    best.map(|(_, _, image)| image)
}

/// Window icon decoded from the embedded `.ico` (largest PNG
/// entry), for `dioxus::desktop::Config::with_icon`. `None` when
/// the container holds no decodable PNG entry — the fork then
/// supplies its default window icon.
fn window_icon() -> Option<dioxus::desktop::tao::window::Icon> {
    let png = largest_png_from_ico(APP_ICON_BYTES)?;
    dioxus::desktop::icon_from_memory(png).ok()
}

/// Tray icon decoded from the same embedded `.ico`, for
/// `dioxus::desktop::trayicon::init_tray_icon`. `None` falls back
/// to the fork's default tray icon inside `init_tray_icon`.
pub(crate) fn tray_icon() -> Option<dioxus::desktop::trayicon::Icon> {
    let png = largest_png_from_ico(APP_ICON_BYTES)?;
    dioxus::desktop::icon_from_memory(png).ok()
}

/// Portable layout for a candidate exe directory: portable iff a
/// `portable` marker *file* or an existing `settings.json` sits in it.
fn portable_dir_for(exe_dir: &Path) -> Option<PathBuf> {
    if exe_dir.join("portable").is_file() || exe_dir.join("settings.json").is_file() {
        Some(exe_dir.to_path_buf())
    } else {
        None
    }
}

/// The exe directory when this install is portable (see
/// `portable_dir_for`), else `None`.
fn portable_exe_dir() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    portable_dir_for(&exe_dir)
}

fn main() {
    // DPI awareness MUST be established before any monitor query
    // below (fix wave): tao only calls SetProcessDpiAwarenessContext
    // when its EventLoop is created inside `launch()` — AFTER the
    // window-state clamp. Until then this process is DPI-unaware
    // and EnumDisplayMonitors/GetDpiForMonitor report VIRTUALIZED
    // (96-DPI) coordinates, while saved window geometry is
    // physical — clamping in that mixed space misplaces/drops
    // positions. Setting PER_MONITOR_AWARE_V2 here (same value tao
    // sets) makes the launch-time monitor query physical; tao's
    // later call then re-sets the same context.
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::HiDpi::{
            SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };
        // SAFETY: no pointers; the context is a static handle value and
        // the call only sets process-wide DPI awareness. Failure (for
        // example the context is already set) is ignored on purpose.
        let _ =
            unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    }

    // Portable detection MUST run before `VhaState::new()`: core reads
    // `PORTABLE_EXECUTABLE_DIR` (state.rs) when resolving the settings
    // directory, so the env var has to be in place first. An explicit
    // value already in the environment is never overridden.
    let portable_dir = portable_exe_dir();
    if let Some(dir) = &portable_dir {
        if std::env::var_os("PORTABLE_EXECUTABLE_DIR").is_none() {
            std::env::set_var("PORTABLE_EXECUTABLE_DIR", dir);
        }
    }
    // Effective portable dir for WebView2 data: the env value when set
    // (explicit or just assigned above), else no portable override.
    let effective_portable_dir = std::env::var_os("PORTABLE_EXECUTABLE_DIR").map(PathBuf::from);

    // Cold-open argv (Phase 4 Task 2): a `.vha2` argument from file
    // association / manual launch. Parsed here (after portable
    // detection, before state creation so the parse sits with the
    // other pre-state startup resolution) and stashed on the state
    // immediately after `VhaState::new()`; the App startup branch
    // pulls it via `take_launch_file` and opens that hub instead
    // of any settings-restored hub. Tolerates no args (the common
    // Start-menu/taskbar launch). Core's parser takes the first
    // argument (after argv[0]) with a `.vha2` extension. The same
    // parse feeds the duplicate-process forwarding below.
    let launch_file =
        vha_core::handlers::launch_file_from_args(&std::env::args().collect::<Vec<_>>());

    // Single-instance acquisition (Phase 4 Task 3) MUST run here:
    // after portable detection (above) and BEFORE `VhaState::new()`
    // and window creation. A duplicate process (`Duplicate` =>
    // `ERROR_ALREADY_EXISTS`) forwards its `.vha2` argv path, if
    // any, to the running instance over the named pipe and exits 0
    // WITHOUT creating state or a window — but a failed forward of
    // a present launch file exits 1 (`duplicate_exit_code`), since
    // exiting 0 would silently lose the launch. A hard mutex
    // failure (`Failed`) logs and exits 1 WITHOUT forwarding. The
    // primary's guard is leaked with `forget` so the mutex handle
    // is held for the process lifetime and can never be dropped
    // early (see `single_instance.rs`).
    let instance_guard = match single_instance::try_acquire_single_instance() {
        single_instance::SingleInstance::Primary(guard) => guard,
        single_instance::SingleInstance::Duplicate => {
            let mut forwarded = true;
            if let Some(path) = &launch_file {
                forwarded = single_instance::forward_launch_file(&path.to_string_lossy());
                if !forwarded {
                    eprintln!(
                        "vha-desktop: another instance is already running, but forwarding launch file '{}' over the named pipe failed; the hub was not opened in the running instance",
                        path.display()
                    );
                }
            }
            std::process::exit(single_instance::duplicate_exit_code(
                launch_file.is_some(),
                forwarded,
            ));
        }
        single_instance::SingleInstance::Failed(error) => {
            eprintln!(
                "vha-desktop: failed to create the single-instance mutex (GetLastError={error}); refusing to start or forward"
            );
            std::process::exit(1);
        }
    };
    // Windows: leak the guard so the mutex handle is held for the
    // whole process lifetime. Unix: keep it alive until `main`
    // returns, where its drop removes the socket file (an abnormal
    // exit leaves it behind and the next launch reclaims it).
    #[cfg(windows)]
    std::mem::forget(instance_guard);
    #[cfg(unix)]
    let _instance_guard = instance_guard;

    // Shared core state. Failure before launch is fatal: log and exit
    // nonzero instead of panicking into a blank window.
    let state = match VhaState::new() {
        Ok(state) => Arc::new(state),
        Err(error) => {
            eprintln!("vha-desktop: failed to create VhaState: {error}");
            std::process::exit(1);
        }
    };
    if let Some(path) = launch_file {
        state.set_launch_file(path);
    }

    // Event bridge: core threads emit into the unbounded channel; the
    // App's recv loop takes the receiver out of this slot once.
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<sink::EventMessage>();
    let channel_sink = Arc::new(sink::ChannelSink::new(tx));
    let event_sink: Arc<dyn vha_core::EventSink> = channel_sink.clone();
    let rx_slot: sink::EventReceiverSlot = Arc::new(Mutex::new(Some(rx)));

    // Warm-open pipe listener (Phase 4 Task 3): spawned here, as
    // soon as the event sink exists and well before the window, so
    // a duplicate launch can be forwarded at any point during
    // startup. Received paths route through core
    // `handle_external_hub_path` on the pipe thread (safe: atomic
    // ready flag / Mutex stash / unbounded sink); its emit, when
    // the frontend is ready, is opened by the bridge arm in
    // `app.rs`. Handles arriving before the App mounts either
    // stash (not ready; the cold-open future pulls them) or queue
    // in the unbounded channel for the recv loop.
    single_instance::spawn_pipe_listener(state.clone(), event_sink.clone());

    // No-op asset access is provided for later tasks' handler calls;
    // the media protocol resolves only the open hub itself.
    let asset_access: Arc<dyn vha_core::AssetAccess> = Arc::new(sink::NoopAssetAccess);

    // OS execution (default-app open, preferred-player spawn, trash)
    // for the core open/delete handlers: the shell impl lives in
    // `sink.rs` beside the other adapters.
    let opener: Arc<dyn vha_core::Opener> = Arc::new(sink::ShellOpener);

    // The `vha-media` protocol handler captures its own clone of the
    // shared state and reads the currently open hub at request time.
    let media_state = state.clone();

    // Window geometry restore (Phase 4 Task 4): a valid sidecar in
    // the settings directory (same resolution as `settings.json`,
    // portable included) overrides the fork defaults via the tao
    // builder. The OUTER rect is clamped to a visible work area
    // first, and the builder is requested with the inner size
    // derived from the captured frame delta (fix wave — requesting
    // the saved client size directly loses the menubar height
    // between creation and mount). A missing/corrupt sidecar
    // leaves the defaults untouched.
    let mut window_builder =
        dioxus::desktop::tao::window::WindowBuilder::new().with_title("Video Hub App 3");
    if let Some(saved) = window_state::load_saved() {
        let monitors = window_state::visible_monitors();
        let restored = window_state::clamp_to_visible(saved, &monitors);
        let builder_inner = window_state::builder_inner_size(&restored, &monitors);
        window_state::trace_builder_request(&restored, &monitors, builder_inner);
        window_builder = window_builder
            .with_inner_size(dioxus::desktop::tao::dpi::PhysicalSize::new(
                builder_inner.0,
                builder_inner.1,
            ))
            .with_position(dioxus::desktop::tao::dpi::PhysicalPosition::new(
                restored.x, restored.y,
            ))
            .with_maximized(restored.maximized);
    }

    let mut desktop_config = dioxus::desktop::Config::new()
        .with_window(window_builder)
        .with_custom_protocol("vha-media", protocol::media_handler(media_state));
    // Window icon from the embedded app icon. `with_icon` must run
    // after `with_window` above (which replaces the whole window
    // builder); a missing/undecodable embedded icon leaves the
    // fork's default in place.
    if let Some(icon) = window_icon() {
        desktop_config = desktop_config.with_icon(icon);
    }
    // Portable mode only: keep WebView2's profile beside the exe too.
    if let Some(dir) = &effective_portable_dir {
        desktop_config = desktop_config.with_data_directory(dir.join("webview2-data"));
    }

    dioxus::LaunchBuilder::new()
        .with_context(state)
        .with_context(event_sink)
        .with_context(asset_access)
        .with_context(opener)
        .with_context(rx_slot)
        .with_cfg(desktop! {
            desktop_config
        })
        .launch(app::App);
}

#[cfg(test)]
mod tests {
    use super::{largest_png_from_ico, portable_dir_for, tray_icon, window_icon, APP_ICON_BYTES};
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("opencode").join(format!(
            "vha-desktop-portable-test-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn portable_marker_file_enables_portable_dir() {
        let dir = temp_dir("marker");
        std::fs::write(dir.join("portable"), b"").unwrap();
        assert_eq!(portable_dir_for(&dir), Some(dir.clone()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_json_enables_portable_dir() {
        let dir = temp_dir("settings");
        std::fs::write(dir.join("settings.json"), b"{}").unwrap();
        assert_eq!(portable_dir_for(&dir), Some(dir.clone()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn neither_marker_nor_settings_is_not_portable() {
        let dir = temp_dir("neither");
        assert_eq!(portable_dir_for(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn embedded_ico_yields_largest_png_entry() {
        let png = largest_png_from_ico(APP_ICON_BYTES).expect("a PNG entry exists");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        // PNG IHDR width is big-endian at bytes 16..20; the .ico's
        // 256x256 entry (dimension byte 0) must win over 16..64.
        assert_eq!(
            u32::from_be_bytes([png[16], png[17], png[18], png[19]]),
            256
        );
    }

    #[test]
    fn embedded_icon_decodes_for_window_and_tray() {
        assert!(window_icon().is_some());
        assert!(tray_icon().is_some());
    }

    #[test]
    fn ico_parser_rejects_truncated_and_non_png_containers() {
        assert_eq!(largest_png_from_ico(&[]), None);
        assert_eq!(largest_png_from_ico(&[0, 0, 1, 0, 1, 0]), None);
        // One entry pointing at non-PNG (DIB-style) image data.
        let mut container = vec![0u8, 0, 1, 0, 1, 0];
        container.extend_from_slice(&[16, 16, 0, 0, 1, 0, 32, 0]);
        container.extend_from_slice(&4u32.to_le_bytes()); // bytes in res
        container.extend_from_slice(&22u32.to_le_bytes()); // offset
        container.extend_from_slice(&[0u8; 4]); // image data, not PNG
        assert_eq!(largest_png_from_ico(&container), None);
    }

    #[test]
    fn portable_directory_is_not_a_marker_file() {
        let dir = temp_dir("markerdir");
        std::fs::create_dir_all(dir.join("portable")).unwrap();
        assert_eq!(portable_dir_for(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
