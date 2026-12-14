//! Window geometry sidecar (`window-state.json`) next to
//! `settings.json` (Phase 4 Task 4).
//!
//! The settings directory resolution below is THE shell-side copy of
//! core's (`crates/vha-core/src/state.rs`): the portable override
//! (`PORTABLE_EXECUTABLE_DIR`, set by the portable detection in
//! `main.rs` before `VhaState::new()`) wins, otherwise
//! `config_dir()/video-hub-app-2`. Both the launch-time load in
//! `main.rs` and the close-time save in `app.rs` go through
//! [`settings_dir`] so the sidecar can never drift to a different
//! directory than `settings.json`.
//!
//! Load is total-or-nothing: a missing file, corrupt JSON, missing
//! fields, wrong types, or a non-positive size all yield `None`
//! (launch then uses the fork defaults, no overrides). Save is a
//! temp-file + rename in the same directory (the core `storage`
//! style, implemented locally — the sidecar is shell-owned and must
//! not grow core surface for it).

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Sidecar file name, beside `settings.json`.
pub(crate) const WINDOW_STATE_FILE: &str = "window-state.json";

/// Persisted window geometry, in physical pixels (the units tao's
/// `outer_position`/`inner_size` and the `WindowBuilder` Physical
/// setters use).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WindowStateData {
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub maximized: bool,
}

/// One visible monitor's rectangle in the same physical desktop
/// coordinate space as [`WindowStateData`] (origins may be negative
/// for monitors left of / above the primary).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// The settings directory: `PORTABLE_EXECUTABLE_DIR` when set, else
/// `config_dir()/video-hub-app-2`. Mirrors core `state.rs` exactly.
pub(crate) fn settings_dir() -> Option<PathBuf> {
    settings_dir_from(
        std::env::var_os("PORTABLE_EXECUTABLE_DIR"),
        dirs::config_dir(),
    )
}

/// Testable core of [`settings_dir`]: portable env wins over the
/// config-dir fallback; both absent means no directory.
fn settings_dir_from(portable: Option<OsString>, config_dir: Option<PathBuf>) -> Option<PathBuf> {
    if let Some(portable) = portable {
        Some(PathBuf::from(portable))
    } else {
        config_dir.map(|dir| dir.join("video-hub-app-2"))
    }
}

/// Full sidecar path in the settings directory.
pub(crate) fn sidecar_path() -> Option<PathBuf> {
    settings_dir().map(|dir| dir.join(WINDOW_STATE_FILE))
}

/// Load and validate the sidecar at `path`. Missing file, unreadable
/// file, corrupt JSON, missing/wrong-typed fields, or a zero size
/// all return `None`.
pub(crate) fn load(path: &Path) -> Option<WindowStateData> {
    let bytes = std::fs::read(path).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    let object = value.as_object()?;
    let width = u32::try_from(object.get("width")?.as_u64()?).ok().filter(|w| *w > 0)?;
    let height = u32::try_from(object.get("height")?.as_u64()?)
        .ok()
        .filter(|h| *h > 0)?;
    let x = i32::try_from(object.get("x")?.as_i64()?).ok()?;
    let y = i32::try_from(object.get("y")?.as_i64()?).ok()?;
    let maximized = object.get("maximized")?.as_bool()?;
    Some(WindowStateData {
        width,
        height,
        x,
        y,
        maximized,
    })
}

/// The saved state from the settings directory, if any.
pub(crate) fn load_saved() -> Option<WindowStateData> {
    sidecar_path().and_then(|path| load(&path))
}

/// Atomically-ish persist `data` at `path`: write a uniquely-named
/// temp file in the same directory, then rename over the target.
/// Parent directories are created as needed (first run may not have
/// a settings directory yet).
pub(crate) fn save(path: &Path, data: &WindowStateData) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new(""));
    if !parent.as_os_str().is_empty() {
        std::fs::create_dir_all(parent)?;
    }

    let payload = serde_json::json!({
        "width": data.width,
        "height": data.height,
        "x": data.x,
        "y": data.y,
        "maximized": data.maximized,
    });
    let bytes = serde_json::to_vec(&payload)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;

    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| WINDOW_STATE_FILE.to_string());
    let temp_name = format!(".{file_name}.tmp-{}", std::process::id());
    let temp_path = parent.join(temp_name);
    std::fs::write(&temp_path, bytes)?;
    match std::fs::rename(&temp_path, path) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = std::fs::remove_file(&temp_path);
            Err(error)
        }
    }
}

