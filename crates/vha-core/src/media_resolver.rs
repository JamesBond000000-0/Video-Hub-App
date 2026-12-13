use std::path::{Component, Path, PathBuf};

use crate::state::VhaState;

/// Split a hub-media request URI into media segments.
///
/// Scheme-agnostic: accepts both URL shapes a webview surfaces for any
/// scheme name (e.g. `spikemedia`, `vha-media`):
/// - Windows/WebView2: `http://<scheme>.<kind>/<file>` — the kind arrives
///   in the host suffix (host is `<scheme>.<kind>`), so when the host
///   contains a `.`, ONLY the first dot-label (the scheme) is dropped and
///   the remaining host labels become leading segments.
/// - Normal: `<scheme>://<kind>/<file>` — the host has no dot and is the
///   kind segment itself.
///
/// Path parts follow, with empty parts (leading/trailing/duplicate `/`)
/// dropped. Segments are kept verbatim: percent-escapes are never decoded
/// here, so an encoded traversal (`%2e%2e%2f...`) reaches
/// [`resolve_hub_media`] still encoded and is rejected by the hash charset
/// check in `resolve_media`.
pub fn parse_media_segments(host: Option<&str>, path: &str) -> Vec<String> {
  let mut segments: Vec<String> = Vec::new();
  if let Some(host) = host {
    if host.contains('.') {
      segments.extend(
        host
          .split('.')
          .skip(1)
          .filter(|part| !part.is_empty())
          .map(|part| part.to_string()),
      );
    } else if !host.is_empty() {
      segments.push(host.to_string());
    }
  }
  segments.extend(
    path
      .trim_matches('/')
      .split('/')
      .filter(|s| !s.is_empty())
      .map(|s| s.to_string()),
  );
  segments
}

/// Subdirectory of the asset dir a media kind lives in, or `None` for
/// an unknown kind. Most kinds use their own name
/// (`<asset>/<kind>/...`); the face kinds live under `faces/`:
/// `facecrops` -> `faces/crops`, `facealigned` -> `faces/aligned`.
/// This is the single allowlist + mapping source shared by both
/// validation sites so they cannot diverge.
fn kind_subpath(kind: &str) -> Option<PathBuf> {
  match kind {
    "thumbnails" | "filmstrips" | "clips" | "previews" => Some(PathBuf::from(kind)),
    "facecrops" => Some(PathBuf::from("faces").join("crops")),
    "facealigned" => Some(PathBuf::from("faces").join("aligned")),
    _ => None,
  }
}

/// Resolve hub-media `segments` (`[<kind>, "<hash>.<ext>"]`) under
/// `asset_dir` to `<asset_dir>/<kind>/<hash>.<ext>` — except the face
/// kinds, which map to `<asset_dir>/faces/crops/<faceId>.<ext>`
/// (`facecrops`) and `<asset_dir>/faces/aligned/<faceId>.<ext>`
/// (`facealigned`); see [`kind_subpath`].
///
/// Single entry point for the production hub-media path: requires exactly
/// 2 segments, an allowlisted kind, and an accepted extension, then
/// delegates hash validation and lexical + canonical (junction/symlink)
/// containment to `resolve_media`. Segments are not percent-decoded.
///
/// Extensions: `.jpg` for every kind (clips posters included); `.mp4`
/// only for `clips` (video previews — the shell serves them through a
/// Range-capable reader). Any other kind/extension combination is an Err.
pub fn resolve_hub_media(asset_dir: &Path, segments: &[String]) -> Result<PathBuf, String> {
  if segments.len() != 2 {
    return Err(format!("expected 2 media segments, got {}", segments.len()));
  }
  let kind = segments[0].as_str();
  if kind_subpath(kind).is_none() {
    return Err(format!("unknown media kind: {kind}"));
  }
  let (hash, ext) = if let Some(hash) = segments[1].strip_suffix(".jpg") {
    (hash, ".jpg")
  } else if kind == "clips" {
    match segments[1].strip_suffix(".mp4") {
      Some(hash) => (hash, ".mp4"),
      None => return Err("expected .jpg or .mp4".to_string()),
    }
  } else {
    return Err("expected .jpg".to_string());
  };
  resolve_media(asset_dir, kind, hash, ext)
}

