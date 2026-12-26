//! Window geometry sidecar (`window-state.json`) next to
//! `settings.json` (Phase 4 Task 4).
//!
//! The settings directory comes from core
//! (`vha_core::state::resolved_settings_dir`): the portable override
//! (`PORTABLE_EXECUTABLE_DIR`, set by the portable detection in
//! `main.rs` before `VhaState::new()`) wins, otherwise
//! `config_dir()/video-hub-app-2`. Both the launch-time load in
//! `main.rs` and the close-time save in `app.rs` go through
//! [`settings_dir`] so the sidecar can never drift to a different
//! directory than `settings.json`.
//!
//! Load is total-or-nothing on the legacy fields: a missing file,
//! corrupt JSON, missing/wrong-typed legacy fields, or a
//! non-positive size all yield `None` (launch then uses the fork
//! defaults, no overrides). The fix-wave fields (`outer_*`,
//! `frame_*`, `menu_height`, `scale_factor`) are optional with
//! legacy defaults — see [`load`]. Save is a temp-file + rename
//! in the same directory (the core `storage` style, implemented
//! locally — the sidecar is shell-owned and must not grow core
//! surface for it).

use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Sidecar file name, beside `settings.json`.
pub(crate) const WINDOW_STATE_FILE: &str = "window-state.json";

/// Persisted window geometry, in physical pixels (the units tao's
/// `outer_position`/`inner_size` and the `WindowBuilder` Physical
/// setters use).
///
/// Two coordinate families, because the fork's restore path loses
/// geometry between creation and mount (Phase 4 fix wave — see
/// [`capture`]/[`builder_inner_size`]): `x`/`y` + `outer_width`/
/// `outer_height` are the canonical OUTER rect (what the user saw,
/// `GetWindowRect` space, the normal-state rect while maximized);
/// `width`/`height` are the inner (client) size of that same rect.
/// `frame_width`/`frame_height` is the creation-time frame delta
/// tao's `AdjustWindowRectEx` adds around a requested inner size,
/// read from the window style so it is independent of the maximize
/// state; `menu_height` is the menubar height the fork's default
/// menu costs the client AFTER creation; `scale_factor` is the
/// capture DPI scale (0.0 = unknown, legacy sidecars).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WindowStateData {
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub maximized: bool,
    pub outer_width: u32,
    pub outer_height: u32,
    pub frame_width: u32,
    pub frame_height: u32,
    pub menu_height: u32,
    pub scale_factor: f64,
}

/// One visible monitor in the same physical desktop coordinate
/// space as [`WindowStateData`] (origins may be negative for
/// monitors left of / above the primary): the full monitor rect
/// (`rcMonitor`, x/y/width/height) plus the work area (`rcWork`,
/// work_x/work_y/work_width/work_height — the monitor minus
/// taskbar bands) and the effective scale factor (DPI/96).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub work_x: i32,
    pub work_y: i32,
    pub work_width: u32,
    pub work_height: u32,
    pub scale: f64,
}

/// The settings directory, resolved by core so the sidecar always
/// lands beside `settings.json`.
pub(crate) fn settings_dir() -> Option<PathBuf> {
    vha_core::state::resolved_settings_dir()
}

/// Full sidecar path in the settings directory.
pub(crate) fn sidecar_path() -> Option<PathBuf> {
    settings_dir().map(|dir| dir.join(WINDOW_STATE_FILE))
}

