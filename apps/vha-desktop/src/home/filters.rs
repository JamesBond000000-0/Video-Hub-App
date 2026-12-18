//! Tag filter row: one filter kind with chips and a typed token input.

use dioxus::prelude::*;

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
    label: &'static str,
    input_id: &'static str,
    placeholder: &'static str,
    clear_aria: &'static str,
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
                        let remove_aria = format!("remove {token_name}");
                        let mut remove_set = set;
                        rsx! {
                            span {
                                key: "{token_name}",
                                class: "filter-chip",
                                "{token_name}"
                                button {
                                    title: "フィルターを削除",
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
                    rsx! {
                        button {
                            title: "このフィルターをすべてクリア",
                            "aria-label": "{clear_aria}",
                            class: "btn",
                            onclick: move |_| clear_set.set(Vec::new()),
                            "クリア"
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
                            "aria-label": "{input_id}",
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
