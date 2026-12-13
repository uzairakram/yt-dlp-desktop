//! Headless CLI for the same core used by the desktop app.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};

use fetchly_core::command::render_preview;
use fetchly_core::metadata::{fetch_metadata, MediaMetadata};
use fetchly_core::options::DownloadOptions;
use fetchly_core::task::TaskState;
use fetchly_core::{presets, Core, CoreEvent, NewTask};
use fetchly_deps::DependencyManager;

#[derive(Parser)]
#[command(
    name = "fetchly",
    version,
    about = "Headless yt-dlp desktop engine",
    long_about = "Fetchly is a graphical yt-dlp front end. This CLI exposes the same core for testing, scripting and headless use."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show installed yt-dlp, ffmpeg and JavaScript runtime versions.
    Doctor {
        #[arg(long)]
        json: bool,
    },
    /// Fetch and display metadata for one or more URLs.
    Info {
        urls: Vec<String>,
        #[arg(long)]
        json: bool,
        #[arg(long, value_name = "BROWSER")]
        cookies_from_browser: Option<String>,
        #[arg(long)]
        proxy: Option<String>,
    },
    /// List available formats for a URL.
    Formats {
        url: String,
        #[arg(long, value_name = "BROWSER")]
        cookies_from_browser: Option<String>,
        #[arg(long)]
        proxy: Option<String>,
    },
    /// Queue and download one or more URLs.
    Download(DownloadArgs),
    /// List built-in and user presets.
    Presets,
    /// Generate an option coverage report for the installed yt-dlp.
    Coverage {
        #[arg(long)]
        json: bool,
        #[arg(long)]
        show_other: bool,
        /// Write the report as CSV instead of a table.
        #[arg(long)]
        csv: bool,
        /// Write the report as a standalone HTML page.
        #[arg(long)]
        html: bool,
        /// Write the export to a file instead of standard output.
        #[arg(long, value_name = "PATH")]
        output: Option<PathBuf>,
    },
}

#[derive(Parser, Debug)]
struct DownloadArgs {
    urls: Vec<String>,
    #[arg(long)]
    preset: Option<String>,
    #[arg(long)]
    output_dir: Option<PathBuf>,
    #[arg(long)]
    format: Option<String>,
    #[arg(long)]
    audio: bool,
    #[arg(long, default_value = "mp3")]
    audio_format: String,
    #[arg(long)]
    audio_quality: Option<String>,
    #[arg(long)]
    merge_output_format: Option<String>,
    #[arg(long)]
    embed_metadata: bool,
    #[arg(long)]
    embed_thumbnail: bool,
    #[arg(long)]
    embed_subs: bool,
    #[arg(long, default_value = "en")]
    sub_langs: String,
    #[arg(long)]
    advanced: Option<String>,
    #[arg(long, value_name = "BROWSER")]
    cookies_from_browser: Option<String>,
    #[arg(long)]
    proxy: Option<String>,
    /// Print the generated command without downloading.
    #[arg(long)]
    dry_run: bool,
    #[arg(long)]
    json: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .with_writer(std::io::stderr)
        .init();

    let cli = Cli::parse();
    match cli.command {
        Command::Doctor { json } => doctor(json).await,
        Command::Info {
            urls,
            json,
            cookies_from_browser,
            proxy,
        } => info(urls, json, cookies_from_browser, proxy).await,
        Command::Formats {
            url,
            cookies_from_browser,
            proxy,
        } => formats(url, cookies_from_browser, proxy).await,
        Command::Download(args) => download(args).await,
        Command::Presets => list_presets(),
        Command::Coverage {
            json,
            show_other,
            csv,
            html,
            output,
        } => coverage(json, show_other, csv, html, output).await,
    }
}

async fn doctor(json: bool) -> Result<()> {
    let core = Core::bootstrap()?;
    let manager = DependencyManager::new(DependencyManager::discover_resource_dir());
    if let Err(err) = manager.seed_bundled_ytdlp() {
        eprintln!("warning: could not unpack the bundled yt-dlp: {err}");
    }
    let report = manager.report(&core.settings_snapshot()).await;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print_tool(&report.ytdlp);
        print_tool(&report.ffmpeg);
        print_tool(&report.ffprobe);
        print_tool(&report.js_runtime);
        println!("Output folder: {}", report.output_dir);
        println!("Managed binaries: {}", report.managed_bin_dir);
        if !report.warnings.is_empty() {
            println!();
            for warning in &report.warnings {
                println!("warning: {warning}");
            }
        }
    }
    Ok(())
}

