//! Keyboard shortcuts storage/mapping (Phase 3 Slice 6, Task 1):
//! the defaults table, read/write semantics over the plain
//! `settings["shortcuts"]` object, and the pure dispatch-resolution
//! decision. No UI or key wiring lives here (later tasks).
//!
//! Read/write parity with Angular `shortcuts.service.ts`: a present
//! `shortcuts` object is the whole map (missing action = unbound,
//! removals stick) with `"0" -> "clearAllFilters"` forced when `"0"`
//! is absent; only an absent/non-object `shortcuts` falls back to
//! the defaults. Writes reject anything but one `[0-9a-z]` char
//! (no normalization, so `D` never matches) and always reject
//! `q`/`w`. Persistence (save-on-change) is the caller's job.

use std::collections::HashMap;

use serde_json::{Map, Value};

/// Default `key -> action` table, verbatim from Angular
/// `shortcuts.service.ts:36-62` (25 entries; `q`/`w` permanently
/// bound to `quit`).
#[allow(dead_code)]
pub(crate) const DEFAULT_SHORTCUTS: &[(&str, &str)] = &[
    ("1", "showThumbnails"),
    ("2", "showFilmstrip"),
    ("3", "showFullView"),
    ("4", "showDetails"),
    ("5", "showDetails2"),
    ("6", "showFiles"),
    ("7", "showClips"),
    ("b", "hideSidebar"),
    ("d", "darkMode"),
    ("f", "focusOnFile"),
    ("g", "focusOnMagic"),
    ("i", "showMoreInfo"),
    ("k", "toggleMinimalMode"),
    ("l", "compactView"),
    ("n", "startWizard"),
    ("o", "toggleSettings"),
    ("q", "quit"),
    ("r", "fuzzySearch"),
    ("s", "shuffleGalleryNow"),
    ("t", "showAutoTags"),
    ("w", "quit"),
    ("x", "makeLarger"),
    ("y", "showTagTray"),
    ("z", "makeSmaller"),
    ("0", "clearAllFilters"),
];

/// Editable actions in the Settings editor's fixed display order
/// (Angular `shortcuts.component.ts:29-61`; 23 entries). `quit` is
/// excluded — the editor renders it as two disabled rows (`w`/`q`).
#[allow(dead_code)]
pub(crate) const ACTION_DISPLAY_ORDER: &[&str] = &[
    "showThumbnails",
    "showFilmstrip",
    "showFullView",
    "showDetails",
    "showDetails2",
    "showFiles",
    "showClips",
    "focusOnFile",
    "focusOnMagic",
    "fuzzySearch",
    "makeSmaller",
    "makeLarger",
    "shuffleGalleryNow",
    "toggleSettings",
    "hideSidebar",
    "clearAllFilters",
    "showTagTray",
    "showAutoTags",
    "showMoreInfo",
    "compactView",
    "toggleMinimalMode",
    "darkMode",
    "startWizard",
];

/// Exactly one `[0-9a-z]` char (Angular's `[0-9a-z]` gate, tightened
/// to a single char per the brief; no case normalization).
fn is_valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    matches!(
        (chars.next(), chars.next()),
        (Some(c), None) if c.is_ascii_lowercase() || c.is_ascii_digit()
    )
}

/// The effective `key -> action` map for `settings`.
///
/// When `settings["shortcuts"]` is an object it is the whole map:
/// only its string→string entries are used as-is, then `"0"` is
/// forced to `"clearAllFilters"` when absent (Angular
/// `shortcuts.service.ts:108-114`; a non-string `"0"` value counts
/// as absent). Otherwise (absent or non-object) the defaults apply.
#[allow(dead_code)]
pub(crate) fn shortcuts_map(settings: &Value) -> std::collections::HashMap<String, String> {
    match settings.get("shortcuts").and_then(Value::as_object) {
        Some(object) => {
            let mut map: HashMap<String, String> = object
                .iter()
                .filter_map(|(key, value)| {
                    value
                        .as_str()
                        .map(|action| (key.clone(), action.to_string()))
                })
                .collect();
            map.entry("0".to_string())
                .or_insert_with(|| "clearAllFilters".to_string());
            map
        }
        None => DEFAULT_SHORTCUTS
            .iter()
            .map(|(key, action)| (key.to_string(), action.to_string()))
            .collect(),
    }
}