/// Load and validate the sidecar at `path`. Missing file, unreadable
/// file, corrupt JSON, missing/wrong-typed legacy fields, or a zero
/// size all return `None`.
///
/// Compat: sidecars written before the fix wave carry only
/// `width`/`height`/`x`/`y`/`maximized`. They load with the outer
/// rect defaulting to the inner size and a zero frame delta, which
/// reproduces the legacy restore derivation (builder inner = the
/// stored inner size) for that first restore; the next capture
/// writes the full v2 fields. New fields, when present, must be
/// well-typed (and outer sizes positive) or the load is `None`.
pub(crate) fn load(path: &Path) -> Option<WindowStateData> {
    fn u32_field(object: &serde_json::Map<String, Value>, key: &str) -> Option<Option<u32>> {
        match object.get(key) {
            None => Some(None),
            Some(value) => u32::try_from(value.as_u64()?).ok().map(Some),
        }
    }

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
    let outer_width = u32_field(object, "outer_width")?.unwrap_or(width);
    let outer_height = u32_field(object, "outer_height")?.unwrap_or(height);
    if outer_width == 0 || outer_height == 0 {
        return None;
    }
    let frame_width = u32_field(object, "frame_width")?.unwrap_or(0);
    let frame_height = u32_field(object, "frame_height")?.unwrap_or(0);
    let menu_height = u32_field(object, "menu_height")?.unwrap_or(0);
    let scale_factor = match object.get("scale_factor") {
        None => 0.0,
        Some(value) => value.as_f64()?,
    };
    Some(WindowStateData {
        width,
        height,
        x,
        y,
        maximized,
        outer_width,
        outer_height,
        frame_width,
        frame_height,
        menu_height,
        scale_factor,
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
/// shortcut: this local tmp+rename dance duplicates the shared save path; revisit when the shared save (core/json_store) gains the needed options (pretty/backup variants).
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
        "outer_width": data.outer_width,
        "outer_height": data.outer_height,
        "frame_width": data.frame_width,
        "frame_height": data.frame_height,
        "menu_height": data.menu_height,
        "scale_factor": data.scale_factor,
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

/// Clamp `data`'s position so the window's OUTER rect is fully
/// inside a monitor's WORK area (`rcWork` — the monitor minus
/// taskbar bands; first intersecting monitor wins). Clamping the
/// outer rect against the work area (rather than the inner/client
/// rect against `rcMonitor`, the pre-fix behavior) keeps the whole
/// frame visible and on-screen above the taskbar. If the outer
/// rect intersects no work area (e.g. saved on a since-removed
/// monitor), the saved position is dropped — reset to the first
/// monitor's work origin — while sizes and maximized survive. With
/// no monitor information at all (`monitors` empty, non-Windows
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
    let right = i64::from(data.x) + i64::from(data.outer_width);
    let bottom = i64::from(data.y) + i64::from(data.outer_height);
    for monitor in monitors {
        let work_right = i64::from(monitor.work_x) + i64::from(monitor.work_width);
        let work_bottom = i64::from(monitor.work_y) + i64::from(monitor.work_height);
        let intersects = i64::from(data.x) < work_right
            && right > i64::from(monitor.work_x)
            && i64::from(data.y) < work_bottom
            && bottom > i64::from(monitor.work_y);
        if intersects {
            // Clamp into the work area; a window larger than the
            // work area pins its top-left to the work origin.
            let max_x = (work_right - i64::from(data.outer_width)).max(i64::from(monitor.work_x));
            let max_y =
                (work_bottom - i64::from(data.outer_height)).max(i64::from(monitor.work_y));
            return WindowStateData {
                x: i64::from(data.x).clamp(i64::from(monitor.work_x), max_x) as i32,
                y: i64::from(data.y).clamp(i64::from(monitor.work_y), max_y) as i32,
                ..data
            };
        }
    }
    WindowStateData {
        x: first.work_x,
        y: first.work_y,
        ..data
    }
}

/// The inner size to request from the tao WindowBuilder so the
/// created window lands on the saved OUTER rect.
///
/// Why this is not simply the saved inner size: tao creation
/// sizes the window as `requested_inner + frame` (its
/// `AdjustWindowRectEx` frame delta, measured at capture as
/// `frame_width`/`frame_height`), and afterwards the fork
/// attaches its default menubar, which shrinks the client area
/// by the menu height while leaving the outer rect untouched.
/// Requesting `outer − frame` therefore reproduces both the
/// outer rect (creation adds the frame back) and the client
/// (menu loss is inside the captured outer−inner delta, already
/// excluded from `frame`). The frame delta is rescaled from the
/// capture scale to the target monitor's scale when both are
/// known. Legacy sidecars (frame 0, outer = inner) reduce to the
/// pre-fix derivation.
/// shortcut: non-Windows uses the measured frame, Windows a style-derived value (menu height separate), revisit if measured geometry drifts on multi-monitor/mixed-DPI setups.
pub(crate) fn builder_inner_size(data: &WindowStateData, monitors: &[MonitorRect]) -> (u32, u32) {
    // Target monitor: the one whose work area contains the
    // (already clamped) origin; else the first; else unknown.
    let target_scale = monitors
        .iter()
        .find(|m| {
            data.x >= m.work_x
                && data.y >= m.work_y
                && i64::from(data.x) < i64::from(m.work_x) + i64::from(m.work_width)
                && i64::from(data.y) < i64::from(m.work_y) + i64::from(m.work_height)
        })
        .or_else(|| monitors.first())
        .map(|m| m.scale)
        .unwrap_or(data.scale_factor);
    let rescale = |frame: u32| -> u32 {
        if data.scale_factor > 0.0 && target_scale > 0.0 {
            (f64::from(frame) * target_scale / data.scale_factor).round() as u32
        } else {
            frame
        }
    };
    let inner_width = data.outer_width.saturating_sub(rescale(data.frame_width));
    let inner_height = data.outer_height.saturating_sub(rescale(data.frame_height));
    (inner_width.max(1), inner_height.max(1))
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
        use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

        // SAFETY: `EnumDisplayMonitors` passes back the `LPARAM` given
        // to it in `visible_monitors`, which is a live
        // `*mut Vec<MonitorRect>` for the duration of the synchronous
        // enumeration; the callback never outlives that call.
        let monitors = &mut *(list as *mut Vec<MonitorRect>);
        // SAFETY: `MONITORINFOEXW` is a plain C struct where zero is a
        // valid bit pattern; `cbSize` is set before the API call.
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: `monitor` is the handle supplied by the enumeration
        // and `info` is a valid initialized out-pointer of the right
        // type for the call.
        if GetMonitorInfoW(monitor, &mut info.monitorInfo) != 0 {
            let rect = info.monitorInfo.rcMonitor;
            let work = info.monitorInfo.rcWork;
            let (mut dpi_x, mut dpi_y) = (0u32, 0u32);
            // SAFETY: `monitor` is the handle supplied by the
            // enumeration; the two out-pointers are valid u32s.
            let scale = if GetDpiForMonitor(
                monitor,
                MDT_EFFECTIVE_DPI,
                &mut dpi_x,
                &mut dpi_y,
            ) == 0
                && dpi_x > 0
            {
                f64::from(dpi_x) / 96.0
            } else {
                1.0
            };
            monitors.push(MonitorRect {
                x: rect.left,
                y: rect.top,
                width: (rect.right - rect.left).max(0) as u32,
                height: (rect.bottom - rect.top).max(0) as u32,
                work_x: work.left,
                work_y: work.top,
                work_width: (work.right - work.left).max(0) as u32,
                work_height: (work.bottom - work.top).max(0) as u32,
                scale,
            });
        }
        1 // TRUE: keep enumerating.
    }

    let mut monitors = Vec::new();
    // SAFETY: `collect` matches MONITORENUMPROC's signature and stays
    // valid for the call; the `LPARAM` is the live `&mut monitors`
    // pointer the callback casts back, and the enumeration is
    // synchronous so `monitors` outlives every callback. Null HDC and
    // clip rect ask for all monitors.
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

/// Env-gated window-geometry trace (fix wave, Phase 4 leg (d)
/// investigation): when `VHA_WINDOW_TRACE` names a file, geometry
/// snapshots at the builder-request / mount / settled /
/// capture-close stages append one line each there. Same OnceLock
/// pattern as `VHA_KEY_TRACE` in app.rs; inert when unset.
static WINDOW_TRACE_PATH: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

pub(crate) fn window_trace_enabled() -> bool {
    WINDOW_TRACE_PATH
        .get_or_init(|| {
            std::env::var("VHA_WINDOW_TRACE")
                .ok()
                .filter(|value| !value.is_empty())
        })
        .is_some()
}

fn trace_line(line: String) {
    let path = WINDOW_TRACE_PATH.get_or_init(|| {
        std::env::var("VHA_WINDOW_TRACE")
            .ok()
            .filter(|value| !value.is_empty())
    });
    if let Some(path) = path {
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(file, "{line}");
        }
    }
}

/// Whether the window currently carries an HMENU and, if so, the
/// menu bar height in physical pixels (`SM_CYMENU` for this
/// process's DPI). Windows only; elsewhere `(false, 0)`.
#[cfg(windows)]
pub(crate) fn menu_height_of(window: &dioxus::desktop::tao::window::Window) -> (bool, u32) {
    use dioxus::desktop::tao::platform::windows::WindowExtWindows;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMenu, GetSystemMetrics, SM_CYMENU};

    // tao's WindowExtWindows::hwnd returns the raw handle as isize;
    // windows-sys HWND is a *mut c_void alias.
    let hwnd = window.hwnd() as *mut std::ffi::c_void;
    // SAFETY: `hwnd` is the live handle of the window borrowed by the
    // caller; both calls only read window/process state and take no
    // other pointers.
    unsafe {
        if GetMenu(hwnd).is_null() {
            (false, 0)
        } else {
            (true, GetSystemMetrics(SM_CYMENU).max(0) as u32)
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn menu_height_of(_window: &dioxus::desktop::tao::window::Window) -> (bool, u32) {
    (false, 0)
}

fn monitors_trace(monitors: &[MonitorRect]) -> String {
    monitors
        .iter()
        .map(|m| {
            format!(
                "[mon {}x{}@{},{} work {}x{}@{},{} scale {}]",
                m.width, m.height, m.x, m.y, m.work_width, m.work_height, m.work_x, m.work_y,
                m.scale
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Log one live-window geometry snapshot (`stage` = mount /
/// settled / capture-close). No-op when the trace env is unset.
pub(crate) fn trace_window_stage(stage: &str, window: &dioxus::desktop::tao::window::Window) {
    if !window_trace_enabled() {
        return;
    }
    let pos = window
        .outer_position()
        .map(|p| format!("{},{}", p.x, p.y))
        .unwrap_or_else(|_| "ERR".to_string());
    let outer = window.outer_size();
    let inner = window.inner_size();
    let (menu_present, menu_height) = menu_height_of(window);
    trace_line(format!(
        "stage={stage} outer_pos={pos} outer={}x{} inner={}x{} scale={} maximized={} menuPresent={menu_present} menuHeight={menu_height} monitors={}",
        outer.width,
        outer.height,
        inner.width,
        inner.height,
        window.scale_factor(),
        window.is_maximized(),
        monitors_trace(&visible_monitors())
    ));
}

/// Log the launch-time restore decision in `main`: the clamped
/// saved state, the monitors it was clamped against, and the inner
/// size handed to the WindowBuilder. No-op when unset.
pub(crate) fn trace_builder_request(
    clamped: &WindowStateData,
    monitors: &[MonitorRect],
    builder_inner: (u32, u32),
) {
    if !window_trace_enabled() {
        return;
    }
    trace_line(format!(
        "stage=builder-request saved={clamped:?} builderInner={}x{} monitors={}",
        builder_inner.0,
        builder_inner.1,
        monitors_trace(monitors)
    ));
}

/// The window's restored (normal-state) outer rect from
/// `GetWindowPlacement`'s `rcNormalPosition`: while maximized the live
/// outer rect is the maximized one, but a later launch must reopen at
/// the pre-maximize geometry. `None` when the platform cannot report
/// it (the live rect is then kept).
#[cfg(windows)]
fn normal_outer_rect(
    window: &dioxus::desktop::tao::window::Window,
) -> Option<(i32, i32, u32, u32)> {
    use dioxus::desktop::tao::platform::windows::WindowExtWindows;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowPlacement, WINDOWPLACEMENT};

    let hwnd = window.hwnd() as *mut std::ffi::c_void;
    // SAFETY: `WINDOWPLACEMENT` is a plain C struct where zero is a
    // valid bit pattern; `length` is set before the API call.
    let mut placement: WINDOWPLACEMENT = unsafe { std::mem::zeroed() };
    placement.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
    // SAFETY: `hwnd` is the live handle of the window borrowed by the
    // caller; `placement` is a valid initialized out-pointer of the
    // right type and is only read after the call succeeds.
    if unsafe { GetWindowPlacement(hwnd, &mut placement) } == 0 {
        return None;
    }
    let rect = placement.rcNormalPosition;
    Some((
        rect.left,
        rect.top,
        (rect.right - rect.left).max(0) as u32,
        (rect.bottom - rect.top).max(0) as u32,
    ))
}

#[cfg(not(windows))]
fn normal_outer_rect(
    _window: &dioxus::desktop::tao::window::Window,
) -> Option<(i32, i32, u32, u32)> {
    None
}

/// Outer rect to persist: the live one normally, the normal-state one
/// while maximized (falling back to live when it cannot be read).
fn saved_outer_rect(
    maximized: bool,
    live: (i32, i32, u32, u32),
    normal: Option<(i32, i32, u32, u32)>,
) -> (i32, i32, u32, u32) {
    if maximized {
        normal.unwrap_or(live)
    } else {
        live
    }
}

/// The frame tao's creation adds around a requested inner size,
/// read from the window style with the same `AdjustWindowRectEx`
/// call tao makes at creation (no menu: the builder passes none,
/// and the menubar attached afterwards is accounted separately by
/// [`menu_height_of`]). Unlike the live outer−inner gap this is
/// independent of the maximize state, so it describes the
/// normal-state rect saved beside it. `None` when the platform
/// cannot report it.
#[cfg(windows)]
fn creation_frame(window: &dioxus::desktop::tao::window::Window) -> Option<(u32, u32)> {
    use dioxus::desktop::tao::platform::windows::WindowExtWindows;
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AdjustWindowRectEx, GetWindowLongW, GWL_EXSTYLE, GWL_STYLE,
    };

    let hwnd = window.hwnd() as *mut std::ffi::c_void;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `hwnd` is the live handle of the window borrowed by the
    // caller; `rect` is a valid in/out RECT, and the two style queries
    // only read window state.
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if AdjustWindowRectEx(&mut rect, style, 0, ex_style) == 0 {
            return None;
        }
    }
    Some((
        (rect.right - rect.left).max(0) as u32,
        (rect.bottom - rect.top).max(0) as u32,
    ))
}

#[cfg(not(windows))]
fn creation_frame(_window: &dioxus::desktop::tao::window::Window) -> Option<(u32, u32)> {
    None
}

/// Inner (client) size for an outer rect, the creation frame and the
/// menubar. [`capture`] stores it; [`builder_inner_size`] is its
/// pre-menu inverse at restore (the builder must pre-pay the menu the
/// post-creation attach removes).
fn inner_from_outer(outer: (u32, u32), frame: (u32, u32), menu_height: u32) -> (u32, u32) {
    (
        outer.0.saturating_sub(frame.0),
        outer.1.saturating_sub(frame.1).saturating_sub(menu_height),
    )
}

/// Capture the current geometry from a tao window handle:
/// outer position/size, inner size, scale factor, maximized
/// state, and the menubar cost. The saved outer rect is the
/// normal-state one while maximized, and the frame delta is read
/// from the window style ([`creation_frame`]) rather than from the
/// live outer−inner gap, so every stored field describes that same
/// normal rect; the post-creation menubar cost is measured live
/// (`GetMenu` + `SM_CYMENU` — not a hardcoded constant: it scales
/// with DPI and is 0 when no menu is attached). `None` when the
/// platform cannot report an outer position.
pub(crate) fn capture(window: &dioxus::desktop::tao::window::Window) -> Option<WindowStateData> {
    let position = window.outer_position().ok()?;
    let inner = window.inner_size();
    let outer = window.outer_size();
    let (menu_present, menu_height) = menu_height_of(window);
    let menu_height = if menu_present { menu_height } else { 0 };
    let maximized = window.is_maximized();
    // While maximized the live rect is the maximized one; store the
    // normal-state rect so the next launch restores the old geometry.
    let (x, y, outer_width, outer_height) = saved_outer_rect(
        maximized,
        (position.x, position.y, outer.width, outer.height),
        if maximized {
            normal_outer_rect(window)
        } else {
            None
        },
    );
    let (frame_width, frame_height) = creation_frame(window).unwrap_or((
        outer.width.saturating_sub(inner.width),
        outer
            .height
            .saturating_sub(inner.height)
            .saturating_sub(menu_height),
    ));
    let (width, height) = inner_from_outer(
        (outer_width, outer_height),
        (frame_width, frame_height),
        menu_height,
    );
    Some(WindowStateData {
        width,
        height,
        x,
        y,
        maximized,
        outer_width,
        outer_height,
        frame_width,
        frame_height,
        menu_height,
        scale_factor: window.scale_factor(),
    })
}

/// Capture `window`'s geometry and persist it to the sidecar in
/// the settings directory.
pub(crate) fn save_from_window(window: &dioxus::desktop::tao::window::Window) -> io::Result<()> {
    trace_window_stage("capture-close", window);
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
        builder_inner_size, clamp_to_visible, inner_from_outer, load, save, saved_outer_rect,
        MonitorRect, WindowStateData, WINDOW_STATE_FILE,
    };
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
        // Outer = inner + frame(18x47) + menu(0x25), as capture()
        // decomposes a live window at scale 1.25.
        WindowStateData {
            width: 800,
            height: 600,
            x: 100,
            y: 50,
            maximized: false,
            outer_width: 818,
            outer_height: 672,
            frame_width: 18,
            frame_height: 47,
            menu_height: 25,
            scale_factor: 1.25,
        }
    }

    fn monitor(x: i32, y: i32, width: u32, height: u32) -> MonitorRect {
        // Work area defaults to the full monitor rect (no taskbar);
        // clamp tests that exercise rcWork build their rects with
        // `monitor_with_work` instead.
        MonitorRect {
            x,
            y,
            width,
            height,
            work_x: x,
            work_y: y,
            work_width: width,
            work_height: height,
            scale: 1.0,
        }
    }

    fn monitor_with_work(
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        work_x: i32,
        work_y: i32,
        work_width: u32,
        work_height: u32,
        scale: f64,
    ) -> MonitorRect {
        MonitorRect {
            x,
            y,
            width,
            height,
            work_x,
            work_y,
            work_width,
            work_height,
            scale,
        }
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
        // A present-but-wrong-typed v2 field also fails the load.
        std::fs::write(
            &path,
            br#"{"width":800,"height":600,"x":0,"y":0,"maximized":false,"outer_width":"818"}"#,
        )
        .unwrap();
        assert_eq!(load(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_legacy_sidecar_without_v2_fields_loads_with_defaults() {
        // Pre-fix sidecar (five fields only): outer defaults to the
        // inner size, frame/menu default to 0, scale unknown — the
        // legacy restore derivation for its first restore.
        let dir = temp_dir("legacy");
        let path = dir.join(WINDOW_STATE_FILE);
        std::fs::write(
            &path,
            br#"{"width":1262,"height":728,"x":140,"y":100,"maximized":false}"#,
        )
        .unwrap();
        assert_eq!(
            load(&path),
            Some(WindowStateData {
                width: 1262,
                height: 728,
                x: 140,
                y: 100,
                maximized: false,
                outer_width: 1262,
                outer_height: 728,
                frame_width: 0,
                frame_height: 0,
                menu_height: 0,
                scale_factor: 0.0,
            })
        );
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
        // Outer 818x672 at 1500,900: right/bottom edges exceed the
        // 1920x1080 work area; clamped on OUTER dims to
        // (1920-818, 1080-672), fully visible.
        let data = WindowStateData {
            x: 1500,
            y: 900,
            ..sample()
        };
        let monitors = [monitor(0, 0, 1920, 1080)];
        let clamped = clamp_to_visible(data, &monitors);
        assert_eq!((clamped.x, clamped.y), (1102, 408));
        assert_eq!((clamped.outer_width, clamped.outer_height), (818, 672));
        assert_eq!((clamped.width, clamped.height), (800, 600));
    }

    #[test]
    fn clamp_uses_outer_dims_against_work_area_not_monitor() {
        // Taskbar eats the bottom 60px: work height 1020 of a
        // 1080 monitor. Outer bottom at 400+672=1072 fits the
        // MONITOR (1080) but not the work area (1020), and the
        // inner bottom (400+600=1000) would fit both — only
        // outer-vs-rcWork clamping moves this window (to
        // y=1020-672=348).
        let data = WindowStateData { y: 400, ..sample() };
        let monitors = [monitor_with_work(0, 0, 1920, 1080, 0, 0, 1920, 1020, 1.25)];
        let clamped = clamp_to_visible(data, &monitors);
        assert_eq!((clamped.x, clamped.y), (100, 348));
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
    fn saved_outer_rect_uses_the_normal_rect_only_when_maximized() {
        let live = (10, 20, 1920, 1080);
        let normal = Some((100, 50, 800, 600));
        // Restored windows save exactly what is on screen.
        assert_eq!(saved_outer_rect(false, live, normal), live);
        // Maximized windows save the pre-maximize rect.
        assert_eq!(saved_outer_rect(true, live, normal), (100, 50, 800, 600));
        // Without a normal rect the live one is the fallback.
        assert_eq!(saved_outer_rect(true, live, None), live);
    }

    #[test]
    fn inner_from_outer_roundtrips_with_builder_inner_size() {
        // The capture-side conversion (outer − frame − menu) and the
        // restore-side one (outer − frame) describe the same window:
        // the builder pre-pays the menu the post-creation attach
        // removes from the client.
        let outer = (1280, 800);
        let frame = (18, 47);
        let menu_height = 25;
        assert_eq!(inner_from_outer(outer, frame, menu_height), (1262, 728));
        let data = WindowStateData {
            width: 1262,
            height: 728,
            outer_width: outer.0,
            outer_height: outer.1,
            frame_width: frame.0,
            frame_height: frame.1,
            menu_height,
            ..sample()
        };
        let monitors = [monitor_with_work(0, 0, 1920, 1080, 0, 0, 1920, 1020, 1.25)];
        assert_eq!(builder_inner_size(&data, &monitors), (1262, 753));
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
        assert_eq!((clamped.outer_width, clamped.outer_height), (818, 672));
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
            outer_width: 3000,
            outer_height: 2000,
            x: 100,
            y: 100,
            ..sample()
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
    fn builder_inner_size_same_scale_recovers_outer_and_client() {
        // Task21 leg (d) geometry at scale 1.25: captured outer
        // 1280x800, inner 1262x728, frame 18x47, menu 25. The
        // builder must be asked for outer-frame = 1262x753:
        // creation adds the frame back (outer 1280x800), the
        // post-creation menubar takes its 25px from the client
        // (1262x728) — both canonical rects reproduced.
        let data = WindowStateData {
            width: 1262,
            height: 728,
            outer_width: 1280,
            outer_height: 800,
            frame_width: 18,
            frame_height: 47,
            ..sample()
        };
        let monitors = [monitor_with_work(0, 0, 1920, 1080, 0, 0, 1920, 1020, 1.25)];
        assert_eq!(builder_inner_size(&data, &monitors), (1262, 753));
        // Sample geometry: 818x672 - 18x47 = 800x625 (client 600 +
        // menu 25 the builder must pre-pay).
        assert_eq!(builder_inner_size(&sample(), &monitors), (800, 625));
    }

    #[test]
    fn builder_inner_size_legacy_sidecar_reduces_to_stored_inner() {
        // No frame captured (legacy defaults): builder gets the
        // stored inner size, the pre-fix derivation.
        let data = WindowStateData {
            width: 1262,
            height: 728,
            outer_width: 1262,
            outer_height: 728,
            frame_width: 0,
            frame_height: 0,
            menu_height: 0,
            scale_factor: 0.0,
            ..sample()
        };
        let monitors = [monitor_with_work(0, 0, 1920, 1080, 0, 0, 1920, 1020, 1.25)];
        assert_eq!(builder_inner_size(&data, &monitors), (1262, 728));
        // No monitors at all: still the legacy identity.
        assert_eq!(builder_inner_size(&data, &[]), (1262, 728));
    }

    #[test]
    fn builder_inner_size_rescales_frame_to_target_scale() {
        // Captured at scale 1.25 (frame 18x47), restored onto a
        // scale-1.0 monitor: frame rescales by 1.0/1.25
        // (18->14.4->14, 47->37.6->38), builder = outer - frame.
        let data = WindowStateData {
            width: 1262,
            height: 728,
            outer_width: 1280,
            outer_height: 800,
            frame_width: 18,
            frame_height: 47,
            ..sample()
        };
        let monitors = [monitor(0, 0, 1920, 1080)]; // scale 1.0
        assert_eq!(builder_inner_size(&data, &monitors), (1266, 762));
    }
}
