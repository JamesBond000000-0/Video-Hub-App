//! SRT / WebVTT subtitle formatting for saved transcripts.

use crate::transcript::TranscriptFile;

/// Formats `seconds` as an SRT timestamp (`HH:MM:SS,mmm`).
///
/// Negative and non-finite values (NaN, infinities) format as zero.
pub fn srt_timestamp(seconds: f64) -> String {
  timestamp(seconds, ',')
}

/// Formats `seconds` as a WebVTT timestamp (`HH:MM:SS.mmm`).
///
/// Negative and non-finite values (NaN, infinities) format as zero.
pub fn vtt_timestamp(seconds: f64) -> String {
  timestamp(seconds, '.')
}

/// Shared timestamp formatting: rounds to whole milliseconds first, so
/// a value just below a boundary (59.9996 s) carries into the next unit
/// (00:01:00,000) instead of leaving 59 seconds and 1000 ms.
fn timestamp(seconds: f64, separator: char) -> String {
  if !seconds.is_finite() || seconds <= 0.0 {
    return format!("00:00:00{separator}000");
  }
  let total_ms = (seconds * 1000.0).round() as u64;
  let hours = total_ms / 3_600_000;
  let minutes = (total_ms / 60_000) % 60;
  let secs = (total_ms / 1000) % 60;
  let millis = total_ms % 1000;
  format!("{hours:02}:{minutes:02}:{secs:02}{separator}{millis:03}")
}

/// Renders `transcript` as SRT: one-based cue numbers, CRLF line
/// endings, a blank line after every cue, and segments whose text is
/// empty (or whitespace only) skipped.
pub fn srt_contents(transcript: &TranscriptFile) -> String {
  let mut out = String::new();
  let mut index = 1;
  for segment in &transcript.segments {
    if segment.text.trim().is_empty() {
      continue;
    }
    out.push_str(&format!(
      "{index}\r\n{} --> {}\r\n{}\r\n\r\n",
      srt_timestamp(segment.start),
      srt_timestamp(segment.end),
      segment.text
    ));
    index += 1;
  }
  out
}

/// Escape a cue payload for WebVTT: `&` and `<` start markup there,
/// and a line containing `-->` could be mistaken for a timing line, so
/// the arrow's `>` is escaped too.
fn vtt_text(text: &str) -> String {
  text
    .replace('&', "&amp;")
    .replace('<', "&lt;")
    .replace("-->", "--&gt;")
}

/// Renders `transcript` as WebVTT: a `WEBVTT` header line followed by
/// unnumbered cues with CRLF line endings, skipping empty segments. An
/// empty transcript yields just the header.
pub fn vtt_contents(transcript: &TranscriptFile) -> String {
  let mut out = String::from("WEBVTT\r\n");
  for segment in &transcript.segments {
    if segment.text.trim().is_empty() {
      continue;
    }
    out.push_str(&format!(
      "\r\n{} --> {}\r\n{}\r\n",
      vtt_timestamp(segment.start),
      vtt_timestamp(segment.end),
      vtt_text(&segment.text)
    ));
  }
  out
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::transcript::Segment;

  fn transcript(segments: Vec<Segment>) -> TranscriptFile {
    TranscriptFile {
      segments,
      ..Default::default()
    }
  }

  fn segment(start: f64, end: f64, text: &str) -> Segment {
    Segment {
      start,
      end,
      text: text.to_string(),
      words: Vec::new(),
    }
  }

  #[test]
  fn srt_timestamp_formats_and_rounds() {
    assert_eq!(srt_timestamp(0.0), "00:00:00,000");
    assert_eq!(srt_timestamp(1.5), "00:00:01,500");
    assert_eq!(srt_timestamp(59.999), "00:00:59,999");
    assert_eq!(srt_timestamp(3600.0), "01:00:00,000");
    // 59.9996 s = 59999.6 ms rounds up into the next minute.
    assert_eq!(srt_timestamp(59.9996), "00:01:00,000");
  }

  #[test]
  fn vtt_timestamp_uses_a_dot() {
    assert_eq!(vtt_timestamp(0.0), "00:00:00.000");
    assert_eq!(vtt_timestamp(1.5), "00:00:01.500");
    assert_eq!(vtt_timestamp(3600.0), "01:00:00.000");
    assert_eq!(vtt_timestamp(59.9996), "00:01:00.000");
  }

  #[test]
  fn timestamps_clamp_negative_and_nan_to_zero() {
    assert_eq!(srt_timestamp(-3.0), "00:00:00,000");
    assert_eq!(srt_timestamp(f64::NAN), "00:00:00,000");
    assert_eq!(vtt_timestamp(-3.0), "00:00:00.000");
    assert_eq!(vtt_timestamp(f64::NAN), "00:00:00.000");
  }

  #[test]
  fn srt_contents_formats_japanese_segments_with_crlf() {
    let transcript = transcript(vec![
      segment(0.0, 1.5, "こんにちは世界"),
      segment(1.5, 3.25, "二番目のセリフ"),
    ]);
    let expected = concat!(
      "1\r\n",
      "00:00:00,000 --> 00:00:01,500\r\n",
      "こんにちは世界\r\n",
      "\r\n",
      "2\r\n",
      "00:00:01,500 --> 00:00:03,250\r\n",
      "二番目のセリフ\r\n",
      "\r\n",
    );
    assert_eq!(srt_contents(&transcript), expected);
  }

  #[test]
  fn srt_contents_skips_empty_segments_and_keeps_numbering_contiguous() {
    let transcript = transcript(vec![
      segment(0.0, 1.0, "最初"),
      segment(1.0, 2.0, ""),
      segment(2.0, 3.0, "  "),
      segment(3.0, 4.0, "最後"),
    ]);
    let expected = concat!(
      "1\r\n",
      "00:00:00,000 --> 00:00:01,000\r\n",
      "最初\r\n",
      "\r\n",
      "2\r\n",
      "00:00:03,000 --> 00:00:04,000\r\n",
      "最後\r\n",
      "\r\n",
    );
    assert_eq!(srt_contents(&transcript), expected);
  }

  #[test]
  fn vtt_contents_formats_unnumbered_cues_and_skips_empty_segments() {
    let transcript = transcript(vec![
      segment(0.0, 1.5, "こんにちは"),
      segment(1.5, 2.0, ""),
      segment(2.0, 3.25, "さようなら"),
    ]);
    let expected = concat!(
      "WEBVTT\r\n",
      "\r\n",
      "00:00:00.000 --> 00:00:01.500\r\n",
      "こんにちは\r\n",
      "\r\n",
      "00:00:02.000 --> 00:00:03.250\r\n",
      "さようなら\r\n",
    );
    assert_eq!(vtt_contents(&transcript), expected);
  }

  #[test]
  fn vtt_contents_escapes_cue_text_and_breaks_timing_arrows() {
    let transcript = transcript(vec![segment(0.0, 1.0, "a & b <c> --> d")]);
    let vtt = vtt_contents(&transcript);
    // The body line is escaped; the timing line above it keeps its arrow.
    let body = vtt
      .lines()
      .find(|line| line.starts_with("a "))
      .expect("cue body");
    assert_eq!(body, "a &amp; b &lt;c> --&gt; d");
    assert!(!body.contains("-->"));
  }

  #[test]
  fn empty_transcript_yields_empty_srt_and_header_only_vtt() {
    let transcript = transcript(Vec::new());
    assert_eq!(srt_contents(&transcript), "");
    assert_eq!(vtt_contents(&transcript), "WEBVTT\r\n");
  }
}
