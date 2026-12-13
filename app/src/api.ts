import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AdvancedArgsReport,
  AppSettings,
  Bootstrap,
  CoreEvent,
  CoverageReport,
  DependencyReport,
  DownloadOptions,
  HistoryEntry,
  MediaMetadata,
  Preset,
  PreviewResponse,
  Task,
} from "./types";

export interface MediaSummaryInput {
  title?: string | null;
  thumbnail?: string | null;
  site?: string | null;
  playlistIndex?: number | null;
}

export interface EnqueueDownloadInput {
  urls: string[];
  options: DownloadOptions;
  presetId?: string | null;
  metadata?: MediaSummaryInput | null;
  confirmExec?: boolean;
}

export interface AppPaths {
  data: string;
  config: string;
  logs: string;
  bin: string;
  plugins: string;
  downloads: string;
}

export const api = {
  getBootstrap: () => invoke<Bootstrap>("get_bootstrap"),
  getSettings: () => invoke<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) => invoke<AppSettings>("save_settings", { settings }),
  resetSettings: () => invoke<AppSettings>("reset_settings"),
  getDependencies: () => invoke<DependencyReport>("get_dependencies"),
  updateYtdlp: (channel: string) => invoke<string>("update_ytdlp", { channel }),
  rollbackYtdlp: () => invoke<string>("rollback_ytdlp"),

  fetchMetadata: (url: string, cookiesFromBrowser?: string, proxy?: string) =>
    invoke<MediaMetadata>("fetch_metadata", {
      url,
      cookiesFromBrowser: cookiesFromBrowser || null,
      proxy: proxy || null,
    }),

  commandPreview: (urls: string[], options: DownloadOptions) =>
    invoke<PreviewResponse>("command_preview", {
      request: { urls, options },
    }),

  enqueueDownload: (request: EnqueueDownloadInput) =>
    invoke<Task[]>("enqueue_download", { request }),

  listTasks: () => invoke<Task[]>("list_tasks"),
  pauseTask: (id: string) => invoke<void>("pause_task", { id }),
  resumeTask: (id: string) => invoke<void>("resume_task", { id }),
  cancelTask: (id: string) => invoke<void>("cancel_task", { id }),
  retryTask: (id: string) => invoke<void>("retry_task", { id }),
  removeTask: (id: string) => invoke<void>("remove_task", { id }),
  reorderTasks: (ids: string[]) => invoke<void>("reorder_tasks", { ids }),
  clearFinishedTasks: () => invoke<void>("clear_finished_tasks"),
  getTaskLog: (id: string) => invoke<string>("get_task_log", { id }),
  exportTaskLog: (id: string, path: string) => invoke<void>("export_task_log", { id, path }),

  listHistory: (limit: number, offset: number) =>
    invoke<HistoryEntry[]>("list_history", { limit, offset }),
  deleteHistory: (id: string, deleteFile: boolean) =>
    invoke<void>("delete_history", { id, deleteFile }),
  redownloadHistory: (id: string) => invoke<Task>("redownload_history", { id }),

  getPresets: () => invoke<Preset[]>("get_presets"),
  savePreset: (preset: Preset) => invoke<Preset>("save_preset", { preset }),
  deletePreset: (id: string) => invoke<boolean>("delete_preset", { id }),
  exportPresets: (path: string) => invoke<void>("export_presets", { path }),
  importPresets: (path: string) => invoke<Preset[]>("import_presets", { path }),

  getCoverage: () => invoke<CoverageReport>("get_coverage"),
  exportCoverage: (format: "csv" | "html", path: string) =>
    invoke<void>("export_coverage", { format, path }),
  validateAdvancedArgs: (input: string) =>
    invoke<AdvancedArgsReport>("validate_advanced_args", { input }),

  setCredential: (account: string, secret: string) =>
    invoke<void>("set_credential", { account, secret }),
  deleteCredential: (account: string) => invoke<void>("delete_credential", { account }),

  copyDiagnostics: () => invoke<string>("copy_diagnostics"),
  appPaths: () => invoke<AppPaths>("app_paths"),
  checkUrl: (url: string) => invoke<void>("check_url", { url }),
  revealPath: (path: string) => invoke<void>("reveal_path", { path }),
  openPath: (path: string) => invoke<void>("open_path", { path }),
  readTextFile: (path: string) => invoke<string>("read_text_file", { path }),
};

export function listenCoreEvents(handler: (event: CoreEvent) => void): Promise<UnlistenFn> {
  return listen<CoreEvent>("core://event", (event) => handler(event.payload));
}

export function listenLagged(handler: (count: number) => void): Promise<UnlistenFn> {
  return listen<number>("core://lagged", (event) => handler(event.payload));
}
