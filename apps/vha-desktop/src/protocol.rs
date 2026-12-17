//! `vha-media` custom-protocol handler (Phase 2 Task 3).
//!
//! Requests never carry a raw filesystem path: the URI is split into
//! `[kind, "<hash>.<ext>"]` segments by the core parser and resolved
//! ONLY through `vha_core::current_hub_media` against the currently
//! open hub. The serving decision lives in the pure-ish [`serve_media`]
//! helper (state/host/path/Range in, status+headers+body out) so it is
//! unit-testable without a running WebView; the wry closure produced by
//! [`media_handler`] is a thin adapter over it.
//!
//! Status mapping (mirrors the spike's production hub branch):
//! - no hub open                -> 404
//! - resolver rejection         -> 400 (resolver error as the body)
//! - resolved but unreadable    -> 404
//! - `.jpg` success             -> 200, whole file, `image/jpeg`
//! - `.mp4` success, no Range   -> 200, whole file, `video/mp4`
//! - `.mp4` single Range        -> 206 + `Content-Range`, only the
//!   requested slice is seek-read
//! - multiple ranges            -> Range ignored, 200, whole file
//! - unsatisfiable Range        -> 416 + `Content-Range: bytes */<len>`
//!
//! Every `text/plain` response (400/404/416/500) carries its
//! `Content-Length`.

use std::borrow::Cow;
use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;

use dioxus::desktop::wry::http::{Request, Response};
use dioxus::desktop::wry::WebViewId;
use vha_core::media_resolver::{current_hub_media, parse_media_segments};
use vha_core::state::VhaState;

/// Media URL for `<kind>/<hash>.<ext>` under the open hub, in the
/// Windows/WebView2 form wry surfaces (`http://vha-media.<kind>/...`;
/// the core parser also accepts the `vha-media://<kind>/...` form).
/// `ext` is given without a leading dot (`"jpg"` / `"mp4"`); a leading
/// dot is tolerated. Task 4 builds card/grid media URLs with this.
pub fn media_url(kind: &str, hash: &str, ext: &str) -> String {
    format!("http://vha-media.{kind}/{hash}.{}", ext.trim_start_matches('.'))
}

/// Media URL for an extracted face crop (`<faceId>.jpg`), in the same
/// host form as [`media_url`]: `aligned` selects the `facealigned`
/// kind (`<asset>/faces/aligned/`), otherwise `facecrops`
/// (`<asset>/faces/crops/`).
pub fn face_crop_url(face_id: &str, aligned: bool) -> String {
    let kind = if aligned { "facealigned" } else { "facecrops" };
    media_url(kind, face_id, "jpg")
}

type Headers = Vec<(String, String)>;

fn text_response(status: u16, body: &str) -> (u16, Headers, Vec<u8>) {
    let bytes = body.as_bytes().to_vec();
    (
        status,
        vec![
            ("Content-Type".to_string(), "text/plain".to_string()),
            ("Content-Length".to_string(), bytes.len().to_string()),
        ],
        bytes,
    )
}

/// Outcome of parsing one `Range` header against a file of `len` bytes.
enum RangeRequest {
    /// Serve the whole file with 200: no usable range, or one that is
    /// deliberately ignored (multiple ranges).
    Whole,
    /// Serve one inclusive byte range with 206.
    Single(u64, u64),
    /// The single requested range cannot be satisfied: 416.
    Unsatisfiable,
}

