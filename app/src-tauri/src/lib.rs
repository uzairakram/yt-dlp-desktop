//! Fetchly desktop application: Tauri setup, state and event forwarding.

mod commands;

use std::path::PathBuf;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tauri_plugin_notification::NotificationExt;
use tracing_subscriber::prelude::*;

use fetchly_core::{Core, CoreEvent};
use fetchly_deps::DependencyManager;

pub struct AppState {
    pub core: Arc<Core>,
    pub deps: DependencyManager,
    pub help: std::sync::RwLock<Option<String>>,
}

pub fn error_string(err: impl std::fmt::Display) -> String {
    err.to_string()
}

fn init_logging() {
    let _ = fetchly_core::paths::ensure_app_dirs();
    let file_appender =
        tracing_appender::rolling::daily(fetchly_core::paths::logs_dir(), "fetchly.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    // The guard flushes on drop; the app lives until process exit.
    std::mem::forget(guard);

    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("fetchly=info,warn"));
    let file_layer = tracing_subscriber::fmt::layer()
        .with_writer(non_blocking)
        .with_ansi(false);
    let stderr_layer = tracing_subscriber::fmt::layer().with_writer(std::io::stderr);
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(file_layer)
        .with(stderr_layer)
        .try_init();
}

pub fn run() {
    init_logging();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let core = Core::bootstrap().map_err(|err| {
                Box::<dyn std::error::Error>::from(format!("Could not initialise Fetchly: {err}"))
            })?;
            let resource_dir = app.path().resource_dir().ok();
            let deps = DependencyManager::new(resource_dir);
            if let Err(err) = deps.seed_bundled_ytdlp() {
                tracing::warn!("could not seed the bundled yt-dlp: {err}");
            }
            let settings = core.settings_snapshot();
            let resolved = deps.resolve(&settings);
            core.update_tools(
                resolved.ytdlp.unwrap_or_else(|| PathBuf::from("yt-dlp")),
                resolved.ffmpeg,
            );
            core.start_queue();
            if settings.check_ytdlp_updates {
                let deps = deps.clone();
                let settings = settings.clone();
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    if let Ok(Some((installed, latest))) = deps.check_for_update(&settings).await {
                        notify(
                            &handle,
                            "yt-dlp update available",
                            &format!(
                                "Installed {installed}, latest {latest}. Update from Settings."
                            ),
                        );
                    }
                });
            }
            app.manage(AppState {
                core: Arc::clone(&core),
                deps,
                help: std::sync::RwLock::new(None),
            });
            spawn_event_forwarder(app.handle().clone(), core);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::get_settings,
            commands::save_settings,
            commands::reset_settings,
            commands::get_dependencies,
            commands::update_ytdlp,
            commands::rollback_ytdlp,
            commands::fetch_metadata,
            commands::command_preview,
            commands::enqueue_download,
            commands::list_tasks,
            commands::pause_task,
            commands::resume_task,
            commands::cancel_task,
            commands::retry_task,
            commands::remove_task,
            commands::reorder_tasks,
            commands::clear_finished_tasks,
            commands::get_task_log,
            commands::export_task_log,
            commands::list_history,
            commands::delete_history,
            commands::redownload_history,
            commands::get_presets,
            commands::save_preset,
            commands::delete_preset,
            commands::export_presets,
            commands::import_presets,
            commands::get_coverage,
            commands::export_coverage,
            commands::validate_advanced_args,
            commands::set_credential,
            commands::delete_credential,
            commands::copy_diagnostics,
            commands::app_paths,
            commands::check_url,
            commands::reveal_path,
            commands::open_path,
            commands::read_text_file,
        ])
        .build(tauri::generate_context!())
        .expect("error while building the Fetchly application");

    app.run(|app_handle, event| {
        if let RunEvent::ExitRequested { .. } = event {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.core.queue.shutdown();
                tauri::async_runtime::block_on(
                    state
                        .core
                        .queue
                        .wait_for_idle(std::time::Duration::from_secs(5)),
                );
            }
        }
    });
}

fn spawn_event_forwarder(app: AppHandle, core: Arc<Core>) {
    let mut rx = core.events.subscribe();
    let event_app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) => {
                    match &event {
                        CoreEvent::TaskCompleted { task, .. }
                            if core.settings_snapshot().notify_on_complete =>
                        {
                            notify(
                                &app,
                                "Download complete",
                                &format!("{} is ready.", task.title_or_url()),
                            );
                        }
                        CoreEvent::TaskFailed { task, failure }
                            if core.settings_snapshot().notify_on_complete =>
                        {
                            notify(
                                &app,
                                "Download failed",
                                &format!("{}: {}", task.title_or_url(), failure.message),
                            );
                        }
                        _ => {}
                    }
                    let _ = event_app.emit("core://event", &event);
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(count)) => {
                    let _ = event_app.emit("core://lagged", count);
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });
}

fn notify(app: &AppHandle, title: &str, body: &str) {
    let _ = app.notification().builder().title(title).body(body).show();
}
