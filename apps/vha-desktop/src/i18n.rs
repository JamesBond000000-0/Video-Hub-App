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

/// `lang` attribute for the root element. Only ja and en dictionaries
/// exist, so every other code is announced as English (the same
/// fallback [`lookup`] applies), never left as Japanese (WCAG 3.1.1).
pub fn html_lang(language: &str) -> &'static str {
    if language == "ja" {
        "ja"
    } else {
        "en"
    }
}

/// Translated text for `key` in the selected language.
pub fn t(key: &str) -> String {
    let current = language_state()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    lookup(catalogs(), &current, key)
}

/// Translated text for `key` with `{name}` placeholders replaced by
/// the given values. Lets a translation put the value anywhere
/// (`"1本あたり {n}"` vs `"{n} per video"`).
pub fn t_args(key: &str, args: &[(&str, &str)]) -> String {
    substitute(t(key), args)
}

fn substitute(mut text: String, args: &[(&str, &str)]) -> String {
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{Catalogs, Dict, html_lang, lookup, substitute};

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
    fn substitute_replaces_named_placeholders() {
        let text = "1本あたり {n} / {missing}".to_string();
        assert_eq!(
            substitute(text, &[("n", "5")]),
            "1本あたり 5 / {missing}"
        );
        assert_eq!(substitute("{a}{a}".to_string(), &[("a", "x")]), "xx");
    }

    #[test]
    fn html_lang_follows_the_two_shipped_dictionaries() {
        // ja is the only non-English dictionary, so every other code
        // (including the ones lookup falls back to English) says en.
        assert_eq!(html_lang("ja"), "ja");
        assert_eq!(html_lang("en"), "en");
        assert_eq!(html_lang("de"), "en");
        assert_eq!(html_lang(""), "en");
    }

    #[test]
    fn embedded_dictionaries_parse_and_cover_the_header_keys() {
        let embedded = Catalogs::embedded();
        let required_keys = [
            "header.openHub",
            "header.newHub",
            "header.settings",
            "header.persons",
            "header.statistics",
            "header.playlists",
            "home.playlists.openInPopover",
            "home.playlists.selectHint",
        ];
        for key in required_keys {
            assert!(embedded.ja.contains_key(key), "ja.json is missing {key}");
            assert!(embedded.en.contains_key(key), "en.json is missing {key}");
        }
    }

    #[test]
    fn embedded_dictionaries_have_the_same_keys() {
        let embedded = Catalogs::embedded();
        let mut ja: Vec<&str> = embedded.ja.keys().map(String::as_str).collect();
        let mut en: Vec<&str> = embedded.en.keys().map(String::as_str).collect();
        ja.sort_unstable();
        en.sort_unstable();
        assert_eq!(ja, en);
    }

    #[test]
    fn every_supported_language_has_a_display_name() {
        let embedded = Catalogs::embedded();
        for code in crate::settings::LANGUAGES {
            let key = format!("settings.languageName.{code}");
            assert!(embedded.ja.contains_key(&key), "ja.json is missing {key}");
            assert!(embedded.en.contains_key(&key), "en.json is missing {key}");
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
        assert_eq!(lookup(&embedded, "ja", "header.playlists"), "プレイリスト");
    }

    #[test]
    fn embedded_english_header_matches_the_current_ui_text() {
        let embedded = Catalogs::embedded();
        assert_eq!(lookup(&embedded, "en", "header.playlists"), "Playlists");
    }
}
