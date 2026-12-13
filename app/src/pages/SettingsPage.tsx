import { useEffect, useMemo, useState } from "react";
import { open, save as saveDialog } from "@tauri-apps/plugin-dialog";

import { api, type AppPaths } from "../api";
import { Icon } from "../components/Icon";
import { Badge, Field, Section, Toggle } from "../components/ui";
import type {
  AppSettings,
  CoverageReport,
  DependencyReport,
  Theme,
  ToolReport,
} from "../types";

interface Props {
  settings: AppSettings;
  dependencies: DependencyReport | null;
  onSettingsChanged: (settings: AppSettings) => void;
  onDependenciesChanged: () => void;
  showToast: (message: string, kind?: "info" | "success" | "error") => void;
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function ToolCard({
  tool,
  onRefresh,
  showToast,
}: {
  tool: ToolReport;
  onRefresh: () => void;
  showToast: (message: string, kind?: "info" | "success" | "error") => void;
}) {
  return (
    <div className={`tool-card ${tool.available ? "ok" : "missing"}`}>
      <div className="tool-head">
        <div>
          <strong>{tool.name}</strong>
          <span className="muted small">{tool.version || "version unknown"}</span>
        </div>
        <Badge tone={tool.available ? "success" : "danger"}>
          {tool.available ? "Ready" : "Missing"}
        </Badge>
      </div>
      <code className="tool-path" title={tool.path || ""}>
        {tool.path || "Not found"}
      </code>
      {tool.source ? (
        <span className="muted small">Source: {tool.source}</span>
      ) : null}
      {tool.note ? <span className="field-hint">{tool.note}</span> : null}
      {!tool.available ? (
        <button className="btn tiny" onClick={onRefresh}>
          <Icon name="refresh" size={14} /> Re-check
        </button>
      ) : null}
    </div>
  );
}

export function SettingsPage({
  settings,
  dependencies,
  onSettingsChanged,
  onDependenciesChanged,
  showToast,
}: Props) {
  const [draft, setDraft] = useState<AppSettings>(() => clone(settings));
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [paths, setPaths] = useState<AppPaths | null>(null);
  const [coverage, setCoverage] = useState<CoverageReport | null>(null);
  const [coverageLoading, setCoverageLoading] = useState(false);
  const [coverageSearch, setCoverageSearch] = useState("");
  const [updating, setUpdating] = useState(false);
  const [credentialAccount, setCredentialAccount] = useState("site:youtube");
  const [credentialSecret, setCredentialSecret] = useState("");

  useEffect(() => {
    setDraft(clone(settings));
    setDirty(false);
  }, [settings]);

  useEffect(() => {
    api.appPaths().then(setPaths).catch(() => undefined);
  }, []);

  const update = (patch: Partial<AppSettings>) => {
    setDraft((prev) => ({ ...prev, ...patch }));
    setDirty(true);
  };

  const filteredCoverage = useMemo(() => {
    if (!coverage) return [];
    const query = coverageSearch.trim().toLowerCase();
    if (!query) return coverage.entries.filter((entry) => entry.inUi);
    return coverage.entries.filter(
      (entry) =>
        entry.option.toLowerCase().includes(query) ||
        entry.description.toLowerCase().includes(query),
    );
  }, [coverage, coverageSearch]);

  async function save() {
    setSaving(true);
    try {
      const saved = await api.saveSettings(draft);
      setDraft(clone(saved));
      setDirty(false);
      onSettingsChanged(saved);
      onDependenciesChanged();
      showToast("Settings saved", "success");
    } catch (error) {
      showToast(String(error), "error");
    } finally {
      setSaving(false);
    }
  }

  async function reset() {
    if (!window.confirm("Reset every setting to its default value?")) return;
    try {
      const saved = await api.resetSettings();
      setDraft(clone(saved));
      setDirty(false);
      onSettingsChanged(saved);
      showToast("Settings reset", "success");
    } catch (error) {
      showToast(String(error), "error");
    }
  }

  async function refreshDependencies() {
    try {
      await api.getDependencies();
      onDependenciesChanged();
      showToast("Dependency check complete", "success");
    } catch (error) {
      showToast(String(error), "error");
    }
  }

  async function updateYtdlp() {
    setUpdating(true);
    try {
      const message = await api.updateYtdlp(draft.updateChannel);
      showToast(message, "success");
      onDependenciesChanged();
    } catch (error) {
      showToast(String(error), "error");
    } finally {
      setUpdating(false);
    }
  }

  async function rollback() {
    if (!window.confirm("Restore the previous yt-dlp binary from the last backup?")) return;
    setUpdating(true);
    try {
      showToast(await api.rollbackYtdlp(), "success");
      onDependenciesChanged();
    } catch (error) {
      showToast(String(error), "error");
    } finally {
      setUpdating(false);
    }
  }

  async function loadCoverage() {
    setCoverageLoading(true);
    try {
      setCoverage(await api.getCoverage());
    } catch (error) {
      showToast(String(error), "error");
    } finally {
      setCoverageLoading(false);
    }
  }

  async function exportCoverage(format: "csv" | "html") {
    try {
      const path = await saveDialog({
        defaultPath: `fetchly-coverage.${format}`,
        filters: [
          {
            name: format === "csv" ? "CSV" : "HTML",
            extensions: [format],
          },
        ],
        title: "Export option coverage",
      });
      if (!path) return;
      await api.exportCoverage(format, path);
      showToast(`Coverage exported as ${format.toUpperCase()}`, "success");
    } catch (error) {
      showToast(String(error), "error");
    }
  }

  async function saveCredential() {
    if (!credentialAccount.trim() || !credentialSecret) {
      showToast("Enter an account key and a secret.", "error");
      return;
    }
    try {
      await api.setCredential(credentialAccount.trim(), credentialSecret);
      setCredentialSecret("");
      showToast("Credential stored in the OS keychain", "success");
    } catch (error) {
      showToast(String(error), "error");
    }
  }

  async function deleteCredential() {
    if (!credentialAccount.trim()) return;
    try {
      await api.deleteCredential(credentialAccount.trim());
      showToast("Credential removed", "success");
    } catch (error) {
      showToast(String(error), "error");
    }
  }

  async function browse(kind: "output" | "temp" | "ytdlp" | "ffmpeg") {
    const selected = await open({
      directory: kind === "output" || kind === "temp",
      multiple: false,
      title:
        kind === "output"
          ? "Choose download folder"
          : kind === "temp"
            ? "Choose temporary folder"
            : kind === "ytdlp"
              ? "Choose yt-dlp binary"
              : "Choose ffmpeg binary",
    });
    if (typeof selected !== "string") return;
    if (kind === "output") update({ outputDir: selected });
    else if (kind === "temp") update({ tempDir: selected });
    else if (kind === "ytdlp") update({ ytdlpPath: selected, engineMode: "system" });
    else update({ ffmpegPath: selected });
  }

  async function addPluginDir() {
    const selected = await open({
      directory: true,
      multiple: false,
      title: "Choose plugin folder",
    });
    if (typeof selected !== "string") return;
    if (draft.pluginDirs.includes(selected)) return;
    update({ pluginDirs: [...draft.pluginDirs, selected] });
  }

  function removePluginDir(dir: string) {
    update({ pluginDirs: draft.pluginDirs.filter((item) => item !== dir) });
  }

  async function openFolder(path?: string) {
    if (!path) return;
    try {
      await api.openPath(path);
    } catch (error) {
      showToast(String(error), "error");
    }
  }

  async function copyDiagnostics() {
    try {
      const text = await api.copyDiagnostics();
      await navigator.clipboard.writeText(text);
      showToast("Diagnostics copied to clipboard", "success");
    } catch (error) {
      showToast(String(error), "error");
    }
  }

  return (
    <div className="page settings-page">
      <header className="page-head">
        <div>
          <h1>Settings</h1>
          <p className="muted">Engine, output defaults, network and privacy.</p>
        </div>
        <div className="row gap-sm">
          {dirty ? <span className="dirty-dot">Unsaved changes</span> : null}
          <button className="btn ghost" onClick={reset}>
            Reset
          </button>
          <button className="btn primary" onClick={save} disabled={!dirty || saving}>
            {saving ? <span className="spinner" /> : <Icon name="check" />} Save
          </button>
        </div>
      </header>

      <div className="settings-grid">
        <div className="settings-main">
          <Section
            title="Engine"
            subtitle="Fetchly ships with its own yt-dlp build and keeps a writable, updatable copy."
          >
            <div className="segmented">
              <button
                className={draft.engineMode === "bundled" ? "active" : ""}
                onClick={() => update({ engineMode: "bundled" })}
              >
                Built-in yt-dlp
              </button>
              <button
                className={draft.engineMode === "system" ? "active" : ""}
                onClick={() => update({ engineMode: "system" })}
              >
                System / custom
              </button>
            </div>

            <div className="form-grid">
              <Field
                label="yt-dlp path"
                hint="Leave empty to use the built-in build (or PATH in system mode)."
                className="span-2"
              >
                <div className="input-row">
                  <input
                    className="input mono"
                    value={draft.ytdlpPath}
                    onChange={(event) => update({ ytdlpPath: event.target.value })}
                    placeholder={dependencies?.ytdlp.path || "Managed / PATH"}
                  />
                  <button className="btn ghost" onClick={() => browse("ytdlp")}>
                    <Icon name="folder" />
                  </button>
                </div>
              </Field>
              <Field label="ffmpeg path" hint="Needed for merging and audio conversion." className="span-2">
                <div className="input-row">
                  <input
                    className="input mono"
                    value={draft.ffmpegPath}
                    onChange={(event) => update({ ffmpegPath: event.target.value })}
                    placeholder={dependencies?.ffmpeg.path || "Detected from PATH"}
                  />
                  <button className="btn ghost" onClick={() => browse("ffmpeg")}>
                    <Icon name="folder" />
                  </button>
                </div>
              </Field>
              <Field label="Minimum yt-dlp version" hint="Warn when the installed build is older.">
                <input
                  className="input mono"
                  value={draft.minimumYtdlpVersion}
                  onChange={(event) => update({ minimumYtdlpVersion: event.target.value })}
                  placeholder="2025.01.01"
                />
              </Field>
              <Field label="Update channel">
                <select
                  className="select"
                  value={draft.updateChannel}
                  onChange={(event) => update({ updateChannel: event.target.value })}
                >
                  <option value="stable">Stable</option>
                  <option value="nightly">Nightly</option>
                  <option value="master">Master</option>
                </select>
              </Field>
            </div>

            <div className="tool-grid">
              {dependencies ? (
                <>
                  <ToolCard tool={dependencies.ytdlp} onRefresh={refreshDependencies} showToast={showToast} />
                  <ToolCard tool={dependencies.ffmpeg} onRefresh={refreshDependencies} showToast={showToast} />
                  <ToolCard tool={dependencies.ffprobe} onRefresh={refreshDependencies} showToast={showToast} />
                  <ToolCard tool={dependencies.jsRuntime} onRefresh={refreshDependencies} showToast={showToast} />
                </>
              ) : (
                <p className="muted">Checking installed tools…</p>
              )}
            </div>

            {dependencies?.warnings.length ? (
              <div className="inline-error">
                <Icon name="alert" />
                <span>{dependencies.warnings.join(" ")}</span>
              </div>
            ) : null}

            <div className="row gap-sm wrap">
              <button className="btn" onClick={updateYtdlp} disabled={updating}>
                {updating ? <span className="spinner" /> : <Icon name="refresh" />} Update yt-dlp
              </button>
              <button className="btn ghost" onClick={rollback} disabled={updating}>
                <Icon name="history" /> Roll back
              </button>
              <button className="btn ghost" onClick={refreshDependencies}>
                <Icon name="search" /> Re-check tools
              </button>
            </div>
          </Section>

          <Section title="Downloads" subtitle="Defaults used when a task does not override them.">
            <Field label="Download folder">
              <div className="input-row">
                <input
                  className="input"
                  value={draft.outputDir}
                  onChange={(event) => update({ outputDir: event.target.value })}
                  placeholder={paths?.downloads || "Default downloads folder"}
                />
                <button className="btn ghost" onClick={() => browse("output")}>
                  <Icon name="folder" />
                </button>
              </div>
            </Field>
            <Field
              label="Temporary folder"
              hint="Optional. Use a fast local disk when the destination is on a network share."
            >
              <div className="input-row">
                <input
                  className="input"
                  value={draft.tempDir}
                  onChange={(event) => update({ tempDir: event.target.value })}
                  placeholder="Same as download folder"
                />
                <button className="btn ghost" onClick={() => browse("temp")}>
                  <Icon name="folder" />
                </button>
              </div>
            </Field>
            <div className="form-grid">
              <Field label="Simultaneous downloads" hint="1–16. Applies to the queue immediately.">
                <div className="range-row">
                  <input
                    type="range"
                    min={1}
                    max={8}
                    value={draft.concurrency}
                    onChange={(event) => update({ concurrency: Number(event.target.value) })}
                  />
                  <strong>{draft.concurrency}</strong>
                </div>
              </Field>
              <Field label="Default rate limit" hint="Examples: 2M, 500K. Empty is unlimited.">
                <input
                  className="input"
                  value={draft.rateLimit}
                  onChange={(event) => update({ rateLimit: event.target.value })}
                  placeholder="Unlimited"
                />
              </Field>
            </div>
          </Section>

          <Section title="Network" subtitle="Applies to every task unless overridden.">
            <Field
              label="Proxy"
              hint="HTTP, HTTPS or SOCKS proxy. Credentials in a proxy URL are never written to logs."
            >
              <input
                className="input mono"
                value={draft.proxy}
                onChange={(event) => update({ proxy: event.target.value })}
                placeholder="http://127.0.0.1:8080"
              />
            </Field>
          </Section>

          <Section title="Behaviour" subtitle="Notifications, updates and the interface.">
            <div className="form-grid">
              <Toggle
                checked={draft.notifyOnComplete}
                onChange={(value) => update({ notifyOnComplete: value })}
                label="Notify when downloads finish"
              />
              <Toggle
                checked={draft.checkYtdlpUpdates}
                onChange={(value) => update({ checkYtdlpUpdates: value })}
                label="Check for yt-dlp updates on launch"
              />
              <Toggle
                checked={draft.clipboardMonitor}
                onChange={(value) => update({ clipboardMonitor: value })}
                label="Watch clipboard for links"
                description="Off by default. Only reads the clipboard while Fetchly is focused."
              />
              <Field label="Theme">
                <select
                  className="select"
                  value={draft.theme}
                  onChange={(event) => update({ theme: event.target.value as Theme })}
                >
                  <option value="system">Match system</option>
                  <option value="light">Light</option>
                  <option value="dark">Dark</option>
                </select>
              </Field>
              <Field label="Language" hint="English is the only language in this release.">
                <select
                  className="select"
                  value={draft.language}
                  onChange={(event) => update({ language: event.target.value })}
                  disabled
                >
                  <option value="en">English</option>
                </select>
              </Field>
            </div>
          </Section>

          <Section
            title="Credentials"
            subtitle="Stored in the operating system keychain. Never written to settings or logs."
          >
            <div className="form-grid">
              <Field
                label="Account key"
                hint="Enter this key under Download → Saved credential account. For example site:example.com."
              >
                <input
                  className="input mono"
                  value={credentialAccount}
                  onChange={(event) => setCredentialAccount(event.target.value)}
                  placeholder="site:example.com"
                />
              </Field>
              <Field label="Secret" hint="Password, cookie value or API token.">
                <input
                  className="input"
                  type="password"
                  value={credentialSecret}
                  onChange={(event) => setCredentialSecret(event.target.value)}
                  placeholder="••••••••"
                  autoComplete="off"
                />
              </Field>
            </div>
            <div className="row gap-sm">
              <button className="btn" onClick={saveCredential}>
                <Icon name="key" /> Store secret
              </button>
              <button className="btn ghost danger-text" onClick={deleteCredential}>
                <Icon name="trash" /> Remove
              </button>
            </div>
            <p className="field-hint">
              Fetchly stores secrets with the platform credential store (Keychain on macOS,
              Credential Manager on Windows, Secret Service on Linux). The secret is never sent to
              the web UI. To use a saved secret, enter the same account key in the download
              options; Fetchly reads it at run time and never writes it to the database or logs.
            </p>
          </Section>

          <Section
            title="Plugins"
            subtitle="Load yt-dlp extractors and post-processors from additional folders."
          >
            <div className="path-list">
              <div>
                <span className="muted small">Managed plugins</span>
                <code>{paths?.plugins || "—"}</code>
                <button
                  className="btn ghost small"
                  onClick={() => void openFolder(paths?.plugins)}
                  disabled={!paths?.plugins}
                >
                  Open
                </button>
              </div>
              {draft.pluginDirs.map((dir) => (
                <div key={dir}>
                  <span className="muted small">Custom</span>
                  <code>{dir}</code>
                  <span className="row gap-xs">
                    <button className="btn ghost small" onClick={() => void openFolder(dir)}>
                      Open
                    </button>
                    <button
                      className="btn ghost small danger-text"
                      onClick={() => removePluginDir(dir)}
                    >
                      Remove
                    </button>
                  </span>
                </div>
              ))}
            </div>
            <div className="row gap-sm">
              <button className="btn" onClick={addPluginDir}>
                <Icon name="folder" /> Add plugin folder
              </button>
            </div>
            <p className="field-hint">
              The managed folder is always passed to yt-dlp. Custom folders are added to every
              download; place plugin packages inside them before saving.
            </p>
          </Section>

          <Section
            title="Option coverage"
            subtitle="Which yt-dlp options are exposed in the interface, and which remain reachable as advanced arguments."
          >
            <div className="row gap-sm wrap">
              <button className="btn" onClick={loadCoverage} disabled={coverageLoading}>
                {coverageLoading ? <span className="spinner" /> : <Icon name="search" />} Analyse
                installed yt-dlp
              </button>
              {coverage ? (
                <span className="muted small">
                  {coverage.total} options · {coverage.inUi} in the UI ·{" "}
                  {coverage.viaAdvancedArguments} via advanced arguments
                </span>
              ) : null}
              <button className="btn ghost" onClick={() => void exportCoverage("csv")}>
                <Icon name="download" /> CSV
              </button>
              <button className="btn ghost" onClick={() => void exportCoverage("html")}>
                <Icon name="download" /> HTML
              </button>
            </div>
            {coverage ? (
              <>
                <div className="search-field coverage-search">
                  <Icon name="search" size={16} />
                  <input
                    className="input"
                    placeholder="Search all options"
                    value={coverageSearch}
                    onChange={(event) => setCoverageSearch(event.target.value)}
                  />
                </div>
                <div className="coverage-table">
                  {filteredCoverage.slice(0, 300).map((entry) => (
                    <div className="coverage-row" key={entry.option}>
                      <Badge tone={entry.inUi ? "success" : "neutral"}>
                        {entry.inUi ? "UI" : "advanced"}
                      </Badge>
                      <code>{entry.option}</code>
                      <span className="muted small ellipsis">{entry.description}</span>
                      <span className="muted small">{entry.category}</span>
                    </div>
                  ))}
                </div>
              </>
            ) : null}
          </Section>
        </div>

        <aside className="settings-side">
          <div className="card side-card">
            <h3>Storage</h3>
            <p className="muted small">
              Fetchly keeps settings, the task database and logs in the standard per-user folders.
            </p>
            <div className="path-list">
              <div>
                <span className="muted small">Data</span>
                <code>{paths?.data || "—"}</code>
              </div>
              <div>
                <span className="muted small">Config</span>
                <code>{paths?.config || "—"}</code>
              </div>
              <div>
                <span className="muted small">Logs</span>
                <code>{paths?.logs || "—"}</code>
              </div>
              <div>
                <span className="muted small">Managed binaries</span>
                <code>{paths?.bin || "—"}</code>
              </div>
              <div>
                <span className="muted small">Plugins</span>
                <code>{paths?.plugins || "—"}</code>
              </div>
            </div>
          </div>

          <div className="card side-card">
            <h3>Diagnostics</h3>
            <p className="muted small">
              A redacted report of versions, settings and recent errors. Secrets are never included.
            </p>
            <button className="btn wide" onClick={copyDiagnostics}>
              <Icon name="copy" /> Copy diagnostics
            </button>
            <button
              className="btn ghost wide"
              onClick={async () => {
                try {
                  if (paths?.logs) await api.openPath(paths.logs);
                } catch (error) {
                  showToast(String(error), "error");
                }
              }}
            >
              <Icon name="folder" /> Open log folder
            </button>
          </div>

          <div className="card side-card legal-side">
            <h3>About</h3>
            <p className="muted small">
              Fetchly is an independent front end for yt-dlp. It is not affiliated with any video
              platform. Respect site terms and copyright law.
            </p>
            <p className="muted small">
              yt-dlp is distributed under the Unlicense. ffmpeg is used under the LGPL or GPL
              depending on the build.
            </p>
          </div>
        </aside>
      </div>
    </div>
  );
}
