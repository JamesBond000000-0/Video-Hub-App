//! Playlist NLE exports: CMX3600 EDL, Final Cut Pro XML, a playlist
//! CSV and an mpv EDL. Every format keeps the playlist order and uses
//! each item's captured path and optional duration.

use crate::export::csv::quote_field;
use crate::export::nfo::xml_escape;
use crate::playlists::PlaylistItem;

/// Frames per second used by the timecodes in the NLE formats.
const FPS: u32 = 30;

/// Non-drop `HH:MM:SS:FF` timecode for `seconds` at `fps` frames per
/// second. The frame count is rounded to the nearest frame, negative
/// values count as zero, and a non-finite value or a zero `fps` falls
/// back to a safe default instead of panicking.
pub(crate) fn timecode(seconds: f64, fps: u32) -> String {
    let fps = if fps == 0 { FPS } else { fps };
    let seconds = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
    timecode_from_frames((seconds * fps as f64).round() as u64, fps)
}

/// `HH:MM:SS:FF` from an absolute frame count.
fn timecode_from_frames(total_frames: u64, fps: u32) -> String {
    let frames = total_frames % fps as u64;
    let total_seconds = total_frames / fps as u64;
    let seconds = total_seconds % 60;
    let minutes = (total_seconds / 60) % 60;
    let hours = total_seconds / 3600;
    format!("{hours:02}:{minutes:02}:{seconds:02}:{frames:02}")
}

/// An item's duration in frames at [`FPS`]: a missing, negative or
/// non-finite duration counts as zero.
fn duration_frames(item: &PlaylistItem) -> u64 {
    match item.duration {
        Some(value) if value.is_finite() && value > 0.0 => {
            (value * FPS as f64).round() as u64
        }
        _ => 0,
    }
}

/// A `file://localhost/` URL for a local path: separators become `/`
/// and ASCII characters outside the URL-safe set are percent-encoded
/// (non-ASCII text stays as UTF-8).
fn path_url(path: &str) -> String {
    let mut url = String::from("file://localhost/");
    for c in path.replace('\\', "/").chars() {
        if c.is_ascii() && !(c.is_ascii_alphanumeric() || "-._~/:".contains(c)) {
            url.push_str(&format!("%{:02X}", c as u8));
        } else {
            url.push(c);
        }
    }
    url
}

/// A CMX3600 EDL: a title, the non-drop frame note, then one event per
/// item. Source in is always zero (each clip starts its own media),
/// source out is the item duration, and record time starts at one hour
/// and accumulates. Missing durations count as zero frames; the frame
/// count is rounded, so a 5.0 s item is exactly 150 frames. Each event
/// is followed by its clip name comment. Lines end with CRLF.
pub(crate) fn edl_contents(title: &str, items: &[PlaylistItem]) -> String {
    let mut out = String::new();
    out.push_str(&format!("TITLE: {title}\r\n"));
    out.push_str("FCM: NON-DROP FRAME\r\n\r\n");
    let mut record = 3600 * FPS as u64;
    for (index, item) in items.iter().enumerate() {
        let frames = duration_frames(item);
        let source_in = timecode_from_frames(0, FPS);
        let source_out = timecode_from_frames(frames, FPS);
        let record_in = timecode_from_frames(record, FPS);
        let record_out = timecode_from_frames(record + frames, FPS);
        // CMX3600 event numbers are three digits: wrap after 999 so a
        // long playlist stays parseable instead of emitting "1000".
        let event_number = index % 999 + 1;
        out.push_str(&format!(
            "{event_number:03}  AX       V     C        {source_in} {source_out} {record_in} {record_out}\r\n"
        ));
        out.push_str(&format!("* FROM CLIP NAME: {}\r\n", item.file_name));
        record += frames;
    }
    out
}

