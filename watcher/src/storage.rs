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
    source_path TEXT,
    occurrence_id INTEGER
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
CREATE TABLE IF NOT EXISTS plan_schedules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    sequence_path TEXT NOT NULL,
    name TEXT NOT NULL,
    time_minutes INTEGER NOT NULL,
    start_date TEXT NOT NULL,
    end_date TEXT NOT NULL,
    every_days INTEGER NOT NULL DEFAULT 1,
    weekdays_mask INTEGER NOT NULL DEFAULT 0,
    enabled INTEGER NOT NULL DEFAULT 1,
    created_ms INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS plan_occurrences (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    schedule_id INTEGER,
    sequence_path TEXT NOT NULL,
    name TEXT NOT NULL,
    scheduled_start_ms INTEGER NOT NULL,
    planned_seconds INTEGER NOT NULL,
    status TEXT NOT NULL DEFAULT 'scheduled',
    notified_at_ms INTEGER,
    session_id INTEGER,
    UNIQUE(schedule_id, scheduled_start_ms)
);
CREATE INDEX IF NOT EXISTS plan_occurrences_time_idx
    ON plan_occurrences(scheduled_start_ms);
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
pub struct PlanSchedule {
    pub id: i64,
    pub sequence_path: String,
    pub name: String,
    pub time_minutes: i64,
    pub start_date: String,
    pub end_date: String,
    pub every_days: i64,
    pub weekdays_mask: i64,
    pub enabled: bool,
    pub created_ms: i64,
}

