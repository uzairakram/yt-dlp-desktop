//! Typed, tolerant model of yt-dlp `-J` metadata.

use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Stdio;

use crate::error::{classify_failure, AppError, Result};

/// yt-dlp emits explicit `null` for absent list/map fields, so a plain
/// `#[serde(default)]` is not enough. Treat null as the type's default.
fn null_to_default<'de, D, T>(deserializer: D) -> std::result::Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(
    default,
    rename_all(serialize = "camelCase", deserialize = "snake_case")
)]
pub struct Chapter {
    pub start_time: Option<f64>,
    pub end_time: Option<f64>,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(
    default,
    rename_all(serialize = "camelCase", deserialize = "snake_case")
)]
pub struct SubtitleTrack {
    pub ext: Option<String>,
    pub url: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(
    default,
    rename_all(serialize = "camelCase", deserialize = "snake_case")
)]
pub struct Thumbnail {
    pub id: Option<String>,
    pub url: Option<String>,
    pub width: Option<u64>,
    pub height: Option<u64>,
    pub preference: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(
    default,
    rename_all(serialize = "camelCase", deserialize = "snake_case")
)]
pub struct FormatInfo {
    pub format_id: Option<String>,
    pub format_note: Option<String>,
    pub ext: Option<String>,
    pub resolution: Option<String>,
    pub width: Option<u64>,
    pub height: Option<u64>,
    pub fps: Option<f64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub dynamic_range: Option<String>,
    pub abr: Option<f64>,
    pub vbr: Option<f64>,
    pub tbr: Option<f64>,
    pub asr: Option<u64>,
    pub audio_channels: Option<u64>,
    pub filesize: Option<u64>,
    pub filesize_approx: Option<u64>,
    pub protocol: Option<String>,
    pub language: Option<String>,
    pub quality: Option<f64>,
    pub has_drm: Option<bool>,
    pub format: Option<String>,
}

impl FormatInfo {
    pub fn id(&self) -> &str {
        self.format_id.as_deref().unwrap_or("?")
    }

    pub fn container(&self) -> &str {
        self.ext.as_deref().unwrap_or("-")
    }

    pub fn resolution_label(&self) -> String {
        if let Some(res) = self.resolution.as_deref().filter(|s| !s.is_empty()) {
            return res.to_string();
        }
        match (self.width, self.height) {
            (Some(w), Some(h)) => format!("{w}x{h}"),
            (_, Some(h)) => format!("{h}p"),
            _ => "-".into(),
        }
    }

    pub fn codecs(&self) -> String {
        let v = self.vcodec.as_deref().unwrap_or("none");
        let a = self.acodec.as_deref().unwrap_or("none");
        format!("{v} / {a}")
    }

    pub fn size(&self) -> Option<u64> {
        self.filesize.or(self.filesize_approx)
    }

    pub fn is_audio_only(&self) -> bool {
        let no_video = self
            .vcodec
            .as_deref()
            .map(|v| v == "none" || v.is_empty())
            .unwrap_or(true);
        let has_audio = self
            .acodec
            .as_deref()
            .map(|a| a != "none" && !a.is_empty())
            .unwrap_or(false);
        no_video && has_audio
    }

