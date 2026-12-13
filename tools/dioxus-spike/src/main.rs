mod hub;

use dioxus::prelude::*;
use hub::{parse_hub, resolve_media, ParsedHub};
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

/// Asset directory currently allowed for the `spikemedia` protocol.
/// Set when a hub is opened; the protocol handler serves nothing before that.
fn allowed_asset_dir_slot() -> &'static Arc<Mutex<Option<PathBuf>>> {
    static SLOT: OnceLock<Arc<Mutex<Option<PathBuf>>>> = OnceLock::new();
    SLOT.get_or_init(|| Arc::new(Mutex::new(None)))
}

fn set_allowed_asset_dir(dir: PathBuf) {
    *allowed_asset_dir_slot().lock().unwrap() = Some(dir);
}

fn http_response(status: u16, content_type: &str, body: Vec<u8>) -> dioxus::desktop::wry::http::Response<Cow<'static, [u8]>> {
    dioxus::desktop::wry::http::Response::builder()
        .status(status)
        .header("Content-Type", content_type)
        .body(Cow::Owned(body))
        .unwrap_or_else(|_| {
            dioxus::desktop::wry::http::Response::builder()
                .status(500)
                .body(Cow::Borrowed(&b"response build failed"[..]))
                .unwrap()
        })
}

fn media_protocol_handler(
    _id: dioxus::desktop::wry::WebViewId,
    request: dioxus::desktop::wry::http::Request<Vec<u8>>,
) -> dioxus::desktop::wry::http::Response<Cow<'static, [u8]>> {
    // On Windows wry maps `http://spikemedia.<kind>/<hash>.jpg`; on other
    // platforms the URL keeps the `spikemedia://<kind>/<hash>.jpg` form.
    // Accept both shapes.
    let uri = request.uri().clone();
    let mut segments: Vec<String> = Vec::new();
    if let Some(host) = uri.host() {
        // Windows form: http://spikemedia.<kind>/<hash>.jpg — wry may surface
        // the kind either in the host suffix or as the host itself.
        for part in host.split('.') {
            if part != "spikemedia" && !part.is_empty() {
                segments.push(part.to_string());
            }
        }
    }
    segments.extend(
        uri.path()
            .trim_matches('/')
            .split('/')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string()),
    );
    {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(r"C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-protocol.log")
        {
            let _ = writeln!(f, "uri={uri} segments={segments:?}");
        }
    }
    if segments.len() != 2 {
        return http_response(404, "text/plain", b"bad media path".to_vec());
    }
    let kind = segments[0].as_str();
    let Some(hash) = segments[1].strip_suffix(".jpg") else {
        return http_response(404, "text/plain", b"expected .jpg".to_vec());
    };
    let Some(asset_dir) = allowed_asset_dir_slot().lock().unwrap().clone() else {
        return http_response(404, "text/plain", b"no hub open".to_vec());
    };
    match resolve_media(&asset_dir, kind, hash) {
        Ok(path) => match std::fs::read(&path) {
            Ok(bytes) => http_response(200, "image/jpeg", bytes),
            Err(_) => http_response(404, "text/plain", b"media not found".to_vec()),
        },
        Err(e) => http_response(400, "text/plain", e.into_bytes()),
    }
}

fn media_url(kind: &str, hash: &str) -> String {
    // Windows/WebView2 form used by wry custom protocols.
    format!("http://spikemedia.{kind}/{hash}.jpg")
}

fn main() {
    dioxus::LaunchBuilder::new()
        .with_cfg(desktop! {
            dioxus::desktop::Config::new()
                .with_custom_protocol("spikemedia", media_protocol_handler)
        })
        .launch(App);
}

#[component]
fn App() -> Element {
    let mut status = use_signal(String::new);
    let mut hub = use_signal::<Option<ParsedHub>>(|| None);
    let mut hovered = use_signal::<Option<String>>(|| None);
    let hub_snapshot = hub.read().clone();

    rsx! {
        div {
            h1 { "Dioxus Spike" }
            p { "status: {status}" }
            button {
                onclick: move |_| {
                    let picked = rfd::FileDialog::new()
                        .add_filter("Video Hub", &["vha2"])
                        .set_directory(r"C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-hub")
                        .pick_file();
                    match picked {
                        Some(path) => match parse_hub(&path) {
                            Ok(parsed) => {
                                status.set(format!("opened {} ({} entries)", path.display(), parsed.entries.len()));
                                set_allowed_asset_dir(parsed.asset_dir.clone());
                                hub.set(Some(parsed));
                            }
                            Err(e) => status.set(format!("parse failed: {e}")),
                        },
                        None => status.set("dialog cancelled".to_string()),
                    }
                },
                "ハブを開く"
            }
            if let Some(h) = hub_snapshot.as_ref() {
                h2 { "{h.hub_name}" }
                for entry in h.entries.iter().cloned().collect::<Vec<_>>() {
                    div {
                        key: "{entry.hash}",
                        onmouseenter: {
                            let hash = entry.hash.clone();
                            move |_| hovered.set(Some(hash.clone()))
                        },
                        onmouseleave: move |_| hovered.set(None),
                        img {
                            src: {
                                let hash = entry.hash.clone();
                                if hovered.read().as_deref() == Some(hash.as_str()) {
                                    media_url("filmstrips", &hash)
                                } else {
                                    media_url("thumbnails", &hash)
                                }
                            },
                            width: "320",
                        }
                        p { "{entry.clean_name}" }
                    }
                }
            }
        }
    }
}