/// Apply one key binding to the plain `settings["shortcuts"]`
/// object (Angular `setNewKeyBinding`, `shortcuts.service.ts:121-140`).
///
/// Rejects (returns `false`, no mutation) unless `key` is exactly
/// one `[0-9a-z]` char other than `q`/`w`. On success any existing
/// entries for `action` are removed and `key -> action` inserted
/// (overwriting — stealing — `key`'s previous action, if any); when
/// `key` was already bound to `action` the net effect is removal.
/// When `shortcuts` is absent/non-object the defaults are first
/// materialized into the object so the editor's first edit persists
/// the full effective map; a present object is edited in place (no
/// defaults fill, no forced `"0"` persisted). A non-object
/// `settings` root is replaced with an empty object first
/// (the `settings.rs` `ensure_child_object` precedent). Returns
/// `true` iff the settings value changed.
#[allow(dead_code)]
pub(crate) fn set_key_binding(settings: &mut Value, key: &str, action: &str) -> bool {
    if !is_valid_key(key) || key == "q" || key == "w" {
        return false;
    }
    let before = settings.clone();
    if !settings.is_object() {
        *settings = Value::Object(Map::new());
    }
    let present = settings.get("shortcuts").is_some_and(Value::is_object);
    if !present {
        let mut defaults = Map::new();
        for (default_key, default_action) in DEFAULT_SHORTCUTS {
            defaults.insert(
                default_key.to_string(),
                Value::String(default_action.to_string()),
            );
        }
        if let Some(root) = settings.as_object_mut() {
            root.insert("shortcuts".to_string(), Value::Object(defaults));
        }
    }
    let shortcuts = settings
        .get_mut("shortcuts")
        .and_then(Value::as_object_mut)
        .expect("shortcuts object ensured above");
    let was_same = shortcuts.get(key).and_then(Value::as_str) == Some(action);
    // Remove every existing entry for `action` (normally its one old
    // key; all duplicates in a hand-edited object). The insert below
    // overwrites `key`'s previous action — the steal.
    let old_keys: Vec<String> = shortcuts
        .iter()
        .filter(|(_, value)| value.as_str() == Some(action))
        .map(|(old_key, _)| old_key.clone())
        .collect();
    for old_key in old_keys {
        shortcuts.remove(&old_key);
    }
    if !was_same {
        shortcuts.insert(key.to_string(), Value::String(action.to_string()));
    }
    *settings != before
}

