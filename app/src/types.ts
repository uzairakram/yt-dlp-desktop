export type Theme = "light" | "dark" | "system";
export type EngineMode = "bundled" | "system";
export type FormatMode = "simple" | "manual" | "advanced";
export type PlaylistMode = "auto" | "singleVideo" | "entirePlaylist";
export type OverwritePolicy = "skip" | "overwrite" | "continue";
export type TaskState =
  | "queued"
  | "fetchingMetadata"
  | "downloading"
  | "postProcessing"
  | "paused"
  | "completed"
  | "failed"
  | "cancelled";

export interface FormatOptions {
  mode: FormatMode;
  simpleSelector: string;
  videoFormatId: string;
  audioFormatId: string;
  selector: string;
  sort: string[];
  mergeOutputFormat: string;
  checkFormats: boolean;
  allowUnplayableFormats: boolean;
}

export interface OutputOptions {
  directory: string;
  template: string;
  restrictFilenames: boolean;
  windowsFilenames: boolean;
  trimFilenames: number | null;
  overwrite: OverwritePolicy;
  tempDir: string;
  writeDescription: boolean;
  writeInfoJson: boolean;
  writeComments: boolean;
  writeAnnotations: boolean;
  setMtime: boolean;
}

export interface PlaylistOptions {
  mode: PlaylistMode;
  items: string;
  start: number | null;
  end: number | null;
  reverse: boolean;
  random: boolean;
  date: string;
  dateBefore: string;
  dateAfter: string;
  minFilesize: string;
  maxFilesize: string;
  matchFilter: string;
  downloadArchive: string;
  maxDownloads: number | null;
  breakOnExisting: boolean;
}

export interface SubtitleOptions {
  writeSubs: boolean;
  writeAutoSubs: boolean;
  languages: string;
  format: string;
  convertTo: string;
  embed: boolean;
  writeThumbnail: boolean;
  embedThumbnail: boolean;
  convertThumbnails: string;
  embedMetadata: boolean;
  embedChapters: boolean;
  splitChapters: boolean;
  downloadSections: string;
}

export interface PostProcessOptions {
  extractAudio: boolean;
  audioFormat: string;
  audioQuality: string;
  remuxVideo: string;
  recodeVideo: string;
  sponsorblockMark: string[];
  sponsorblockRemove: string[];
  sponsorblockApi: string;
  postprocessorArgs: string[];
  exec: string[];
  keepVideo: boolean;
  fixup: string;
}

export interface NetworkOptions {
  proxy: string;
  limitRate: string;
  retries: number | null;
  fragmentRetries: number | null;
  socketTimeout: number | null;
  sourceAddress: string;
  concurrentFragments: number | null;
  downloader: string;
  downloaderArgs: string[];
  userAgent: string;
  addHeaders: string[];
  noCheckCertificates: boolean;
  impersonate: string;
  geoVerificationProxy: string;
  xff: string;
}

export interface AuthOptions {
  cookiesFromBrowser: string;
  cookiesFile: string;
  username: string;
  credentialAccount: string;
  netrc: boolean;
  ageLimit: number | null;
}

export interface LiveOptions {
  liveFromStart: boolean;
  waitForVideo: string;
  hlsUseMpegts: boolean;
  hlsPreferNative: boolean;
}

export interface DownloadOptions {
  format: FormatOptions;
  output: OutputOptions;
  playlist: PlaylistOptions;
  subtitles: SubtitleOptions;
  postprocess: PostProcessOptions;
  network: NetworkOptions;
  auth: AuthOptions;
  live: LiveOptions;
  advancedArgs: string;
  skipDownload: boolean;
  ffmpegLocation: string;
  configLocations: string[];
  ignoreConfig: boolean;
  pluginDirs: string[];
  verbose: boolean;
  noWarnings: boolean;
}

export interface AppSettings {
  engineMode: EngineMode;
  ytdlpPath: string;
  ffmpegPath: string;
  outputDir: string;
  tempDir: string;
  concurrency: number;
  theme: Theme;
  proxy: string;
  rateLimit: string;
  notifyOnComplete: boolean;
  checkYtdlpUpdates: boolean;
  minimumYtdlpVersion: string;
  updateChannel: string;
  language: string;
  pluginDirs: string[];
  clipboardMonitor: boolean;
  sellMessage: string;
}

