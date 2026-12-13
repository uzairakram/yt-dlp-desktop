//! Child-process execution with streaming output, graceful cancellation and
//! last-lines capture (NFR-7, NFR-25).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;
use tokio_util::sync::CancellationToken;

use crate::error::{AppError, Result};
use crate::progress::{OutputParser, ParsedLine};

/// Build a child command whose `PATH` includes the usual tool locations that
/// desktop launchers omit (for example Homebrew on macOS). This lets yt-dlp
/// find Deno, Node and ffmpeg from a Finder-launched app.
pub fn tool_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    if let Some(path) = crate::paths::augmented_path() {
        command.env("PATH", path);
    }
    command
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamKind {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone)]
pub struct ProcessLine {
    pub stream: StreamKind,
    pub line: String,
    pub events: Vec<ParsedLine>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunOutcome {
    pub exit_code: Option<i32>,
    pub success: bool,
    pub cancelled: bool,
    pub stderr_tail: Vec<String>,
    pub output_path: Option<String>,
    pub duration_ms: u64,
    pub command_preview: String,
}

pub struct RunRequest {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// Written to a 0600 file and appended as `--config-locations`.
    pub config_content: Option<String>,
    pub config_contains_secrets: bool,
    pub env: BTreeMap<String, String>,
    pub working_dir: Option<PathBuf>,
    pub preview: String,
}

impl RunRequest {
    pub fn new(program: impl Into<PathBuf>, args: Vec<String>) -> Self {
        Self {
            program: program.into(),
            args,
            config_content: None,
            config_contains_secrets: false,
            env: BTreeMap::new(),
            working_dir: None,
            preview: String::new(),
        }
    }
}

/// Write a config file with restrictive permissions.
fn write_config(content: &str) -> std::io::Result<TempConfig> {
    let dir = crate::paths::runtime_temp_dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("config-{}.txt", uuid::Uuid::new_v4()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path)?;
    file.write_all(content.as_bytes())?;
    file.sync_all()?;
    Ok(TempConfig { path })
}

struct TempConfig {
    path: PathBuf,
}

impl Drop for TempConfig {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(unix)]
fn send_terminate(pid: u32) {
    // SIGTERM lets yt-dlp/ffmpeg remove partial temporaries cleanly. The child
    // is its own process-group leader, so signal the whole group (ffmpeg
    // children included).
    unsafe {
        libc::kill(-(pid as i32), libc::SIGTERM);
    }
}

#[cfg(unix)]
fn send_force_kill(pid: u32) {
    unsafe {
        libc::kill(-(pid as i32), libc::SIGKILL);
    }
}

#[cfg(not(unix))]
fn send_terminate(_pid: u32) {}

#[cfg(not(unix))]
fn send_force_kill(_pid: u32) {}

/// Run a child process, streaming parsed output to `line_tx`.
pub async fn run_process(
    request: RunRequest,
    cancel: CancellationToken,
    line_tx: UnboundedSender<ProcessLine>,
) -> Result<RunOutcome> {
    let started = Instant::now();
    let config = if let Some(content) = request.config_content.as_ref() {
        Some(write_config(content)?)
    } else {
        None
    };

    let mut command = tool_command(&request.program);
    command
        .args(&request.args)
        .envs(&request.env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(dir) = request.working_dir.as_ref() {
        command.current_dir(dir);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.as_std_mut().process_group(0);
    }
    if let Some(config) = config.as_ref() {
        command.arg("--config-locations").arg(&config.path);
    }

    let mut child = command.spawn().map_err(|err| {
        AppError::Process(format!(
            "Could not start {}: {err}. Check the yt-dlp path in Settings.",
            request.program.display()
        ))
    })?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AppError::Process("Could not capture stdout".into()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| AppError::Process("Could not capture stderr".into()))?;

    let mut stdout_lines = BufReader::new(stdout).lines();
    let mut stderr_lines = BufReader::new(stderr).lines();
    let mut parser = OutputParser::new();
    let mut stderr_tail: Vec<String> = Vec::new();
    let mut stdout_open = true;
    let mut stderr_open = true;
    let mut cancelling = false;
    let mut kill_deadline: Option<Instant> = None;
    let mut saw_progress = false;

    loop {
        if !stdout_open && !stderr_open {
            break;
        }
        let sleep_until =
            kill_deadline.unwrap_or_else(|| Instant::now() + Duration::from_secs(3600));
        tokio::select! {
            _ = cancel.cancelled(), if !cancelling => {
                cancelling = true;
                if let Some(pid) = child.id() {
                    send_terminate(pid);
                }
                kill_deadline = Some(Instant::now() + Duration::from_secs(5));
            }
            _ = tokio::time::sleep_until(tokio::time::Instant::from_std(sleep_until)), if kill_deadline.is_some() => {
                if let Some(pid) = child.id() {
                    send_force_kill(pid);
                }
                let _ = child.start_kill();
                kill_deadline = None;
            }
            line = stdout_lines.next_line(), if stdout_open => {
                match line {
                    Ok(Some(line)) => {
                        if let Some(progress) = handle_line(&mut parser, StreamKind::Stdout, &line, &line_tx) {
                            saw_progress = true;
                            if progress.is_finished() {
                                // finished means the download itself completed; post-processing may follow.
                            }
                        }
                    }
                    Ok(None) => stdout_open = false,
                    Err(_) => stdout_open = false,
                }
            }
            line = stderr_lines.next_line(), if stderr_open => {
                match line {
                    Ok(Some(line)) => {
                        if !line.trim().is_empty() {
                            stderr_tail.push(line.clone());
                            if stderr_tail.len() > 80 {
                                stderr_tail.remove(0);
                            }
                        }
                        handle_line(&mut parser, StreamKind::Stderr, &line, &line_tx);
                    }
                    Ok(None) => stderr_open = false,
                    Err(_) => stderr_open = false,
                }
            }
        }
    }

    let status = child.wait().await?;
    let cancelled = cancelling || cancel.is_cancelled();
    let exit_code = status.code();
    let success = status.success() && !cancelled;
    let output_path = parser.last_path().map(ToString::to_string);

    if !saw_progress && !success && stderr_tail.is_empty() {
        stderr_tail.push("yt-dlp exited without writing to stderr.".into());
    }

    Ok(RunOutcome {
        exit_code,
        success,
        cancelled,
        stderr_tail,
        output_path,
        duration_ms: started.elapsed().as_millis() as u64,
        command_preview: request.preview,
    })
}

fn handle_line(
    parser: &mut OutputParser,
    stream: StreamKind,
    line: &str,
    tx: &UnboundedSender<ProcessLine>,
) -> Option<crate::progress::ProgressUpdate> {
    let events = parser.feed(line);
    let mut progress = None;
    for event in &events {
        if let ParsedLine::Progress(p) = event {
            progress = Some(p.clone());
        }
    }
    let _ = tx.send(ProcessLine {
        stream,
        line: line.to_string(),
        events,
    });
    progress
}

/// Run a short-lived command and capture its output (version checks, updates).
pub async fn run_capture(
    program: impl AsRef<Path>,
    args: &[&str],
    timeout: Duration,
) -> Result<std::process::Output> {
    let program = program.as_ref();
    let mut command = tool_command(program);
    command.args(args).stdin(Stdio::null()).kill_on_drop(true);
    let child = command.output();
    match tokio::time::timeout(timeout, child).await {
        Ok(result) => result.map_err(AppError::Io),
        Err(_) => Err(AppError::Process(format!(
            "{} timed out after {} seconds",
            program.display(),
            timeout.as_secs()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn streams_lines_and_captures_path() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir = tempfile::tempdir().unwrap();
            let script = dir.path().join("mock-ytdlp.sh");
            std::fs::write(
                &script,
                "#!/bin/sh\n\
                 echo 'fetchly|downloading|50|100||1000|1|1|1| 50%'\n\
                 echo 'fetchly|downloading|100|100||1000|0|1|1|100%'\n\
                 echo '[Merger] Merging formats into \"/tmp/out.mp4\"'\n\
                 echo 'fetchly-file:/tmp/out.mp4'\n\
                 exit 0\n",
            )
            .unwrap();
            let mut perms = std::fs::metadata(&script).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&script, perms).unwrap();

            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let outcome = run_process(
                RunRequest::new(&script, vec![]),
                CancellationToken::new(),
                tx,
            )
            .await
            .unwrap();
            assert!(outcome.success);
            assert_eq!(outcome.exit_code, Some(0));
            assert_eq!(outcome.output_path.as_deref(), Some("/tmp/out.mp4"));
            let mut progress_count = 0;
            while let Ok(line) = rx.try_recv() {
                progress_count += line
                    .events
                    .iter()
                    .filter(|e| matches!(e, ParsedLine::Progress(_)))
                    .count();
            }
            assert_eq!(progress_count, 2);
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn cancellation_terminates_child() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("sleep.sh");
        std::fs::write(&script, "#!/bin/sh\necho started\nsleep 30\n").unwrap();
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();

        let token = CancellationToken::new();
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let cancel = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            cancel.cancel();
        });
        let outcome = run_process(RunRequest::new(&script, vec![]), token, tx)
            .await
            .unwrap();
        assert!(outcome.cancelled);
        assert!(!outcome.success);
        assert!(outcome.duration_ms < 10_000);
    }

    #[tokio::test]
    async fn missing_program_is_an_error() {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let err = run_process(
            RunRequest::new("/definitely/not/a/binary", vec![]),
            CancellationToken::new(),
            tx,
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("Could not start"));
    }
}
