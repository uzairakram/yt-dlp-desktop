import { useCallback, useEffect, useRef, useState } from "react";

import { api, listenCoreEvents, listenLagged } from "./api";
import { FirstRunNotice } from "./components/FirstRunNotice";
import { Icon, Logo } from "./components/Icon";
import { DownloadPage } from "./pages/DownloadPage";
import { HistoryPage } from "./pages/HistoryPage";
import { QueuePage } from "./pages/QueuePage";
import { SettingsPage } from "./pages/SettingsPage";
import type {
  AppSettings,
  Bootstrap,
  CoreEvent,
  DependencyReport,
  HistoryEntry,
  Preset,
  Task,
} from "./types";

type Page = "download" | "queue" | "history" | "settings";

const NAV: { id: Page; label: string; icon: string }[] = [
  { id: "download", label: "Download", icon: "download" },
  { id: "queue", label: "Queue", icon: "queue" },
  { id: "history", label: "History", icon: "history" },
  { id: "settings", label: "Settings", icon: "settings" },
];

interface Toast {
  id: number;
  message: string;
  kind: "info" | "success" | "error";
}

const LEGAL_KEY = "fetchly.legal.accepted.v1";

function isActive(task: Task) {
  return !["completed", "failed", "cancelled"].includes(task.state);
}

