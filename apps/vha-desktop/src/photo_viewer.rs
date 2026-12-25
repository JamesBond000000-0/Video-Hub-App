//! Photo lightbox overlay (Phase 3 Slice 5, Task 2).
//!
//! Rendered by `app.rs` from the App-owned `photo_viewer_open`
//! Signal (`Some(position)` into `home::photo_indices` over the
//! current hub). The App validates the position against a freshly
//! computed `photo_indices(hub["images"])` before mounting, clears
//! the Signal on hub switch, and this component re-resolves the
//! current item the same way — an unresolvable position renders
//! nothing.
//!
//! Image source is the hub-local `previews` protocol copy
//! (`media_url("previews", hash, "jpg")`); the disconnected-source
//! check from Angular is deliberately not ported (recorded
//! deviation: the preview needs no source connection). Clicking
//! the image toggles zoom (fit `object-fit: contain` ⇄ actual
//! size in a scrollable stage); prev/next and ArrowLeft/
//! ArrowRight wrap around all hub photos and reset zoom; Esc,
//! the Close button, and a backdrop click close (the panel stops
//! propagation). "Open in default app" calls core
//! `open_media_file` directly on the full source path (never the
//! preferred video player) and never touches `timesPlayed`.

use std::path::PathBuf;
use std::sync::Arc;

use dioxus::prelude::*;
use serde_json::Value;

use crate::home::GridItem;
use crate::i18n::t;
use crate::protocol::media_url;

/// Wrap-around step within `count` photos (count == 0 ⇒ 0). An
/// out-of-range `current` is reduced modulo `count` first, so a
/// stale position can never panic or index out of bounds.
pub(crate) fn next_photo_index(current: usize, count: usize, forward: bool) -> usize {
    if count == 0 {
        return 0;
    }
    let current = current % count;
    if forward {
        (current + 1) % count
    } else {
        (current + count - 1) % count
    }
}

/// The viewer position if it still resolves against a freshly
/// computed `photo_indices(hub["images"])`; `None` for no hub, no
/// `images`, or an out-of-range position. This is the App render
/// gate (and the App clears the Signal in that case).
pub(crate) fn validated_photo_position(hub: Option<&Value>, position: usize) -> Option<usize> {
    let hub = hub?;
    let indices = crate::home::photo_indices(hub.get("images")?);
    if position < indices.len() {
        Some(position)
    } else {
        None
    }
}

/// Resolve a viewer position to `(item, hub-image index, total
/// photo count)`. `None` when the position is out of range or the
/// mapped item is gone (e.g. a hashless element `map_images`
/// skips).
pub(crate) fn current_photo(hub: &Value, position: usize) -> Option<(GridItem, usize, usize)> {
    let indices = crate::home::photo_indices(hub.get("images")?);
    let image_index = *indices.get(position)?;
    let item = crate::home::map_images(hub)
        .into_iter()
        .find(|item| item.index == image_index)?;
    Some((item, image_index, indices.len()))
}

/// Full source path for "open in default app", through the same
/// `home::full_path_for` join every other open path uses
/// (`inputDirs[inputSource].path` + `partialPath` + `fileName`).
/// `None` when the position or the input source does not resolve.
pub(crate) fn photo_full_path(hub: &Value, position: usize) -> Option<PathBuf> {
    let (item, _, _) = current_photo(hub, position)?;
    crate::home::full_path_for(hub, &item)
}

