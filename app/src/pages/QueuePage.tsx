import { useEffect, useMemo, useRef, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";

import { api } from "../api";
import { Icon } from "../components/Icon";
import { Badge, EmptyState } from "../components/ui";
import {
  basename,
  formatBytes,
  formatEta,
  formatSpeed,
  stateLabel,
} from "../format";
import type { Task, TaskState } from "../types";

type Filter = "all" | "active" | "done" | "failed";

interface Props {
  tasks: Task[];
  onRefresh: () => void;
  showToast: (message: string, kind?: "info" | "success" | "error") => void;
}

function toneFor(state: TaskState): "neutral" | "success" | "warning" | "danger" | "info" {
  switch (state) {
    case "completed":
      return "success";
    case "failed":
      return "danger";
    case "downloading":
    case "postProcessing":
    case "fetchingMetadata":
      return "info";
    case "paused":
      return "warning";
    default:
      return "neutral";
  }
}

function isActive(task: Task) {
  return !["completed", "failed", "cancelled"].includes(task.state);
}

function TaskRow({
  task,
  index,
  queueLength,
  onLog,
  onRefresh,
  showToast,
}: {
  task: Task;
  index: number;
  queueLength: number;
  onLog: (id: string) => void;
  onRefresh: () => void;
  showToast: (message: string, kind?: "info" | "success" | "error") => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const [busy, setBusy] = useState(false);

  async function act(fn: () => Promise<unknown>, message?: string) {
    setBusy(true);
    try {
      await fn();
      if (message) showToast(message, "success");
      onRefresh();
    } catch (error) {
      showToast(String(error), "error");
    } finally {
      setBusy(false);
    }
  }

  const active = isActive(task);
  const percent = Math.max(0, Math.min(100, task.progress || 0));

  return (
    <article className={`task-card ${active ? "active" : ""}`}>
      <div className="task-thumb">
        {task.thumbnail ? (
          <img src={task.thumbnail} alt="" loading="lazy" />
        ) : (
          <Icon name="film" size={24} />
        )}
      </div>

      <div className="task-body">
        <div className="task-title-row">
          <div className="task-title">
            <h3 title={task.title || task.url}>{task.title || task.url}</h3>
            <span className="muted small ellipsis" title={task.url}>
              {task.url}
            </span>
          </div>
          <div className="task-badges">
            <Badge tone={toneFor(task.state)}>{stateLabel(task.state)}</Badge>
            {task.playlistIndex ? <Badge>#{task.playlistIndex}</Badge> : null}
          </div>
        </div>

        {active ? (
          <div className="progress-wrap">
            <div className="progress" role="progressbar" aria-valuenow={percent}>
              <div className="progress-fill" style={{ width: `${percent}%` }} />
            </div>
            <div className="progress-meta">
              <span>{percent.toFixed(1)}%</span>
              <span>
                {formatBytes(task.downloadedBytes)}
                {task.totalBytes ? ` / ${formatBytes(task.totalBytes)}` : ""}
              </span>
              {task.speed ? <span>{formatSpeed(task.speed)}</span> : null}
              {task.eta !== null ? <span>ETA {formatEta(task.eta)}</span> : null}
            </div>
          </div>
        ) : null}

        {task.error ? (
          <div className="inline-error compact">
            <Icon name="alert" />
            <span>{task.error}</span>
          </div>
        ) : null}

        {task.outputPath && task.state === "completed" ? (
          <div className="output-row">
            <Icon name="file" size={15} />
            <span className="ellipsis" title={task.outputPath}>
              {basename(task.outputPath)}
            </span>
            <button
              className="btn tiny ghost"
              onClick={() =>
                act(() => api.revealPath(task.outputPath as string), "Shown in file manager")
              }
            >
              Reveal
            </button>
          </div>
        ) : null}

        <div className="task-actions">
          {active && task.state !== "paused" ? (
            <button
              className="btn tiny"
              disabled={busy}
              onClick={() => act(() => api.pauseTask(task.id), "Task paused")}
            >
              <Icon name="pause" size={14} /> Pause
            </button>
          ) : null}
          {(task.state === "paused" || task.state === "cancelled") ? (
            <button
              className="btn tiny"
              disabled={busy}
              onClick={() => act(() => api.resumeTask(task.id), "Task resumed")}
            >
              <Icon name="play" size={14} /> Resume
            </button>
          ) : null}
          {active ? (
            <button
              className="btn tiny"
              disabled={busy}
              onClick={() => act(() => api.cancelTask(task.id), "Task cancelled")}
            >
              <Icon name="x" size={14} /> Cancel
            </button>
          ) : null}
          {task.state === "failed" || task.state === "cancelled" ? (
            <button
              className="btn tiny"
              disabled={busy}
              onClick={() => act(() => api.retryTask(task.id), "Task re-queued")}
            >
              <Icon name="refresh" size={14} /> Retry
            </button>
          ) : null}
          <button className="btn tiny ghost" onClick={() => onLog(task.id)}>
            <Icon name="file" size={14} /> Log
          </button>
          <button
            className="btn tiny ghost"
            onClick={() => setExpanded((value) => !value)}
            aria-expanded={expanded}
          >
            <Icon name="chevron" size={14} /> Command
          </button>
          {!active ? (
            <button
              className="btn tiny ghost"
              disabled={busy}
              onClick={() => act(() => api.removeTask(task.id), "Task removed")}
            >
              <Icon name="trash" size={14} />
            </button>
          ) : null}
          <span className="spacer" />
          {task.state === "queued" ? (
            <span className="muted small">Position {index + 1} of {queueLength}</span>
          ) : null}
        </div>

        {expanded ? (
          <div className="command-block">
            <pre>{task.commandPreview || "Command preview unavailable."}</pre>
            <button
              className="btn tiny"
              onClick={() => {
                navigator.clipboard.writeText(task.commandPreview);
                showToast("Command copied", "success");
              }}
            >
              <Icon name="copy" size={13} /> Copy
            </button>
          </div>
        ) : null}

        {task.logTail.length > 0 && active ? (
          <pre className="log-inline">{task.logTail.slice(-4).join("\n")}</pre>
        ) : null}
      </div>
    </article>
  );
}

export function QueuePage({ tasks, onRefresh, showToast }: Props) {
  const [filter, setFilter] = useState<Filter>("all");
  const [logTask, setLogTask] = useState<string | null>(null);
  const [log, setLog] = useState("");
  const [logLoading, setLogLoading] = useState(false);
  const logRef = useRef<HTMLPreElement | null>(null);

  const filtered = useMemo(() => {
    switch (filter) {
      case "active":
        return tasks.filter(isActive);
      case "done":
        return tasks.filter((task) => task.state === "completed");
      case "failed":
        return tasks.filter((task) => task.state === "failed" || task.state === "cancelled");
      default:
        return tasks;
    }
  }, [tasks, filter]);

  const counts = useMemo(
    () => ({
      all: tasks.length,
      active: tasks.filter(isActive).length,
      done: tasks.filter((task) => task.state === "completed").length,
      failed: tasks.filter((task) => task.state === "failed" || task.state === "cancelled").length,
    }),
    [tasks],
  );

  useEffect(() => {
    if (!logTask) return;
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      setLogLoading(true);
      try {
        const text = await api.getTaskLog(logTask);
        if (!cancelled) setLog(text);
      } catch (error) {
        if (!cancelled) setLog(String(error));
      } finally {
        if (!cancelled) setLogLoading(false);
      }
    }, 250);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [logTask, tasks]);

  useEffect(() => {
    if (logRef.current) logRef.current.scrollTop = logRef.current.scrollHeight;
  }, [log]);

  const queued = tasks.filter((task) => task.state === "queued");

  async function move(task: Task, direction: -1 | 1) {
    const index = queued.findIndex((item) => item.id === task.id);
    const next = index + direction;
    if (index < 0 || next < 0 || next >= queued.length) return;
    const ids = queued.map((item) => item.id);
    [ids[index], ids[next]] = [ids[next], ids[index]];
    try {
      await api.reorderTasks(ids);
      onRefresh();
    } catch (error) {
      showToast(String(error), "error");
    }
  }

  async function clearFinished() {
    try {
      await api.clearFinishedTasks();
      onRefresh();
      showToast("Finished tasks cleared", "success");
    } catch (error) {
      showToast(String(error), "error");
    }
  }

  return (
    <div className="page queue-page">
      <header className="page-head">
        <div>
          <h1>Queue</h1>
          <p className="muted">
            Downloads run sequentially in the order below. Pause or reorder without losing work.
          </p>
        </div>
        <div className="row gap-sm">
          <button className="btn ghost" onClick={onRefresh}>
            <Icon name="refresh" /> Refresh
          </button>
          <button className="btn ghost" onClick={clearFinished} disabled={counts.done === 0}>
            <Icon name="trash" /> Clear finished
          </button>
        </div>
      </header>

      <div className="segmented queue-filters" role="tablist" aria-label="Queue filter">
        {(["all", "active", "done", "failed"] as const).map((value) => (
          <button
            key={value}
            role="tab"
            aria-selected={filter === value}
            className={filter === value ? "active" : ""}
            onClick={() => setFilter(value)}
          >
            {value === "all"
              ? "All"
              : value === "active"
                ? "Active"
                : value === "done"
                  ? "Completed"
                  : "Failed"}{" "}
            <span className="count">{counts[value]}</span>
          </button>
        ))}
      </div>

      {queued.length > 1 ? (
        <div className="card queue-order">
          <div>
            <h3>Queued order</h3>
            <p className="muted small">Use the arrows to change what starts next.</p>
          </div>
          <ol className="order-list">
            {queued.map((task) => (
              <li key={task.id}>
                <span className="ellipsis">{task.title || task.url}</span>
                <span className="row gap-xs">
                  <button className="icon-btn" onClick={() => move(task, -1)} aria-label="Move up">
                    <Icon name="arrowUp" size={14} />
                  </button>
                  <button className="icon-btn" onClick={() => move(task, 1)} aria-label="Move down">
                    <Icon name="arrowDown" size={14} />
                  </button>
                </span>
              </li>
            ))}
          </ol>
        </div>
      ) : null}

      {filtered.length === 0 ? (
        <EmptyState
          icon="queue"
          title={tasks.length === 0 ? "The queue is empty" : "Nothing matches this filter"}
          description={
            tasks.length === 0
              ? "Downloads you start from the Download screen appear here with live progress."
              : "Try another filter to see the rest of the queue."
          }
        />
      ) : (
        <div className="task-list">
          {filtered.map((task, index) => (
            <TaskRow
              key={task.id}
              task={task}
              index={index}
              queueLength={queued.length}
              onLog={setLogTask}
              onRefresh={onRefresh}
              showToast={showToast}
            />
          ))}
        </div>
      )}

      {logTask ? (
        <div className="modal-backdrop" role="dialog" aria-modal="true" onClick={() => setLogTask(null)}>
          <div className="modal log-modal" onClick={(event) => event.stopPropagation()}>
            <div className="modal-head">
              <div>
                <h2>Task log</h2>
                <p className="muted small">
                  {tasks.find((task) => task.id === logTask)?.title || logTask}
                </p>
              </div>
              <button className="icon-btn" onClick={() => setLogTask(null)} aria-label="Close log">
                <Icon name="x" />
              </button>
            </div>
            <pre className="log-view" ref={logRef}>
              {logLoading && !log ? "Loading…" : log || "No log output yet."}
            </pre>
            <div className="modal-actions">
              <button
                className="btn"
                onClick={() => {
                  navigator.clipboard.writeText(log);
                  showToast("Log copied", "success");
                }}
              >
                <Icon name="copy" /> Copy
              </button>
              <button
                className="btn ghost"
                onClick={async () => {
                  try {
                    const path = await save({ defaultPath: "fetchly-task.log" });
                    if (path) {
                      await api.exportTaskLog(logTask, path);
                      showToast("Log exported", "success");
                    }
                  } catch (error) {
                    showToast(String(error), "error");
                  }
                }}
              >
                <Icon name="file" /> Export
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
