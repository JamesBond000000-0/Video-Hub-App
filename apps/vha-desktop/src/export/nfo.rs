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

/// Metadata read back from one NFO document (the fields
/// [`nfo_for_image`] writes).
#[derive(Debug, Default, PartialEq)]
pub(crate) struct NfoMetadata {
    title: Option<String>,
    plot: Option<String>,
    runtime: Option<u64>,
    tags: Vec<String>,
    rating: Option<f64>,
    year: Option<i64>,
}

/// Read the metadata tags from one Kodi-compatible NFO document.
///
/// A deliberately small tag scanner, not an XML parser: only plain
/// `<name>text</name>` elements are understood (attributes, CDATA,
/// comments and namespaces are out of scope), surrounding whitespace
/// is trimmed, and the five named XML entities are decoded. Elements
/// holding nested markup are skipped. A repeated single-valued tag
/// keeps its last value; every `<tag>` is collected. Returns `None`
/// when the document contains no known tag at all.
#[allow(dead_code)] // no caller yet: NFO import is a later slice
pub(crate) fn parse_nfo(xml: &str) -> Option<NfoMetadata> {
    let mut metadata = NfoMetadata::default();
    let mut found = false;
    let mut rest = xml;
    while let Some(open) = rest.find('<') {
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('>') else {
            // Unterminated tag: nothing more can be read.
            break;
        };
        let name = after_open[..close].trim();
        rest = &after_open[close + 1..];
        // Closing tags, declarations, comments and self-closing tags
        // carry no value.
        if name.starts_with('/')
            || name.starts_with('?')
            || name.starts_with('!')
            || name.ends_with('/')
        {
            continue;
        }
        // Attribute forms and empty names are out of scope: skip the
        // opening tag only, so nested content is still scanned.
        if name.is_empty() || name.contains(char::is_whitespace) {
            continue;
        }
        let close_tag = format!("</{name}>");
        let Some(end) = rest.find(&close_tag) else {
            // Unclosed element: skip the opening tag.
            continue;
        };
        let text = &rest[..end];
        // Nested markup (CDATA included) is out of scope: skip the
        // opening tag only and keep scanning inside.
        if text.contains('<') {
            continue;
        }
        rest = &rest[end + close_tag.len()..];
        let text = xml_unescape(text.trim());
        match name {
            "title" => {
                found = true;
                metadata.title = Some(text);
            }
            "plot" => {
                found = true;
                metadata.plot = Some(text);
            }
            "runtime" => {
                found = true;
                metadata.runtime = text.parse().ok();
            }
            "tag" => {
                found = true;
                metadata.tags.push(text);
            }
            "rating" | "userrating" => {
                found = true;
                metadata.rating = text.parse().ok();
            }
            "year" => {
                found = true;
                metadata.year = text.parse().ok();
            }
            _ => {}
        }
    }
    found.then_some(metadata)
}