/// Parse a `bytes=` Range against a file of `len` bytes.
///
/// Multi-range requests (`bytes=0-1,5-6`) are ignored and served as the
/// whole file (200): RFC 9110 lets a server ignore Range, and this
/// handler serves exactly one range. Any other unparsable or
/// unsatisfiable single range is [`RangeRequest::Unsatisfiable`].
/// Suffix ranges (`bytes=-N`) take the last N bytes (the whole file
/// when N >= len).
fn parse_range(value: &str, len: u64) -> RangeRequest {
    let Some(spec) = value.trim().strip_prefix("bytes=") else {
        return RangeRequest::Unsatisfiable;
    };
    if spec.contains(',') {
        // Multi-range: deliberately ignored, served as the whole file.
        return RangeRequest::Whole;
    }
    let Some((start_part, end_part)) = spec.split_once('-') else {
        return RangeRequest::Unsatisfiable;
    };
    let (start_part, end_part) = (start_part.trim(), end_part.trim());
    if len == 0 {
        return RangeRequest::Unsatisfiable;
    }
    if start_part.is_empty() && end_part.is_empty() {
        return RangeRequest::Unsatisfiable;
    }
    if start_part.is_empty() {
        // Suffix range: last N bytes; N == 0 is unsatisfiable.
        let Ok(suffix) = end_part.parse::<u64>() else {
            return RangeRequest::Unsatisfiable;
        };
        if suffix == 0 {
            return RangeRequest::Unsatisfiable;
        }
        let start = len.saturating_sub(suffix);
        return RangeRequest::Single(start, len - 1);
    }
    let Ok(start) = start_part.parse::<u64>() else {
        return RangeRequest::Unsatisfiable;
    };
    if start >= len {
        return RangeRequest::Unsatisfiable;
    }
    let end = if end_part.is_empty() {
        len - 1
    } else {
        let Ok(end) = end_part.parse::<u64>() else {
            return RangeRequest::Unsatisfiable;
        };
        if end < start {
            return RangeRequest::Unsatisfiable;
        }
        end.min(len - 1)
    };
    RangeRequest::Single(start, end)
}

/// Serve one media request and return `(status, headers, body)`.
/// `host`/`path` come from the request URI; `range` is the raw `Range`
/// header value, if any. Resolution is `current_hub_media` only.
pub fn serve_media(
    state: &VhaState,
    host: Option<&str>,
    path: &str,
    range: Option<&str>,
) -> (u16, Headers, Vec<u8>) {
    let segments = parse_media_segments(host, path);

    // No hub open -> 404 (checked explicitly so it is not conflated
    // with a resolver rejection, which maps to 400 below).
    match state.current_hub() {
        Ok(Some(_)) => {}
        Ok(None) => return text_response(404, "no hub open"),
        Err(error) => return text_response(400, &error),
    }

    let resolved = match current_hub_media(state, &segments) {
        Ok(path) => path,
        Err(error) => return text_response(400, &error),
    };

    let is_mp4 = resolved
        .extension()
        .map(|ext| ext.eq_ignore_ascii_case("mp4"))
        .unwrap_or(false);
    if !is_mp4 {
        // Images: whole-file 200. A Range header on an image is ignored.
        return match std::fs::read(&resolved) {
            Ok(bytes) => {
                let len = bytes.len().to_string();
                (
                    200,
                    vec![
                        ("Content-Type".to_string(), "image/jpeg".to_string()),
                        ("Content-Length".to_string(), len),
                    ],
                    bytes,
                )
            }
            Err(_) => text_response(404, "media not found"),
        };
    }

    // Video: open + seek-read only the requested slice for Range.
    let mut file = match std::fs::File::open(&resolved) {
        Ok(file) => file,
        Err(_) => return text_response(404, "media not found"),
    };
    let len = match file.metadata() {
        Ok(metadata) => metadata.len(),
        Err(_) => return text_response(500, "cannot stat media file"),
    };

    let (start, end_incl, status) = match range {
        None => (0, len.saturating_sub(1), 200u16),
        Some(value) => match parse_range(value, len) {
            RangeRequest::Whole => (0, len.saturating_sub(1), 200u16),
            RangeRequest::Single(start, end) => (start, end, 206u16),
            RangeRequest::Unsatisfiable => {
                let body = b"range not satisfiable".to_vec();
                return (
                    416,
                    vec![
                        ("Content-Type".to_string(), "text/plain".to_string()),
                        ("Content-Length".to_string(), body.len().to_string()),
                        ("Accept-Ranges".to_string(), "bytes".to_string()),
                        ("Content-Range".to_string(), format!("bytes */{len}")),
                    ],
                    body,
                );
            }
        },
    };

    if len > 0 {
        if file.seek(SeekFrom::Start(start)).is_err() {
            return text_response(500, "seek failed");
        }
    }
    let slice_len = if len == 0 {
        0
    } else {
        (end_incl - start + 1) as usize
    };
    let mut body = vec![0u8; slice_len];
    if file.read_exact(&mut body).is_err() {
        return text_response(500, "read failed");
    }

    let mut headers: Headers = vec![
        ("Content-Type".to_string(), "video/mp4".to_string()),
        ("Accept-Ranges".to_string(), "bytes".to_string()),
        ("Content-Length".to_string(), body.len().to_string()),
    ];
    if status == 206 {
        headers.push((
            "Content-Range".to_string(),
            format!("bytes {start}-{end_incl}/{len}"),
        ));
    }
    (status, headers, body)
}

