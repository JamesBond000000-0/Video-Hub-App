use serde::Deserialize;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct HubEntry {
    pub hash: String,
    pub file_name: String,
    pub clean_name: String,
    pub duration: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedHub {
    pub hub_name: String,
    pub hub_dir: PathBuf,
    pub asset_dir: PathBuf,
    pub entries: Vec<HubEntry>,
}

#[derive(Debug, Deserialize)]
struct HubFile {
    #[serde(rename = "hubName")]
    hub_name: String,
    #[serde(default)]
    images: Vec<RawEntry>,
}

#[derive(Debug, Deserialize)]
struct RawEntry {
    hash: String,
    #[serde(rename = "fileName", default)]
    file_name: String,
    #[serde(rename = "cleanName", default)]
    clean_name: String,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
}

/// Read a `.vha2` hub file. `inputDirs` is deliberately not read: the
/// spike must never rescan the (potentially broad) original source folder.
pub fn parse_hub(path: &Path) -> Result<ParsedHub, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let file: HubFile = serde_json::from_str(&text).map_err(|e| format!("parse {}: {e}", path.display()))?;
    let hub_dir = path
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| format!("no parent directory for {}", path.display()))?;
    if !is_safe_hub_name(&file.hub_name) {
        return Err(format!("unsafe hubName: {:?}", file.hub_name));
    }
    let asset_dir = hub_dir.join(format!("vha-{}", file.hub_name));
    let entries = file
        .images
        .into_iter()
        .map(|r| HubEntry {
            hash: r.hash,
            file_name: r.file_name,
            clean_name: r.clean_name,
            duration: r.duration,
            width: r.width,
            height: r.height,
        })
        .collect();
    Ok(ParsedHub {
        hub_name: file.hub_name,
        hub_dir,
        asset_dir,
        entries,
    })
}

/// Resolve `<asset_dir>/<kind>/<hash>.jpg`, rejecting any hash/kind that
/// would escape `asset_dir`.
pub fn resolve_media(asset_dir: &Path, kind: &str, hash: &str) -> Result<PathBuf, String> {
    if !matches!(kind, "thumbnails" | "filmstrips" | "clips" | "previews") {
        return Err(format!("unknown media kind: {kind}"));
    }
    if hash.is_empty()
        || hash.contains('/')
        || hash.contains('\\')
        || hash.contains("..")
        || !hash.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!("invalid media hash: {hash}"));
    }
    let base = normalize_lexically(asset_dir);
    let candidate = normalize_lexically(&base.join(kind).join(format!("{hash}.jpg")));
    if !candidate.starts_with(&base) {
        return Err(format!("media path escapes asset dir: {}", candidate.display()));
    }
    // Lexical containment is not enough: a junction/symlink inside the
    // asset dir can point outside it. When the target exists, require the
    // canonical target to stay under the canonical base.
    if candidate.exists() {
        if let Ok(base_canon) = std::fs::canonicalize(&base) {
            if let Ok(cand_canon) = std::fs::canonicalize(&candidate) {
                if !cand_canon.starts_with(&base_canon) {
                    return Err(format!(
                        "media path escapes asset dir via link: {}",
                        candidate.display()
                    ));
                }
            }
        }
    }
    Ok(candidate)
}

fn is_safe_hub_name(name: &str) -> bool {
    if name.is_empty() || name == "." || name == ".." {
        return false;
    }
    if name.contains('/')
        || name.contains('\\')
        || name.chars().any(|c| c.is_control())
    {
        return false;
    }
    let mut components = Path::new(name).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

fn normalize_lexically(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn parse_hub_copy_returns_gerrardon_entry() {
        let path = PathBuf::from(
            r"C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-hub\gerrardon.vha2",
        );
        let hub = parse_hub(&path).expect("spike hub copy should parse");
        assert_eq!(hub.hub_name, "gerrardon");
        assert_eq!(hub.entries.len(), 1);
        assert_eq!(hub.entries[0].hash, "c28571fe5a7d923c8e660523352b58a1");
    }

    #[test]
    fn parse_hub_rejects_traversal_hub_name() {
        let dir: PathBuf = std::env::temp_dir().join(format!(
            "dioxus-spike-hubname-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("evil.vha2");
        std::fs::write(
            &file,
            r#"{"hubName":"../outside","images":[]}"#,
        )
        .unwrap();
        let result = parse_hub(&file);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(result.is_err(), "traversal hubName must be rejected: {result:?}");
    }

    #[test]
    fn resolve_media_rejects_junction_escape() {
        // Build: base/thumbnails ->(junction) outside/, outside/abc.jpg exists.
        // resolve_media must reject because the canonical target escapes base.
        let root: PathBuf = std::env::temp_dir().join(format!(
            "dioxus-spike-junction-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let base = root.join("vha-test");
        let outside = root.join("outside");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("abc123.jpg"), b"secret").unwrap();
        let link = base.join("thumbnails");
        let link_ok = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J", &link.to_string_lossy(), &outside.to_string_lossy()])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !link_ok {
            let _ = std::fs::remove_dir_all(&root);
            return; // junctions unavailable on this host; nothing to prove here
        }
        let result = resolve_media(&base, "thumbnails", "abc123");
        let _ = std::fs::remove_dir_all(&root);
        assert!(result.is_err(), "junction escape must be rejected: {result:?}");
    }

    #[test]
    fn resolve_media_rejects_traversal_hash() {
        let asset_dir = PathBuf::from(r"C:\example\vha-test");
        let result = resolve_media(&asset_dir, "thumbnails", "../settings");
        assert!(result.is_err(), "traversal hash must be rejected: {result:?}");
    }
}
