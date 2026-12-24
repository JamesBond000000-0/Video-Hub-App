//! Tag filter row: one filter kind with chips and a typed token input.

use dioxus::prelude::*;

use crate::i18n::{t, t_args};

use super::{add_filter_token, pop_last_filter_token};

/// One tag-filter kind row (Phase 3 Slice 3, Task 4): the kind
/// label, the active filter chips (one `×` per token + a clear-all
/// button, shown only while the set is non-empty), and — only
/// while the kind's settings toggle is on — a typed input (local
/// Signal per row): Enter adds the trimmed, deduped token,
/// Backspace on an empty draft pops the last token, Esc clears the
/// draft. The chips row is driven by the App-owned set Signal
/// passed in (union/intersection/exclusion).
#[component]
pub(super) fn TagFilterRow(
    label: String,
    input_id: &'static str,
    placeholder: String,
    set: Signal<Vec<String>>,
    toggle_on: bool,
    /// App-owned registry of mounted search inputs, keyed by input id.
    /// Each row inserts its input's handle on mount; HomeView's
    /// one-shot focus effect (shortcut `focusOnFile`/`focusOnMagic`/
    /// `fuzzySearch`) looks the requested id up here.
    mounted_inputs: Signal<std::collections::HashMap<&'static str, std::rc::Rc<MountedData>>>,
    /// When true, Enter splits the draft on whitespace and adds each
    /// piece as its own token (transcript search: whitespace-separated
    /// AND terms). Tag rows keep the whole draft so tags with spaces
    /// stay intact.
    #[props(default)]
    split_whitespace: bool,
) -> Element {
    let set = set;
    let draft = use_signal(String::new);
    let tokens = set.read().clone();
    let draft_now = draft.read().clone();
    let visible = !tokens.is_empty() || toggle_on;
    rsx! {
        div {
            style: if visible {
                "display: flex; gap: 6px; align-items: center; margin-bottom: 4px; flex-wrap: wrap;"
            } else {
                "display: none;"
            },
            if visible {
                span { style: "font-weight: bold; font-size: 12px;", "{label}" }
            }
            if !tokens.is_empty() {
                for token in tokens {
                    {
                        let token_name = token.clone();
                        let remove_aria =
                            t_args("home.filters.removeToken", &[("token", &token_name)]);
                        let mut remove_set = set;
                        rsx! {
                            span {
                                key: "{token_name}",
                                class: "filter-chip",
                                "{token_name}"
                                button {
                                    title: {t("home.filters.remove")},
                                    "aria-label": "{remove_aria}",
                                    class: "btn",
                                    onclick: move |_| {
                                        remove_set.write().retain(|existing| existing != &token_name);
                                    },
                                    "×"
                                }
                            }
                        }
                    }
                }
                {
                    let mut clear_set = set;
                    let clear_aria = t_args("home.filters.clearAllAria", &[("label", &label)]);
                    rsx! {
                        button {
                            title: {t("home.filters.clearAll")},
                            "aria-label": "{clear_aria}",
                            class: "btn",
                            onclick: move |_| clear_set.set(Vec::new()),
                            {t("home.filters.clear")}
                        }
                    }
                }
            }
            if toggle_on {
                {
                    let mut input_draft = draft;
                    let mut enter_set = set;
                    let mut enter_draft = draft;
                    let mut mounted_input = mounted_inputs;
                    rsx! {
                        input {
                            id: "{input_id}",
                            // Name it by the row's visible label, not the
                            // internal id (WCAG 4.1.2 / 3.3.2).
                            "aria-label": "{label}",
                            r#type: "text",
                            placeholder: "{placeholder}",
                            onmounted: move |e: MountedEvent| {
                                mounted_input.write().insert(input_id, e.data());
                            },
                            value: "{draft_now}",
                            oninput: move |e: FormEvent| input_draft.set(e.value()),
                            onkeydown: move |e: KeyboardEvent| {
                                match e.key() {
                                    Key::Enter => {
                                        let raw = enter_draft.read().clone();
                                        let mut guard = enter_set.write();
                                        let added = if split_whitespace {
                                            // Every piece attempted (no short-circuit,
                                            // so later pieces still add after a
                                            // duplicate).
                                            raw.split_whitespace().fold(false, |any, piece| {
                                                add_filter_token(&mut guard, piece) || any
                                            })
                                        } else {
                                            add_filter_token(&mut guard, &raw)
                                        };
                                        if added {
                                            drop(guard);
                                            enter_draft.set(String::new());
                                        }
                                    }
                                    Key::Backspace => {
                                        if enter_draft.read().is_empty() {
                                            let mut guard = enter_set.write();
                                            pop_last_filter_token(&mut guard);
                                        }
                                    }
                                    Key::Escape => enter_draft.set(String::new()),
                                    _ => {}
                                }
                            },
                            class: "field search-input",
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wraps `TagFilterRow` in a real component scope: its props are
    /// Signals, and `Signal::new` panics outside a Dioxus runtime, so
    /// the signals must come from `use_signal` during a render.
    #[component]
    fn Harness(tokens: Vec<String>, toggle_on: bool) -> Element {
        let set = use_signal(|| tokens);
        let mounted_inputs = use_signal(
            std::collections::HashMap::<&'static str, std::rc::Rc<MountedData>>::new,
        );
        rsx! {
            TagFilterRow {
                label: "tags".to_string(),
                input_id: "tag-filter",
                placeholder: "filter tags".to_string(),
                set,
                toggle_on,
                mounted_inputs,
            }
        }
    }

    // First UI test in the desktop app: dioxus-ssr renders rsx to an
    // HTML string, so component output can be asserted without a window.
    #[test]
    fn tag_filter_row_renders_chips_and_input_only_when_relevant() {
        // Nothing active and the toggle off: the whole row is hidden.
        let hidden = dioxus_ssr::render_element(rsx! {
            Harness { tokens: vec![], toggle_on: false }
        });
        assert!(hidden.contains("display: none"), "{hidden}");

        // One active token: the chip and both aria-labelled buttons render.
        let chips = dioxus_ssr::render_element(rsx! {
            Harness { tokens: vec!["music".to_string()], toggle_on: false }
        });
        assert!(!chips.contains("display: none"), "{chips}");
        assert!(chips.contains("music"), "{chips}");
        assert!(
            chips.contains(&format!(
                r#"aria-label="{}""#,
                t_args("home.filters.removeToken", &[("token", "music")])
            )),
            "{chips}"
        );
        assert!(
            chips.contains(&format!(
                r#"aria-label="{}""#,
                t_args("home.filters.clearAllAria", &[("label", "tags")])
            )),
            "{chips}"
        );

        // Toggle on: the typed input appears with its placeholder, named by
        // the visible label (not the internal id).
        let input = dioxus_ssr::render_element(rsx! {
            Harness { tokens: vec![], toggle_on: true }
        });
        assert!(input.contains(r#"id="tag-filter""#), "{input}");
        assert!(input.contains(r#"placeholder="filter tags""#), "{input}");
        assert!(input.contains(r#"aria-label="tags""#), "{input}");
    }
}