/// Build the wry custom-protocol closure capturing the shared state.
/// The closure is `Fn` (it only reads through the `Arc`), matching the
/// `with_custom_protocol` bound.
pub fn media_handler(
    state: Arc<VhaState>,
) -> impl Fn(WebViewId, Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    move |_id, request| {
        let uri = request.uri().clone();
        let range = request
            .headers()
            .get("range")
            .and_then(|value| value.to_str().ok())
            .map(|value| value.to_string());
        let (status, headers, body) =
            serve_media(&state, uri.host(), uri.path(), range.as_deref());
        let mut builder = Response::builder().status(status);
        for (name, value) in headers {
            builder = builder.header(name, value);
        }
        builder.body(Cow::Owned(body)).unwrap_or_else(|_| {
            Response::builder()
                .status(500)
                .body(Cow::Borrowed(&b"response build failed"[..]))
                .unwrap()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Hermetic temp root removed on Drop (also on panic paths).
    struct TestRoot(PathBuf);

    impl TestRoot {
        fn new(label: &str) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let n = COUNTER.fetch_add(1, Ordering::SeqCst);
            let root = std::env::temp_dir().join(format!(
                "vha-desktop-protocol-test-{label}-{}-{n}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).expect("create test root");
            Self(root)
        }

        fn path(&self) -> &PathBuf {
            &self.0
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn state_with_hub(asset: &PathBuf) -> VhaState {
        let state = VhaState::new().expect("state");
        state
            .set_current_hub(vha_core::state::CurrentHub {
                path: asset.join("hub.vha2"),
                asset_folder: asset.clone(),
                input_dirs: json!({}),
                screenshot_settings: json!({}),
                known_paths: HashSet::new(),
            })
            .expect("set current hub");
        state
    }

    fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
        headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn write_file(path: &PathBuf, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdirs");
        std::fs::write(path, bytes).expect("write fixture");
    }

    #[test]
    fn no_hub_returns_404() {
        let state = VhaState::new().expect("state");
        let (status, _, body) =
            serve_media(&state, Some("vha-media.clips"), "/abc123.mp4", None);
        assert_eq!(status, 404);
        assert!(String::from_utf8_lossy(&body).contains("no hub"), "{body:?}");
        let (status, _, _) = serve_media(&state, Some("thumbnails"), "/abc123.jpg", None);
        assert_eq!(status, 404);
    }

    #[test]
    fn jpg_200_exact_bytes_both_url_forms() {
        let root = TestRoot::new("jpg");
        let asset = root.path().join("asset");
        let jpeg = vec![0xff, 0xd8, 0xff, 0xe0, 1, 2, 3, 4];
        write_file(&asset.join("thumbnails").join("abc123.jpg"), &jpeg);
        let state = state_with_hub(&asset);

        // Windows/WebView2 form (host carries scheme.kind) ...
        let (status, headers, body) = serve_media(
            &state,
            Some("vha-media.thumbnails"),
            "/abc123.jpg",
            None,
        );
        assert_eq!(status, 200);
        assert_eq!(header(&headers, "Content-Type"), Some("image/jpeg"));
        assert_eq!(header(&headers, "Content-Length"), Some("8"));
        assert_eq!(body, jpeg);
        // ... and the normal form (host is the kind) agree.
        let (status, _, body) =
            serve_media(&state, Some("thumbnails"), "/abc123.jpg", None);
        assert_eq!(status, 200);
        assert_eq!(body, jpeg);
    }

    #[test]
    fn mp4_full_200_without_range() {
        let root = TestRoot::new("mp4-full");
        let asset = root.path().join("asset");
        let data: Vec<u8> = (0u8..100).collect();
        write_file(&asset.join("clips").join("clip1.mp4"), &data);
        let state = state_with_hub(&asset);

        let (status, headers, body) =
            serve_media(&state, Some("vha-media.clips"), "/clip1.mp4", None);
        assert_eq!(status, 200);
        assert_eq!(header(&headers, "Content-Type"), Some("video/mp4"));
        assert_eq!(header(&headers, "Accept-Ranges"), Some("bytes"));
        assert_eq!(header(&headers, "Content-Length"), Some("100"));
        assert_eq!(header(&headers, "Content-Range"), None);
        assert_eq!(body, data);
    }

    #[test]
    fn mp4_single_range_206_exact_slice() {
        let root = TestRoot::new("mp4-range");
        let asset = root.path().join("asset");
        let data: Vec<u8> = (0u8..100).collect();
        write_file(&asset.join("clips").join("clip1.mp4"), &data);
        let state = state_with_hub(&asset);

        let (status, headers, body) = serve_media(
            &state,
            Some("clips"),
            "/clip1.mp4",
            Some("bytes=10-19"),
        );
        assert_eq!(status, 206);
        assert_eq!(
            header(&headers, "Content-Range"),
            Some("bytes 10-19/100")
        );
        assert_eq!(header(&headers, "Content-Length"), Some("10"));
        assert_eq!(body, data[10..20].to_vec());

        // Open-ended range runs to end of file.
        let (status, headers, body) = serve_media(
            &state,
            Some("clips"),
            "/clip1.mp4",
            Some("bytes=90-"),
        );
        assert_eq!(status, 206);
        assert_eq!(
            header(&headers, "Content-Range"),
            Some("bytes 90-99/100")
        );
        assert_eq!(body, data[90..100].to_vec());
    }

    #[test]
    fn mp4_suffix_range_returns_last_bytes() {
        let root = TestRoot::new("mp4-suffix");
        let asset = root.path().join("asset");
        let data: Vec<u8> = (0u8..100).collect();
        write_file(&asset.join("clips").join("clip1.mp4"), &data);
        let state = state_with_hub(&asset);

        let (status, headers, body) = serve_media(
            &state,
            Some("vha-media.clips"),
            "/clip1.mp4",
            Some("bytes=-5"),
        );
        assert_eq!(status, 206);
        assert_eq!(
            header(&headers, "Content-Range"),
            Some("bytes 95-99/100")
        );
        assert_eq!(body, data[95..100].to_vec());
    }

    #[test]
    fn mp4_multi_range_is_ignored_and_served_as_full_200() {
        let root = TestRoot::new("mp4-multi");
        let asset = root.path().join("asset");
        let data: Vec<u8> = (0u8..100).collect();
        write_file(&asset.join("clips").join("clip1.mp4"), &data);
        let state = state_with_hub(&asset);

        for range in ["bytes=0-1,5-6", "bytes=0-1, 5-6"] {
            let (status, headers, body) =
                serve_media(&state, Some("clips"), "/clip1.mp4", Some(range));
            assert_eq!(status, 200, "range={range}");
            assert_eq!(header(&headers, "Content-Range"), None, "range={range}");
            assert_eq!(
                header(&headers, "Content-Length"),
                Some("100"),
                "range={range}"
            );
            assert_eq!(body, data, "range={range}");
        }
    }

    #[test]
    fn mp4_unsatisfiable_single_range_is_416() {
        let root = TestRoot::new("mp4-416");
        let asset = root.path().join("asset");
        let data: Vec<u8> = (0u8..100).collect();
        write_file(&asset.join("clips").join("clip1.mp4"), &data);
        let state = state_with_hub(&asset);

        for range in ["bytes=1000-2000", "bytes=100-"] {
            let (status, headers, _) =
                serve_media(&state, Some("clips"), "/clip1.mp4", Some(range));
            assert_eq!(status, 416, "range={range}");
            assert_eq!(
                header(&headers, "Content-Range"),
                Some("bytes */100"),
                "range={range}"
            );
        }
    }

    fn assert_text_response(status: u16, headers: &[(String, String)], body: &[u8], expected: u16) {
        assert_eq!(status, expected);
        assert_eq!(header(headers, "Content-Type"), Some("text/plain"));
        let expected_len = body.len().to_string();
        assert_eq!(
            header(headers, "Content-Length"),
            Some(expected_len.as_str())
        );
    }

    #[test]
    fn text_responses_carry_content_length() {
        let root = TestRoot::new("text-len");
        let asset = root.path().join("asset");
        std::fs::create_dir_all(&asset).expect("asset dir");
        let state = state_with_hub(&asset);

        // 404: resolves under the hub but the file is missing.
        let (status, headers, body) =
            serve_media(&state, Some("thumbnails"), "/missing1.jpg", None);
        assert_text_response(status, &headers, &body, 404);

        // 400: resolver rejection.
        let (status, headers, body) =
            serve_media(&state, Some("settings"), "/abc123.jpg", None);
        assert_text_response(status, &headers, &body, 400);

        // 404: no hub open.
        let no_hub = VhaState::new().expect("state");
        let (status, headers, body) =
            serve_media(&no_hub, Some("clips"), "/abc123.mp4", None);
        assert_text_response(status, &headers, &body, 404);

        // 416: unsatisfiable range on an existing video.
        let data: Vec<u8> = (0u8..100).collect();
        write_file(&asset.join("clips").join("clip1.mp4"), &data);
        let (status, headers, body) =
            serve_media(&state, Some("clips"), "/clip1.mp4", Some("bytes=1000-"));
        assert_text_response(status, &headers, &body, 416);
        assert_eq!(header(&headers, "Content-Range"), Some("bytes */100"));
        assert_eq!(header(&headers, "Accept-Ranges"), Some("bytes"));
    }

    #[test]
    fn resolver_rejection_is_400_and_missing_file_is_404() {
        let root = TestRoot::new("errors");
        let asset = root.path().join("asset");
        std::fs::create_dir_all(&asset).expect("asset dir");
        let state = state_with_hub(&asset);

        // Unknown kind -> resolver Err -> 400 with the error as body.
        let (status, _, body) =
            serve_media(&state, Some("settings"), "/abc123.jpg", None);
        assert_eq!(status, 400);
        assert!(
            String::from_utf8_lossy(&body).contains("unknown media kind"),
            "{body:?}"
        );
        // .mp4 for a thumbnail kind -> resolver Err -> 400.
        let (status, _, _) =
            serve_media(&state, Some("thumbnails"), "/abc123.mp4", None);
        assert_eq!(status, 400);
        // Resolves under the hub but does not exist -> 404.
        let (status, _, _) =
            serve_media(&state, Some("thumbnails"), "/missing1.jpg", None);
        assert_eq!(status, 404);
    }

    #[test]
    fn face_crop_url_format() {
        // Matches the media_url host form exactly
        // (`http://vha-media.<kind>/<id>.jpg`), with the face kinds.
        assert_eq!(
            face_crop_url("abc-0001", true),
            "http://vha-media.facealigned/abc-0001.jpg"
        );
        assert_eq!(
            face_crop_url("abc-0001", false),
            "http://vha-media.facecrops/abc-0001.jpg"
        );
    }

    #[test]
    fn media_url_format() {
        assert_eq!(
            media_url("clips", "abc123", "mp4"),
            "http://vha-media.clips/abc123.mp4"
        );
        assert_eq!(
            media_url("thumbnails", "abc123", "jpg"),
            "http://vha-media.thumbnails/abc123.jpg"
        );
    }
}