    pub fn is_video_only(&self) -> bool {
        let has_video = self
            .vcodec
            .as_deref()
            .map(|v| v != "none" && !v.is_empty())
            .unwrap_or(false);
        let no_audio = self
            .acodec
            .as_deref()
            .map(|a| a == "none" || a.is_empty())
            .unwrap_or(true);
        has_video && no_audio
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(
    default,
    rename_all(serialize = "camelCase", deserialize = "snake_case")
)]
pub struct MediaMetadata {
    pub id: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub uploader: Option<String>,
    pub uploader_id: Option<String>,
    pub channel: Option<String>,
    pub channel_id: Option<String>,
    pub channel_url: Option<String>,
    pub webpage_url: Option<String>,
    pub original_url: Option<String>,
    pub thumbnail: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub thumbnails: Vec<Thumbnail>,
    pub duration: Option<f64>,
    pub duration_string: Option<String>,
    pub upload_date: Option<String>,
    pub timestamp: Option<i64>,
    pub view_count: Option<u64>,
    pub like_count: Option<u64>,
    pub comment_count: Option<u64>,
    pub age_limit: Option<u64>,
    pub is_live: Option<bool>,
    pub was_live: Option<bool>,
    pub live_status: Option<String>,
    pub extractor: Option<String>,
    pub extractor_key: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub formats: Vec<FormatInfo>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub chapters: Vec<Chapter>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub subtitles: BTreeMap<String, Vec<SubtitleTrack>>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub automatic_captions: BTreeMap<String, Vec<SubtitleTrack>>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub entries: Vec<MediaMetadata>,
    pub playlist_count: Option<u64>,
    pub playlist_title: Option<String>,
    pub playlist_id: Option<String>,
    pub playlist_index: Option<u64>,
    pub n_entries: Option<u64>,
    #[serde(rename = "_type")]
    pub item_type: Option<String>,
}

impl MediaMetadata {
    pub fn is_playlist(&self) -> bool {
        !self.entries.is_empty()
            || self.item_type.as_deref() == Some("playlist")
            || self.item_type.as_deref() == Some("multi_video")
    }

    pub fn display_title(&self) -> String {
        self.title
            .clone()
            .or_else(|| self.playlist_title.clone())
            .or_else(|| self.id.clone())
            .unwrap_or_else(|| "Untitled".into())
    }

    pub fn duration_label(&self) -> String {
        if let Some(s) = self.duration_string.as_deref().filter(|s| !s.is_empty()) {
            return s.to_string();
        }
        match self.duration {
            Some(seconds) if seconds.is_finite() => format_duration(seconds),
            _ => "-".into(),
        }
    }

    pub fn site(&self) -> String {
        self.extractor
            .clone()
            .or_else(|| self.extractor_key.clone())
            .unwrap_or_else(|| "unknown".into())
    }

    pub fn best_thumbnail(&self) -> Option<String> {
        self.thumbnail.clone().or_else(|| {
            let mut thumbs: Vec<&Thumbnail> = self.thumbnails.iter().collect();
            thumbs.sort_by_key(|t| {
                (
                    t.preference.unwrap_or(0),
                    t.width.unwrap_or(0) * t.height.unwrap_or(0),
                )
            });
            thumbs.last().and_then(|t| t.url.clone())
        })
    }

    /// Human-readable subtitle language list.
    pub fn subtitle_languages(&self) -> Vec<String> {
        let mut out: Vec<String> = self.subtitles.keys().cloned().collect();
        out.sort();
        out
    }

