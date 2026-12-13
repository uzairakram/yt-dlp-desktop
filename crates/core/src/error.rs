//! Error types and plain-language failure classification (NFR-17, NFR-25).

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("process failed: {0}")]
    Process(String),
    #[error("cancelled")]
    Cancelled,
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, AppError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorKind {
    UnsupportedUrl,
    SignInRequired,
    TwoFactorRequired,
    Unavailable,
    GeoBlocked,
    Forbidden,
    FormatUnavailable,
    ExtractorBroken,
    MissingFfmpeg,
    MissingJavaScriptRuntime,
    DiskFull,
    Network,
    Cancelled,
    Unknown,
}

impl ErrorKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::UnsupportedUrl => "Unsupported URL",
            Self::SignInRequired => "Sign-in required",
            Self::TwoFactorRequired => "Two-factor code required",
            Self::Unavailable => "Content unavailable",
            Self::GeoBlocked => "Blocked in this region",
            Self::Forbidden => "Access denied",
            Self::FormatUnavailable => "Requested format unavailable",
            Self::ExtractorBroken => "yt-dlp extractor may be out of date",
            Self::MissingFfmpeg => "ffmpeg is missing",
            Self::MissingJavaScriptRuntime => "JavaScript runtime is missing",
            Self::DiskFull => "Not enough disk space",
            Self::Network => "Network error",
            Self::Cancelled => "Cancelled",
            Self::Unknown => "Download failed",
        }
    }

    pub fn suggestion(self) -> &'static str {
        match self {
            Self::UnsupportedUrl => "Check the URL, or update yt-dlp if the site is newly supported.",
            Self::SignInRequired => "Use cookies from your browser or sign in with an account in the Authentication options.",
            Self::TwoFactorRequired => "Enter the two-factor code when prompted and retry.",
            Self::Unavailable => "The item may have been removed, made private, or be unavailable in your region.",
            Self::GeoBlocked => "Try a proxy or geo-verification proxy allowed in your jurisdiction.",
            Self::Forbidden => "Update yt-dlp, then try cookies or a different request profile.",
            Self::FormatUnavailable => "Pick another format or use the Best preset.",
            Self::ExtractorBroken => "Update yt-dlp from Settings, then retry.",
            Self::MissingFfmpeg => "Install ffmpeg or point Settings at an existing ffmpeg binary.",
            Self::MissingJavaScriptRuntime => "Install Deno, Node.js or another supported JavaScript runtime.",
            Self::DiskFull => "Free disk space or choose another output folder.",
            Self::Network => "Check your connection, proxy and rate-limit settings, then retry.",
            Self::Cancelled => "The download was cancelled.",
            Self::Unknown => "Open the raw log for details, update yt-dlp, or retry later.",
        }
    }
}

/// Structured failure shown by the UI; raw output stays available separately.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailureInfo {
    pub kind: ErrorKind,
    pub message: String,
    pub suggestion: String,
    pub exit_code: Option<i32>,
    pub last_lines: Vec<String>,
}

impl FailureInfo {
    pub fn friendly_message(&self) -> String {
        format!("{}: {}", self.kind.label(), self.message)
    }
}

/// Classify stderr/stdout tail into an actionable failure.
pub fn classify_failure(tail: &[String], exit_code: Option<i32>) -> FailureInfo {
    let joined = tail.join("\n");
    let lower = joined.to_lowercase();

    let kind = if lower.contains("unsupported url") {
        ErrorKind::UnsupportedUrl
    } else if lower.contains("two-factor") || lower.contains("two factor") || lower.contains("2fa")
    {
        ErrorKind::TwoFactorRequired
    } else if lower.contains("sign in to confirm")
        || lower.contains("login required")
        || lower.contains("use --cookies")
        || lower.contains("private video")
    {
        ErrorKind::SignInRequired
    } else if lower.contains("not available in your country")
        || lower.contains("geo restricted")
        || lower.contains("geo-restricted")
        || lower.contains("blocked in your country")
    {
        ErrorKind::GeoBlocked
    } else if lower.contains("requested format is not available")
        || lower.contains("no video formats found")
        || lower.contains("requested format not available")
    {
        ErrorKind::FormatUnavailable
    } else if lower.contains("ffmpeg not found")
        || lower.contains("ffmpeg is not installed")
        || lower.contains("postprocessing: ffmpeg")
    {
        ErrorKind::MissingFfmpeg
    } else if lower.contains("javascript runtime")
        || lower.contains("no supported javascript runtime")
        || lower.contains("deno") && lower.contains("not found")
    {
        ErrorKind::MissingJavaScriptRuntime
    } else if lower.contains("no space left on device") || lower.contains("disk full") {
        ErrorKind::DiskFull
    } else if lower.contains("unable to extract")
        || lower.contains("nsig extraction failed")
        || lower.contains("signature extraction failed")
        || lower.contains("extractorerror")
    {
        ErrorKind::ExtractorBroken
    } else if lower.contains("http error 403") || lower.contains("forbidden") {
        ErrorKind::Forbidden
    } else if lower.contains("unable to download webpage")
        || lower.contains("timed out")
        || lower.contains("connection")
        || lower.contains("network is unreachable")
        || lower.contains("temporary failure in name resolution")
    {
        ErrorKind::Network
    } else if lower.contains("video unavailable")
        || lower.contains("this video is unavailable")
        || lower.contains("content is not available")
        || lower.contains("has been removed")
    {
        ErrorKind::Unavailable
    } else if exit_code == Some(130) || exit_code == Some(143) {
        ErrorKind::Cancelled
    } else {
        ErrorKind::Unknown
    };

    let message = tail
        .iter()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map(|line| clean_error_line(line))
        .unwrap_or_else(|| "yt-dlp exited without an error message.".into());

    FailureInfo {
        kind,
        message,
        suggestion: kind.suggestion().into(),
        exit_code,
        last_lines: tail.to_vec(),
    }
}

fn clean_error_line(line: &str) -> String {
    let mut line = line.trim().to_string();
    if let Some(rest) = line.strip_prefix("ERROR:") {
        line = rest.trim().to_string();
    }
    // Avoid leaking a credentials-looking URL in the friendly message.
    if line.to_lowercase().contains("password=") {
        return "yt-dlp reported an authentication error.".into();
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(s: &str) -> Vec<String> {
        vec![s.to_string()]
    }

    #[test]
    fn detects_sign_in() {
        let f = classify_failure(&line("ERROR: Sign in to confirm you're not a bot"), Some(1));
        assert_eq!(f.kind, ErrorKind::SignInRequired);
        assert!(f.suggestion.contains("cookies"));
    }

    #[test]
    fn detects_format_problem() {
        let f = classify_failure(
            &line("ERROR: Requested format is not available. Use --list-formats"),
            Some(1),
        );
        assert_eq!(f.kind, ErrorKind::FormatUnavailable);
    }

    #[test]
    fn detects_unsupported() {
        let f = classify_failure(
            &line("ERROR: Unsupported URL: https://example.invalid"),
            Some(1),
        );
        assert_eq!(f.kind, ErrorKind::UnsupportedUrl);
    }

    #[test]
    fn strips_error_prefix() {
        let f = classify_failure(&line("ERROR: Video unavailable"), Some(1));
        assert_eq!(f.kind, ErrorKind::Unavailable);
        assert!(!f.message.starts_with("ERROR"));
    }
}
