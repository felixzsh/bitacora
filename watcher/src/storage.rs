use crate::aw::Event;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

const SCHEMA: &str = "
PRAGMA journal_mode=WAL;
PRAGMA synchronous=NORMAL;
CREATE TABLE IF NOT EXISTS meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS window_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    start_ms INTEGER NOT NULL,
    end_ms INTEGER NOT NULL,
    app TEXT NOT NULL,
    title TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS window_events_range_idx
    ON window_events(start_ms, end_ms);
CREATE TABLE IF NOT EXISTS afk_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    start_ms INTEGER NOT NULL,
    end_ms INTEGER NOT NULL,
    status TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS afk_events_range_idx
    ON afk_events(start_ms, end_ms);
CREATE TABLE IF NOT EXISTS plan_sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    started_ms INTEGER NOT NULL,
    ended_ms INTEGER,
    source_path TEXT
);
CREATE TABLE IF NOT EXISTS plan_blocks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES plan_sessions(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    name TEXT NOT NULL,
    planned_seconds INTEGER NOT NULL,
    started_ms INTEGER,
    ended_ms INTEGER
);
CREATE INDEX IF NOT EXISTS plan_blocks_session_idx
    ON plan_blocks(session_id, position);
INSERT OR IGNORE INTO meta(key, value) VALUES ('schema_version', '1');
";

pub fn default_db_path() -> PathBuf {
    if let Ok(p) = std::env::var("FOCUSTIME_DB") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".local").join("share"))
        })
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("focustime").join("focustime.db")
}

