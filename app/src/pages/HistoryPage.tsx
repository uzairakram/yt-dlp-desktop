import { useMemo, useState } from "react";

import { api } from "../api";
import { Icon } from "../components/Icon";
import { Badge, EmptyState } from "../components/ui";
import { basename, dirname, formatBytes, formatDate } from "../format";
import type { HistoryEntry } from "../types";

interface Props {
  entries: HistoryEntry[];
  onRefresh: () => void;
  showToast: (message: string, kind?: "info" | "success" | "error") => void;
}

export function HistoryPage({ entries, onRefresh, showToast }: Props) {
  const [search, setSearch] = useState("");
  const [expanded, setExpanded] = useState<string | null>(null);
  const [pendingDelete, setPendingDelete] = useState<HistoryEntry | null>(null);
  const [deleteFile, setDeleteFile] = useState(false);
  const [busy, setBusy] = useState(false);

  const filtered = useMemo(() => {
    const query = search.trim().toLowerCase();
    if (!query) return entries;
    return entries.filter((entry) =>
      [entry.title, entry.url, entry.site, entry.path]
        .filter(Boolean)
        .some((value) => String(value).toLowerCase().includes(query)),
    );
  }, [entries, search]);

  const totalSize = useMemo(
    () => entries.reduce((sum, entry) => sum + (entry.sizeBytes || 0), 0),
    [entries],
  );

  async function redownload(entry: HistoryEntry) {
    setBusy(true);
    try {
      await api.redownloadHistory(entry.id);
      showToast("Re-queued from history", "success");
      onRefresh();
    } catch (error) {
      showToast(String(error), "error");
    } finally {
      setBusy(false);
    }
  }

  async function confirmDelete() {
    if (!pendingDelete) return;
    setBusy(true);
    try {
      await api.deleteHistory(pendingDelete.id, deleteFile);
      showToast(deleteFile ? "Entry and file deleted" : "History entry removed", "success");
      setPendingDelete(null);
      setDeleteFile(false);
      onRefresh();
    } catch (error) {
      showToast(String(error), "error");
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="page history-page">
      <header className="page-head">
        <div>
          <h1>History</h1>
          <p className="muted">
            Every successful download is recorded with the exact command that produced it.
          </p>
        </div>
        <div className="history-stats">
          <div>
            <span className="muted small">Entries</span>
            <strong>{entries.length}</strong>
          </div>
          <div>
            <span className="muted small">Total size</span>
            <strong>{formatBytes(totalSize)}</strong>
          </div>
        </div>
      </header>

      <div className="toolbar card">
        <div className="search-field">
          <Icon name="search" size={16} />
          <input
            className="input"
            placeholder="Search titles, URLs, sites or paths"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
          />
        </div>
        <button className="btn ghost" onClick={onRefresh}>
          <Icon name="refresh" /> Refresh
        </button>
      </div>

      {filtered.length === 0 ? (
        <EmptyState
          icon="history"
          title={entries.length === 0 ? "No downloads yet" : "No matches"}
          description={
            entries.length === 0
              ? "Completed downloads will appear here so you can find, open or re-fetch them."
              : "Try a different search term."
          }
        />
      ) : (
        <div className="history-list">
          {filtered.map((entry) => {
            const open = expanded === entry.id;
            return (
              <article className="history-row card" key={entry.id}>
                <div className="history-thumb">
                  {entry.thumbnail ? (
                    <img src={entry.thumbnail} alt="" loading="lazy" />
                  ) : (
                    <Icon name="file" size={22} />
                  )}
                </div>
                <div className="history-body">
                  <div className="history-top">
                    <div className="history-title">
                      <h3 title={entry.title}>{entry.title || entry.url}</h3>
                      <span className="muted small ellipsis" title={entry.path || entry.url}>
                        {entry.path || entry.url}
                      </span>
                    </div>
                    <div className="history-badges">
                      {entry.site ? <Badge tone="info">{entry.site}</Badge> : null}
                      <Badge>{formatBytes(entry.sizeBytes)}</Badge>
                    </div>
                  </div>

                  <div className="history-meta">
                    <span>
                      <Icon name="clock" size={14} /> {formatDate(entry.completedAt)}
                    </span>
                    {entry.path ? (
                      <span title={dirname(entry.path)}>
                        <Icon name="folder" size={14} /> {basename(entry.path)}
                      </span>
                    ) : null}
                  </div>

                  <div className="history-actions">
                    {entry.path ? (
                      <>
                        <button
                          className="btn tiny"
                          onClick={async () => {
                            try {
                              await api.openPath(entry.path);
                            } catch (error) {
                              showToast(String(error), "error");
                            }
                          }}
                        >
                          <Icon name="play" size={14} /> Open
                        </button>
                        <button
                          className="btn tiny ghost"
                          onClick={async () => {
                            try {
                              await api.revealPath(entry.path);
                            } catch (error) {
                              showToast(String(error), "error");
                            }
                          }}
                        >
                          <Icon name="folder" size={14} /> Reveal
                        </button>
                      </>
                    ) : null}
                    <button className="btn tiny ghost" disabled={busy} onClick={() => redownload(entry)}>
                      <Icon name="download" size={14} /> Re-download
                    </button>
                    <button
                      className="btn tiny ghost"
                      onClick={() => setExpanded(open ? null : entry.id)}
                      aria-expanded={open}
                    >
                      <Icon name="chevron" size={14} /> Command
                    </button>
                    <span className="spacer" />
                    <button
                      className="btn tiny ghost danger-text"
                      onClick={() => {
                        setPendingDelete(entry);
                        setDeleteFile(false);
                      }}
                    >
                      <Icon name="trash" size={14} /> Remove
                    </button>
                  </div>

                  {open ? (
                    <div className="command-block">
                      <pre>{entry.commandPreview}</pre>
                      <button
                        className="btn tiny"
                        onClick={() => {
                          navigator.clipboard.writeText(entry.commandPreview);
                          showToast("Command copied", "success");
                        }}
                      >
                        <Icon name="copy" size={13} /> Copy
                      </button>
                    </div>
                  ) : null}
                </div>
              </article>
            );
          })}
        </div>
      )}

      {pendingDelete ? (
        <div className="modal-backdrop" role="dialog" aria-modal="true">
          <div className="modal">
            <div className="modal-head">
              <div>
                <h2>Remove history entry?</h2>
                <p className="muted small">{pendingDelete.title}</p>
              </div>
              <button className="icon-btn" onClick={() => setPendingDelete(null)} aria-label="Close">
                <Icon name="x" />
              </button>
            </div>
            <label className="toggle-row">
              <span className="toggle-copy">
                <span>Also delete the downloaded file</span>
                <span className="field-hint">
                  {pendingDelete.path || "No file path recorded"} — this cannot be undone.
                </span>
              </span>
              <input
                type="checkbox"
                className="switch"
                checked={deleteFile}
                onChange={(event) => setDeleteFile(event.target.checked)}
              />
            </label>
            <div className="modal-actions">
              <button className="btn ghost" onClick={() => setPendingDelete(null)}>
                Cancel
              </button>
              <button className="btn danger" onClick={confirmDelete} disabled={busy}>
                <Icon name="trash" /> Remove
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