fn print_tool(tool: &fetchly_deps::ToolReport) {
    let status = if tool.available { "ok" } else { "missing" };
    let version = tool.version.as_deref().unwrap_or("-");
    let path = tool.path.as_deref().unwrap_or("-");
    println!("{:<16} {:<8} {:<14} {}", tool.name, status, version, path);
    if !tool.note.is_empty() {
        println!("{:<16} {}", "", tool.note);
    }
}

async fn prepare(core: &Core) -> Result<DependencyManager> {
    let manager = DependencyManager::new(DependencyManager::discover_resource_dir());
    manager.seed_bundled_ytdlp()?;
    let settings = core.settings_snapshot();
    let resolved = manager.resolve(&settings);
    let ytdlp = resolved
        .ytdlp
        .clone()
        .context("yt-dlp was not found; install it first (fetchly doctor)")?;
    core.update_tools(ytdlp, resolved.ffmpeg.clone());
    Ok(manager)
}

async fn info(
    urls: Vec<String>,
    json: bool,
    cookies_from_browser: Option<String>,
    proxy: Option<String>,
) -> Result<()> {
    if urls.is_empty() {
        anyhow::bail!("provide at least one URL");
    }
    let core = Core::bootstrap()?;
    prepare(&core).await?;
    for url in urls {
        let meta = fetch_metadata(
            &core.ytdlp_path(),
            &url,
            cookies_from_browser.as_deref(),
            proxy.as_deref(),
            &[],
        )
        .await?;
        if json {
            println!("{}", serde_json::to_string_pretty(&meta)?);
        } else {
            print_metadata(&meta);
        }
    }
    Ok(())
}

fn print_metadata(meta: &MediaMetadata) {
    println!("Title:     {}", meta.display_title());
    println!("Site:      {}", meta.site());
    println!("Uploader:  {}", meta.uploader.as_deref().unwrap_or("-"));
    println!("Duration:  {}", meta.duration_label());
    println!("Uploaded:  {}", meta.upload_date.as_deref().unwrap_or("-"));
    println!(
        "Views:     {}",
        meta.view_count
            .map(|v| v.to_string())
            .unwrap_or_else(|| "-".into())
    );
    if let Some(url) = meta.webpage_url.as_deref() {
        println!("URL:       {url}");
    }
    if !meta.chapters.is_empty() {
        println!("Chapters:  {}", meta.chapters.len());
    }
    let subs = meta.subtitle_languages();
    if !subs.is_empty() {
        println!("Subtitles: {}", subs.join(", "));
    }
    let auto = meta.auto_subtitle_languages();
    if !auto.is_empty() {
        println!("Auto subs: {}", auto.join(", "));
    }
    if meta.is_playlist() {
        println!(
            "Playlist:  {} entries ({} shown)",
            meta.playlist_count.unwrap_or(meta.entries.len() as u64),
            meta.entries.len()
        );
        for (index, entry) in meta.entries.iter().take(25).enumerate() {
            println!("  {:>3}. {}", index + 1, entry.display_title());
        }
        if meta.entries.len() > 25 {
            println!("  ... {} more", meta.entries.len() - 25);
        }
    }
    if !meta.formats.is_empty() {
        println!();
        print_formats(meta);
    }
}

fn print_formats(meta: &MediaMetadata) {
    println!(
        "{:<12} {:<6} {:<12} {:<6} {:<18} {:<18} {:<10} {:<10}",
        "ID", "EXT", "RES", "FPS", "VIDEO", "AUDIO", "SIZE", "PROTO"
    );
    for format in &meta.formats {
        let size = format.size().map(human_size).unwrap_or_else(|| "-".into());
        let fps = format
            .fps
            .map(|f| format!("{f:.0}"))
            .unwrap_or_else(|| "-".into());
        println!(
            "{:<12} {:<6} {:<12} {:<6} {:<18} {:<18} {:<10} {:<10}",
            format.id(),
            format.container(),
            format.resolution_label(),
            fps,
            format.vcodec.as_deref().unwrap_or("-"),
            format.acodec.as_deref().unwrap_or("-"),
            size,
            format.protocol.as_deref().unwrap_or("-")
        );
    }
}

