//! Single-instance guard + launch forwarding (Phase 4 Task 3).
//!
//! Startup order in `main` is binding: this module is consulted
//! after portable detection (env set) and BEFORE `VhaState::new()`
//! and window creation.
//!
//! - Primary process: `try_acquire_single_instance` creates the
//!   named mutex `Local\VideoHubApp3` (per-session scope). The guard
//!   is leaked with `std::mem::forget` in `main`, so the handle is
//!   intentionally never closed: the mutex must stay held for the
//!   whole process lifetime, and an explicit forget makes an
//!   accidental early drop (which would release the name while the
//!   pipe listener is still running) impossible. The OS releases
//!   the mutex when the process exits.
//! - Duplicate process: mutex creation reports
//!   `ERROR_ALREADY_EXISTS`, so `main` forwards its `.vha2` argv
//!   path (if any) over the named pipe and exits 0 without creating
//!   state or a window. A failed forward reports failure instead
//!   (exit 1 via `duplicate_exit_code`): exiting 0 would silently
//!   lose the launch file. A hard `CreateMutexW` failure is a
//!   distinct tri-state (`Failed`): `main` logs it and exits
//!   non-zero WITHOUT forwarding — conflating it with `Duplicate`
//!   would silently drop the launch the same way.
//! - Primary listener: a spawned thread accepts one connection per
//!   launch, reads the UTF-8 path up to the newline terminator (or
//!   EOF), and routes it through core
//!   `handlers::handle_external_hub_path` (below).
//!
//! Warm-open routing choice: `handle_external_hub_path` is safe to
//! call directly from the pipe thread — it only loads an atomic
//! (`frontend_ready`), writes a `Mutex` stash
//! (`set_launch_file`), or emits into the unbounded channel sink
//! (never blocks, never touches a Signal). When the frontend is
//! ready it emits `open-hub-file-from-os`; the Dioxus event bridge
//! in `app.rs` previously dropped that channel as unhandled (the
//! channel was designed for the Angular listener), so the bridge
//! now handles it by calling core `open_hub_with_feedback`
//! directly from the event-bridge context (flush-before-switch +
//! open), which is the path that actually opens the hub in the
//! running UI. When the frontend is not ready yet, the core
//! handler stashes the path and the existing cold-open future in
//! `app.rs` pulls it at startup — that early-arrival case needs no
//! bridge involvement and is preserved as-is.
//!
//! On Unix the same contract uses one Unix domain socket instead of
//! a mutex plus a pipe: binding
//! `$XDG_RUNTIME_DIR/vha-desktop-{user}.sock` (falling back to the
//! temp directory, user reduced to ASCII alphanumerics) is the
//! single-instance claim, a duplicate connects and writes its launch
//! path as one line, and the primary's listener thread accepts
//! connections and routes them through `handle_external_hub_path`
//! exactly like the pipe thread. A socket left behind by an
//! abnormal exit is detected (connect refused) and reclaimed; the
//! socket is owner-only (0600) and removed when `main` returns.
//!
//! The Unix path is unit-tested on Linux in this repository, but the
//! full desktop app has not been run on Linux or macOS.

use std::path::PathBuf;
use std::sync::Arc;

#[cfg(unix)]
use std::io::{Read, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(unix)]
use std::path::Path;
#[cfg(unix)]
use std::time::Duration;

use vha_core::state::VhaState;

/// Shared base name for the mutex and the pipe (single source; the
/// `Local\` prefix scopes the mutex to the logon session and the
/// pipe lives in the same session namespace by default). Only the
/// tests below consume it; the runtime names are literal constants.
#[cfg(test)]
pub(crate) const INSTANCE_NAME: &str = "VideoHubApp3";

/// Named mutex created (before state/window) to claim the
/// single-instance slot.
pub(crate) const MUTEX_NAME: &str = "Local\\VideoHubApp3";

/// Named pipe a duplicate process forwards its launch path through.
pub(crate) const PIPE_NAME: &str = r"\\.\pipe\VideoHubApp3";

/// Token holding the single-instance claim for the process lifetime.
/// On Windows the mutex handle is intentionally never closed (see the
/// module doc) and is leaked via `std::mem::forget` in `main`; on
/// Unix the guard owns the socket path and removes it on drop.
#[allow(dead_code)]
pub(crate) struct SingleInstanceGuard {
    #[cfg(windows)]
    handle: usize,
    #[cfg(unix)]
    socket_path: PathBuf,
}

#[cfg(unix)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        // Best effort: an abnormal exit leaves the file behind and
        // the next launch reclaims it as stale.
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

/// Win32 `ERROR_ALREADY_EXISTS` code (mirrors the windows-sys
/// constant of the same name; kept local so the pure classifier
/// below needs no Win32 types).
const ERROR_ALREADY_EXISTS_CODE: u32 = 183;