/// Clamp `data`'s position so the window is fully visible on a
/// monitor it intersects (first intersecting monitor wins). If the
/// rect intersects no monitor (e.g. saved on a since-removed
/// monitor), the saved position is dropped — reset to the first
/// monitor's origin — while size and maximized survive. With no
/// monitor information at all (`monitors` empty, non-Windows
/// launch path) the data is returned unchanged: visibility cannot
/// be judged, so a possibly-good position is not discarded.
pub(crate) fn clamp_to_visible(
    data: WindowStateData,
    monitors: &[MonitorRect],
) -> WindowStateData {
    let Some(first) = monitors.first() else {
        return data;
    };
    // i64 throughout: x/y are i32 and width/height add up to u32
    // range, so a right/bottom edge can exceed i32.
    let right = i64::from(data.x) + i64::from(data.width);
    let bottom = i64::from(data.y) + i64::from(data.height);
    for monitor in monitors {
        let monitor_right = i64::from(monitor.x) + i64::from(monitor.width);
        let monitor_bottom = i64::from(monitor.y) + i64::from(monitor.height);
        let intersects = i64::from(data.x) < monitor_right
            && right > i64::from(monitor.x)
            && i64::from(data.y) < monitor_bottom
            && bottom > i64::from(monitor.y);
        if intersects {
            // Clamp into the monitor; a window larger than the
            // monitor pins its top-left to the monitor origin.
            let max_x = (monitor_right - i64::from(data.width)).max(i64::from(monitor.x));
            let max_y = (monitor_bottom - i64::from(data.height)).max(i64::from(monitor.y));
            return WindowStateData {
                x: i64::from(data.x).clamp(i64::from(monitor.x), max_x) as i32,
                y: i64::from(data.y).clamp(i64::from(monitor.y), max_y) as i32,
                ..data
            };
        }
    }
    WindowStateData {
        x: first.x,
        y: first.y,
        ..data
    }
}

/// Rectangles of all currently visible monitors.
///
/// Windows enumerates via `EnumDisplayMonitors` (the launch-time
/// caller in `main.rs` has no tao window yet, so the fork's
/// `Window::available_monitors` is not reachable there). Other
/// platforms return no information, which [`clamp_to_visible`]
/// treats as "unknown — keep the saved position".
#[cfg(windows)]
pub(crate) fn visible_monitors() -> Vec<MonitorRect> {
    use windows_sys::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
    };

    // Signature must match MONITORENUMPROC in windows-sys 0.59.
    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _dc: HDC,
        _rect: *mut RECT,
        list: LPARAM,
    ) -> BOOL {
        let monitors = &mut *(list as *mut Vec<MonitorRect>);
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, &mut info.monitorInfo) != 0 {
            let rect = info.monitorInfo.rcMonitor;
            monitors.push(MonitorRect {
                x: rect.left,
                y: rect.top,
                width: (rect.right - rect.left).max(0) as u32,
                height: (rect.bottom - rect.top).max(0) as u32,
            });
        }
        1 // TRUE: keep enumerating.
    }

    let mut monitors = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect),
            &mut monitors as *mut Vec<MonitorRect> as LPARAM,
        );
    }
    monitors
}

#[cfg(not(windows))]
pub(crate) fn visible_monitors() -> Vec<MonitorRect> {
    Vec::new()
}

