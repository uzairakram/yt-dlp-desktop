//! Robust parser for yt-dlp progress and structured event lines.
//!
//! The progress template is emitted by [`crate::command`]. Parsing is
//! deliberately tolerant: unknown fields, `NA` values and future template
//! changes degrade to `None` rather than panicking (NFR-9).

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressUpdate {
    pub status: String,
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    pub speed: Option<f64>,
    pub eta: Option<u64>,
    pub fragment_index: Option<u64>,
    pub fragment_count: Option<u64>,
    pub percent: Option<f64>,
    pub raw: String,
}

impl ProgressUpdate {
    pub fn is_finished(&self) -> bool {
        self.status == "finished" || self.percent.map(|p| p >= 100.0).unwrap_or(false)
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    FetchingMetadata,
    Downloading,
    PostProcessing(String),
    Moving,
    Finished,
}

/// Parsed event from one output line.
#[derive(Debug, Clone, PartialEq)]
pub enum ParsedLine {
    Progress(ProgressUpdate),
    Stage(Stage),
    Title(String),
    /// A candidate output path. `final_path` is true for post-move events.
    FilePath {
        path: String,
        final_path: bool,
    },
    /// Structured error marker; the queue adds surrounding lines.
    Error(String),
}

#[derive(Debug, Default)]
pub struct OutputParser {
    last_progress: Option<ProgressUpdate>,
    last_path: Option<String>,
}

impl OutputParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn last_progress(&self) -> Option<&ProgressUpdate> {
        self.last_progress.as_ref()
    }

    pub fn last_path(&self) -> Option<&str> {
        self.last_path.as_deref()
    }

    /// Feed one line of stdout or stderr.
    pub fn feed(&mut self, line: &str) -> Vec<ParsedLine> {
        let clean = strip_ansi(line).trim_end_matches('\r').to_string();
        let mut out = Vec::new();

        // Structured print markers.
        if let Some(title) = clean.strip_prefix("fetchly-title:") {
            out.push(ParsedLine::Title(title.trim().to_string()));
            return out;
        }
        if let Some(path) = clean.strip_prefix("fetchly-file:") {
            let path = path.trim().to_string();
            if !path.is_empty() && path != "NA" {
                self.last_path = Some(path.clone());
                out.push(ParsedLine::FilePath {
                    path,
                    final_path: true,
                });
            }
            return out;
        }

        // Progress template line.
        if clean.starts_with("fetchly|") {
            if let Some(progress) = parse_progress(&clean) {
                self.last_progress = Some(progress.clone());
                out.push(ParsedLine::Progress(progress));
            }
            return out;
        }

        // Post-processing markers from normal (non-quiet) output.
        if let Some(stage) = detect_stage(&clean) {
            out.push(ParsedLine::Stage(stage));
        }

        // Path candidates from ordinary yt-dlp messages.
        if let Some(path) = extract_path(&clean) {
            if !path.is_empty() {
                self.last_path = Some(path.clone());
                out.push(ParsedLine::FilePath {
                    path,
                    final_path: clean.contains("Merging formats into")
                        || clean.contains("Destination:")
                        || clean.contains("has already been downloaded"),
                });
            }
        }

        if clean.starts_with("ERROR:") {
            out.push(ParsedLine::Error(clean.clone()));
        }

        out
    }
}

fn num_u64(value: &str) -> Option<u64> {
    let value = value.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("na") || value.eq_ignore_ascii_case("none") {
        return None;
    }
    value
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| v as u64)
        .or_else(|| value.parse::<u64>().ok())
}

