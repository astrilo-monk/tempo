use crate::recovery::Snapshot;
use crate::routine::Routine;
use crate::session::Outcome;
use chrono::Utc;
use rusqlite::{params, Connection};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Session {
    pub id: i64,
    pub kind: String,
    pub label: String,
    pub started_at: i64,
    /// When it stopped. Pauses make this later than start plus duration.
    pub ended_at: i64,
    /// Time actually spent, pauses left out.
    pub duration_secs: i64,
    pub outcome: Outcome,
    /// Why it was interrupted, if you said.
    pub reason: String,
    pub note: String,
}

/// A session about to be written to history.
pub struct NewSession<'a> {
    pub kind: &'a str,
    pub label: &'a str,
    pub started_at: i64,
    pub ended_at: i64,
    pub duration_secs: i64,
    pub outcome: Outcome,
    pub reason: &'a str,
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
            CREATE TABLE IF NOT EXISTS routines (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                steps TEXT NOT NULL,
                repeat INTEGER NOT NULL DEFAULT 1
            );
            CREATE TABLE IF NOT EXISTS active_session (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                phase TEXT NOT NULL, label TEXT NOT NULL,
                started INTEGER NOT NULL, total INTEGER NOT NULL, elapsed INTEGER NOT NULL,
                running INTEGER NOT NULL, seen INTEGER NOT NULL, cycle INTEGER NOT NULL,
                routine TEXT NOT NULL, steps TEXT NOT NULL, step INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );",
        )?;
        Self::upgrade(&conn)?;
        Ok(Self { conn, persistent: true })
    }

    /// Adds the columns newer versions need to an existing history file.
    /// Nothing already stored is changed or removed.
    fn upgrade(conn: &Connection) -> rusqlite::Result<()> {
        let mut have = Vec::new();
        {
            let mut stmt = conn.prepare("PRAGMA table_info(sessions)")?;
            let names = stmt.query_map([], |r| r.get::<_, String>(1))?;
            have.extend(names.flatten());
        }
        for (name, decl) in [
            ("ended_at", "INTEGER NOT NULL DEFAULT 0"),
            ("outcome", "TEXT NOT NULL DEFAULT ''"),
            ("reason", "TEXT NOT NULL DEFAULT ''"),
            ("note", "TEXT NOT NULL DEFAULT ''"),
        ] {
            if !have.iter().any(|h| h == name) {
                conn.execute_batch(&format!("ALTER TABLE sessions ADD COLUMN {name} {decl}"))?;
            }
        }
        Ok(())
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

    /// Logs a timer or stopwatch run that has just ended.
    pub fn log_session(
        &self,
        kind: &str,
        label: &str,
        started_at: i64,
        duration_secs: i64,
        completed: bool,
    ) -> Option<i64> {
        self.record(&NewSession {
            kind,
            label,
            started_at,
            ended_at: Utc::now().timestamp(),
            duration_secs,
            outcome: if completed { Outcome::Completed } else { Outcome::Cancelled },
            reason: "",
        })
    }

    /// Writes a session and returns its id. Empty ones are ignored.
    pub fn record(&self, s: &NewSession) -> Option<i64> {
        if s.duration_secs <= 0 {
            return None;
        }
        self.conn
            .execute(
                "INSERT INTO sessions
                    (kind, label, started_at, ended_at, duration_secs, completed, outcome, reason)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    s.kind,
                    s.label.trim(),
                    s.started_at,
                    s.ended_at,
                    s.duration_secs,
                    (s.outcome == Outcome::Completed) as i64,
                    s.outcome.key(),
                    s.reason.trim()
                ],
            )
            .ok()?;
        Some(self.conn.last_insert_rowid())
    }

    pub fn set_note(&self, id: i64, note: &str) {
        let _ = self
            .conn
            .execute("UPDATE sessions SET note = ?2 WHERE id = ?1", params![id, note.trim()]);
    }

    pub fn sessions_since(&self, since: i64) -> Vec<Session> {
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT id, kind, label, started_at, duration_secs, completed,
                    ended_at, outcome, reason, note
             FROM sessions WHERE started_at >= ?1 ORDER BY started_at DESC",
        ) {
            if let Ok(rows) = stmt.query_map(params![since], |r| {
                Ok(Session {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    label: r.get(2)?,
                    started_at: r.get(3)?,
                    duration_secs: r.get(4)?,
                    ended_at: match r.get::<_, i64>(6)? {
                        // Rows from older versions didn't store it.
                        0 => r.get::<_, i64>(3)? + r.get::<_, i64>(4)?,
                        t => t,
                    },
                    outcome: Outcome::from_db(&r.get::<_, String>(7)?, r.get::<_, i64>(5)? != 0),
                    reason: r.get(8)?,
                    note: r.get(9)?,
                })
            }) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    /// Focus time recorded since `since`.
    pub fn focus_secs_since(&self, since: i64) -> i64 {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(duration_secs), 0) FROM sessions
                 WHERE kind = 'pomodoro' AND started_at >= ?1",
                params![since],
                |r| r.get(0),
            )
            .unwrap_or(0)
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

    /// Keeps the open session, replacing the previous copy.
    pub fn save_active(&self, s: &Snapshot) {
        let _ = self.conn.execute(
            "INSERT OR REPLACE INTO active_session
                (id, phase, label, started, total, elapsed, running, seen, cycle, routine, steps, step)
             VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                s.phase, s.label, s.started_unix, s.total_secs, s.elapsed_secs, s.running,
                s.seen_unix, s.cycle, s.routine, s.steps, s.at as i64
            ],
        );
    }

    pub fn load_active(&self) -> Option<Snapshot> {
        self.conn
            .query_row(
                "SELECT phase, label, started, total, elapsed, running, seen, cycle, routine, steps, step
                 FROM active_session WHERE id = 1",
                [],
                |r| {
                    Ok(Snapshot {
                        phase: r.get(0)?,
                        label: r.get(1)?,
                        started_unix: r.get(2)?,
                        total_secs: r.get(3)?,
                        elapsed_secs: r.get(4)?,
                        running: r.get(5)?,
                        seen_unix: r.get(6)?,
                        cycle: r.get(7)?,
                        routine: r.get(8)?,
                        steps: r.get(9)?,
                        at: r.get::<_, i64>(10)?.max(0) as usize,
                    })
                },
            )
            .ok()
    }

    pub fn clear_active(&self) {
        let _ = self.conn.execute("DELETE FROM active_session", []);
    }

    pub fn routines(&self) -> Vec<Routine> {
        let mut out = Vec::new();
        if let Ok(mut stmt) = self
            .conn
            .prepare("SELECT id, name, steps, repeat FROM routines ORDER BY lower(name)")
        {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(Routine {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    steps: Routine::decode_steps(&r.get::<_, String>(2)?),
                    repeat: r.get::<_, i64>(3)?.clamp(1, 20) as u32,
                })
            }) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    /// Adds a new routine (id zero) or updates a saved one.
    pub fn save_routine(&self, r: &Routine) {
        let steps = Routine::encode_steps(&r.steps);
        let _ = if r.id == 0 {
            self.conn.execute(
                "INSERT INTO routines (name, steps, repeat) VALUES (?1, ?2, ?3)",
                params![r.name.trim(), steps, r.repeat],
            )
        } else {
            self.conn.execute(
                "UPDATE routines SET name = ?1, steps = ?2, repeat = ?3 WHERE id = ?4",
                params![r.name.trim(), steps, r.repeat, r.id],
            )
        };
    }

    pub fn delete_routine(&self, id: i64) {
        let _ = self.conn.execute("DELETE FROM routines WHERE id = ?1", params![id]);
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
    fn outcome_reason_and_note_are_kept() {
        let db = Db::open_memory().unwrap();
        let id = db
            .record(&NewSession {
                kind: "pomodoro",
                label: "Maths",
                started_at: 100,
                ended_at: 900,
                duration_secs: 600,
                outcome: Outcome::Interrupted,
                reason: " phone call ",
            })
            .unwrap();
        db.set_note(id, "finished chapter 2");
        let s = &db.sessions_since(0)[0];
        assert_eq!((s.outcome, s.ended_at), (Outcome::Interrupted, 900));
        assert_eq!((s.reason.as_str(), s.note.as_str()), ("phone call", "finished chapter 2"));
    }

    #[test]
    fn history_from_an_older_version_is_upgraded() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE sessions (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL,
                label TEXT NOT NULL DEFAULT '', started_at INTEGER NOT NULL,
                duration_secs INTEGER NOT NULL, completed INTEGER NOT NULL DEFAULT 1);
             INSERT INTO sessions (kind, label, started_at, duration_secs, completed)
                VALUES ('pomodoro', 'Old', 1000, 1500, 1), ('pomodoro', 'Older', 10, 300, 0);",
        )
        .unwrap();
        let db = Db::init(conn).unwrap();
        let s = db.sessions_since(0);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].outcome, s[0].ended_at), (Outcome::Completed, 2500));
        assert_eq!(s[1].outcome, Outcome::Cancelled);
    }

    #[test]
    fn routines_can_be_saved_changed_and_deleted() {
        use crate::routine::Step;
        let db = Db::open_memory().unwrap();
        let steps = vec![Step { focus: true, minutes: 50 }];
        db.save_routine(&Routine { id: 0, name: "Deep".into(), steps, repeat: 3 });
        let mut r = db.routines().remove(0);
        assert_eq!((r.name.as_str(), r.repeat, r.steps.len()), ("Deep", 3, 1));
        r.name = "Deeper".into();
        db.save_routine(&r);
        assert_eq!(db.routines()[0].name, "Deeper");
        db.delete_routine(r.id);
        assert!(db.routines().is_empty());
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
