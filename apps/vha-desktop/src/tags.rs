//! Desktop re-export shim for the core tags module
//! (`vha_core::tags`, moved here in Task 18): pure chip derivation,
//! filter predicates, and JSON hub mutations. All semantics and
//! their tests live in core; this shim keeps every existing
//! `crate::tags::…` call site unchanged.
//!
//! The original module had no `load_*`/`save_*` store functions, no
//! i18n-coupled helpers, and no `json_store` use (verified in
//! Task 18): persistence stays with the caller (the App saves the
//! mutated hub object once per gesture), so nothing here needed
//! desktop-side retention.

pub(crate) use vha_core::tags::{
    TagChip, TagMutation, TagSort, TagSource, add_manual_tag, auto_file_tokens, auto_folder_tokens,
    display_tags, item_matches_tag_filters, manual_tag_suggestion, remove_manual_tag,
    set_tag_color, tag_text_color,
};
