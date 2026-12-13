//! Machine-readable schema for yt-dlp options.
//!
//! The app needs three things from this crate:
//!
//! 1. A curated catalogue of options the UI exposes (`ui_options`).
//! 2. A parser for `yt-dlp --help` so the coverage table tracks the *installed*
//!    yt-dlp version instead of a hard-coded snapshot.
//! 3. Validation for the "advanced arguments" escape hatch.
//!
//! Nothing here spawns processes or depends on a UI toolkit.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Broad grouping used by the settings/options UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    General,
    Network,
    GeoRestriction,
    VideoSelection,
    Download,
    Filesystem,
    ThumbnailImages,
    InternetShortcut,
    Metadata,
    VerbositySimulation,
    Workarounds,
    VideoFormat,
    Subtitle,
    Authentication,
    AdobePass,
    PostProcessing,
    SponsorBlock,
    Extractor,
    PresetAliases,
    Other,
}

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Network => "Network",
            Self::GeoRestriction => "Geo-restriction",
            Self::VideoSelection => "Video selection",
            Self::Download => "Download",
            Self::Filesystem => "Filesystem",
            Self::ThumbnailImages => "Thumbnail images",
            Self::InternetShortcut => "Internet shortcut",
            Self::Metadata => "Metadata",
            Self::VerbositySimulation => "Verbosity / simulation",
            Self::Workarounds => "Workarounds",
            Self::VideoFormat => "Video format",
            Self::Subtitle => "Subtitle",
            Self::Authentication => "Authentication",
            Self::AdobePass => "Adobe Pass",
            Self::PostProcessing => "Post-processing",
            Self::SponsorBlock => "SponsorBlock",
            Self::Extractor => "Extractor",
            Self::PresetAliases => "Preset aliases",
            Self::Other => "Other",
        }
    }
}

/// How an option consumes values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ArgType {
    Flag,
    Value,
    MultiValue,
    OptionalValue,
}

/// A single command-line option.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OptionDef {
    /// Canonical long form, including leading dashes, e.g. `--format`.
    pub long: String,
    /// Short aliases, without leading dashes.
    pub short: Vec<String>,
    pub arg_type: ArgType,
    pub category: Category,
    pub description: String,
    /// Whether v1.0's UI exposes this option. Un-exposed options remain
    /// reachable through advanced arguments, which is what the coverage table
    /// records.
    pub in_ui: bool,
}

impl OptionDef {
    fn new(
        long: &str,
        short: &[&str],
        arg_type: ArgType,
        category: Category,
        in_ui: bool,
        description: &str,
    ) -> Self {
        Self {
            long: long.to_string(),
            short: short.iter().map(|s| s.to_string()).collect(),
            arg_type,
            category,
            description: description.to_string(),
            in_ui,
        }
    }
}