/// A Final Cut Pro 7 `xmeml` version 5 document: one sequence holding a
/// video track with one clipitem per item, at 30 fps non-drop. Durations
/// are frames (missing counts as zero) and the timeline accumulates
/// them. File paths become `file://localhost/` URLs.
pub(crate) fn final_cut_xml(name: &str, items: &[PlaylistItem]) -> String {
    let total: u64 = items.iter().map(duration_frames).sum();
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<!DOCTYPE xmeml>\n");
    out.push_str("<xmeml version=\"5\">\n");
    out.push_str("  <sequence>\n");
    out.push_str(&format!("    <name>{}</name>\n", xml_escape(name)));
    out.push_str(&format!("    <duration>{total}</duration>\n"));
    out.push_str("    <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>\n");
    out.push_str("    <media>\n      <video>\n        <track>\n");
    let mut start = 0u64;
    for (index, item) in items.iter().enumerate() {
        let frames = duration_frames(item);
        let end = start + frames;
        out.push_str(&format!(
            "          <clipitem id=\"clipitem-{}\">\n",
            index + 1
        ));
        out.push_str(&format!(
            "            <name>{}</name>\n",
            xml_escape(&item.file_name)
        ));
        out.push_str(&format!("            <duration>{frames}</duration>\n"));
        out.push_str("            <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>\n");
        out.push_str(&format!("            <start>{start}</start>\n"));
        out.push_str(&format!("            <end>{end}</end>\n"));
        out.push_str("            <in>0</in>\n");
        out.push_str(&format!("            <out>{frames}</out>\n"));
        out.push_str(&format!("            <file id=\"file-{}\">\n", index + 1));
        out.push_str(&format!(
            "              <name>{}</name>\n",
            xml_escape(&item.file_name)
        ));
        out.push_str(&format!(
            "              <pathurl>{}</pathurl>\n",
            xml_escape(&path_url(&item.path))
        ));
        out.push_str("              <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate>\n");
        out.push_str("            </file>\n");
        out.push_str("          </clipitem>\n");
        start = end;
    }
    out.push_str("        </track>\n      </video>\n    </media>\n  </sequence>\n</xmeml>\n");
    out
}

/// A playlist CSV: the header then one row per item in order. `order`
/// is 1-based, a missing duration is an empty field, and every field is
/// RFC 4180 quoted through [`quote_field`].
pub(crate) fn playlist_csv(items: &[PlaylistItem]) -> String {
    let mut out = String::from("order,title,kind,path,duration,addedAt\r\n");
    for (index, item) in items.iter().enumerate() {
        let duration = item.duration.map(|value| format!("{value}")).unwrap_or_default();
        let fields = [
            (index + 1).to_string(),
            item.title.clone(),
            item.kind.clone(),
            item.path.clone(),
            duration,
            item.added_at.to_string(),
        ];
        let row: Vec<String> = fields.iter().map(|field| quote_field(field)).collect();
        out.push_str(&row.join(","));
        out.push_str("\r\n");
    }
    out
}

/// One mpv EDL v0 entry: `%<byte length>%<path>`. mpv reads the length
/// prefix and takes exactly that many bytes literally, so `,`, `%` or a
/// newline in a path cannot split or end the entry. The length counts
/// UTF-8 bytes, which is what mpv consumes.
fn edl_path(path: &str) -> String {
    format!("%{}%{}", path.len(), path)
}