/// Decode the five named XML entities in one pass, so a double-escaped
/// text (`&amp;lt;`) decodes exactly once. Numeric character
/// references (`&#39;`) are left as written (out of scope).
fn xml_unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let entity = &rest[amp..];
        let decoded = [
            ("&amp;", "&"),
            ("&lt;", "<"),
            ("&gt;", ">"),
            ("&quot;", "\""),
            ("&apos;", "'"),
        ]
        .iter()
        .find_map(|(pattern, replacement)| {
            entity
                .starts_with(pattern)
                .then_some((*replacement, pattern.len()))
        });
        match decoded {
            Some((replacement, len)) => {
                out.push_str(replacement);
                rest = &entity[len..];
            }
            None => {
                // Unknown entity: keep the ampersand as written.
                out.push('&');
                rest = &entity[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// `<partialPath>/<file stem>.nfo`: the file name's extension is
/// replaced and the partial path keeps its own separators.
pub(crate) fn nfo_relative_path(partial_path: &str, file_name: &str) -> PathBuf {
    Path::new(partial_path).join(Path::new(file_name).with_extension("nfo"))
}

/// Write one NFO per non-deleted image below `root`, keeping any file
/// that already exists (a second export must not overwrite manually
/// edited NFOs). The image's `partialPath` is reduced to normal
/// components so a leading separator or `..` cannot escape `root`.
/// Returns `(written, skipped)`; a failed write aborts with its path.
pub(crate) fn write_nfo_files(root: &Path, images: &[Value]) -> Result<(usize, usize), String> {
    let mut written = 0;
    let mut skipped = 0;
    for image in images {
        if image.get("deleted").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let file_name = image
            .get("fileName")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if file_name.is_empty() {
            continue;
        }
        let partial_path = image
            .get("partialPath")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let relative: PathBuf = nfo_relative_path(partial_path, file_name)
            .components()
            .filter(|part| matches!(part, std::path::Component::Normal(_)))
            .collect();
        let target = root.join(relative);
        if target.exists() {
            skipped += 1;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        std::fs::write(&target, nfo_for_image(image))
            .map_err(|error| format!("{}: {error}", target.display()))?;
        written += 1;
    }
    Ok((written, skipped))
}

/// Status line for a finished NFO export.
pub(crate) fn nfo_export_note(written: usize, skipped: usize) -> String {
    if skipped > 0 {
        format!("NFO を書き出しました: {written} 件（{skipped} 件は同名ファイルがあるためスキップ）")
    } else {
        format!("NFO を書き出しました: {written} 件")
    }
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
    fn write_nfo_files_skips_existing_names_and_keeps_paths_inside_root() {
        let root = std::env::temp_dir().join(format!("vha-nfo-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let images = vec![
            json!({"fileName": "a.mp4", "partialPath": "sub", "cleanName": "A"}),
            json!({"fileName": "b.mp4", "partialPath": "..\\..\\escape", "cleanName": "B"}),
            json!({"fileName": "gone.mp4", "deleted": true}),
        ];
        assert_eq!(write_nfo_files(&root, &images).unwrap(), (2, 0));
        assert!(root.join("sub").join("a.nfo").is_file());
        // `..` components are dropped, so the file stays under root.
        assert!(root.join("escape").join("b.nfo").is_file());
        // A user-edited NFO survives a second export.
        std::fs::write(root.join("sub").join("a.nfo"), "edited").unwrap();
        assert_eq!(write_nfo_files(&root, &images).unwrap(), (0, 2));
        assert_eq!(
            std::fs::read_to_string(root.join("sub").join("a.nfo")).unwrap(),
            "edited"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn nfo_export_note_reports_skips() {
        assert_eq!(nfo_export_note(3, 0), "NFO を書き出しました: 3 件");
        assert_eq!(
            nfo_export_note(2, 1),
            "NFO を書き出しました: 2 件（1 件は同名ファイルがあるためスキップ）"
        );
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

    #[test]
    fn parse_nfo_round_trips_the_export() {
        let image = json!({
            "fileName": "a.mp4", "cleanName": "Title & Co", "notes": "line <one> & two",
            "duration": 125.0, "tags": ["tag1", {"name": "tag2"}], "stars": 3.5, "year": 2020
        });
        let parsed = parse_nfo(&nfo_for_image(&image)).expect("the export parses");
        assert_eq!(parsed.title.as_deref(), Some("Title & Co"));
        assert_eq!(parsed.plot.as_deref(), Some("line <one> & two"));
        assert_eq!(parsed.runtime, Some(2));
        assert_eq!(parsed.tags, vec!["tag1".to_string(), "tag2".to_string()]);
        assert_eq!(parsed.rating, Some(3.5));
        assert_eq!(parsed.year, Some(2020));
    }

    #[test]
    fn parse_nfo_decodes_the_five_entities_exactly_once() {
        let parsed = parse_nfo(
            "<title>A &amp; B &lt; C &gt; D &quot; E &apos; F</title>",
        )
        .unwrap();
        assert_eq!(parsed.title.as_deref(), Some("A & B < C > D \" E ' F"));
        // Double-escaped text decodes once, not twice.
        let parsed = parse_nfo("<plot>&amp;lt;</plot>").unwrap();
        assert_eq!(parsed.plot.as_deref(), Some("&lt;"));
        // Unknown entities keep their ampersand.
        let parsed = parse_nfo("<plot>a &unknown; b</plot>").unwrap();
        assert_eq!(parsed.plot.as_deref(), Some("a &unknown; b"));
    }

    #[test]
    fn parse_nfo_without_known_tags_is_none() {
        assert_eq!(parse_nfo(""), None);
        assert_eq!(parse_nfo("plain text"), None);
        assert_eq!(parse_nfo("<movie></movie>"), None);
        // Broken XML: an unclosed tag contributes nothing.
        assert_eq!(parse_nfo("<movie><title>unclosed"), None);
        // Nested markup and CDATA are out of scope (skipped).
        assert_eq!(parse_nfo("<title><b>x</b></title>"), None);
        assert_eq!(parse_nfo("<title><![CDATA[x]]></title>"), None);
    }

    #[test]
    fn parse_nfo_collects_every_tag() {
        let parsed =
            parse_nfo("<movie><tag>one</tag><tag>two</tag><tag>three</tag></movie>")
                .unwrap();
        assert_eq!(parsed.tags, vec!["one", "two", "three"]);
    }

    #[test]
    fn parse_nfo_reads_runtime_as_whole_minutes() {
        assert_eq!(
            parse_nfo("<runtime>125</runtime>").unwrap().runtime,
            Some(125)
        );
        assert_eq!(
            parse_nfo("<runtime> 90 </runtime>").unwrap().runtime,
            Some(90)
        );
        assert_eq!(parse_nfo("<runtime>abc</runtime>").unwrap().runtime, None);
        assert_eq!(parse_nfo("<runtime>-5</runtime>").unwrap().runtime, None);
    }

    #[test]
    fn parse_nfo_skips_attributes_and_keeps_the_document_scanning() {
        let xml = "<movie id=\"7\"><title>Inside</title></movie>";
        let parsed = parse_nfo(xml).unwrap();
        assert_eq!(parsed.title.as_deref(), Some("Inside"));
    }
}