/// Resolve hub-media `segments` under the currently open hub's
/// `asset_folder`, read from `state` at call time. Errors when no hub is
/// open. Only the single current hub is consulted: a hash that exists
/// solely under another hub resolves lexically under the current hub
/// (and the reader then reports not-found) instead of leaking across
/// hubs — the deliberate contrast with accumulating asset grants in the
/// Tauri shell.
pub fn current_hub_media(state: &VhaState, segments: &[String]) -> Result<PathBuf, String> {
  let hub = state
    .current_hub()?
    .ok_or_else(|| "No hub is currently open".to_string())?;
  resolve_hub_media(&hub.asset_folder, segments)
}

/// Resolve `<asset_dir>/<kind>/<hash><ext>`, rejecting any hash/kind that
/// would escape `asset_dir`. `ext` is a caller-validated literal (`.jpg`
/// or, for clips, `.mp4` — see [`resolve_hub_media`]); it is never taken
/// verbatim from raw URL segments.
fn resolve_media(asset_dir: &Path, kind: &str, hash: &str, ext: &str) -> Result<PathBuf, String> {
  resolve_with_canonicalizer(asset_dir, kind, hash, ext, &|path| {
    std::fs::canonicalize(path)
  })
}

/// [`resolve_media`] with the canonicalizer injected. The seam exists so
/// the fail-closed canonicalize-failure branch is deterministically
/// testable (a failure cannot be triggered portably against the real
/// filesystem without races); production always passes
/// `std::fs::canonicalize` via [`resolve_media`]. Behavior is otherwise
/// identical.
fn resolve_with_canonicalizer(
  asset_dir: &Path,
  kind: &str,
  hash: &str,
  ext: &str,
  canonicalize: &dyn Fn(&Path) -> std::io::Result<PathBuf>,
) -> Result<PathBuf, String> {
  let subpath = match kind_subpath(kind) {
    Some(subpath) => subpath,
    None => return Err(format!("unknown media kind: {kind}")),
  };
  if hash.is_empty()
    || hash.contains('/')
    || hash.contains('\\')
    || hash.contains("..")
    || !hash.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
  {
    return Err(format!("invalid media hash: {hash}"));
  }
  let base = normalize_lexically(asset_dir);
  let candidate = normalize_lexically(&base.join(&subpath).join(format!("{hash}{ext}")));
  if !candidate.starts_with(&base) {
    return Err(format!("media path escapes asset dir: {}", candidate.display()));
  }
  // Lexical containment is not enough: a junction/symlink inside the
  // asset dir can point outside it. When the candidate exists, require
  // canonical containment — and fail closed: if the candidate exists but
  // canonicalizing the base or the candidate fails, that is an Err, not
  // an open pass (the spike failed open here). When the candidate does
  // not exist, the lexical check above suffices and the reader reports
  // not-found.
  if candidate.exists() {
    let base_canon = canonicalize(&base).map_err(|error| {
      format!("cannot canonicalize media base {}: {error}", base.display())
    })?;
    let cand_canon = canonicalize(&candidate).map_err(|error| {
      format!(
        "cannot canonicalize media path {}: {error}",
        candidate.display()
      )
    })?;
    if !cand_canon.starts_with(&base_canon) {
      return Err(format!(
        "media path escapes asset dir via link: {}",
        candidate.display()
      ));
    }
  }
  Ok(candidate)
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
  use crate::state::{CurrentHub, VhaState};
  use serde_json::json;
  use std::collections::HashSet;

  #[test]
  fn parse_media_segments_accepts_both_url_forms() {
    // Windows/WebView2 form: http://spikemedia.thumbnails/<hash>.jpg
    // surfaces as host="spikemedia.thumbnails", path="/<hash>.jpg".
    let windows_form = parse_media_segments(Some("spikemedia.thumbnails"), "/abc123.jpg");
    // Normal form: spikemedia://thumbnails/<hash>.jpg surfaces as
    // host="thumbnails", path="/<hash>.jpg".
    let normal_form = parse_media_segments(Some("thumbnails"), "/abc123.jpg");
    let expected = vec!["thumbnails".to_string(), "abc123.jpg".to_string()];
    assert_eq!(windows_form, expected);
    assert_eq!(normal_form, expected);
  }

  #[test]
  fn parse_media_segments_scheme_agnostic_both_forms() {
    // Phase 2 Task 3: the parser must not hardcode the literal scheme.
    // For any scheme name, the Windows form `http://<scheme>.<kind>/<file>`
    // (host `<scheme>.<kind>`) and the normal form `<scheme>://<kind>/<file>`
    // (host `<kind>`) must yield the same segment list.
    let expected = vec!["thumbnails".to_string(), "abc123.jpg".to_string()];
    for scheme in ["spikemedia", "vha-media", "myscheme"] {
      let windows_host = format!("{scheme}.thumbnails");
      let windows_form = parse_media_segments(Some(&windows_host), "/abc123.jpg");
      assert_eq!(windows_form, expected, "scheme={scheme} windows form");
    }
    let normal_form = parse_media_segments(Some("thumbnails"), "/abc123.jpg");
    assert_eq!(normal_form, expected);
    // A dotted host drops ONLY the first label (the scheme); a dotless
    // host is the kind itself.
    assert_eq!(
      parse_media_segments(Some("vha-media.clips"), "/abc123.mp4"),
      vec!["clips".to_string(), "abc123.mp4".to_string()]
    );
    assert_eq!(
      parse_media_segments(Some("clips"), "/abc123.mp4"),
      vec!["clips".to_string(), "abc123.mp4".to_string()]
    );
  }

  #[test]
  fn resolve_hub_media_resolves_clips_mp4_and_jpg() {
    // Clips posters stay .jpg; clips video previews resolve .mp4 under
    // <asset>/clips/<hash>.mp4 (extension preserved). Purely lexical:
    // the asset dir does not exist.
    let asset_dir = PathBuf::from(r"C:\example\vha-test");
    let mp4_segments = vec!["clips".to_string(), "abc123.mp4".to_string()];
    assert_eq!(
      resolve_hub_media(&asset_dir, &mp4_segments),
      Ok(asset_dir.join("clips").join("abc123.mp4"))
    );
    let jpg_segments = vec!["clips".to_string(), "abc123.jpg".to_string()];
    assert_eq!(
      resolve_hub_media(&asset_dir, &jpg_segments),
      Ok(asset_dir.join("clips").join("abc123.jpg"))
    );
  }

  #[test]
  fn resolve_hub_media_rejects_mp4_for_thumbnail_kinds() {
    // .mp4 is clips-only: thumbnails/filmstrips/previews and both face
    // kinds remain .jpg-only.
    let asset_dir = PathBuf::from(r"C:\example\vha-test");
    for kind in ["thumbnails", "filmstrips", "previews", "facecrops", "facealigned"] {
      let segments = vec![kind.to_string(), "abc123.mp4".to_string()];
      let result = resolve_hub_media(&asset_dir, &segments);
      assert!(
        result.is_err(),
        "{kind} .mp4 must be rejected: {result:?}"
      );
    }
  }

  #[test]
  fn resolve_hub_media_rejects_encoded_traversal() {
    let asset_dir = PathBuf::from(r"C:\example\vha-test");
    let segments = vec!["thumbnails".to_string(), "%2e%2e%2fsecret.jpg".to_string()];
    let result = resolve_hub_media(&asset_dir, &segments);
    assert!(
      result.is_err(),
      "encoded traversal must be rejected: {result:?}"
    );
  }

  #[test]
  fn resolve_hub_media_rejects_unknown_kind() {
    let asset_dir = PathBuf::from(r"C:\example\vha-test");
    let segments = vec!["settings".to_string(), "x.jpg".to_string()];
    let result = resolve_hub_media(&asset_dir, &segments);
    assert!(result.is_err(), "unknown kind must be rejected: {result:?}");
  }

  #[test]
  fn resolve_hub_media_rejects_wrong_segment_count() {
    let asset_dir = PathBuf::from(r"C:\example\vha-test");
    let segments = vec![
      "thumbnails".to_string(),
      "abc123.jpg".to_string(),
      "extra".to_string(),
    ];
    let result = resolve_hub_media(&asset_dir, &segments);
    assert!(result.is_err(), "3 segments must be rejected: {result:?}");
  }

  #[test]
  fn resolve_hub_media_resolves_jpg_under_kind_dir() {
    // Hermetic: the asset dir does not exist, and the Ok path is purely
    // lexical when the candidate does not exist. Pins the kind/hash order
    // and `.jpg` stripping: a swap would fail the kind allowlist or the
    // hash charset check.
    let asset_dir = PathBuf::from(r"C:\example\vha-test");
    let segments = vec!["thumbnails".to_string(), "abc123.jpg".to_string()];
    let result = resolve_hub_media(&asset_dir, &segments);
    assert_eq!(
      result,
      Ok(asset_dir.join("thumbnails").join("abc123.jpg"))
    );
  }

  #[test]
  fn resolve_hub_media_rejects_traversal_hash() {
    let asset_dir = PathBuf::from(r"C:\example\vha-test");
    let segments = vec!["thumbnails".to_string(), "../settings.jpg".to_string()];
    let result = resolve_hub_media(&asset_dir, &segments);
    assert!(result.is_err(), "traversal hash must be rejected: {result:?}");
  }

  #[test]
  fn resolve_hub_media_resolves_existing_jpg_under_kind_dir() {
    // Existing-candidate happy path: canonical containment must pass and
    // the returned path stays the lexical candidate.
    let root: PathBuf = std::env::temp_dir().join(format!(
      "vha-core-media-resolver-existing-test-{}",
      std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("vha-test");
    let kind_dir = base.join("thumbnails");
    std::fs::create_dir_all(&kind_dir).unwrap();
    std::fs::write(kind_dir.join("abc123.jpg"), b"jpeg").unwrap();
    let segments = vec!["thumbnails".to_string(), "abc123.jpg".to_string()];
    let result = resolve_hub_media(&base, &segments);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(result, Ok(kind_dir.join("abc123.jpg")));
  }

  #[test]
  fn resolve_hub_media_resolves_face_kinds_under_faces_dirs() {
    // Existing-candidate happy paths for the two face kinds: facecrops
    // maps to <asset>/faces/crops/<faceId>.jpg and facealigned to
    // <asset>/faces/aligned/<faceId>.jpg (NOT <asset>/<kind>/...).
    let root: PathBuf = std::env::temp_dir().join(format!(
      "vha-core-media-resolver-face-kinds-test-{}",
      std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("vha-test");
    let crops_dir = base.join("faces").join("crops");
    let aligned_dir = base.join("faces").join("aligned");
    std::fs::create_dir_all(&crops_dir).unwrap();
    std::fs::create_dir_all(&aligned_dir).unwrap();
    std::fs::write(crops_dir.join("abc-0001.jpg"), b"jpeg").unwrap();
    std::fs::write(aligned_dir.join("abc-0001.jpg"), b"jpeg").unwrap();

    let crops_segments = vec!["facecrops".to_string(), "abc-0001.jpg".to_string()];
    let crops_result = resolve_hub_media(&base, &crops_segments);
    let aligned_segments = vec!["facealigned".to_string(), "abc-0001.jpg".to_string()];
    let aligned_result = resolve_hub_media(&base, &aligned_segments);

    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(crops_result, Ok(crops_dir.join("abc-0001.jpg")));
    assert_eq!(aligned_result, Ok(aligned_dir.join("abc-0001.jpg")));
  }

  #[test]
  fn resolve_hub_media_rejects_face_id_traversal() {
    // FaceIds use the existing hash charset: `../x` and `a/b` must be
    // rejected for both face kinds before any path is built.
    let asset_dir = PathBuf::from(r"C:\example\vha-test");
    for kind in ["facecrops", "facealigned"] {
      for file in ["../x.jpg", "a/b.jpg"] {
        let segments = vec![kind.to_string(), file.to_string()];
        let result = resolve_hub_media(&asset_dir, &segments);
        assert!(
          result.is_err(),
          "{kind}/{file} traversal faceId must be rejected: {result:?}"
        );
      }
    }
  }

  #[test]
  fn resolve_hub_media_rejects_face_junction_escape() {
    // Build: base/faces/crops ->(junction) outside/, outside/abc-0001.jpg
    // exists. Resolution of a facecrops request must reject because the
    // canonical target escapes the base (mirror of the thumbnails
    // junction test).
    let root: PathBuf = std::env::temp_dir().join(format!(
      "vha-core-media-resolver-face-junction-test-{}",
      std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("vha-test");
    let outside = root.join("outside");
    std::fs::create_dir_all(base.join("faces")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("abc-0001.jpg"), b"secret").unwrap();
    let link = base.join("faces").join("crops");
    let link_output = std::process::Command::new("cmd")
      .args(["/c", "mklink", "/J", &link.to_string_lossy(), &outside.to_string_lossy()])
      .output();
    let link_ok = link_output
      .as_ref()
      .map(|o| o.status.success())
      .unwrap_or(false);
    if !link_ok {
      let detail = match &link_output {
        Ok(output) => format!(
          "status={}, stdout={}, stderr={}",
          output.status,
          String::from_utf8_lossy(&output.stdout),
          String::from_utf8_lossy(&output.stderr)
        ),
        Err(error) => error.to_string(),
      };
      let _ = std::fs::remove_dir_all(&root);
      // On Windows this test must prove the canonical escape is rejected,
      // so junction creation failing is a test failure, not a skip.
      #[cfg(windows)]
      assert!(link_ok, "mklink /J must succeed on Windows: {detail}");
      #[cfg(not(windows))]
      {
        let _ = detail;
        return; // junctions unavailable off Windows; nothing to prove here
      }
    }
    let segments = vec!["facecrops".to_string(), "abc-0001.jpg".to_string()];
    let result = resolve_hub_media(&base, &segments);
    let _ = std::fs::remove_dir_all(&root);
    assert!(result.is_err(), "face junction escape must be rejected: {result:?}");
  }

  #[test]
  fn resolve_with_canonicalizer_fails_closed_on_canonicalize_failure() {
    // Existing candidate, injected canonicalizer: a canonicalize failure
    // for the base or for the candidate must be Err (fail closed), never
    // the spike's fail-open Ok. Pins the production branch of
    // `resolve_with_canonicalizer` deterministically.
    let root: PathBuf = std::env::temp_dir().join(format!(
      "vha-core-media-resolver-failclosed-test-{}",
      std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("vha-test");
    let kind_dir = base.join("thumbnails");
    std::fs::create_dir_all(&kind_dir).unwrap();
    std::fs::write(kind_dir.join("abc123.jpg"), b"jpeg").unwrap();
    let candidate = kind_dir.join("abc123.jpg");

    let fail_all = |_: &Path| -> std::io::Result<PathBuf> {
      Err(std::io::Error::other("injected canonicalize failure"))
    };
    let base_result = resolve_with_canonicalizer(&base, "thumbnails", "abc123", ".jpg", &fail_all);

    let fail_candidate = |path: &Path| -> std::io::Result<PathBuf> {
      if path == candidate {
        Err(std::io::Error::other("injected canonicalize failure"))
      } else {
        std::fs::canonicalize(path)
      }
    };
    let candidate_result =
      resolve_with_canonicalizer(&base, "thumbnails", "abc123", ".jpg", &fail_candidate);

    let _ = std::fs::remove_dir_all(&root);
    assert!(
      matches!(&base_result, Err(error) if error.contains("cannot canonicalize media base")),
      "base canonicalize failure must fail closed: {base_result:?}"
    );
    assert!(
      matches!(&candidate_result, Err(error) if error.contains("cannot canonicalize media path")),
      "candidate canonicalize failure must fail closed: {candidate_result:?}"
    );
  }

  #[test]
  fn resolve_hub_media_rejects_junction_escape() {
    // Build: base/thumbnails ->(junction) outside/, outside/abc123.jpg
    // exists. Resolution must reject because the canonical target escapes
    // the base.
    let root: PathBuf = std::env::temp_dir().join(format!(
      "vha-core-media-resolver-junction-test-{}",
      std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let base = root.join("vha-test");
    let outside = root.join("outside");
    std::fs::create_dir_all(&base).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("abc123.jpg"), b"secret").unwrap();
    let link = base.join("thumbnails");
    let link_output = std::process::Command::new("cmd")
      .args(["/c", "mklink", "/J", &link.to_string_lossy(), &outside.to_string_lossy()])
      .output();
    let link_ok = link_output
      .as_ref()
      .map(|o| o.status.success())
      .unwrap_or(false);
    if !link_ok {
      let detail = match &link_output {
        Ok(output) => format!(
          "status={}, stdout={}, stderr={}",
          output.status,
          String::from_utf8_lossy(&output.stdout),
          String::from_utf8_lossy(&output.stderr)
        ),
        Err(error) => error.to_string(),
      };
      let _ = std::fs::remove_dir_all(&root);
      // On Windows this test must prove the canonical escape is rejected,
      // so junction creation failing is a test failure, not a skip.
      #[cfg(windows)]
      assert!(link_ok, "mklink /J must succeed on Windows: {detail}");
      #[cfg(not(windows))]
      {
        let _ = detail;
        return; // junctions unavailable off Windows; nothing to prove here
      }
    }
    let segments = vec!["thumbnails".to_string(), "abc123.jpg".to_string()];
    let result = resolve_hub_media(&base, &segments);
    let _ = std::fs::remove_dir_all(&root);
    assert!(result.is_err(), "junction escape must be rejected: {result:?}");
  }

  #[test]
  fn current_hub_media_resolves_only_under_current_hub() {
    // Second-hub semantics: the resolver is a pure path function over the
    // CURRENT hub's asset_folder, so a hash that exists only under hub B
    // still resolves (lexically) under hub A while A is current — the
    // reader then reports not-found under A instead of leaking B's file.
    let hub_a_asset = PathBuf::from(r"C:\example\hub-a\vha-a");
    let hub_b_asset = PathBuf::from(r"C:\example\hub-b\vha-b");
    let state = VhaState::new().expect("state");
    let segments = vec!["thumbnails".to_string(), "bonlyhash123.jpg".to_string()];

    state
      .set_current_hub(CurrentHub {
        path: PathBuf::from(r"C:\example\hub-a\a.vha2"),
        asset_folder: hub_a_asset.clone(),
        input_dirs: json!({}),
        screenshot_settings: json!({}),
        known_paths: HashSet::new(),
      })
      .expect("set hub A");

    let under_a = current_hub_media(&state, &segments).expect("resolves under current hub A");
    assert_eq!(under_a, hub_a_asset.join("thumbnails").join("bonlyhash123.jpg"));
    assert!(
      under_a.starts_with(&hub_a_asset),
      "must resolve under current hub A: {under_a:?}"
    );
    assert!(
      !under_a.starts_with(&hub_b_asset),
      "must never resolve under the non-current hub B: {under_a:?}"
    );

    // Switching the current hub moves resolution to the new hub's folder.
    state
      .set_current_hub(CurrentHub {
        path: PathBuf::from(r"C:\example\hub-b\b.vha2"),
        asset_folder: hub_b_asset.clone(),
        input_dirs: json!({}),
        screenshot_settings: json!({}),
        known_paths: HashSet::new(),
      })
      .expect("set hub B");
    let under_b = current_hub_media(&state, &segments).expect("resolves under current hub B");
    assert_eq!(under_b, hub_b_asset.join("thumbnails").join("bonlyhash123.jpg"));
    assert!(under_b.starts_with(&hub_b_asset));
    assert!(!under_b.starts_with(&hub_a_asset));
  }

  #[test]
  fn current_hub_media_face_crop_follows_current_hub_after_switch() {
    // Second-hub semantics for face crops (mirror of
    // current_hub_media_resolves_only_under_current_hub): while hub A is
    // current a face crop resolves under A; after switching to hub B the
    // previous hub's face crop must not resolve under A any more.
    let hub_a_asset = PathBuf::from(r"C:\example\hub-a\vha-a");
    let hub_b_asset = PathBuf::from(r"C:\example\hub-b\vha-b");
    let state = VhaState::new().expect("state");

    state
      .set_current_hub(CurrentHub {
        path: PathBuf::from(r"C:\example\hub-a\a.vha2"),
        asset_folder: hub_a_asset.clone(),
        input_dirs: json!({}),
        screenshot_settings: json!({}),
        known_paths: HashSet::new(),
      })
      .expect("set hub A");

    for (kind, subdir) in [("facecrops", "crops"), ("facealigned", "aligned")] {
      let segments = vec![kind.to_string(), "abc-0001.jpg".to_string()];
      let under_a = current_hub_media(&state, &segments).expect("resolves under current hub A");
      assert_eq!(
        under_a,
        hub_a_asset.join("faces").join(subdir).join("abc-0001.jpg")
      );
      assert!(under_a.starts_with(&hub_a_asset));
      assert!(!under_a.starts_with(&hub_b_asset));
    }

    state
      .set_current_hub(CurrentHub {
        path: PathBuf::from(r"C:\example\hub-b\b.vha2"),
        asset_folder: hub_b_asset.clone(),
        input_dirs: json!({}),
        screenshot_settings: json!({}),
        known_paths: HashSet::new(),
      })
      .expect("set hub B");

    for (kind, subdir) in [("facecrops", "crops"), ("facealigned", "aligned")] {
      let segments = vec![kind.to_string(), "abc-0001.jpg".to_string()];
      let under_b = current_hub_media(&state, &segments).expect("resolves under current hub B");
      assert_eq!(
        under_b,
        hub_b_asset.join("faces").join(subdir).join("abc-0001.jpg")
      );
      assert!(under_b.starts_with(&hub_b_asset));
      assert!(
        !under_b.starts_with(&hub_a_asset),
        "previous hub's face crop must not resolve under previous hub after switch: {under_b:?}"
      );
    }
  }

  #[test]
  fn current_hub_media_errors_without_open_hub() {
    let state = VhaState::new().expect("state");
    let segments = vec!["thumbnails".to_string(), "abc123.jpg".to_string()];
    let result = current_hub_media(&state, &segments);
    assert!(result.is_err(), "no open hub must be Err: {result:?}");
  }
}