    pub fn auto_subtitle_languages(&self) -> Vec<String> {
        let mut out: Vec<String> = self.automatic_captions.keys().cloned().collect();
        out.sort();
        out
    }
}

pub fn format_duration(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Parse a `-J` JSON document.
pub fn parse_metadata(json: &str) -> Result<MediaMetadata> {
    let value: serde_json::Value = serde_json::from_str(json)?;
    serde_json::from_value(value).map_err(|err| {
        AppError::Other(format!(
            "yt-dlp returned metadata this version of the app could not read: {err}"
        ))
    })
}

/// Fetch metadata for a URL using an external yt-dlp binary.
pub async fn fetch_metadata(
    ytdlp: &Path,
    url: &str,
    cookies_from_browser: Option<&str>,
    proxy: Option<&str>,
    extra_args: &[String],
) -> Result<MediaMetadata> {
    crate::progress::validate_url(url)?;
    let mut command = tokio::process::Command::new(ytdlp);
    command
        .arg("-J")
        .arg("--flat-playlist")
        .arg("--no-warnings")
        .arg("--no-color")
        .arg("--socket-timeout")
        .arg("30")
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(browser) = cookies_from_browser.filter(|b| !b.trim().is_empty()) {
        command.arg("--cookies-from-browser").arg(browser);
    }
    if let Some(proxy) = proxy.filter(|p| !p.trim().is_empty()) {
        command.arg("--proxy").arg(proxy);
    }
    for arg in extra_args {
        command.arg(arg);
    }
    command.arg("--").arg(url);

    let output = match tokio::time::timeout(std::time::Duration::from_secs(180), command.output()).await {
        Ok(result) => result?,
        Err(_) => {
            return Err(AppError::Other(
                "Fetching metadata timed out after 3 minutes. The site may be slow or blocking requests."
                    .into(),
            ))
        }
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: Vec<String> = stderr
            .lines()
            .rev()
            .take(30)
            .map(ToString::to_string)
            .collect();
        let tail: Vec<String> = tail.into_iter().rev().collect();
        let failure = classify_failure(&tail, output.status.code());
        return Err(AppError::Other(format!(
            "{} — {}",
            failure.friendly_message(),
            failure.suggestion
        )));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_metadata(&stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_video_metadata() {
        let json = r#"{
            "id": "abc123",
            "title": "A test video",
            "uploader": "Tester",
            "duration": 123.5,
            "upload_date": "20260101",
            "view_count": 42,
            "webpage_url": "https://example.com/watch?v=abc123",
            "thumbnail": "https://example.com/t.jpg",
            "extractor": "Example",
            "formats": [
                {"format_id":"137","ext":"mp4","resolution":"1920x1080","height":1080,"fps":30,"vcodec":"avc1","acodec":"none","filesize":1000,"protocol":"https"},
                {"format_id":"140","ext":"m4a","vcodec":"none","acodec":"mp4a","abr":128,"filesize_approx":500}
            ],
            "chapters": [{"start_time":0,"end_time":10,"title":"Intro"}],
            "subtitles": {"en":[{"ext":"vtt","url":"https://example.com/en.vtt"}]}
        }"#;
        let meta = parse_metadata(json).unwrap();
        assert_eq!(meta.display_title(), "A test video");
        assert_eq!(meta.formats.len(), 2);
        assert_eq!(meta.formats[0].format_id.as_deref(), Some("137"));
        assert_eq!(meta.formats[0].resolution_label(), "1920x1080");
        assert!(meta.formats[1].is_audio_only());
        assert_eq!(meta.subtitle_languages(), vec!["en"]);
        assert_eq!(meta.duration_label(), "2:04");
        assert_eq!(meta.upload_date.as_deref(), Some("20260101"));
        assert_eq!(meta.view_count, Some(42));

        // The UI receives camelCase while yt-dlp input is snake_case.
        let json = serde_json::to_value(&meta).unwrap();
        assert_eq!(json["uploadDate"], "20260101");
        assert_eq!(json["formats"][0]["formatId"], "137");
    }

    #[test]
    fn tolerates_flat_playlist_entries() {
        let json = r#"{
            "_type":"playlist",
            "id":"PL1",
            "title":"My playlist",
            "entries":[
                {"_type":"url","id":"a","title":"One","url":"https://example.com/a","duration":10},
                {"_type":"url","id":"b","title":"Two","url":"https://example.com/b"}
            ]
        }"#;
        let meta = parse_metadata(json).unwrap();
        assert!(meta.is_playlist());
        assert_eq!(meta.entries.len(), 2);
        assert_eq!(meta.entries[1].display_title(), "Two");
    }

    #[test]
    fn tolerates_missing_fields() {
        let meta = parse_metadata("{}").unwrap();
        assert!(!meta.is_playlist());
        assert_eq!(meta.display_title(), "Untitled");
        assert_eq!(meta.duration_label(), "-");
    }

    #[test]
    fn tolerates_explicit_nulls() {
        let json = r#"{
            "id": "abc",
            "title": "Null fields",
            "thumbnails": null,
            "formats": null,
            "chapters": null,
            "subtitles": null,
            "automatic_captions": null,
            "entries": null
        }"#;
        let meta = parse_metadata(json).unwrap();
        assert_eq!(meta.display_title(), "Null fields");
        assert!(meta.formats.is_empty());
        assert!(meta.entries.is_empty());
        assert!(meta.subtitles.is_empty());
    }

    #[test]
    fn duration_formatting() {
        assert_eq!(format_duration(0.0), "0:00");
        assert_eq!(format_duration(59.0), "0:59");
        assert_eq!(format_duration(3600.0), "1:00:00");
    }
}
