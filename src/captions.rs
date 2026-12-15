//! WebVTT caption loading backed by the `vtt` crate.

use std::path::Path;
use std::time::Duration;

use hhmmss_rs::Hhmmss;

/// One parsed caption cue with timestamps in milliseconds and normalized single-line text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// Parses a WebVTT document; rejects a missing header, malformed timings or an inverted cue.
pub fn parse(source: &str) -> Result<Vec<Cue>, String> {
    let webvtt: vtt::WebVtt = source.parse().map_err(|e| format!("invalid WebVTT: {e}"))?;
    let mut cues = Vec::with_capacity(webvtt.cues.len());
    for (index, cue) in webvtt.cues.iter().enumerate() {
        let start_ms = cue.start.as_duration().as_millis() as u64;
        let end_ms = cue.end.as_duration().as_millis() as u64;
        if end_ms <= start_ms {
            return Err(format!("cue {} ends before it starts", index + 1));
        }
        let text = cue.payload.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            return Err(format!("cue {} has no text", index + 1));
        }
        cues.push(Cue {
            start_ms,
            end_ms,
            text,
        });
    }
    if cues.is_empty() {
        return Err("WebVTT has no cues".into());
    }
    cues.sort_by_key(|cue| (cue.start_ms, cue.end_ms));
    Ok(cues)
}

/// Loads and parses a caption file relative to the deck directory.
pub fn load(dir: &Path, relative: &str) -> Result<Vec<Cue>, String> {
    let path = dir.join(relative);
    let source = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if source.len() > 2 * 1024 * 1024 {
        return Err(format!("{}: over the 2 MiB caption cap", path.display()));
    }
    parse(&source).map_err(|e| format!("{}: {e}", path.display()))
}

/// Formats milliseconds as `M:SS` via `hhmmss_rs`.
pub fn format_time_ms(ms: u64) -> String {
    Duration::from_millis(ms).unsigned_mss()
}

/// Renders WebVTT cues (start, end, text) with the `vtt` crate's timestamp/cue formatting.
pub fn render_vtt(cues: &[(u64, u64, String)]) -> String {
    use std::fmt::Write as _;
    let mut out = String::from("WEBVTT\n\n");
    for (index, (start, end, text)) in cues.iter().enumerate() {
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let cue = vtt::VttCue {
            identifier: Some((index + 1).to_string()),
            start: vtt::VttTimestamp::new(Duration::from_millis(*start)),
            end: vtt::VttTimestamp::new(Duration::from_millis(*end)),
            settings: None,
            payload: flat,
        };
        let _ = writeln!(out, "{cue}\n");
    }
    out
}

/// Decodes an audio file's duration with Rune's `AudioClip` (WAV and the other formats the media
/// feature decodes).
pub fn audio_duration_ms(path: &Path) -> Result<u64, String> {
    let clip = rune::AudioClip::from_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let millis = clip.duration().as_millis() as u64;
    if millis == 0 {
        return Err(format!("{}: audio duration is zero", path.display()));
    }
    Ok(millis)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cues_and_normalizes_text() {
        let cues = parse(
            "WEBVTT\n\n1\n00:00:00.000 --> 00:00:01.500\nFirst   cue\n\n00:00:01.500 --> 00:00:03.000\nSecond cue\n",
        )
        .unwrap();
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].text, "First cue");
        assert_eq!((cues[0].start_ms, cues[0].end_ms), (0, 1500));
        assert_eq!(format_time_ms(1500), "0:01");
    }

    #[test]
    fn rejects_malformed_vtt() {
        assert!(parse("not vtt").is_err());
        assert!(parse("WEBVTT\n\n00:00:02.000 --> 00:00:01.000\nbackwards\n").is_err());
        assert!(parse("WEBVTT\n").is_err());
    }

    #[test]
    fn rendered_vtt_round_trips_through_the_parser() {
        let vtt = render_vtt(&[
            (0, 1_500, "First   cue".into()),
            (3_725_045, 3_726_045, "Second cue".into()),
        ]);
        assert!(vtt.contains("01:02:05.045 --> 01:02:06.045"), "{vtt}");
        let cues = parse(&vtt).unwrap();
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].text, "First cue");
        assert_eq!((cues[1].start_ms, cues[1].end_ms), (3_725_045, 3_726_045));
    }
}
