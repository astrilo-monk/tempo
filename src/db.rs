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
}

pub fn data_dir() -> PathBuf {
    let dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Tempo");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

impl Db {
    pub fn open() -> rusqlite::Result<Self> {
        let conn = Connection::open(data_dir().join("tempo.db"))?;
        Self::init(conn)
    }

    #[cfg(test)]
    pub fn open_memory() -> rusqlite::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> rusqlite::Result<Self> {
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
        Ok(Self { conn })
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
    fn settings_roundtrip() {
        let db = Db::open_memory().unwrap();
        assert_eq!(db.get_setting("a"), None);
        db.set_setting("a", "1");
        db.set_setting("a", "2");
        assert_eq!(db.get_setting("a").as_deref(), Some("2"));
    }
}