async fn formats(
    url: String,
    cookies_from_browser: Option<String>,
    proxy: Option<String>,
) -> Result<()> {
    let core = Core::bootstrap()?;
    prepare(&core).await?;
    let meta = fetch_metadata(
        &core.ytdlp_path(),
        &url,
        cookies_from_browser.as_deref(),
        proxy.as_deref(),
        &[],
    )
    .await?;
    print_formats(&meta);
    Ok(())
}

fn resolve_options(args: &DownloadArgs, core: &Core) -> Result<DownloadOptions> {
    let mut options = if let Some(preset_id) = args.preset.as_deref() {
        let store = presets::PresetStore::new(fetchly_core::paths::presets_dir());
        store
            .get(preset_id)
            .with_context(|| format!("unknown preset: {preset_id}"))?
            .options
    } else {
        DownloadOptions::default()
    };

    if let Some(dir) = args.output_dir.as_deref() {
        options.output.directory = dir.display().to_string();
    }
    if let Some(format) = args.format.as_deref() {
        options.format.mode = fetchly_core::options::FormatMode::Advanced;
        options.format.selector = format.to_string();
    }
    if args.audio {
        options.postprocess.extract_audio = true;
        options.postprocess.audio_format = args.audio_format.clone();
        if let Some(quality) = args.audio_quality.as_deref() {
            options.postprocess.audio_quality = quality.to_string();
        }
    }
    if let Some(container) = args.merge_output_format.as_deref() {
        options.format.merge_output_format = container.to_string();
    }
    if args.embed_metadata {
        options.subtitles.embed_metadata = true;
    }
    if args.embed_thumbnail {
        options.subtitles.embed_thumbnail = true;
        options.subtitles.write_thumbnail = true;
    }
    if args.embed_subs {
        options.subtitles.embed = true;
        options.subtitles.write_subs = true;
        options.subtitles.languages = args.sub_langs.clone();
    }
    if let Some(advanced) = args.advanced.as_deref() {
        options.advanced_args = advanced.to_string();
    }
    if let Some(browser) = args.cookies_from_browser.as_deref() {
        options.auth.cookies_from_browser = browser.to_string();
    }
    if let Some(proxy) = args.proxy.as_deref() {
        options.network.proxy = proxy.to_string();
    }
    if options.output.directory.trim().is_empty() {
        options.output.directory = core
            .settings_snapshot()
            .effective_output_dir()
            .display()
            .to_string();
    }
    Ok(options)
}

