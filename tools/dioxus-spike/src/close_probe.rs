use std::path::Path;

/// Atomically replace `<dir>/spike-state.json` with `payload`:
/// write to a temp file in the same directory, then rename over the target.
pub fn save_marker(dir: &Path, payload: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let tmp = dir.join("spike-state.json.tmp");
    let dest = dir.join("spike-state.json");
    std::fs::write(&tmp, payload).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    if dest.exists() {
        std::fs::remove_file(&dest).map_err(|e| format!("remove {}: {e}", dest.display()))?;
    }
    std::fs::rename(&tmp, &dest).map_err(|e| format!("rename to {}: {e}", dest.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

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
