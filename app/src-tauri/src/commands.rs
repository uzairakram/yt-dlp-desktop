//! Tauri commands: the thin, capability-scoped boundary between the web UI and
//! the UI-independent core (NFR-14).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::State;

use fetchly_core::metadata::{fetch_metadata as fetch_media, MediaMetadata};
use fetchly_core::options::DownloadOptions;
use fetchly_core::paths;
use fetchly_core::queue::NewTask;
use fetchly_core::secrets;
use fetchly_core::task::{HistoryEntry, Task};
use fetchly_core::{builtin_presets, AppSettings, Preset};
use fetchly_deps::{DependencyManager, DependencyReport};
use fetchly_ytdlp_options::{AdvancedArgsReport, CoverageReport};

use crate::{error_string, AppState};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub settings: AppSettings,
    pub tasks: Vec<Task>,
    pub history: Vec<HistoryEntry>,
    pub presets: Vec<Preset>,
    pub app_version: String,
    pub platform: String,
    pub output_dir: String,
    pub managed_bin_dir: String,
}

#[tauri::command]
pub fn get_bootstrap(state: State<'_, AppState>) -> Result<Bootstrap, String> {
    let settings = state.core.settings_snapshot();
    Ok(Bootstrap {
        tasks: state.core.queue.list_tasks().map_err(error_string)?,
        history: state.core.queue.history(300, 0).map_err(error_string)?,
        presets: state.core.presets.list(),
        app_version: env!("CARGO_PKG_VERSION").into(),
        platform: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        output_dir: settings.effective_output_dir().display().to_string(),
        managed_bin_dir: paths::bin_dir().display().to_string(),
        settings,
    })
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.core.settings_snapshot()
}

#[tauri::command]
pub fn save_settings(
    state: State<'_, AppState>,
    mut settings: AppSettings,
) -> Result<AppSettings, String> {
    settings.concurrency = settings.concurrency.clamp(1, 16);
    if settings.output_dir.trim().is_empty() {
        settings.output_dir = paths::default_download_dir().display().to_string();
    }
    let output_dir = PathBuf::from(&settings.output_dir);
    paths::ensure_private_dir(&output_dir).map_err(error_string)?;
    state
        .core
        .save_settings(settings.clone())
        .map_err(error_string)?;

    let resolved = state.deps.resolve(&settings);
    if let Some(ytdlp) = resolved.ytdlp {
        state.core.update_tools(ytdlp, resolved.ffmpeg);
    }
    Ok(settings)
}

#[tauri::command]
pub fn reset_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    let defaults = AppSettings {
        output_dir: paths::default_download_dir().display().to_string(),
        ..AppSettings::default()
    };
    state
        .core
        .save_settings(defaults.clone())
        .map_err(error_string)?;
    Ok(defaults)
}

#[tauri::command]
pub async fn get_dependencies(state: State<'_, AppState>) -> Result<DependencyReport, String> {
    let manager = state.deps.clone();
    let settings = state.core.settings_snapshot();
    let report = manager.report(&settings).await;
    let resolved = manager.resolve(&settings);
    if let Some(ytdlp) = resolved.ytdlp {
        state.core.update_tools(ytdlp, resolved.ffmpeg);
    }
    Ok(report)
}

#[tauri::command]
pub async fn update_ytdlp(state: State<'_, AppState>, channel: String) -> Result<String, String> {
    let manager: DependencyManager = state.deps.clone();
    let mut settings = state.core.settings_snapshot();
    settings.update_channel = channel;
    state
        .core
        .save_settings(settings.clone())
        .map_err(error_string)?;
    let message = manager.update(&settings).await.map_err(error_string)?;
    let resolved = manager.resolve(&settings);
    if let Some(ytdlp) = resolved.ytdlp {
        state.core.update_tools(ytdlp, resolved.ffmpeg);
    }
    Ok(message)
}

#[tauri::command]
pub fn rollback_ytdlp(state: State<'_, AppState>) -> Result<String, String> {
    let manager = state.deps.clone();
    let path = manager.rollback_ytdlp().map_err(error_string)?;
    state.core.update_tools(
        path.clone(),
        manager.resolve(&state.core.settings_snapshot()).ffmpeg,
    );
    Ok(format!("Restored {}", path.display()))
}

