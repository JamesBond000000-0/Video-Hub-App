//! Hub metadata CSV export: RFC 4180 quoting, the `inputDirs` source
//! list and one row per non-deleted image.

use std::path::Path;

use serde_json::Value;

use crate::extended_properties::ExtendedPropertiesFile;

/// CSV header row, in output order (without the BOM and line ending).
const HEADER: &str = "fileName,partialPath,fullPath,title,kind,duration,sizeBytes,width,height,stars,timesPlayed,year,tags,notes,extendedProperties";

/// Quote one CSV field (RFC 4180): only fields containing a double
/// quote, comma, CR or LF are wrapped, and inner double quotes are
/// doubled. Everything else (including non-ASCII text) is returned
/// verbatim.
pub(crate) fn quote_field(value: &str) -> String {
    if value.contains(['"', ',', '\r', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// Input directory paths from the hub's `inputDirs` object, ordered by
/// their numeric key (the object iterates lexicographically, where
/// "10" sorts before "2"). Entries without a string `path` are
/// skipped; a missing `inputDirs` yields an empty list.
pub(crate) fn input_dir_paths(hub: &Value) -> Vec<String> {
    let Some(sources) = hub.get("inputDirs").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut entries: Vec<(u64, &str)> = sources
        .iter()
        .filter_map(|(key, source)| {
            let path = source.get("path")?.as_str()?;
            Some((key.parse::<u64>().unwrap_or(u64::MAX), path))
        })
        .collect();
    entries.sort_by_key(|(index, _)| *index);
    entries
        .into_iter()
        .map(|(_, path)| path.to_string())
        .collect()
}

/// One metadata CSV document for `images`: a UTF-8 BOM, the header row
/// and one row per non-deleted image, all lines terminated with CRLF.
/// `input_dirs` is the ordered `inputDirs` path list
/// (see [`input_dir_paths`]); an image's `fullPath` joins its source
/// root, `partialPath` and `fileName` through core
/// `hub::video_path` (traversal-safe). `extended` is the open hub's
/// extended-properties sidecar: each row's last column joins the image
/// hash's entries as `key=value;`.
pub(crate) fn metadata_csv(
    images: &[Value],
    input_dirs: &[String],
    extended: &ExtendedPropertiesFile,
) -> String {
    let mut csv = String::new();
    csv.push('\u{FEFF}');
    csv.push_str(HEADER);
    csv.push_str("\r\n");
    for image in images {
        if image.get("deleted").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let file_name = string_field(image, "fileName");
        let partial_path = string_field(image, "partialPath");
        let source_root = input_dirs
            .get(input_source_index(image))
            .or_else(|| input_dirs.first())
            .map(String::as_str)
            .unwrap_or("");
        let full_path = vha_core::hub::video_path(Path::new(source_root), &partial_path, &file_name);
        let clean_name = string_field(image, "cleanName");
        let title = if clean_name.is_empty() {
            file_name.clone()
        } else {
            clean_name
        };
        let extended_properties = crate::extended_properties::csv_field(
            extended.for_hash(&string_field(image, "hash")),
        );
        let fields = [
            file_name,
            partial_path,
            full_path.to_string_lossy().into_owned(),
            title,
            string_field(image, "kind"),
            number_field(image, "duration"),
            number_field(image, "fileSize"),
            number_field(image, "width"),
            number_field(image, "height"),
            number_field(image, "stars"),
            number_field(image, "timesPlayed"),
            year_field(image),
            tags_field(image),
            string_field(image, "notes"),
            extended_properties,
        ];
        let row: Vec<String> = fields.iter().map(|field| quote_field(field)).collect();
        csv.push_str(&row.join(","));
        csv.push_str("\r\n");
    }
    csv
}

/// A string field, empty when missing or of another type.
fn string_field(image: &Value, key: &str) -> String {
    image
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// A numeric field as decimal text, 0 when missing or of another type
/// (old hub entries lack several of these).
fn number_field(image: &Value, key: &str) -> String {
    let value = image.get(key).and_then(Value::as_f64).unwrap_or(0.0);
    format!("{value}")
}

/// The image's input directory index (`inputSource` is a number, or a
/// numeric string in older hubs); 0 when missing or unparsable.
fn input_source_index(image: &Value) -> usize {
    match image.get("inputSource") {
        Some(Value::Number(number)) => number.as_u64().unwrap_or(0) as usize,
        Some(Value::String(source)) => source.parse().unwrap_or(0),
        _ => 0,
    }
}

/// The year as text only when it is an integer number; fractional or
/// non-numeric years are left blank.
fn year_field(image: &Value) -> String {
    match image.get("year") {
        Some(Value::Number(number)) if number.is_i64() || number.is_u64() => number.to_string(),
        _ => String::new(),
    }
}

/// Tags joined with `|`: plain strings as-is, objects by their `name`
/// (or `tag`) field. Other entries are skipped.
fn tags_field(image: &Value) -> String {
    let Some(tags) = image.get("tags").and_then(Value::as_array) else {
        return String::new();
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
        .collect::<Vec<_>>()
        .join("|")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn quote_only_when_needed_and_double_quotes() {
        assert_eq!(quote_field("plain"), "plain");
        assert_eq!(quote_field("a,b"), "\"a,b\"");
        assert_eq!(quote_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(quote_field("line\nbreak"), "\"line\nbreak\"");
        assert_eq!(quote_field("日本語,でも"), "\"日本語,でも\"");
    }

    #[test]
    fn csv_has_bom_header_and_one_row_per_image() {
        let images = vec![
            json!({"hash": "h1", "fileName": "a.mp4", "partialPath": "sub", "inputSource": 0, "duration": 12.5,
                   "fileSize": 100, "width": 1920, "height": 1080, "stars": 2.5, "timesPlayed": 3,
                   "year": 2020, "tags": ["x", {"name": "y"}], "notes": "メモ, カンマ",
                   "cleanName": "A", "kind": "video"}),
            json!({"fileName": "b.mp4", "deleted": true}),
        ];
        let dirs = vec!["C:\\videos".to_string()];
        let mut extended = ExtendedPropertiesFile::default();
        let mut properties = std::collections::BTreeMap::new();
        properties.insert("mood".to_string(), "calm".to_string());
        properties.insert("camera".to_string(), "front".to_string());
        extended.set_for_hash("h1", properties);
        let csv = metadata_csv(&images, &dirs, &extended);
        assert!(csv.starts_with('\u{FEFF}'));
        assert!(csv.starts_with("\u{FEFF}fileName,partialPath,fullPath,title,kind,duration,sizeBytes,width,height,stars,timesPlayed,year,tags,notes,extendedProperties\r\n"));
        assert!(csv.contains("a.mp4,sub,C:\\videos\\sub\\a.mp4,A,video,12.5,100,1920,1080,2.5,3,2020,x|y,\"メモ, カンマ\",camera=front;mood=calm;"));
        assert!(!csv.contains("b.mp4"), "deleted rows are skipped");
        assert_eq!(csv.matches("\r\n").count(), 2); // header + 1 row (+ trailing CRLF)
    }

    #[test]
    fn input_dir_paths_sort_numeric_keys_not_lexicographic() {
        let hub = json!({"inputDirs": {
            "10": {"path": "C:\\ten"},
            "2": {"path": "C:\\two"},
            "0": {"path": "C:\\zero"},
            "1": {"path": "C:\\one"}
        }});
        assert_eq!(
            input_dir_paths(&hub),
            vec!["C:\\zero", "C:\\one", "C:\\two", "C:\\ten"]
        );
        assert_eq!(input_dir_paths(&json!({})), Vec::<String>::new());
    }
}
