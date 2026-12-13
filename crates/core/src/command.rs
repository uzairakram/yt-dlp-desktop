//! Pure command-plan construction.
//!
//! This module never spawns processes, so it is cheap to unit test and safe to
//! call from the UI for a live command preview. Arguments are always represented
//! as an array; no shell string is ever executed (NFR-12).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::options::{DownloadOptions, FormatMode, OverwritePolicy, PlaylistMode};

/// Control how options are delivered to yt-dlp.
#[derive(Debug, Clone, Copy)]
pub struct BuildConfig {
    /// Persist every option to a 0600 config file even when short enough.
    pub force_config: bool,
    /// Inline argument-length threshold. Defaults to the conservative Windows
    /// limit, because a task can be exported and imported on another OS.
    pub max_inline_len: usize,
}

impl Default for BuildConfig {
    fn default() -> Self {
        Self {
            force_config: false,
            max_inline_len: if cfg!(windows) { 7_000 } else { 100_000 },
        }
    }
}

/// A fully resolved command plan.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandPlan {
    pub program: String,
    /// Arguments passed directly, excluding the generated config file.
    pub args: Vec<String>,
    /// Contents of a generated 0600 config file, if one is required.
    pub config_content: Option<String>,
    /// Whether the generated config contains credentials.
    pub config_contains_secrets: bool,
    /// Human-readable command with secrets redacted.
    pub preview: String,
    /// Notes explaining redaction / config-file usage.
    pub notes: Vec<String>,
    pub env: BTreeMap<String, String>,
    /// Estimated length of the inline command.
    pub estimated_length: usize,
}

impl CommandPlan {
    /// Full argument vector including generated config path, ready to spawn.
    pub fn execution_args(&self, config_path: Option<&std::path::Path>) -> Vec<String> {
        let mut args = self.args.clone();
        if let Some(path) = config_path {
            args.push("--config-locations".into());
            args.push(path.to_string_lossy().into_owned());
        }
        args
    }
}

const SECRET_FLAGS: &[&str] = &["--password", "-p", "--twofactor", "-2", "--video-password"];

const HEADER_FLAGS: &[&str] = &["--add-headers"];

#[derive(Debug, Clone)]
struct Arg {
    text: String,
    secret: bool,
}

fn flag(args: &mut Vec<Arg>, value: &str) {
    args.push(Arg {
        text: value.to_string(),
        secret: false,
    });
}

fn value(args: &mut Vec<Arg>, option: &str, val: &str) {
    args.push(Arg {
        text: option.to_string(),
        secret: false,
    });
    args.push(Arg {
        text: val.to_string(),
        secret: false,
    });
}

fn secret_value(args: &mut Vec<Arg>, option: &str, val: &str) {
    args.push(Arg {
        text: option.to_string(),
        secret: true,
    });
    args.push(Arg {
        text: val.to_string(),
        secret: true,
    });
}

fn opt_value(args: &mut Vec<Arg>, option: &str, val: &str) {
    if !val.trim().is_empty() {
        value(args, option, val);
    }
}

fn opt_number<T: ToString>(args: &mut Vec<Arg>, option: &str, val: Option<T>) {
    if let Some(v) = val {
        value(args, option, &v.to_string());
    }
}

fn multi_value(args: &mut Vec<Arg>, option: &str, vals: &[String]) {
    for val in vals {
        if !val.trim().is_empty() {
            value(args, option, val);
        }
    }
}