export interface Chapter {
  startTime: number | null;
  endTime: number | null;
  title: string | null;
}

export interface SubtitleTrack {
  ext: string | null;
  url: string | null;
  name: string | null;
}

export interface Thumbnail {
  id: string | null;
  url: string | null;
  width: number | null;
  height: number | null;
  preference: number | null;
}

export interface FormatInfo {
  formatId: string | null;
  formatNote: string | null;
  ext: string | null;
  resolution: string | null;
  width: number | null;
  height: number | null;
  fps: number | null;
  vcodec: string | null;
  acodec: string | null;
  dynamicRange: string | null;
  abr: number | null;
  vbr: number | null;
  tbr: number | null;
  asr: number | null;
  audioChannels: number | null;
  filesize: number | null;
  filesizeApprox: number | null;
  protocol: string | null;
  language: string | null;
  quality: number | null;
  hasDrm: boolean | null;
  format: string | null;
}

export interface MediaMetadata {
  id: string | null;
  title: string | null;
  description: string | null;
  uploader: string | null;
  uploaderId: string | null;
  channel: string | null;
  channelId: string | null;
  channelUrl: string | null;
  webpageUrl: string | null;
  originalUrl: string | null;
  thumbnail: string | null;
  thumbnails: Thumbnail[];
  duration: number | null;
  durationString: string | null;
  uploadDate: string | null;
  timestamp: number | null;
  viewCount: number | null;
  likeCount: number | null;
  commentCount: number | null;
  ageLimit: number | null;
  isLive: boolean | null;
  wasLive: boolean | null;
  liveStatus: string | null;
  extractor: string | null;
  extractorKey: string | null;
  formats: FormatInfo[];
  chapters: Chapter[];
  subtitles: Record<string, SubtitleTrack[]>;
  automaticCaptions: Record<string, SubtitleTrack[]>;
  entries: MediaMetadata[];
  playlistCount: number | null;
  playlistTitle: string | null;
  playlistId: string | null;
  playlistIndex: number | null;
  nEntries: number | null;
  itemType: string | null;
}

export interface ProgressUpdate {
  status: string;
  downloadedBytes: number | null;
  totalBytes: number | null;
  speed: number | null;
  eta: number | null;
  fragmentIndex: number | null;
  fragmentCount: number | null;
  percent: number | null;
  raw: string;
}

export interface Task {
  id: string;
  url: string;
  title: string | null;
  thumbnail: string | null;
  site: string | null;
  state: TaskState;
  progress: number;
  speed: number | null;
  eta: number | null;
  totalBytes: number | null;
  downloadedBytes: number | null;
  playlistIndex: number | null;
  presetId: string | null;
  commandPreview: string;
  logTail: string[];
  exitCode: number | null;
  error: string | null;
  errorKind: string | null;
  outputPath: string | null;
  createdAt: string;
  updatedAt: string;
  position: number;
}

export interface HistoryEntry {
  id: string;
  taskId: string | null;
  url: string;
  title: string;
  thumbnail: string | null;
  site: string | null;
  path: string;
  sizeBytes: number | null;
  options: DownloadOptions;
  commandPreview: string;
  completedAt: string;
}

export interface Preset {
  id: string;
  name: string;
  description: string;
  builtin: boolean;
  options: DownloadOptions;
}

export interface ToolReport {
  name: string;
  path: string | null;
  version: string | null;
  source: "settings" | "managed" | "bundled" | "system" | null;
  available: boolean;
  note: string;
}

export interface DependencyReport {
  ytdlp: ToolReport;
  ffmpeg: ToolReport;
  ffprobe: ToolReport;
  jsRuntime: ToolReport;
  outputDir: string;
  managedBinDir: string;
  warnings: string[];
}

export interface Bootstrap {
  settings: AppSettings;
  tasks: Task[];
  history: HistoryEntry[];
  presets: Preset[];
  appVersion: string;
  platform: string;
  outputDir: string;
  managedBinDir: string;
}

export interface PreviewResponse {
  preview: string;
  notes: string[];
  usesConfig: boolean;
  estimatedLength: number;
}

export interface CoverageEntry {
  option: string;
  category: string;
  inUi: boolean;
  viaAdvancedArguments: boolean;
  description: string;
}

export interface CoverageReport {
  total: number;
  inUi: number;
  viaAdvancedArguments: number;
  entries: CoverageEntry[];
}