fn num_f64(value: &str) -> Option<f64> {
    let value = value.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("na") || value.eq_ignore_ascii_case("none") {
        return None;
    }
    value.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn parse_percent(value: &str) -> Option<f64> {
    let cleaned = value.trim().trim_end_matches('%').trim();
    num_f64(cleaned).map(|v| v.clamp(0.0, 100.0))
}

/// Parse a `fetchly|...` progress line.
///
/// Template: `fetchly|status|downloaded|total|total_estimate|speed|eta|frag_index|frag_count|percent`
pub fn parse_progress(line: &str) -> Option<ProgressUpdate> {
    let parts: Vec<&str> = line.split('|').collect();
    if parts.len() < 10 || parts[0] != "fetchly" {
        return None;
    }
    let status = parts[1].trim().to_string();
    let downloaded = num_u64(parts[2]);
    let total = num_u64(parts[3]).or_else(|| num_u64(parts[4]));
    let speed = num_f64(parts[5]);
    let eta = num_u64(parts[6]);
    let fragment_index = num_u64(parts[7]);
    let fragment_count = num_u64(parts[8]);
    let percent = parse_percent(parts[9]).or_else(|| {
        total
            .zip(downloaded)
            .filter(|(t, _)| *t > 0)
            .map(|(t, d)| (d as f64 / t as f64) * 100.0)
    });
    Some(ProgressUpdate {
        status,
        downloaded_bytes: downloaded,
        total_bytes: total,
        speed,
        eta,
        fragment_index,
        fragment_count,
        percent,
        raw: line.to_string(),
    })
}

fn detect_stage(line: &str) -> Option<Stage> {
    let table = [
        ("[Merger]", "Merging formats"),
        ("[ExtractAudio]", "Extracting audio"),
        ("[VideoConvertor]", "Converting video"),
        ("[VideoRemuxer]", "Remuxing video"),
        ("[EmbedThumbnail]", "Embedding thumbnail"),
        ("[ThumbnailsConvertor]", "Converting thumbnails"),
        ("[EmbedSubtitle]", "Embedding subtitles"),
        ("[SubtitlesConvertor]", "Converting subtitles"),
        ("[Metadata]", "Embedding metadata"),
        ("[SponsorBlock]", "Applying SponsorBlock"),
        ("[ModifyChapters]", "Modifying chapters"),
        ("[SplitChapters]", "Splitting chapters"),
        ("[FixupM3u8]", "Fixing up HLS"),
        ("[MoveFiles]", "Moving files"),
        ("[MoveFilesAfterDownload]", "Moving files"),
        ("[VideoSplitter]", "Splitting video"),
    ];
    for (marker, label) in table {
        if line.contains(marker) {
            return Some(Stage::PostProcessing(label.to_string()));
        }
    }
    if line.starts_with("[download] Destination:") || line.starts_with("[download]  ") {
        return Some(Stage::Downloading);
    }
    if line.starts_with("[download] Downloading item") {
        return Some(Stage::Downloading);
    }
    None
}

fn extract_path(line: &str) -> Option<String> {
    if let Some(rest) = line.strip_prefix("[download] Destination:") {
        return Some(rest.trim().to_string());
    }
    if let Some(rest) = line.strip_prefix("[ExtractAudio] Destination:") {
        return Some(rest.trim().to_string());
    }
    if let Some(idx) = line.find("Merging formats into \"") {
        let rest = &line[idx + "Merging formats into \"".len()..];
        if let Some(end) = rest.rfind('"') {
            return Some(rest[..end].to_string());
        }
    }
    if let Some(rest) = line.strip_prefix("[download] ") {
        if rest.ends_with(" has already been downloaded") {
            return Some(
                rest.trim_end_matches(" has already been downloaded")
                    .to_string(),
            );
        }
    }
    None
}

pub fn strip_ansi(input: &str) -> String {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"\x1b\[[0-9;]*[A-Za-z]").expect("valid regex"));
    re.replace_all(input, "").into_owned()
}

/// Validate a URL before queueing. This is intentionally permissive: yt-dlp
/// supports search prefixes and thousands of sites, so only obvious mistakes are
/// rejected here (FR-1.5).
pub fn validate_url(input: &str) -> Result<(), AppError> {
    let input = input.trim();
    if input.is_empty() {
        return Err(AppError::InvalidInput("Enter a URL.".into()));
    }
    // Search prefixes and feed shortcuts are valid yt-dlp inputs.
    if input.starts_with("ytsearch")
        || input.starts_with("ytsearchdate")
        || input.starts_with("ytuser")
        || input.starts_with("ytchannel")
        || input.starts_with(":yt")
        || input.starts_with("bilisearch")
        || input.starts_with("scsearch")
    {
        return Ok(());
    }
    if let Some((scheme, rest)) = input.split_once("://") {
        if !matches!(scheme, "http" | "https") {
            return Err(AppError::InvalidInput(format!(
                "Only http and https URLs are supported (got {scheme})."
            )));
        }
        let host = rest.split('/').next().unwrap_or_default();
        if host.is_empty() || !host.contains('.') {
            return Err(AppError::InvalidInput(
                "The URL does not contain a valid host name.".into(),
            ));
        }
        return Ok(());
    }
    Err(AppError::InvalidInput(
        "Enter a full http(s) URL, or a supported yt-dlp search prefix.".into(),
    ))
}

