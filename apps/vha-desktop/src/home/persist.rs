//! Shared save path for the home panels' JSON stores (bins, playlists,
//! series, smart bins): mirror the mutation into the in-memory Signal,
//! then save unless the startup load failed. Each panel keeps a thin
//! `persist_*` / `apply_*_change` wrapper that supplies its store's
//! config path + save function and its load-failed i18n key.

use dioxus::prelude::*;

use crate::i18n::t;

/// Persist one panel-file mutation: mirror it into the in-memory Signal
/// first, then run `save` unless the startup load failed (a malformed
/// file must never be overwritten). A failed save keeps the in-memory
/// state and surfaces the error in the panel note.
pub(super) fn persist_panel_file<T: Clone + 'static>(
    file: &T,
    signal: &mut Signal<T>,
    load_failed: bool,
    error_note: &mut Signal<String>,
    load_failed_key: &str,
    save: impl FnOnce(&T) -> Result<(), String>,
) {
    signal.set(file.clone());
    if load_failed {
        error_note.set(t(load_failed_key));
        return;
    }
    match save(file) {
        Ok(()) => error_note.set(String::new()),
        Err(error) => error_note.set(error),
    }
}

/// Apply `change` to a copy of the in-memory file and persist it through
/// [`persist_panel_file`] (the one save path every panel action uses).
pub(super) fn apply_panel_change<T: Clone + 'static>(
    change: impl FnOnce(&mut T),
    mut signal: Signal<T>,
    load_failed: bool,
    mut error_note: Signal<String>,
    load_failed_key: &str,
    save: impl FnOnce(&T) -> Result<(), String>,
) {
    let mut next = signal.read().clone();
    change(&mut next);
    persist_panel_file(
        &next,
        &mut signal,
        load_failed,
        &mut error_note,
        load_failed_key,
        save,
    );
}
