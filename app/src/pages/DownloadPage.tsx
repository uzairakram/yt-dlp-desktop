import { useEffect, useMemo, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { readText } from "@tauri-apps/plugin-clipboard-manager";
import { useVirtualizer } from "@tanstack/react-virtual";

import { api } from "../api";
import { Icon } from "../components/Icon";
import { Badge, EmptyState, Field, Section, Toggle } from "../components/ui";
import {
  formatBytes,
  formatCount,
  formatDate,
  formatDuration,
  formatSpeed,
} from "../format";
import {
  defaultDownloadOptions,
  SPONSOR_CATEGORIES,
  type AdvancedArgsReport,
  type AppSettings,
  type DependencyReport,
  type DownloadOptions,
  type FormatInfo,
  type FormatOptions,
  type MediaMetadata,
  type NetworkOptions,
  type OutputOptions,
  type PlaylistOptions,
  type PostProcessOptions,
  type Preset,
  type PreviewResponse,
  type SubtitleOptions,
} from "../types";

interface Props {
  settings: AppSettings;
  presets: Preset[];
  dependencies: DependencyReport | null;
  onQueued: () => void;
  onOpenSettings: () => void;
  onPresetsChanged: () => void;
  showToast: (message: string, kind?: "info" | "success" | "error") => void;
}

const QUALITIES = [
  { value: "best", label: "Best available", selector: "bestvideo*+bestaudio/best" },
  { value: "2160", label: "4K (2160p)", selector: "bestvideo[height<=2160]+bestaudio/best[height<=2160]" },
  { value: "1440", label: "1440p", selector: "bestvideo[height<=1440]+bestaudio/best[height<=1440]" },
  { value: "1080", label: "1080p", selector: "bestvideo[height<=1080]+bestaudio/best[height<=1080]" },
  { value: "720", label: "720p", selector: "bestvideo[height<=720]+bestaudio/best[height<=720]" },
  { value: "480", label: "480p", selector: "bestvideo[height<=480]+bestaudio/best[height<=480]" },
  { value: "audio", label: "Audio only (MP3)", selector: "bestaudio/best", audio: true },
] as const;

const FORMAT_SORT_FIELDS = ["res", "fps", "hdr", "codec", "ext", "size", "br", "lang"];
const TEMPLATE_TOKENS = [
  "%(title)s",
  "%(id)s",
  "%(uploader)s",
  "%(channel)s",
  "%(upload_date)s",
  "%(playlist_index)s",
  "%(resolution)s",
  "%(ext)s",
];
const SUBTITLE_FORMATS = ["srt", "vtt", "ass", "lrc", "best"];

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function renderTemplate(template: string, meta: MediaMetadata | null): string {
  if (!template) return "";
  if (!meta) return template;
  const ext = meta.formats.find((f) => f.acodec && f.acodec !== "none")?.ext || "mp4";
  const resolution =
    meta.formats
      .map((f) => f.height || 0)
      .sort((a, b) => b - a)
      .slice(0, 1)[0] || "";
  const values: Record<string, string> = {
    title: meta.title || "Title",
    id: meta.id || "id",
    uploader: meta.uploader || meta.channel || "uploader",
    channel: meta.channel || meta.uploader || "channel",
    upload_date: meta.uploadDate || "20260101",
    playlist_index: String(meta.playlistIndex || 1).padStart(3, "0"),
    resolution: resolution ? `${resolution}p` : "1080p",
    ext,
  };
  let out = template;
  for (const [key, value] of Object.entries(values)) {
    out = out.split(`%(${key})s`).join(value);
  }
  return out.replace(/%\([^)]*\)s/g, "…");
}

function formatLabel(format: FormatInfo): string {
  const bytes = format.filesize ?? format.filesizeApprox;
  const parts = [
    format.formatId || "?",
    format.ext || "",
    format.resolution || (format.height ? `${format.height}p` : ""),
    format.fps ? `${format.fps}fps` : "",
    format.vcodec && format.vcodec !== "none" ? `v:${format.vcodec}` : "",
    format.acodec && format.acodec !== "none" ? `a:${format.acodec}` : "",
    bytes ? formatBytes(bytes) : "",
  ];
  return parts.filter(Boolean).join(" · ");
}

function PlaylistList({
  entries,
  selected,
  onToggle,
  onSelectAll,
  onClear,
}: {
  entries: MediaMetadata[];
  selected: Set<number>;
  onToggle: (index: number) => void;
  onSelectAll: () => void;
  onClear: () => void;
}) {
  const parentRef = useRef<HTMLDivElement | null>(null);
  const virtualizer = useVirtualizer({
    count: entries.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => 48,
    overscan: 8,
  });

  return (
    <div className="playlist-box">
      <div className="playlist-toolbar">
        <span className="muted small">
          {selected.size} of {entries.length} selected
        </span>
        <div className="row gap-sm">
          <button className="btn tiny" onClick={onSelectAll}>
            Select all
          </button>
          <button className="btn tiny" onClick={onClear}>
            Clear
          </button>
        </div>
      </div>
      <div className="playlist-scroll" ref={parentRef}>
        <div style={{ height: virtualizer.getTotalSize(), position: "relative" }}>
          {virtualizer.getVirtualItems().map((item) => {
            const entry = entries[item.index];
            const checked = selected.has(item.index);
            return (
              <label
                key={item.key}
                className={`playlist-row ${checked ? "selected" : ""}`}
                style={{
                  position: "absolute",
                  top: 0,
                  left: 0,
                  width: "100%",
                  height: item.size,
                  transform: `translateY(${item.start}px)`,
                }}
              >
                <input
                  type="checkbox"
                  checked={checked}
                  onChange={() => onToggle(item.index)}
                />
                <span className="playlist-index">{item.index + 1}</span>
                <span className="playlist-title">{entry.title || entry.id || entry.webpageUrl}</span>
                <span className="muted small">{entry.durationString || formatDuration(entry.duration)}</span>
              </label>
            );
          })}
        </div>
      </div>
    </div>
  );
}