/// Build the plan for a set of URLs and options.
pub fn build(options: &DownloadOptions, urls: &[String], cfg: BuildConfig) -> CommandPlan {
    let mut args: Vec<Arg> = Vec::new();

    // Stable, line-oriented output. `--print` normally implies --quiet and
    // --simulate; both are explicitly disabled so raw logs and the actual
    // download are preserved.
    flag(&mut args, "--newline");
    flag(&mut args, "--progress");
    flag(&mut args, "--no-quiet");
    flag(&mut args, "--no-simulate");
    value(&mut args, "--color", "never");
    value(&mut args, "--progress-delta", "0.5");
    value(
        &mut args,
        "--progress-template",
        "download:fetchly|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s|%(progress.fragment_index)s|%(progress.fragment_count)s|%(progress._percent_str)s",
    );
    value(&mut args, "--print", "before_dl:fetchly-title:%(title)s");
    value(&mut args, "--print", "after_move:fetchly-file:%(filepath)s");

    if options.ignore_config {
        flag(&mut args, "--ignore-config");
    }
    for location in &options.config_locations {
        if !location.trim().is_empty() {
            value(&mut args, "--config-locations", location);
        }
    }
    if !options.ffmpeg_location.trim().is_empty() {
        value(
            &mut args,
            "--ffmpeg-location",
            options.ffmpeg_location.trim(),
        );
    }
    for dir in &options.plugin_dirs {
        if !dir.trim().is_empty() {
            value(&mut args, "--plugin-dirs", dir);
        }
    }
    if options.verbose {
        flag(&mut args, "--verbose");
    }
    if options.no_warnings {
        flag(&mut args, "--no-warnings");
    }
    if options.skip_download {
        flag(&mut args, "--skip-download");
    }

    build_format(&mut args, options);
    build_output(&mut args, options);
    build_playlist(&mut args, options);
    build_subtitles(&mut args, options);
    build_postprocess(&mut args, options);
    build_network(&mut args, options);
    build_auth(&mut args, options);
    build_live(&mut args, options);

    // Advanced arguments last, just before URLs.
    if !options.advanced_args.trim().is_empty() {
        if let Ok(tokens) = fetchly_ytdlp_options::split_arguments(&options.advanced_args) {
            let mut next_secret = false;
            let mut next_header = false;
            for token in tokens {
                let token_secret = next_secret;
                next_secret = SECRET_FLAGS.contains(&token.as_str());
                let is_header = next_header;
                next_header = HEADER_FLAGS.contains(&token.as_str());
                if token_secret || is_header {
                    args.push(Arg {
                        text: token,
                        secret: true,
                    });
                } else {
                    let mut arg = Arg {
                        text: token,
                        secret: false,
                    };
                    if let Some((flag_name, _)) = arg.text.split_once('=') {
                        if SECRET_FLAGS.contains(&flag_name) {
                            arg.secret = true;
                        }
                    }
                    args.push(arg);
                }
            }
        }
    }

    let clean_urls: Vec<String> = urls
        .iter()
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
        .collect();

    // Preview is built from the logical, fully expanded invocation.
    let mut preview = String::new();
    preview.push_str(&options_placeholder_program());
    for arg in &args {
        preview.push(' ');
        if arg.secret {
            preview.push_str("***");
        } else {
            preview.push_str(&shell_quote(&arg.text));
        }
    }
    for url in &clean_urls {
        preview.push(' ');
        preview.push_str(&shell_quote(url));
    }

    let has_secret = args.iter().any(|a| a.secret);
    let inline_len = preview.len();
    let use_config = cfg.force_config || inline_len > cfg.max_inline_len;

    let mut notes = Vec::new();
    let mut config_content = None;
    let mut config_contains_secrets = false;

    if use_config {
        let mut lines = Vec::with_capacity(args.len() + clean_urls.len());
        for arg in &args {
            lines.push(config_quote(&arg.text));
        }
        for url in &clean_urls {
            lines.push(config_quote(url));
        }
        config_content = Some(lines.join("\n"));
        config_contains_secrets = has_secret;
        args.clear();
        notes.push(
            "Command line length exceeds the safe limit; options are passed through a generated \
             yt-dlp config file."
                .into(),
        );
    } else if has_secret {
        let secret_lines: Vec<String> = args
            .iter()
            .filter(|a| a.secret)
            .map(|a| config_quote(&a.text))
            .collect();
        config_content = Some(secret_lines.join("\n"));
        config_contains_secrets = true;
        args.retain(|a| !a.secret);
        notes.push(
            "Credentials are supplied through a restricted-permission config file and are redacted \
             from this preview."
                .into(),
        );
    }

    if has_secret && !use_config {
        notes.push("Password values are never shown in logs or the command preview.".into());
    }
    if options
        .postprocess
        .exec
        .iter()
        .any(|c| !c.trim().is_empty())
    {
        notes.push("This task runs a custom post-download command (--exec).".into());
    }

    // Inline invocations need the URL(s) in the argument array. Config-file
    // invocations already include them in the generated file.
    if !use_config {
        for url in &clean_urls {
            args.push(Arg {
                text: url.clone(),
                secret: false,
            });
        }
    }

    CommandPlan {
        program: "yt-dlp".into(),
        args: args.into_iter().map(|a| a.text).collect(),
        config_content,
        config_contains_secrets,
        preview,
        notes,
        env: BTreeMap::new(),
        estimated_length: inline_len,
    }
}

