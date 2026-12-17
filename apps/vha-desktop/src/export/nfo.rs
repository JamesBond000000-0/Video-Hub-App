//! Movie NFO export: one well-formed XML document per hub image.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// XML declaration at the top of every NFO document.
const XML_DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";

/// Escape the five XML entities. `&` is replaced first so the
/// ampersands introduced by the other replacements are not escaped
/// a second time.
pub(crate) fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// A complete movie NFO document for one hub image: `title` (the clean
/// name, falling back to the file name), `plot`, `runtime` in minutes,
/// one `tag` per tag and, when present, `userrating` and `year`.
pub(crate) fn nfo_for_image(image: &Value) -> String {
    let file_name = string_field(image, "fileName");
    let clean_name = string_field(image, "cleanName");
    let title = if clean_name.is_empty() {
        file_name
    } else {
        clean_name
    };
    let mut nfo = String::new();
    nfo.push_str(XML_DECLARATION);
    nfo.push('\n');
    nfo.push_str("<movie>\n");
    nfo.push_str(&format!("  <title>{}</title>\n", xml_escape(&title)));
    nfo.push_str(&format!(
        "  <plot>{}</plot>\n",
        xml_escape(&string_field(image, "notes"))
    ));
    nfo.push_str(&format!(
        "  <runtime>{}</runtime>\n",
        runtime_minutes(image)
    ));
    for tag in tag_names(image) {
        nfo.push_str(&format!("  <tag>{}</tag>\n", xml_escape(&tag)));
    }
    let stars = number_field(image, "stars");
    if stars != 0.0 {
        nfo.push_str(&format!("  <userrating>{stars}</userrating>\n"));
    }
    if let Some(year) = year_field(image) {
        nfo.push_str(&format!("  <year>{year}</year>\n"));
    }
    nfo.push_str("</movie>\n");
    nfo
}

/// `<partialPath>/<file stem>.nfo`: the file name's extension is
/// replaced and the partial path keeps its own separators.
pub(crate) fn nfo_relative_path(partial_path: &str, file_name: &str) -> PathBuf {
    Path::new(partial_path).join(Path::new(file_name).with_extension("nfo"))
}

/// Runtime in whole minutes: duration seconds divided by 60 and rounded
/// down, but at least 1 minute for anything of 1 second or more.
/// Missing, mistyped or non-positive durations are 0.
fn runtime_minutes(image: &Value) -> u64 {
    let seconds = number_field(image, "duration");
    if !seconds.is_finite() || seconds < 1.0 {
        return 0;
    }
    ((seconds / 60.0).floor() as u64).max(1)
}

/// A string field, empty when missing or of another type.
fn string_field(image: &Value, key: &str) -> String {
    image
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// A numeric field, 0 when missing or of another type (old hub entries
/// lack several of these).
fn number_field(image: &Value, key: &str) -> f64 {
    image.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Tag names: plain strings as-is, objects by their `name` (or `tag`)
/// field. Other entries are skipped.
fn tag_names(image: &Value) -> Vec<String> {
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

/// The year only when it is an integer number; fractional or
/// non-numeric years are omitted.
fn year_field(image: &Value) -> Option<String> {
    match image.get("year") {
        Some(Value::Number(number)) if number.is_i64() || number.is_u64() => {
            Some(number.to_string())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn escape_covers_the_five_xml_entities() {
        assert_eq!(
            xml_escape("a & b < c > d \" e ' f"),
            "a &amp; b &lt; c &gt; d &quot; e &apos; f"
        );
    }

    #[test]
    fn amp_is_escaped_before_the_other_entities() {
        assert_eq!(xml_escape("&lt;"), "&amp;lt;");
    }

    #[test]
    fn nfo_is_a_wellformed_movie_document() {
        let image = json!({"fileName": "a.mp4", "cleanName": "Title & Co", "notes": "note <b>",
            "duration": 125.0, "tags": ["tag1", {"name": "tag2"}], "stars": 3.5, "year": 2020});
        let nfo = nfo_for_image(&image);
        assert!(nfo.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>"));
        assert!(nfo.contains("<movie>"));
        assert!(nfo.contains("<title>Title &amp; Co</title>"));
        assert!(nfo.contains("<plot>note &lt;b&gt;</plot>"));
        assert!(nfo.contains("<runtime>2</runtime>")); // 125s -> 2 min (floor, minimum 1)
        assert!(nfo.contains("<tag>tag1</tag>") && nfo.contains("<tag>tag2</tag>"));
        assert!(nfo.contains("<userrating>3.5</userrating>"));
        assert!(nfo.contains("<year>2020</year>"));
        assert!(nfo.ends_with("</movie>\n"));
    }

    #[test]
    fn runtime_rounds_down_with_a_minimum_of_one_minute() {
        let nfo = |duration: serde_json::Value| {
            nfo_for_image(&json!({"fileName": "a.mp4", "duration": duration}))
        };
        assert!(nfo(json!(30.0)).contains("<runtime>1</runtime>"));
        assert!(nfo(json!(59.9)).contains("<runtime>1</runtime>"));
        assert!(nfo(json!(60.0)).contains("<runtime>1</runtime>"));
        assert!(nfo(json!(119.9)).contains("<runtime>1</runtime>"));
        assert!(nfo(json!(125.0)).contains("<runtime>2</runtime>"));
        assert!(nfo(json!(0.5)).contains("<runtime>0</runtime>"));
        assert!(nfo(json!(0)).contains("<runtime>0</runtime>"));
        assert!(nfo(json!(-5)).contains("<runtime>0</runtime>"));
        assert!(nfo(json!("long")).contains("<runtime>0</runtime>"));
        assert!(nfo(serde_json::Value::Null).contains("<runtime>0</runtime>"));
    }

    #[test]
    fn missing_or_mistyped_fields_do_not_panic() {
        let nfo = nfo_for_image(&json!({
            "duration": "long", "stars": "bright", "year": "2020", "tags": "not-an-array"
        }));
        assert!(nfo.contains("<title></title>"));
        assert!(nfo.contains("<plot></plot>"));
        assert!(nfo.contains("<runtime>0</runtime>"));
        assert!(!nfo.contains("<userrating>"));
        assert!(!nfo.contains("<year>"));
        assert!(!nfo.contains("<tag>"));
    }

    #[test]
    fn nfo_relative_path_swaps_the_extension() {
        assert_eq!(
            nfo_relative_path("sub\\dir", "a.mp4"),
            std::path::PathBuf::from("sub\\dir").join("a.nfo")
        );
        assert_eq!(
            nfo_relative_path("", "b.mkv"),
            std::path::PathBuf::from("b.nfo")
        );
    }
}