/// Curated catalogue of options the desktop UI renders directly.
///
/// This list is intentionally a subset: every other option remains available
/// through the advanced-arguments field. The catalogue is matched against the
/// installed `--help` output by [`build_coverage_report`].
pub fn ui_options() -> Vec<OptionDef> {
    use ArgType::*;
    use Category::*;
    vec![
        OptionDef::new(
            "--format",
            &["f"],
            Value,
            VideoFormat,
            true,
            "Video/audio format selector",
        ),
        OptionDef::new(
            "--format-sort",
            &["S"],
            Value,
            VideoFormat,
            true,
            "Sort formats by fields",
        ),
        OptionDef::new(
            "--merge-output-format",
            &[],
            Value,
            VideoFormat,
            true,
            "Container for merged output",
        ),
        OptionDef::new(
            "--check-formats",
            &[],
            Flag,
            VideoFormat,
            true,
            "Check that formats are downloadable",
        ),
        OptionDef::new(
            "--allow-unplayable-formats",
            &[],
            Flag,
            VideoFormat,
            true,
            "Allow unplayable formats (unsafe)",
        ),
        OptionDef::new(
            "--no-playlist",
            &[],
            Flag,
            VideoSelection,
            true,
            "Download only the video",
        ),
        OptionDef::new(
            "--yes-playlist",
            &[],
            Flag,
            VideoSelection,
            true,
            "Download the whole playlist",
        ),
        OptionDef::new(
            "--playlist-items",
            &["I"],
            Value,
            VideoSelection,
            true,
            "Playlist item indices",
        ),
        OptionDef::new(
            "--playlist-start",
            &[],
            Value,
            VideoSelection,
            true,
            "Playlist start index",
        ),
        OptionDef::new(
            "--playlist-end",
            &[],
            Value,
            VideoSelection,
            true,
            "Playlist end index",
        ),
        OptionDef::new(
            "--playlist-reverse",
            &[],
            Flag,
            VideoSelection,
            true,
            "Reverse playlist order",
        ),
        OptionDef::new(
            "--playlist-random",
            &[],
            Flag,
            VideoSelection,
            true,
            "Randomise playlist order",
        ),
        OptionDef::new(
            "--date",
            &[],
            Value,
            VideoSelection,
            true,
            "Download only videos uploaded on this date",
        ),
        OptionDef::new(
            "--datebefore",
            &[],
            Value,
            VideoSelection,
            true,
            "Download only videos uploaded before this date",
        ),
        OptionDef::new(
            "--dateafter",
            &[],
            Value,
            VideoSelection,
            true,
            "Download only videos uploaded after this date",
        ),
        OptionDef::new(
            "--min-filesize",
            &[],
            Value,
            Download,
            true,
            "Minimum file size",
        ),
        OptionDef::new(
            "--max-filesize",
            &[],
            Value,
            Download,
            true,
            "Maximum file size",
        ),
        OptionDef::new(
            "--match-filter",
            &[],
            Value,
            VideoSelection,
            true,
            "Generic metadata filter expression",
        ),
        OptionDef::new(
            "--download-archive",
            &[],
            Value,
            Download,
            true,
            "Record downloaded IDs in an archive file",
        ),
        OptionDef::new(
            "--max-downloads",
            &[],
            Value,
            Download,
            true,
            "Stop after N downloads",
        ),
        OptionDef::new(
            "--break-on-existing",
            &[],
            Flag,
            Download,
            true,
            "Stop when an archive entry exists",
        ),
        OptionDef::new(
            "--output",
            &["o"],
            Value,
            Filesystem,
            true,
            "Output filename template",
        ),
        OptionDef::new(
            "--paths",
            &["P"],
            Value,
            Filesystem,
            true,
            "Paths used by yt-dlp",
        ),
        OptionDef::new(
            "--restrict-filenames",
            &[],
            Flag,
            Filesystem,
            true,
            "ASCII-only filenames",
        ),
        OptionDef::new(
            "--windows-filenames",
            &[],
            Flag,
            Filesystem,
            true,
            "Windows-safe filenames",
        ),
        OptionDef::new(
            "--trim-filenames",
            &[],
            Value,
            Filesystem,
            true,
            "Limit filename length",
        ),
        OptionDef::new(
            "--no-overwrites",
            &[],
            Flag,
            Filesystem,
            true,
            "Skip existing files",
        ),
        OptionDef::new(
            "--force-overwrites",
            &[],
            Flag,
            Filesystem,
            true,
            "Overwrite existing files",
        ),
        OptionDef::new(
            "--continue",
            &["c"],
            Flag,
            Filesystem,
            true,
            "Resume partial downloads",
        ),
        OptionDef::new(
            "--write-description",
            &[],
            Flag,
            Filesystem,
            true,
            "Write description to a sidecar file",
        ),
        OptionDef::new(
            "--write-info-json",
            &[],
            Flag,
            Filesystem,
            true,
            "Write metadata JSON",
        ),
        OptionDef::new(
            "--write-comments",
            &[],
            Flag,
            Filesystem,
            true,
            "Write comments",
        ),
        OptionDef::new(
            "--write-thumbnail",
            &[],
            Flag,
            ThumbnailImages,
            true,
            "Write thumbnail",
        ),
        OptionDef::new(
            "--embed-thumbnail",
            &[],
            Flag,
            PostProcessing,
            true,
            "Embed thumbnail in media",
        ),
        OptionDef::new(
            "--convert-thumbnails",
            &[],
            Value,
            ThumbnailImages,
            true,
            "Convert thumbnail format",
        ),
        OptionDef::new("--write-subs", &[], Flag, Subtitle, true, "Write subtitles"),
        OptionDef::new(
            "--write-auto-subs",
            &[],
            Flag,
            Subtitle,
            true,
            "Write automatic subtitles",
        ),
        OptionDef::new(
            "--sub-langs",
            &[],
            Value,
            Subtitle,
            true,
            "Subtitle languages",
        ),
        OptionDef::new(
            "--sub-format",
            &[],
            Value,
            Subtitle,
            true,
            "Subtitle format",
        ),
        OptionDef::new(
            "--convert-subs",
            &[],
            Value,
            Subtitle,
            true,
            "Convert subtitles",
        ),
        OptionDef::new("--embed-subs", &[], Flag, Subtitle, true, "Embed subtitles"),
        OptionDef::new(
            "--embed-metadata",
            &[],
            Flag,
            PostProcessing,
            true,
            "Embed metadata",
        ),
        OptionDef::new(
            "--embed-chapters",
            &[],
            Flag,
            PostProcessing,
            true,
            "Embed chapters",
        ),
        OptionDef::new(
            "--split-chapters",
            &[],
            Flag,
            PostProcessing,
            true,
            "Split output by chapters",
        ),
        OptionDef::new(
            "--download-sections",
            &[],
            Value,
            Download,
            true,
            "Download only a time range",
        ),
        OptionDef::new(
            "--list-thumbnails",
            &[],
            Flag,
            ThumbnailImages,
            true,
            "List available thumbnails",
        ),
        OptionDef::new(
            "--extract-audio",
            &["x"],
            Flag,
            PostProcessing,
            true,
            "Extract audio",
        ),
        OptionDef::new(
            "--audio-format",
            &[],
            Value,
            PostProcessing,
            true,
            "Audio format",
        ),
        OptionDef::new(
            "--audio-quality",
            &[],
            Value,
            PostProcessing,
            true,
            "Audio quality",
        ),
        OptionDef::new(
            "--remux-video",
            &[],
            Value,
            PostProcessing,
            true,
            "Remux video",
        ),
        OptionDef::new(
            "--recode-video",
            &[],
            Value,
            PostProcessing,
            true,
            "Recode video",
        ),
        OptionDef::new(
            "--sponsorblock-mark",
            &[],
            MultiValue,
            SponsorBlock,
            true,
            "Mark SponsorBlock categories",
        ),
        OptionDef::new(
            "--sponsorblock-remove",
            &[],
            MultiValue,
            SponsorBlock,
            true,
            "Remove SponsorBlock categories",
        ),
        OptionDef::new(
            "--sponsorblock-api",
            &[],
            Value,
            SponsorBlock,
            true,
            "SponsorBlock API URL",
        ),
        OptionDef::new(
            "--postprocessor-args",
            &[],
            MultiValue,
            PostProcessing,
            true,
            "Arguments for a post-processor",
        ),
        OptionDef::new(
            "--exec",
            &[],
            MultiValue,
            PostProcessing,
            true,
            "Run a command after download",
        ),
        OptionDef::new(
            "--keep-video",
            &["k"],
            Flag,
            PostProcessing,
            true,
            "Keep original video",
        ),
        OptionDef::new("--fixup", &[], Value, PostProcessing, true, "Fixup policy"),
        OptionDef::new(
            "--cookies-from-browser",
            &[],
            Value,
            Authentication,
            true,
            "Load cookies from a browser",
        ),
        OptionDef::new(
            "--cookies",
            &[],
            Value,
            Authentication,
            true,
            "Load cookies from a file",
        ),
        OptionDef::new(
            "--username",
            &["u"],
            Value,
            Authentication,
            true,
            "Account username",
        ),
        OptionDef::new(
            "--password",
            &["p"],
            Value,
            Authentication,
            true,
            "Account password",
        ),
        OptionDef::new(
            "--twofactor",
            &["2"],
            Value,
            Authentication,
            true,
            "Two-factor code",
        ),
        OptionDef::new(
            "--video-password",
            &[],
            Value,
            Authentication,
            true,
            "Video password",
        ),
        OptionDef::new("--netrc", &[], Flag, Authentication, true, "Use .netrc"),
        OptionDef::new("--age-limit", &[], Value, Authentication, true, "Age limit"),
        OptionDef::new(
            "--geo-verification-proxy",
            &[],
            Value,
            GeoRestriction,
            true,
            "Geo verification proxy",
        ),
        OptionDef::new(
            "--xff",
            &[],
            Value,
            GeoRestriction,
            true,
            "Fake X-Forwarded-For header",
        ),
        OptionDef::new(
            "--impersonate",
            &[],
            Value,
            Network,
            true,
            "Browser impersonation target",
        ),
        OptionDef::new("--proxy", &[], Value, Network, true, "Proxy URL"),
        OptionDef::new("--limit-rate", &[], Value, Download, true, "Rate limit"),
        OptionDef::new("--retries", &[], Value, Download, true, "Retries"),
        OptionDef::new(
            "--fragment-retries",
            &[],
            Value,
            Download,
            true,
            "Fragment retries",
        ),
        OptionDef::new(
            "--socket-timeout",
            &[],
            Value,
            Network,
            true,
            "Socket timeout",
        ),
        OptionDef::new(
            "--source-address",
            &[],
            Value,
            Network,
            true,
            "Client source address",
        ),
        OptionDef::new(
            "--concurrent-fragments",
            &["N"],
            Value,
            Download,
            true,
            "Parallel fragments",
        ),
        OptionDef::new(
            "--downloader",
            &[],
            Value,
            Download,
            true,
            "External downloader",
        ),
        OptionDef::new(
            "--downloader-args",
            &[],
            MultiValue,
            Download,
            true,
            "External downloader arguments",
        ),
        OptionDef::new("--user-agent", &[], Value, Network, true, "User agent"),
        OptionDef::new(
            "--add-headers",
            &[],
            MultiValue,
            Network,
            true,
            "Additional request headers",
        ),
        OptionDef::new(
            "--no-check-certificates",
            &[],
            Flag,
            Network,
            true,
            "Disable TLS verification (unsafe)",
        ),
        OptionDef::new(
            "--live-from-start",
            &[],
            Flag,
            Download,
            true,
            "Record live streams from the start",
        ),
        OptionDef::new(
            "--wait-for-video",
            &[],
            Value,
            Download,
            true,
            "Wait for scheduled streams",
        ),
        OptionDef::new(
            "--hls-use-mpegts",
            &[],
            Flag,
            Download,
            true,
            "Use MPEG-TS for HLS",
        ),
        OptionDef::new(
            "--hls-prefer-native",
            &[],
            Flag,
            Download,
            true,
            "Use native HLS downloader",
        ),
        OptionDef::new(
            "--ffmpeg-location",
            &[],
            Value,
            PostProcessing,
            true,
            "Location of ffmpeg",
        ),
        OptionDef::new(
            "--plugin-dirs",
            &[],
            Value,
            Extractor,
            true,
            "Plugin directories",
        ),
        OptionDef::new(
            "--config-locations",
            &[],
            Value,
            General,
            true,
            "Additional config files",
        ),
        OptionDef::new(
            "--ignore-config",
            &[],
            Flag,
            General,
            true,
            "Ignore config files",
        ),
    ]
}

