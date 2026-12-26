//! Shared toolbar-popover chrome for the home panels (duplicates,
//! smart bins, bins, series, playlists): the toggle button that
//! anchors the popover under the toolbar, and the fixed backdrop +
//! popover shell it opens into. Panels keep their own open-state and
//! anchor Signals plus all popover content; this module owns only the
//! repeated frame (toggle `(0, 0) -> None` fallback, clamped origin
//! + 24px offset, backdrop z-40, popover z-50, Esc/backdrop close).

use dioxus::prelude::*;

use super::clamped_menu_origin;

/// Toolbar toggle button of a popover panel: while open it closes
/// the panel (plus `on_close_toggle` when the panel's detail view
/// resets with it); while closed it anchors the popover at the
/// click point - keyboard activation reports `(0, 0)`, which falls
/// back to the focused button's origin - via the clamped menu
/// origin, nudged 24px down so the popover clears the button.
#[component]
pub(super) fn PopoverToggleButton(
    label: String,
    aria_label: String,
    anchor: Signal<(f64, f64)>,
    panel_open: Signal<bool>,
    /// Extra close action for the toggle-close path (panels whose
    /// detail view must reset alongside the popover); `None` just
    /// closes the panel.
    #[props(default)]
    on_close_toggle: Option<EventHandler<()>>,
    /// Inline style for the button (the duplicates panel bolds its
    /// label while open); empty leaves the button unstyled.
    #[props(default)]
    button_style: String,
    /// Stable DOM id so programmatic opens can measure the button's
    /// rect; empty leaves the button without an id.
    #[props(default)]
    id: String,
) -> Element {
    let mut panel_open = panel_open;
    let mut anchor = anchor;
    let style_attr = (!button_style.is_empty()).then(|| button_style.clone());
    let id_attr = (!id.is_empty()).then(|| id.clone());
    rsx! {
        button {
            class: "btn",
            id: id_attr,
            style: style_attr,
            "aria-label": "{aria_label}",
            onclick: move |e: MouseEvent| {
                if *panel_open.read() {
                    match on_close_toggle {
                        Some(on_close) => on_close.call(()),
                        None => panel_open.set(false),
                    }
                    return;
                }
                let point = (e.client_coordinates().x, e.client_coordinates().y);
                // Keyboard activation reports (0, 0): fall back to the
                // focused button's origin so the panel opens under it.
                let pointer = if point.0 == 0.0 && point.1 == 0.0 {
                    None
                } else {
                    Some(point)
                };
                spawn(async move {
                    let (x, y) = clamped_menu_origin(pointer).await;
                    anchor.set((x, y + 24.0));
                    panel_open.set(true);
                });
            },
            "{label}"
        }
    }
}

/// Fixed backdrop + popover frame of a toolbar panel: the backdrop
/// (z-40) and Esc on the popover (z-50, focused on open) both run
/// `on_close`; clicks inside the popover never reach the backdrop.
/// `extra_style` is appended to the shared positioned frame (leading
/// space included, e.g. the duplicates panel's width range). Panels
/// render this only while open so the children stay lazy.
#[component]
pub(super) fn PopoverShell(
    open: bool,
    anchor_x: f64,
    anchor_y: f64,
    on_close: EventHandler<()>,
    #[props(default)] extra_style: String,
    children: Element,
) -> Element {
    let mut backdrop_close = on_close;
    let mut esc_close = on_close;
    if !open {
        return rsx! {};
    }
    rsx! {
        div {
            style: "position: fixed; inset: 0; z-index: 40;",
            onclick: move |_| backdrop_close.call(()),
        }
        div {
            class: "playlist-panel popover",
            style: "position: fixed; left: {anchor_x}px; top: {anchor_y}px; z-index: 50;{extra_style}",
            tabindex: "0",
            autofocus: true,
            onclick: move |e: MouseEvent| e.stop_propagation(),
            onkeydown: move |e: KeyboardEvent| {
                let is_escape = e.key() == Key::Escape;
                if is_escape {
                    e.stop_propagation();
                    esc_close.call(());
                }
            },
            {children}
        }
    }
}
