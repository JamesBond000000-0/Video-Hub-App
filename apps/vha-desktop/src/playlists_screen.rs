//! Playlist screen: the list and the selected playlist's detail side by
//! side, reusing `home::playlists_panel`'s rows and detail view.

use dioxus::prelude::*;
use serde_json::Value;

use crate::home::playlists_panel::{PlaylistDetail, PlaylistList};
use crate::i18n::t;
use crate::playlists::PlaylistsFile;

/// Playlist screen: the list and the selected playlist's detail side by
/// side. The selected id only names a detail while it still exists in the
/// file; a deleted or hand-edited entry falls back to the hint.
#[component]
pub fn PlaylistsScreen(
    playlists: Signal<PlaylistsFile>,
    playlists_load_failed: Signal<bool>,
    selected: Signal<Option<String>>,
    settings: Signal<Value>,
    /// The open hub's object (or `Value::Null`) for NLE duration lookup.
    hub: Value,
    on_open_popover: EventHandler<String>,
) -> Element {
    let list_error_note = use_signal(String::new);
    let detail_error_note = use_signal(String::new);
    let thumb_cache = use_signal(std::collections::HashMap::<String, String>::new);
    let empty = playlists.read().playlists.is_empty();
    let detail_id = {
        let file = playlists.read();
        selected
            .read()
            .clone()
            .filter(|id| file.playlists.iter().any(|playlist| &playlist.id == id))
    };
    let forward_open = EventHandler::new(move |id: String| on_open_popover.call(id));

    rsx! {
        div { class: "playlists-screen",
            div { class: "playlists-screen-list",
                h2 { style: "margin: 0 0 var(--sp-2);", {t("home.playlists.title")} }
                PlaylistList {
                    playlists,
                    playlists_load_failed,
                    error_note: list_error_note,
                    selected,
                    on_open_popover: Some(forward_open),
                }
            }
            div { class: "playlists-screen-detail",
                if let Some(id) = detail_id {
                    PlaylistDetail {
                        key: "{id}",
                        playlist_id: id,
                        playlists,
                        playlists_load_failed,
                        error_note: detail_error_note,
                        show_back: false,
                        settings,
                        thumb_cache,
                        hub,
                    }
                } else if empty {
                    p { class: "playlist-empty", {t("home.playlists.empty")} }
                } else {
                    p { class: "playlist-empty", {t("home.playlists.selectHint")} }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::item_at;
    use crate::i18n::t;
    use crate::playlists::{Playlist, PlaylistsFile};

    fn test_playlists_file() -> PlaylistsFile {
        PlaylistsFile {
            version: 1,
            playlists: vec![
                Playlist {
                    id: "p1".into(),
                    name: "Alpha".into(),
                    pinned: false,
                    items: vec![item_at("C:\\v\\one.mp4", "video")],
                },
                Playlist {
                    id: "p2".into(),
                    name: "Beta".into(),
                    pinned: false,
                    items: vec![],
                },
            ],
        }
    }

    #[component]
    fn PlaylistsScreenHarness(selected: Option<String>, #[props(default)] empty: bool) -> Element {
        let playlists = use_signal(|| {
            if empty {
                PlaylistsFile {
                    version: 1,
                    playlists: vec![],
                }
            } else {
                test_playlists_file()
            }
        });
        let load_failed = use_signal(|| false);
        let selected = use_signal(|| selected);
        let settings = use_signal(|| Value::Null);
        rsx! {
            PlaylistsScreen {
                playlists,
                playlists_load_failed: load_failed,
                selected,
                settings,
                hub: Value::Null,
                on_open_popover: EventHandler::new(|_: String| {}),
            }
        }
    }

    #[test]
    fn playlists_screen_shows_hint_when_nothing_is_selected() {
        let html = dioxus_ssr::render_element(rsx! {
            PlaylistsScreenHarness { selected: None }
        });
        assert!(html.contains("Alpha"), "{html}");
        assert!(html.contains("Beta"), "{html}");
        assert!(html.contains(&t("home.playlists.selectHint")), "{html}");
        assert!(!html.contains("playlist-detail-header"), "{html}");
    }

    #[test]
    fn playlists_screen_shows_the_selected_playlist_detail() {
        let html = dioxus_ssr::render_element(rsx! {
            PlaylistsScreenHarness { selected: Some("p1".to_string()) }
        });
        assert!(html.contains("playlist-detail-header"), "{html}");
        assert!(html.contains("C:\\v\\one.mp4"), "{html}");
        assert!(!html.contains(&t("home.playlists.selectHint")), "{html}");
    }

    #[test]
    fn playlists_screen_falls_back_to_hint_when_selected_id_is_gone() {
        let html = dioxus_ssr::render_element(rsx! {
            PlaylistsScreenHarness { selected: Some("gone".to_string()) }
        });
        assert!(html.contains(&t("home.playlists.selectHint")), "{html}");
        assert!(!html.contains("playlist-detail-header"), "{html}");
    }

    #[test]
    fn playlists_screen_prompts_to_create_when_there_are_no_playlists() {
        let html = dioxus_ssr::render_element(rsx! {
            PlaylistsScreenHarness { selected: None, empty: true }
        });
        assert!(html.contains("<h2"), "{html}");
        assert!(html.contains(&t("home.playlists.empty")), "{html}");
        assert!(!html.contains(&t("home.playlists.selectHint")), "{html}");
        assert!(!html.contains("playlist-detail-header"), "{html}");
    }
}
