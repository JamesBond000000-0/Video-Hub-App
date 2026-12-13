use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq)]
pub struct VideoMeta {
    pub duration_sec: f64,
    pub width: u32,
    pub height: u32,
}

pub fn scan_videos(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let walker = walkdir::WalkDir::new(root).into_iter();
    for entry in walker.filter_entry(|e| {
        !(e.file_type().is_dir()
            && e.file_name().to_string_lossy().starts_with("vha-")
            && e.path() != root)
    }) {
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_file() {
            continue;
        }
        let is_mp4 = entry
            .path()
            .extension()
            .map(|ext| ext.eq_ignore_ascii_case("mp4"))
            .unwrap_or(false);
        if is_mp4 {
            found.push(entry.path().to_path_buf());
        }
    }
    found.sort();
    found
}

fn locate_on_path(env_var: &str, exe_names: &[&str]) -> Result<PathBuf, String> {
    if let Ok(value) = std::env::var(env_var) {
        if !value.is_empty() {
            let path = PathBuf::from(&value);
            if path.is_file() {
                return Ok(path);
            }
            return Err(format!("{env_var}={value} does not exist"));
        }
    }
    let path_var = std::env::var("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path_var) {
        for name in exe_names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    Err(format!("{} not found (env var or PATH)", exe_names[0]))
}

pub fn locate_ffprobe() -> Result<PathBuf, String> {
    locate_on_path("VHA_FFPROBE_PATH", &["ffprobe.exe", "ffprobe"])
}

pub fn locate_ffmpeg() -> Result<PathBuf, String> {
    locate_on_path("VHA_FFMPEG_PATH", &["ffmpeg.exe", "ffmpeg"])
}

pub fn probe_metadata(ffprobe: &Path, path: &Path) -> Result<VideoMeta, String> {
    let output = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,duration",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .map_err(|e| format!("run ffprobe on {}: {e}", path.display()))?;
    if !output.status.success() {
        return Err(format!(
            "ffprobe failed on {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let json: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|e| format!("parse ffprobe json: {e}"))?;
    let stream = json
        .get("streams")
        .and_then(|s| s.get(0))
        .ok_or_else(|| format!("no video stream in ffprobe output for {}", path.display()))?;
    let width = stream.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let height = stream.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let duration_sec = stream
        .get("duration")
        .map(|v| match v {
            serde_json::Value::String(s) => s.parse::<f64>().unwrap_or(0.0),
            serde_json::Value::Number(n) => n.as_f64().unwrap_or(0.0),
            _ => 0.0,
        })
        .unwrap_or(0.0);
    Ok(VideoMeta {
        duration_sec,
        width,
        height,
    })
}

pub fn make_thumbnail(
    ffmpeg: &Path,
    src: &Path,
    out_dir: &Path,
    hash: &str,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("create {}: {e}", out_dir.display()))?;
    let out = out_dir.join(format!("{hash}.jpg"));
    let output = Command::new(ffmpeg)
        .args(["-y", "-ss", "5", "-i"])
        .arg(src)
        .args(["-frames:v", "1"])
        .arg(&out)
        .output()
        .map_err(|e| format!("run ffmpeg on {}: {e}", src.display()))?;
    if !output.status.success() || !out.is_file() {
        return Err(format!(
            "ffmpeg thumbnail failed for {}: {}",
            src.display(),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn scan_videos_finds_only_mp4_outside_vha_dirs() {
        let root: PathBuf = std::env::temp_dir().join(format!(
            "dioxus-spike-scan-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("vha-x")).unwrap();
        std::fs::write(root.join("a.mp4"), b"x").unwrap();
        std::fs::write(root.join("b.MP4"), b"x").unwrap();
        std::fs::write(root.join("c.txt"), b"x").unwrap();
        std::fs::write(root.join("vha-x").join("d.mp4"), b"x").unwrap();

        let found = scan_videos(&root);
        let names: Vec<String> = found
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(names, vec!["a.mp4".to_string(), "b.MP4".to_string()]);
    }
}
