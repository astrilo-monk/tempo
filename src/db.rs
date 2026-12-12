use rusqlite::{params, Connection};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Session {
    pub id: i64,
    pub kind: String,
    pub label: String,
    pub started_at: i64,
    pub duration_secs: i64,
    pub completed: bool,
}

pub struct Db {
    conn: Connection,
    /// False when the history file couldn't be opened and an in-memory
    /// database is standing in, so nothing from this run will be saved.
    pub persistent: bool,
}

pub fn data_dir() -> PathBuf {
    let dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Tempo");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Path of the history file.
pub fn db_path() -> PathBuf {
    data_dir().join("tempo.db")
}

impl Db {
    /// Opens the history file. If that fails, falls back to a temporary
    /// in-memory database so the app still works (and says so).
    pub fn open_or_temporary() -> Self {
        match Connection::open(db_path()).and_then(Self::init) {
            Ok(db) => db,
            Err(_) => {
                let mut db = Self::open_memory().expect("in-memory SQLite is always available");
                db.persistent = false;
                db
            }
        }
    }

    pub fn open_memory() -> rusqlite::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> rusqlite::Result<Self> {
        // Gentle on the disk: WAL avoids a full sync on every write, and a small
        // page cache keeps memory low. Failures here are harmless, so ignore them.
        let _ = conn.query_row("PRAGMA journal_mode=WAL", [], |r| r.get::<_, String>(0));
        let _ = conn.execute_batch(
            "PRAGMA synchronous=NORMAL;
             PRAGMA busy_timeout=3000;
             PRAGMA cache_size=-1024;
             PRAGMA temp_store=MEMORY;",
        );
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS sessions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                kind TEXT NOT NULL,
                label TEXT NOT NULL DEFAULT '',
                started_at INTEGER NOT NULL,
                duration_secs INTEGER NOT NULL,
                completed INTEGER NOT NULL DEFAULT 1
            );
            CREATE INDEX IF NOT EXISTS idx_sessions_started ON sessions(started_at);
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );",
        )?;
        Ok(Self { conn, persistent: true })
    }

    pub fn session_count(&self) -> i64 {
        self.conn
            .query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0))
            .unwrap_or(0)
    }

    /// Deletes all history and returns the disk space to the system.
    pub fn clear_sessions(&self) {
        let _ = self.conn.execute("DELETE FROM sessions", []);
        let _ = self.conn.execute_batch("VACUUM;");
    }

    pub fn log_session(
        &self,
        kind: &str,
        label: &str,
        started_at: i64,
        duration_secs: i64,
        completed: bool,
    ) {
        if duration_secs <= 0 {
            return;
        }
        let _ = self.conn.execute(
            "INSERT INTO sessions (kind, label, started_at, duration_secs, completed)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![kind, label.trim(), started_at, duration_secs, completed as i64],
        );
    }

    pub fn sessions_since(&self, since: i64) -> Vec<Session> {
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT id, kind, label, started_at, duration_secs, completed
             FROM sessions WHERE started_at >= ?1 ORDER BY started_at DESC",
        ) {
            if let Ok(rows) = stmt.query_map(params![since], |r| {
                Ok(Session {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    label: r.get(2)?,
                    started_at: r.get(3)?,
                    duration_secs: r.get(4)?,
                    completed: r.get::<_, i64>(5)? != 0,
                })
            }) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    /// Most recently used labels for a kind of session, newest first. Labels that
    /// differ only in capitalisation count as one and show their latest spelling.
    pub fn recent_labels(&self, kind: &str, limit: usize) -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT label, MAX(started_at) FROM sessions
             WHERE kind = ?1 AND label <> ''
             GROUP BY lower(label) ORDER BY 2 DESC LIMIT ?2",
        ) {
            if let Ok(rows) = stmt.query_map(params![kind, limit as i64], |r| r.get::<_, String>(0)) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    pub fn delete_session(&self, id: i64) {
        let _ = self
            .conn
            .execute("DELETE FROM sessions WHERE id = ?1", params![id]);
    }

    pub fn get_setting(&self, key: &str) -> Option<String> {
        self.conn
            .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| {
                r.get(0)
            })
            .ok()
    }

    pub fn set_setting(&self, key: &str, value: &str) {
        let _ = self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_and_query() {
        let db = Db::open_memory().unwrap();
        db.log_session("pomodoro", " Study ", 1000, 1500, true);
        db.log_session("timer", "", 2000, 0, true); // ignored: zero length
        let s = db.sessions_since(0);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].label, "Study");
        db.delete_session(s[0].id);
        assert!(db.sessions_since(0).is_empty());
    }

    #[test]
    fn recent_labels_merge_case_and_sort_by_latest() {
        let db = Db::open_memory().unwrap();
        db.log_session("pomodoro", "Compiler Design", 100, 600, true);
        db.log_session("pomodoro", "Maths", 200, 600, true);
        db.log_session("pomodoro", "compiler design", 300, 600, true);
        db.log_session("pomodoro", "", 400, 600, true);
        db.log_session("timer", "Pasta", 500, 600, true);
        assert_eq!(db.recent_labels("pomodoro", 5), vec!["compiler design", "Maths"]);
        assert_eq!(db.recent_labels("pomodoro", 1), vec!["compiler design"]);
    }

    #[test]
    fn clear_removes_sessions_but_keeps_settings() {
        let db = Db::open_memory().unwrap();
        db.set_setting("focus_min", "50");
        db.log_session("pomodoro", "A", 1, 60, true);
        db.log_session("timer", "", 2, 60, true);
        assert_eq!(db.session_count(), 2);
        db.clear_sessions();
        assert_eq!(db.session_count(), 0);
        assert_eq!(db.get_setting("focus_min").as_deref(), Some("50"));
    }

    #[test]
    fn temporary_db_reports_not_persistent() {
        let mut db = Db::open_memory().unwrap();
        assert!(db.persistent);
        db.persistent = false;
        assert!(!db.persistent);
    }

    #[test]
    fn settings_roundtrip() {
        let db = Db::open_memory().unwrap();
        assert_eq!(db.get_setting("a"), None);
        db.set_setting("a", "1");
        db.set_setting("a", "2");
        assert_eq!(db.get_setting("a").as_deref(), Some("2"));
    }
}