/// Resolve one keypress to a shortcut action name: `Some(action)`
/// only when Ctrl/Meta is held (`ctrl_or_meta`), the event is not
/// IME-composing, and `key_char` is exactly one `[0-9a-z]` char
/// (uppercase never matches — no normalization); the result is
/// `map.get(key_char)` verbatim (no defaults fallback here).
#[allow(dead_code)]
pub(crate) fn resolve_shortcut(
    key_char: &str,
    ctrl_or_meta: bool,
    composing: bool,
    map: &HashMap<String, String>,
) -> Option<String> {
    if !ctrl_or_meta || composing || !is_valid_key(key_char) {
        return None;
    }
    map.get(key_char).cloned()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use serde_json::{json, Value};

    use super::{
        resolve_shortcut, set_key_binding, shortcuts_map, ACTION_DISPLAY_ORDER, DEFAULT_SHORTCUTS,
    };

    fn defaults_map() -> HashMap<String, String> {
        DEFAULT_SHORTCUTS
            .iter()
            .map(|(key, action)| (key.to_string(), action.to_string()))
            .collect()
    }

    #[test]
    fn defaults_exact_table() {
        let expected: &[(&str, &str)] = &[
            ("1", "showThumbnails"),
            ("2", "showFilmstrip"),
            ("3", "showFullView"),
            ("4", "showDetails"),
            ("5", "showDetails2"),
            ("6", "showFiles"),
            ("7", "showClips"),
            ("b", "hideSidebar"),
            ("d", "darkMode"),
            ("f", "focusOnFile"),
            ("g", "focusOnMagic"),
            ("i", "showMoreInfo"),
            ("k", "toggleMinimalMode"),
            ("l", "compactView"),
            ("n", "startWizard"),
            ("o", "toggleSettings"),
            ("q", "quit"),
            ("r", "fuzzySearch"),
            ("s", "shuffleGalleryNow"),
            ("t", "showAutoTags"),
            ("w", "quit"),
            ("x", "makeLarger"),
            ("y", "showTagTray"),
            ("z", "makeSmaller"),
            ("0", "clearAllFilters"),
        ];
        assert_eq!(DEFAULT_SHORTCUTS.len(), 25);
        assert_eq!(DEFAULT_SHORTCUTS, expected);
        // Spot-checks called out by the brief.
        let map = defaults_map();
        assert_eq!(map.len(), 25);
        assert_eq!(map.get("q").map(String::as_str), Some("quit"));
        assert_eq!(map.get("w").map(String::as_str), Some("quit"));
        assert_eq!(map.get("0").map(String::as_str), Some("clearAllFilters"));
        assert_eq!(map.get("1").map(String::as_str), Some("showThumbnails"));
        assert_eq!(map.get("d").map(String::as_str), Some("darkMode"));
        // Every key is a single `[0-9a-z]` char and keys are unique.
        for (key, _) in DEFAULT_SHORTCUTS {
            let mut chars = key.chars();
            let only = chars.next().expect("non-empty key");
            assert!(chars.next().is_none(), "key {key:?} is not one char");
            assert!(
                only.is_ascii_lowercase() || only.is_ascii_digit(),
                "key {key:?} is not [0-9a-z]"
            );
        }
    }

    #[test]
    fn display_order_exact_and_excludes_quit() {
        let expected: &[&str] = &[
            "showThumbnails",
            "showFilmstrip",
            "showFullView",
            "showDetails",
            "showDetails2",
            "showFiles",
            "showClips",
            "focusOnFile",
            "focusOnMagic",
            "fuzzySearch",
            "makeSmaller",
            "makeLarger",
            "shuffleGalleryNow",
            "toggleSettings",
            "hideSidebar",
            "clearAllFilters",
            "showTagTray",
            "showAutoTags",
            "showMoreInfo",
            "compactView",
            "toggleMinimalMode",
            "darkMode",
            "startWizard",
        ];
        assert_eq!(ACTION_DISPLAY_ORDER.len(), 23);
        assert_eq!(ACTION_DISPLAY_ORDER, expected);
        assert!(!ACTION_DISPLAY_ORDER.contains(&"quit"));
        // Every displayed action has a default key.
        let defaults = defaults_map();
        for action in ACTION_DISPLAY_ORDER {
            assert!(
                defaults.values().any(|bound| bound == action),
                "{action} has no default binding"
            );
        }
    }

    #[test]
    fn absent_shortcuts_reads_defaults() {
        assert_eq!(shortcuts_map(&json!({})), defaults_map());
        assert_eq!(shortcuts_map(&json!({ "other": 1 })), defaults_map());
    }

    #[test]
    fn non_object_shortcuts_reads_defaults() {
        for settings in [
            json!({ "shortcuts": "bogus" }),
            json!({ "shortcuts": 42 }),
            json!({ "shortcuts": [1, 2] }),
            json!({ "shortcuts": null }),
            json!({ "shortcuts": true }),
            json!([]),
            Value::Null,
        ] {
            assert_eq!(shortcuts_map(&settings), defaults_map(), "{settings}");
        }
    }

    #[test]
    fn present_partial_reads_as_is_plus_forced_zero() {
        let map = shortcuts_map(&json!({ "shortcuts": { "d": "darkMode" } }));
        assert_eq!(map.len(), 2);
        assert_eq!(map.get("d").map(String::as_str), Some("darkMode"));
        assert_eq!(map.get("0").map(String::as_str), Some("clearAllFilters"));
        // Missing actions are unbound (removals stick; no defaults fill).
        assert!(!map.contains_key("1"));
        assert!(!map.contains_key("q"));
        assert!(!map.values().any(|action| action == "showThumbnails"));
    }

    #[test]
    fn present_empty_object_reads_only_forced_zero() {
        let map = shortcuts_map(&json!({ "shortcuts": {} }));
        assert_eq!(map.len(), 1);
        assert_eq!(map.get("0").map(String::as_str), Some("clearAllFilters"));
    }

    #[test]
    fn present_zero_with_other_action_is_not_forced() {
        let map = shortcuts_map(&json!({
            "shortcuts": { "0": "showFiles", "d": "darkMode" }
        }));
        assert_eq!(map.len(), 2);
        assert_eq!(map.get("0").map(String::as_str), Some("showFiles"));
    }

    #[test]
    fn present_non_string_entries_are_filtered() {
        let map = shortcuts_map(&json!({
            "shortcuts": { "d": 123, "e": "darkMode", "0": true, "x": null }
        }));
        assert_eq!(map.len(), 2);
        assert!(!map.contains_key("d"));
        assert!(!map.contains_key("x"));
        assert_eq!(map.get("e").map(String::as_str), Some("darkMode"));
        // "0" was present but non-string, so it counts as absent: forced.
        assert_eq!(map.get("0").map(String::as_str), Some("clearAllFilters"));
    }

    #[test]
    fn set_rejects_q_w_and_invalid_keys_without_change() {
        for key in ["q", "w", "D", "!", "", "dd", " ", "é", "-", "Q", "\t"] {
            let mut settings = json!({ "shortcuts": { "d": "darkMode" } });
            let before = settings.clone();
            assert!(!set_key_binding(&mut settings, key, "darkMode"), "{key:?}");
            assert_eq!(settings, before, "{key:?}");
        }
        // Rejection on absent shortcuts must not materialize anything.
        let mut settings = json!({});
        assert!(!set_key_binding(&mut settings, "q", "darkMode"));
        assert_eq!(settings, json!({}));
        assert!(!set_key_binding(&mut settings, "D", "darkMode"));
        assert_eq!(settings, json!({}));
    }

    #[test]
    fn set_steals_key_and_removes_old_action_key() {
        let mut settings = json!({
            "shortcuts": { "d": "darkMode", "1": "showThumbnails", "x": "makeLarger" }
        });
        assert!(set_key_binding(&mut settings, "1", "darkMode"));
        assert_eq!(
            settings["shortcuts"],
            json!({ "1": "darkMode", "x": "makeLarger" })
        );
    }

    #[test]
    fn set_same_key_removes_binding() {
        let mut settings = json!({
            "shortcuts": { "d": "darkMode", "1": "showThumbnails" }
        });
        assert!(set_key_binding(&mut settings, "d", "darkMode"));
        // Present object is edited in place: no forced "0" is persisted.
        assert_eq!(settings["shortcuts"], json!({ "1": "showThumbnails" }));
    }

    #[test]
    fn set_rebind_moves_action_and_frees_old_key() {
        let mut settings = json!({ "shortcuts": { "d": "darkMode" } });
        assert!(set_key_binding(&mut settings, "e", "darkMode"));
        assert_eq!(settings["shortcuts"], json!({ "e": "darkMode" }));
    }

    #[test]
    fn set_removes_all_entries_for_action() {
        // Hand-edited duplicates: the action ends up bound exactly once.
        let mut settings = json!({
            "shortcuts": { "d": "darkMode", "e": "darkMode", "1": "showThumbnails" }
        });
        assert!(set_key_binding(&mut settings, "x", "darkMode"));
        assert_eq!(
            settings["shortcuts"],
            json!({ "1": "showThumbnails", "x": "darkMode" })
        );
    }

    #[test]
    fn set_new_binding_preserves_siblings() {
        let mut settings = json!({
            "other": true,
            "shortcuts": { "d": "darkMode" }
        });
        assert!(set_key_binding(&mut settings, "e", "showFiles"));
        assert_eq!(settings["other"], json!(true));
        assert_eq!(
            settings["shortcuts"],
            json!({ "d": "darkMode", "e": "showFiles" })
        );
    }

    #[test]
    fn set_absent_materializes_defaults_then_applies() {
        let mut settings = json!({ "keep": true });
        assert!(set_key_binding(&mut settings, "e", "darkMode"));
        assert_eq!(settings["keep"], json!(true));
        let mut expected = defaults_map();
        expected.remove("d");
        expected.insert("e".to_string(), "darkMode".to_string());
        assert_eq!(shortcuts_map(&settings), expected);
        assert_eq!(settings["shortcuts"]["q"], json!("quit"));
        assert_eq!(settings["shortcuts"]["w"], json!("quit"));
        assert_eq!(settings["shortcuts"]["0"], json!("clearAllFilters"));
        assert_eq!(settings["shortcuts"]["1"], json!("showThumbnails"));
    }

    #[test]
    fn set_absent_same_key_as_default_removes_from_materialized() {
        let mut settings = json!({});
        assert!(set_key_binding(&mut settings, "d", "darkMode"));
        let mut expected = defaults_map();
        expected.remove("d");
        assert_eq!(shortcuts_map(&settings), expected);
        assert_eq!(settings["shortcuts"].as_object().map(|o| o.len()), Some(24));
    }

    #[test]
    fn set_non_object_shortcuts_materializes_defaults() {
        let mut settings = json!({ "shortcuts": "bogus", "keep": 1 });
        assert!(set_key_binding(&mut settings, "e", "darkMode"));
        assert_eq!(settings["keep"], json!(1));
        let mut expected = defaults_map();
        expected.remove("d");
        expected.insert("e".to_string(), "darkMode".to_string());
        assert_eq!(shortcuts_map(&settings), expected);
    }

    #[test]
    fn set_non_object_root_becomes_object_with_materialized_defaults() {
        let mut settings = Value::Null;
        assert!(set_key_binding(&mut settings, "e", "darkMode"));
        assert_eq!(settings["shortcuts"]["e"], json!("darkMode"));
        assert_eq!(settings["shortcuts"]["q"], json!("quit"));
        assert_eq!(settings["shortcuts"].as_object().map(|o| o.len()), Some(25));
    }

    #[test]
    fn resolve_hit_and_miss() {
        let map = defaults_map();
        assert_eq!(
            resolve_shortcut("d", true, false, &map),
            Some("darkMode".to_string())
        );
        assert_eq!(
            resolve_shortcut("0", true, false, &map),
            Some("clearAllFilters".to_string())
        );
        assert_eq!(
            resolve_shortcut("q", true, false, &map),
            Some("quit".to_string())
        );
        // "e" is unbound in the defaults.
        assert_eq!(resolve_shortcut("e", true, false, &map), None);
        // Resolution consults only the given map (no defaults fallback).
        let custom: HashMap<String, String> =
            HashMap::from([("e".to_string(), "darkMode".to_string())]);
        assert_eq!(
            resolve_shortcut("e", true, false, &custom),
            Some("darkMode".to_string())
        );
        assert_eq!(resolve_shortcut("d", true, false, &custom), None);
        assert_eq!(resolve_shortcut("0", true, false, &custom), None);
    }

    #[test]
    fn resolve_guards_no_modifier_composing_and_bad_keys() {
        let map = defaults_map();
        assert_eq!(resolve_shortcut("d", false, false, &map), None);
        assert_eq!(resolve_shortcut("d", true, true, &map), None);
        assert_eq!(resolve_shortcut("d", false, true, &map), None);
        for key in ["D", "Q", "", "dd", "!", " ", "é", "-"] {
            assert_eq!(resolve_shortcut(key, true, false, &map), None, "{key:?}");
        }
    }
}