#[derive(Debug, Clone)]
pub struct PlanOccurrence {
    pub id: i64,
    pub schedule_id: Option<i64>,
    pub sequence_path: String,
    pub name: String,
    pub scheduled_start_ms: i64,
    pub planned_seconds: i64,
    pub status: String,
    pub notified_at_ms: Option<i64>,
    pub session_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct PlanSession {
    pub id: i64,
    pub name: String,
    pub started_ms: i64,
    pub ended_ms: Option<i64>,
    pub source_path: Option<String>,
    pub occurrence_id: Option<i64>,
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
        let has_occurrence_col: bool = {
            let mut stmt = conn
                .prepare("PRAGMA table_info(plan_sessions)")
                .map_err(|e| format!("inspect plan_sessions: {e}"))?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(1))
                .map_err(|e| format!("inspect plan_sessions: {e}"))?;
            let mut found = false;
            for name in rows {
                if name.map_err(|e| format!("inspect plan_sessions: {e}"))? == "occurrence_id" {
                    found = true;
                }
            }
            found
        };
        if !has_occurrence_col {
            conn.execute_batch("ALTER TABLE plan_sessions ADD COLUMN occurrence_id INTEGER")
                .map_err(|e| format!("migrate plan_sessions: {e}"))?;
        }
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
                "SELECT id, name, started_ms, ended_ms, source_path, occurrence_id
                 FROM plan_sessions WHERE id = ?1",
                [session_id],
                |row| {
                    Ok(PlanSession {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        started_ms: row.get(2)?,
                        ended_ms: row.get(3)?,
                        source_path: row.get(4)?,
                        occurrence_id: row.get(5)?,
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

    pub fn start_plan_session(
        &self,
        name: &str,
        blocks: &[(String, i64)],
        source_path: Option<&str>,
        now_ms: i64,
    ) -> Result<(PlanSession, Vec<PlanBlock>), String> {
        self.start_plan_session_with_occurrence(name, blocks, source_path, now_ms, None)
    }

    pub fn start_plan_session_with_occurrence(
        &self,
        name: &str,
        blocks: &[(String, i64)],
        source_path: Option<&str>,
        now_ms: i64,
        occurrence_id: Option<i64>,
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
            "INSERT INTO plan_sessions(name, started_ms, ended_ms, source_path, occurrence_id)
             VALUES (?1, ?2, NULL, ?3, ?4)",
            params![name, now_ms, source_path, occurrence_id],
        )
        .map_err(|e| format!("start plan session: {e}"))?;
        let session_id = tx.last_insert_rowid();
        if let Some(occ_id) = occurrence_id {
            let updated = tx
                .execute(
                    "UPDATE plan_occurrences SET status = 'started', session_id = ?1
                     WHERE id = ?2 AND status = 'scheduled'",
                    params![session_id, occ_id],
                )
                .map_err(|e| format!("start scheduled plan: {e}"))?;
            if updated == 0 {
                return Err("scheduled plan is no longer pending".into());
            }
        }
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
            tx.execute(
                "UPDATE plan_occurrences SET status = 'completed' WHERE session_id = ?1",
                [session_id],
            )
            .map_err(|e| format!("complete scheduled plan: {e}"))?;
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
        tx.execute(
            "UPDATE plan_occurrences SET status = 'completed' WHERE session_id = ?1",
            [session_id],
        )
        .map_err(|e| format!("complete scheduled plan: {e}"))?;
        tx.commit().map_err(|e| format!("commit plan: {e}"))?;
        Ok(true)
    }

    pub fn insert_plan_schedule(
        &self,
        sequence_path: &str,
        name: &str,
        time_minutes: i64,
        start_date: &str,
        end_date: &str,
        every_days: i64,
        weekdays_mask: i64,
        created_ms: i64,
        occurrences: &[(i64, i64)],
    ) -> Result<PlanSchedule, String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("schedule transaction: {e}"))?;
        tx.execute(
            "INSERT INTO plan_schedules
             (sequence_path, name, time_minutes, start_date, end_date,
              every_days, weekdays_mask, enabled, created_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8)",
            params![
                sequence_path,
                name,
                time_minutes,
                start_date,
                end_date,
                every_days,
                weekdays_mask,
                created_ms
            ],
        )
        .map_err(|e| format!("insert schedule: {e}"))?;
        let schedule_id = tx.last_insert_rowid();
        for (start_ms, planned_seconds) in occurrences {
            tx.execute(
                "INSERT INTO plan_occurrences
                 (schedule_id, sequence_path, name, scheduled_start_ms,
                  planned_seconds, status)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'scheduled')",
                params![schedule_id, sequence_path, name, start_ms, planned_seconds],
            )
            .map_err(|e| format!("insert occurrence: {e}"))?;
        }
        tx.commit()
            .map_err(|e| format!("commit schedule: {e}"))?;
        Ok(PlanSchedule {
            id: schedule_id,
            sequence_path: sequence_path.to_string(),
            name: name.to_string(),
            time_minutes,
            start_date: start_date.to_string(),
            end_date: end_date.to_string(),
            every_days,
            weekdays_mask,
            enabled: true,
            created_ms,
        })
    }

    pub fn list_plan_schedules(&self) -> Result<Vec<PlanSchedule>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, sequence_path, name, time_minutes, start_date,
                        end_date, every_days, weekdays_mask, enabled, created_ms
                 FROM plan_schedules ORDER BY start_date, time_minutes, id",
            )
            .map_err(|e| format!("query schedules: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(PlanSchedule {
                    id: row.get(0)?,
                    sequence_path: row.get(1)?,
                    name: row.get(2)?,
                    time_minutes: row.get(3)?,
                    start_date: row.get(4)?,
                    end_date: row.get(5)?,
                    every_days: row.get(6)?,
                    weekdays_mask: row.get(7)?,
                    enabled: row.get::<_, i64>(8)? != 0,
                    created_ms: row.get(9)?,
                })
            })
            .map_err(|e| format!("query schedules: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("read schedules: {e}"))?);
        }
        Ok(out)
    }

    pub fn load_plan_schedule(&self, id: i64) -> Result<Option<PlanSchedule>, String> {
        self.conn
            .query_row(
                "SELECT id, sequence_path, name, time_minutes, start_date,
                        end_date, every_days, weekdays_mask, enabled, created_ms
                 FROM plan_schedules WHERE id = ?1",
                [id],
                |row| {
                    Ok(PlanSchedule {
                        id: row.get(0)?,
                        sequence_path: row.get(1)?,
                        name: row.get(2)?,
                        time_minutes: row.get(3)?,
                        start_date: row.get(4)?,
                        end_date: row.get(5)?,
                        every_days: row.get(6)?,
                        weekdays_mask: row.get(7)?,
                        enabled: row.get::<_, i64>(8)? != 0,
                        created_ms: row.get(9)?,
                    })
                },
            )
            .optional()
            .map_err(|e| format!("load schedule: {e}"))
    }

    pub fn update_plan_schedule(
        &self,
        id: i64,
        sequence_path: &str,
        name: &str,
        time_minutes: i64,
        start_date: &str,
        end_date: &str,
        every_days: i64,
        weekdays_mask: i64,
        occurrences: &[(i64, i64)],
    ) -> Result<Option<(PlanSchedule, usize)>, String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("schedule transaction: {e}"))?;
        let existing: Option<(bool, i64)> = tx
            .query_row(
                "SELECT enabled, created_ms FROM plan_schedules WHERE id = ?1",
                [id],
                |row| Ok((row.get::<_, i64>(0)? != 0, row.get(1)?)),
            )
            .optional()
            .map_err(|e| format!("find schedule: {e}"))?;
        let Some((enabled, created_ms)) = existing else {
            return Ok(None);
        };
        tx.execute(
            "UPDATE plan_schedules
             SET sequence_path = ?1, name = ?2, time_minutes = ?3,
                 start_date = ?4, end_date = ?5, every_days = ?6,
                 weekdays_mask = ?7
             WHERE id = ?8",
            params![
                sequence_path,
                name,
                time_minutes,
                start_date,
                end_date,
                every_days,
                weekdays_mask,
                id
            ],
        )
        .map_err(|e| format!("update schedule: {e}"))?;
        let removed = tx
            .execute(
                "DELETE FROM plan_occurrences
                 WHERE schedule_id = ?1 AND status IN ('scheduled', 'notified')",
                [id],
            )
            .map_err(|e| format!("delete pending occurrences: {e}"))?;
        for (start_ms, planned_seconds) in occurrences {
            tx.execute(
                "INSERT INTO plan_occurrences
                 (schedule_id, sequence_path, name, scheduled_start_ms,
                  planned_seconds, status)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'scheduled')",
                params![id, sequence_path, name, start_ms, planned_seconds],
            )
            .map_err(|e| format!("insert occurrence: {e}"))?;
        }
        tx.commit()
            .map_err(|e| format!("commit schedule: {e}"))?;
        Ok(Some((
            PlanSchedule {
                id,
                sequence_path: sequence_path.to_string(),
                name: name.to_string(),
                time_minutes,
                start_date: start_date.to_string(),
                end_date: end_date.to_string(),
                every_days,
                weekdays_mask,
                enabled,
                created_ms,
            },
            removed,
        )))
    }

    pub fn remove_plan_schedule(&self, id: i64) -> Result<bool, String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| format!("schedule transaction: {e}"))?;
        let exists: Option<i64> = tx
            .query_row(
                "SELECT id FROM plan_schedules WHERE id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("find schedule: {e}"))?;
        if exists.is_none() {
            return Ok(false);
        }
        tx.execute(
            "DELETE FROM plan_occurrences
             WHERE schedule_id = ?1 AND status IN ('scheduled', 'missed', 'notified')",
            [id],
        )
        .map_err(|e| format!("delete schedule occurrences: {e}"))?;
        tx.execute(
            "UPDATE plan_occurrences SET schedule_id = NULL WHERE schedule_id = ?1",
            [id],
        )
        .map_err(|e| format!("detach schedule occurrences: {e}"))?;
        tx.execute("DELETE FROM plan_schedules WHERE id = ?1", [id])
            .map_err(|e| format!("delete schedule: {e}"))?;
        tx.commit()
            .map_err(|e| format!("commit schedule removal: {e}"))?;
        Ok(true)
    }

    pub fn plan_occurrence_spans_for_edit(
        &self,
        schedule_id: i64,
    ) -> Result<Vec<(i64, String, i64, i64)>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, name, scheduled_start_ms, planned_seconds
                 FROM plan_occurrences
                 WHERE status = 'started'
                    OR (status IN ('scheduled', 'notified')
                        AND (schedule_id IS NULL OR schedule_id != ?1))
                 ORDER BY scheduled_start_ms, id",
            )
            .map_err(|e| format!("query occurrences: {e}"))?;
        let rows = stmt
            .query_map([schedule_id], |row| {
                let planned = row.get::<_, i64>(3)?;
                let start = row.get::<_, i64>(2)?;
                Ok((row.get(0)?, row.get(1)?, start, start + planned * 1000))
            })
            .map_err(|e| format!("query occurrences: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("read occurrences: {e}"))?);
        }
        Ok(out)
    }

    pub fn plan_occurrence_spans(&self) -> Result<Vec<(i64, String, i64, i64)>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, name, scheduled_start_ms, planned_seconds
                 FROM plan_occurrences
                 WHERE status IN ('scheduled', 'started', 'notified')
                 ORDER BY scheduled_start_ms, id",
            )
            .map_err(|e| format!("query occurrences: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                let planned = row.get::<_, i64>(3)?;
                let start = row.get::<_, i64>(2)?;
                Ok((row.get(0)?, row.get(1)?, start, start + planned * 1000))
            })
            .map_err(|e| format!("query occurrences: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("read occurrences: {e}"))?);
        }
        Ok(out)
    }

    pub fn occurrences_between(
        &self,
        from_ms: i64,
        to_ms: i64,
    ) -> Result<Vec<PlanOccurrence>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, schedule_id, sequence_path, name, scheduled_start_ms,
                        planned_seconds, status, notified_at_ms, session_id
                 FROM plan_occurrences
                 WHERE status = 'scheduled'
                   AND scheduled_start_ms >= ?1 AND scheduled_start_ms < ?2
                 ORDER BY scheduled_start_ms, id",
            )
            .map_err(|e| format!("query occurrences: {e}"))?;
        let rows = stmt
            .query_map(params![from_ms, to_ms], |row| {
                Ok(PlanOccurrence {
                    id: row.get(0)?,
                    schedule_id: row.get(1)?,
                    sequence_path: row.get(2)?,
                    name: row.get(3)?,
                    scheduled_start_ms: row.get(4)?,
                    planned_seconds: row.get(5)?,
                    status: row.get(6)?,
                    notified_at_ms: row.get(7)?,
                    session_id: row.get(8)?,
                })
            })
            .map_err(|e| format!("query occurrences: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("read occurrences: {e}"))?);
        }
        Ok(out)
    }

    pub fn load_plan_occurrence(&self, id: i64) -> Result<Option<PlanOccurrence>, String> {
        self.conn
            .query_row(
                "SELECT id, schedule_id, sequence_path, name, scheduled_start_ms,
                        planned_seconds, status, notified_at_ms, session_id
                 FROM plan_occurrences WHERE id = ?1",
                [id],
                |row| {
                    Ok(PlanOccurrence {
                        id: row.get(0)?,
                        schedule_id: row.get(1)?,
                        sequence_path: row.get(2)?,
                        name: row.get(3)?,
                        scheduled_start_ms: row.get(4)?,
                        planned_seconds: row.get(5)?,
                        status: row.get(6)?,
                        notified_at_ms: row.get(7)?,
                        session_id: row.get(8)?,
                    })
                },
            )
            .optional()
            .map_err(|e| format!("load occurrence: {e}"))
    }

    pub fn mark_missed_occurrences(&self, before_ms: i64) -> Result<usize, String> {
        self.conn
            .execute(
                "UPDATE plan_occurrences SET status = 'missed'
                 WHERE status = 'scheduled' AND scheduled_start_ms < ?1",
                [before_ms],
            )
            .map_err(|e| format!("mark missed occurrences: {e}"))
    }

    pub fn due_schedule_occurrences(
        &self,
        until_ms: i64,
    ) -> Result<Vec<PlanOccurrence>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, schedule_id, sequence_path, name, scheduled_start_ms,
                        planned_seconds, status, notified_at_ms, session_id
                 FROM plan_occurrences
                 WHERE status = 'scheduled' AND notified_at_ms IS NULL
                   AND scheduled_start_ms <= ?1
                 ORDER BY scheduled_start_ms, id LIMIT 8",
            )
            .map_err(|e| format!("query due occurrences: {e}"))?;
        let rows = stmt
            .query_map([until_ms], |row| {
                Ok(PlanOccurrence {
                    id: row.get(0)?,
                    schedule_id: row.get(1)?,
                    sequence_path: row.get(2)?,
                    name: row.get(3)?,
                    scheduled_start_ms: row.get(4)?,
                    planned_seconds: row.get(5)?,
                    status: row.get(6)?,
                    notified_at_ms: row.get(7)?,
                    session_id: row.get(8)?,
                })
            })
            .map_err(|e| format!("query due occurrences: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("read due occurrences: {e}"))?);
        }
        Ok(out)
    }

    pub fn mark_occurrence_notified(&self, id: i64, now_ms: i64) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE plan_occurrences SET notified_at_ms = ?1 WHERE id = ?2",
                params![now_ms, id],
            )
            .map_err(|e| format!("mark occurrence notified: {e}"))?;
        Ok(())
    }

    pub fn plan_nav_neighbor(
        &self,
        time_ms: i64,
        kind: &str,
        id: i64,
        direction: i64,
    ) -> Result<Option<String>, String> {
        let sql = if direction > 0 {
            "SELECT kind, id FROM (
                SELECT 'o' AS kind, id, scheduled_start_ms AS t
                  FROM plan_occurrences WHERE status = 'scheduled'
                UNION ALL
                SELECT 's' AS kind, id, started_ms AS t FROM plan_sessions
             ) WHERE (t > ?1 OR (t = ?1 AND (kind > ?2 OR (kind = ?2 AND id > ?3))))
             ORDER BY t ASC, kind ASC, id ASC LIMIT 1"
        } else {
            "SELECT kind, id FROM (
                SELECT 'o' AS kind, id, scheduled_start_ms AS t
                  FROM plan_occurrences WHERE status = 'scheduled'
                UNION ALL
                SELECT 's' AS kind, id, started_ms AS t FROM plan_sessions
             ) WHERE (t < ?1 OR (t = ?1 AND (kind < ?2 OR (kind = ?2 AND id < ?3))))
             ORDER BY t DESC, kind DESC, id DESC LIMIT 1"
        };
        let found: Option<(String, i64)> = self
            .conn
            .query_row(sql, params![time_ms, kind, id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()
            .map_err(|e| format!("plan neighbor: {e}"))?;
        Ok(found.map(|(k, value)| format!("{k}:{value}")))
    }

    pub fn plan_session_start_times(&self) -> Result<Vec<i64>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT started_ms FROM plan_sessions ORDER BY started_ms ASC")
            .map_err(|e| format!("query plan start times: {e}"))?;
        let rows = stmt
            .query_map([], |row| row.get::<_, i64>(0))
            .map_err(|e| format!("query plan start times: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("read plan start times: {e}"))?);
        }
        Ok(out)
    }

    pub fn most_used_sequence(&self) -> Result<Option<(String, i64)>, String> {
        self.conn
            .query_row(
                "SELECT name, COUNT(*) AS cnt, MAX(started_ms) AS latest
                 FROM plan_sessions
                 GROUP BY COALESCE(source_path, name)
                 ORDER BY cnt DESC, latest DESC LIMIT 1",
                [],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()
            .map_err(|e| format!("query most used sequence: {e}"))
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