/// Outcome of one `CreateMutexW` attempt, classified purely from
/// (handle-is-null, last-error) so the decision is unit-testable
/// without touching Win32.
#[derive(Debug, PartialEq, Eq)]
enum MutexOutcome {
    /// Handle obtained and the mutex was created by this process
    /// (a non-183 last-error alongside a live handle is stale
    /// thread state from before the call and is ignored).
    Created,
    /// Handle obtained but the named mutex already existed:
    /// another instance owns the slot.
    AlreadyExists,
    /// No handle: creation failed outright with this code.
    Failed(u32),
}

fn classify_mutex_outcome(handle_is_null: bool, last_error: u32) -> MutexOutcome {
    if handle_is_null {
        MutexOutcome::Failed(last_error)
    } else if last_error == ERROR_ALREADY_EXISTS_CODE {
        MutexOutcome::AlreadyExists
    } else {
        MutexOutcome::Created
    }
}

/// Tri-state result of claiming the single-instance slot. The
/// distinction matters to the caller: `Duplicate` may forward and
/// exit 0, while `Failed` must neither forward nor exit 0 (the
/// launch file would be silently lost and the failure invisible).
pub(crate) enum SingleInstance {
    /// This process claimed the slot (created the Windows mutex or
    /// bound the Unix socket) and owns it.
    Primary(SingleInstanceGuard),
    /// Another instance owns the slot (Windows
    /// `ERROR_ALREADY_EXISTS`; Unix socket already served): a
    /// primary instance is running.
    Duplicate,
    /// The platform claim failed outright (Windows `CreateMutexW`
    /// with no handle; Unix bind/connect error) with this OS error
    /// code.
    Failed(u32),
}

/// Exit code for the duplicate branch: 0 when there was nothing to
/// forward or the forward succeeded; 1 when a launch file was
/// present but forwarding it failed (the hub never reaches the
/// running instance, so the duplicate launch must not report
/// success).
pub(crate) fn duplicate_exit_code(has_launch_file: bool, forwarded: bool) -> i32 {
    if has_launch_file && !forwarded {
        1
    } else {
        0
    }
}

/// UTF-16LE, NUL-terminated form of an instance name for Win32 `*W`
/// APIs.
fn wide_name(name: &str) -> Vec<u16> {
    name.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(crate) fn mutex_name_wide() -> Vec<u16> {
    wide_name(MUTEX_NAME)
}

pub(crate) fn pipe_name_wide() -> Vec<u16> {
    wide_name(PIPE_NAME)
}

/// Forward payload: the path as UTF-8 terminated by `\n`. Windows
/// paths cannot contain `\n`/`\r`, so the terminator is unambiguous.
pub(crate) fn encode_forward_payload(path: &str) -> Vec<u8> {
    let mut payload = path.trim_end_matches(['\r', '\n']).as_bytes().to_vec();
    payload.push(b'\n');
    payload
}

/// Inverse of `encode_forward_payload`: reads up to the first line
/// terminator (or the whole payload at EOF). Empty / whitespace-only
/// / non-UTF-8 payloads yield `None` (a duplicate launched without a
/// `.vha2` argument forwards nothing, and a garbled connection must
/// never reach the open handler).
pub(crate) fn decode_forward_payload(payload: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(payload).ok()?;
    let line = text.lines().next()?;
    if line.trim().is_empty() {
        return None;
    }
    Some(line.to_string())
}

#[cfg(windows)]
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, GENERIC_WRITE, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    SetLastError,
};
#[cfg(windows)]
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FlushFileBuffers, ReadFile, WriteFile, OPEN_EXISTING, PIPE_ACCESS_INBOUND,
};
#[cfg(windows)]
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PeekNamedPipe, WaitNamedPipeW,
    PIPE_READMODE_MESSAGE, PIPE_TYPE_MESSAGE, PIPE_WAIT,
};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::CreateMutexW;

/// Claim the single-instance slot. `Primary` when this process
/// created the mutex; `Duplicate` when it already existed
/// (`ERROR_ALREADY_EXISTS`); `Failed(code)` when `CreateMutexW`
/// failed outright. The last-error code is captured immediately
/// after the call, before any other Win32 call can overwrite it
/// (e.g. the `CloseHandle` on the duplicate path).
#[cfg(windows)]
pub(crate) fn try_acquire_single_instance() -> SingleInstance {
    let name = mutex_name_wide();
    // SAFETY: plain Win32 calls. `name` is NUL-terminated UTF-16 and
    // outlives the call; a null security descriptor requests default
    // access. The returned handle (if any) is owned by the caller and
    // either stored in `SingleInstanceGuard` or closed below.
    //
    // `SetLastError(0)` first: the thread's last-error value is stale
    // state from before this call, and a leftover 183
    // (`ERROR_ALREADY_EXISTS`) would misclassify a freshly created
    // mutex as a duplicate (making this process exit while no primary
    // exists).
    let (handle, last_error) = unsafe {
        SetLastError(0);
        let handle = CreateMutexW(std::ptr::null::<SECURITY_ATTRIBUTES>(), 0, name.as_ptr());
        (handle, GetLastError())
    };
    match classify_mutex_outcome(handle.is_null(), last_error) {
        MutexOutcome::Created => SingleInstance::Primary(SingleInstanceGuard {
            handle: handle as usize,
        }),
        MutexOutcome::AlreadyExists => {
            // SAFETY: `handle` is a live handle returned by
            // `CreateMutexW` above and owned here; it is closed
            // exactly once, and the mutex name stays owned by the
            // other process.
            unsafe {
                CloseHandle(handle);
            }
            SingleInstance::Duplicate
        }
        MutexOutcome::Failed(code) => SingleInstance::Failed(code),
    }
}

