//! Metadata editor for one hub item (details pane and compact rows).

use dioxus::prelude::*;

use crate::i18n::{t, t_args};
use crate::tags::{TagChip, TagMutation, TagSort, TagSource, tag_text_color};

use super::ai_tags_ui::AiTagAction;
use super::tiles::show_duration_row;
use super::{
    GridItem, MetaMutation, bitrate_label, editor_display, format_duration,
    format_file_size, rename_error_display_for, rename_new_file_name, star_button_lit,
    star_rating_for_click, submit_tag_input, validate_year_input, year_key_is_blocked,
};

/// Reusable metadata editor for one hub item (Phase 3 Slice 11,
/// Task 1: extracted from the slice-9 details pane; Task 2 adds
/// the row `compact` variant). Renders, in pane order: rename
/// input (+ local error note), file-name/path lines, the
/// toggle-gated meta visibility rows, the year input, the stars
/// widget, the tag chips + add-tag input, the notes textarea, the
/// open (play/photo) button, and the thumbnail-replace button.
///
/// FACE STRIP DEVIATION (recorded omission, Slice 11): Angular's
/// details rows embed each item's face strip (`app-meta-item`);
/// this slice renders NO face strip — neither in the pane nor in
/// Details rows (spec Non-goals). Persons remain reachable via
/// the sidebar/persons screen only.
///
/// Props carry the editor state exactly as the pane held it: the
/// item clone, the caller-derived display strings (`path_text`,
/// `chips`, `tag_suggestion`), the shared index-keyed WIP
/// Signals (`year_wip`/`notes_wip`/`rename_wip`/`tag_input`/
/// `tag_note` — `editor_display` shows a WIP only for its own
/// index, so switching items re-seeds every editor with no
/// render-time sync writes), the shared tag-editor Signals, the
/// App mutation callbacks, and the meta-toggle bools. Item-local
/// display text (stars label, rename error note, tag input/note
/// values) is derived here from the item/prop Signals exactly as
/// the pane derived it before the extraction. The rename error
/// note is additionally scoped to the attempting editor instance
/// (`rename_attempt`: item index + row/pane source, Task 2 +
/// fix wave) so sibling rows AND the same-item pane do not echo
/// the same failure.
///
/// `compact` (Task 2 row variant — Details/Details2 rows only;
/// the pane passes `false` and renders exactly as before):
/// resets the UA paragraph margins on the `<p>` meta lines,
/// single-line ellipsis-caps the file-name/path lines (fix wave,
/// so the per-mode fixed row budget is path-length independent),
/// and hides the
/// open (play/photo) + thumbnail-replace buttons — the row's own
/// click/double-click already selects/opens, and
/// thumbnail-replace stays pane-only. `on_open` is still passed
/// in rows but unused while compact.
///
/// Event containment (fix wave 2, final review): every text
/// control (rename/year/tag inputs, notes textarea) stops click
/// AND double-click propagation, and star/chip controls stop
/// double-click — so editing gestures inside a Details row never
/// reach the row wrapper's select/batch-toggle/open handlers
/// (double-clicking a word used to open the item mid-edit;
/// clicking the tag input in batch mode used to toggle that
/// row's selection). Clicks on the thumbnail block and on row
/// text outside controls keep the wrapper behavior (select /
/// batch toggle / dblclick-open). In the pane these stops are
/// harmless (no wrapper ancestor).
#[component]
pub(super) fn MetaEditor(
    item: GridItem,
    path_text: String,
    chips: Vec<TagChip>,
    tag_suggestion: Option<String>,
    batch_on: bool,
    selection_indices: Vec<usize>,
    /// Index-keyed tag-input WIP (`Some((index, text))` while
    /// that item's add-tag input is being typed into).
    tag_input: Signal<Option<(usize, String)>>,
    /// Index-keyed add-tag note WIP (same pattern as `tag_input`).
    tag_note: Signal<Option<(usize, String)>>,
    picker_tag: Signal<Option<String>>,
    picker_pos: Signal<(f64, f64)>,
    tag_intersection: Signal<Vec<String>>,
    tag_exclusion: Signal<Vec<String>>,
    year_wip: Signal<Option<(usize, String)>>,
    notes_wip: Signal<Option<(usize, String)>>,
    rename_wip: Signal<Option<(usize, String)>>,
    rename_note_cleared: Signal<String>,
    rename_attempts: Signal<u64>,
    /// Attempting editor instance of the last submitted rename
    /// (`Some((hub index, is_row))`, Task 2 + fix wave): scopes
    /// `rename_error_display_for` to that editor instance only
    /// (same item + same row/pane source).
    rename_attempt: Signal<Option<(usize, bool)>>,
    status_note: Signal<String>,
    on_meta_mutate: EventHandler<MetaMutation>,
    on_tag_mutate: EventHandler<TagMutation>,
    on_tag_filter_autoset: EventHandler<TagSort>,
    /// AI chip actions (dismiss / promote to manual / register example):
    /// the App applies them to the sidecar (and the hub for a promotion).
    on_ai_tag_action: EventHandler<AiTagAction>,
    on_open: EventHandler<(usize, Option<usize>)>,
    /// Row compact-spacing variant (Slice 11, Task 2): `true`
    /// only in Details/Details2 rows — `<p>` margins reset
    /// (file-name/path lines also single-line ellipsis-capped,
    /// fix wave), the open/replace buttons hidden, and this
    /// editor's rename attempts tagged row-sourced (see the
    /// component doc).
    compact: bool,
    manual_tags_on: bool,
    show_video_notes_on: bool,
    meta_show_duration_on: bool,
    meta_show_size_on: bool,
    meta_show_resolution_on: bool,
    meta_show_bitrate_on: bool,
    meta_show_fps_on: bool,
    meta_show_times_played_on: bool,
    meta_show_year_on: bool,
) -> Element {
    // Item-local display derivations moved verbatim from the pane
    // (rename error additionally attempt-instance-scoped: same
    // item + same row/pane source as the attempt, Task 2 + fix wave).
    let status_note_now = status_note.read().clone();
    let rename_error_display = rename_error_display_for(
        &status_note_now,
        &*rename_note_cleared.read(),
        *rename_attempt.read(),
        item.index,
        compact,
    );
    let selected_stars_text = if item.stars >= 5.5 {
        format!("\u{2665} ({})", t("home.meta.favorite"))
    } else {
        item.stars.to_string()
    };
    // Index-keyed tag WIPs (Task 2): this item sees its own
    // in-progress input/note only; other items derive "" (the
    // `editor_display` stored-fallback with an empty stored text).
    let tag_input_now = editor_display(&tag_input.read(), item.index, "");
    let tag_note_now = editor_display(&tag_note.read(), item.index, "");
    // Compact row variant (Task 2): UA `<p>` margins reset in
    // Details rows only; the pane keeps its default margins
    // (empty style — pane rendering unchanged).
    let meta_p_style = if compact { "margin: 0;" } else { "" };
    // Width-driven wrap cap (fix wave, probe (b)): in compact
    // rows the file-name/path lines are single-line with ellipsis,
    // so the fixed row budget is path-length independent (at
    // Details2 half width an uncapped long path wrapped to 5
    // lines and pushed year/stars/tags/notes out of the row).
    // Pane keeps the uncapped wrapping lines.
    let meta_p_cap_style = if compact {
        "margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;"
    } else {
        ""
    };
    // `display: contents` wrapper (rsx fragments are not
    // available in this Dioxus version): the wrapper generates
    // no box, so the editor's children lay out exactly as they
    // did directly inside the pane div before the extraction.
    rsx! {
        div {
            style: "display: contents;",
            {
                // Rename input (Slice 9, Task 2; Angular
                // meta.component rename field): seeded
                // from cleanName (focus shows the stored
                // value via `editor_display`), Enter sends
                // the FULL new file name (extension
                // preserved by `rename_new_file_name` —
                // never re-appended here), Esc/blur
                // revert with no callback. Click/keydown
                // stop_propagation follows the persons
                // rename precedent.
                let rename_index = item.index;
                let rename_stored = item.clean_name.clone();
                let rename_file_name = item.file_name.clone();
                let rename_display = editor_display(&rename_wip.read(), rename_index, &rename_stored);
                let rename_error_text = rename_error_display.clone();
                let mut rename_input_wip = rename_wip;
                let mut rename_input_cleared = rename_note_cleared;
                let rename_input_status = status_note_now.clone();
                let mut rename_key_wip = rename_wip;
                let mut rename_key_cleared = rename_note_cleared;
                let mut rename_key_attempts = rename_attempts;
                let mut rename_key_attempt = rename_attempt;
                let rename_key_is_row = compact;
                let rename_key_status = status_note_now.clone();
                let rename_key_stored = rename_stored.clone();
                let rename_key_file = rename_file_name.clone();
                let rename_key_meta = on_meta_mutate;
                let mut rename_blur_wip = rename_wip;
                let mut rename_blur_cleared = rename_note_cleared;
                let rename_blur_status = status_note_now.clone();
                let mut rename_focus_cleared = rename_note_cleared;
                let rename_focus_status = status_note_now.clone();
                rsx! {
                    div { style: "margin-bottom: 4px;",
                        input {
                            key: "rename-{rename_index}",
                            // Pane vs row ids: the context menu's
                            // 名前を変更… focuses the pane editor
                            // (`focus_pane_rename`) even when the same
                            // item is also mounted as a Details row.
                            id: if compact {
                                format!("rename-row-{rename_index}")
                            } else {
                                format!("rename-pane-{rename_index}")
                            },
                            "aria-label": t("common.rename"),
                            title: t("home.meta.renameHint"),
                            r#type: "text",
                            value: "{rename_display}",
                            onclick: move |e: MouseEvent| e.stop_propagation(),
                            // Fix wave 2 (final review): never let a
                            // double-click in a text control bubble to
                            // the row wrapper's dblclick-open.
                            ondoubleclick: move |e: MouseEvent| e.stop_propagation(),
                            onfocus: move |_| rename_focus_cleared.set(rename_focus_status.clone()),
                            oninput: move |e: FormEvent| {
                                rename_input_wip.set(Some((rename_index, e.value())));
                                rename_input_cleared.set(rename_input_status.clone());
                            },
                            onkeydown: move |e: KeyboardEvent| {
                                e.stop_propagation();
                                match e.key() {
                                    Key::Enter => {
                                        let current = editor_display(&rename_key_wip.read(), rename_index, &rename_key_stored);
                                        let trimmed = current.trim().to_string();
                                        if !trimmed.is_empty() && trimmed != rename_key_stored {
                                            let new_file_name = rename_new_file_name(&trimmed, &rename_key_file);
                                            let next_attempt = *rename_key_attempts.read() + 1;
                                            rename_key_attempts.set(next_attempt);
                                            // Scope the coming failure note
                                            // to THIS editor instance: same
                                            // item + same row/pane source
                                            // (Task 2; probe (d) fix wave).
                                            rename_key_attempt.set(Some((rename_index, rename_key_is_row)));
                                            // Sentinel token (never equal to a
                                            // status string): the reply failure
                                            // note shows afresh even when it
                                            // repeats the same errMsg key.
                                            rename_key_cleared.set(format!("\u{1}rename-attempt-{next_attempt}"));
                                            rename_key_wip.set(Some((rename_index, trimmed)));
                                            rename_key_meta.call(MetaMutation::Rename {
                                                index: rename_index,
                                                new_file_name,
                                            });
                                        }
                                    }
                                    Key::Escape => {
                                        rename_key_wip.set(None);
                                        rename_key_cleared.set(rename_key_status.clone());
                                    }
                                    _ => {}
                                }
                            },
                            onblur: move |_| {
                                rename_blur_wip.set(None);
                                rename_blur_cleared.set(rename_blur_status.clone());
                            },
                            style: "width: 100%; box-sizing: border-box; padding: 4px; font-weight: bold;",
                        }
                        if !rename_error_text.is_empty() {
                            div { class: "meta text-danger", style: "margin-top: 2px;", "{rename_error_text}" }
                        }
                    }
                }
            }
            p { style: "{meta_p_cap_style}", strong { {t("home.meta.fileName")} } "{item.file_name}" }
            p { style: "{meta_p_cap_style}", strong { {t("home.meta.path")} } "{path_text}" }
            if meta_show_duration_on && show_duration_row(&item) {
                p { style: "{meta_p_style}", strong { {t("home.meta.duration")} } "{format_duration(item.duration)} " {t_args("home.meta.secondsInParens", &[("n", &format!("{:.1}", item.duration))])} }
            }
            if meta_show_size_on {
                p { style: "{meta_p_style}", strong { {t("home.meta.size")} } "{format_file_size(item.file_size)}" }
            }
            if meta_show_resolution_on {
                p { style: "{meta_p_style}", strong { {t("home.meta.resolution")} } "{item.width}×{item.height}" }
            }
            if meta_show_bitrate_on {
                p { style: "{meta_p_style}", strong { {t("home.meta.bitrate")} } "{bitrate_label(item.bitrate)}" }
            }
            if meta_show_fps_on && item.fps != 0.0 {
                p { style: "{meta_p_style}", strong { {t("home.meta.fps")} } "{item.fps} fps" }
            }
            if meta_show_times_played_on && item.times_played > 0 {
                p { style: "{meta_p_style}", strong { {t("home.meta.timesPlayed")} } "{item.times_played}" }
            }
            if meta_show_year_on {
                {
                    // Year input (Slice 9, Task 2; Angular
                    // meta.ts validateYear/preventUnwanted-
                    // Keypress/autoFillYear): click on empty
                    // fills "2000" into the input ONLY (not
                    // committed — carry-forward ruling);
                    // `. e - +` keys are prevented; Enter/
                    // blur commit via `validate_year_input`;
                    // Esc reverts to the stored value.
                    let year_index = item.index;
                    let year_stored = item.year.map(|y| y.to_string()).unwrap_or_default();
                    let year_display = editor_display(&year_wip.read(), year_index, &year_stored);
                    let mut year_click_wip = year_wip;
                    let year_click_display = year_display.clone();
                    let mut year_input_wip = year_wip;
                    let mut year_key_wip = year_wip;
                    let year_key_stored = year_stored.clone();
                    let year_key_meta = on_meta_mutate;
                    let mut year_blur_wip = year_wip;
                    let year_blur_meta = on_meta_mutate;
                    rsx! {
                        p { style: "{meta_p_style}", strong { {t("home.meta.year")} }
                            input {
                                key: "year-{year_index}",
                                "aria-label": t("home.meta.yearAria"),
                                r#type: "text",
                                placeholder: "YYYY",
                                value: "{year_display}",
                                onclick: move |e: MouseEvent| {
                                    e.stop_propagation();
                                    if year_click_display.is_empty() {
                                        year_click_wip.set(Some((year_index, "2000".to_string())));
                                    }
                                },
                                // Fix wave 2: dblclick stops here too
                                // (row wrapper open must not fire).
                                ondoubleclick: move |e: MouseEvent| e.stop_propagation(),
                                oninput: move |e: FormEvent| {
                                    year_input_wip.set(Some((year_index, e.value())));
                                },
                                onkeydown: move |e: KeyboardEvent| {
                                    if year_key_is_blocked(&e.key()) {
                                        e.prevent_default();
                                        return;
                                    }
                                    match e.key() {
                                        Key::Enter => {
                                            let current = editor_display(&year_key_wip.read(), year_index, &year_key_stored);
                                            year_key_meta.call(MetaMutation::SetYear {
                                                index: year_index,
                                                year: validate_year_input(&current),
                                            });
                                            year_key_wip.set(None);
                                        }
                                        Key::Escape => year_key_wip.set(None),
                                        _ => {}
                                    }
                                },
                                onblur: move |_| {
                                    let snapshot = year_blur_wip.read().clone();
                                    if let Some((wip_index, text)) = snapshot {
                                        if wip_index == year_index {
                                            year_blur_meta.call(MetaMutation::SetYear {
                                                index: year_index,
                                                year: validate_year_input(&text),
                                            });
                                            year_blur_wip.set(None);
                                        }
                                    }
                                },
                                style: "width: 80px; padding: 4px;",
                            }
                        }
                    }
                }
            }
            {
                // Stars widget (Slice 9, Task 2; Angular
                // meta.html star buttons 1.5..5.5): lit at
                // `stars > 1..5`; clicking the current
                // rating sends 0.5 (`star_rating_for_click`).
                let stars_index = item.index;
                let stars_current = item.stars;
                let stars_meta = on_meta_mutate;
                let stars_text = selected_stars_text.clone();
                rsx! {
                    div { style: "display: flex; align-items: center; gap: 2px; margin: 4px 0;",
                        strong { {t("home.meta.stars")} }
                        for (button_value, threshold) in [(1.5, 1.0), (2.5, 2.0), (3.5, 3.0), (4.5, 4.0), (5.5, 5.0)] {
                            {
                                let lit = star_button_lit(stars_current, threshold);
                                let glyph = if lit { "★" } else { "☆" };
                                let star_class = if lit { "star is-lit" } else { "star" };
                                let click_value = button_value;
                                let click_current = stars_current;
                                let click_index = stars_index;
                                let mutate = stars_meta;
                                // Lit/unlit colors are the --star / --text-muted
                                // tokens (contrast-checked by the token gate).
                                rsx! {
                                    button {
                                        key: "star-{click_value}",
                                        title: "{click_value}",
                                        "aria-label": t_args("home.meta.starAria", &[("value", &click_value.to_string())]),
                                        class: "icon-btn {star_class}",
                                        onclick: move |e: MouseEvent| {
                                            e.stop_propagation();
                                            mutate.call(MetaMutation::SetStars {
                                                index: click_index,
                                                stars: star_rating_for_click(click_current, click_value),
                                            });
                                        },
                                        // Fix wave 2: rapid double-clicks
                                        // on a star must not reach the row
                                        // wrapper's dblclick-open either.
                                        ondoubleclick: move |e: MouseEvent| e.stop_propagation(),
                                        "{glyph}"
                                    }
                                }
                            }
                        }
                        span { class: "meta", style: "margin-left: 4px;", "{stars_text}" }
                    }
                }
            }
            if !chips.is_empty() {
                div {
                    class: "tray",
                    style: "margin-top: 4px;",
                    strong { {t("home.meta.tags")} }
                    for chip in chips {
                        {
                            let is_manual = chip.source == TagSource::Manual;
                            let is_ai = chip.source == TagSource::Ai;
                            let chip_title = match chip.source {
                                TagSource::Manual => t("home.meta.chipTitleManual"),
                                TagSource::AutoFile | TagSource::AutoFolder => {
                                    t("home.meta.chipTitleAuto")
                                }
                                TagSource::Ai => t_args(
                                    "home.meta.chipTitleAi",
                                    &[("score", &format!("{:.2}", chip.score.unwrap_or(0.0)))],
                                ),
                            };
                            let removable = chip.removable;
                            let chip_bg = chip.color.clone();
                            let chip_fg = tag_text_color(&chip.color);
                            let chip_name = chip.name.clone();
                            let click_name = chip.name.clone();
                            let context_name = chip.name.clone();
                            let palette_name = chip.name.clone();
                            let remove_name = chip.name.clone();
                            let displayed_index = item.index;
                            let displayed_hash = item.hash.clone();
                            let chip_batch = batch_on;
                            let chip_selection = selection_indices.clone();
                            let chip_mutate = on_tag_mutate;
                            let chip_mutate_remove = on_tag_mutate;
                            let chip_autoset = on_tag_filter_autoset;
                            let mut chip_intersection = tag_intersection;
                            let mut chip_exclusion = tag_exclusion;
                            let mut context_picker = picker_tag;
                            let mut context_pos = picker_pos;
                            let mut palette_picker = picker_tag;
                            let mut palette_pos = picker_pos;
                            let chip_ai_action = on_ai_tag_action;
                            let dismiss_tag = chip.name.clone();
                            let dismiss_hash = displayed_hash.clone();
                            let promote_tag = chip.name.clone();
                            let promote_hash = displayed_hash.clone();
                            let example_tag = chip.name.clone();
                            let example_hash = displayed_hash.clone();
                            rsx! {
                                span {
                                    key: "{chip_name}",
                                    title: "{chip_title}",
                                    class: "chip-tag",
                                    // Data-driven tag colors stay inline; shape
                                    // and typography come from `.chip-tag`.
                                    style: format!("background: {chip_bg}; color: {chip_fg};"),
                                    onclick: move |e: MouseEvent| {
                                        e.stop_propagation();
                                        // AI chips have no filter gesture: the
                                        // chip's own buttons edit the sidecar.
                                        if is_ai {
                                            return;
                                        }
                                        let modifiers = e.modifiers();
                                        // Gesture precedence: batch > Alt-remove-batch >
                                        // Shift-exclusion > plain. In batch mode the
                                        // mutation targets the SELECTION indices.
                                        if chip_batch {
                                            if chip_selection.is_empty() {
                                                return;
                                            }
                                            let mutation = if modifiers.contains(Modifiers::ALT) {
                                                TagMutation::RemoveTag {
                                                    indices: chip_selection.clone(),
                                                    tag: click_name.clone(),
                                                }
                                            } else {
                                                TagMutation::AddTag {
                                                    indices: chip_selection.clone(),
                                                    tag: click_name.clone(),
                                                }
                                            };
                                            chip_mutate.call(mutation);
                                        } else if modifiers.contains(Modifiers::SHIFT) {
                                            chip_autoset.call(TagSort::Exclusion);
                                            let mut set = chip_exclusion.write();
                                            if !set.iter().any(|tag| tag == &click_name) {
                                                set.push(click_name.clone());
                                            }
                                        } else {
                                            chip_autoset.call(TagSort::Intersection);
                                            let mut set = chip_intersection.write();
                                            if !set.iter().any(|tag| tag == &click_name) {
                                                set.push(click_name.clone());
                                            }
                                        }
                                    },
                                    // Fix wave 2: chip dblclick stops at
                                    // the chip (covers the inner ×/色
                                    // buttons, whose own onclick already
                                    // stops); never the row wrapper open.
                                    ondoubleclick: move |e: MouseEvent| e.stop_propagation(),
                                    oncontextmenu: move |e: MouseEvent| {
                                        if is_manual {
                                            e.prevent_default();
                                            e.stop_propagation();
                                            context_pos.set((e.client_coordinates().x, e.client_coordinates().y));
                                            context_picker.set(Some(context_name.clone()));
                                        }
                                    },
                                    "{chip_name}"
                                    if is_ai {
                                        button {
                                            title: t("home.meta.aiDismiss"),
                                            "aria-label": t("home.meta.aiDismiss"),
                                            class: "btn btn-ghost",
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                chip_ai_action.call(AiTagAction::Dismiss {
                                                    hash: dismiss_hash.clone(),
                                                    tag: dismiss_tag.clone(),
                                                });
                                            },
                                            "×"
                                        }
                                        button {
                                            title: t("home.meta.aiPromote"),
                                            "aria-label": t("home.meta.aiPromote"),
                                            class: "btn btn-ghost",
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                chip_ai_action.call(AiTagAction::PromoteToManual {
                                                    index: displayed_index,
                                                    hash: promote_hash.clone(),
                                                    tag: promote_tag.clone(),
                                                });
                                            },
                                            {t("home.meta.aiPromoteShort")}
                                        }
                                        button {
                                            title: t("home.meta.aiExample"),
                                            "aria-label": t("home.meta.aiExample"),
                                            class: "btn btn-ghost",
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                chip_ai_action.call(AiTagAction::RegisterExample {
                                                    hash: example_hash.clone(),
                                                    tag: example_tag.clone(),
                                                });
                                            },
                                            {t("home.meta.aiExampleShort")}
                                        }
                                    }
                                    if removable {
                                        button {
                                            title: t("home.meta.removeTag"),
                                            class: "btn btn-ghost",
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                chip_mutate_remove.call(TagMutation::RemoveTag {
                                                    indices: vec![displayed_index],
                                                    tag: remove_name.clone(),
                                                });
                                            },
                                            "×"
                                        }
                                    }
                                    if is_manual {
                                        button {
                                            title: t("home.meta.changeTagColor"),
                                            class: "btn btn-ghost",
                                            onclick: move |e: MouseEvent| {
                                                e.stop_propagation();
                                                let point = e.client_coordinates();
                                                if palette_picker.read().as_deref() == Some(palette_name.as_str()) {
                                                    palette_picker.set(None);
                                                } else {
                                                    palette_pos.set((point.x, point.y));
                                                    palette_picker.set(Some(palette_name.clone()));
                                                }
                                            },
                                            {t("home.meta.color")}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if manual_tags_on {
                {
                    let input_value = tag_input_now.clone();
                    let mut input_signal = tag_input;
                    let mut input_note_signal = tag_note;
                    let key_mutate = on_tag_mutate;
                    let key_batch = batch_on;
                    let key_selection = selection_indices.clone();
                    let key_index = item.index;
                    let key_manual = item.tags.clone();
                    let mut key_input = tag_input;
                    let mut key_note = tag_note;
                    let key_suggestion = tag_suggestion.clone();
                    let note_text = tag_note_now.clone();
                    let suggestion_text = tag_suggestion.clone().unwrap_or_default();
                    let has_suggestion = tag_suggestion.is_some();
                    rsx! {
                        div {
                            style: "margin-top: 6px;",
                            div {
                                style: "display: flex; gap: 6px; align-items: center;",
                                input {
                                    r#type: "text",
                                    placeholder: t("home.meta.addTagPlaceholder"),
                                    value: "{input_value}",
                                    // Fix wave 2 (final review): clicks
                                    // into the tag input must not reach
                                    // the row wrapper — in batch mode
                                    // they toggled that row's selection
                                    // before typing; dblclicks opened
                                    // the item mid-edit.
                                    onclick: move |e: MouseEvent| e.stop_propagation(),
                                    ondoubleclick: move |e: MouseEvent| e.stop_propagation(),
                                    oninput: move |e: FormEvent| {
                                        input_signal.set(Some((key_index, e.value())));
                                        input_note_signal.set(None);
                                    },
                                    onkeydown: move |e: KeyboardEvent| {
                                        match e.key() {
                                            Key::Enter => {
                                                let typed = editor_display(&key_input.read(), key_index, "");
                                                submit_tag_input(key_mutate, &typed, key_batch, &key_selection, key_index, &key_manual, key_input, key_note);
                                            }
                                            Key::Tab => {
                                                if let Some(suggestion) = &key_suggestion {
                                                    e.prevent_default();
                                                    let suggestion = suggestion.clone();
                                                    submit_tag_input(key_mutate, &suggestion, key_batch, &key_selection, key_index, &key_manual, key_input, key_note);
                                                }
                                            }
                                            Key::Escape => {
                                                key_input.set(None);
                                                key_note.set(None);
                                            }
                                            _ => {}
                                        }
                                    },
                                    class: "field",
                                    style: "flex: 1; max-width: 200px;",
                                }
                                if has_suggestion {
                                    span { class: "meta", "{suggestion_text}" }
                                }
                            }
                            if !note_text.is_empty() {
                                div { class: "meta text-danger", "{note_text}" }
                            }
                        }
                    }
                }
            }
            if show_video_notes_on {
                {
                    // Notes textarea (Slice 9, Task 2;
                    // Angular meta saveVideoNotes): seeded
                    // from `notes`, blur commits verbatim.
                    let notes_index = item.index;
                    let notes_stored = item.notes.clone();
                    let notes_display = editor_display(&notes_wip.read(), notes_index, &notes_stored);
                    let mut notes_input_wip = notes_wip;
                    let mut notes_blur_wip = notes_wip;
                    let notes_blur_meta = on_meta_mutate;
                    rsx! {
                        div { style: "margin-top: 6px;",
                            textarea {
                                key: "notes-{notes_index}",
                                "aria-label": t("home.meta.notes"),
                                placeholder: t("home.meta.notes"),
                                value: "{notes_display}",
                                // Fix wave 2: same containment as the
                                // tag input — no wrapper select/batch
                                // toggle on click, no open on dblclick
                                // word-select inside the notes.
                                onclick: move |e: MouseEvent| e.stop_propagation(),
                                ondoubleclick: move |e: MouseEvent| e.stop_propagation(),
                                oninput: move |e: FormEvent| {
                                    notes_input_wip.set(Some((notes_index, e.value())));
                                },
                                onblur: move |_| {
                                    let snapshot = notes_blur_wip.read().clone();
                                    if let Some((wip_index, text)) = snapshot {
                                        if wip_index == notes_index {
                                            notes_blur_meta.call(MetaMutation::SetNotes {
                                                index: notes_index,
                                                notes: text,
                                            });
                                            notes_blur_wip.set(None);
                                        }
                                    }
                                },
                                style: "width: 100%; min-height: 60px; box-sizing: border-box; padding: 4px;",
                            }
                        }
                    }
                }
            }
            // Open + thumbnail-replace buttons (pane only,
            // Task 2): hidden in compact row editors — the
            // Details row's own double-click already opens
            // the item, and thumbnail-replace stays
            // pane-only (budget + single affordance).
            if !compact {
                button {
                    onclick: {
                        let idx = item.index;
                        // Play button: no thumb position (seek time 0).
                        move |_| on_open.call((idx, None))
                    },
                    style: "padding: 8px 16px; font-size: 14px;",
                    // Same on_open for both: for photos the
                    // App routes it to the photo viewer
                    // (no timesPlayed increment, no player).
                    if item.is_photo {
                        {t("home.meta.viewPhoto")}
                    } else {
                        {t("home.meta.playOpen")}
                    }
                }
                button {
                    // Thumbnail replace (Slice 9 spec Goal 6;
                    // Task 2 brief's Produces list omits the
                    // trigger, but the Task 1 plumbing exists
                    // and Task 4's GUI journey needs it): the
                    // App callback opens the async image
                    // picker and routes the pick to core
                    // `replace_thumbnail`.
                    onclick: {
                        let idx = item.index;
                        let replace_meta = on_meta_mutate;
                        move |e: MouseEvent| {
                            e.stop_propagation();
                            replace_meta.call(MetaMutation::ReplaceThumbnail { index: idx });
                        }
                    },
                    style: "margin-top: 6px; padding: 6px 12px; font-size: 12px;",
                    {t("home.meta.replaceThumbnail")}
                }
            }
        }
    }
}

/// Details-pane extended-properties editor: the selected item's
/// `key = value` rows (each removable), draft key/value inputs with an
/// add button, and a datalist of keys already used anywhere in the hub
/// sidecar. Each add/remove calls `on_set` once: `(hash, key,
/// Some(value))` stores or replaces the property, `None` removes it;
/// the App saves the sidecar once per gesture.
#[component]
pub(super) fn ExtendedPropertiesEditor(
    hash: String,
    /// The item's properties, in sidecar order.
    properties: Vec<(String, String)>,
    /// Existing keys across the hub (datalist suggestions).
    suggestions: Vec<String>,
    on_set: EventHandler<(String, String, Option<String>)>,
) -> Element {
    let mut key_draft = use_signal(String::new);
    let mut value_draft = use_signal(String::new);
    let key_now = key_draft.read().clone();
    let value_now = value_draft.read().clone();
    let add_hash = hash.clone();
    rsx! {
        div { style: "margin-top: 8px;",
            strong { {t("home.meta.extendedProperties")} }
            if properties.is_empty() {
                p { class: "meta", style: "margin: 2px 0;", {t("home.meta.noProperties")} }
            }
            for (key, value) in properties {
                {
                    let row_key = key.clone();
                    let remove_key = key.clone();
                    let remove_hash = hash.clone();
                    let remove = on_set;
                    rsx! {
                        div {
                            key: "{row_key}",
                            style: "display: flex; gap: 6px; align-items: center; margin-top: 2px;",
                            span {
                                class: "meta",
                                style: "flex: 1; min-width: 0; overflow-wrap: anywhere;",
                                "{key} = {value}"
                            }
                            button {
                                class: "btn btn-ghost",
                                title: t("home.meta.removeProperty"),
                                "aria-label": "remove {row_key}",
                                // Same containment as the meta controls:
                                // clicks never reach a surrounding handler.
                                onclick: move |e: MouseEvent| {
                                    e.stop_propagation();
                                    remove.call((remove_hash.clone(), remove_key.clone(), None));
                                },
                                "×"
                            }
                        }
                    }
                }
            }
            div { style: "display: flex; gap: 6px; align-items: center; margin-top: 4px; flex-wrap: wrap;",
                input {
                    r#type: "text",
                    placeholder: t("home.meta.keyPlaceholder"),
                    "aria-label": t("home.meta.keyAria"),
                    value: "{key_now}",
                    list: "extended-property-keys",
                    oninput: move |e: FormEvent| key_draft.set(e.value()),
                    class: "field",
                    style: "width: 110px;",
                }
                datalist { id: "extended-property-keys",
                    for suggestion in suggestions {
                        option { value: "{suggestion}" }
                    }
                }
                input {
                    r#type: "text",
                    placeholder: t("home.meta.valuePlaceholder"),
                    "aria-label": t("home.meta.valueAria"),
                    value: "{value_now}",
                    oninput: move |e: FormEvent| value_draft.set(e.value()),
                    class: "field",
                    style: "width: 140px;",
                }
                button {
                    class: "btn",
                    onclick: move |e: MouseEvent| {
                        e.stop_propagation();
                        let key = key_draft.read().trim().to_string();
                        if key.is_empty() {
                            return;
                        }
                        let value = value_draft.read().clone();
                        on_set.call((add_hash.clone(), key, Some(value)));
                        key_draft.set(String::new());
                        value_draft.set(String::new());
                    },
                    {t("common.add")}
                }
            }
        }
    }
}