#[derive(Debug, Clone)]
pub struct PlanSession {
    pub id: i64,
    pub name: String,
    pub started_ms: i64,
    pub ended_ms: Option<i64>,
    pub source_path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PlanBlock {
    pub id: i64,
    pub session_id: i64,
    pub position: i64,
    pub name: String,
    pub planned_seconds: i64,
    pub started_ms: Option<i64>,
    pub ended_ms: Option<i64>,
    pub status: String,
}

pub struct Storage {
    conn: Connection,
}

impl Storage {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
            }
        }
        let conn = Connection::open(path)
            .map_err(|e| format!("cannot open database {}: {e}", path.display()))?;
        conn.busy_timeout(Duration::from_millis(5000))
            .map_err(|e| format!("database busy_timeout: {e}"))?;
        conn.execute_batch(SCHEMA)
            .map_err(|e| format!("database schema {}: {e}", path.display()))?;
        Ok(Self { conn })
    }

    pub fn window_events(&self, start_ms: i64, end_ms: i64) -> Result<Vec<Event>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, start_ms, end_ms, app, title FROM window_events
                 WHERE end_ms > ?1 AND start_ms < ?2
                 ORDER BY start_ms, id",
            )
            .map_err(|e| format!("query window_events: {e}"))?;
        let rows = stmt
            .query_map(params![start_ms, end_ms], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })
            .map_err(|e| format!("query window_events: {e}"))?;
        let mut events = Vec::new();
        for row in rows {
            let (id, start, end, app, title) =
                row.map_err(|e| format!("read window_events: {e}"))?;
            if end <= start {
                continue;
            }
            let Some(ts) = DateTime::<Utc>::from_timestamp_millis(start) else {
                continue;
            };
            let mut data = Map::new();
            data.insert("app".into(), Value::String(app));
            data.insert("title".into(), Value::String(title));
            events.push(Event {
                id: Some(id),
                timestamp: ts,
                duration: (end - start) as f64 / 1000.0,
                data,
            });
        }
        Ok(events)
    }

    pub fn afk_events(&self, start_ms: i64, end_ms: i64) -> Result<Vec<Event>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, start_ms, end_ms, status FROM afk_events
                 WHERE end_ms > ?1 AND start_ms < ?2
                 ORDER BY start_ms, id",
            )
            .map_err(|e| format!("query afk_events: {e}"))?;
        let rows = stmt
            .query_map(params![start_ms, end_ms], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(|e| format!("query afk_events: {e}"))?;
        let mut events = Vec::new();
        for row in rows {
            let (id, start, end, status) =
                row.map_err(|e| format!("read afk_events: {e}"))?;
            if end <= start {
                continue;
            }
            let Some(ts) = DateTime::<Utc>::from_timestamp_millis(start) else {
                continue;
            };
            let mut data = Map::new();
            data.insert("status".into(), Value::String(status));
            events.push(Event {
                id: Some(id),
                timestamp: ts,
                duration: (end - start) as f64 / 1000.0,
                data,
            });
        }
        Ok(events)
    }

    pub fn latest_window_event(&self) -> Result<Option<Event>, String> {
        let row = self
            .conn
            .query_row(
                "SELECT id, start_ms, end_ms, app, title FROM window_events
                 ORDER BY end_ms DESC, start_ms DESC LIMIT 1",
                [],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| format!("latest window_event: {e}"))?;
        let Some((id, start, end, app, title)) = row else {
            return Ok(None);
        };
        let Some(ts) = DateTime::<Utc>::from_timestamp_millis(start) else {
            return Ok(None);
        };
        let mut data = Map::new();
        data.insert("app".into(), Value::String(app));
        data.insert("title".into(), Value::String(title));
        Ok(Some(Event {
            id: Some(id),
            timestamp: ts,
            duration: (end.max(start) - start) as f64 / 1000.0,
            data,
        }))
    }

    pub fn latest_afk_event(&self) -> Result<Option<Event>, String> {
        let row = self
            .conn
            .query_row(
                "SELECT id, start_ms, end_ms, status FROM afk_events
                 ORDER BY end_ms DESC, start_ms DESC LIMIT 1",
                [],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(|e| format!("latest afk_event: {e}"))?;
        let Some((id, start, end, status)) = row else {
            return Ok(None);
        };
        let Some(ts) = DateTime::<Utc>::from_timestamp_millis(start) else {
            return Ok(None);
        };
        let mut data = Map::new();
        data.insert("status".into(), Value::String(status));
        Ok(Some(Event {
            id: Some(id),
            timestamp: ts,
            duration: (end.max(start) - start) as f64 / 1000.0,
            data,
        }))
    }

    fn load_plan_blocks(&self, session_id: i64) -> Result<Vec<PlanBlock>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, session_id, position, name, planned_seconds,
                        started_ms, ended_ms FROM plan_blocks
                 WHERE session_id = ?1 ORDER BY position, id",
            )
            .map_err(|e| format!("query plan_blocks: {e}"))?;
        let rows = stmt
            .query_map([session_id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                ))
            })
            .map_err(|e| format!("query plan_blocks: {e}"))?;
        let mut blocks = Vec::new();
        for row in rows {
            let (id, session_id, position, name, planned_seconds, started_ms, ended_ms) =
                row.map_err(|e| format!("read plan_blocks: {e}"))?;
            let status = if ended_ms.is_some() {
                "done"
            } else if started_ms.is_some() {
                "active"
            } else {
                "pending"
            };
            blocks.push(PlanBlock {
                id,
                session_id,
                position,
                name,
                planned_seconds,
                started_ms,
                ended_ms,
                status: status.to_string(),
            });
        }
        Ok(blocks)
    }

    pub fn load_plan_session(
        &self,
        session_id: i64,
    ) -> Result<(PlanSession, Vec<PlanBlock>), String> {
        let session = self
            .conn
            .query_row(
                "SELECT id, name, started_ms, ended_ms, source_path
                 FROM plan_sessions WHERE id = ?1",
                [session_id],
                |row| {
                    Ok(PlanSession {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        started_ms: row.get(2)?,
                        ended_ms: row.get(3)?,
                        source_path: row.get(4)?,
                    })
                },
            )
            .map_err(|e| format!("load plan session: {e}"))?;
        let blocks = self.load_plan_blocks(session_id)?;
        Ok((session, blocks))
    }

    pub fn active_plan_session(
        &self,
    ) -> Result<Option<(PlanSession, Vec<PlanBlock>)>, String> {
        let id: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM plan_sessions WHERE ended_ms IS NULL
                 ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("active plan session: {e}"))?;
        match id {
            Some(id) => Ok(Some(self.load_plan_session(id)?)),
            None => Ok(None),
        }
    }

    pub fn plan_sessions_between(
        &self,
        from_ms: i64,
        to_ms: i64,
    ) -> Result<Vec<(PlanSession, Vec<PlanBlock>)>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id FROM plan_sessions
                 WHERE started_ms < ?2 AND (ended_ms IS NULL OR ended_ms > ?1)
                 ORDER BY started_ms, id",
            )
            .map_err(|e| format!("query plan_sessions: {e}"))?;
        let ids: Vec<i64> = stmt
            .query_map(params![from_ms, to_ms], |row| row.get(0))
            .map_err(|e| format!("query plan_sessions: {e}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("read plan_sessions: {e}"))?;
        let mut out = Vec::new();
        for id in ids {
            out.push(self.load_plan_session(id)?);
        }
        Ok(out)
    }

    pub fn plan_session_neighbors(
        &self,
        session: &PlanSession,
    ) -> Result<(Option<i64>, Option<i64>), String> {
        let prev: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM plan_sessions
                 WHERE started_ms < ?1 OR (started_ms = ?1 AND id < ?2)
                 ORDER BY started_ms DESC, id DESC LIMIT 1",
                params![session.started_ms, session.id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("previous plan session: {e}"))?;
        let next: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM plan_sessions
                 WHERE started_ms > ?1 OR (started_ms = ?1 AND id > ?2)
                 ORDER BY started_ms ASC, id ASC LIMIT 1",
                params![session.started_ms, session.id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("next plan session: {e}"))?;
        Ok((prev, next))
    }

    pub fn start_plan_session(
        &self,
        name: &str,
        blocks: &[(String, i64)],
        source_path: Option<&str>,
        now_ms: i64,
    ) -> Result<(PlanSession, Vec<PlanBlock>), String> {
        if blocks.is_empty() {
            return Err("the plan must contain at least one block".into());
        }
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("plan transaction: {e}"))?;
        let active: Option<i64> = tx
            .query_row(
                "SELECT id FROM plan_sessions WHERE ended_ms IS NULL LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("active plan session: {e}"))?;
        if active.is_some() {
            return Err(
                "a plan session is already active (use `focustime plan next` or `plan stop`)"
                    .into(),
            );
        }
        tx.execute(
            "INSERT INTO plan_sessions(name, started_ms, ended_ms, source_path)
             VALUES (?1, ?2, NULL, ?3)",
            params![name, now_ms, source_path],
        )
        .map_err(|e| format!("start plan session: {e}"))?;
        let session_id = tx.last_insert_rowid();
        for (index, (block_name, planned_seconds)) in blocks.iter().enumerate() {
            let active_start = if index == 0 { Some(now_ms) } else { None };
            tx.execute(
                "INSERT INTO plan_blocks\n                 (session_id, position, name, planned_seconds, started_ms)\n                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![session_id, index as i64, block_name, planned_seconds, active_start],
            )
            .map_err(|e| format!("start plan block: {e}"))?;
        }
        tx.commit().map_err(|e| format!("commit plan: {e}"))?;
        self.load_plan_session(session_id)
    }

    pub fn next_plan_block(
        &self,
        now_ms: i64,
    ) -> Result<Option<(PlanSession, Vec<PlanBlock>)>, String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("plan transaction: {e}"))?;
        let session_id: Option<i64> = tx
            .query_row(
                "SELECT id FROM plan_sessions WHERE ended_ms IS NULL
                 ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("active plan session: {e}"))?;
        let Some(session_id) = session_id else {
            return Ok(None);
        };
        tx.execute(
            "UPDATE plan_blocks SET ended_ms = ?1\n             WHERE session_id = ?2 AND started_ms IS NOT NULL AND ended_ms IS NULL",
            params![now_ms, session_id],
        )
        .map_err(|e| format!("finish active block: {e}"))?;
        let next_id: Option<i64> = tx
            .query_row(
                "SELECT id FROM plan_blocks\n                 WHERE session_id = ?1 AND started_ms IS NULL
                 ORDER BY position, id LIMIT 1",
                [session_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("next plan block: {e}"))?;
        if let Some(next_id) = next_id {
            tx.execute(
                "UPDATE plan_blocks SET started_ms = ?1 WHERE id = ?2",
                params![now_ms, next_id],
            )
            .map_err(|e| format!("start next block: {e}"))?;
        } else {
            tx.execute(
                "UPDATE plan_sessions SET ended_ms = ?1 WHERE id = ?2",
                params![now_ms, session_id],
            )
            .map_err(|e| format!("finish plan session: {e}"))?;
        }
        tx.commit().map_err(|e| format!("commit plan: {e}"))?;
        Ok(Some(self.load_plan_session(session_id)?))
    }

    pub fn stop_plan_session(&self, now_ms: i64) -> Result<bool, String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("plan transaction: {e}"))?;
        let session_id: Option<i64> = tx
            .query_row(
                "SELECT id FROM plan_sessions WHERE ended_ms IS NULL\n                 ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("active plan session: {e}"))?;
        let Some(session_id) = session_id else {
            return Ok(false);
        };
        tx.execute(
            "UPDATE plan_blocks SET ended_ms = ?1\n             WHERE session_id = ?2 AND started_ms IS NOT NULL AND ended_ms IS NULL",
            params![now_ms, session_id],
        )
        .map_err(|e| format!("finish active block: {e}"))?;
        tx.execute(
            "UPDATE plan_sessions SET ended_ms = ?1 WHERE id = ?2",
            params![now_ms, session_id],
        )
        .map_err(|e| format!("finish plan session: {e}"))?;
        tx.commit().map_err(|e| format!("commit plan: {e}"))?;
        Ok(true)
    }

    pub fn clear_events(&self) -> Result<(), String> {
        self.conn
            .execute_batch("DELETE FROM window_events; DELETE FROM afk_events;")
            .map_err(|e| format!("clear events: {e}"))
    }

    pub fn event_counts(&self) -> Result<(i64, i64), String> {
        let window: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM window_events", [], |r| r.get(0))
            .map_err(|e| format!("count window_events: {e}"))?;
        let afk: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM afk_events", [], |r| r.get(0))
            .map_err(|e| format!("count afk_events: {e}"))?;
        Ok((window, afk))
    }

    pub fn import_window_event(
        &self,
        start_ms: i64,
        end_ms: i64,
        app: &str,
        title: &str,
        dedupe: bool,
    ) -> Result<bool, String> {
        self.import_event("window_events", start_ms, end_ms, app, title, None, dedupe)
    }

    pub fn import_afk_event(
        &self,
        start_ms: i64,
        end_ms: i64,
        status: &str,
        dedupe: bool,
    ) -> Result<bool, String> {
        self.import_event("afk_events", start_ms, end_ms, "", "", Some(status), dedupe)
    }

    fn import_event(
        &self,
        table: &str,
        start_ms: i64,
        end_ms: i64,
        app: &str,
        title: &str,
        status: Option<&str>,
        dedupe: bool,
    ) -> Result<bool, String> {
        if end_ms <= start_ms {
            return Ok(false);
        }
        let exists_sql = if status.is_some() {
            "SELECT 1 FROM afk_events WHERE start_ms=?1 AND end_ms=?2 AND status=?3 LIMIT 1"
        } else {
            "SELECT 1 FROM window_events
             WHERE start_ms=?1 AND end_ms=?2 AND app=?3 AND title=?4 LIMIT 1"
        };
        if dedupe {
            let found: Option<i64> = if let Some(st) = status {
                self.conn
                    .query_row(exists_sql, params![start_ms, end_ms, st], |r| r.get(0))
                    .optional()
            } else {
                self.conn
                    .query_row(
                        exists_sql,
                        params![start_ms, end_ms, app, title],
                        |r| r.get(0),
                    )
                    .optional()
            }
            .map_err(|e| format!("dedupe {table}: {e}"))?;
            if found.is_some() {
                return Ok(false);
            }
        }
        match status {
            Some(st) => self.conn.execute(
                "INSERT INTO afk_events(start_ms, end_ms, status) VALUES (?1,?2,?3)",
                params![start_ms, end_ms, st],
            ),
            None => self.conn.execute(
                "INSERT INTO window_events(start_ms, end_ms, app, title)
                 VALUES (?1,?2,?3,?4)",
                params![start_ms, end_ms, app, title],
            ),
        }
        .map_err(|e| format!("insert {table}: {e}"))?;
        Ok(true)
    }

    fn insert_open(&self, payload: &IntervalPayload, now_ms: i64) -> Result<i64, String> {
        match payload {
            IntervalPayload::Window { app, title } => self.conn.execute(
                "INSERT INTO window_events(start_ms, end_ms, app, title)
                 VALUES (?1, ?1, ?2, ?3)",
                params![now_ms, app, title],
            ),
            IntervalPayload::Afk { status } => self.conn.execute(
                "INSERT INTO afk_events(start_ms, end_ms, status)
                 VALUES (?1, ?1, ?2)",
                params![now_ms, status],
            ),
        }
        .map_err(|e| format!("open interval: {e}"))?;
        Ok(self.conn.last_insert_rowid())
    }

    fn extend(&self, payload: &IntervalPayload, id: i64, end_ms: i64) -> Result<(), String> {
        let (table, sql) = match payload {
            IntervalPayload::Window { .. } => (
                "window_events",
                "UPDATE window_events SET end_ms = MAX(end_ms, ?1) WHERE id = ?2",
            ),
            IntervalPayload::Afk { .. } => (
                "afk_events",
                "UPDATE afk_events SET end_ms = MAX(end_ms, ?1) WHERE id = ?2",
            ),
        };
        self.conn
            .execute(sql, params![end_ms, id])
            .map_err(|e| format!("update {table}: {e}"))?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntervalPayload {
    Window { app: String, title: String },
    Afk { status: String },
}

/// Writes interval state to SQLite, extending the open row on heartbeats and
/// closing it on transitions. One writer per table/thread.
pub struct IntervalWriter {
    storage: Storage,
    payload: Option<IntervalPayload>,
    row_id: Option<i64>,
    last_flush_ms: i64,
    heartbeat_ms: i64,
}

impl IntervalWriter {
    pub fn new(storage: Storage, heartbeat_ms: i64) -> Self {
        Self {
            storage,
            payload: None,
            row_id: None,
            last_flush_ms: 0,
            heartbeat_ms: heartbeat_ms.max(1000),
        }
    }

    pub fn update(&mut self, now_ms: i64, payload: Option<IntervalPayload>) -> Result<(), String> {
        if self.payload == payload {
            if self.row_id.is_some() && now_ms - self.last_flush_ms >= self.heartbeat_ms {
                if let (Some(p), Some(id)) = (&self.payload, self.row_id) {
                    self.storage.extend(p, id, now_ms)?;
                }
                self.last_flush_ms = now_ms;
            }
            return Ok(());
        }
        if let (Some(p), Some(id)) = (&self.payload, self.row_id) {
            self.storage.extend(p, id, now_ms)?;
        }
        self.row_id = None;
        self.payload = payload;
        if let Some(p) = &self.payload {
            self.row_id = Some(self.storage.insert_open(p, now_ms)?);
        }
        self.last_flush_ms = now_ms;
        Ok(())
    }

    pub fn close(&mut self, now_ms: i64) -> Result<(), String> {
        if let (Some(p), Some(id)) = (&self.payload, self.row_id) {
            self.storage.extend(p, id, now_ms)?;
        }
        self.payload = None;
        self.row_id = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_path(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "focustime-test-{}-{tag}-{nanos}.db",
            std::process::id()
        ))
    }

    #[test]
    fn interval_writer_records_transitions_and_heartbeats() {
        let path = temp_path("writer");
        let storage = Storage::open(&path).unwrap();
        let mut writer = IntervalWriter::new(storage, 10_000);
        let win = |app: &str, title: &str| {
            Some(IntervalPayload::Window {
                app: app.into(),
                title: title.into(),
            })
        };
        writer.update(1_000, win("code", "main.rs")).unwrap();
        writer.update(2_000, win("code", "main.rs")).unwrap();
        writer.update(15_000, win("code", "main.rs")).unwrap();
        writer.update(20_000, win("firefox", "GitHub")).unwrap();
        writer.update(25_000, None).unwrap();
        writer.close(26_000).unwrap();

        let storage = Storage::open(&path).unwrap();
        let events = storage.window_events(0, 100_000).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].data.get("app").unwrap(), &json!("code"));
        assert_eq!(events[0].timestamp.timestamp_millis(), 1_000);
        assert_eq!(events[0].duration, 19.0);
        assert_eq!(events[1].data.get("app").unwrap(), &json!("firefox"));
        assert_eq!(events[1].timestamp.timestamp_millis(), 20_000);
        assert_eq!(events[1].duration, 5.0);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn afk_and_window_tables_are_independent_and_dedupe() {
        let path = temp_path("dedupe");
        let storage = Storage::open(&path).unwrap();
        let mut afk = IntervalWriter::new(Storage::open(&path).unwrap(), 20_000);
        afk.update(
            1_000,
            Some(IntervalPayload::Afk {
                status: "not-afk".into(),
            }),
        )
        .unwrap();
        afk.update(5_000, Some(IntervalPayload::Afk { status: "afk".into() }))
            .unwrap();
        afk.close(9_000).unwrap();

        assert!(storage
            .import_window_event(1_000, 2_000, "code", "a", true)
            .unwrap());
        assert!(!storage
            .import_window_event(1_000, 2_000, "code", "a", true)
            .unwrap());
        assert!(storage
            .import_afk_event(20_000, 25_000, "afk", true)
            .unwrap());
        assert!(!storage
            .import_afk_event(20_000, 25_000, "afk", true)
            .unwrap());
        assert_eq!(storage.window_events(0, 10_000).unwrap().len(), 1);
        assert_eq!(storage.afk_events(0, 30_000).unwrap().len(), 3);
        let _ = std::fs::remove_file(path);
    }
}
