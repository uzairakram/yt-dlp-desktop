//! Queue task and history records.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::options::DownloadOptions;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TaskState {
    Queued,
    FetchingMetadata,
    Downloading,
    PostProcessing,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl TaskState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::FetchingMetadata => "fetchingMetadata",
            Self::Downloading => "downloading",
            Self::PostProcessing => "postProcessing",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "queued" => Self::Queued,
            "fetchingMetadata" | "fetching_metadata" => Self::FetchingMetadata,
            "downloading" => Self::Downloading,
            "postProcessing" | "post_processing" => Self::PostProcessing,
            "paused" => Self::Paused,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            _ => Self::Paused,
        }
    }

    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::FetchingMetadata | Self::Downloading | Self::PostProcessing
        )
    }

    pub fn is_finished(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub url: String,
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    pub site: Option<String>,
    pub state: TaskState,
    pub progress: f64,
    pub speed: Option<f64>,
    pub eta: Option<u64>,
    pub total_bytes: Option<u64>,
    pub downloaded_bytes: Option<u64>,
    pub playlist_index: Option<u64>,
    pub preset_id: Option<String>,
    /// Task options. Secrets are not serialised to the UI or database.
    #[serde(skip_serializing, default)]
    pub options: DownloadOptions,
    pub command_preview: String,
    pub log_tail: Vec<String>,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
    pub error_kind: Option<String>,
    pub output_path: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub position: i64,
}

impl Task {
    pub fn new(
        url: impl Into<String>,
        options: DownloadOptions,
        preset_id: Option<String>,
    ) -> Self {
        let now = Utc::now();
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            url: url.into(),
            title: None,
            thumbnail: None,
            site: None,
            state: TaskState::Queued,
            progress: 0.0,
            speed: None,
            eta: None,
            total_bytes: None,
            downloaded_bytes: None,
            playlist_index: None,
            preset_id,
            options,
            command_preview: String::new(),
            log_tail: Vec::new(),
            exit_code: None,
            error: None,
            error_kind: None,
            output_path: None,
            created_at: now,
            updated_at: now,
            position: 0,
        }
    }

    pub fn title_or_url(&self) -> String {
        self.title.clone().unwrap_or_else(|| self.url.clone())
    }

    pub fn touch(&mut self) {
        self.updated_at = Utc::now();
    }

    pub fn push_log(&mut self, line: String) {
        self.log_tail.push(line);
        if self.log_tail.len() > 200 {
            let excess = self.log_tail.len() - 200;
            self.log_tail.drain(0..excess);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub task_id: Option<String>,
    pub url: String,
    pub title: String,
    pub thumbnail: Option<String>,
    pub site: Option<String>,
    pub path: String,
    pub size_bytes: Option<u64>,
    pub options: DownloadOptions,
    pub command_preview: String,
    pub completed_at: DateTime<Utc>,
}

impl HistoryEntry {
    pub fn from_task(task: &Task, path: String, size_bytes: Option<u64>) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            task_id: Some(task.id.clone()),
            url: task.url.clone(),
            title: task.title_or_url(),
            thumbnail: task.thumbnail.clone(),
            site: task.site.clone(),
            path,
            size_bytes,
            options: task.options.clone().without_secrets(),
            command_preview: task.command_preview.clone(),
            completed_at: Utc::now(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueConfig {
    pub concurrency: usize,
}

impl Default for QueueConfig {
    fn default() -> Self {
        Self { concurrency: 2 }
    }
}
