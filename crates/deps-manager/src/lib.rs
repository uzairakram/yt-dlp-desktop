//! Dependency discovery, version reporting, verified updates and rollback
//! (TD-3, TD-4, TD-5, TD-6, FR-15, NFR-13, NFR-27).

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use fetchly_core::options::{AppSettings, EngineMode};
use fetchly_core::paths;
use fetchly_core::process::run_capture;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ToolSource {
    Settings,
    Managed,
    Bundled,
    System,
}

impl ToolSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Settings => "Settings",
            Self::Managed => "Managed (per-user)",
            Self::Bundled => "Bundled",
            Self::System => "System",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolReport {
    pub name: String,
    pub path: Option<String>,
    pub version: Option<String>,
    pub source: Option<ToolSource>,
    pub available: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DependencyReport {
    pub ytdlp: ToolReport,
    pub ffmpeg: ToolReport,
    pub ffprobe: ToolReport,
    pub js_runtime: ToolReport,
    pub output_dir: String,
    pub managed_bin_dir: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ResolvedTools {
    pub ytdlp: Option<PathBuf>,
    pub ytdlp_source: Option<ToolSource>,
    pub ffmpeg: Option<PathBuf>,
    pub ffmpeg_source: Option<ToolSource>,
    pub ffprobe: Option<PathBuf>,
    pub js_runtime: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct DependencyManager {
    resource_dir: Option<PathBuf>,
}

impl DependencyManager {
    pub fn new(resource_dir: Option<PathBuf>) -> Self {
        Self { resource_dir }
    }

    fn managed_ytdlp_path(&self) -> PathBuf {
        let name = if cfg!(windows) {
            "yt-dlp.exe"
        } else {
            "yt-dlp"
        };
        paths::bin_dir().join(name)
    }

    pub fn resolve(&self, settings: &AppSettings) -> ResolvedTools {
        let (ytdlp, ytdlp_source) = self.resolve_ytdlp(settings);
        let (ffmpeg, ffmpeg_source) = self.resolve_ffmpeg(settings, "ffmpeg");
        let ffprobe = self.resolve_ffmpeg(settings, "ffprobe").0;
        let js_runtime = self.find_js_runtime().map(|(_, path)| path);
        ResolvedTools {
            ytdlp,
            ytdlp_source,
            ffmpeg,
            ffmpeg_source,
            ffprobe,
            js_runtime,
        }
    }

    fn resolve_ytdlp(&self, settings: &AppSettings) -> (Option<PathBuf>, Option<ToolSource>) {
        if !settings.ytdlp_path.trim().is_empty() {
            let path = PathBuf::from(&settings.ytdlp_path);
            if path.is_file() {
                return (Some(path), Some(ToolSource::Settings));
            }
        }
        let managed = self.managed_ytdlp_path();
        let bundled = self
            .resource_dir
            .as_ref()
            .map(|dir| dir.join(binary_name("yt-dlp")));
        match settings.engine_mode {
            EngineMode::Bundled => {
                if managed.is_file() {
                    return (Some(managed), Some(ToolSource::Managed));
                }
                if let Some(path) = bundled.filter(|p| p.is_file()) {
                    return (Some(path), Some(ToolSource::Bundled));
                }
                if let Some(path) = which("yt-dlp") {
                    return (Some(path), Some(ToolSource::System));
                }
            }
            EngineMode::System => {
                if let Some(path) = which("yt-dlp") {
                    return (Some(path), Some(ToolSource::System));
                }
                if managed.is_file() {
                    return (Some(managed), Some(ToolSource::Managed));
                }
                if let Some(path) = bundled.filter(|p| p.is_file()) {
                    return (Some(path), Some(ToolSource::Bundled));
                }
            }
        }
        (None, None)
    }

    fn resolve_ffmpeg(
        &self,
        settings: &AppSettings,
        name: &str,
    ) -> (Option<PathBuf>, Option<ToolSource>) {
        let configured = match name {
            "ffmpeg" => settings.ffmpeg_path.trim(),
            _ => {
                // ffprobe is expected next to ffmpeg.
                ""
            }
        };
        if !configured.is_empty() {
            let path = PathBuf::from(configured);
            if path.is_file() {
                if name == "ffmpeg" {
                    return (Some(path), Some(ToolSource::Settings));
                }
                let sibling = path.with_file_name(binary_name(name));
                if sibling.is_file() {
                    return (Some(sibling), Some(ToolSource::Settings));
                }
            }
        }
        if name == "ffprobe" {
            if let Some(ffmpeg) = self.resolve_ffmpeg(settings, "ffmpeg").0 {
                let sibling = ffmpeg.with_file_name(binary_name("ffprobe"));
                if sibling.is_file() {
                    return (Some(sibling), Some(ToolSource::Settings));
                }
            }
        }
        let managed = paths::bin_dir().join(binary_name(name));
        if managed.is_file() {
            return (Some(managed), Some(ToolSource::Managed));
        }
        if let Some(resource) = self.resource_dir.as_ref() {
            let bundled = resource.join(binary_name(name));
            if bundled.is_file() {
                return (Some(bundled), Some(ToolSource::Bundled));
            }
        }
        if let Some(path) = which(name) {
            return (Some(path), Some(ToolSource::System));
        }
        (None, None)
    }

    pub fn find_js_runtime(&self) -> Option<(&'static str, PathBuf)> {
        for name in ["deno", "node", "bun", "qjs"] {
            if let Some(path) = which(name) {
                return Some((name, path));
            }
        }
        None
    }

    pub async fn report(&self, settings: &AppSettings) -> DependencyReport {
        let resolved = self.resolve(settings);
        let ytdlp_future = async {
            match resolved.ytdlp.as_ref() {
                Some(path) => {
                    let version = tool_version(path, &["--version"], 20).await;
                    ToolReport {
                        name: "yt-dlp".into(),
                        path: Some(path.display().to_string()),
                        version,
                        source: resolved.ytdlp_source,
                        available: true,
                        note: String::new(),
                    }
                }
                None => ToolReport {
                    name: "yt-dlp".into(),
                    path: None,
                    version: None,
                    source: None,
                    available: false,
                    note: "Not found. Install it from Settings or choose a system installation."
                        .into(),
                },
            }
        };
        let ffmpeg_future = async {
            tool_report(
                "ffmpeg",
                resolved.ffmpeg.as_ref(),
                resolved.ffmpeg_source,
                &["-version"],
                20,
            )
            .await
        };
        let ffprobe_future = async {
            tool_report(
                "ffprobe",
                resolved.ffprobe.as_ref(),
                None,
                &["-version"],
                20,
            )
            .await
        };
        let js_future = async {
            match self.find_js_runtime() {
                Some((name, path)) => ToolReport {
                    name: name.into(),
                    path: Some(path.display().to_string()),
                    version: tool_version(&path, &["--version"], 20).await,
                    source: Some(ToolSource::System),
                    available: true,
                    note: "Used by some extractors (notably YouTube).".into(),
                },
                None => ToolReport {
                    name: "JavaScript runtime".into(),
                    path: None,
                    version: None,
                    source: None,
                    available: false,
                    note: "Some sites require Deno or Node.js. Install Deno for the best compatibility.".into(),
                },
            }
        };
        let (ytdlp, ffmpeg, ffprobe, js_runtime) =
            tokio::join!(ytdlp_future, ffmpeg_future, ffprobe_future, js_future);

        let mut warnings = Vec::new();
        if !ytdlp.available {
            warnings.push("yt-dlp is missing; downloads cannot start.".into());
        }
        if !ffmpeg.available {
            warnings.push(
                "ffmpeg is missing: merging separate streams, audio extraction and embedding are disabled."
                    .into(),
            );
        }
        if !js_runtime.available {
            warnings.push(
                "No JavaScript runtime found. YouTube support may be limited until Deno or Node.js is installed."
                    .into(),
            );
        }
        if let (Some(version), Some(minimum)) = (
            ytdlp.version.as_deref(),
            Some(settings.minimum_ytdlp_version.as_str()).filter(|s| !s.is_empty()),
        ) {
            if !version.is_empty() && is_version_newer(minimum, version) {
                warnings.push(format!(
                    "yt-dlp {version} is older than the configured minimum {minimum}."
                ));
            }
        }

        DependencyReport {
            ytdlp,
            ffmpeg,
            ffprobe,
            js_runtime,
            output_dir: settings.effective_output_dir().display().to_string(),
            managed_bin_dir: paths::bin_dir().display().to_string(),
            warnings,
        }
    }

    /// Install/update the managed standalone yt-dlp build with checksum
    /// verification, keeping the previous binary for rollback.
    pub async fn install_ytdlp(&self, channel: &str) -> Result<PathBuf> {
        let (base, asset) = release_urls(channel)?;
        let sums_url = format!("{base}/SHA2-256SUMS");
        let sums = reqwest::get(&sums_url)
            .await
            .with_context(|| format!("could not download checksums from {sums_url}"))?
            .error_for_status()?
            .text()
            .await?;
        let expected = sums
            .lines()
            .find(|line| {
                let name = line.split_whitespace().last().unwrap_or_default();
                name.trim_start_matches('*') == asset
            })
            .and_then(|line| line.split_whitespace().next())
            .ok_or_else(|| anyhow!("release does not publish a checksum for {asset}"))?
            .to_lowercase();

        let asset_url = format!("{base}/{asset}");
        let bytes = reqwest::get(&asset_url)
            .await
            .with_context(|| format!("could not download {asset_url}"))?
            .error_for_status()?
            .bytes()
            .await?;

        let actual = sha256_hex(&bytes);
        if actual != expected {
            bail!(
                "checksum mismatch for {asset}: expected {expected}, got {actual}. The download was discarded."
            );
        }

        paths::ensure_private_dir(&paths::bin_dir())?;
        paths::ensure_private_dir(&paths::backups_dir())?;
        let target = self.managed_ytdlp_path();
        if target.is_file() {
            let stamp = chrono_stamp();
            let backup = paths::backups_dir().join(format!("yt-dlp-{stamp}"));
            std::fs::copy(&target, &backup).ok();
        }
        let temp = target.with_extension(format!("download-{}", std::process::id()));
        std::fs::write(&temp, &bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::rename(&temp, &target)?;
        Ok(target)
    }

    /// Restore the most recent backup created by [`install_ytdlp`].
    pub fn rollback_ytdlp(&self) -> Result<PathBuf> {
        let mut backups: Vec<PathBuf> = std::fs::read_dir(paths::backups_dir())
            .context("no backups directory")?
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("yt-dlp-"))
                    .unwrap_or(false)
            })
            .collect();
        backups.sort();
        let latest = backups
            .pop()
            .ok_or_else(|| anyhow!("no yt-dlp backup is available"))?;
        let target = self.managed_ytdlp_path();
        paths::ensure_private_dir(&paths::bin_dir())?;
        std::fs::copy(&latest, &target)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::remove_file(&latest).ok();
        Ok(target)
    }

    /// Ask a self-updating yt-dlp installation to update itself. This fails for
    /// package-manager installations (Homebrew, apt, etc.), which is reported
    /// to the user instead of attempting privileged writes.
    pub async fn self_update_ytdlp(&self, binary: &Path, channel: &str) -> Result<String> {
        let target = format!("{channel}@latest");
        let output = run_capture(binary, &["--update-to", &target], Duration::from_secs(180))
            .await
            .map_err(|err| anyhow!(err.to_string()))?;
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        if !output.status.success() {
            bail!(
                "yt-dlp could not update itself (it may be managed by a package manager): {}",
                stderr.trim()
            );
        }
        Ok(stdout)
    }

    /// Check whether a newer yt-dlp release is available for the configured
    /// channel without downloading it. Returns `(installed, latest)`.
    pub async fn check_for_update(
        &self,
        settings: &AppSettings,
    ) -> Result<Option<(String, String)>> {
        let resolved = self.resolve(settings);
        let Some(binary) = resolved.ytdlp else {
            return Ok(None);
        };
        let Some(installed) = tool_version(&binary, &["--version"], 20).await else {
            return Ok(None);
        };
        let channel = if settings.update_channel.trim().is_empty() {
            "stable"
        } else {
            settings.update_channel.trim()
        };
        let latest = latest_ytdlp_version(channel).await?;
        Ok(is_version_newer(&latest, &installed).then_some((installed, latest)))
    }

    pub async fn update(&self, settings: &AppSettings) -> Result<String> {
        let resolved = self.resolve(settings);
        let binary = resolved
            .ytdlp
            .ok_or_else(|| anyhow!("yt-dlp was not found"))?;
        let channel = if settings.update_channel.trim().is_empty() {
            "stable"
        } else {
            settings.update_channel.trim()
        };
        let managed = binary.starts_with(paths::bin_dir());
        if managed {
            let path = self.install_ytdlp(channel).await?;
            Ok(format!("Installed yt-dlp to {}", path.display()))
        } else {
            let output = self.self_update_ytdlp(&binary, channel).await?;
            Ok(if output.trim().is_empty() {
                "yt-dlp update completed".into()
            } else {
                output
            })
        }
    }
}

async fn tool_report(
    name: &str,
    path: Option<&PathBuf>,
    source: Option<ToolSource>,
    version_args: &[&str],
    timeout_secs: u64,
) -> ToolReport {
    match path {
        Some(path) => ToolReport {
            name: name.into(),
            path: Some(path.display().to_string()),
            version: tool_version(path, version_args, timeout_secs).await,
            source,
            available: true,
            note: String::new(),
        },
        None => ToolReport {
            name: name.into(),
            path: None,
            version: None,
            source: None,
            available: false,
            note: format!("{name} was not found in Settings, the app's bin directory, or PATH."),
        },
    }
}

async fn tool_version(path: &Path, args: &[&str], timeout_secs: u64) -> Option<String> {
    let output = run_capture(path, args, Duration::from_secs(timeout_secs))
        .await
        .ok()?;
    let text = if output.stdout.is_empty() {
        String::from_utf8_lossy(&output.stderr).to_string()
    } else {
        String::from_utf8_lossy(&output.stdout).to_string()
    };
    parse_version(&text)
}

fn parse_version(text: &str) -> Option<String> {
    let first = text.lines().next()?.trim();
    if first.is_empty() {
        return None;
    }
    if let Some(rest) = first.strip_prefix("ffmpeg version ") {
        return Some(rest.split_whitespace().next()?.to_string());
    }
    if let Some(rest) = first.strip_prefix("ffprobe version ") {
        return Some(rest.split_whitespace().next()?.to_string());
    }
    Some(first.split_whitespace().next()?.to_string())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

pub fn verify_file_sha256(path: &Path, expected: &str) -> Result<bool> {
    let bytes = std::fs::read(path)?;
    Ok(sha256_hex(&bytes).eq_ignore_ascii_case(expected.trim()))
}

fn repo_for_channel(channel: &str) -> Result<&'static str> {
    match channel {
        "stable" | "" => Ok("yt-dlp/yt-dlp"),
        "nightly" => Ok("yt-dlp/yt-dlp-nightly-builds"),
        "master" => Ok("yt-dlp/yt-dlp-master-builds"),
        other => bail!("unknown yt-dlp update channel: {other}"),
    }
}

/// Query the GitHub releases API for the newest yt-dlp version on a channel.
pub async fn latest_ytdlp_version(channel: &str) -> Result<String> {
    let repo = repo_for_channel(channel)?;
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()?;
    let response = client
        .get(&url)
        .header(reqwest::header::USER_AGENT, "Fetchly")
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .with_context(|| format!("could not reach {url}"))?
        .error_for_status()?;
    let body = response.text().await?;
    let value: serde_json::Value = serde_json::from_str(&body)?;
    let tag = value
        .get("tag_name")
        .and_then(|value| value.as_str())
        .ok_or_else(|| anyhow!("release response did not include a tag name"))?;
    Ok(tag.trim().trim_start_matches('v').to_string())
}

/// Compare date-style yt-dlp version strings (for example `2026.11.23` or
/// `2026.11.23.123456`). Returns true when `latest` is strictly newer.
pub fn is_version_newer(latest: &str, installed: &str) -> bool {
    fn components(version: &str) -> Vec<u64> {
        version
            .trim()
            .trim_start_matches('v')
            .split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .filter_map(|part| part.parse::<u64>().ok())
            .collect()
    }
    let latest = components(latest);
    let installed = components(installed);
    !latest.is_empty() && latest > installed
}

fn release_urls(channel: &str) -> Result<(String, String)> {
    let repo = repo_for_channel(channel)?;
    let base = format!("https://github.com/{repo}/releases/latest/download");
    let asset = if cfg!(target_os = "macos") {
        "yt-dlp_macos"
    } else if cfg!(windows) {
        "yt-dlp.exe"
    } else if cfg!(target_arch = "aarch64") {
        "yt-dlp_linux_aarch64"
    } else {
        "yt-dlp_linux"
    };
    Ok((base, asset.to_string()))
}

fn binary_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// Minimal PATH lookup, avoiding an extra dependency.
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    #[allow(unused_mut)]
    let mut names = vec![binary_name(name)];
    #[cfg(windows)]
    {
        names = vec![
            format!("{name}.exe"),
            format!("{name}.cmd"),
            format!("{name}.bat"),
        ];
    }
    for dir in std::env::split_paths(&path) {
        for candidate in &names {
            let full = dir.join(candidate);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

fn chrono_stamp() -> String {
    chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ffmpeg_version() {
        assert_eq!(
            parse_version("ffmpeg version 8.0.1 Copyright (c) 2000-2025").as_deref(),
            Some("8.0.1")
        );
        assert_eq!(parse_version("2026.11.23").as_deref(), Some("2026.11.23"));
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn checksum_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("f");
        std::fs::write(&file, b"hello").unwrap();
        let hash = sha256_hex(b"hello");
        assert!(verify_file_sha256(&file, &hash).unwrap());
        assert!(!verify_file_sha256(&file, "deadbeef").unwrap());
    }

    #[test]
    fn which_finds_sh() {
        assert!(which("sh").is_some());
        assert!(which("definitely-not-a-real-binary-xyz").is_none());
    }

    #[test]
    fn resolves_system_tools() {
        let manager = DependencyManager::new(None);
        let settings = AppSettings::default();
        let resolved = manager.resolve(&settings);
        // yt-dlp and ffmpeg are present on the development machine.
        assert!(resolved.ytdlp.is_some());
        assert!(resolved.ffmpeg.is_some());
    }

    #[test]
    fn channel_assets_are_known() {
        let (base, asset) = release_urls("stable").unwrap();
        assert!(base.contains("yt-dlp/yt-dlp"));
        assert!(!asset.is_empty());
        assert!(release_urls("bogus").is_err());
    }

    #[test]
    fn compares_date_versions() {
        assert!(is_version_newer("2026.12.01", "2026.11.23"));
        assert!(is_version_newer("2026.12.01.123456", "2026.12.01"));
        assert!(!is_version_newer("2026.11.23", "2026.11.23"));
        assert!(!is_version_newer("2025.01.01", "2026.11.23"));
        assert!(!is_version_newer("", "2026.11.23"));
    }
}