export default function App() {
  const [page, setPage] = useState<Page>(
    () => (localStorage.getItem("fetchly.page") as Page) || "download",
  );
  const [bootstrap, setBootstrap] = useState<Bootstrap | null>(null);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [tasks, setTasks] = useState<Task[]>([]);
  const [history, setHistory] = useState<HistoryEntry[]>([]);
  const [presets, setPresets] = useState<Preset[]>([]);
  const [dependencies, setDependencies] = useState<DependencyReport | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [legalAccepted, setLegalAccepted] = useState(
    () => localStorage.getItem(LEGAL_KEY) === "1",
  );
  const [toasts, setToasts] = useState<Toast[]>([]);
  const toastId = useRef(0);
  const refreshTimer = useRef<number | null>(null);

  const showToast = useCallback(
    (message: string, kind: "info" | "success" | "error" = "info") => {
      const id = ++toastId.current;
      setToasts((prev) => [...prev.slice(-3), { id, message, kind }]);
      window.setTimeout(() => {
        setToasts((prev) => prev.filter((toast) => toast.id !== id));
      }, 4200);
    },
    [],
  );

  const refreshTasks = useCallback(async () => {
    try {
      setTasks(await api.listTasks());
    } catch (error) {
      console.error(error);
    }
  }, []);

  const refreshHistory = useCallback(async () => {
    try {
      setHistory(await api.listHistory(500, 0));
    } catch (error) {
      console.error(error);
    }
  }, []);

  const refreshPresets = useCallback(async () => {
    try {
      setPresets(await api.getPresets());
    } catch (error) {
      console.error(error);
    }
  }, []);

  const refreshDependencies = useCallback(async () => {
    try {
      setDependencies(await api.getDependencies());
    } catch (error) {
      console.error(error);
    }
  }, []);

  const scheduleRefresh = useCallback(() => {
    if (refreshTimer.current !== null) window.clearTimeout(refreshTimer.current);
    refreshTimer.current = window.setTimeout(() => {
      refreshTimer.current = null;
      void refreshTasks();
    }, 180);
  }, [refreshTasks]);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const data = await api.getBootstrap();
        if (cancelled) return;
        setBootstrap(data);
        setSettings(data.settings);
        setTasks(data.tasks);
        setHistory(data.history);
        setPresets(data.presets.length ? data.presets : await api.getPresets());
      } catch (error) {
        if (!cancelled) setLoadError(String(error));
      }
      void refreshDependencies();
    })();
    return () => {
      cancelled = true;
    };
  }, [refreshDependencies]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let unlistenLagged: (() => void) | undefined;
    let cancelled = false;

    (async () => {
      unlisten = await listenCoreEvents((event: CoreEvent) => {
        switch (event.type) {
          case "taskUpdated":
            setTasks((prev) => {
              const index = prev.findIndex((task) => task.id === event.task.id);
              if (index < 0) return [...prev, event.task];
              const next = [...prev];
              next[index] = event.task;
              return next;
            });
            break;
          case "taskProgress":
            setTasks((prev) =>
              prev.map((task) =>
                task.id === event.taskId
                  ? {
                      ...task,
                      state: event.state,
                      progress: event.progress.percent ?? task.progress,
                      speed: event.progress.speed ?? task.speed,
                      eta: event.progress.eta ?? task.eta,
                      downloadedBytes:
                        event.progress.downloadedBytes ?? task.downloadedBytes,
                      totalBytes: event.progress.totalBytes ?? task.totalBytes,
                    }
                  : task,
              ),
            );
            break;
          case "taskLog":
            setTasks((prev) =>
              prev.map((task) =>
                task.id === event.taskId
                  ? { ...task, logTail: [...task.logTail, event.line].slice(-200) }
                  : task,
              ),
            );
            break;
          case "taskCompleted":
            setTasks((prev) =>
              prev.map((task) => (task.id === event.task.id ? event.task : task)),
            );
            void refreshHistory();
            break;
          case "taskFailed":
            setTasks((prev) =>
              prev.map((task) => (task.id === event.task.id ? event.task : task)),
            );
            break;
          case "queueChanged":
            scheduleRefresh();
            break;
          case "historyChanged":
            void refreshHistory();
            break;
          case "settingsChanged":
            void api.getSettings().then(setSettings).catch(() => undefined);
            break;
          case "dependenciesChanged":
            void refreshDependencies();
            break;
        }
      });
      unlistenLagged = await listenLagged(() => {
        void refreshTasks();
        void refreshHistory();
      });
      if (cancelled) {
        unlisten?.();
        unlistenLagged?.();
      }
    })();

    return () => {
      cancelled = true;
      unlisten?.();
      unlistenLagged?.();
    };
  }, [refreshDependencies, refreshHistory, refreshTasks, scheduleRefresh]);

  useEffect(() => {
    localStorage.setItem("fetchly.page", page);
  }, [page]);

  useEffect(() => {
    if (!settings) return;
    const root = document.documentElement;
    const apply = () => {
      const prefersDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
      const theme = settings.theme === "system" ? (prefersDark ? "dark" : "light") : settings.theme;
      root.dataset.theme = theme;
    };
    apply();
    if (settings.theme === "system") {
      const query = window.matchMedia("(prefers-color-scheme: dark)");
      query.addEventListener("change", apply);
      return () => query.removeEventListener("change", apply);
    }
  }, [settings]);

  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      if (!(event.metaKey || event.ctrlKey)) return;
      const map: Record<string, Page> = {
        "1": "download",
        "2": "queue",
        "3": "history",
        ",": "settings",
      };
      const target = map[event.key];
      if (target) {
        event.preventDefault();
        setPage(target);
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  if (loadError) {
    return (
      <div className="loading-screen">
        <Logo size={54} />
        <h1>Fetchly could not start</h1>
        <p className="muted">{loadError}</p>
        <button className="btn" onClick={() => window.location.reload()}>
          <Icon name="refresh" /> Retry
        </button>
      </div>
    );
  }

  if (!bootstrap || !settings) {
    return (
      <div className="loading-screen">
        <Logo size={54} />
        <div className="loading-bar">
          <span />
        </div>
        <p className="muted">Opening the engine…</p>
      </div>
    );
  }

  const activeCount = tasks.filter(isActive).length;
  const ytdlpReady = dependencies?.ytdlp.available ?? false;

  return (
    <div className="app-shell">
      {!legalAccepted ? (
        <FirstRunNotice
          onAccept={() => {
            localStorage.setItem(LEGAL_KEY, "1");
            setLegalAccepted(true);
          }}
        />
      ) : null}

      <aside className="sidebar">
        <div className="brand">
          <Logo size={36} />
          <div>
            <strong>Fetchly</strong>
            <span className="muted small">yt-dlp desktop</span>
          </div>
        </div>

        <nav className="nav" aria-label="Main">
          {NAV.map((item) => (
            <button
              key={item.id}
              className={`nav-item ${page === item.id ? "active" : ""}`}
              onClick={() => setPage(item.id)}
              aria-current={page === item.id ? "page" : undefined}
            >
              <Icon name={item.icon} />
              <span>{item.label}</span>
              {item.id === "queue" && activeCount > 0 ? (
                <span className="nav-count">{activeCount}</span>
              ) : null}
            </button>
          ))}
        </nav>

        <div className="sidebar-foot">
          <button
            className={`engine-status ${ytdlpReady ? "ready" : "missing"}`}
            onClick={() => setPage("settings")}
            title={dependencies?.ytdlp.path || "yt-dlp not found"}
          >
            <span className="status-dot" />
            <span>
              <strong>{ytdlpReady ? "Engine ready" : "Engine missing"}</strong>
              <span className="muted small">
                {dependencies?.ytdlp.version || "Set up yt-dlp"}
              </span>
            </span>
          </button>
          <div className="legal-note">
            Downloaded content is your responsibility. Respect site terms and copyright.
          </div>
        </div>
      </aside>

      <main className="app-main">
        <div className="app-scroll">
          {page === "download" ? (
            <DownloadPage
              settings={settings}
              presets={presets}
              dependencies={dependencies}
              onQueued={() => {
                void refreshTasks();
                void refreshHistory();
                setPage("queue");
              }}
              onOpenSettings={() => setPage("settings")}
              onPresetsChanged={() => void refreshPresets()}
              showToast={showToast}
            />
          ) : null}

          {page === "queue" ? (
            <QueuePage
              tasks={tasks}
              onRefresh={() => void refreshTasks()}
              showToast={showToast}
            />
          ) : null}

          {page === "history" ? (
            <HistoryPage
              entries={history}
              onRefresh={() => {
                void refreshHistory();
                void refreshTasks();
              }}
              showToast={showToast}
            />
          ) : null}

          {page === "settings" ? (
            <SettingsPage
              settings={settings}
              dependencies={dependencies}
              onSettingsChanged={(next) => setSettings(next)}
              onDependenciesChanged={() => void refreshDependencies()}
              showToast={showToast}
            />
          ) : null}
        </div>

        <footer className="app-foot">
          <span>Fetchly v{bootstrap.appVersion}</span>
          <span className="muted">{bootstrap.platform}</span>
          <span className="spacer" />
          <span className="muted">
            Engine {dependencies?.ytdlp.version || "not detected"} · Output {bootstrap.outputDir}
          </span>
        </footer>
      </main>

      <div className="toast-stack" role="status" aria-live="polite">
        {toasts.map((toast) => (
          <div key={toast.id} className={`toast ${toast.kind}`}>
            <Icon
              name={toast.kind === "error" ? "alert" : toast.kind === "success" ? "check" : "info"}
              size={16}
            />
            <span>{toast.message}</span>
          </div>
        ))}
      </div>
    </div>
  );
}