#[component]
pub fn PhotoViewer(
    hub_object: Option<Value>,
    photo_viewer_open: Signal<Option<usize>>,
    /// Current settings: special folders / session path mappings for
    /// the "open in default app" launch (only used when the recorded
    /// path is missing).
    settings: Value,
) -> Element {
    let sink = use_context::<Arc<dyn vha_core::EventSink>>();
    let open = photo_viewer_open;
    let zoomed = use_signal(|| false);
    let zoomed_now = *zoomed.read();

    // Re-resolve against the current hub on every render; an
    // unresolvable position renders nothing (the App's render
    // gate + clear effect is the second belt).
    let open_now = *photo_viewer_open.read();
    let Some(position) =
        open_now.and_then(|pos| validated_photo_position(hub_object.as_ref(), pos))
    else {
        return rsx! {};
    };
    let Some(hub) = hub_object.as_ref() else {
        return rsx! {};
    };
    let Some((item, _image_index, total)) = current_photo(hub, position) else {
        return rsx! {};
    };

    let src = media_url("previews", &item.hash, "jpg");
    let file_name = item.file_name.clone();
    let dimensions = format!("{} × {}", item.width, item.height);
    let position_label = format!("{} / {}", position + 1, total);
    let open_external_disabled = photo_full_path(hub, position).is_none();
    let stage_style = if zoomed_now {
        "overflow: auto;"
    } else {
        "overflow: hidden;"
    };
    let img_style = if zoomed_now {
        "max-width: none; max-height: none; width: auto; height: auto; \
         object-fit: none; display: block; margin: 0 auto; cursor: zoom-out;"
    } else {
        "max-width: 100%; max-height: 100%; width: auto; height: auto; \
         object-fit: contain; display: block; margin: 0 auto; cursor: zoom-in;"
    };

    let mut backdrop_close = open;
    let mut panel_close = open;
    let mut panel_zoom_reset = zoomed;
    let panel_total = total;
    let panel_position = position;
    let mut img_zoom_toggle = zoomed;

    rsx! {
        div {
            class: "photo-overlay",
            onclick: move |_| backdrop_close.set(None),
            div {
                class: "photo-panel",
                tabindex: "0",
                autofocus: true,
                "aria-label": "photo viewer",
                onclick: move |e: MouseEvent| e.stop_propagation(),
                onkeydown: move |e: KeyboardEvent| {
                    match e.key() {
                        Key::Escape => panel_close.set(None),
                        Key::ArrowLeft => {
                            panel_close.set(Some(next_photo_index(
                                panel_position,
                                panel_total,
                                false,
                            )));
                            panel_zoom_reset.set(false);
                        }
                        Key::ArrowRight => {
                            panel_close.set(Some(next_photo_index(
                                panel_position,
                                panel_total,
                                true,
                            )));
                            panel_zoom_reset.set(false);
                        }
                        _ => {}
                    }
                },
                div {
                    class: "photo-toolbar",
                    button {
                        class: "btn btn-ghost",
                        "aria-label": "previous photo",
                        onclick: {
                            let mut open_prev = open;
                            let mut zoom_prev = zoomed;
                            let prev_position = position;
                            let prev_total = total;
                            move |e: MouseEvent| {
                                e.stop_propagation();
                                open_prev.set(Some(next_photo_index(
                                    prev_position,
                                    prev_total,
                                    false,
                                )));
                                zoom_prev.set(false);
                            }
                        },
                        {t("photo.previous")}
                    }
                    button {
                        class: "btn btn-ghost",
                        "aria-label": "next photo",
                        onclick: {
                            let mut open_next = open;
                            let mut zoom_next = zoomed;
                            let next_position = position;
                            let next_total = total;
                            move |e: MouseEvent| {
                                e.stop_propagation();
                                open_next.set(Some(next_photo_index(
                                    next_position,
                                    next_total,
                                    true,
                                )));
                                zoom_next.set(false);
                            }
                        },
                        {t("photo.next")}
                    }
                    span { "{file_name}" }
                    span { "{dimensions}" }
                    span { "{position_label}" }
                    span { class: "photo-spacer" }
                    button {
                        class: "btn btn-ghost",
                        "aria-label": "open in default app",
                        disabled: open_external_disabled,
                        onclick: {
                            let hub_for_open = hub_object.clone();
                            let open_position = position;
                            let sink_for_open = sink.clone();
                            let settings_for_open = settings.clone();
                            move |e: MouseEvent| {
                                e.stop_propagation();
                                if let Some(hub) = hub_for_open.as_ref() {
                                    if let Some(path) = photo_full_path(hub, open_position) {
                                        let resolved = crate::path_resolve::resolve_playback_path(
                                            &settings_for_open,
                                            &path.to_string_lossy(),
                                        );
                                        let opener: Arc<dyn vha_core::Opener> =
                                            Arc::new(crate::sink::ShellOpener);
                                        let _ = vha_core::handlers::open_media_file(
                                            &sink_for_open,
                                            &opener,
                                            vec![Value::String(resolved)],
                                        );
                                    }
                                }
                            }
                        },
                        {t("photo.openExternal")}
                    }
                    button {
                        class: "btn btn-ghost",
                        "aria-label": "close photo viewer",
                        onclick: move |e: MouseEvent| {
                            e.stop_propagation();
                            panel_close.set(None);
                        },
                        {t("photo.close")}
                    }
                }
                div {
                    class: "photo-stage",
                    style: "{stage_style}",
                    img {
                        src: "{src}",
                        alt: "{file_name}",
                        style: "{img_style}",
                        onclick: move |e: MouseEvent| {
                            e.stop_propagation();
                            let next = !*img_zoom_toggle.read();
                            img_zoom_toggle.set(next);
                        },
                        // Keyboard path (UI review HIGH, WCAG 2.1.1):
                        // the click-to-zoom image is pointer-only
                        // otherwise; Enter/Space toggle the same state.
                        tabindex: "0",
                        role: "button",
                        "aria-label": t("photo.zoomToggle"),
                        onkeydown: move |e: KeyboardEvent| {
                            let activate = matches!(e.key(), Key::Enter)
                                || matches!(&e.key(), Key::Character(text) if text == " ");
                            if activate {
                                e.prevent_default();
                                e.stop_propagation();
                                let next = !*img_zoom_toggle.read();
                                img_zoom_toggle.set(next);
                            }
                        },
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hub_with_photos() -> Value {
        json!({
            "hubName": "demo",
            "inputDirs": {
                "0": { "path": "C:\\photos" },
                "1": { "path": "D:\\other" }
            },
            "images": [
                { "kind": "video", "hash": "v0", "fileName": "a.mp4", "inputSource": 0 },
                { "kind": "photo", "hash": "p1", "fileName": "one.jpg",
                  "partialPath": "sub", "inputSource": 0, "width": 800, "height": 600 },
                { "kind": "photo", "deleted": true, "hash": "p2", "fileName": "gone.jpg", "inputSource": 0 },
                { "kind": "photo", "hash": "p3", "fileName": "two.jpg",
                  "partialPath": "", "inputSource": 1, "width": 1024, "height": 768 }
            ]
        })
    }

    #[test]
    fn next_photo_index_wraps_both_directions() {
        assert_eq!(next_photo_index(0, 3, true), 1);
        assert_eq!(next_photo_index(1, 3, true), 2);
        assert_eq!(next_photo_index(2, 3, true), 0);
        assert_eq!(next_photo_index(2, 3, false), 1);
        assert_eq!(next_photo_index(1, 3, false), 0);
        assert_eq!(next_photo_index(0, 3, false), 2);
    }

    #[test]
    fn next_photo_index_single_and_zero_count() {
        assert_eq!(next_photo_index(0, 1, true), 0);
        assert_eq!(next_photo_index(0, 1, false), 0);
        assert_eq!(next_photo_index(0, 0, true), 0);
        assert_eq!(next_photo_index(0, 0, false), 0);
        assert_eq!(next_photo_index(5, 0, true), 0);
    }

    #[test]
    fn validated_photo_position_resolves_against_photo_indices() {
        let hub = hub_with_photos();
        assert_eq!(validated_photo_position(Some(&hub), 0), Some(0));
        assert_eq!(validated_photo_position(Some(&hub), 1), Some(1));
        assert_eq!(validated_photo_position(Some(&hub), 2), None);
        assert_eq!(validated_photo_position(Some(&hub), 99), None);
        assert_eq!(validated_photo_position(None, 0), None);
        assert_eq!(
            validated_photo_position(Some(&json!({ "hubName": "x" })), 0),
            None
        );
        assert_eq!(
            validated_photo_position(Some(&json!({ "images": null })), 0),
            None
        );
    }

    #[test]
    fn current_photo_maps_position_to_item_image_index_and_total() {
        let hub = hub_with_photos();
        let (item, image_index, total) = current_photo(&hub, 0).expect("first photo");
        assert_eq!(item.hash, "p1");
        assert_eq!(item.file_name, "one.jpg");
        assert!(item.is_photo);
        assert_eq!(image_index, 1);
        assert_eq!(total, 2);

        let (item, image_index, total) = current_photo(&hub, 1).expect("second photo");
        assert_eq!(item.hash, "p3");
        assert_eq!(image_index, 3);
        assert_eq!(total, 2);

        assert!(current_photo(&hub, 2).is_none());
        assert!(current_photo(&json!({}), 0).is_none());
    }

    #[test]
    fn photo_full_path_joins_input_dir_partial_and_file() {
        let hub = hub_with_photos();
        assert_eq!(
            photo_full_path(&hub, 0),
            Some(PathBuf::from("C:\\photos").join("sub").join("one.jpg"))
        );
        assert_eq!(
            photo_full_path(&hub, 1),
            Some(PathBuf::from("D:\\other").join("two.jpg"))
        );
        assert_eq!(photo_full_path(&hub, 99), None);

        // Unknown input source -> None (mirrors home::full_path_for).
        let mut orphan_hub = hub.clone();
        orphan_hub["images"][1]["inputSource"] = json!(9);
        assert_eq!(photo_full_path(&orphan_hub, 0), None);
    }
}
