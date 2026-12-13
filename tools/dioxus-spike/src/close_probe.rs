use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// Replace `<dir>/spike-state.json` with `payload` via a uniquely named
/// temp file in the same directory plus a platform replace-existing move
/// (Windows: `MoveFileExW` with REPLACE_EXISTING | WRITE_THROUGH; other
/// platforms: `rename`, which replaces atomically on POSIX). The synced
/// temp file is fully written before the replace, and a failed replace
/// leaves any existing destination untouched. This is not a crash-durability
/// guarantee for the surrounding directory entry; Phase 1 owns that design.
pub fn save_marker(dir: &Path, payload: &str) -> Result<(), String> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(
        "spike-state.json.tmp-{}-{n}",
        std::process::id()
    ));
    let dest = dir.join("spike-state.json");
    {
        let mut file = std::fs::File::create(&tmp)
            .map_err(|e| format!("create {}: {e}", tmp.display()))?;
        file.write_all(payload.as_bytes())
            .map_err(|e| format!("write {}: {e}", tmp.display()))?;
        file.sync_all()
            .map_err(|e| format!("sync {}: {e}", tmp.display()))?;
    }
    let replace_result = replace_file(&tmp, &dest);
    if let Err(e) = replace_result {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

#[cfg(windows)]
fn replace_file(tmp: &Path, dest: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    fn wide(p: &Path) -> Vec<u16> {
        let mut v: Vec<u16> = p.as_os_str().encode_wide().collect();
        v.push(0);
        v
    }
    let tmp_w = wide(tmp);
    let dest_w = wide(dest);
    // SAFETY: both wide strings are NUL-terminated and outlive the call.
    unsafe {
        MoveFileExW(
            windows::core::PCWSTR(tmp_w.as_ptr()),
            windows::core::PCWSTR(dest_w.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    }
    .map_err(|e| format!("MoveFileEx replace {} -> {}: {e}", tmp.display(), dest.display()))
}

#[cfg(not(windows))]
fn replace_file(tmp: &Path, dest: &Path) -> Result<(), String> {
    std::fs::rename(tmp, dest).map_err(|e| format!("rename {} -> {}: {e}", tmp.display(), dest.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn save_marker_failure_preserves_existing_destination() {
        // Destination is a directory: the replace must fail without
        // destroying the pre-existing destination.
        let dir: PathBuf = std::env::temp_dir().join(format!(
            "dioxus-spike-close-fail-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("spike-state.json")).unwrap();
        std::fs::write(dir.join("spike-state.json").join("keep.txt"), b"keep").unwrap();
        let result = save_marker(&dir, "payload");
        let kept = dir.join("spike-state.json").join("keep.txt").exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(result.is_err(), "replace onto a directory must fail");
        assert!(kept, "existing destination must survive a failed replace");
    }

    #[test]
    fn save_marker_writes_and_overwrites() {
        let dir: PathBuf = std::env::temp_dir().join(format!(
            "dioxus-spike-close-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        save_marker(&dir, "first").unwrap();
        let first = std::fs::read_to_string(dir.join("spike-state.json")).unwrap();
        assert!(first.contains("first"), "unexpected first content: {first}");
        save_marker(&dir, "second").unwrap();
        let second = std::fs::read_to_string(dir.join("spike-state.json")).unwrap();
        assert!(second.contains("second"), "unexpected second content: {second}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
