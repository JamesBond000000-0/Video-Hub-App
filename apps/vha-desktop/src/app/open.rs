//! `open_hub_item` controller body, extracted from `app.rs` (Task 24).
//! The App body keeps a thin `open_hub_item` wrapper with the original
//! signature so call sites and tests keep their `super::` paths; this
//! module owns the photo-first routing, the play-counter increment
//! (BEFORE any launchability check — preserved verbatim, do not
//! reorder), the immediate save via `handlers::save_hub_mutation`,
//! and the preferred/default player launch.

use dioxus::prelude::*;
use serde_json::Value;
use std::sync::{Arc, Mutex};

use crate::close_state::CloseSnapshot;
use crate::i18n::t;

use super::handlers::save_hub_mutation;
use super::{
    launch_media_path, photo_viewer_position, preferred_player_args, preferred_video_player,
    seek_seconds_for_open, video_player_args_template, ErrorDialog, OpenSeek,
};

/// Open one hub item (double-click / Play button). Photos are
/// routed FIRST to the photo viewer (no increment, no save, no
/// player — see the branch inside); videos mirror the
/// Angular `openVideo` order: increment timesPlayed + lastPlayed in
/// the hub object, persist immediately via core `hub::save`
/// (save-on-change early adoption), then launch. The preferred
/// player branch (settings `preferredVideoPlayer`) seeks to the
/// clicked thumbnail position (`thumb`, Slice 12) when the
/// `openAtTimestamp` toggle is on — args via
/// [`preferred_player_args`]; toggle off ⇒ `videoPlayerArgs`
/// template verbatim — and uses core
/// `open_media_at_timestamp`; otherwise the default-app branch uses
/// core `open_media_file`. A save failure surfaces the error dialog
/// for the shell and keeps the visible-but-unsaved increment noted
/// in the status line (no revert, to stay faithful to Angular's
/// dirty-marking visibility).
#[allow(clippy::too_many_arguments)]
pub(crate) fn open_hub_item(
    image_index: usize,
    seek: OpenSeek,
    mut hub_object: Signal<Option<Value>>,
    hub_path: Signal<String>,
    settings: Signal<Value>,
    mut error_dialog: Signal<Option<ErrorDialog>>,
    mut status_note: Signal<String>,
    mut photo_viewer_open: Signal<Option<usize>>,
    snapshot: &Arc<Mutex<CloseSnapshot>>,
) {
    let Some(hub) = hub_object.read().clone() else {
        return;
    };
    let item = crate::home::map_images(&hub)
        .into_iter()
        .find(|item| item.index == image_index);
    let Some(item) = item else { return };

    // Photo branch FIRST (before any increment/save/launch):
    // photos open the viewer — the Signal holds the index into
    // `photo_indices` over the current hub object — and return
    // without touching timesPlayed/lastPlayed and without
    // launching any player (preferred or default-app). A photo
    // that somehow has no viewer position still never increments.
    if item.is_photo {
        let images = hub.get("images").cloned().unwrap_or(Value::Null);
        if let Some(position) = photo_viewer_position(&images, image_index) {
            photo_viewer_open.set(Some(position));
        }
        return;
    }

    let full_path = crate::home::full_path_for(&hub, &item);

    // Increment + persist (Angular updateNumberOfTimesPlayed).
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let mut updated = hub.clone();
    if let Some(image) = updated
        .get_mut("images")
        .and_then(Value::as_array_mut)
        .and_then(|images| images.get_mut(image_index))
    {
        let played = image
            .get("timesPlayed")
            .and_then(Value::as_f64)
            .unwrap_or(0.0) as u64
            + 1;
        image["timesPlayed"] = Value::from(played);
        image["lastPlayed"] = Value::from(now_ms);
    }
    hub_object.set(Some(updated.clone()));

    save_hub_mutation(
        snapshot,
        &hub_path,
        &mut error_dialog,
        &mut status_note,
        &updated,
        "open",
        "increment",
    );

    // Launch through the shared absolute-path helper (preferred
    // player when configured, else the OS handler). Playlist
    // playback uses the same helper; only the args differ.
    let Some(full_path) = full_path else {
        error_dialog.set(Some(ErrorDialog {
            title: t("common.error"),
            content: t("app.playFailed"),
            details: t("app.itemSourceMissing"),
        }));
        return;
    };
    let settings_now = settings.read().clone();
    let preferred = preferred_video_player(&settings_now);
    let template = video_player_args_template(&settings_now);
    let t_secs = seek_seconds_for_open(seek, item.duration, item.screens);
    // A transcript timestamp always seeks; the thumbnail path keeps
    // the openAtTimestamp toggle gate.
    let open_at_timestamp = matches!(seek, OpenSeek::Seconds(_))
        || crate::settings::get_tag_toggle(&settings_now, "openAtTimestamp", false);
    let player_args = preferred_player_args(&preferred, &template, t_secs, open_at_timestamp);
    // Special folders / session mappings apply only when the recorded
    // path is missing (resolve_playback_path returns it unchanged
    // otherwise), so a moved library can still play.
    let full_path_string =
        crate::path_resolve::resolve_playback_path(&settings_now, &full_path.to_string_lossy());
    if let Err(error) = launch_media_path(&settings_now, &full_path_string, &player_args) {
        error_dialog.set(Some(ErrorDialog {
            title: t("common.error"),
            content: t("app.fileNotFound"),
            details: error.clone(),
        }));
        status_note.set(format!("open failed: {error}"));
    }
}
