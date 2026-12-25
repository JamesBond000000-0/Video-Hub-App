//! Focus containment for modal dialogs.
//!
//! Render [`FocusTrap`] inside a modal element whose `id` matches the
//! selector. While the element is in the DOM, Tab / Shift+Tab cycle
//! through its focusable children and focus is restored to the element
//! that opened the modal when it leaves the DOM. The JS listener cleans
//! itself up via a MutationObserver, so no Rust drop hook is needed.

use dioxus::prelude::*;

#[component]
pub fn FocusTrap(selector: String) -> Element {
    use_effect(move || {
        let selector_json =
            serde_json::to_string(&selector).unwrap_or_else(|_| "\"\"".to_string());
        let script = format!(
            r#"
            (() => {{
                const sel = {selector_json};
                const previous = document.activeElement;
                const attach = () => {{
                    const el = document.querySelector(sel);
                    if (!el) {{
                        setTimeout(attach, 50);
                        return;
                    }}
                    if (window.__vhaFocusTrapCleanup) {{
                        try {{ window.__vhaFocusTrapCleanup(); }} catch (e) {{}}
                        window.__vhaFocusTrapCleanup = null;
                    }}
                    const focusables = () => Array.from(el.querySelectorAll(
                        'a[href],button:not([disabled]),input:not([disabled]),select:not([disabled]),textarea:not([disabled]),[tabindex]:not([tabindex="-1"])'
                    )).filter((node) => node.offsetParent !== null || node === document.activeElement);
                    const onKey = (event) => {{
                        if (event.key !== 'Tab') return;
                        const items = focusables();
                        if (items.length === 0) {{
                            event.preventDefault();
                            if (el.focus) el.focus();
                            return;
                        }}
                        const first = items[0];
                        const last = items[items.length - 1];
                        const active = document.activeElement;
                        if (event.shiftKey) {{
                            if (active === first || !el.contains(active)) {{
                                event.preventDefault();
                                last.focus();
                            }}
                        }} else if (active === last || !el.contains(active)) {{
                            event.preventDefault();
                            first.focus();
                        }}
                    }};
                    document.addEventListener('keydown', onKey, true);
                    const cleanup = () => {{
                        document.removeEventListener('keydown', onKey, true);
                        const target = previous && previous.isConnected && !el.contains(previous)
                            ? previous
                            : document.querySelector('.app');
                        if (target && target.focus) {{
                            try {{ target.focus(); }} catch (e) {{}}
                        }}
                    }};
                    window.__vhaFocusTrapCleanup = cleanup;
                    if (!el.contains(document.activeElement)) {{
                        const items = focusables();
                        if (items.length > 0) items[0].focus();
                        else if (el.focus) el.focus();
                    }}
                    const observer = new MutationObserver(() => {{
                        if (!document.body.contains(el)) {{
                            observer.disconnect();
                            if (window.__vhaFocusTrapCleanup === cleanup) {{
                                window.__vhaFocusTrapCleanup = null;
                            }}
                            cleanup();
                        }}
                    }});
                    observer.observe(document.body, {{ childList: true, subtree: true }});
                }};
                attach();
            }})();
            "#
        );
        spawn(async move {
            let mut eval = document::eval(&script);
            let _ = eval.recv::<serde_json::Value>().await;
        });
    });
    rsx! {}
}
