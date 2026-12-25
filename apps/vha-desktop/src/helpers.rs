//! Pure helpers shared across desktop modules: de-duplicated display
//! names, string fields of JSON values, hub-image tag names and the
//! Random-sort time-nanos seed. Owner modules keep thin wrappers
//! (their own default name or local alias), so call sites stay
//! unchanged.

use serde_json::Value;

/// A trimmed, non-empty name that does not collide with `existing`:
/// blank input becomes `default_name`, duplicates get a " (2)"
/// suffix (then " (3)", ...).
pub(crate) fn unique_name_with_default(
    wanted: &str,
    default_name: &str,
    existing: &[&str],
) -> String {
    let trimmed = wanted.trim();
    let base = if trimmed.is_empty() {
        default_name
    } else {
        trimmed
    };
    if !existing.contains(&base) {
        return base.to_string();
    }
    let mut number = 2;
    loop {
        let candidate = format!("{base} ({number})");
        if !existing.contains(&candidate.as_str()) {
            return candidate;
        }
        number += 1;
    }
}

/// A string field of a JSON value, empty when missing or of another
/// type.
pub(crate) fn string_field(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// Tag names of a hub image: plain strings as-is, objects by their
/// `name` (or `tag`) field. Other entries are skipped; a value
/// without a `tags` array yields an empty list. Callers join or
/// iterate as their format needs (CSV joins with `|`, NFO emits one
/// element per name).
pub(crate) fn tag_names(image: &Value) -> Vec<String> {
    let Some(tags) = image.get("tags").and_then(Value::as_array) else {
        return Vec::new();
    };
    tags.iter()
        .filter_map(|tag| match tag {
            Value::String(text) => Some(text.clone()),
            Value::Object(object) => object
                .get("name")
                .or_else(|| object.get("tag"))
                .and_then(Value::as_str)
                .map(str::to_string),
            _ => None,
        })
        .collect()
}

/// Time-nanos seed for Random-sort reseeding: the initial
/// `sort_shuffle_seed` and every shuffle / Random reselection.
pub(crate) fn shuffle_seed_from_time() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unique_name_with_default_trims_defaults_and_suffixes() {
        assert_eq!(unique_name_with_default("  ", "Bin", &[]), "Bin");
        assert_eq!(unique_name_with_default(" A ", "Bin", &["A"]), "A (2)");
        assert_eq!(
            unique_name_with_default("A", "Bin", &["A", "A (2)"]),
            "A (3)"
        );
    }

    #[test]
    fn string_field_is_empty_when_missing_or_not_a_string() {
        let value = json!({"name": "x", "count": 3});
        assert_eq!(string_field(&value, "name"), "x");
        assert_eq!(string_field(&value, "count"), "");
        assert_eq!(string_field(&value, "absent"), "");
    }

    #[test]
    fn tag_names_read_strings_and_name_or_tag_objects() {
        let image = json!({"tags": ["a", {"name": "b"}, {"tag": "c"}, 7, {"other": "d"}]});
        assert_eq!(
            tag_names(&image),
            vec!["a".to_string(), "b".to_string(), "c".to_string()]
        );
        assert_eq!(tag_names(&json!({})), Vec::<String>::new());
    }
}
