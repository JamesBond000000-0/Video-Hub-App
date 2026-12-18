//! Embedded UI translations (i18n slice 1: foundation + header).
//!
//! Each dictionary is a flat JSON object of dotted keys
//! (`"header.openHub": "..."`), embedded from `i18n/<code>.json`
//! at build time so no file lookup can fail at runtime. `init`
//! selects the language at startup (and again when the settings
//! screen changes it); `t` resolves a key against the selected
//! dictionary, then English, then the key itself.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

/// One embedded dictionary: dotted key -> translated text.
type Dict = HashMap<String, String>;

const JA_JSON: &str = include_str!("../i18n/ja.json");
const EN_JSON: &str = include_str!("../i18n/en.json");

/// The parsed embedded dictionaries.
struct Catalogs {
    ja: Dict,
    en: Dict,
}

impl Catalogs {
    fn embedded() -> Self {
        Self {
            ja: parse(JA_JSON),
            en: parse(EN_JSON),
        }
    }
}

/// Parse one dictionary. The JSON files are build-time assets covered
/// by tests, so a malformed file degrades to the key-echo fallback of
/// [`lookup`] instead of panicking at runtime.
fn parse(json: &str) -> Dict {
    serde_json::from_str(json).unwrap_or_default()
}

/// The dictionary for a language code: Japanese only for `ja`,
/// English for everything else (unknown codes fall back to en).
fn dictionary<'a>(catalogs: &'a Catalogs, language: &str) -> &'a Dict {
    if language == "ja" {
        &catalogs.ja
    } else {
        &catalogs.en
    }
}

/// Resolve one key: the selected language's text, then English,
/// then the key itself.
fn lookup(catalogs: &Catalogs, language: &str, key: &str) -> String {
    dictionary(catalogs, language)
        .get(key)
        .or_else(|| catalogs.en.get(key))
        .cloned()
        .unwrap_or_else(|| key.to_string())
}

static CATALOGS: OnceLock<Catalogs> = OnceLock::new();

fn catalogs() -> &'static Catalogs {
    CATALOGS.get_or_init(Catalogs::embedded)
}

static LANGUAGE: OnceLock<RwLock<String>> = OnceLock::new();

fn language_state() -> &'static RwLock<String> {
    // Before `init` the Japanese dictionary is selected: the UI's
    // existing strings are Japanese.
    LANGUAGE.get_or_init(|| RwLock::new("ja".to_string()))
}

/// Select the UI language (a settings language code). Unknown codes
/// resolve to English through [`lookup`]. Call at startup and again
/// after the language setting is saved.
pub fn init(language: &str) {
    let mut current = language_state()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *current = language.to_string();
}

/// Translated text for `key` in the selected language.
pub fn t(key: &str) -> String {
    let current = language_state()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    lookup(catalogs(), &current, key)
}

#[cfg(test)]
mod tests {
    use super::{Catalogs, Dict, lookup};

    fn dict(pairs: &[(&str, &str)]) -> Dict {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    fn test_catalogs() -> Catalogs {
        Catalogs {
            ja: dict(&[("header.openHub", "ハブを開く")]),
            en: dict(&[
                ("header.openHub", "Open hub"),
                ("header.onlyEnglish", "English only"),
            ]),
        }
    }

    #[test]
    fn ja_selects_the_japanese_dictionary() {
        assert_eq!(
            lookup(&test_catalogs(), "ja", "header.openHub"),
            "ハブを開く"
        );
    }

    #[test]
    fn en_selects_the_english_dictionary() {
        assert_eq!(lookup(&test_catalogs(), "en", "header.openHub"), "Open hub");
    }

    #[test]
    fn unknown_or_empty_language_falls_back_to_english() {
        assert_eq!(lookup(&test_catalogs(), "fr", "header.openHub"), "Open hub");
        assert_eq!(lookup(&test_catalogs(), "", "header.openHub"), "Open hub");
    }

    #[test]
    fn missing_in_selected_language_falls_back_to_english() {
        assert_eq!(
            lookup(&test_catalogs(), "ja", "header.onlyEnglish"),
            "English only"
        );
    }

    #[test]
    fn missing_everywhere_returns_the_key() {
        assert_eq!(
            lookup(&test_catalogs(), "ja", "header.noSuchKey"),
            "header.noSuchKey"
        );
    }

    #[test]
    fn embedded_dictionaries_parse_and_cover_the_header_keys() {
        let embedded = Catalogs::embedded();
        let header_keys = [
            "header.openHub",
            "header.newHub",
            "header.settings",
            "header.persons",
            "header.statistics",
        ];
        for key in header_keys {
            assert!(embedded.ja.contains_key(key), "ja.json is missing {key}");
            assert!(embedded.en.contains_key(key), "en.json is missing {key}");
        }
    }

    #[test]
    fn embedded_japanese_header_matches_the_current_ui_text() {
        let embedded = Catalogs::embedded();
        assert_eq!(lookup(&embedded, "ja", "header.openHub"), "ハブを開く");
        assert_eq!(lookup(&embedded, "ja", "header.newHub"), "新規ハブ");
        assert_eq!(lookup(&embedded, "ja", "header.settings"), "設定");
        assert_eq!(lookup(&embedded, "ja", "header.persons"), "人物");
        assert_eq!(lookup(&embedded, "ja", "header.statistics"), "統計");
    }
}