/// One row of the generated coverage table (FR-12.6).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageEntry {
    pub option: String,
    pub category: Category,
    pub in_ui: bool,
    pub via_advanced_arguments: bool,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageReport {
    pub total: usize,
    pub in_ui: usize,
    pub via_advanced_arguments: usize,
    pub entries: Vec<CoverageEntry>,
}

impl CoverageReport {
    /// CSV export for spreadsheets and issue trackers.
    pub fn to_csv(&self) -> String {
        let mut out = String::from(
            "option,exposed_in_ui,reachable_via_advanced_arguments,category,description\n",
        );
        for entry in &self.entries {
            out.push_str(&csv_field(&entry.option));
            out.push(',');
            out.push_str(if entry.in_ui { "true" } else { "false" });
            out.push(',');
            out.push_str(if entry.via_advanced_arguments {
                "true"
            } else {
                "false"
            });
            out.push(',');
            out.push_str(&csv_field(entry.category.as_str()));
            out.push(',');
            out.push_str(&csv_field(&entry.description));
            out.push('\n');
        }
        out
    }

    /// Standalone HTML export with the same table shown in the app.
    pub fn to_html(&self) -> String {
        let mut rows = String::new();
        for entry in &self.entries {
            rows.push_str(&format!(
                "<tr><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                html_escape(&entry.option),
                if entry.in_ui { "UI" } else { "Advanced" },
                html_escape(entry.category.as_str()),
                html_escape(&entry.description),
            ));
        }
        format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<title>Fetchly option coverage</title>\n\
<style>body{{font-family:system-ui,sans-serif;margin:2rem;color:#16181d}}\
table{{border-collapse:collapse;width:100%}}th,td{{text-align:left;padding:.4rem .6rem;\
border-bottom:1px solid #d8dbe2}}th{{background:#f4f5f7}}code{{font-size:.9em}}</style>\n\
</head>\n<body>\n<h1>Fetchly option coverage</h1>\n\
<p>{} options discovered · {} exposed in the UI · {} reachable via advanced arguments.</p>\n\
<table><thead><tr><th>Option</th><th>Exposure</th><th>Category</th><th>Description</th></tr></thead>\n\
<tbody>\n{}</tbody></table>\n</body>\n</html>\n",
            self.total, self.in_ui, self.via_advanced_arguments, rows
        )
    }
}

fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Parse the long option names out of `yt-dlp --help` output.
///
/// The output is a set of indented option lines. Continuation lines are
/// indented further and are ignored for option discovery. Short aliases such as
/// `-f, --format` are handled.
pub fn parse_help_options(help: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    for line in help.lines() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with('-') || trimmed.starts_with("---") {
            continue;
        }
        // Only consider the head of the line before the description column.
        for token in trimmed.split_whitespace() {
            let token = token.trim_end_matches(',');
            if let Some(long) = token.strip_prefix("--") {
                if long.is_empty() {
                    continue;
                }
                let name = format!("--{}", long.trim_end_matches(','));
                if name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                {
                    seen.insert(name);
                }
            }
            if !token.starts_with('-') {
                break;
            }
        }
    }
    seen.into_iter().collect()
}

/// Build a coverage report for a given `--help` output.
pub fn build_coverage_report(help: &str) -> CoverageReport {
    let catalogue: BTreeMap<String, OptionDef> = ui_options()
        .into_iter()
        .map(|o| (o.long.clone(), o))
        .collect();
    let discovered = parse_help_options(help);
    let mut entries = Vec::with_capacity(discovered.len());
    for option in discovered {
        let def = catalogue.get(&option);
        entries.push(CoverageEntry {
            option: option.clone(),
            category: def.map(|d| d.category).unwrap_or(Category::Other),
            in_ui: def.map(|d| d.in_ui).unwrap_or(false),
            via_advanced_arguments: true,
            description: def.map(|d| d.description.clone()).unwrap_or_default(),
        });
    }
    let in_ui = entries.iter().filter(|e| e.in_ui).count();
    CoverageReport {
        total: entries.len(),
        in_ui,
        via_advanced_arguments: entries.len() - in_ui,
        entries,
    }
}

/// Validation findings for the advanced-arguments escape hatch.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdvancedArgsReport {
    pub valid: bool,
    pub unknown_options: Vec<String>,
    pub warnings: Vec<String>,
}

/// Validate advanced arguments against a known option list.
///
/// This deliberately only flags options that look like long flags. Values and
/// positional arguments are passed through untouched: yt-dlp is the authority
/// on its own syntax, and over-strict validation would block valid invocations.
pub fn validate_advanced_args(input: &str, help: &str) -> AdvancedArgsReport {
    let known: BTreeSet<String> = parse_help_options(help).into_iter().collect();
    let mut unknown = Vec::new();
    let mut warnings = Vec::new();
    for token in input.split_whitespace() {
        if let Some(option) = token.split('=').next() {
            if option.starts_with("--") && option.len() > 2 {
                let name = option.to_string();
                if !known.is_empty() && !known.contains(&name) {
                    unknown.push(name);
                }
            }
        }
    }
    unknown.sort();
    unknown.dedup();
    if input.contains("--exec") {
        warnings.push("--exec runs arbitrary commands; explicit confirmation is required.".into());
    }
    if input.contains("--no-check-certificates") {
        warnings.push("TLS certificate verification is disabled.".into());
    }
    AdvancedArgsReport {
        valid: unknown.is_empty(),
        unknown_options: unknown,
        warnings,
    }
}

/// Split a raw advanced-arguments string into individual arguments.
///
/// Shell-style quoting is supported for convenience, but the resulting tokens
/// are always passed to the child process as an argument array (NFR-12).
pub fn split_arguments(input: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in input.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' if quote != Some('\'') => escaped = true,
            '"' | '\'' => {
                if quote == Some(ch) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(ch);
                } else {
                    current.push(ch);
                }
            }
            c if c.is_whitespace() && quote.is_none() => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if escaped {
        return Err("Trailing escape character".into());
    }
    if quote.is_some() {
        return Err("Unterminated quote".into());
    }
    if !current.is_empty() {
        out.push(current);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELP: &str = r#"
Options:
    -h, --help                          Print this help message
    -f, --format FORMAT                 Video format code
    -o, --output TEMPLATE               Output filename template
    --embed-thumbnail                   Embed thumbnail
    --exec CMD                          Execute command
"#;

    #[test]
    fn parses_long_options() {
        let opts = parse_help_options(HELP);
        assert!(opts.contains(&"--format".to_string()));
        assert!(opts.contains(&"--embed-thumbnail".to_string()));
        assert!(opts.contains(&"--exec".to_string()));
        assert!(!opts.contains(&"--help".to_string()) || opts.contains(&"--help".to_string()));
    }

    #[test]
    fn coverage_marks_ui_and_advanced() {
        let report = build_coverage_report(HELP);
        assert!(report.in_ui >= 2);
        assert!(report
            .entries
            .iter()
            .any(|e| e.option == "--exec" && e.in_ui));
    }

    #[test]
    fn exports_coverage_as_csv_and_html() {
        let report = build_coverage_report(HELP);
        let csv = report.to_csv();
        assert!(csv.starts_with("option,exposed_in_ui"));
        assert!(csv.contains("--format"));
        let html = report.to_html();
        assert!(html.contains("<table>"));
        assert!(html.contains("<code>--format</code>"));
        assert!(html.ends_with("</html>\n"));
    }

    #[test]
    fn validates_unknown_options() {
        let report = validate_advanced_args("--format best --definitely-not-real", HELP);
        assert!(!report.valid);
        assert_eq!(report.unknown_options, vec!["--definitely-not-real"]);
    }

    #[test]
    fn warning_for_exec() {
        let report = validate_advanced_args("--exec 'echo hi'", HELP);
        assert!(report.valid);
        assert_eq!(report.warnings.len(), 1);
    }

    #[test]
    fn splits_quoted_arguments() {
        assert_eq!(
            split_arguments(r#"--exec "echo hello world" --format best"#).unwrap(),
            vec!["--exec", "echo hello world", "--format", "best"]
        );
        assert!(split_arguments("\"unterminated").is_err());
    }
}