export function DownloadPage({
  settings,
  presets,
  dependencies,
  onQueued,
  onOpenSettings,
  onPresetsChanged,
  showToast,
}: Props) {
  const [text, setText] = useState("");
  const [analyzedUrl, setAnalyzedUrl] = useState<string | null>(null);
  const [meta, setMeta] = useState<MediaMetadata | null>(null);
  const [analyzing, setAnalyzing] = useState(false);
  const [analyzeError, setAnalyzeError] = useState<string | null>(null);
  const [options, setOptions] = useState<DownloadOptions>(() => defaultDownloadOptions());
  const [presetId, setPresetId] = useState("");
  const [selectedEntries, setSelectedEntries] = useState<Set<number>>(new Set());
  const [preview, setPreview] = useState<PreviewResponse | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [advancedReport, setAdvancedReport] = useState<AdvancedArgsReport | null>(null);
  const [showPreviewPanel, setShowPreviewPanel] = useState(true);
  const [dragging, setDragging] = useState(false);
  const [clipboardUrl, setClipboardUrl] = useState<string | null>(null);
  const initializedPreset = useRef(false);

  useEffect(() => {
    if (initializedPreset.current || presets.length === 0) return;
    initializedPreset.current = true;
    const best = presets.find((preset) => preset.id === "best-video") ?? presets[0];
    setPresetId(best.id);
    setOptions(clone(best.options));
  }, [presets]);

  const urls = useMemo(
    () => text.split(/\s+/).map((value) => value.trim()).filter(Boolean),
    [text],
  );
  const primaryUrl = urls[0] || "";
  const targetUrls = useMemo(() => {
    if (meta?.entries.length && analyzedUrl && urls.length === 1) return [analyzedUrl];
    return urls;
  }, [meta, analyzedUrl, urls]);

  useEffect(() => {
    if (!settings.clipboardMonitor) {
      setClipboardUrl(null);
      return;
    }
    let cancelled = false;
    let lastSeen = "";
    const check = async () => {
      if (cancelled || !document.hasFocus() || document.visibilityState !== "visible") return;
      try {
        const value = (await readText()).trim();
        if (!value || value === lastSeen || value.length > 2048) return;
        lastSeen = value;
        if (!/^https?:\/\//i.test(value)) return;
        if (urls.includes(value)) return;
        setClipboardUrl(value);
      } catch {
        // Clipboard access can be denied or unavailable; stay quiet.
      }
    };
    void check();
    const timer = window.setInterval(check, 2000);
    window.addEventListener("focus", check);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
      window.removeEventListener("focus", check);
    };
  }, [settings.clipboardMonitor, urls]);

  function useClipboardUrl() {
    if (!clipboardUrl) return;
    setText((prev) => (prev.trim() ? `${prev.trim()}\n${clipboardUrl}` : clipboardUrl));
    setClipboardUrl(null);
  }

  const videoFormats = useMemo(
    () => (meta?.formats ?? []).filter((format) => format.vcodec && format.vcodec !== "none"),
    [meta],
  );
  const audioFormats = useMemo(
    () => (meta?.formats ?? []).filter((format) => format.acodec && format.acodec !== "none"),
    [meta],
  );

  const setFormat = (patch: Partial<FormatOptions>) =>
    setOptions((prev) => ({ ...prev, format: { ...prev.format, ...patch } }));
  const setOutput = (patch: Partial<OutputOptions>) =>
    setOptions((prev) => ({ ...prev, output: { ...prev.output, ...patch } }));
  const setPlaylist = (patch: Partial<PlaylistOptions>) =>
    setOptions((prev) => ({ ...prev, playlist: { ...prev.playlist, ...patch } }));
  const setSubtitles = (patch: Partial<SubtitleOptions>) =>
    setOptions((prev) => ({ ...prev, subtitles: { ...prev.subtitles, ...patch } }));
  const setPost = (patch: Partial<PostProcessOptions>) =>
    setOptions((prev) => ({ ...prev, postprocess: { ...prev.postprocess, ...patch } }));
  const setNetwork = (patch: Partial<NetworkOptions>) =>
    setOptions((prev) => ({ ...prev, network: { ...prev.network, ...patch } }));
  const setAuth = (patch: Partial<DownloadOptions["auth"]>) =>
    setOptions((prev) => ({ ...prev, auth: { ...prev.auth, ...patch } }));

  const qualityValue = useMemo(() => {
    if (options.postprocess.extractAudio) return "audio";
    const selector = options.format.simpleSelector;
    return QUALITIES.find((q) => "selector" in q && q.selector === selector)?.value ?? "best";
  }, [options.format.simpleSelector, options.postprocess.extractAudio]);

  useEffect(() => {
    let cancelled = false;
    const timer = window.setTimeout(async () => {
      try {
        const result = await api.commandPreview(targetUrls, options);
        if (!cancelled) {
          setPreview(result);
          setPreviewError(null);
        }
      } catch (error) {
        if (!cancelled) setPreviewError(String(error));
      }
    }, 300);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [targetUrls, options]);

  async function analyze() {
    if (!primaryUrl) {
      setAnalyzeError("Paste at least one URL first.");
      return;
    }
    setAnalyzing(true);
    setAnalyzeError(null);
    setMeta(null);
    setSelectedEntries(new Set());
    try {
      const result = await api.fetchMetadata(
        primaryUrl,
        options.auth.cookiesFromBrowser || undefined,
        options.network.proxy || undefined,
      );
      setMeta(result);
      setAnalyzedUrl(primaryUrl);
      if (result.entries.length > 0) {
        setSelectedEntries(new Set(result.entries.map((_, index) => index)));
        setOptions((prev) => ({
          ...prev,
          playlist: { ...prev.playlist, mode: "entirePlaylist" },
        }));
      } else {
        setOptions((prev) => ({
          ...prev,
          playlist: { ...prev.playlist, mode: "auto" },
        }));
      }
    } catch (error) {
      setAnalyzeError(String(error));
    } finally {
      setAnalyzing(false);
    }
  }

  function applyPreset(id: string) {
    setPresetId(id);
    const preset = presets.find((item) => item.id === id);
    if (preset) setOptions(clone(preset.options));
  }

  function applyQuality(value: string) {
    const quality = QUALITIES.find((item) => item.value === value);
    if (!quality) return;
    setFormat({ mode: "simple", simpleSelector: quality.selector });
    setPost({ extractAudio: Boolean("audio" in quality && quality.audio) });
    if ("audio" in quality && quality.audio) {
      setPost({ audioFormat: "mp3", extractAudio: true });
    }
  }

  function applyDefaultPath() {
    if (!options.output.directory) {
      setOutput({ directory: settings.outputDir });
    }
  }

  async function browseOutput() {
    const selected = await open({
      directory: true,
      multiple: false,
      defaultPath: options.output.directory || settings.outputDir,
      title: "Choose download folder",
    });
    if (typeof selected === "string") setOutput({ directory: selected });
  }

  async function importUrls() {
    const selected = await open({
      multiple: false,
      filters: [{ name: "URL list", extensions: ["txt", "csv", "list", "text"] }],
      title: "Import URLs",
    });
    if (typeof selected === "string") {
      try {
        const content = await api.readTextFile(selected);
        setText((prev) => (prev.trim() ? `${prev.trim()}\n${content}` : content));
        showToast("URLs imported", "success");
      } catch (error) {
        showToast(String(error), "error");
      }
    }
  }

  async function saveAsPreset() {
    const name = window.prompt("Name this preset", "My preset");
    if (!name) return;
    const preset: Preset = {
      id: crypto.randomUUID(),
      name,
      description: "Saved from the download screen",
      builtin: false,
      options: clone(options),
    };
    try {
      await api.savePreset(preset);
      onPresetsChanged();
      showToast(`Preset “${name}” saved`, "success");
    } catch (error) {
      showToast(String(error), "error");
    }
  }

  async function validateAdvanced() {
    try {
      setAdvancedReport(await api.validateAdvancedArgs(options.advancedArgs));
    } catch (error) {
      showToast(String(error), "error");
    }
  }

  function toggleCategory(kind: "mark" | "remove", category: string) {
    const key = kind === "mark" ? "sponsorblockMark" : "sponsorblockRemove";
    const current = options.postprocess[key];
    setPost({
      [key]: current.includes(category)
        ? current.filter((item) => item !== category)
        : [...current, category],
    } as Partial<PostProcessOptions>);
  }

  async function startDownload() {
    if (urls.length === 0) {
      showToast("Paste at least one URL.", "error");
      return;
    }
    setBusy(true);
    try {
      for (const url of urls) {
        await api.checkUrl(url);
      }
      let effectiveOptions = clone(options);
      let downloadUrls = urls;
      if (meta?.entries.length && analyzedUrl && urls.length === 1) {
        if (selectedEntries.size === 0) {
          showToast("Select at least one playlist item.", "error");
          return;
        }
        const items = [...selectedEntries]
          .sort((a, b) => a - b)
          .map((index) => String(index + 1))
          .join(",");
        effectiveOptions.playlist = {
          ...effectiveOptions.playlist,
          mode: "entirePlaylist",
          items,
        };
        downloadUrls = [analyzedUrl];
      }
      if (effectiveOptions.postprocess.exec.some((command) => command.trim())) {
        const confirmed = window.confirm(
          "This task runs a custom --exec command after downloading. " +
            "Only continue if you understand and trust that command.",
        );
        if (!confirmed) return;
      }
      const summary = meta
        ? {
            title: meta.playlistTitle || meta.title,
            thumbnail: meta.thumbnail,
            site: meta.extractor,
            playlistIndex: null,
          }
        : null;
      const tasks = await api.enqueueDownload({
        urls: downloadUrls,
        options: effectiveOptions,
        presetId: presetId || null,
        metadata: summary,
        confirmExec: true,
      });
      showToast(
        tasks.length === 1 ? "Download queued" : `${tasks.length} downloads queued`,
        "success",
      );
      onQueued();
    } catch (error) {
      showToast(String(error), "error");
    } finally {
      setBusy(false);
    }
  }

  const depReady = dependencies?.ytdlp.available ?? false;
  const ffmpegReady = dependencies?.ffmpeg.available ?? false;
  const templatePreview = renderTemplate(options.output.template, meta);

  return (
    <div className="page download-page">
      <header className="page-head">
        <div>
          <h1>Download</h1>
          <p className="muted">
            Paste a link, pick a quality, and go. Power-user options are one panel away.
          </p>
        </div>
        <div className="row gap-sm wrap">
          {!depReady && (
            <button className="btn warning" onClick={onOpenSettings}>
              <Icon name="alert" /> Set up yt-dlp
            </button>
          )}
          {depReady && !ffmpegReady && (
            <button className="btn warning" onClick={onOpenSettings}>
              <Icon name="alert" /> ffmpeg missing
            </button>
          )}
          <button className="btn ghost" onClick={saveAsPreset}>
            <Icon name="plus" /> Save preset
          </button>
        </div>
      </header>

      <div className="download-layout">
        <div className="download-main">
          <Section
            title="Links"
            subtitle="One or many URLs, drag and drop, or import a text file."
            className="link-section"
            actions={
              <div className="row gap-sm">
                <button className="btn ghost" onClick={importUrls}>
                  <Icon name="file" /> Import
                </button>
                {text && (
                  <button className="btn ghost" onClick={() => setText("")}>
                    Clear
                  </button>
                )}
              </div>
            }
          >
            <div
              className={`drop-zone ${dragging ? "dragging" : ""}`}
              onDragOver={(event) => {
                event.preventDefault();
                setDragging(true);
              }}
              onDragLeave={() => setDragging(false)}
              onDrop={(event) => {
                event.preventDefault();
                setDragging(false);
                const dropped = event.dataTransfer.getData("text");
                if (dropped) setText((prev) => (prev.trim() ? `${prev.trim()}\n${dropped}` : dropped));
              }}
            >
              <textarea
                value={text}
                onChange={(event) => setText(event.target.value)}
                rows={3}
                spellCheck={false}
                placeholder={"https://…\nhttps://…"}
                aria-label="URLs to download"
              />
              <div className="drop-actions">
                <span className="muted small">
                  {urls.length > 1
                    ? `${urls.length} URLs · each becomes a task`
                    : "Paste one or more URLs. Supported sites are detected automatically."}
                </span>
                <button className="btn primary" onClick={analyze} disabled={analyzing || !primaryUrl}>
                  {analyzing ? <span className="spinner" /> : <Icon name="search" />}
                  {analyzing ? "Inspecting…" : "Inspect"}
                </button>
              </div>
            </div>
            {clipboardUrl ? (
              <div className="clipboard-banner">
                <Icon name="link" size={15} />
                <span className="ellipsis">{clipboardUrl}</span>
                <button className="btn small" onClick={useClipboardUrl}>
                  Use link
                </button>
                <button
                  className="icon-btn"
                  onClick={() => setClipboardUrl(null)}
                  aria-label="Dismiss clipboard link"
                >
                  <Icon name="x" size={14} />
                </button>
              </div>
            ) : null}
            {analyzeError && (
              <div className="inline-error">
                <Icon name="alert" />
                <span>{analyzeError}</span>
              </div>
            )}
          </Section>

          {meta && (
            <div className="card media-card">
              <div className="media-thumb">
                {meta.thumbnail ? (
                  <img src={meta.thumbnail} alt="" loading="lazy" />
                ) : (
                  <Icon name="film" size={36} />
                )}
              </div>
              <div className="media-info">
                <div className="row gap-sm wrap">
                  <Badge tone="info">{meta.extractor || "media"}</Badge>
                  {meta.isLive ? <Badge tone="danger">Live</Badge> : null}
                  {meta.entries.length > 0 ? (
                    <Badge tone="neutral">
                      Playlist · {meta.playlistCount ?? meta.entries.length} items
                    </Badge>
                  ) : null}
                </div>
                <h2>{meta.playlistTitle || meta.title || "Untitled"}</h2>
                <div className="media-meta">
                  <span>
                    <Icon name="film" /> {meta.uploader || meta.channel || "Unknown uploader"}
                  </span>
                  <span>
                    <Icon name="clock" /> {meta.durationString || formatDuration(meta.duration)}
                  </span>
                  {meta.viewCount !== null && (
                    <span>
                      <Icon name="eye" /> {formatCount(meta.viewCount)} views
                    </span>
                  )}
                  {meta.uploadDate && <span>{formatDate(meta.uploadDate)}</span>}
                </div>
                {meta.description ? (
                  <details className="description">
                    <summary>Description</summary>
                    <p>{meta.description}</p>
                  </details>
                ) : null}
                {meta.chapters.length > 0 && (
                  <details className="description">
                    <summary>{meta.chapters.length} chapters</summary>
                    <ul className="chapter-list">
                      {meta.chapters.slice(0, 60).map((chapter, index) => (
                        <li key={index}>
                          <span>{chapter.title || `Chapter ${index + 1}`}</span>
                          <span className="muted small">
                            {formatDuration(chapter.startTime)} – {formatDuration(chapter.endTime)}
                          </span>
                        </li>
                      ))}
                    </ul>
                  </details>
                )}
                {Object.keys(meta.subtitles).length > 0 && (
                  <p className="muted small">
                    Subtitles: {Object.keys(meta.subtitles).sort().join(", ")}
                  </p>
                )}
              </div>
              <button
                className="icon-btn media-close"
                onClick={() => {
                  setMeta(null);
                  setAnalyzedUrl(null);
                }}
                aria-label="Clear analysed media"
              >
                <Icon name="x" />
              </button>
            </div>
          )}

          {meta?.entries.length ? (
            <Section
              title="Playlist items"
              subtitle="Unchecked items are skipped using --playlist-items."
            >
              <PlaylistList
                entries={meta.entries}
                selected={selectedEntries}
                onToggle={(index) =>
                  setSelectedEntries((prev) => {
                    const next = new Set(prev);
                    if (next.has(index)) next.delete(index);
                    else next.add(index);
                    return next;
                  })
                }
                onSelectAll={() => setSelectedEntries(new Set(meta.entries.map((_, i) => i)))}
                onClear={() => setSelectedEntries(new Set())}
              />
            </Section>
          ) : null}

          <Section
            title="Format"
            subtitle="Start with a preset, then refine only what matters."
            actions={
              <select
                className="select compact"
                value={presetId}
                onChange={(event) => applyPreset(event.target.value)}
                aria-label="Preset"
              >
                <option value="">Custom</option>
                {presets.map((preset) => (
                  <option key={preset.id} value={preset.id}>
                    {preset.name}
                    {preset.builtin ? "" : " (custom)"}
                  </option>
                ))}
              </select>
            }
          >
            <div className="segmented" role="tablist" aria-label="Format mode">
              {(["simple", "manual", "advanced"] as const).map((mode) => (
                <button
                  key={mode}
                  role="tab"
                  aria-selected={options.format.mode === mode}
                  className={options.format.mode === mode ? "active" : ""}
                  onClick={() => setFormat({ mode })}
                >
                  {mode === "simple" ? "Simple" : mode === "manual" ? "Manual" : "Advanced"}
                </button>
              ))}
            </div>

            {options.format.mode === "simple" && (
              <div className="form-grid">
                <Field label="Quality" hint="Uses height filters so the best matching streams are merged.">
                  <select
                    className="select"
                    value={qualityValue}
                    onChange={(event) => applyQuality(event.target.value)}
                  >
                    {QUALITIES.map((quality) => (
                      <option key={quality.value} value={quality.value}>
                        {quality.label}
                      </option>
                    ))}
                  </select>
                </Field>
                <Field label="Merge container" hint="Used when video and audio are separate streams.">
                  <select
                    className="select"
                    value={options.format.mergeOutputFormat}
                    onChange={(event) => setFormat({ mergeOutputFormat: event.target.value })}
                  >
                    {["mp4", "mkv", "webm", "mov"].map((container) => (
                      <option key={container} value={container}>
                        {container.toUpperCase()}
                      </option>
                    ))}
                  </select>
                </Field>
              </div>
            )}

            {options.format.mode === "manual" && (
              <div className="form-grid">
                <Field
                  label="Video format"
                  hint={meta ? "Formats from the analysed media." : "Inspect a URL to populate this list."}
                >
                  <select
                    className="select"
                    value={options.format.videoFormatId}
                    onChange={(event) => setFormat({ videoFormatId: event.target.value })}
                  >
                    <option value="">Best video</option>
                    {videoFormats.map((format) => (
                      <option key={format.formatId || format.format} value={format.formatId || ""}>
                        {formatLabel(format)}
                      </option>
                    ))}
                  </select>
                </Field>
                <Field label="Audio format">
                  <select
                    className="select"
                    value={options.format.audioFormatId}
                    onChange={(event) => setFormat({ audioFormatId: event.target.value })}
                  >
                    <option value="">Best audio</option>
                    {audioFormats.map((format) => (
                      <option key={format.formatId || format.format} value={format.formatId || ""}>
                        {formatLabel(format)}
                      </option>
                    ))}
                  </select>
                </Field>
                <p className="muted small span-2">
                  Selected streams are merged with{" "}
                  <code>
                    -f {options.format.videoFormatId || "bestvideo"}+
                    {options.format.audioFormatId || "bestaudio"}
                  </code>
                  .
                </p>
              </div>
            )}

            {options.format.mode === "advanced" && (
              <Field
                label="Format selector"
                hint="Full yt-dlp -f expression. Examples: bv*+ba/b, bestvideo[height<=1080]+bestaudio, 137+140"
              >
                <input
                  className="input mono"
                  value={options.format.selector}
                  onChange={(event) => setFormat({ selector: event.target.value })}
                  placeholder="bestvideo*+bestaudio/best"
                />
              </Field>
            )}

            <div className="field">
              <span className="field-label">Format sort</span>
              <div className="row gap-sm wrap">
                <select
                  className="select compact"
                  value=""
                  onChange={(event) => {
                    if (!event.target.value) return;
                    if (!options.format.sort.includes(event.target.value)) {
                      setFormat({ sort: [...options.format.sort, event.target.value] });
                    }
                    event.target.value = "";
                  }}
                >
                  <option value="">Add sort field…</option>
                  {FORMAT_SORT_FIELDS.map((field) => (
                    <option key={field} value={field}>
                      {field}
                    </option>
                  ))}
                </select>
                {options.format.sort.map((field, index) => (
                  <span className="chip" key={field}>
                    {field}
                    <button
                      className="chip-btn"
                      onClick={() =>
                        setFormat({ sort: options.format.sort.filter((item) => item !== field) })
                      }
                      aria-label={`Remove ${field}`}
                    >
                      <Icon name="x" size={12} />
                    </button>
                    {index > 0 && (
                      <button
                        className="chip-btn"
                        onClick={() => {
                          const next = [...options.format.sort];
                          [next[index - 1], next[index]] = [next[index], next[index - 1]];
                          setFormat({ sort: next });
                        }}
                        aria-label={`Move ${field} up`}
                      >
                        <Icon name="arrowUp" size={12} />
                      </button>
                    )}
                  </span>
                ))}
                {options.format.sort.length === 0 && (
                  <span className="muted small">No sorting; yt-dlp's default order is used.</span>
                )}
              </div>
            </div>

            <div className="form-grid">
              <Toggle
                checked={options.format.checkFormats}
                onChange={(value) => setFormat({ checkFormats: value })}
                label="Check formats before downloading"
                description="Slower start, but avoids choosing an unavailable stream."
              />
              <Toggle
                checked={options.format.allowUnplayableFormats}
                onChange={(value) => setFormat({ allowUnplayableFormats: value })}
                label="Allow unplayable formats"
                description="May produce files your player cannot open."
              />
            </div>
          </Section>

          <Section
            title="Output"
            subtitle="Where files go and how they are named."
            collapsible
            actions={
              <button className="btn ghost tiny" onClick={browseOutput}>
                <Icon name="folder" /> Browse
              </button>
            }
          >
            <Field label="Download folder" hint={`Leave empty to use ${settings.outputDir || "the default folder"}.`}>
              <div className="input-row">
                <input
                  className="input"
                  value={options.output.directory}
                  onChange={(event) => setOutput({ directory: event.target.value })}
                  onFocus={applyDefaultPath}
                  placeholder={settings.outputDir || "Default download folder"}
                />
                <button className="btn ghost" onClick={browseOutput}>
                  <Icon name="folder" />
                </button>
              </div>
            </Field>

            <Field label="Filename template" hint="yt-dlp output template. Use the field picker to add values.">
              <div className="input-row">
                <input
                  className="input mono"
                  value={options.output.template}
                  onChange={(event) => setOutput({ template: event.target.value })}
                />
                <select
                  className="select compact"
                  value=""
                  onChange={(event) => {
                    if (!event.target.value) return;
                    setOutput({ template: `${options.output.template}${event.target.value}` });
                    event.target.value = "";
                  }}
                  aria-label="Insert template field"
                >
                  <option value="">Field…</option>
                  {TEMPLATE_TOKENS.map((token) => (
                    <option key={token} value={token}>
                      {token}
                    </option>
                  ))}
                </select>
              </div>
              <span className="field-hint mono">Preview: {templatePreview || "—"}</span>
            </Field>

            <div className="form-grid">
              <Field label="If a file already exists">
                <select
                  className="select"
                  value={options.output.overwrite}
                  onChange={(event) =>
                    setOutput({ overwrite: event.target.value as OutputOptions["overwrite"] })
                  }
                >
                  <option value="continue">Resume / skip finished</option>
                  <option value="skip">Never overwrite</option>
                  <option value="overwrite">Force overwrite</option>
                </select>
              </Field>
              <Field label="Temporary folder" hint="Optional. Useful when the final folder is on a network drive.">
                <input
                  className="input"
                  value={options.output.tempDir}
                  onChange={(event) => setOutput({ tempDir: event.target.value })}
                  placeholder="Same as download folder"
                />
              </Field>
              <Field label="Filename length limit" hint="0 or empty means no limit.">
                <input
                  type="number"
                  min={0}
                  className="input"
                  value={options.output.trimFilenames ?? ""}
                  onChange={(event) =>
                    setOutput({
                      trimFilenames: event.target.value ? Number(event.target.value) : null,
                    })
                  }
                />
              </Field>
            </div>

            <div className="form-grid">
              <Toggle
                checked={options.output.restrictFilenames}
                onChange={(value) => setOutput({ restrictFilenames: value })}
                label="ASCII-only filenames"
              />
              <Toggle
                checked={options.output.windowsFilenames}
                onChange={(value) => setOutput({ windowsFilenames: value })}
                label="Windows-safe filenames"
              />
              <Toggle
                checked={options.output.writeInfoJson}
                onChange={(value) => setOutput({ writeInfoJson: value })}
                label="Write info JSON"
              />
              <Toggle
                checked={options.output.writeDescription}
                onChange={(value) => setOutput({ writeDescription: value })}
                label="Write description"
              />
              <Toggle
                checked={options.output.setMtime}
                onChange={(value) => setOutput({ setMtime: value })}
                label="Set file time to upload date"
              />
              <Toggle
                checked={options.output.writeComments}
                onChange={(value) => setOutput({ writeComments: value })}
                label="Write comments"
              />
            </div>
          </Section>

          <Section
            title="Post-processing & media"
            subtitle="Audio, subtitles, thumbnails, metadata and SponsorBlock."
            collapsible
          >
            <div className="form-grid">
              <Toggle
                checked={options.postprocess.extractAudio}
                onChange={(value) => setPost({ extractAudio: value })}
                label="Extract audio only"
              />
              {options.postprocess.extractAudio && (
                <>
                  <Field label="Audio format">
                    <select
                      className="select"
                      value={options.postprocess.audioFormat}
                      onChange={(event) => setPost({ audioFormat: event.target.value })}
                    >
                      {["mp3", "m4a", "opus", "flac", "wav", "aac", "vorbis", "best"].map((format) => (
                        <option key={format} value={format}>
                          {format.toUpperCase()}
                        </option>
                      ))}
                    </select>
                  </Field>
                  <Field label="Audio quality" hint="0 is best for lossy formats; higher is smaller.">
                    <select
                      className="select"
                      value={options.postprocess.audioQuality}
                      onChange={(event) => setPost({ audioQuality: event.target.value })}
                    >
                      {["0", "2", "5", "7", "9"].map((quality) => (
                        <option key={quality} value={quality}>
                          {quality}
                        </option>
                      ))}
                    </select>
                  </Field>
                </>
              )}
            </div>

            <div className="form-grid">
              <Toggle
                checked={options.subtitles.writeSubs}
                onChange={(value) => setSubtitles({ writeSubs: value })}
                label="Download subtitles"
              />
              <Toggle
                checked={options.subtitles.writeAutoSubs}
                onChange={(value) => setSubtitles({ writeAutoSubs: value })}
                label="Include auto-generated subtitles"
              />
              <Toggle
                checked={options.subtitles.embed}
                onChange={(value) => setSubtitles({ embed: value })}
                label="Embed subtitles in media"
              />
              <Field label="Subtitle languages" hint="Comma-separated language codes, or “all”.">
                <input
                  className="input"
                  value={options.subtitles.languages}
                  onChange={(event) => setSubtitles({ languages: event.target.value })}
                  placeholder="en,de"
                />
              </Field>
              <Field label="Convert subtitles to">
                <select
                  className="select"
                  value={options.subtitles.convertTo}
                  onChange={(event) => setSubtitles({ convertTo: event.target.value })}
                >
                  <option value="">Keep original</option>
                  {SUBTITLE_FORMATS.map((format) => (
                    <option key={format} value={format}>
                      {format.toUpperCase()}
                    </option>
                  ))}
                </select>
              </Field>
            </div>

            <div className="form-grid">
              <Toggle
                checked={options.subtitles.writeThumbnail}
                onChange={(value) => setSubtitles({ writeThumbnail: value })}
                label="Save thumbnail"
              />
              <Toggle
                checked={options.subtitles.embedThumbnail}
                onChange={(value) => setSubtitles({ embedThumbnail: value })}
                label="Embed thumbnail"
              />
              <Toggle
                checked={options.subtitles.embedMetadata}
                onChange={(value) => setSubtitles({ embedMetadata: value })}
                label="Embed metadata"
              />
              <Toggle
                checked={options.subtitles.embedChapters}
                onChange={(value) => setSubtitles({ embedChapters: value })}
                label="Embed chapters"
              />
              <Toggle
                checked={options.subtitles.splitChapters}
                onChange={(value) => setSubtitles({ splitChapters: value })}
                label="Split into chapter files"
              />
            </div>

            <Field
              label="Download sections / chapters"
              hint="Examples: *10:20-11:30 or *Intro. Leave empty for the whole media."
            >
              <input
                className="input mono"
                value={options.subtitles.downloadSections}
                onChange={(event) => setSubtitles({ downloadSections: event.target.value })}
                placeholder="*00:30-04:00"
              />
            </Field>

            <div className="sponsor-grid">
              <div>
                <h4>SponsorBlock: mark</h4>
                {SPONSOR_CATEGORIES.map((category) => (
                  <label key={category} className="check-row">
                    <input
                      type="checkbox"
                      checked={options.postprocess.sponsorblockMark.includes(category)}
                      onChange={() => toggleCategory("mark", category)}
                    />
                    <span>{category}</span>
                  </label>
                ))}
              </div>
              <div>
                <h4>SponsorBlock: remove</h4>
                {SPONSOR_CATEGORIES.map((category) => (
                  <label key={category} className="check-row">
                    <input
                      type="checkbox"
                      checked={options.postprocess.sponsorblockRemove.includes(category)}
                      onChange={() => toggleCategory("remove", category)}
                    />
                    <span>{category}</span>
                  </label>
                ))}
              </div>
            </div>
          </Section>

          <Section
            title="Playlist & filters"
            subtitle="Limit what a channel or playlist task downloads."
            collapsible
            defaultOpen={false}
          >
            <div className="form-grid">
              <Field label="Playlist behaviour">
                <select
                  className="select"
                  value={options.playlist.mode}
                  onChange={(event) =>
                    setPlaylist({ mode: event.target.value as PlaylistOptions["mode"] })
                  }
                >
                  <option value="auto">Automatic</option>
                  <option value="singleVideo">Single video only</option>
                  <option value="entirePlaylist">Entire playlist</option>
                </select>
              </Field>
              <Field label="Items" hint="Examples: 1-5,7,9-12 or 1,3,5">
                <input
                  className="input"
                  value={options.playlist.items}
                  onChange={(event) => setPlaylist({ items: event.target.value })}
                  placeholder="1-20"
                />
              </Field>
              <Field label="Start index">
                <input
                  type="number"
                  className="input"
                  value={options.playlist.start ?? ""}
                  onChange={(event) =>
                    setPlaylist({ start: event.target.value ? Number(event.target.value) : null })
                  }
                />
              </Field>
              <Field label="End index">
                <input
                  type="number"
                  className="input"
                  value={options.playlist.end ?? ""}
                  onChange={(event) =>
                    setPlaylist({ end: event.target.value ? Number(event.target.value) : null })
                  }
                />
              </Field>
              <Field label="Uploaded after">
                <input
                  type="date"
                  className="input"
                  value={options.playlist.dateAfter}
                  onChange={(event) => setPlaylist({ dateAfter: event.target.value })}
                />
              </Field>
              <Field label="Uploaded before">
                <input
                  type="date"
                  className="input"
                  value={options.playlist.dateBefore}
                  onChange={(event) => setPlaylist({ dateBefore: event.target.value })}
                />
              </Field>
              <Field label="Minimum file size" hint="Examples: 10M, 500K">
                <input
                  className="input"
                  value={options.playlist.minFilesize}
                  onChange={(event) => setPlaylist({ minFilesize: event.target.value })}
                />
              </Field>
              <Field label="Maximum file size">
                <input
                  className="input"
                  value={options.playlist.maxFilesize}
                  onChange={(event) => setPlaylist({ maxFilesize: event.target.value })}
                />
              </Field>
              <Field
                label="Match filter"
                hint="Advanced yt-dlp expression, e.g. duration > 600 & view_count > 1000"
                className="span-2"
              >
                <input
                  className="input mono"
                  value={options.playlist.matchFilter}
                  onChange={(event) => setPlaylist({ matchFilter: event.target.value })}
                />
              </Field>
              <Field label="Download archive" hint="Skip IDs already recorded in this file." className="span-2">
                <input
                  className="input mono"
                  value={options.playlist.downloadArchive}
                  onChange={(event) => setPlaylist({ downloadArchive: event.target.value })}
                  placeholder="Leave empty to keep no archive"
                />
              </Field>
              <Field label="Maximum downloads">
                <input
                  type="number"
                  className="input"
                  value={options.playlist.maxDownloads ?? ""}
                  onChange={(event) =>
                    setPlaylist({
                      maxDownloads: event.target.value ? Number(event.target.value) : null,
                    })
                  }
                />
              </Field>
            </div>
            <div className="form-grid">
              <Toggle
                checked={options.playlist.reverse}
                onChange={(value) => setPlaylist({ reverse: value })}
                label="Reverse playlist order"
              />
              <Toggle
                checked={options.playlist.random}
                onChange={(value) => setPlaylist({ random: value })}
                label="Random order"
              />
              <Toggle
                checked={options.playlist.breakOnExisting}
                onChange={(value) => setPlaylist({ breakOnExisting: value })}
                label="Stop when an archive entry is found"
              />
            </div>
          </Section>

          <Section
            title="Advanced"
            subtitle="Network, live streams, raw arguments and engine overrides."
            collapsible
            defaultOpen={false}
          >
            <div className="form-grid">
              <Field label="Proxy" hint="HTTP, HTTPS or SOCKS. Empty uses the global setting.">
                <input
                  className="input"
                  value={options.network.proxy}
                  onChange={(event) => setNetwork({ proxy: event.target.value })}
                  placeholder={settings.proxy || "http://127.0.0.1:8080"}
                />
              </Field>
              <Field label="Rate limit" hint="Examples: 1M, 500K">
                <input
                  className="input"
                  value={options.network.limitRate}
                  onChange={(event) => setNetwork({ limitRate: event.target.value })}
                  placeholder={settings.rateLimit || "Unlimited"}
                />
              </Field>
              <Field label="Retries">
                <input
                  type="number"
                  className="input"
                  value={options.network.retries ?? ""}
                  onChange={(event) =>
                    setNetwork({ retries: event.target.value ? Number(event.target.value) : null })
                  }
                />
              </Field>
              <Field label="Concurrent fragments">
                <input
                  type="number"
                  className="input"
                  value={options.network.concurrentFragments ?? ""}
                  onChange={(event) =>
                    setNetwork({
                      concurrentFragments: event.target.value
                        ? Number(event.target.value)
                        : null,
                    })
                  }
                />
              </Field>
              <Field label="External downloader">
                <select
                  className="select"
                  value={options.network.downloader}
                  onChange={(event) => setNetwork({ downloader: event.target.value })}
                >
                  <option value="">Built-in</option>
                  <option value="aria2c">aria2c</option>
                  <option value="ffmpeg">ffmpeg</option>
                  <option value="curl">curl</option>
                </select>
              </Field>
              <Field label="Cookies from browser">
                <select
                  className="select"
                  value={options.auth.cookiesFromBrowser}
                  onChange={(event) =>
                    setOptions((prev) => ({
                      ...prev,
                      auth: { ...prev.auth, cookiesFromBrowser: event.target.value },
                    }))
                  }
                >
                  <option value="">None</option>
                  {["chrome", "chromium", "firefox", "safari", "edge", "brave", "opera", "vivaldi"].map(
                    (browser) => (
                      <option key={browser} value={browser}>
                        {browser}
                      </option>
                    ),
                  )}
                </select>
              </Field>
              <Field label="Username" hint="Site login. Pair it with a saved credential below.">
                <input
                  className="input"
                  value={options.auth.username}
                  onChange={(event) => setAuth({ username: event.target.value })}
                  placeholder="Optional"
                  autoComplete="username"
                />
              </Field>
              <Field
                label="Saved credential account"
                hint="Account key from Settings → Credentials. The password is read from the OS keychain when the download starts."
              >
                <input
                  className="input mono"
                  value={options.auth.credentialAccount}
                  onChange={(event) => setAuth({ credentialAccount: event.target.value })}
                  placeholder="site:example.com"
                />
              </Field>
            </div>

            <div className="form-grid">
              <Toggle
                checked={options.live.liveFromStart}
                onChange={(value) =>
                  setOptions((prev) => ({ ...prev, live: { ...prev.live, liveFromStart: value } }))
                }
                label="Record live streams from the start"
              />
              <Toggle
                checked={options.live.hlsUseMpegts}
                onChange={(value) =>
                  setOptions((prev) => ({ ...prev, live: { ...prev.live, hlsUseMpegts: value } }))
                }
                label="Use MPEG-TS for HLS"
              />
              <Toggle
                checked={options.ignoreConfig}
                onChange={(value) => setOptions((prev) => ({ ...prev, ignoreConfig: value }))}
                label="Ignore yt-dlp config files"
              />
              <Toggle
                checked={options.verbose}
                onChange={(value) => setOptions((prev) => ({ ...prev, verbose: value }))}
                label="Verbose yt-dlp log"
              />
            </div>

            <Field label="Extra yt-dlp arguments" hint="Appended as an argument array (never through a shell).">
              <textarea
                className="textarea mono"
                rows={3}
                value={options.advancedArgs}
                onChange={(event) =>
                  setOptions((prev) => ({ ...prev, advancedArgs: event.target.value }))
                }
                placeholder="--extractor-args youtube:player_client=web"
              />
            </Field>
            <div className="row gap-sm">
              <button className="btn ghost" onClick={validateAdvanced} disabled={!options.advancedArgs.trim()}>
                <Icon name="check" /> Validate arguments
              </button>
              {advancedReport && (
                <span className={advancedReport.valid ? "muted small" : "error small"}>
                  {advancedReport.valid
                    ? "All flags are recognised."
                    : `Unknown: ${advancedReport.unknownOptions.join(", ")}`}
                  {advancedReport.warnings.length > 0 ? ` · ${advancedReport.warnings.join(" ")}` : ""}
                </span>
              )}
            </div>
          </Section>
        </div>

        <aside className="download-side">
          <div className="card side-card sticky">
            <div className="side-head">
              <div>
                <h3>Ready to fetch</h3>
                <p className="muted small">
                  {urls.length === 0
                    ? "Paste a URL to begin."
                    : `${urls.length} URL${urls.length === 1 ? "" : "s"} · ${
                        options.postprocess.extractAudio ? "audio" : "video"
                      }`}
                </p>
              </div>
              <button
                className="icon-btn"
                onClick={() => setShowPreviewPanel((value) => !value)}
                aria-label="Toggle command preview"
              >
                <Icon name={showPreviewPanel ? "chevron" : "eye"} />
              </button>
            </div>

            <div className="summary-list">
              <div>
                <span className="muted small">Quality</span>
                <strong>{QUALITIES.find((q) => q.value === qualityValue)?.label}</strong>
              </div>
              <div>
                <span className="muted small">Container</span>
                <strong>{options.format.mergeOutputFormat.toUpperCase()}</strong>
              </div>
              <div>
                <span className="muted small">Folder</span>
                <strong className="ellipsis" title={options.output.directory || settings.outputDir}>
                  {options.output.directory || settings.outputDir || "Default"}
                </strong>
              </div>
            </div>

            <button
              className="btn primary wide"
              onClick={startDownload}
              disabled={busy || urls.length === 0}
            >
              {busy ? <span className="spinner" /> : <Icon name="download" />}
              {busy ? "Queueing…" : urls.length > 1 ? `Download ${urls.length} items` : "Download"}
            </button>

            {showPreviewPanel && (
              <div className="preview-box">
                <div className="preview-head">
                  <span>Command preview</span>
                  <button
                    className="icon-btn"
                    onClick={() => {
                      if (preview) {
                        navigator.clipboard.writeText(preview.preview);
                        showToast("Command copied", "success");
                      }
                    }}
                    aria-label="Copy command"
                  >
                    <Icon name="copy" size={15} />
                  </button>
                </div>
                <pre>{preview?.preview || previewError || "Building command…"}</pre>
                {preview?.notes.map((note) => (
                  <p className="preview-note" key={note}>
                    <Icon name="info" size={13} /> {note}
                  </p>
                ))}
                {!depReady && (
                  <p className="preview-note error">
                    <Icon name="alert" size={13} /> yt-dlp is not available yet.
                  </p>
                )}
              </div>
            )}
          </div>
        </aside>
      </div>

      {!meta && !analyzing && urls.length === 0 ? (
        <EmptyState
          icon="sparkles"
          title="Your first download is three steps away"
          description="Paste a link, choose a quality, press Download. That is it."
        />
      ) : null}
    </div>
  );
}