/// Socket file name shared by every launch of this app for one user.
/// The user part keeps only ASCII alphanumerics so the name is valid
/// on every filesystem; an empty result falls back to `user`.
#[cfg(unix)]
fn socket_file_name(user: &str) -> String {
    let normalized: String = user.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let normalized = if normalized.is_empty() {
        "user".to_string()
    } else {
        normalized
    };
    format!("vha-desktop-{normalized}.sock")
}

/// Resolve the single-instance socket path: the per-login runtime
/// directory when the session provides one, else the temp directory.
#[cfg(unix)]
fn socket_path_for(runtime_dir: Option<&Path>, temp_dir: &Path, user: &str) -> PathBuf {
    runtime_dir.unwrap_or(temp_dir).join(socket_file_name(user))
}

#[cfg(unix)]
fn unix_socket_path() -> PathBuf {
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_default();
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    socket_path_for(runtime_dir.as_deref(), &std::env::temp_dir(), &user)
}

/// Outcome of one Unix socket bind attempt (the analogue of
/// `MutexOutcome`): the first process to bind the path owns the slot.
#[cfg(unix)]
enum SocketClaim {
    Primary(UnixListener),
    Duplicate,
    Failed(u32),
}

/// Whether a failed connect to an existing socket path means the
/// socket is stale (its owner exited without unlinking it) rather
/// than a live instance we must not compete with.
#[cfg(unix)]
fn is_stale_connect_error(kind: std::io::ErrorKind) -> bool {
    matches!(
        kind,
        std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound
    )
}

/// Bind the socket and restrict it to the owner. A set-permissions
/// failure removes the just-created socket so it cannot linger as a
/// stale entry, then reports the failure.
#[cfg(unix)]
fn bind_socket(path: &Path) -> std::io::Result<UnixListener> {
    let listener = UnixListener::bind(path)?;
    if let Err(error) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)) {
        drop(listener);
        let _ = std::fs::remove_file(path);
        return Err(error);
    }
    Ok(listener)
}

#[cfg(unix)]
fn error_code(error: &std::io::Error) -> u32 {
    error.raw_os_error().unwrap_or(1) as u32
}

/// Claim the socket path. A successful bind is the claim;
/// `AddrInUse` is either a live primary (connect succeeds) or a
/// leftover socket from an abnormal exit (connect refused: unlink
/// and rebind).
///
/// shortcut: two launches reclaiming the same stale socket at once
/// can both bind (unlink and bind are not atomic) and both start;
/// add an OS-level lock if that ever matters.
#[cfg(unix)]
fn claim_socket(path: &Path) -> SocketClaim {
    match bind_socket(path) {
        Ok(listener) => SocketClaim::Primary(listener),
        Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
            match UnixStream::connect(path) {
                Ok(_) => SocketClaim::Duplicate,
                Err(connect_error) if is_stale_connect_error(connect_error.kind()) => {
                    let _ = std::fs::remove_file(path);
                    match bind_socket(path) {
                        Ok(listener) => SocketClaim::Primary(listener),
                        Err(error) => SocketClaim::Failed(error_code(&error)),
                    }
                }
                // Cannot tell whether the owner is alive: treat it as
                // a duplicate so two instances never start.
                Err(_) => SocketClaim::Duplicate,
            }
        }
        Err(error) => SocketClaim::Failed(error_code(&error)),
    }
}

/// The bound listener handed from the claim to the listener thread.
/// A process-wide slot is needed because `spawn_pipe_listener` only
/// receives the state and sink (the Windows pipe server likewise
/// creates its pipe inside the thread).
#[cfg(unix)]
static LISTENER_SLOT: std::sync::Mutex<Option<UnixListener>> = std::sync::Mutex::new(None);

#[cfg(unix)]
pub(crate) fn try_acquire_single_instance() -> SingleInstance {
    let path = unix_socket_path();
    match claim_socket(&path) {
        SocketClaim::Primary(listener) => {
            let mut slot = LISTENER_SLOT
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *slot = Some(listener);
            SingleInstance::Primary(SingleInstanceGuard { socket_path: path })
        }
        SocketClaim::Duplicate => SingleInstance::Duplicate,
        SocketClaim::Failed(code) => SingleInstance::Failed(code),
    }
}

#[cfg(not(any(windows, unix)))]
pub(crate) fn try_acquire_single_instance() -> SingleInstance {
    // Other targets are unverified: no platform claim, always primary.
    SingleInstance::Primary(SingleInstanceGuard {})
}

