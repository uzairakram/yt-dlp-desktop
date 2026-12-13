//! Typed model for the yt-dlp options exposed by the app.
//!
//! The model serialises with camelCase keys so the Tauri/React front end can
//! use it directly. Every field has a default, which keeps persisted tasks
//! readable across app upgrades.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum FormatMode {
    #[default]
    Simple,
    Manual,
    Advanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PlaylistMode {
    #[default]
    Auto,
    SingleVideo,
    EntirePlaylist,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum OverwritePolicy {
    Skip,
    Overwrite,
    #[default]
    Continue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    Light,
    Dark,
    #[default]
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum EngineMode {
    #[default]
    Bundled,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FormatOptions {
    pub mode: FormatMode,
    /// Selector used in simple mode.
    pub simple_selector: String,
    /// Video format id for manual mode (empty means best).
    pub video_format_id: String,
    /// Audio format id for manual mode (empty means best).
    pub audio_format_id: String,
    /// Free-form selector for advanced mode.
    pub selector: String,
    /// Fields for `--format-sort`, in priority order.
    pub sort: Vec<String>,
    pub merge_output_format: String,
    pub check_formats: bool,
    pub allow_unplayable_formats: bool,
}

impl Default for FormatOptions {
    fn default() -> Self {
        Self {
            mode: FormatMode::Simple,
            simple_selector: "bestvideo*+bestaudio/best".into(),
            video_format_id: String::new(),
            audio_format_id: String::new(),
            selector: String::new(),
            sort: Vec::new(),
            merge_output_format: "mp4".into(),
            check_formats: false,
            allow_unplayable_formats: false,
        }
    }
}

impl FormatOptions {
    /// Effective `-f` expression for the selected mode.
    pub fn effective_selector(&self) -> Option<String> {
        match self.mode {
            FormatMode::Simple => {
                Some(self.simple_selector.trim().to_string()).filter(|s| !s.is_empty())
            }
            FormatMode::Manual => {
                let video = self.video_format_id.trim();
                let audio = self.audio_format_id.trim();
                match (video.is_empty(), audio.is_empty()) {
                    (true, true) => Some("bestvideo*+bestaudio/best".into()),
                    (false, true) => Some(video.to_string()),
                    (true, false) => Some(format!("bestvideo*+{}", audio)),
                    (false, false) => Some(format!("{}+{}", video, audio)),
                }
            }
            FormatMode::Advanced => {
                Some(self.selector.trim().to_string()).filter(|s| !s.is_empty())
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OutputOptions {
    pub directory: String,
    pub template: String,
    pub restrict_filenames: bool,
    pub windows_filenames: bool,
    pub trim_filenames: Option<u32>,
    pub overwrite: OverwritePolicy,
    pub temp_dir: String,
    pub write_description: bool,
    pub write_info_json: bool,
    pub write_comments: bool,
    pub write_annotations: bool,
    pub set_mtime: bool,
}

impl Default for OutputOptions {
    fn default() -> Self {
        Self {
            directory: String::new(),
            template: "%(title)s [%(id)s].%(ext)s".into(),
            restrict_filenames: false,
            windows_filenames: false,
            trim_filenames: None,
            overwrite: OverwritePolicy::Continue,
            temp_dir: String::new(),
            write_description: false,
            write_info_json: false,
            write_comments: false,
            write_annotations: false,
            set_mtime: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlaylistOptions {
    pub mode: PlaylistMode,
    pub items: String,
    pub start: Option<u32>,
    pub end: Option<u32>,
    pub reverse: bool,
    pub random: bool,
    pub date: String,
    pub date_before: String,
    pub date_after: String,
    pub min_filesize: String,
    pub max_filesize: String,
    pub match_filter: String,
    pub download_archive: String,
    pub max_downloads: Option<u32>,
    pub break_on_existing: bool,
}

impl Default for PlaylistOptions {
    fn default() -> Self {
        Self {
            mode: PlaylistMode::Auto,
            items: String::new(),
            start: None,
            end: None,
            reverse: false,
            random: false,
            date: String::new(),
            date_before: String::new(),
            date_after: String::new(),
            min_filesize: String::new(),
            max_filesize: String::new(),
            match_filter: String::new(),
            download_archive: String::new(),
            max_downloads: None,
            break_on_existing: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SubtitleOptions {
    pub write_subs: bool,
    pub write_auto_subs: bool,
    pub languages: String,
    pub format: String,
    pub convert_to: String,
    pub embed: bool,
    pub write_thumbnail: bool,
    pub embed_thumbnail: bool,
    pub convert_thumbnails: String,
    pub embed_metadata: bool,
    pub embed_chapters: bool,
    pub split_chapters: bool,
    pub download_sections: String,
}

impl Default for SubtitleOptions {
    fn default() -> Self {
        Self {
            write_subs: false,
            write_auto_subs: false,
            languages: "en".into(),
            format: String::new(),
            convert_to: String::new(),
            embed: false,
            write_thumbnail: false,
            embed_thumbnail: false,
            convert_thumbnails: String::new(),
            embed_metadata: false,
            embed_chapters: false,
            split_chapters: false,
            download_sections: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PostProcessOptions {
    pub extract_audio: bool,
    pub audio_format: String,
    pub audio_quality: String,
    pub remux_video: String,
    pub recode_video: String,
    pub sponsorblock_mark: Vec<String>,
    pub sponsorblock_remove: Vec<String>,
    pub sponsorblock_api: String,
    pub postprocessor_args: Vec<String>,
    pub exec: Vec<String>,
    pub keep_video: bool,
    pub fixup: String,
}

impl Default for PostProcessOptions {
    fn default() -> Self {
        Self {
            extract_audio: false,
            audio_format: "mp3".into(),
            audio_quality: "0".into(),
            remux_video: String::new(),
            recode_video: String::new(),
            sponsorblock_mark: Vec::new(),
            sponsorblock_remove: Vec::new(),
            sponsorblock_api: "https://sponsor.ajay.app".into(),
            postprocessor_args: Vec::new(),
            exec: Vec::new(),
            keep_video: false,
            fixup: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NetworkOptions {
    pub proxy: String,
    pub limit_rate: String,
    pub retries: Option<u32>,
    pub fragment_retries: Option<u32>,
    pub socket_timeout: Option<u32>,
    pub source_address: String,
    pub concurrent_fragments: Option<u32>,
    pub downloader: String,
    pub downloader_args: Vec<String>,
    pub user_agent: String,
    pub add_headers: Vec<String>,
    pub no_check_certificates: bool,
    pub impersonate: String,
    pub geo_verification_proxy: String,
    pub xff: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AuthOptions {
    pub cookies_from_browser: String,
    pub cookies_file: String,
    pub username: String,
    /// Never persisted to the database or settings; hydrated from the OS
    /// keychain by the app before a task runs.
    #[serde(skip_serializing)]
    pub password: String,
    #[serde(skip_serializing)]
    pub twofactor: String,
    #[serde(skip_serializing)]
    pub video_password: String,
    /// Keychain account whose secret is attached as the password when the
    /// task starts. The account name is not itself secret.
    pub credential_account: String,
    pub netrc: bool,
    pub age_limit: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LiveOptions {
    pub live_from_start: bool,
    pub wait_for_video: String,
    pub hls_use_mpegts: bool,
    pub hls_prefer_native: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DownloadOptions {
    pub format: FormatOptions,
    pub output: OutputOptions,
    pub playlist: PlaylistOptions,
    pub subtitles: SubtitleOptions,
    pub postprocess: PostProcessOptions,
    pub network: NetworkOptions,
    pub auth: AuthOptions,
    pub live: LiveOptions,
    /// Raw yt-dlp arguments appended after generated options.
    pub advanced_args: String,
    /// Metadata/subtitle-only tasks (the "Subtitles only" preset).
    pub skip_download: bool,
    pub ffmpeg_location: String,
    pub config_locations: Vec<String>,
    pub ignore_config: bool,
    pub plugin_dirs: Vec<String>,
    pub verbose: bool,
    pub no_warnings: bool,
}

impl DownloadOptions {
    /// Ensure the password fields are empty before serialising options into
    /// task/history rows. Secrets belong in the OS keychain.
    pub fn without_secrets(mut self) -> Self {
        self.auth.password.clear();
        self.auth.twofactor.clear();
        self.auth.video_password.clear();
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppSettings {
    pub engine_mode: EngineMode,
    pub ytdlp_path: String,
    pub ffmpeg_path: String,
    pub output_dir: String,
    pub temp_dir: String,
    pub concurrency: usize,
    pub theme: Theme,
    pub proxy: String,
    pub rate_limit: String,
    pub notify_on_complete: bool,
    pub check_ytdlp_updates: bool,
    pub minimum_ytdlp_version: String,
    pub update_channel: String,
    pub language: String,
    pub plugin_dirs: Vec<String>,
    pub clipboard_monitor: bool,
    pub sell_message: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            engine_mode: EngineMode::Bundled,
            ytdlp_path: String::new(),
            ffmpeg_path: String::new(),
            output_dir: String::new(),
            temp_dir: String::new(),
            concurrency: 2,
            theme: Theme::System,
            proxy: String::new(),
            rate_limit: String::new(),
            notify_on_complete: true,
            check_ytdlp_updates: true,
            minimum_ytdlp_version: "2025.01.01".into(),
            update_channel: "stable".into(),
            language: "en".into(),
            plugin_dirs: Vec::new(),
            clipboard_monitor: false,
            sell_message: String::new(),
        }
    }
}

impl AppSettings {
    pub fn effective_output_dir(&self) -> std::path::PathBuf {
        if self.output_dir.trim().is_empty() {
            crate::paths::default_download_dir()
        } else {
            std::path::PathBuf::from(&self.output_dir)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_secrets_clears_passwords_but_keeps_account() {
        let mut options = DownloadOptions::default();
        options.auth.password = "hunter2".into();
        options.auth.twofactor = "123456".into();
        options.auth.video_password = "video".into();
        options.auth.credential_account = "site:example.com".into();
        let redacted = options.without_secrets();
        assert!(redacted.auth.password.is_empty());
        assert!(redacted.auth.twofactor.is_empty());
        assert!(redacted.auth.video_password.is_empty());
        assert_eq!(redacted.auth.credential_account, "site:example.com");
    }
}