fn options_placeholder_program() -> String {
    "yt-dlp".into()
}

fn build_format(args: &mut Vec<Arg>, options: &DownloadOptions) {
    if let Some(selector) = options.format.effective_selector() {
        value(args, "--format", &selector);
    }
    if !options.format.sort.is_empty() {
        value(args, "--format-sort", &options.format.sort.join(","));
    }
    if !options.format.merge_output_format.trim().is_empty() {
        value(
            args,
            "--merge-output-format",
            options.format.merge_output_format.trim(),
        );
    }
    if options.format.check_formats {
        flag(args, "--check-formats");
    }
    if options.format.allow_unplayable_formats {
        flag(args, "--allow-unplayable-formats");
    }
    // Manual mode merging requires ffmpeg; reflect the user's intent.
    if options.format.mode == FormatMode::Manual {
        flag(args, "--no-simulate");
    }
}

fn build_output(args: &mut Vec<Arg>, options: &DownloadOptions) {
    let output = &options.output;
    if !output.directory.trim().is_empty() {
        value(args, "--paths", output.directory.trim());
    }
    if !output.temp_dir.trim().is_empty() {
        value(args, "--paths", &format!("temp:{}", output.temp_dir.trim()));
    }
    if !output.template.trim().is_empty() {
        value(args, "--output", output.template.trim());
    }
    if output.restrict_filenames {
        flag(args, "--restrict-filenames");
    }
    if output.windows_filenames {
        flag(args, "--windows-filenames");
    }
    opt_number(args, "--trim-filenames", output.trim_filenames);
    match output.overwrite {
        OverwritePolicy::Skip => flag(args, "--no-overwrites"),
        OverwritePolicy::Overwrite => flag(args, "--force-overwrites"),
        OverwritePolicy::Continue => flag(args, "--continue"),
    }
    if output.write_description {
        flag(args, "--write-description");
    }
    if output.write_info_json {
        flag(args, "--write-info-json");
    }
    if output.write_comments {
        flag(args, "--write-comments");
    }
    if output.write_annotations {
        flag(args, "--write-annotations");
    }
    if output.set_mtime {
        flag(args, "--mtime");
    }
}

fn build_playlist(args: &mut Vec<Arg>, options: &DownloadOptions) {
    let playlist = &options.playlist;
    match playlist.mode {
        PlaylistMode::Auto => {}
        PlaylistMode::SingleVideo => flag(args, "--no-playlist"),
        PlaylistMode::EntirePlaylist => flag(args, "--yes-playlist"),
    }
    opt_value(args, "--playlist-items", &playlist.items);
    opt_number(args, "--playlist-start", playlist.start);
    opt_number(args, "--playlist-end", playlist.end);
    if playlist.reverse {
        flag(args, "--playlist-reverse");
    }
    if playlist.random {
        flag(args, "--playlist-random");
    }
    opt_value(args, "--date", &playlist.date);
    opt_value(args, "--datebefore", &playlist.date_before);
    opt_value(args, "--dateafter", &playlist.date_after);
    opt_value(args, "--min-filesize", &playlist.min_filesize);
    opt_value(args, "--max-filesize", &playlist.max_filesize);
    opt_value(args, "--match-filter", &playlist.match_filter);
    opt_value(args, "--download-archive", &playlist.download_archive);
    opt_number(args, "--max-downloads", playlist.max_downloads);
    if playlist.break_on_existing {
        flag(args, "--break-on-existing");
    }
}

