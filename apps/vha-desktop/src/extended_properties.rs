//! Extended-properties sidecar storage: free-form `key = value` metadata
//! per media hash, kept in `<hub asset folder>/extended_properties.json`
//! so the `.vha2` hub format never changes.
//!
//! The file is one JSON object: a format `version` plus a `properties`
//! map `hash -> { key: value }`. Loading is strict (malformed JSON or
//! wrong value types are `Err`) so a caller never overwrites a file it
//! could not read; saving goes through the shared atomic
//! [`crate::json_store`] (`.bak` of the previous file, `.tmp` renamed
//! over the destination).

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::i18n::t_args;

use serde::{Deserialize, Serialize};

/// Sidecar file name inside the hub asset folder.
pub(crate) const FILE_NAME: &str = "extended_properties.json";

/// One hub's extended properties. Ordered maps (not hashed) keep the
/// editor rows and the CSV column deterministic.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtendedPropertiesFile {
    /// Sidecar format version (unknown versions are preserved as-is).
    #[serde(default = "default_version")]
    pub version: u32,
    /// `hash -> { key: value }`. Hash keys go through [`hash_key`].
    #[serde(default)]
    pub properties: BTreeMap<String, BTreeMap<String, String>>,
}

impl Default for ExtendedPropertiesFile {
    fn default() -> Self {
        Self {
            version: default_version(),
            properties: BTreeMap::new(),
        }
    }
}

fn default_version() -> u32 {
    1
}

/// File-name-safe hash key, the same rule the transcript sidecars use:
/// ASCII alphanumerics, `-` and `_` survive; every other character
/// (path separators, dots, drive colons, ...) becomes `.`, so a crafted
/// hash can never name a parent directory.
pub(crate) fn hash_key(hash: &str) -> String {
    hash.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '.'
            }
        })
        .collect()
}

/// `<asset_dir>/extended_properties.json`; `asset_dir` is the hub's
/// `vha-<hubName>` folder, resolved by the caller.
pub(crate) fn extended_properties_path(asset_dir: &Path) -> PathBuf {
    asset_dir.join(FILE_NAME)
}

/// Load one hub's sidecar. A missing file is an empty default;
/// unreadable or malformed JSON (including wrong value types) is `Err`
/// so callers can refuse to save over it.
pub(crate) fn load(asset_dir: &Path) -> Result<ExtendedPropertiesFile, String> {
    let path = extended_properties_path(asset_dir);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Ok(ExtendedPropertiesFile::default());
        }
        Err(error) => {
            return Err(t_args(
                "extendedProperties.readFailed",
                &[("file", FILE_NAME), ("error", &error.to_string())],
            ));
        }
    };
    serde_json::from_slice(&bytes).map_err(|error| {
        t_args(
            "extendedProperties.parseFailed",
            &[("file", FILE_NAME), ("error", &error.to_string())],
        )
    })
}

/// Atomically save one hub's sidecar (shared core JSON save dance;
/// the localized error text is injected here).
pub(crate) fn save(asset_dir: &Path, file: &ExtendedPropertiesFile) -> Result<(), String> {
    vha_core::json_util::save_json_store_like(
        &extended_properties_path(asset_dir),
        file,
        FILE_NAME,
        |label, error| {
            t_args(
                "jsonStore.saveFailed",
                &[("label", label), ("error", error)],
            )
        },
    )
}

impl ExtendedPropertiesFile {
    /// This item's properties (hash normalized through [`hash_key`]).
    pub(crate) fn for_hash(&self, hash: &str) -> Option<&BTreeMap<String, String>> {
        self.properties.get(&hash_key(hash))
    }

    /// Replace this item's properties; an empty map drops the entry so
    /// the sidecar never keeps empty objects.
    pub(crate) fn set_for_hash(&mut self, hash: &str, properties: BTreeMap<String, String>) {
        let key = hash_key(hash);
        if properties.is_empty() {
            self.properties.remove(&key);
        } else {
            self.properties.insert(key, properties);
        }
    }

    /// Every distinct key across all items, sorted (editor suggestions).
    pub(crate) fn all_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self
            .properties
            .values()
            .flat_map(|properties| properties.keys().cloned())
            .collect();
        keys.sort();
        keys.dedup();
        keys
    }
}

/// True when every token matches one property: a `key=value` token is
/// an AND term whose key and value parts are case-insensitive
/// substrings of one property's key and value; a token without `=` must
/// be a substring of some key or value. Empty tokens are ignored. With
/// no properties, only an empty token list passes.
pub(crate) fn filter_matches(
    props: Option<&BTreeMap<String, String>>,
    tokens: &[String],
) -> bool {
    let tokens: Vec<&str> = tokens
        .iter()
        .map(|token| token.trim())
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() {
        return true;
    }
    let Some(props) = props else {
        return false;
    };
    tokens.iter().all(|token| match token.split_once('=') {
        Some((key, value)) => {
            let key = key.to_lowercase();
            let value = value.to_lowercase();
            props.iter().any(|(prop_key, prop_value)| {
                prop_key.to_lowercase().contains(&key)
                    && prop_value.to_lowercase().contains(&value)
            })
        }
        None => {
            let token = token.to_lowercase();
            props.iter().any(|(prop_key, prop_value)| {
                prop_key.to_lowercase().contains(&token)
                    || prop_value.to_lowercase().contains(&token)
            })
        }
    })
}