/// Capture the current geometry from a tao window handle
/// (`outer_position`/`inner_size`/`is_maximized`). `None` when the
/// platform cannot report an outer position.
pub(crate) fn capture(window: &dioxus::desktop::tao::window::Window) -> Option<WindowStateData> {
    let position = window.outer_position().ok()?;
    let size = window.inner_size();
    Some(WindowStateData {
        width: size.width,
        height: size.height,
        x: position.x,
        y: position.y,
        maximized: window.is_maximized(),
    })
}

/// Capture `window`'s geometry and persist it to the sidecar in
/// the settings directory.
pub(crate) fn save_from_window(window: &dioxus::desktop::tao::window::Window) -> io::Result<()> {
    let data = capture(window).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "cannot determine the window outer position",
        )
    })?;
    let path = sidecar_path().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "cannot determine the settings directory",
        )
    })?;
    save(&path, &data)
}

#[cfg(test)]
mod tests {
    use super::{
        clamp_to_visible, load, save, settings_dir_from, MonitorRect, WindowStateData,
        WINDOW_STATE_FILE,
    };
    use std::ffi::OsString;
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("opencode")
            .join(format!("vha-desktop-window-state-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample() -> WindowStateData {
        WindowStateData {
            width: 800,
            height: 600,
            x: 100,
            y: 50,
            maximized: false,
        }
    }

    fn monitor(x: i32, y: i32, width: u32, height: u32) -> MonitorRect {
        MonitorRect { x, y, width, height }
    }

    #[test]
    fn roundtrip_save_then_load() {
        let dir = temp_dir("roundtrip");
        let path = dir.join(WINDOW_STATE_FILE);
        let data = WindowStateData {
            maximized: true,
            ..sample()
        };
        save(&path, &data).unwrap();
        assert_eq!(load(&path), Some(data));
        // A second save replaces the existing sidecar (rename over
        // the target, which Windows only allows via the replace
        // semantics std::fs::rename uses there).
        let updated = WindowStateData { x: 200, ..data };
        save(&path, &updated).unwrap();
        assert_eq!(load(&path), Some(updated));
        // The temp file must not linger after a successful rename.
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".tmp"))
            .collect();
        assert_eq!(leftovers, Vec::<String>::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_creates_missing_parent_directories() {
        let dir = temp_dir("nested").join("a").join("b");
        let path = dir.join(WINDOW_STATE_FILE);
        save(&path, &sample()).unwrap();
        assert_eq!(load(&path), Some(sample()));
        let _ = std::fs::remove_dir_all(temp_dir("nested"));
    }

    #[test]
    fn load_missing_file_returns_none() {
        let dir = temp_dir("missing");
        assert_eq!(load(&dir.join(WINDOW_STATE_FILE)), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_corrupt_json_returns_none() {
        let dir = temp_dir("corrupt");
        let path = dir.join(WINDOW_STATE_FILE);
        std::fs::write(&path, b"{not json").unwrap();
        assert_eq!(load(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_missing_fields_returns_none() {
        let dir = temp_dir("missing-fields");
        let path = dir.join(WINDOW_STATE_FILE);
        std::fs::write(&path, br#"{"width":800,"height":600}"#).unwrap();
        assert_eq!(load(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_wrong_types_returns_none() {
        let dir = temp_dir("wrong-types");
        let path = dir.join(WINDOW_STATE_FILE);
        std::fs::write(
            &path,
            br#"{"width":"800","height":600,"x":0,"y":0,"maximized":false}"#,
        )
        .unwrap();
        assert_eq!(load(&path), None);
        std::fs::write(
            &path,
            br#"{"width":800,"height":600,"x":0,"y":0,"maximized":"no"}"#,
        )
        .unwrap();
        assert_eq!(load(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_zero_or_huge_size_returns_none() {
        let dir = temp_dir("bad-size");
        let path = dir.join(WINDOW_STATE_FILE);
        std::fs::write(
            &path,
            br#"{"width":0,"height":600,"x":0,"y":0,"maximized":false}"#,
        )
        .unwrap();
        assert_eq!(load(&path), None);
        std::fs::write(
            &path,
            br#"{"width":5000000000,"height":600,"x":0,"y":0,"maximized":false}"#,
        )
        .unwrap();
        assert_eq!(load(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clamp_fully_visible_position_is_unchanged() {
        let data = sample();
        let monitors = [monitor(0, 0, 1920, 1080)];
        assert_eq!(clamp_to_visible(data, &monitors), data);
    }

    #[test]
    fn clamp_partially_offscreen_right_bottom_pulls_into_monitor() {
        // 1500+800 > 1920 and 900+600 > 1080: clamped to the
        // bottom-right corner, fully visible.
        let data = WindowStateData {
            x: 1500,
            y: 900,
            ..sample()
        };
        let monitors = [monitor(0, 0, 1920, 1080)];
        let clamped = clamp_to_visible(data, &monitors);
        assert_eq!((clamped.x, clamped.y), (1120, 480));
        assert_eq!((clamped.width, clamped.height), (800, 600));
    }

    #[test]
    fn clamp_negative_position_pulls_to_monitor_origin() {
        let data = WindowStateData {
            x: -100,
            y: -50,
            ..sample()
        };
        let monitors = [monitor(0, 0, 1920, 1080)];
        let clamped = clamp_to_visible(data, &monitors);
        assert_eq!((clamped.x, clamped.y), (0, 0));
    }

    #[test]
    fn clamp_no_intersection_drops_position_keeps_size_and_maximized() {
        // Saved on a monitor that no longer exists.
        let data = WindowStateData {
            x: 5000,
            y: 5000,
            maximized: true,
            ..sample()
        };
        let monitors = [monitor(0, 0, 1920, 1080)];
        let clamped = clamp_to_visible(data, &monitors);
        assert_eq!((clamped.x, clamped.y), (0, 0));
        assert_eq!((clamped.width, clamped.height), (800, 600));
        assert!(clamped.maximized);
    }

    #[test]
    fn clamp_window_on_second_monitor_with_negative_origin_is_kept() {
        let monitors = [monitor(0, 0, 1920, 1080), monitor(-1920, 0, 1920, 1080)];
        let data = WindowStateData {
            x: -1800,
            y: 100,
            ..sample()
        };
        assert_eq!(clamp_to_visible(data, &monitors), data);
    }

    #[test]
    fn clamp_partially_off_second_monitor_clamps_to_its_origin() {
        let monitors = [monitor(0, 0, 1920, 1080), monitor(-1920, 0, 1920, 1080)];
        let data = WindowStateData {
            x: -2000,
            y: 100,
            ..sample()
        };
        let clamped = clamp_to_visible(data, &monitors);
        assert_eq!((clamped.x, clamped.y), (-1920, 100));
    }

    #[test]
    fn clamp_window_larger_than_monitor_clamps_top_left_to_origin() {
        let data = WindowStateData {
            width: 3000,
            height: 2000,
            x: 100,
            y: 100,
            maximized: false,
        };
        let monitors = [monitor(0, 0, 1920, 1080)];
        let clamped = clamp_to_visible(data, &monitors);
        assert_eq!((clamped.x, clamped.y), (0, 0));
    }

    #[test]
    fn clamp_with_no_monitor_information_keeps_data() {
        let data = sample();
        assert_eq!(clamp_to_visible(data, &[]), data);
    }

    #[test]
    fn settings_dir_portable_env_wins_over_config_dir() {
        let portable = OsString::from(r"C:\portable");
        let config = PathBuf::from(r"C:\Users\x\AppData\Roaming");
        assert_eq!(
            settings_dir_from(Some(portable), Some(config)),
            Some(PathBuf::from(r"C:\portable"))
        );
    }

    #[test]
    fn settings_dir_falls_back_to_config_dir_video_hub_app_2() {
        let config = PathBuf::from(r"C:\Users\x\AppData\Roaming");
        assert_eq!(
            settings_dir_from(None, Some(config.clone())),
            Some(config.join("video-hub-app-2"))
        );
    }

    #[test]
    fn settings_dir_without_either_source_is_none() {
        assert_eq!(settings_dir_from(None, None), None);
    }
}