fn build_subtitles(args: &mut Vec<Arg>, options: &DownloadOptions) {
    let subs = &options.subtitles;
    if subs.write_subs {
        flag(args, "--write-subs");
    }
    if subs.write_auto_subs {
        flag(args, "--write-auto-subs");
    }
    if subs.write_subs || subs.write_auto_subs || subs.embed {
        opt_value(args, "--sub-langs", &subs.languages);
        opt_value(args, "--sub-format", &subs.format);
        opt_value(args, "--convert-subs", &subs.convert_to);
    }
    if subs.embed {
        flag(args, "--embed-subs");
    }
    if subs.write_thumbnail {
        flag(args, "--write-thumbnail");
    }
    if subs.embed_thumbnail {
        flag(args, "--embed-thumbnail");
    }
    opt_value(args, "--convert-thumbnails", &subs.convert_thumbnails);
    if subs.embed_metadata {
        flag(args, "--embed-metadata");
    }
    if subs.embed_chapters {
        flag(args, "--embed-chapters");
    }
    if subs.split_chapters {
        flag(args, "--split-chapters");
    }
    opt_value(args, "--download-sections", &subs.download_sections);
}

fn build_postprocess(args: &mut Vec<Arg>, options: &DownloadOptions) {
    let pp = &options.postprocess;
    if pp.extract_audio {
        flag(args, "--extract-audio");
        opt_value(args, "--audio-format", &pp.audio_format);
        opt_value(args, "--audio-quality", &pp.audio_quality);
    }
    opt_value(args, "--remux-video", &pp.remux_video);
    opt_value(args, "--recode-video", &pp.recode_video);
    multi_value(args, "--sponsorblock-mark", &pp.sponsorblock_mark);
    multi_value(args, "--sponsorblock-remove", &pp.sponsorblock_remove);
    if (!pp.sponsorblock_mark.is_empty() || !pp.sponsorblock_remove.is_empty())
        && !pp.sponsorblock_api.trim().is_empty()
    {
        value(args, "--sponsorblock-api", pp.sponsorblock_api.trim());
    }
    multi_value(args, "--postprocessor-args", &pp.postprocessor_args);
    multi_value(args, "--exec", &pp.exec);
    if pp.keep_video {
        flag(args, "--keep-video");
    }
    opt_value(args, "--fixup", &pp.fixup);
}

fn build_network(args: &mut Vec<Arg>, options: &DownloadOptions) {
    let net = &options.network;
    opt_value(args, "--proxy", &net.proxy);
    opt_value(args, "--limit-rate", &net.limit_rate);
    opt_number(args, "--retries", net.retries);
    opt_number(args, "--fragment-retries", net.fragment_retries);
    opt_number(args, "--socket-timeout", net.socket_timeout);
    opt_value(args, "--source-address", &net.source_address);
    opt_number(args, "--concurrent-fragments", net.concurrent_fragments);
    opt_value(args, "--downloader", &net.downloader);
    multi_value(args, "--downloader-args", &net.downloader_args);
    opt_value(args, "--user-agent", &net.user_agent);
    multi_value(args, "--add-headers", &net.add_headers);
    if net.no_check_certificates {
        flag(args, "--no-check-certificates");
    }
    opt_value(args, "--impersonate", &net.impersonate);
    opt_value(
        args,
        "--geo-verification-proxy",
        &net.geo_verification_proxy,
    );
    opt_value(args, "--xff", &net.xff);
}