async fn download(args: DownloadArgs) -> Result<()> {
    if args.urls.is_empty() {
        anyhow::bail!("provide at least one URL");
    }
    let core = Core::bootstrap()?;
    prepare(&core).await?;
    let options = resolve_options(&args, &core)?;

    if args.dry_run {
        for url in &args.urls {
            let plan = core
                .queue
                .preview_command(std::slice::from_ref(url), &options);
            println!("{}", render_preview(&plan));
        }
        return Ok(());
    }

    let mut queued_ids: HashSet<String> = HashSet::new();
    for url in &args.urls {
        let task = core.queue.enqueue(NewTask {
            url: url.clone(),
            options: options.clone(),
            preset_id: args.preset.clone(),
            title: None,
            thumbnail: None,
            site: None,
            playlist_index: None,
        })?;
        queued_ids.insert(task.id.clone());
        if args.json {
            println!("{}", serde_json::to_string(&task)?);
        } else {
            println!("queued {}", task.id);
        }
    }

    core.start_queue();
    let mut events = core.queue.subscribe();
    let mut last_percent: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
    let ctrl_c = tokio::signal::ctrl_c();
    tokio::pin!(ctrl_c);

    loop {
        tokio::select! {
            _ = &mut ctrl_c => {
                eprintln!("cancelling…");
                core.queue.shutdown();
                core.queue.wait_for_idle(Duration::from_secs(5)).await;
                break;
            }
            event = events.recv() => {
                match event {
                    Ok(CoreEvent::TaskProgress { task_id, state, progress }) => {
                        if !args.json {
                            let percent = progress.percent.unwrap_or(0.0);
                            let last = last_percent.get(&task_id).copied().unwrap_or(-1.0);
                            if (percent - last).abs() >= 1.0 || progress.is_finished() {
                                last_percent.insert(task_id, percent);
                                let speed = progress.speed.map(|s| format!("{}/s", human_size(s as u64))).unwrap_or_default();
                                let eta = progress.eta.map(|e| format!(" eta {e}s")).unwrap_or_default();
                                eprintln!("[{:?}] {:5.1}% {}{}", state, percent, speed, eta);
                            }
                        }
                    }
                    Ok(CoreEvent::TaskLog { task_id, line, .. }) => {
                        if std::env::var("FETCHLY_VERBOSE").is_ok() {
                            eprintln!("[{task_id}] {line}");
                        }
                    }
                    Ok(CoreEvent::TaskCompleted { task, history }) => {
                        if args.json {
                            println!("{}", serde_json::to_string(&task)?);
                        } else {
                            println!("done: {} -> {}", task.title_or_url(), history.path);
                        }
                    }
                    Ok(CoreEvent::TaskFailed { task, failure }) => {
                        eprintln!("failed: {}: {}", task.title_or_url(), failure.message);
                        eprintln!("hint: {}", failure.suggestion);
                    }
                    Ok(_) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
            _ = tokio::time::sleep(Duration::from_millis(400)) => {}
        }

        let tasks: Vec<_> = core
            .queue
            .list_tasks()?
            .into_iter()
            .filter(|task| queued_ids.contains(&task.id))
            .collect();
        let all_finished = !tasks.is_empty()
            && tasks.iter().all(|task| {
                matches!(
                    task.state,
                    TaskState::Completed | TaskState::Failed | TaskState::Cancelled
                )
            });
        if all_finished {
            // Ensure the pump has had a chance to observe queued work.
            core.queue.wait_for_idle(Duration::from_millis(200)).await;
            let again: Vec<_> = core
                .queue
                .list_tasks()?
                .into_iter()
                .filter(|task| queued_ids.contains(&task.id))
                .collect();
            let again_finished = !again.is_empty()
                && again.iter().all(|task| {
                    matches!(
                        task.state,
                        TaskState::Completed | TaskState::Failed | TaskState::Cancelled
                    )
                });
            if again_finished {
                let failed = again
                    .iter()
                    .filter(|t| t.state == TaskState::Failed)
                    .count();
                if failed > 0 {
                    anyhow::bail!("{failed} task(s) failed");
                }
                break;
            }
        }
    }
    Ok(())
}

fn list_presets() -> Result<()> {
    let store = presets::PresetStore::new(fetchly_core::paths::presets_dir());
    for preset in store.list() {
        println!(
            "{:<20} {:<28} {}",
            preset.id,
            preset.name,
            if preset.builtin { "built-in" } else { "user" }
        );
        println!("{:<20} {}", "", preset.description);
    }
    Ok(())
}

async fn coverage(
    json: bool,
    show_other: bool,
    csv: bool,
    html: bool,
    output: Option<PathBuf>,
) -> Result<()> {
    let core = Core::bootstrap()?;
    prepare(&core).await?;
    let help_output = fetchly_core::process::tool_command(core.ytdlp_path())
        .arg("--help")
        .output()
        .await?;
    if !help_output.status.success() {
        anyhow::bail!("yt-dlp --help failed");
    }
    let help = String::from_utf8_lossy(&help_output.stdout);
    let report = fetchly_ytdlp_options::build_coverage_report(&help);
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    if csv || html {
        if csv && html {
            anyhow::bail!("choose either --csv or --html, not both");
        }
        let content = if csv {
            report.to_csv()
        } else {
            report.to_html()
        };
        match output {
            Some(path) => std::fs::write(&path, content)?,
            None => print!("{content}"),
        }
        return Ok(());
    }
    println!(
        "{} options discovered, {} exposed in the UI, {} reachable via advanced arguments",
        report.total, report.in_ui, report.via_advanced_arguments
    );
    for entry in &report.entries {
        if entry.in_ui || show_other {
            println!(
                "{:<10} {:<28} {}",
                if entry.in_ui { "UI" } else { "advanced" },
                entry.option,
                entry.category.as_str()
            );
        }
    }
    Ok(())
}

fn human_size(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
