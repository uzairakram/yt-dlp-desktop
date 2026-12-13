//! Concurrent download queue with persistence, pause/resume, retry and live
//! event streaming (FR-11, NFR-7).

use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, mpsc, Notify};
use tokio_util::sync::CancellationToken;

use crate::command::{self, BuildConfig};
use crate::database::Database;
use crate::error::{classify_failure, AppError, ErrorKind, FailureInfo, Result};
use crate::events::CoreEvent;
use crate::options::{AppSettings, DownloadOptions};
use crate::paths;
use crate::process::{run_process, ProcessLine, RunOutcome, RunRequest};
use crate::progress::{validate_url, ParsedLine, Stage};
use crate::task::{HistoryEntry, Task, TaskState};

const INTENT_NONE: u8 = 0;
const INTENT_PAUSE: u8 = 1;
const INTENT_CANCEL: u8 = 2;
const INTENT_SHUTDOWN: u8 = 3;

#[derive(Debug, Clone)]
pub struct ToolConfig {
    pub ytdlp: PathBuf,
    pub ffmpeg: Option<PathBuf>,
}

impl Default for ToolConfig {
    fn default() -> Self {
        Self {
            ytdlp: PathBuf::from("yt-dlp"),
            ffmpeg: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTask {
    pub url: String,
    pub options: DownloadOptions,
    pub preset_id: Option<String>,
    pub title: Option<String>,
    pub thumbnail: Option<String>,
    pub site: Option<String>,
    pub playlist_index: Option<u64>,
}

struct Running {
    token: CancellationToken,
    intent: Arc<AtomicU8>,
}

#[derive(Default)]
struct Inner {
    running: HashMap<String, Running>,
    removed: HashSet<String>,
}

pub struct QueueEngine {
    db: Arc<Database>,
    settings: Arc<RwLock<AppSettings>>,
    tools: RwLock<ToolConfig>,
    event_tx: broadcast::Sender<CoreEvent>,
    inner: Mutex<Inner>,
    notify: Arc<Notify>,
}

impl QueueEngine {
    pub fn new(
        db: Arc<Database>,
        settings: Arc<RwLock<AppSettings>>,
        tools: ToolConfig,
        event_tx: broadcast::Sender<CoreEvent>,
    ) -> Arc<Self> {
        Arc::new(Self {
            db,
            settings,
            tools: RwLock::new(tools),
            event_tx,
            inner: Mutex::new(Inner::default()),
            notify: Arc::new(Notify::new()),
        })
    }

    pub fn db(&self) -> &Arc<Database> {
        &self.db
    }

    pub fn set_tools(&self, tools: ToolConfig) {
        if let Ok(mut guard) = self.tools.write() {
            *guard = tools;
        }
        self.notify.notify_one();
    }

    pub fn tools(&self) -> ToolConfig {
        self.tools
            .read()
            .map(|t| t.clone())
            .unwrap_or_else(|poison| poison.into_inner().clone())
    }

    pub fn set_settings(&self, settings: AppSettings) {
        if let Ok(mut guard) = self.settings.write() {
            *guard = settings;
        }
        self.notify.notify_one();
    }

    pub fn settings(&self) -> AppSettings {
        self.settings
            .read()
            .map(|s| s.clone())
            .unwrap_or_else(|poison| poison.into_inner().clone())
    }

    pub fn concurrency(&self) -> usize {
        self.settings().concurrency.clamp(1, 16)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CoreEvent> {
        self.event_tx.subscribe()
    }

    pub fn notify(&self) {
        self.notify.notify_one();
    }

    /// Spawn the background pump. Safe to call once at application startup.
    pub fn start(self: &Arc<Self>) {
        // Requeue tasks that were active when the process died.
        let _ = self.db.reset_interrupted_tasks();
        let this = Arc::clone(self);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(Self::pump_loop(this));
        } else {
            // Tauri calls this from its setup hook, which runs outside a Tokio
            // reactor. Own a small runtime for the queue instead of requiring
            // the front end to provide one.
            std::thread::Builder::new()
                .name("fetchly-queue".into())
                .spawn(move || {
                    let runtime = tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(2)
                        .enable_all()
                        .build()
                        .expect("could not start the Fetchly queue runtime");
                    runtime.block_on(Self::pump_loop(this));
                })
                .expect("could not start the Fetchly queue thread");
        }
        self.notify.notify_one();
    }

    async fn pump_loop(this: Arc<Self>) {
        loop {
            this.notify.notified().await;
            this.pump().await;
        }
    }

    async fn pump(self: &Arc<Self>) {
        loop {
            let limit = self.concurrency();
            let active = {
                let inner = self
                    .inner
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                inner.running.len()
            };
            if active >= limit {
                break;
            }

            let tasks = match self.db.list_tasks() {
                Ok(tasks) => tasks,
                Err(err) => {
                    tracing::error!("queue: could not list tasks: {err}");
                    break;
                }
            };
            let candidate = {
                let inner = self
                    .inner
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                tasks.into_iter().find(|task| {
                    task.state == TaskState::Queued
                        && !inner.running.contains_key(&task.id)
                        && !inner.removed.contains(&task.id)
                })
            };
            let Some(task) = candidate else {
                break;
            };

            let token = CancellationToken::new();
            let intent = Arc::new(AtomicU8::new(INTENT_NONE));
            {
                let mut inner = self
                    .inner
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                // Re-check after re-acquiring the lock.
                if inner.running.contains_key(&task.id) {
                    continue;
                }
                inner.running.insert(
                    task.id.clone(),
                    Running {
                        token: token.clone(),
                        intent: Arc::clone(&intent),
                    },
                );
            }

            let this = Arc::clone(self);
            let id = task.id.clone();
            tokio::spawn(async move {
                this.run_task(task, token, intent).await;
                {
                    let mut inner = this
                        .inner
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    inner.running.remove(&id);
                    inner.removed.remove(&id);
                }
                this.notify.notify_one();
            });
        }
    }

    fn resolve_options(&self, options: &DownloadOptions) -> DownloadOptions {
        let settings = self.settings();
        let tools = self.tools();
        let mut resolved = options.clone();
        if resolved.output.directory.trim().is_empty() {
            resolved.output.directory = settings
                .effective_output_dir()
                .to_string_lossy()
                .into_owned();
        }
        if resolved.output.temp_dir.trim().is_empty() && !settings.temp_dir.trim().is_empty() {
            resolved.output.temp_dir = settings.temp_dir.clone();
        }
        if resolved.network.proxy.trim().is_empty() {
            resolved.network.proxy = settings.proxy.clone();
        }
        if resolved.network.limit_rate.trim().is_empty() {
            resolved.network.limit_rate = settings.rate_limit.clone();
        }
        if resolved.ffmpeg_location.trim().is_empty() {
            if let Some(ffmpeg) = tools.ffmpeg {
                resolved.ffmpeg_location = ffmpeg.to_string_lossy().into_owned();
            }
        }
        let managed_plugins = paths::plugins_dir();
        if !resolved
            .plugin_dirs
            .iter()
            .any(|dir| std::path::Path::new(dir) == managed_plugins.as_path())
        {
            resolved
                .plugin_dirs
                .push(managed_plugins.to_string_lossy().into_owned());
        }
        for dir in &settings.plugin_dirs {
            if !dir.trim().is_empty() && !resolved.plugin_dirs.contains(dir) {
                resolved.plugin_dirs.push(dir.clone());
            }
        }
        resolved
    }

    fn hydrate_credentials(&self, mut options: DownloadOptions) -> DownloadOptions {
        if !options.auth.password.is_empty() {
            return options;
        }
        let account = options.auth.credential_account.trim().to_string();
        if account.is_empty() {
            return options;
        }
        match crate::secrets::get_secret(&account) {
            Ok(Some(secret)) => options.auth.password = secret,
            Ok(None) => {
                tracing::warn!(
                    "credential account {account} has no stored secret; continuing without it"
                );
            }
            Err(err) => {
                tracing::warn!("could not read credential account {account}: {err}");
            }
        }
        options
    }

    fn build_preview(&self, task: &Task) -> Result<String> {
        let plan = self.preview_command(std::slice::from_ref(&task.url), &task.options);
        Ok(command::render_preview(&plan))
    }

    /// Resolve global settings into `options` and build the exact command the
    /// queue will run. Used by the UI preview so it matches execution.
    pub fn preview_command(
        &self,
        urls: &[String],
        options: &DownloadOptions,
    ) -> command::CommandPlan {
        let resolved = self.resolve_options(options);
        command::build(&resolved, urls, BuildConfig::default())
    }

    pub fn enqueue(&self, new: NewTask) -> Result<Task> {
        validate_url(&new.url)?;
        let mut options = self.resolve_options(&new.options);
        // A task created from an analysed item keeps its exact choice.
        if options.output.directory.trim().is_empty() {
            options.output.directory = self
                .settings()
                .effective_output_dir()
                .to_string_lossy()
                .into_owned();
        }
        let mut task = Task::new(new.url.trim(), options, new.preset_id);
        task.title = new.title;
        task.thumbnail = new.thumbnail;
        task.site = new.site;
        task.playlist_index = new.playlist_index;
        task.position = self.db.next_position()?;
        task.command_preview = self.build_preview(&task)?;
        self.db.insert_task(&task)?;
        self.emit(CoreEvent::TaskUpdated {
            task: Box::new(task.clone()),
        });
        self.emit(CoreEvent::QueueChanged);
        self.notify.notify_one();
        Ok(task)
    }

    pub fn list_tasks(&self) -> Result<Vec<Task>> {
        self.db.list_tasks()
    }

    pub fn get_task(&self, id: &str) -> Result<Option<Task>> {
        self.db.get_task(id)
    }

    pub fn pause(&self, id: &str) -> Result<()> {
        let Some(mut task) = self.db.get_task(id)? else {
            return Err(AppError::NotFound(id.into()));
        };
        if task.state.is_active() {
            let intent = {
                let inner = self
                    .inner
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                inner.running.get(id).map(|r| {
                    r.intent.store(INTENT_PAUSE, Ordering::SeqCst);
                    r.token.clone()
                })
            };
            if let Some(token) = intent {
                token.cancel();
            }
        }
        if task.state.is_finished() {
            return Ok(());
        }
        task.state = TaskState::Paused;
        task.touch();
        self.db.save_task(&task)?;
        self.emit(CoreEvent::TaskUpdated {
            task: Box::new(task),
        });
        self.emit(CoreEvent::QueueChanged);
        self.notify.notify_one();
        Ok(())
    }

    pub fn resume(&self, id: &str) -> Result<()> {
        let Some(mut task) = self.db.get_task(id)? else {
            return Err(AppError::NotFound(id.into()));
        };
        if task.state == TaskState::Queued || task.state.is_active() {
            return Ok(());
        }
        task.state = TaskState::Queued;
        task.error = None;
        task.error_kind = None;
        task.exit_code = None;
        task.touch();
        self.db.save_task(&task)?;
        self.emit(CoreEvent::TaskUpdated {
            task: Box::new(task),
        });
        self.emit(CoreEvent::QueueChanged);
        self.notify.notify_one();
        Ok(())
    }

    pub fn cancel(&self, id: &str) -> Result<()> {
        let Some(mut task) = self.db.get_task(id)? else {
            return Err(AppError::NotFound(id.into()));
        };
        if task.state.is_active() {
            let token = {
                let inner = self
                    .inner
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                inner.running.get(id).map(|r| {
                    r.intent.store(INTENT_CANCEL, Ordering::SeqCst);
                    r.token.clone()
                })
            };
            if let Some(token) = token {
                token.cancel();
            }
        }
        if task.state.is_finished() {
            return Ok(());
        }
        task.state = TaskState::Cancelled;
        task.touch();
        self.db.save_task(&task)?;
        self.emit(CoreEvent::TaskUpdated {
            task: Box::new(task),
        });
        self.emit(CoreEvent::QueueChanged);
        self.notify.notify_one();
        Ok(())
    }

    pub fn retry(&self, id: &str) -> Result<()> {
        self.resume(id)
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        let task = self.db.get_task(id)?;
        if let Some(task) = task {
            if task.state.is_active() {
                let token = {
                    let mut inner = self
                        .inner
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    inner.removed.insert(id.to_string());
                    inner.running.get(id).map(|r| {
                        r.intent.store(INTENT_CANCEL, Ordering::SeqCst);
                        r.token.clone()
                    })
                };
                if let Some(token) = token {
                    token.cancel();
                }
            }
        }
        self.db.delete_task(id)?;
        self.emit(CoreEvent::QueueChanged);
        self.notify.notify_one();
        Ok(())
    }

    pub fn reorder(&self, ids: &[String]) -> Result<()> {
        self.db.reorder_tasks(ids)?;
        self.emit(CoreEvent::QueueChanged);
        Ok(())
    }

    pub fn clear_finished(&self) -> Result<()> {
        for task in self.db.list_tasks()? {
            if matches!(
                task.state,
                TaskState::Completed | TaskState::Cancelled | TaskState::Failed
            ) {
                self.db.delete_task(&task.id)?;
            }
        }
        self.emit(CoreEvent::QueueChanged);
        Ok(())
    }

    pub fn history(&self, limit: usize, offset: usize) -> Result<Vec<HistoryEntry>> {
        self.db.list_history(limit, offset)
    }

    pub fn delete_history(&self, id: &str) -> Result<()> {
        self.db.delete_history(id)?;
        self.emit(CoreEvent::HistoryChanged);
        Ok(())
    }

    pub fn get_history(&self, id: &str) -> Result<Option<HistoryEntry>> {
        self.db.get_history(id)
    }

    /// Ask every running child to terminate and leave tasks resumable.
    pub fn shutdown(&self) {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        for running in inner.running.values() {
            running.intent.store(INTENT_SHUTDOWN, Ordering::SeqCst);
            running.token.cancel();
        }
    }

    pub async fn wait_for_idle(&self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        loop {
            let running = {
                let inner = self
                    .inner
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                inner.running.len()
            };
            if running == 0 || Instant::now() >= deadline {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    fn emit(&self, event: CoreEvent) {
        let _ = self.event_tx.send(event);
    }

    fn is_removed(&self, id: &str) -> bool {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        inner.removed.contains(id)
    }

    async fn run_task(&self, mut task: Task, cancel: CancellationToken, intent: Arc<AtomicU8>) {
        let options = self.hydrate_credentials(self.resolve_options(&task.options));
        let plan = command::build(
            &options,
            std::slice::from_ref(&task.url),
            BuildConfig::default(),
        );
        task.options = options.without_secrets();
        task.command_preview = command::render_preview(&plan);
        task.state = TaskState::Downloading;
        task.exit_code = None;
        task.error = None;
        task.error_kind = None;
        task.touch();
        let _ = self.db.save_task(&task);
        self.emit(CoreEvent::TaskUpdated {
            task: Box::new(task.clone()),
        });

        let tools = self.tools();
        let log_path = paths::logs_dir().join(format!("{}.log", task.id));
        if let Some(parent) = log_path.parent() {
            let _ = paths::ensure_private_dir(parent);
        }
        let mut log_file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .ok();
        if let Some(file) = log_file.as_mut() {
            let _ = writeln!(file, "# Fetchly task {}", task.id);
            let _ = writeln!(file, "# {}", task.command_preview.replace('\n', "\n# "));
            let _ = writeln!(file, "# started {}", chrono::Utc::now().to_rfc3339());
            let _ = writeln!(file);
        }

        let (line_tx, line_rx) = mpsc::unbounded_channel::<ProcessLine>();
        let consumer = {
            let task = task.clone();
            let db = Arc::clone(&self.db);
            let events = self.event_tx.clone();
            let log_file = log_file.take();
            tokio::spawn(consume_lines(task, line_rx, db, events, log_file))
        };

        let mut env = plan.env.clone();
        env.insert("PYTHONIOENCODING".into(), "utf-8".into());
        env.insert("PYTHONUTF8".into(), "1".into());

        let request = RunRequest {
            program: tools.ytdlp,
            args: plan.args.clone(),
            config_content: plan.config_content.clone(),
            config_contains_secrets: plan.config_contains_secrets,
            env,
            working_dir: None,
            preview: task.command_preview.clone(),
        };

        let outcome = run_process(request, cancel.clone(), line_tx).await;
        let mut task = match consumer.await {
            Ok(task) => task,
            Err(err) => {
                tracing::error!("queue: log consumer failed: {err}");
                task
            }
        };

        if self.is_removed(&task.id) {
            return;
        }

        let intent = intent.load(Ordering::SeqCst);
        match intent {
            INTENT_PAUSE => {
                task.state = TaskState::Paused;
                task.touch();
                let _ = self.db.save_task(&task);
                self.emit(CoreEvent::TaskUpdated {
                    task: Box::new(task),
                });
            }
            INTENT_CANCEL => {
                task.state = TaskState::Cancelled;
                task.touch();
                let _ = self.db.save_task(&task);
                self.emit(CoreEvent::TaskUpdated {
                    task: Box::new(task),
                });
            }
            INTENT_SHUTDOWN => {
                task.state = TaskState::Queued;
                task.touch();
                let _ = self.db.save_task(&task);
                self.emit(CoreEvent::TaskUpdated {
                    task: Box::new(task),
                });
            }
            _ => match outcome {
                Ok(outcome) => self.finish(task, outcome).await,
                Err(err) => {
                    let failure = FailureInfo {
                        kind: ErrorKind::Unknown,
                        message: err.to_string(),
                        suggestion: "Check the yt-dlp path in Settings, then retry.".into(),
                        exit_code: None,
                        last_lines: task.log_tail.clone(),
                    };
                    self.fail(task, failure);
                }
            },
        }
    }

    async fn finish(&self, mut task: Task, outcome: RunOutcome) {
        if outcome.success {
            task.state = TaskState::Completed;
            task.progress = 100.0;
            task.exit_code = outcome.exit_code;
            if let Some(path) = outcome.output_path.clone() {
                task.output_path = Some(path);
            }
            task.touch();
            let path = task.output_path.clone().unwrap_or_default();
            let size = if !path.is_empty() {
                std::fs::metadata(&path).ok().map(|m| m.len())
            } else {
                None
            };
            let _ = self.db.save_task(&task);
            let history = HistoryEntry::from_task(&task, path, size);
            if let Err(err) = self.db.add_history(&history) {
                tracing::warn!("queue: could not write history: {err}");
            }
            self.emit(CoreEvent::TaskCompleted {
                task: Box::new(task),
                history: Box::new(history),
            });
            self.emit(CoreEvent::HistoryChanged);
        } else {
            let failure = classify_failure(&outcome.stderr_tail, outcome.exit_code);
            task.exit_code = outcome.exit_code;
            self.fail(task, failure);
        }
        self.emit(CoreEvent::QueueChanged);
    }

    fn fail(&self, mut task: Task, failure: FailureInfo) {
        task.state = TaskState::Failed;
        task.error = Some(format!(
            "{} — {}",
            failure.friendly_message(),
            failure.suggestion
        ));
        task.error_kind = Some(format!("{:?}", failure.kind));
        task.touch();
        let _ = self.db.save_task(&task);
        self.emit(CoreEvent::TaskFailed {
            task: Box::new(task),
            failure,
        });
        self.emit(CoreEvent::QueueChanged);
    }
}

async fn consume_lines(
    mut task: Task,
    mut rx: mpsc::UnboundedReceiver<ProcessLine>,
    db: Arc<Database>,
    event_tx: broadcast::Sender<CoreEvent>,
    mut log_file: Option<std::fs::File>,
) -> Task {
    let mut last_persist = Instant::now();
    let mut last_state = task.state;
    while let Some(line) = rx.recv().await {
        if let Some(file) = log_file.as_mut() {
            let _ = writeln!(file, "{}", line.line);
        }
        task.push_log(line.line.clone());
        let mut dirty = false;
        for event in line.events {
            match event {
                ParsedLine::Progress(progress) => {
                    task.progress = progress.percent.unwrap_or(task.progress);
                    task.speed = progress.speed;
                    task.eta = progress.eta;
                    task.total_bytes = progress.total_bytes.or(task.total_bytes);
                    task.downloaded_bytes = progress.downloaded_bytes;
                    if task.state != TaskState::PostProcessing {
                        task.state = TaskState::Downloading;
                    }
                    task.touch();
                    let _ = event_tx.send(CoreEvent::TaskProgress {
                        task_id: task.id.clone(),
                        state: task.state,
                        progress,
                    });
                }
                ParsedLine::Stage(stage) => {
                    match stage {
                        Stage::Downloading => {
                            if task.state != TaskState::PostProcessing {
                                task.state = TaskState::Downloading;
                            }
                        }
                        Stage::PostProcessing(label) => {
                            task.state = TaskState::PostProcessing;
                            task.push_log(format!("[fetchly] {label}"));
                        }
                        Stage::Moving => {
                            task.state = TaskState::PostProcessing;
                        }
                        Stage::Finished => {}
                        Stage::FetchingMetadata => {
                            if task.state == TaskState::Queued {
                                task.state = TaskState::FetchingMetadata;
                            }
                        }
                    }
                    dirty = true;
                }
                ParsedLine::Title(title) => {
                    if !title.is_empty() && title != "NA" {
                        task.title = Some(title);
                        dirty = true;
                    }
                }
                ParsedLine::FilePath { path, .. } => {
                    if task.output_path.as_deref() != Some(path.as_str()) {
                        task.output_path = Some(path);
                        dirty = true;
                    }
                }
                ParsedLine::Error(error) => {
                    task.push_log(error);
                }
            }
        }
        let state_changed = task.state != last_state;
        last_state = task.state;
        if state_changed || dirty || last_persist.elapsed() >= Duration::from_secs(1) {
            let _ = db.save_task(&task);
            last_persist = Instant::now();
            if state_changed || dirty {
                let _ = event_tx.send(CoreEvent::TaskUpdated {
                    task: Box::new(task.clone()),
                });
            }
        }
        let _ = event_tx.send(CoreEvent::TaskLog {
            task_id: task.id.clone(),
            stream: line.stream,
            line: line.line,
        });
    }
    let _ = db.save_task(&task);
    let _ = event_tx.send(CoreEvent::TaskUpdated {
        task: Box::new(task.clone()),
    });
    task
}