/// Split pasted text into individual URLs (FR-1.1 multi-line paste).
pub fn parse_url_list(input: &str) -> Vec<String> {
    input
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .flat_map(|line| line.split_whitespace())
        .map(|line| line.trim_matches(|c| c == '"' || c == '\''))
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(ToString::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_progress_template() {
        let p = parse_progress("fetchly|downloading|1024|2048|NA|524288.0|2|3|10| 50.0%").unwrap();
        assert_eq!(p.status, "downloading");
        assert_eq!(p.downloaded_bytes, Some(1024));
        assert_eq!(p.total_bytes, Some(2048));
        assert_eq!(p.speed, Some(524288.0));
        assert_eq!(p.eta, Some(2));
        assert_eq!(p.fragment_index, Some(3));
        assert_eq!(p.fragment_count, Some(10));
        assert_eq!(p.percent, Some(50.0));
    }

    #[test]
    fn tolerates_missing_progress_values() {
        let p = parse_progress("fetchly|downloading|NA|NA|NA|NA|NA|NA|NA|NA").unwrap();
        assert_eq!(p.downloaded_bytes, None);
        assert_eq!(p.total_bytes, None);
        assert_eq!(p.percent, None);
    }

    #[test]
    fn computes_percent_from_bytes() {
        let p = parse_progress("fetchly|downloading|50|100||NA|NA|NA|NA|NA").unwrap();
        assert_eq!(p.percent, Some(50.0));
    }

    #[test]
    fn parses_final_path_marker() {
        let mut parser = OutputParser::new();
        let events = parser.feed("fetchly-file:/tmp/video.mp4");
        assert!(matches!(
            events[0],
            ParsedLine::FilePath {
                final_path: true,
                ..
            }
        ));
        assert_eq!(parser.last_path(), Some("/tmp/video.mp4"));
    }

    #[test]
    fn detects_merge_stage_and_path() {
        let mut parser = OutputParser::new();
        let events = parser.feed("[Merger] Merging formats into \"/tmp/out.mkv\"");
        assert!(events
            .iter()
            .any(|e| matches!(e, ParsedLine::Stage(Stage::PostProcessing(_)))));
        assert!(events.iter().any(|e| matches!(
            e,
            ParsedLine::FilePath {
                final_path: true,
                ..
            }
        )));
    }

    #[test]
    fn detects_audio_stage() {
        let mut parser = OutputParser::new();
        let events = parser.feed("[ExtractAudio] Destination: /tmp/song.mp3");
        assert!(events
            .iter()
            .any(|e| matches!(e, ParsedLine::Stage(Stage::PostProcessing(_)))));
        assert_eq!(parser.last_path(), Some("/tmp/song.mp3"));
    }

    #[test]
    fn strips_ansi_codes() {
        assert_eq!(strip_ansi("\x1b[0;32mhello\x1b[0m"), "hello");
    }

    #[test]
    fn validates_urls() {
        assert!(validate_url("https://www.youtube.com/watch?v=abc").is_ok());
        assert!(validate_url("https://example.com").is_ok());
        assert!(validate_url("ytsearch5:cats").is_ok());
        assert!(validate_url("not a url").is_err());
        assert!(validate_url("ftp://example.com/file").is_err());
        assert!(validate_url("https://nodot").is_err());
    }

    #[test]
    fn splits_multiline_input() {
        let urls = parse_url_list("https://a.com/1\n# comment\nhttps://b.com/2\n\n");
        assert_eq!(urls, vec!["https://a.com/1", "https://b.com/2"]);
    }
}
