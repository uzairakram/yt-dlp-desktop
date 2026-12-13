//! Fetchly core: a UI-independent engine around the yt-dlp sidecar.
//!
//! The crate owns the option model, command builder, process runner, output
//! parser, queue, persistence and settings. It has no UI dependencies, so the
//! desktop app, CLI and a future server can share it.

pub mod command;
pub mod database;
pub mod error;
pub mod events;
pub mod fsutil;
pub mod metadata;
pub mod options;
pub mod paths;
pub mod presets;
pub mod process;
pub mod progress;
pub mod queue;
pub mod secrets;
pub mod settings;
pub mod task;

pub use command::{build, BuildConfig, CommandPlan};
pub use database::Database;
pub use error::{AppError, ErrorKind, FailureInfo, Result};
pub use events::CoreEvent;
pub use options::{AppSettings, DownloadOptions};
pub use presets::{builtin_presets, Preset, PresetStore};
pub use queue::{NewTask, QueueEngine, ToolConfig};
pub use task::{HistoryEntry, Task, TaskState};

use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tokio::sync::broadcast;

use crate::paths as app_paths;

/// Fully wired application core used by both the desktop app and the CLI.
pub struct Core {
    pub db: Arc<Database>,
    pub settings: Arc<RwLock<AppSettings>>,
    pub queue: Arc<QueueEngine>,
    pub presets: PresetStore,
    pub events: broadcast::Sender<CoreEvent>,
    pub settings_path: PathBuf,
}

impl Core {
    /// Open the database and settings, creating per-user directories as needed.
    pub fn bootstrap() -> Result<Arc<Self>> {
        Self::bootstrap_with_paths(app_paths::db_path(), app_paths::settings_path())
    }

    pub fn bootstrap_with_paths(db_path: PathBuf, settings_path: PathBuf) -> Result<Arc<Self>> {
        app_paths::ensure_app_dirs()?;
        let settings = settings::load(&settings_path).unwrap_or_default();
        let db = Arc::new(Database::open(&db_path)?);
        let (events, _) = broadcast::channel(2048);
        let settings_lock = Arc::new(RwLock::new(settings.clone()));
        let queue = QueueEngine::new(
            Arc::clone(&db),
            Arc::clone(&settings_lock),
            ToolConfig::default(),
            events.clone(),
        );
        Ok(Arc::new(Self {
            db,
            settings: settings_lock,
            queue,
            presets: PresetStore::new(app_paths::presets_dir()),
            events,
            settings_path,
        }))
    }

    pub fn settings_snapshot(&self) -> AppSettings {
        self.settings
            .read()
            .map(|s| s.clone())
            .unwrap_or_else(|poison| poison.into_inner().clone())
    }

    pub fn save_settings(&self, settings: AppSettings) -> Result<()> {
        settings::save(&self.settings_path, &settings)?;
        if let Ok(mut guard) = self.settings.write() {
            *guard = settings.clone();
        }
        self.queue.set_settings(settings);
        let _ = self.events.send(CoreEvent::SettingsChanged);
        Ok(())
    }

    pub fn update_tools(&self, ytdlp: PathBuf, ffmpeg: Option<PathBuf>) {
        self.queue.set_tools(ToolConfig { ytdlp, ffmpeg });
        let _ = self.events.send(CoreEvent::DependenciesChanged);
    }

    pub fn ytdlp_path(&self) -> PathBuf {
        self.queue.tools().ytdlp
    }

    pub fn start_queue(&self) {
        self.queue.start();
    }
}