#[tauri::command]
pub async fn fetch_metadata(
    state: State<'_, AppState>,
    url: String,
    cookies_from_browser: Option<String>,
    proxy: Option<String>,
) -> Result<MediaMetadata, String> {
    let ytdlp = state.core.ytdlp_path();
    let settings = state.core.settings_snapshot();
    let proxy = proxy.filter(|value| !value.trim().is_empty()).or_else(|| {
        let configured = settings.proxy.trim();
        (!configured.is_empty()).then(|| configured.to_string())
    });
    fetch_media(
        &ytdlp,
        &url,
        cookies_from_browser.as_deref(),
        proxy.as_deref(),
        &[],
    )
    .await
    .map_err(error_string)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewRequest {
    pub urls: Vec<String>,
    pub options: DownloadOptions,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewResponse {
    pub preview: String,
    pub notes: Vec<String>,
    pub uses_config: bool,
    pub estimated_length: usize,
}

#[tauri::command]
pub fn command_preview(state: State<'_, AppState>, request: PreviewRequest) -> PreviewResponse {
    let plan = state
        .core
        .queue
        .preview_command(&request.urls, &request.options);
    PreviewResponse {
        preview: fetchly_core::command::render_preview(&plan),
        notes: plan.notes,
        uses_config: plan.config_content.is_some(),
        estimated_length: plan.estimated_length,
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSummary {
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    pub site: Option<String>,
    pub playlist_index: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueDownload {
    pub urls: Vec<String>,
    pub options: DownloadOptions,
    pub preset_id: Option<String>,
    pub metadata: Option<MediaSummary>,
    #[serde(default)]
    pub confirm_exec: bool,
}

#[tauri::command]
pub fn enqueue_download(
    state: State<'_, AppState>,
    request: EnqueueDownload,
) -> Result<Vec<Task>, String> {
    if request.urls.is_empty() {
        return Err("Enter at least one URL.".into());
    }
    if !request.options.postprocess.exec.is_empty() && !request.confirm_exec {
        return Err(
            "This task runs a custom --exec command. Confirm it in the UI before starting.".into(),
        );
    }
    let mut created = Vec::new();
    for (index, url) in request.urls.iter().enumerate() {
        let metadata = if index == 0 {
            request.metadata.as_ref()
        } else {
            None
        };
        let task = state
            .core
            .queue
            .enqueue(NewTask {
                url: url.clone(),
                options: request.options.clone(),
                preset_id: request.preset_id.clone(),
                title: metadata.and_then(|m| m.title.clone()),
                thumbnail: metadata.and_then(|m| m.thumbnail.clone()),
                site: metadata.and_then(|m| m.site.clone()),
                playlist_index: metadata.and_then(|m| m.playlist_index),
            })
            .map_err(error_string)?;
        created.push(task);
    }
    Ok(created)
}

#[tauri::command]
pub fn list_tasks(state: State<'_, AppState>) -> Result<Vec<Task>, String> {
    state.core.queue.list_tasks().map_err(error_string)
}

#[tauri::command]
pub fn pause_task(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.core.queue.pause(&id).map_err(error_string)
}

#[tauri::command]
pub fn resume_task(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.core.queue.resume(&id).map_err(error_string)
}

#[tauri::command]
pub fn cancel_task(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.core.queue.cancel(&id).map_err(error_string)
}

#[tauri::command]
pub fn retry_task(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.core.queue.retry(&id).map_err(error_string)
}

#[tauri::command]
pub fn remove_task(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.core.queue.remove(&id).map_err(error_string)
}

#[tauri::command]
pub fn reorder_tasks(state: State<'_, AppState>, ids: Vec<String>) -> Result<(), String> {
    state.core.queue.reorder(&ids).map_err(error_string)
}

#[tauri::command]
pub fn clear_finished_tasks(state: State<'_, AppState>) -> Result<(), String> {
    state.core.queue.clear_finished().map_err(error_string)
}

#[tauri::command]
pub fn get_task_log(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let path = paths::logs_dir().join(format!("{id}.log"));
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(text),
        Err(_) => {
            let task = state
                .core
                .queue
                .get_task(&id)
                .map_err(error_string)?
                .ok_or_else(|| "Task not found".to_string())?;
            Ok(task.log_tail.join("\n"))
        }
    }
}

#[tauri::command]
pub fn export_task_log(state: State<'_, AppState>, id: String, path: String) -> Result<(), String> {
    let log = get_task_log(state, id)?;
    if let Some(parent) = Path::new(&path).parent() {
        paths::ensure_private_dir(parent).map_err(error_string)?;
    }
    std::fs::write(&path, log).map_err(error_string)
}

#[tauri::command]
pub fn list_history(
    state: State<'_, AppState>,
    limit: usize,
    offset: usize,
) -> Result<Vec<HistoryEntry>, String> {
    state
        .core
        .queue
        .history(limit.min(2000), offset)
        .map_err(error_string)
}

#[tauri::command]
pub fn delete_history(
    state: State<'_, AppState>,
    id: String,
    delete_file: bool,
) -> Result<(), String> {
    if delete_file {
        if let Some(entry) = state.core.queue.get_history(&id).map_err(error_string)? {
            if !entry.path.trim().is_empty() {
                let path = PathBuf::from(&entry.path);
                if path.is_file() {
                    std::fs::remove_file(path).map_err(error_string)?;
                }
            }
        }
    }
    state.core.queue.delete_history(&id).map_err(error_string)
}

#[tauri::command]
pub fn redownload_history(state: State<'_, AppState>, id: String) -> Result<Task, String> {
    let entry = state
        .core
        .queue
        .get_history(&id)
        .map_err(error_string)?
        .ok_or_else(|| "History entry not found".to_string())?;
    state
        .core
        .queue
        .enqueue(NewTask {
            url: entry.url,
            options: entry.options,
            preset_id: None,
            title: Some(entry.title),
            thumbnail: entry.thumbnail,
            site: entry.site,
            playlist_index: None,
        })
        .map_err(error_string)
}

#[tauri::command]
pub fn get_presets(state: State<'_, AppState>) -> Vec<Preset> {
    let mut presets = state.core.presets.list();
    if presets.is_empty() {
        presets = builtin_presets();
    }
    presets
}

#[tauri::command]
pub fn save_preset(state: State<'_, AppState>, preset: Preset) -> Result<Preset, String> {
    state.core.presets.save(preset).map_err(error_string)
}

#[tauri::command]
pub fn delete_preset(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    state.core.presets.delete(&id).map_err(error_string)
}

#[tauri::command]
pub fn export_presets(state: State<'_, AppState>, path: String) -> Result<(), String> {
    state
        .core
        .presets
        .export(Path::new(&path))
        .map_err(error_string)
}

#[tauri::command]
pub fn import_presets(state: State<'_, AppState>, path: String) -> Result<Vec<Preset>, String> {
    state
        .core
        .presets
        .import(Path::new(&path))
        .map_err(error_string)
}

async fn help_text(state: &AppState) -> Result<String, String> {
    if let Ok(guard) = state.help.read() {
        if let Some(help) = guard.as_ref() {
            return Ok(help.clone());
        }
    }
    let ytdlp = state.core.ytdlp_path();
    let output = tokio::process::Command::new(&ytdlp)
        .arg("--help")
        .output()
        .await
        .map_err(|err| format!("Could not run {}: {err}", ytdlp.display()))?;
    if !output.status.success() {
        return Err("yt-dlp --help failed; check the configured binary.".into());
    }
    let help = String::from_utf8_lossy(&output.stdout).to_string();
    if let Ok(mut guard) = state.help.write() {
        *guard = Some(help.clone());
    }
    Ok(help)
}

#[tauri::command]
pub async fn get_coverage(state: State<'_, AppState>) -> Result<CoverageReport, String> {
    let help = help_text(&state).await?;
    Ok(fetchly_ytdlp_options::build_coverage_report(&help))
}

#[tauri::command]
pub async fn export_coverage(
    state: State<'_, AppState>,
    format: String,
    path: String,
) -> Result<(), String> {
    let help = help_text(&state).await?;
    let report = fetchly_ytdlp_options::build_coverage_report(&help);
    let content = match format.as_str() {
        "csv" => report.to_csv(),
        "html" => report.to_html(),
        other => return Err(format!("Unsupported coverage export format: {other}")),
    };
    std::fs::write(&path, content).map_err(error_string)
}

#[tauri::command]
pub async fn validate_advanced_args(
    state: State<'_, AppState>,
    input: String,
) -> Result<AdvancedArgsReport, String> {
    let help = help_text(&state).await?;
    Ok(fetchly_ytdlp_options::validate_advanced_args(&input, &help))
}

#[tauri::command]
pub fn set_credential(account: String, secret: String) -> Result<(), String> {
    secrets::set_secret(&account, &secret).map_err(error_string)
}

#[tauri::command]
pub fn delete_credential(account: String) -> Result<(), String> {
    secrets::delete_secret(&account).map_err(error_string)
}

#[tauri::command]
pub async fn copy_diagnostics(state: State<'_, AppState>) -> Result<String, String> {
    let manager = state.deps.clone();
    let settings = state.core.settings_snapshot();
    let report = manager.report(&settings).await;
    let tasks = state.core.queue.list_tasks().map_err(error_string)?;
    let mut out = String::new();
    out.push_str(&format!("Fetchly {}\n", env!("CARGO_PKG_VERSION")));
    out.push_str(&format!(
        "Platform: {} {}\n",
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    out.push_str(&format!(
        "yt-dlp: {} ({})\n",
        report.ytdlp.version.as_deref().unwrap_or("missing"),
        report.ytdlp.path.as_deref().unwrap_or("-")
    ));
    out.push_str(&format!(
        "ffmpeg: {} ({})\n",
        report.ffmpeg.version.as_deref().unwrap_or("missing"),
        report.ffmpeg.path.as_deref().unwrap_or("-")
    ));
    out.push_str(&format!(
        "JavaScript runtime: {} ({})\n",
        report.js_runtime.version.as_deref().unwrap_or("missing"),
        report.js_runtime.name
    ));
    out.push_str(&format!(
        "Engine mode: {:?}, concurrency: {}\n",
        settings.engine_mode, settings.concurrency
    ));
    out.push_str(&format!("Output: {}\n", report.output_dir));
    out.push_str(&format!("Active tasks: {}\n", tasks.len()));
    if !report.warnings.is_empty() {
        out.push_str("\nWarnings:\n");
        for warning in &report.warnings {
            out.push_str(&format!("- {warning}\n"));
        }
    }
    out.push_str("\nRecent task errors:\n");
    for task in tasks.iter().filter(|t| t.error.is_some()).take(10) {
        out.push_str(&format!(
            "- {}: {}\n",
            task.title_or_url(),
            task.error.as_deref().unwrap_or("")
        ));
    }
    out.push_str("\nSettings (secrets are never included):\n");
    out.push_str(&serde_json::to_string_pretty(&settings).unwrap_or_default());
    Ok(out)
}

#[tauri::command]
pub fn app_paths() -> serde_json::Value {
    serde_json::json!({
        "data": paths::data_dir().display().to_string(),
        "config": paths::config_dir().display().to_string(),
        "logs": paths::logs_dir().display().to_string(),
        "bin": paths::bin_dir().display().to_string(),
        "plugins": paths::plugins_dir().display().to_string(),
        "downloads": paths::default_download_dir().display().to_string(),
    })
}

#[tauri::command]
pub fn check_url(url: String) -> Result<(), String> {
    fetchly_core::progress::validate_url(&url).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn read_text_file(path: String) -> Result<String, String> {
    let metadata = std::fs::metadata(&path).map_err(error_string)?;
    if metadata.len() > 8 * 1024 * 1024 {
        return Err("File is larger than 8 MB.".into());
    }
    std::fs::read_to_string(path).map_err(error_string)
}

#[tauri::command]
pub fn reveal_path(path: String) -> Result<(), String> {
    let target = PathBuf::from(path);
    if !target.exists() {
        return Err("File does not exist.".into());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg(&target)
            .spawn()
            .map_err(error_string)?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", target.display()))
            .spawn()
            .map_err(error_string)?;
    }
    #[cfg(target_os = "linux")]
    {
        let parent = target.parent().unwrap_or(&target);
        std::process::Command::new("xdg-open")
            .arg(parent)
            .spawn()
            .map_err(error_string)?;
    }
    Ok(())
}

#[tauri::command]
pub fn open_path(path: String) -> Result<(), String> {
    let target = PathBuf::from(path);
    if !target.exists() {
        return Err("File does not exist.".into());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&target)
            .spawn()
            .map_err(error_string)?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(&target)
            .spawn()
            .map_err(error_string)?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&target)
            .spawn()
            .map_err(error_string)?;
    }
    Ok(())
}