/// Win32 `ERROR_MORE_DATA` code (mirrors the windows-sys constant; kept
/// local so the pure read-loop decision needs no Win32 types).
const ERROR_MORE_DATA_CODE: u32 = 234;
/// Upper bound on one forwarded payload: a `.vha2` path is far below
/// it; the cap only bounds a misbehaving local client.
const MAX_PIPE_PAYLOAD: usize = 8192;

/// Whether one `ReadFile` result leaves more of the message to read.
/// A message-mode pipe whose message is larger than the buffer returns
/// FALSE with `ERROR_MORE_DATA` plus the bytes read so far: that is not
/// an error and must keep looping. EOF (0 bytes), the `\n` terminator
/// and the size cap stop the read.
fn pipe_read_continues(
    ok: bool,
    last_error: u32,
    bytes_read: u32,
    payload_len: usize,
    has_newline: bool,
) -> bool {
    let more_data = !ok && last_error == ERROR_MORE_DATA_CODE;
    (ok || more_data) && bytes_read > 0 && !has_newline && payload_len < MAX_PIPE_PAYLOAD
}

/// How long the server waits for a connected client to send data
/// before it stops reading and disconnects. A legitimate forward
/// writes its whole payload at once; the bound only limits a local
/// process that connects and then stalls, which would otherwise hold
/// the listener thread forever.
#[cfg(windows)]
const PIPE_READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Wait until the connected pipe reports data or `deadline` passes.
/// `Some(bytes_available)` means a `ReadFile` can proceed; `None`
/// means the client went away or stayed silent, and the caller stops
/// reading (then disconnects the instance).
#[cfg(windows)]
fn wait_for_pipe_data(server: HANDLE, deadline: std::time::Instant) -> Option<u32> {
    let mut available: u32 = 0;
    loop {
        // SAFETY: `server` is the live connected pipe instance owned
        // by the caller. `available` is a valid u32 out-pointer; the
        // optional buffer arguments are null with length 0, which
        // `PeekNamedPipe` allows.
        let ok = unsafe {
            PeekNamedPipe(
                server,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                &mut available,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return None;
        }
        if available > 0 {
            return Some(available);
        }
        if std::time::Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// Read one forwarded payload from a connected pipe instance: until
/// the `\n` terminator, EOF, or the size cap. The pipe is in message
/// mode, so a message larger than `buffer` is read in several calls
/// (see [`pipe_read_continues`]).
#[cfg(windows)]
fn read_pipe_payload(server: HANDLE) -> Vec<u8> {
    read_pipe_payload_with_timeout(server, PIPE_READ_TIMEOUT)
}

/// Bounded variant of [`read_pipe_payload`]: data is only read after
/// [`wait_for_pipe_data`] reports some, so a client that connects but
/// never sends cannot block the listener thread past `timeout`.
#[cfg(windows)]
fn read_pipe_payload_with_timeout(server: HANDLE, timeout: std::time::Duration) -> Vec<u8> {
    let mut payload = Vec::new();
    let mut buffer = [0u8; 1024];
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if wait_for_pipe_data(server, deadline).is_none() {
            break;
        }
        let mut bytes_read: u32 = 0;
        // SAFETY: `server` is the live connected pipe instance owned
        // by the caller; `buffer` is valid for `buffer.len()` bytes of
        // writes and `bytes_read` is a valid u32 out-pointer. A null
        // OVERLAPPED is required for this synchronous (PIPE_WAIT)
        // handle.
        let ok = unsafe {
            ReadFile(
                server,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                &mut bytes_read,
                std::ptr::null_mut(),
            )
        };
        // SAFETY: reads the thread's last-error value; no pointers.
        let last_error = if ok == 0 { unsafe { GetLastError() } } else { 0 };
        if bytes_read > 0 {
            payload.extend_from_slice(&buffer[..bytes_read as usize]);
        }
        if !pipe_read_continues(
            ok != 0,
            last_error,
            bytes_read,
            payload.len(),
            payload.contains(&b'\n'),
        ) {
            break;
        }
    }
    payload
}

/// Pipe server loop (primary process): one connection per launch,
/// forever. A failed create/connect is logged, the instance is
/// dropped, and the loop retries after a short pause instead of
/// spinning or silently dying.
#[cfg(windows)]
fn run_pipe_server(state: Arc<VhaState>, sink: Arc<dyn vha_core::EventSink>) {
    loop {
        let name = pipe_name_wide();
        // SAFETY: `name` is NUL-terminated UTF-16 and outlives the
        // call; null security attributes request default access. The
        // returned handle is checked below and closed on every
        // failure path and after the connection is served.
        let server = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT,
                1,
                4096,
                4096,
                0,
                std::ptr::null::<SECURITY_ATTRIBUTES>(),
            )
        };
        if server.is_null() || server == INVALID_HANDLE_VALUE {
            // SAFETY: reads the thread's last-error value; no
            // pointers.
            let create_error = unsafe { GetLastError() };
            eprintln!(
                "vha-desktop: CreateNamedPipeW({PIPE_NAME}) failed, GetLastError={create_error}; retrying"
            );
            std::thread::sleep(std::time::Duration::from_millis(250));
            continue;
        }
        // SAFETY: `server` is the live pipe instance created above; a
        // null OVERLAPPED pointer is required for a synchronous
        // (PIPE_WAIT) instance.
        let connected = unsafe { ConnectNamedPipe(server, std::ptr::null_mut()) };
        // SAFETY: reads the thread's last-error value; no pointers.
        let connect_error = if connected == 0 {
            unsafe { GetLastError() }
        } else {
            0
        };
        if connected == 0 && connect_error != ERROR_PIPE_CONNECTED {
            eprintln!(
                "vha-desktop: ConnectNamedPipe failed, GetLastError={connect_error}; retrying"
            );
            // SAFETY: `server` is the live instance created above and
            // is not used again after this close on the retry path.
            unsafe {
                CloseHandle(server);
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
            continue;
        }
        let payload = read_pipe_payload(server);
        // SAFETY: `server` is the live connected instance; both calls
        // take the handle by value, and the handle is closed exactly
        // once here so the next iteration creates a fresh instance.
        unsafe {
            DisconnectNamedPipe(server);
            CloseHandle(server);
        }
        if let Some(path) = decode_forward_payload(&payload) {
            vha_core::handlers::handle_external_hub_path(&state, &sink, PathBuf::from(path));
        }
    }
}

/// How long the Unix listener waits for a connected client to send
/// data before it stops reading (same bound and reason as the pipe).
#[cfg(unix)]
const SOCKET_READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Read one forwarded payload from a connected Unix stream until the
/// `\n` terminator, EOF or the size cap.
#[cfg(unix)]
fn read_socket_payload(stream: &mut UnixStream) -> Vec<u8> {
    read_socket_payload_with_timeout(stream, SOCKET_READ_TIMEOUT)
}

/// Bounded variant of [`read_socket_payload`]: a client that connects
/// but never sends cannot hold the listener thread past `timeout`.
#[cfg(unix)]
fn read_socket_payload_with_timeout(stream: &mut UnixStream, timeout: Duration) -> Vec<u8> {
    let _ = stream.set_read_timeout(Some(timeout));
    let mut payload = Vec::new();
    let mut buffer = [0u8; 1024];
    loop {
        match stream.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                payload.extend_from_slice(&buffer[..read]);
                if payload.contains(&b'\n') || payload.len() >= MAX_PIPE_PAYLOAD {
                    break;
                }
            }
            // Timeout or reset: keep what arrived so far.
            Err(_) => break,
        }
    }
    payload
}