/// An mpv EDL v0 document: a header line then one path per item in
/// order. Lines end with LF only, including the last one: mpv's EDL
/// parser splits on `\n`, so a CRLF would leave a trailing `\r` on
/// every path.
pub(crate) fn mpv_edl(items: &[PlaylistItem]) -> String {
    let mut out = String::from("# mpv EDL v0\n");
    for item in items {
        out.push_str(&edl_path(&item.path));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(file_name: &str, path: &str, duration: Option<f64>) -> PlaylistItem {
        PlaylistItem {
            hub_path: "h".into(),
            partial_path: "v".into(),
            file_name: file_name.into(),
            hash: "k".into(),
            path: path.into(),
            title: file_name.into(),
            kind: "video".into(),
            added_at: 0,
            duration,
        }
    }

    #[test]
    fn timecode_is_non_drop_at_30fps() {
        assert_eq!(timecode(0.0, 30), "00:00:00:00");
        assert_eq!(timecode(1.5, 30), "00:00:01:15");
        assert_eq!(timecode(59.99, 30), "00:01:00:00");
        assert_eq!(timecode(-5.0, 30), "00:00:00:00");
        assert_eq!(timecode(f64::NAN, 30), "00:00:00:00");
    }

    #[test]
    fn edl_has_title_events_and_clip_names() {
        let items = vec![
            item("a.mp4", "C:\\v\\a.mp4", Some(5.0)),
            item("b.mp4", "C:\\v\\b.mp4", None),
        ];
        let edl = edl_contents("My List", &items);
        assert!(edl.starts_with("TITLE: My List\r\nFCM: NON-DROP FRAME\r\n\r\n"));
        assert!(edl.contains(
            "001  AX       V     C        00:00:00:00 00:00:05:00 01:00:00:00 01:00:05:00"
        ));
        assert!(edl.contains("* FROM CLIP NAME: a.mp4"));
        assert!(edl.contains(
            "002  AX       V     C        00:00:00:00 00:00:00:00 01:00:05:00 01:00:05:00"
        ));
    }

    #[test]
    fn edl_event_numbers_stay_three_digits_past_999() {
        let items: Vec<PlaylistItem> = (0..1000)
            .map(|n| item(&format!("{n}.mp4"), "C:\\v\\x.mp4", Some(1.0)))
            .collect();
        let edl = edl_contents("Long", &items);
        let event_lines: Vec<&str> = edl
            .lines()
            .filter(|line| line.contains("  AX       V     C"))
            .collect();
        assert_eq!(event_lines.len(), 1000);
        assert!(event_lines[0].starts_with("001  "));
        assert!(event_lines[998].starts_with("999  "));
        // Event 1000 wraps back to 001 instead of a four-digit field.
        assert!(event_lines[999].starts_with("001  "));
        assert!(!edl.contains("1000  AX"));
    }

    #[test]
    fn final_cut_xml_escapes_and_encodes_paths() {
        let items = vec![item("a&b.mp4", "C:\\v\\a&b.mp4", Some(2.0))];
        let xml = final_cut_xml("L", &items);
        assert!(xml.contains("<xmeml version=\"5\">"));
        assert!(xml.contains("<name>a&amp;b.mp4</name>"));
        assert!(xml.contains("<pathurl>file://localhost/C:/v/a%26b.mp4</pathurl>"));
    }

    #[test]
    fn csv_and_mpv_keep_order_and_paths() {
        let items = vec![
            item("a.mp4", "C:\\v\\a.mp4", Some(1.0)),
            item("b.mp4", "C:\\v\\b.mp4", None),
        ];
        let csv = playlist_csv(&items);
        assert!(csv.starts_with("order,title,kind,path,duration,addedAt\r\n"));
        assert!(csv.contains("1,a.mp4,video,C:\\v\\a.mp4,1,0\r\n"));
        assert_eq!(
            mpv_edl(&items),
            "# mpv EDL v0\n%10%C:\\v\\a.mp4\n%10%C:\\v\\b.mp4\n"
        );
        assert_eq!(mpv_edl(&[]), "# mpv EDL v0\n");
    }

    #[test]
    fn mpv_edl_wraps_paths_with_their_utf8_byte_length() {
        // A comma, a percent sign and non-ASCII text would otherwise
        // split or truncate the entry; the length prefix keeps them
        // literal. "あ" is 3 UTF-8 bytes.
        let path = "C:\\v\\あ,%.mp4";
        assert_eq!(path.len(), 14);
        let items = vec![item("x.mp4", path, None)];
        assert_eq!(mpv_edl(&items), format!("# mpv EDL v0\n%14%{path}\n"));
    }

    #[test]
    fn empty_inputs_still_produce_valid_documents() {
        assert_eq!(
            edl_contents("Empty", &[]),
            "TITLE: Empty\r\nFCM: NON-DROP FRAME\r\n\r\n"
        );
        let xml = final_cut_xml("Empty", &[]);
        assert!(xml.contains("<xmeml version=\"5\">"));
        assert!(xml.contains("<name>Empty</name>"));
        assert_eq!(
            playlist_csv(&[]),
            "order,title,kind,path,duration,addedAt\r\n"
        );
    }
}