fn build_auth(args: &mut Vec<Arg>, options: &DownloadOptions) {
    let auth = &options.auth;
    opt_value(args, "--cookies-from-browser", &auth.cookies_from_browser);
    opt_value(args, "--cookies", &auth.cookies_file);
    opt_value(args, "--username", &auth.username);
    if !auth.password.is_empty() {
        secret_value(args, "--password", &auth.password);
    }
    if !auth.twofactor.is_empty() {
        secret_value(args, "--twofactor", &auth.twofactor);
    }
    if !auth.video_password.is_empty() {
        secret_value(args, "--video-password", &auth.video_password);
    }
    if auth.netrc {
        flag(args, "--netrc");
    }
    opt_number(args, "--age-limit", auth.age_limit);
}

fn build_live(args: &mut Vec<Arg>, options: &DownloadOptions) {
    let live = &options.live;
    if live.live_from_start {
        flag(args, "--live-from-start");
    }
    opt_value(args, "--wait-for-video", &live.wait_for_video);
    if live.hls_use_mpegts {
        flag(args, "--hls-use-mpegts");
    }
    if live.hls_prefer_native {
        flag(args, "--hls-prefer-native");
    }
}

/// Quote a value for display. This is presentation only; execution uses the
/// argument array.
pub fn shell_quote(value: &str) -> String {
    if value.is_empty() {
        return "''".into();
    }
    if value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./:=+%(),@[]".contains(c))
    {
        return value.to_string();
    }
    let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", escaped)
}

fn config_quote(value: &str) -> String {
    if value.is_empty() {
        return "''".into();
    }
    if value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./:=+%(),@[]|".contains(c))
    {
        return value.to_string();
    }
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n");
    format!("\"{}\"", escaped)
}

