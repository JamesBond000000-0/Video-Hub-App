use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq)]
pub struct VideoMeta {
    pub duration_sec: f64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScanReport {
    pub found: Vec<PathBuf>,
    pub errors: Vec<String>,
}

pub fn scan_videos(root: &Path) -> Vec<PathBuf> {
    scan_videos_report(root).found
}

/// Like `scan_videos` but keeps per-entry walk errors instead of dropping
/// them silently, so partial scans are visible to the caller.
pub fn scan_videos_report(root: &Path) -> ScanReport {
    let mut found = Vec::new();
    let mut errors = Vec::new();
    let walker = walkdir::WalkDir::new(root).into_iter();
    for entry in walker.filter_entry(|e| {
        !(e.file_type().is_dir()
            && e.file_name().to_string_lossy().starts_with("vha-")
            && e.path() != root)
    }) {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                errors.push(format!("scan error: {e}"));
                continue;
            }
        };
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
    ScanReport { found, errors }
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
    parse_probe_json(&json).map_err(|e| format!("{e} (in {})", path.display()))
}

/// Parse ffprobe's JSON strictly: a missing video stream, width, height, or
/// duration is an error rather than a silent zero.
pub fn parse_probe_json(json: &serde_json::Value) -> Result<VideoMeta, String> {
    let stream = json
        .get("streams")
        .and_then(|s| s.get(0))
        .ok_or_else(|| "no video stream in ffprobe output".to_string())?;
    let width = stream
        .get("width")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| "missing width in ffprobe output".to_string())? as u32;
    let height = stream
        .get("height")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| "missing height in ffprobe output".to_string())? as u32;
    let duration_sec = match stream.get("duration") {
        Some(serde_json::Value::String(s)) => s
            .parse::<f64>()
            .map_err(|_| format!("unparsable duration: {s}"))?,
        Some(serde_json::Value::Number(n)) => {
            n.as_f64().ok_or_else(|| "unparsable duration".to_string())?
        }
        _ => return Err("missing duration in ffprobe output".to_string()),
    };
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
    let out_nonempty = out
        .metadata()
        .map(|m| m.len() > 0)
        .unwrap_or(false);
    if !output.status.success() || !out_nonempty {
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
    fn parse_probe_json_rejects_missing_fields() {
        let missing_width = serde_json::json!({"streams": [{"height": 1080, "duration": "12.5"}]});
        assert!(parse_probe_json(&missing_width).is_err());
        let no_streams = serde_json::json!({"streams": []});
        assert!(parse_probe_json(&no_streams).is_err());
    }

    #[test]
    fn parse_probe_json_reads_stream_fields() {
        let value = serde_json::json!({"streams": [{"width": 1920, "height": 1080, "duration": "180.6"}]});
        let meta = parse_probe_json(&value).unwrap();
        assert_eq!(meta.width, 1920);
        assert_eq!(meta.height, 1080);
        assert!((meta.duration_sec - 180.6).abs() < 0.001);
    }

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