export interface AdvancedArgsReport {
  valid: boolean;
  unknownOptions: string[];
  warnings: string[];
}

export interface FailureInfo {
  kind: string;
  message: string;
  suggestion: string;
  exitCode: number | null;
  lastLines: string[];
}

export type CoreEvent =
  | { type: "taskUpdated"; task: Task }
  | { type: "taskProgress"; taskId: string; state: TaskState; progress: ProgressUpdate }
  | { type: "taskLog"; taskId: string; stream: "stdout" | "stderr"; line: string }
  | { type: "taskCompleted"; task: Task; history: HistoryEntry }
  | { type: "taskFailed"; task: Task; failure: FailureInfo }
  | { type: "queueChanged" }
  | { type: "historyChanged" }
  | { type: "settingsChanged" }
  | { type: "dependenciesChanged" };

export function defaultDownloadOptions(): DownloadOptions {
  return {
    format: {
      mode: "simple",
      simpleSelector: "bestvideo*+bestaudio/best",
      videoFormatId: "",
      audioFormatId: "",
      selector: "",
      sort: [],
      mergeOutputFormat: "mp4",
      checkFormats: false,
      allowUnplayableFormats: false,
    },
    output: {
      directory: "",
      template: "%(title)s [%(id)s].%(ext)s",
      restrictFilenames: false,
      windowsFilenames: false,
      trimFilenames: null,
      overwrite: "continue",
      tempDir: "",
      writeDescription: false,
      writeInfoJson: false,
      writeComments: false,
      writeAnnotations: false,
      setMtime: false,
    },
    playlist: {
      mode: "auto",
      items: "",
      start: null,
      end: null,
      reverse: false,
      random: false,
      date: "",
      dateBefore: "",
      dateAfter: "",
      minFilesize: "",
      maxFilesize: "",
      matchFilter: "",
      downloadArchive: "",
      maxDownloads: null,
      breakOnExisting: false,
    },
    subtitles: {
      writeSubs: false,
      writeAutoSubs: false,
      languages: "en",
      format: "",
      convertTo: "",
      embed: false,
      writeThumbnail: false,
      embedThumbnail: false,
      convertThumbnails: "",
      embedMetadata: false,
      embedChapters: false,
      splitChapters: false,
      downloadSections: "",
    },
    postprocess: {
      extractAudio: false,
      audioFormat: "mp3",
      audioQuality: "0",
      remuxVideo: "",
      recodeVideo: "",
      sponsorblockMark: [],
      sponsorblockRemove: [],
      sponsorblockApi: "https://sponsor.ajay.app",
      postprocessorArgs: [],
      exec: [],
      keepVideo: false,
      fixup: "",
    },
    network: {
      proxy: "",
      limitRate: "",
      retries: null,
      fragmentRetries: null,
      socketTimeout: null,
      sourceAddress: "",
      concurrentFragments: null,
      downloader: "",
      downloaderArgs: [],
      userAgent: "",
      addHeaders: [],
      noCheckCertificates: false,
      impersonate: "",
      geoVerificationProxy: "",
      xff: "",
    },
    auth: {
      cookiesFromBrowser: "",
      cookiesFile: "",
      username: "",
      credentialAccount: "",
      netrc: false,
      ageLimit: null,
    },
    live: {
      liveFromStart: false,
      waitForVideo: "",
      hlsUseMpegts: false,
      hlsPreferNative: false,
    },
    advancedArgs: "",
    skipDownload: false,
    ffmpegLocation: "",
    configLocations: [],
    ignoreConfig: false,
    pluginDirs: [],
    verbose: false,
    noWarnings: false,
  };
}

export function defaultSettings(): AppSettings {
  return {
    engineMode: "bundled",
    ytdlpPath: "",
    ffmpegPath: "",
    outputDir: "",
    tempDir: "",
    concurrency: 2,
    theme: "system",
    proxy: "",
    rateLimit: "",
    notifyOnComplete: true,
    checkYtdlpUpdates: true,
    minimumYtdlpVersion: "2025.01.01",
    updateChannel: "stable",
    language: "en",
    pluginDirs: [],
    clipboardMonitor: false,
    sellMessage: "",
  };
}

export const SPONSOR_CATEGORIES = [
  "sponsor",
  "selfpromo",
  "interaction",
  "intro",
  "outro",
  "preview",
  "filler",
  "music_offtopic",
] as const;