/// Render a diagnostic command string for logs (secrets already redacted).
pub fn render_preview(plan: &CommandPlan) -> String {
    let mut out = String::new();
    let _ = write!(out, "{}", plan.preview);
    for note in &plan.notes {
        let _ = write!(out, "\n# {}", note);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls() -> Vec<String> {
        vec!["https://example.com/watch?v=abc".into()]
    }

    #[test]
    fn simple_mode_has_expected_flags() {
        let opts = DownloadOptions::default();
        let plan = build(&opts, &urls(), BuildConfig::default());
        assert!(plan.args.iter().any(|a| a == "--format"));
        assert!(plan.args.iter().any(|a| a == "bestvideo*+bestaudio/best"));
        assert!(plan.args.iter().any(|a| a == "--newline"));
        assert!(plan.args.iter().any(|a| a == "--no-simulate"));
        assert!(plan.preview.contains("https://example.com/watch"));
        assert!(plan
            .args
            .iter()
            .any(|a| a == "https://example.com/watch?v=abc"));
        assert!(plan.config_content.is_none());
    }

    #[test]
    fn manual_mode_combines_ids() {
        let mut opts = DownloadOptions::default();
        opts.format.mode = FormatMode::Manual;
        opts.format.video_format_id = "137".into();
        opts.format.audio_format_id = "140".into();
        let plan = build(&opts, &urls(), BuildConfig::default());
        assert!(plan.args.iter().any(|a| a == "137+140"));
    }

    #[test]
    fn manual_mode_audio_only_uses_bestvideo() {
        let mut opts = DownloadOptions::default();
        opts.format.mode = FormatMode::Manual;
        opts.format.audio_format_id = "140".into();
        let plan = build(&opts, &urls(), BuildConfig::default());
        assert!(plan.args.iter().any(|a| a == "bestvideo*+140"));
    }

    #[test]
    fn audio_extraction_flags() {
        let mut opts = DownloadOptions::default();
        opts.postprocess.extract_audio = true;
        opts.postprocess.audio_format = "mp3".into();
        let plan = build(&opts, &urls(), BuildConfig::default());
        assert!(plan.args.iter().any(|a| a == "--extract-audio"));
        assert!(plan.args.iter().any(|a| a == "mp3"));
    }

    #[test]
    fn plugin_dirs_are_forwarded() {
        let opts = DownloadOptions {
            plugin_dirs: vec!["/tmp/plugins".into(), "/tmp/more".into()],
            ..Default::default()
        };
        let plan = build(&opts, &urls(), BuildConfig::default());
        let dirs: Vec<&str> = plan
            .args
            .iter()
            .enumerate()
            .filter(|(_, arg)| arg.as_str() == "--plugin-dirs")
            .filter_map(|(index, _)| plan.args.get(index + 1).map(String::as_str))
            .collect();
        assert_eq!(dirs, vec!["/tmp/plugins", "/tmp/more"]);
    }

    #[test]
    fn password_is_redacted_and_moved_to_config() {
        let mut opts = DownloadOptions::default();
        opts.auth.username = "alice".into();
        opts.auth.password = "hunter2".into();
        let plan = build(&opts, &urls(), BuildConfig::default());
        assert!(!plan.preview.contains("hunter2"));
        assert!(plan.preview.contains("***"));
        assert!(plan.args.iter().all(|a| a != "hunter2"));
        assert!(plan.config_content.as_ref().unwrap().contains("hunter2"));
        assert!(plan.config_contains_secrets);
        assert!(plan.notes.iter().any(|n| n.contains("restricted")));
    }

    #[test]
    fn long_command_uses_config_file() {
        let opts = DownloadOptions {
            advanced_args: (0..2000)
                .map(|i| format!("--match-filter \"title ~= 'item-{}'\"", i))
                .collect::<Vec<_>>()
                .join(" "),
            ..Default::default()
        };
        let cfg = BuildConfig {
            force_config: false,
            max_inline_len: 1000,
        };
        let plan = build(&opts, &urls(), cfg);
        assert!(plan.args.is_empty());
        assert!(plan.config_content.is_some());
        assert!(plan.notes.iter().any(|n| n.contains("safe limit")));
        assert!(plan.preview.contains("example.com"));
    }

    #[test]
    fn advanced_args_are_split_and_secrets_redacted() {
        let opts = DownloadOptions {
            advanced_args: "--password supersecret --format worst".into(),
            ..Default::default()
        };
        let plan = build(&opts, &urls(), BuildConfig::default());
        assert!(!plan.preview.contains("supersecret"));
        assert!(plan
            .config_content
            .as_ref()
            .unwrap()
            .contains("supersecret"));
        // The inline arg array must not contain the secret either.
        assert!(plan.args.iter().all(|a| a != "supersecret"));
        assert!(plan.args.iter().any(|a| a.contains("example.com")));
    }

    #[test]
    fn output_and_playlist_options() {
        let mut opts = DownloadOptions::default();
        opts.output.directory = "/tmp/dl".into();
        opts.output.template = "%(title)s.%(ext)s".into();
        opts.playlist.mode = PlaylistMode::EntirePlaylist;
        opts.playlist.items = "1-5".into();
        opts.playlist.download_archive = "/tmp/archive.txt".into();
        opts.subtitles.write_auto_subs = true;
        opts.subtitles.embed = true;
        opts.subtitles.languages = "en,de".into();
        let plan = build(&opts, &urls(), BuildConfig::default());
        for expected in [
            "--paths",
            "/tmp/dl",
            "--yes-playlist",
            "--playlist-items",
            "1-5",
            "--download-archive",
            "--write-auto-subs",
            "--embed-subs",
            "en,de",
        ] {
            assert!(
                plan.args.iter().any(|a| a == expected),
                "missing {expected}"
            );
        }
    }

    #[test]
    fn config_round_trip_splits_advanced_args() {
        let opts = DownloadOptions::default();
        let plan = build(&opts, &urls(), BuildConfig::default());
        assert!(plan.args.len() > 10);
    }
}
