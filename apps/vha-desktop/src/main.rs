//! Phase 2 Task 1 fork-gate prototype: minimal app proving the vendored
//! dioxus-desktop close-veto patch (`DesktopService::set_on_close_handler`).
//!
//! Trial flow: "Make dirty" + "Break save dir", then close (x) -> the veto
//! handler tries to save, fails, records the error and vetoes, so the
//! window stays visible. "Fix save dir", then close again -> the handler
//! saves `spike-state.json`, clears dirty and proceeds, so the process
//! exits. This binary is a gate prototype only; production save wiring
//! replaces `save_marker` in Task 7.

use dioxus::desktop::use_window;
use dioxus::prelude::*;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Shared close state read by the veto handler. The handler only ever
/// touches this snapshot, never Dioxus Signals.
struct CloseSnapshot {
    dirty: bool,
    save_dir: PathBuf,
    last_error: Option<String>,
}

fn out_root() -> PathBuf {
    std::env::temp_dir().join("opencode").join("fork-gate-out")
}

fn good_save_dir() -> PathBuf {
    out_root()
}

/// Regular file whose presence makes `broken_save_dir()` uncreatable:
/// `create_dir_all` fails when a parent component is an existing file.
fn blocker_file() -> PathBuf {
    out_root().join("fork-gate-blocker")
}

fn broken_save_dir() -> PathBuf {
    blocker_file().join("sub")
}

fn ensure_blocker_file() {
    let root = out_root();
    let _ = std::fs::create_dir_all(&root);
    let blocker = blocker_file();
    if !blocker.exists() {
        let _ = std::fs::write(&blocker, b"fork gate blocker\n");
    }
}

/// Minimal prototype save (Task 7 replaces this with the core save path):
/// create the directory and write the marker the gate trials check for.
fn save_marker(dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let dest = dir.join("spike-state.json");
    std::fs::write(&dest, "fork-gate-close-save")
        .map_err(|e| format!("write {}: {e}", dest.display()))
}

fn snapshot_status(snap: &CloseSnapshot) -> String {
    match &snap.last_error {
        Some(e) => format!(
            "dirty={} save_dir={} close error: {e}",
            snap.dirty,
            snap.save_dir.display()
        ),
        None => format!(
            "dirty={} save_dir={}",
            snap.dirty,
            snap.save_dir.display()
        ),
    }
}

fn main() {
    ensure_blocker_file();
    dioxus::LaunchBuilder::new()
        .with_cfg(desktop! {
            dioxus::desktop::Config::new()
                .with_window(
                    dioxus::desktop::tao::window::WindowBuilder::new()
                        .with_title("VHA Fork Gate Prototype"),
                )
        })
        .launch(App);
}

#[component]
fn App() -> Element {
    let snapshot = use_hook(|| {
        Arc::new(Mutex::new(CloseSnapshot {
            dirty: false,
            save_dir: good_save_dir(),
            last_error: None,
        }))
    });
    let mut status = use_signal(String::new);
    let desktop = use_window();

    // Register the close-veto handler once. It captures an Arc clone of
    // the snapshot and never touches Dioxus Signals.
    let handler_snapshot = snapshot.clone();
    let desktop_for_handler = desktop.clone();
    use_hook(move || {
        desktop_for_handler.set_on_close_handler(move || {
            let mut snap = handler_snapshot.lock().unwrap();
            if !snap.dirty {
                return true;
            }
            match save_marker(&snap.save_dir) {
                Ok(()) => {
                    snap.dirty = false;
                    snap.last_error = None;
                    true
                }
                Err(e) => {
                    snap.last_error = Some(e);
                    false
                }
            }
        });
    });

    // Reflect snapshot changes in the status Signal. The veto handler
    // above never touches Signals; this watcher (200 ms poll) copies a
    // newly recorded close error into the status text. A watcher is
    // needed because during the gate's 3 s no-input idle there is no
    // render trigger that would otherwise paint the recorded error.
    let watcher_snapshot = snapshot.clone();
    use_future(move || {
        let watcher_snapshot = watcher_snapshot.clone();
        async move {
            let mut last_seen: Option<String> = None;
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                let current = watcher_snapshot.lock().unwrap().last_error.clone();
                if current != last_seen {
                    if let Some(e) = &current {
                        status.set(format!("close error: {e}"));
                    }
                    last_seen = current;
                }
            }
        }
    });

    let make_dirty_snapshot = snapshot.clone();
    let break_snapshot = snapshot.clone();
    let fix_snapshot = snapshot.clone();

    let status_now = status.read().clone();

    rsx! {
        div {
            h1 { "VHA Fork Gate Prototype" }
            p { "status: {status_now}" }
            button {
                onclick: move |_| {
                    let mut snap = make_dirty_snapshot.lock().unwrap();
                    snap.dirty = true;
                    snap.last_error = None;
                    status.set(snapshot_status(&snap));
                },
                "Make dirty"
            }
            button {
                onclick: move |_| {
                    ensure_blocker_file();
                    let mut snap = break_snapshot.lock().unwrap();
                    snap.save_dir = broken_save_dir();
                    status.set(snapshot_status(&snap));
                },
                "Break save dir"
            }
            button {
                onclick: move |_| {
                    let mut snap = fix_snapshot.lock().unwrap();
                    snap.save_dir = good_save_dir();
                    status.set(snapshot_status(&snap));
                },
                "Fix save dir"
            }
        }
    }
}