/// CSV cell for one item: `key=value;` for every property in map order,
/// empty when the item has none.
pub(crate) fn csv_field(props: Option<&BTreeMap<String, String>>) -> String {
    props
        .map(|props| {
            props
                .iter()
                .map(|(key, value)| format!("{key}={value};"))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("opencode")
            .join(format!("vha-extended-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn props(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
        entries
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn save_and_load_round_trip_camel_case() {
        let dir = temp_dir("roundtrip");
        let mut file = ExtendedPropertiesFile::default();
        file.set_for_hash("abc123", props(&[("camera", "前面"), ("mood", "calm")]));
        save(&dir, &file).expect("save");

        let raw = fs::read_to_string(extended_properties_path(&dir)).expect("read raw");
        let value: serde_json::Value = serde_json::from_str(&raw).expect("parse raw");
        assert_eq!(value["version"], serde_json::json!(1));
        assert!(value.get("properties").is_some());
        assert_eq!(value["properties"]["abc123"]["mood"], serde_json::json!("calm"));

        let loaded = load(&dir).expect("load");
        assert_eq!(loaded, file);
        assert_eq!(
            loaded
                .for_hash("abc123")
                .and_then(|properties| properties.get("camera"))
                .map(String::as_str),
            Some("前面")
        );
        assert!(!dir.join(format!("{FILE_NAME}.tmp")).exists());
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn missing_sidecar_loads_default() {
        let dir = temp_dir("missing");
        assert_eq!(load(&dir), Ok(ExtendedPropertiesFile::default()));
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn broken_json_and_wrong_types_are_err() {
        let dir = temp_dir("broken");
        let path = extended_properties_path(&dir);
        for contents in [
            &b"{ not json"[..],
            &b"[1, 2, 3]"[..],
            &br#"{"version": 1, "properties": {"h": "not a map"}}"#[..],
            &br#"{"version": 1, "properties": {"h": {"k": 7}}}"#[..],
        ] {
            fs::write(&path, contents).expect("write");
            assert!(
                load(&dir).is_err(),
                "contents must be rejected: {}",
                String::from_utf8_lossy(contents)
            );
        }
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn hash_key_neutralizes_traversal_and_stays_in_the_asset_folder() {
        assert_eq!(hash_key("abc123_-"), "abc123_-");
        assert_eq!(hash_key("../../evil"), "......evil");
        assert_eq!(hash_key("..\\..\\evil"), "......evil");
        assert_eq!(hash_key("a/b"), "a.b");
        let asset_dir = Path::new("assets");
        assert_eq!(extended_properties_path(asset_dir), asset_dir.join(FILE_NAME));
        assert_eq!(extended_properties_path(asset_dir).parent(), Some(asset_dir));

        // Accessors key through hash_key, so traversal forms can only
        // ever share one flat map entry, never a parent path.
        let mut file = ExtendedPropertiesFile::default();
        file.set_for_hash("../../evil", props(&[("k", "v")]));
        assert!(file.for_hash("../../evil").is_some());
        assert!(file.for_hash("..\\..\\evil").is_some());
        assert!(file.for_hash("../..\\evil").is_some());
        assert!(!file.properties.contains_key("../../evil"));
        assert_eq!(file.properties.len(), 1);
    }

    #[test]
    fn set_for_hash_replaces_and_empty_map_drops_the_entry() {
        let mut file = ExtendedPropertiesFile::default();
        file.set_for_hash("h1", props(&[("a", "1")]));
        file.set_for_hash("h2", props(&[("b", "2")]));
        file.set_for_hash("h1", props(&[("a", "3")]));
        assert_eq!(
            file.for_hash("h1").and_then(|properties| properties.get("a")),
            Some(&"3".to_string())
        );
        file.set_for_hash("h1", BTreeMap::new());
        assert!(file.for_hash("h1").is_none());
        assert_eq!(file.properties.len(), 1);
    }

    #[test]
    fn all_keys_is_sorted_and_deduped() {
        let mut file = ExtendedPropertiesFile::default();
        file.set_for_hash("h1", props(&[("mood", "a"), ("camera", "b")]));
        file.set_for_hash("h2", props(&[("camera", "c"), ("year", "d")]));
        assert_eq!(file.all_keys(), vec!["camera", "mood", "year"]);
    }

    #[test]
    fn filter_matches_and_partial_case_insensitive() {
        let item = props(&[("Camera", "Front"), ("mood", "calm")]);
        let tokens = |raw: &[&str]| -> Vec<String> {
            raw.iter().map(|token| token.to_string()).collect()
        };

        assert!(filter_matches(Some(&item), &[]), "no tokens passes");
        assert!(filter_matches(None, &[]), "no props and no tokens passes");
        assert!(
            !filter_matches(None, &tokens(&["a=b"])),
            "no props never matches a token"
        );
        assert!(filter_matches(Some(&item), &tokens(&["camera=front"])));
        assert!(filter_matches(Some(&item), &tokens(&["CAM=fro", "mood=cal"])));
        assert!(!filter_matches(Some(&item), &tokens(&["camera=back"])));
        assert!(!filter_matches(
            Some(&item),
            &tokens(&["camera=front", "mood=loud"])
        ));
        // Bare tokens match a key or a value; empty tokens are ignored.
        assert!(filter_matches(Some(&item), &tokens(&["cam"])));
        assert!(filter_matches(Some(&item), &tokens(&["calm"])));
        assert!(filter_matches(Some(&item), &tokens(&[""])));
    }

    #[test]
    fn csv_field_joins_key_value_pairs() {
        assert_eq!(csv_field(None), "");
        assert_eq!(csv_field(Some(&BTreeMap::new())), "");
        assert_eq!(
            csv_field(Some(&props(&[("camera", "front"), ("mood", "calm")]))),
            "camera=front;mood=calm;"
        );
    }
}
