//! SQLite persistence for tasks, history and subscriptions, with versioned
//! migrations (NFR-8).

use std::path::Path;
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, Result};
use crate::options::DownloadOptions;
use crate::task::{HistoryEntry, Task, TaskState};

/// Serialise options for persistence with all secret fields removed.
fn options_json(options: &DownloadOptions) -> Result<String> {
    Ok(serde_json::to_string(&options.clone().without_secrets())?)
}

const MIGRATIONS: &[&str] = &[
    // v1
    r#"
    CREATE TABLE IF NOT EXISTS tasks (
        id TEXT PRIMARY KEY,
        url TEXT NOT NULL,
        title TEXT,
        thumbnail TEXT,
        site TEXT,
        state TEXT NOT NULL,
        progress REAL NOT NULL DEFAULT 0,
        speed REAL,
        eta INTEGER,
        total_bytes INTEGER,
        downloaded_bytes INTEGER,
        playlist_index INTEGER,
        preset_id TEXT,
        options_json TEXT NOT NULL,
        command_preview TEXT NOT NULL DEFAULT '',
        log_tail TEXT NOT NULL DEFAULT '[]',
        exit_code INTEGER,
        error TEXT,
        error_kind TEXT,
        output_path TEXT,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        position INTEGER NOT NULL DEFAULT 0
    );
    CREATE INDEX IF NOT EXISTS idx_tasks_position ON tasks(position);

    CREATE TABLE IF NOT EXISTS history (
        id TEXT PRIMARY KEY,
        task_id TEXT,
        url TEXT NOT NULL,
        title TEXT NOT NULL,
        thumbnail TEXT,
        site TEXT,
        path TEXT NOT NULL,
        size_bytes INTEGER,
        options_json TEXT NOT NULL,
        command_preview TEXT NOT NULL DEFAULT '',
        completed_at TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_history_completed ON history(completed_at DESC);

    CREATE TABLE IF NOT EXISTS subscriptions (
        id TEXT PRIMARY KEY,
        url TEXT NOT NULL,
        title TEXT,
        preset_id TEXT,
        schedule TEXT NOT NULL DEFAULT 'daily',
        archive_path TEXT,
        enabled INTEGER NOT NULL DEFAULT 1,
        last_checked_at TEXT,
        created_at TEXT NOT NULL
    );
    "#,
];

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            crate::paths::ensure_private_dir(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::configure(&conn)?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.migrate()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::configure(&conn)?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.migrate()?;
        Ok(db)
    }

    fn configure(conn: &Connection) -> Result<()> {
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        Ok(())
    }

    fn migrate(&self) -> Result<()> {
        let conn = self.conn()?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        for (index, migration) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            conn.execute_batch(migration)?;
            conn.pragma_update(None, "user_version", (index + 1) as i64)?;
        }
        Ok(())
    }

    fn conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| AppError::Other("database lock was poisoned".into()))
    }

    pub fn next_position(&self) -> Result<i64> {
        let conn = self.conn()?;
        let next: i64 = conn.query_row(
            "SELECT COALESCE(MAX(position), 0) + 1 FROM tasks",
            [],
            |row| row.get(0),
        )?;
        Ok(next)
    }

    pub fn insert_task(&self, task: &Task) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO tasks (
                id, url, title, thumbnail, site, state, progress, speed, eta,
                total_bytes, downloaded_bytes, playlist_index, preset_id,
                options_json, command_preview, log_tail, exit_code, error,
                error_kind, output_path, created_at, updated_at, position
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23)",
            params![
                task.id,
                task.url,
                task.title,
                task.thumbnail,
                task.site,
                task.state.as_str(),
                task.progress,
                task.speed,
                task.eta,
                task.total_bytes,
                task.downloaded_bytes,
                task.playlist_index,
                task.preset_id,
                options_json(&task.options)?,
                task.command_preview,
                serde_json::to_string(&task.log_tail)?,
                task.exit_code,
                task.error,
                task.error_kind,
                task.output_path,
                task.created_at.to_rfc3339(),
                task.updated_at.to_rfc3339(),
                task.position,
            ],
        )?;
        Ok(())
    }

    pub fn save_task(&self, task: &Task) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE tasks SET
                url=?2, title=?3, thumbnail=?4, site=?5, state=?6, progress=?7,
                speed=?8, eta=?9, total_bytes=?10, downloaded_bytes=?11,
                playlist_index=?12, preset_id=?13, options_json=?14,
                command_preview=?15, log_tail=?16, exit_code=?17, error=?18,
                error_kind=?19, output_path=?20, updated_at=?21, position=?22
             WHERE id=?1",
            params![
                task.id,
                task.url,
                task.title,
                task.thumbnail,
                task.site,
                task.state.as_str(),
                task.progress,
                task.speed,
                task.eta,
                task.total_bytes,
                task.downloaded_bytes,
                task.playlist_index,
                task.preset_id,
                options_json(&task.options)?,
                task.command_preview,
                serde_json::to_string(&task.log_tail)?,
                task.exit_code,
                task.error,
                task.error_kind,
                task.output_path,
                task.updated_at.to_rfc3339(),
                task.position,
            ],
        )?;
        Ok(())
    }

    pub fn get_task(&self, id: &str) -> Result<Option<Task>> {
        let conn = self.conn()?;
        let task = conn
            .query_row("SELECT * FROM tasks WHERE id=?1", params![id], map_task)
            .optional()?;
        Ok(task)
    }

    pub fn list_tasks(&self) -> Result<Vec<Task>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare("SELECT * FROM tasks ORDER BY position ASC, created_at ASC")?;
        let rows = stmt.query_map([], map_task)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn list_unfinished_tasks(&self) -> Result<Vec<Task>> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT * FROM tasks WHERE state IN ('queued','fetchingMetadata','downloading','postProcessing','paused','failed')
             ORDER BY position ASC, created_at ASC",
        )?;
        let rows = stmt.query_map([], map_task)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn delete_task(&self, id: &str) -> Result<()> {
        let conn = self.conn()?;
        conn.execute("DELETE FROM tasks WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn reorder_tasks(&self, ids: &[String]) -> Result<()> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        for (index, id) in ids.iter().enumerate() {
            tx.execute(
                "UPDATE tasks SET position=?2, updated_at=?3 WHERE id=?1",
                params![id, (index + 1) as i64, Utc::now().to_rfc3339()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// After a crash or forced quit, active tasks are re-queued so they can
    /// resume (FR-11.3). Paused tasks stay paused.
    pub fn reset_interrupted_tasks(&self) -> Result<usize> {
        let conn = self.conn()?;
        let changed = conn.execute(
            "UPDATE tasks SET state='queued', updated_at=?1
             WHERE state IN ('fetchingMetadata','downloading','postProcessing')",
            params![Utc::now().to_rfc3339()],
        )?;
        Ok(changed)
    }

    pub fn add_history(&self, entry: &HistoryEntry) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO history (
                id, task_id, url, title, thumbnail, site, path, size_bytes,
                options_json, command_preview, completed_at
             ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                entry.id,
                entry.task_id,
                entry.url,
                entry.title,
                entry.thumbnail,
                entry.site,
                entry.path,
                entry.size_bytes,
                options_json(&entry.options)?,
                entry.command_preview,
                entry.completed_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub fn list_history(&self, limit: usize, offset: usize) -> Result<Vec<HistoryEntry>> {
        let conn = self.conn()?;
        let mut stmt =
            conn.prepare("SELECT * FROM history ORDER BY completed_at DESC LIMIT ?1 OFFSET ?2")?;
        let rows = stmt.query_map(params![limit as i64, offset as i64], map_history)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn history_count(&self) -> Result<usize> {
        let conn = self.conn()?;
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM history", [], |row| row.get(0))?;
        Ok(count as usize)
    }

    pub fn get_history(&self, id: &str) -> Result<Option<HistoryEntry>> {
        let conn = self.conn()?;
        let entry = conn
            .query_row(
                "SELECT * FROM history WHERE id=?1",
                params![id],
                map_history,
            )
            .optional()?;
        Ok(entry)
    }

    pub fn delete_history(&self, id: &str) -> Result<()> {
        let conn = self.conn()?;
        conn.execute("DELETE FROM history WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn clear_history(&self) -> Result<()> {
        let conn = self.conn()?;
        conn.execute("DELETE FROM history", [])?;
        Ok(())
    }
}

fn parse_time(value: String) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(&value)
        .map(|t| t.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

fn map_task(row: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
    let options_json: String = row.get("options_json")?;
    let options: DownloadOptions = serde_json::from_str(&options_json).unwrap_or_default();
    let log_tail_json: String = row.get("log_tail").unwrap_or_else(|_| "[]".into());
    let log_tail: Vec<String> = serde_json::from_str(&log_tail_json).unwrap_or_default();
    Ok(Task {
        id: row.get("id")?,
        url: row.get("url")?,
        title: row.get("title")?,
        thumbnail: row.get("thumbnail")?,
        site: row.get("site")?,
        state: TaskState::from_db(&row.get::<_, String>("state")?),
        progress: row.get("progress")?,
        speed: row.get("speed")?,
        eta: row.get("eta")?,
        total_bytes: row.get("total_bytes")?,
        downloaded_bytes: row.get("downloaded_bytes")?,
        playlist_index: row.get("playlist_index")?,
        preset_id: row.get("preset_id")?,
        options,
        command_preview: row.get("command_preview")?,
        log_tail,
        exit_code: row.get("exit_code")?,
        error: row.get("error")?,
        error_kind: row.get("error_kind")?,
        output_path: row.get("output_path")?,
        created_at: parse_time(row.get("created_at")?),
        updated_at: parse_time(row.get("updated_at")?),
        position: row.get("position")?,
    })
}

fn map_history(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryEntry> {
    let options_json: String = row.get("options_json")?;
    let options: DownloadOptions = serde_json::from_str(&options_json).unwrap_or_default();
    Ok(HistoryEntry {
        id: row.get("id")?,
        task_id: row.get("task_id")?,
        url: row.get("url")?,
        title: row.get("title")?,
        thumbnail: row.get("thumbnail")?,
        site: row.get("site")?,
        path: row.get("path")?,
        size_bytes: row.get("size_bytes")?,
        options,
        command_preview: row.get("command_preview")?,
        completed_at: parse_time(row.get("completed_at")?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_round_trip() {
        let db = Database::open_in_memory().unwrap();
        let mut task = Task::new("https://example.com/v", DownloadOptions::default(), None);
        task.title = Some("Example".into());
        db.insert_task(&task).unwrap();
        let loaded = db.get_task(&task.id).unwrap().unwrap();
        assert_eq!(loaded.title.as_deref(), Some("Example"));
        assert_eq!(loaded.state, TaskState::Queued);
    }

    #[test]
    fn update_and_list_ordering() {
        let db = Database::open_in_memory().unwrap();
        let mut a = Task::new("https://a", DownloadOptions::default(), None);
        let mut b = Task::new("https://b", DownloadOptions::default(), None);
        a.position = 1;
        b.position = 2;
        db.insert_task(&a).unwrap();
        db.insert_task(&b).unwrap();
        let list = db.list_tasks().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].url, "https://a");

        a.state = TaskState::Downloading;
        a.progress = 42.0;
        db.save_task(&a).unwrap();
        let loaded = db.get_task(&a.id).unwrap().unwrap();
        assert_eq!(loaded.state, TaskState::Downloading);
        assert_eq!(loaded.progress, 42.0);
    }

    #[test]
    fn secrets_are_not_persisted() {
        let db = Database::open_in_memory().unwrap();
        let mut options = DownloadOptions::default();
        options.auth.password = "hunter2".into();
        options.auth.credential_account = "site:example.com".into();
        let task = Task::new("https://a", options, None);
        db.insert_task(&task).unwrap();
        let loaded = db.get_task(&task.id).unwrap().unwrap();
        assert!(loaded.options.auth.password.is_empty());
        assert_eq!(loaded.options.auth.credential_account, "site:example.com");

        let entry = HistoryEntry::from_task(&loaded, "/tmp/a.mp4".into(), Some(1));
        db.add_history(&entry).unwrap();
        let history = db.list_history(10, 0).unwrap();
        assert!(history[0].options.auth.password.is_empty());
    }

    #[test]
    fn reorder_tasks_updates_positions() {
        let db = Database::open_in_memory().unwrap();
        let a = Task::new("https://a", DownloadOptions::default(), None);
        let b = Task::new("https://b", DownloadOptions::default(), None);
        db.insert_task(&a).unwrap();
        db.insert_task(&b).unwrap();
        db.reorder_tasks(&[b.id.clone(), a.id.clone()]).unwrap();
        let list = db.list_tasks().unwrap();
        assert_eq!(list[0].id, b.id);
    }

    #[test]
    fn resets_interrupted_but_not_paused() {
        let db = Database::open_in_memory().unwrap();
        let mut a = Task::new("https://a", DownloadOptions::default(), None);
        let mut b = Task::new("https://b", DownloadOptions::default(), None);
        a.state = TaskState::Downloading;
        b.state = TaskState::Paused;
        db.insert_task(&a).unwrap();
        db.insert_task(&b).unwrap();
        assert_eq!(db.reset_interrupted_tasks().unwrap(), 1);
        assert_eq!(
            db.get_task(&a.id).unwrap().unwrap().state,
            TaskState::Queued
        );
        assert_eq!(
            db.get_task(&b.id).unwrap().unwrap().state,
            TaskState::Paused
        );
    }

    #[test]
    fn history_round_trip() {
        let db = Database::open_in_memory().unwrap();
        let task = Task::new("https://a", DownloadOptions::default(), None);
        let entry = HistoryEntry::from_task(&task, "/tmp/a.mp4".into(), Some(100));
        db.add_history(&entry).unwrap();
        assert_eq!(db.history_count().unwrap(), 1);
        let list = db.list_history(10, 0).unwrap();
        assert_eq!(list[0].title, "https://a");
        assert_eq!(
            db.get_history(&entry.id).unwrap().unwrap().path,
            "/tmp/a.mp4"
        );
        db.delete_history(&entry.id).unwrap();
        assert_eq!(db.history_count().unwrap(), 0);
    }
}