/// Socket server loop (primary process): one connection per launch,
/// forever. A failed accept is logged and retried after a short
/// pause, like the pipe server.
#[cfg(unix)]
fn run_socket_server(
    listener: UnixListener,
    state: Arc<VhaState>,
    sink: Arc<dyn vha_core::EventSink>,
) {
    for connection in listener.incoming() {
        match connection {
            Ok(mut stream) => {
                let payload = read_socket_payload(&mut stream);
                if let Some(path) = decode_forward_payload(&payload) {
                    vha_core::handlers::handle_external_hub_path(
                        &state,
                        &sink,
                        PathBuf::from(path),
                    );
                }
            }
            Err(error) => {
                eprintln!("vha-desktop: Unix socket accept failed: {error}; retrying");
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    }
}

/// Spawn the pipe listener thread in the primary process. The
/// thread is detached (its `JoinHandle` is dropped): it runs for
/// the process lifetime, accepting one forwarded launch per
/// connection. Received paths route through core
/// `handle_external_hub_path` (see the module doc for why calling
/// it from this thread is safe and how the resulting
/// `open-hub-file-from-os` emission opens the hub in the UI).
pub(crate) fn spawn_pipe_listener(state: Arc<VhaState>, sink: Arc<dyn vha_core::EventSink>) {
    #[cfg(windows)]
    std::thread::spawn(move || run_pipe_server(state, sink));
    #[cfg(unix)]
    {
        let listener = LISTENER_SLOT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        match listener {
            Some(listener) => {
                std::thread::spawn(move || run_socket_server(listener, state, sink));
            }
            None => eprintln!(
                "vha-desktop: no Unix socket listener was claimed; launch forwarding is unavailable"
            ),
        }
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = (state, sink);
    }
}

/// Named-pipe client used by a duplicate process: connects (with
/// retry, since the primary may still be starting its listener),
/// writes the encoded path, flushes, and closes. Returns whether
/// the payload was written in full. An empty path forwards nothing
/// and returns `false`.
pub fn forward_launch_file(path: &str) -> bool {
    #[cfg(windows)]
    {
        if path.trim().is_empty() {
            return false;
        }
        let payload = encode_forward_payload(path);
        let name = pipe_name_wide();
        // ~25 attempts x (<=100ms wait + 100ms pause) bounds the
        // handoff at roughly five seconds; in practice the primary
        // spawns its listener before its window, so the first
        // attempts normally connect at once.
        for _attempt in 0..25 {
            // SAFETY: `name` is NUL-terminated UTF-16 and outlives the
            // call; the timeout needs no other state. The return value
            // is irrelevant because CreateFileW below is the actual
            // attempt and fails fast when no instance is listening.
            unsafe {
                WaitNamedPipeW(name.as_ptr(), 100);
            }
            // SAFETY: `name` is NUL-terminated UTF-16 and outlives the
            // call; null security attributes request default access.
            // The returned handle is checked and closed below.
            let handle = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_WRITE,
                    0,
                    std::ptr::null::<SECURITY_ATTRIBUTES>(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                )
            };
            if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
                let mut offset = 0usize;
                let mut written_ok = true;
                while offset < payload.len() {
                    let mut written: u32 = 0;
                    // SAFETY: `handle` is the live pipe handle opened
                    // above; `offset < payload.len()` so the source
                    // range is valid for the length passed, and
                    // `written` is a valid u32 out-pointer. A null
                    // OVERLAPPED is required for this synchronous
                    // handle.
                    let ok = unsafe {
                        WriteFile(
                            handle,
                            payload.as_ptr().add(offset),
                            (payload.len() - offset) as u32,
                            &mut written,
                            std::ptr::null_mut(),
                        )
                    };
                    if ok == 0 || written == 0 {
                        written_ok = false;
                        break;
                    }
                    offset += written as usize;
                }
                if written_ok {
                    // SAFETY: `handle` is the live pipe handle opened
                    // above; no pointers.
                    unsafe {
                        FlushFileBuffers(handle);
                    }
                }
                // SAFETY: `handle` is the live handle opened above,
                // closed exactly once here.
                unsafe {
                    CloseHandle(handle);
                }
                return written_ok;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        false
    }
    #[cfg(unix)]
    {
        if path.trim().is_empty() {
            return false;
        }
        let payload = encode_forward_payload(path);
        let Ok(mut stream) = UnixStream::connect(unix_socket_path()) else {
            return false;
        };
        // The stream is unbuffered; dropping it after the write
        // closes the connection and the listener sees EOF.
        stream.write_all(&payload).is_ok()
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = path;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_round_trips_spaces_and_japanese() {
        let path = r"C:\Users\山田 太郎\私のハブ ファイル.vha2";
        let encoded = encode_forward_payload(path);
        assert_eq!(encoded.last(), Some(&b'\n'));
        assert_eq!(decode_forward_payload(&encoded).as_deref(), Some(path));
    }

    #[test]
    fn payload_round_trips_plain_ascii_path() {
        let path = r"D:\videos\hub archive\demo.vha2";
        assert_eq!(
            decode_forward_payload(&encode_forward_payload(path)).as_deref(),
            Some(path)
        );
    }

    #[test]
    fn empty_payload_decodes_to_none() {
        assert_eq!(decode_forward_payload(&[]), None);
        assert_eq!(decode_forward_payload(b"\n"), None);
        assert_eq!(decode_forward_payload(b"\r\n"), None);
        assert_eq!(decode_forward_payload(b"   \n"), None);
        assert_eq!(decode_forward_payload(&encode_forward_payload("")), None);
    }

    #[test]
    fn decode_reads_first_line_and_tolerates_eof_without_newline() {
        assert_eq!(
            decode_forward_payload(b"C:\\a b\\x.vha2\nignored\n").as_deref(),
            Some(r"C:\a b\x.vha2")
        );
        assert_eq!(
            decode_forward_payload(b"C:\\a b\\x.vha2").as_deref(),
            Some(r"C:\a b\x.vha2")
        );
        assert_eq!(
            decode_forward_payload(b"C:\\a b\\x.vha2\r\n").as_deref(),
            Some(r"C:\a b\x.vha2")
        );
    }

    #[test]
    fn decode_rejects_non_utf8() {
        assert_eq!(decode_forward_payload(&[0xff, 0xfe, b'\n']), None);
    }

    #[test]
    fn pipe_reads_continue_past_error_more_data() {
        // A normal read with bytes and room keeps going.
        assert!(pipe_read_continues(true, 0, 512, 512, false));
        // A message larger than the buffer: FALSE / ERROR_MORE_DATA
        // with the partial bytes is not an error.
        assert!(pipe_read_continues(
            false,
            ERROR_MORE_DATA_CODE,
            1024,
            1024,
            false
        ));
        // A real read error stops.
        assert!(!pipe_read_continues(false, 109, 0, 0, false));
        // EOF, the terminator and the size cap stop.
        assert!(!pipe_read_continues(true, 0, 0, 0, false));
        assert!(!pipe_read_continues(true, 0, 10, 10, true));
        assert!(!pipe_read_continues(
            true,
            0,
            10,
            MAX_PIPE_PAYLOAD,
            false
        ));
    }

    #[test]
    fn instance_names_are_single_sourced() {
        assert_eq!(INSTANCE_NAME, "VideoHubApp3");
        assert_eq!(MUTEX_NAME, "Local\\VideoHubApp3");
        assert_eq!(PIPE_NAME, r"\\.\pipe\VideoHubApp3");
        assert_eq!(MUTEX_NAME, format!("Local\\{INSTANCE_NAME}"));
        assert_eq!(PIPE_NAME, format!(r"\\.\pipe\{INSTANCE_NAME}"));
    }

    #[test]
    fn wide_names_are_nul_terminated_without_interior_nuls() {
        for (wide, expected) in [
            (mutex_name_wide(), MUTEX_NAME),
            (pipe_name_wide(), PIPE_NAME),
        ] {
            assert_eq!(wide.last(), Some(&0));
            assert!(!wide[..wide.len() - 1].contains(&0));
            assert_eq!(
                String::from_utf16(&wide[..wide.len() - 1]).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn mutex_outcome_classifies_created_duplicate_and_failure() {
        // Live handle, no error: this process created the mutex.
        assert_eq!(classify_mutex_outcome(false, 0), MutexOutcome::Created);
        // Live handle with a stale non-183 code: still Created (the
        // code is pre-call thread state, ignored on success).
        assert_eq!(classify_mutex_outcome(false, 5), MutexOutcome::Created);
        // Live handle + ERROR_ALREADY_EXISTS: a primary owns it.
        assert_eq!(
            classify_mutex_outcome(false, ERROR_ALREADY_EXISTS_CODE),
            MutexOutcome::AlreadyExists
        );
        // Null handle always Failed, whatever the code says — the
        // duplicate branch must never see a hard failure.
        assert_eq!(classify_mutex_outcome(true, 5), MutexOutcome::Failed(5));
        assert_eq!(
            classify_mutex_outcome(true, ERROR_ALREADY_EXISTS_CODE),
            MutexOutcome::Failed(ERROR_ALREADY_EXISTS_CODE)
        );
    }

    #[test]
    fn duplicate_exit_code_requires_successful_forward_when_file_present() {
        // Nothing to forward: success either way.
        assert_eq!(duplicate_exit_code(false, false), 0);
        assert_eq!(duplicate_exit_code(false, true), 0);
        // File forwarded: success.
        assert_eq!(duplicate_exit_code(true, true), 0);
        // File present but forward failed: the launch is lost, so
        // the duplicate must not report success.
        assert_eq!(duplicate_exit_code(true, false), 1);
    }

    /// A fresh message-mode server instance with a unique pipe name.
    #[cfg(windows)]
    fn create_test_pipe_server() -> (HANDLE, Vec<u16>) {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = wide_name(&format!(
            r"\\.\pipe\vha-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        // SAFETY: `name` is NUL-terminated UTF-16 and outlives the
        // call; null security attributes request default access. The
        // handle is asserted below and closed by the caller.
        let server = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT,
                1,
                4096,
                4096,
                0,
                std::ptr::null::<SECURITY_ATTRIBUTES>(),
            )
        };
        assert!(!server.is_null() && server != INVALID_HANDLE_VALUE);
        (server, name)
    }

    /// Open the client end of the test pipe, retrying briefly while the
    /// server instance is being set up.
    #[cfg(windows)]
    fn open_test_client(name: &[u16]) -> HANDLE {
        for _attempt in 0..500 {
            // SAFETY: `name` is NUL-terminated UTF-16 and outlives the
            // call; null security attributes request default access.
            // The returned handle is returned to the caller, which
            // closes it.
            let handle = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_WRITE,
                    0,
                    std::ptr::null::<SECURITY_ATTRIBUTES>(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                )
            };
            if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
                return handle;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("client could not connect to the test pipe");
    }

    #[cfg(windows)]
    #[test]
    fn read_pipe_payload_reads_a_client_message_then_close() {
        let (server, name) = create_test_pipe_server();
        let expected = r"C:\videos\hub ファイル.vha2";
        let encoded = encode_forward_payload(expected);
        let client = std::thread::spawn(move || {
            let handle = open_test_client(&name);
            let mut written: u32 = 0;
            // SAFETY: `handle` is the live client handle; `encoded`
            // is valid for its length and `written` is a valid u32
            // out-pointer. Null OVERLAPPED for the synchronous handle.
            let ok = unsafe {
                WriteFile(
                    handle,
                    encoded.as_ptr(),
                    encoded.len() as u32,
                    &mut written,
                    std::ptr::null_mut(),
                )
            };
            assert_ne!(ok, 0);
            // SAFETY: `handle` is live and closed exactly once here.
            unsafe {
                CloseHandle(handle);
            }
        });
        // SAFETY: `server` is the live instance created above; null
        // OVERLAPPED for the synchronous instance. ERROR_PIPE_CONNECTED
        // (client already there) is fine and ignored.
        unsafe {
            ConnectNamedPipe(server, std::ptr::null_mut());
        }
        // Join before reading so the read deterministically starts
        // after the client closed: buffered data must still be read.
        client.join().unwrap();
        let payload = read_pipe_payload_with_timeout(server, std::time::Duration::from_secs(2));
        assert_eq!(decode_forward_payload(&payload).as_deref(), Some(expected));
        // SAFETY: `server` is the live instance; the handle is closed
        // exactly once here.
        unsafe {
            DisconnectNamedPipe(server);
            CloseHandle(server);
        }
    }

    #[cfg(windows)]
    #[test]
    fn read_pipe_payload_gives_up_on_a_silent_client() {
        let (server, name) = create_test_pipe_server();
        let client = std::thread::spawn(move || {
            let handle = open_test_client(&name);
            std::thread::sleep(std::time::Duration::from_millis(500));
            // SAFETY: `handle` is live and closed exactly once here.
            unsafe {
                CloseHandle(handle);
            }
        });
        // SAFETY: `server` is the live instance created above; null
        // OVERLAPPED for the synchronous instance.
        unsafe {
            ConnectNamedPipe(server, std::ptr::null_mut());
        }
        let start = std::time::Instant::now();
        let payload = read_pipe_payload_with_timeout(server, std::time::Duration::from_millis(100));
        assert!(payload.is_empty());
        assert!(start.elapsed() < std::time::Duration::from_secs(2));
        client.join().unwrap();
        // SAFETY: `server` is the live instance; the handle is closed
        // exactly once here.
        unsafe {
            DisconnectNamedPipe(server);
            CloseHandle(server);
        }
    }

    #[cfg(unix)]
    fn unique_socket_path(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!(
            "vha-si-test-{}-{label}-{}.sock",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[cfg(unix)]
    #[test]
    fn socket_file_name_keeps_only_ascii_alphanumerics() {
        assert_eq!(socket_file_name("alice"), "vha-desktop-alice.sock");
        assert_eq!(socket_file_name("a b.c-1"), "vha-desktop-abc1.sock");
        assert_eq!(socket_file_name("山田 太郎"), "vha-desktop-user.sock");
        assert_eq!(socket_file_name(""), "vha-desktop-user.sock");
    }

    #[cfg(unix)]
    #[test]
    fn socket_path_prefers_the_runtime_directory() {
        let temp = Path::new("/tmp");
        assert_eq!(
            socket_path_for(Some(Path::new("/run/user/1000")), temp, "alice"),
            PathBuf::from("/run/user/1000/vha-desktop-alice.sock")
        );
        assert_eq!(
            socket_path_for(None, temp, "alice"),
            PathBuf::from("/tmp/vha-desktop-alice.sock")
        );
    }

    #[cfg(unix)]
    #[test]
    fn stale_connect_errors_are_refused_or_missing() {
        assert!(is_stale_connect_error(
            std::io::ErrorKind::ConnectionRefused
        ));
        assert!(is_stale_connect_error(std::io::ErrorKind::NotFound));
        assert!(!is_stale_connect_error(
            std::io::ErrorKind::PermissionDenied
        ));
        assert!(!is_stale_connect_error(std::io::ErrorKind::WouldBlock));
    }

    #[cfg(unix)]
    #[test]
    fn bound_socket_is_owner_only() {
        let path = unique_socket_path("mode");
        let listener = bind_socket(&path).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        drop(listener);
        let _ = std::fs::remove_file(&path);
    }

    #[cfg(unix)]
    #[test]
    fn claim_is_primary_then_duplicate_while_the_listener_lives() {
        let path = unique_socket_path("claim");
        let listener = match claim_socket(&path) {
            SocketClaim::Primary(listener) => listener,
            _ => panic!("first claim must be primary"),
        };
        assert!(matches!(claim_socket(&path), SocketClaim::Duplicate));
        drop(listener);
        let _ = std::fs::remove_file(&path);
    }

    #[cfg(unix)]
    #[test]
    fn stale_socket_from_an_abnormal_exit_is_reclaimed() {
        let path = unique_socket_path("stale");
        // Bind then drop without unlinking: the file stays behind
        // and connects are refused, like a crashed primary.
        drop(bind_socket(&path).unwrap());
        assert!(path.exists());
        let listener = match claim_socket(&path) {
            SocketClaim::Primary(listener) => listener,
            _ => panic!("a stale socket must be reclaimed"),
        };
        drop(listener);
        let _ = std::fs::remove_file(&path);
    }

    #[cfg(unix)]
    #[test]
    fn socket_payload_round_trips_and_respects_the_timeout() {
        let (mut reader, mut writer) = UnixStream::pair().unwrap();
        let expected = r"/home/alice/私のハブ.vha2";
        writer.write_all(&encode_forward_payload(expected)).unwrap();
        drop(writer);
        let payload = read_socket_payload_with_timeout(&mut reader, Duration::from_secs(2));
        assert_eq!(decode_forward_payload(&payload).as_deref(), Some(expected));

        // A silent client stops at the timeout instead of blocking.
        let (mut reader, writer) = UnixStream::pair().unwrap();
        let start = std::time::Instant::now();
        let payload = read_socket_payload_with_timeout(&mut reader, Duration::from_millis(100));
        assert!(payload.is_empty());
        assert!(start.elapsed() < Duration::from_secs(2));
        drop(writer);
    }
}
