use crate::aw::{AwClient, Event};
use crate::storage::Storage;
use chrono::{DateTime, Duration, Utc};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct MigrateOptions<'a> {
    pub from_db: Option<&'a Path>,
    pub server: &'a str,
    pub explicit_server: bool,
    pub config_path: &'a Path,
    pub host: &'a str,
    pub window_bucket: Option<&'a str>,
    pub afk_bucket: Option<&'a str>,
    pub replace: bool,
    pub no_categories: bool,
}

struct BucketInfo {
    name: String,
    kind: String,
    hostname: String,
}

struct Imported {
    source: String,
    window_events: Vec<Event>,
    afk_events: Vec<Event>,
    categories: Option<Value>,
}

fn pick_bucket(
    infos: &[BucketInfo],
    explicit: Option<&str>,
    kind: &str,
    host: &str,
) -> Result<String, String> {
    if let Some(name) = explicit {
        if infos.iter().any(|b| b.name == name) {
            return Ok(name.to_string());
        }
        return Err(format!("ActivityWatch bucket '{name}' was not found"));
    }
    let mut candidates: Vec<&BucketInfo> = infos.iter().filter(|b| b.kind == kind).collect();
    if candidates.is_empty() {
        return Err(format!(
            "no ActivityWatch bucket of type '{kind}' found \
             (use --window-bucket / --afk-bucket)"
        ));
    }
    let wanted = if kind == "currentwindow" {
        "aw-watcher-window"
    } else {
        "aw-watcher-afk"
    };
    candidates.sort_by_key(|b| {
        let host_rank = if b.hostname == host { 0 } else { 1 };
        let name_rank = if b.name.starts_with(wanted) { 0 } else { 1 };
        (host_rank, name_rank, b.name.clone())
    });
    Ok(candidates[0].name.clone())
}

fn extract_categories(settings: &Value) -> Option<Value> {
    let obj = settings.as_object()?;
    let mut out = Map::new();
    for key in ["category_sets", "active_set_ids", "classes"] {
        if let Some(value) = obj.get(key) {
            out.insert(key.to_string(), value.clone());
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(Value::Object(out))
    }
}

fn event(data: Map<String, Value>, start_ms: i64, end_ms: i64) -> Option<Event> {
    if end_ms <= start_ms {
        return None;
    }
    let ts = DateTime::<Utc>::from_timestamp_millis(start_ms)?;
    Some(Event {
        id: None,
        timestamp: ts,
        duration: (end_ms - start_ms) as f64 / 1000.0,
        data,
    })
}

fn parse_data(raw: &str) -> Map<String, Value> {
    serde_json::from_str::<Value>(raw)
        .ok()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn normalize_ns_time(value: i64) -> i64 {
    let magnitude = value.abs();
    if magnitude > 100_000_000_000_000_000 {
        value / 1_000_000
    } else if magnitude > 100_000_000_000_000 {
        value / 1_000
    } else if magnitude > 100_000_000_000 {
        value
    } else {
        value.saturating_mul(1_000)
    }
}

fn from_api(
    server: &str,
    host: &str,
    window_bucket: Option<&str>,
    afk_bucket: Option<&str>,
) -> Result<Imported, String> {
    let aw = AwClient::new(server);
    let buckets = aw.list_buckets()?;
    let infos: Vec<BucketInfo> = buckets
        .iter()
        .map(|(name, value)| BucketInfo {
            name: name.clone(),
            kind: value
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            hostname: value
                .get("hostname")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        })
        .collect();
    let win_name = pick_bucket(&infos, window_bucket, "currentwindow", host)?;
    let afk_name = pick_bucket(&infos, afk_bucket, "afkstatus", host)?;
    let start = DateTime::<Utc>::from_timestamp(0, 0).unwrap_or_else(Utc::now);
    let end = Utc::now() + Duration::days(1);
    let window_events = aw.get_events(&win_name, start, end)?;
    let afk_events = aw.get_events(&afk_name, start, end)?;
    let categories = aw.get_settings().ok().and_then(|s| extract_categories(&s));
    Ok(Imported {
        source: format!("ActivityWatch server ({win_name}, {afk_name})"),
        window_events,
        afk_events,
        categories,
    })
}

fn rust_db_events(
    conn: &Connection,
    bucket: &str,
) -> Result<Vec<Event>, String> {
    let rowid: i64 = conn
        .query_row(
            "SELECT id FROM buckets WHERE name = ?1",
            [bucket],
            |row| row.get(0),
        )
        .map_err(|e| format!("bucket {bucket}: {e}"))?;
    let mut stmt = conn
        .prepare(
            "SELECT starttime, endtime, data FROM events
             WHERE bucketrow = ?1 ORDER BY starttime",
        )
        .map_err(|e| format!("events query: {e}"))?;
    let rows = stmt
        .query_map([rowid], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| format!("events query: {e}"))?;
    let mut out = Vec::new();
    for row in rows {
        let (start, end, data) = row.map_err(|e| format!("events row: {e}"))?;
        if let Some(ev) = event(
            parse_data(&data),
            normalize_ns_time(start),
            normalize_ns_time(end),
        ) {
            out.push(ev);
        }
    }
    Ok(out)
}

fn rust_db_categories(conn: &Connection) -> Option<Value> {
    let mut stmt = conn
        .prepare("SELECT key, value FROM key_value WHERE key LIKE 'settings.%'")
        .ok()?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .ok()?;
    let mut settings = Map::new();
    for row in rows.flatten() {
        let (key, value) = row;
        let Some(name) = key.strip_prefix("settings.") else {
            continue;
        };
        if let Ok(parsed) = serde_json::from_str::<Value>(&value) {
            settings.insert(name.to_string(), parsed);
        }
    }
    extract_categories(&Value::Object(settings))
}

fn from_rust_db(
    path: &Path,
    host: &str,
    window_bucket: Option<&str>,
    afk_bucket: Option<&str>,
) -> Result<Imported, String> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let mut stmt = conn
        .prepare("SELECT name, type, hostname FROM buckets ORDER BY name")
        .map_err(|e| format!("buckets query: {e}"))?;
    let infos: Vec<BucketInfo> = stmt
        .query_map([], |row| {
            Ok(BucketInfo {
                name: row.get(0)?,
                kind: row.get(1)?,
                hostname: row.get(2)?,
            })
        })
        .map_err(|e| format!("buckets query: {e}"))?
        .flatten()
        .collect();
    let win_name = pick_bucket(&infos, window_bucket, "currentwindow", host)?;
    let afk_name = pick_bucket(&infos, afk_bucket, "afkstatus", host)?;
    Ok(Imported {
        source: format!(
            "ActivityWatch DB {} ({win_name}, {afk_name})",
            path.display()
        ),
        window_events: rust_db_events(&conn, &win_name)?,
        afk_events: rust_db_events(&conn, &afk_name)?,
        categories: rust_db_categories(&conn),
    })
}

fn parse_python_timestamp(raw: &str) -> Option<DateTime<Utc>> {
    if let Ok(dt) = DateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S%.f%:z") {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(&raw.replacen(' ', "T", 1)) {
        return Some(dt.with_timezone(&Utc));
    }
    None
}

fn python_db_events(conn: &Connection, bucket: &str) -> Result<Vec<Event>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT e.timestamp, e.duration, e.datastr
             FROM eventmodel e JOIN bucketmodel b ON b.key = e.bucket_id
             WHERE b.id = ?1 ORDER BY e.timestamp",
        )
        .map_err(|e| format!("events query: {e}"))?;
    let rows = stmt
        .query_map([bucket], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, f64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| format!("events query: {e}"))?;
    let mut out = Vec::new();
    for row in rows {
        let (ts_raw, duration, data) = row.map_err(|e| format!("events row: {e}"))?;
        let Some(ts) = parse_python_timestamp(&ts_raw) else {
            continue;
        };
        let start_ms = ts.timestamp_millis();
        let dur_ms = (duration * 1000.0).round().max(0.0) as i64;
        if let Some(ev) = event(parse_data(&data), start_ms, start_ms + dur_ms) {
            out.push(ev);
        }
    }
    Ok(out)
}

fn from_python_db(
    path: &Path,
    host: &str,
    window_bucket: Option<&str>,
    afk_bucket: Option<&str>,
) -> Result<Imported, String> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let mut stmt = conn
        .prepare("SELECT id, type, hostname FROM bucketmodel ORDER BY id")
        .map_err(|e| format!("buckets query: {e}"))?;
    let infos: Vec<BucketInfo> = stmt
        .query_map([], |row| {
            Ok(BucketInfo {
                name: row.get(0)?,
                kind: row.get(1)?,
                hostname: row.get(2)?,
            })
        })
        .map_err(|e| format!("buckets query: {e}"))?
        .flatten()
        .collect();
    let win_name = pick_bucket(&infos, window_bucket, "currentwindow", host)?;
    let afk_name = pick_bucket(&infos, afk_bucket, "afkstatus", host)?;
    Ok(Imported {
        source: format!(
            "ActivityWatch Python DB {} ({win_name}, {afk_name})",
            path.display()
        ),
        window_events: python_db_events(&conn, &win_name)?,
        afk_events: python_db_events(&conn, &afk_name)?,
        categories: None,
    })
}

fn from_db(
    path: &Path,
    host: &str,
    window_bucket: Option<&str>,
    afk_bucket: Option<&str>,
) -> Result<Imported, String> {
    if !path.exists() {
        return Err(format!("database not found: {}", path.display()));
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let table_exists = |name: &str| -> bool {
        conn.query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1",
            [name],
            |_| Ok(()),
        )
        .is_ok()
    };
    if table_exists("buckets") && table_exists("events") {
        return from_rust_db(path, host, window_bucket, afk_bucket);
    }
    if table_exists("bucketmodel") && table_exists("eventmodel") {
        return from_python_db(path, host, window_bucket, afk_bucket);
    }
    Err(format!(
        "{} is not a recognized ActivityWatch database",
        path.display()
    ))
}

pub fn activitywatch_db_candidates() -> Vec<PathBuf> {
    let base = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".local").join("share"))
        });
    let Some(base) = base else {
        return Vec::new();
    };
    vec![
        base.join("activitywatch")
            .join("aw-server-rust")
            .join("sqlite.db"),
        base.join("activitywatch")
            .join("aw-server")
            .join("peewee-sqlite.v2.db"),
    ]
}

fn json_to_toml(value: &Value) -> Result<toml::Value, String> {
    match value {
        Value::Null => Err("null values are not supported in TOML".into()),
        Value::Bool(b) => Ok(toml::Value::Boolean(*b)),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(toml::Value::Integer(i))
            } else {
                Ok(toml::Value::Float(
                    n.as_f64().ok_or("invalid number in categories")?,
                ))
            }
        }
        Value::String(s) => Ok(toml::Value::String(s.clone())),
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(json_to_toml(item)?);
            }
            Ok(toml::Value::Array(out))
        }
        Value::Object(obj) => {
            let mut table = toml::Table::new();
            for (key, item) in obj {
                table.insert(key.clone(), json_to_toml(item)?);
            }
            Ok(toml::Value::Table(table))
        }
    }
}

fn write_categories_to_config(
    path: &Path,
    categories: &Value,
) -> Result<bool, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let parsed: toml::Table = if text.trim().is_empty() {
        toml::Table::new()
    } else {
        toml::from_str(&text).map_err(|e| format!("invalid config {}: {e}", path.display()))?
    };
    if parsed.contains_key("categories") {
        return Ok(false);
    }
    let mut wrapper = toml::Table::new();
    wrapper.insert("categories".into(), json_to_toml(categories)?);
    let snippet = toml::to_string_pretty(&wrapper)
        .map_err(|e| format!("cannot serialize categories: {e}"))?;
    let mut out = text;
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(&snippet);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
    }
    std::fs::write(path, out)
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(true)
}

fn import_into_storage(
    storage: &Storage,
    imported: &Imported,
    replace: bool,
) -> Result<(usize, usize), String> {
    if replace {
        storage.clear_events()?;
    }
    let mut windows = 0usize;
    for ev in &imported.window_events {
        let start = ev.timestamp.timestamp_millis();
        let end = start + (ev.duration * 1000.0).round().max(0.0) as i64;
        let app = ev.data.get("app").and_then(Value::as_str).unwrap_or("");
        let title = ev.data.get("title").and_then(Value::as_str).unwrap_or("");
        if app.trim().is_empty() && title.trim().is_empty() {
            continue;
        }
        if storage.import_window_event(start, end, app, title, true)? {
            windows += 1;
        }
    }
    let mut afks = 0usize;
    for ev in &imported.afk_events {
        let start = ev.timestamp.timestamp_millis();
        let end = start + (ev.duration * 1000.0).round().max(0.0) as i64;
        let status = ev.data.get("status").and_then(Value::as_str).unwrap_or("");
        if status != "afk" && status != "not-afk" {
            continue;
        }
        if storage.import_afk_event(start, end, status, true)? {
            afks += 1;
        }
    }
    Ok((windows, afks))
}

pub fn run(opts: &MigrateOptions) -> Result<String, String> {
    let imported = if let Some(db_path) = opts.from_db {
        from_db(db_path, opts.host, opts.window_bucket, opts.afk_bucket)?
    } else if opts.explicit_server {
        from_api(opts.server, opts.host, opts.window_bucket, opts.afk_bucket)?
    } else {
        match from_api(opts.server, opts.host, opts.window_bucket, opts.afk_bucket) {
            Ok(imported) => imported,
            Err(api_err) => {
                let mut found = None;
                for candidate in activitywatch_db_candidates() {
                    if candidate.exists() {
                        match from_db(
                            &candidate,
                            opts.host,
                            opts.window_bucket,
                            opts.afk_bucket,
                        ) {
                            Ok(imported) => {
                                found = Some(imported);
                                break;
                            }
                            Err(_) => continue,
                        }
                    }
                }
                match found {
                    Some(imported) => imported,
                    None => {
                        return Err(format!(
                            "could not read ActivityWatch data: {api_err}\n\
                             pass --from-db /path/to/activitywatch.db"
                        ))
                    }
                }
            }
        }
    };

    let db_path = crate::storage::default_db_path();
    let storage = Storage::open(&db_path)?;
    let (windows, afks) = import_into_storage(&storage, &imported, opts.replace)?;
    let mut lines = vec![
        format!("source: {}", imported.source),
        format!("database: {}", db_path.display()),
        format!("imported window events: {windows}"),
        format!("imported afk events: {afks}"),
    ];
    if !opts.no_categories {
        match &imported.categories {
            Some(categories) => {
                if write_categories_to_config(opts.config_path, categories)? {
                    lines.push(format!(
                        "imported categories into {}",
                        opts.config_path.display()
                    ));
                } else {
                    lines.push(format!(
                        "categories already defined in {}; kept as is",
                        opts.config_path.display()
                    ));
                }
            }
            None => lines.push("no category settings found to import".into()),
        }
    }
    let (total_windows, total_afks) = storage.event_counts()?;
    lines.push(format!(
        "database now has {total_windows} window events and {total_afks} afk events"
    ));
    Ok(lines.join("\n"))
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
            "focustime-migrate-{}-{tag}-{nanos}.db",
            std::process::id()
        ))
    }

    #[test]
    fn migrates_from_activitywatch_rust_database_with_categories() {
        let source = temp_path("source");
        {
            let conn = Connection::open(&source).unwrap();
            conn.execute_batch(
                "CREATE TABLE buckets (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT UNIQUE NOT NULL,
                    type TEXT NOT NULL,
                    client TEXT NOT NULL,
                    hostname TEXT NOT NULL,
                    created TEXT NOT NULL
                );
                CREATE TABLE events (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    bucketrow INTEGER NOT NULL,
                    starttime INTEGER NOT NULL,
                    endtime INTEGER NOT NULL,
                    data TEXT NOT NULL
                );
                CREATE TABLE key_value (
                    key TEXT PRIMARY KEY,
                    value TEXT,
                    last_modified NUMBER NOT NULL
                );
                INSERT INTO buckets(id, name, type, client, hostname, created)
                VALUES (1, 'aw-watcher-window_host', 'currentwindow',
                        'aw-watcher-window', 'host', '');
                INSERT INTO buckets(id, name, type, client, hostname, created)
                VALUES (2, 'aw-watcher-afk_host', 'afkstatus',
                        'aw-watcher-afk', 'host', '');
                ",
            )
            .unwrap();
            let win_start: i64 = 1_700_000_000_000 * 1_000_000;
            let win_end: i64 = 1_700_000_010_000 * 1_000_000;
            conn.execute(
                "INSERT INTO events(bucketrow, starttime, endtime, data)
                 VALUES (1, ?1, ?2, ?3)",
                rusqlite::params![
                    win_start,
                    win_end,
                    json!({"app": "code", "title": "main.rs"}).to_string()
                ],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO events(bucketrow, starttime, endtime, data)
                 VALUES (2, ?1, ?2, ?3)",
                rusqlite::params![
                    win_start,
                    win_end,
                    json!({"status": "not-afk"}).to_string()
                ],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO key_value(key, value, last_modified) VALUES (?1, ?2, 0)",
                rusqlite::params![
                    "settings.category_sets",
                    json!([{"id": "main", "categories": [
                        {"name": ["Code"], "rule": {"type": "regex", "regex": "code"},
                         "data": {"color": "#7aa2f7"}}
                    ]}])
                    .to_string()
                ],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO key_value(key, value, last_modified) VALUES (?1, ?2, 0)",
                rusqlite::params!["settings.active_set_ids", json!(["main"]).to_string()],
            )
            .unwrap();
        }

        let imported = from_db(&source, "host", None, None).unwrap();
        assert_eq!(imported.window_events.len(), 1);
        assert_eq!(imported.afk_events.len(), 1);
        assert_eq!(
            imported.window_events[0].timestamp.timestamp_millis(),
            1_700_000_000_000
        );
        assert_eq!(imported.window_events[0].duration, 10.0);
        assert!(imported.categories.is_some());

        let target = temp_path("target");
        let storage = Storage::open(&target).unwrap();
        let (w, a) = import_into_storage(&storage, &imported, false).unwrap();
        assert_eq!((w, a), (1, 1));
        // Re-import is idempotent.
        let (w, a) = import_into_storage(&storage, &imported, false).unwrap();
        assert_eq!((w, a), (0, 0));
        assert_eq!(storage.window_events(0, i64::MAX).unwrap().len(), 1);

        let config_path = temp_path("config.toml");
        let wrote =
            write_categories_to_config(&config_path, imported.categories.as_ref().unwrap())
                .unwrap();
        assert!(wrote);
        let cfg = crate::config::Config::load(&config_path).unwrap();
        assert!(cfg.categories_configured);
        let idx = cfg.categories.classify("code", "main.rs");
        assert_eq!(cfg.categories.info(idx).0, "Code");
        // A second write keeps the existing [categories].
        let wrote = write_categories_to_config(
            &config_path,
            &json!({"classes": []}),
        )
        .unwrap();
        assert!(!wrote);

        let _ = std::fs::remove_file(source);
        let _ = std::fs::remove_file(target);
        let _ = std::fs::remove_file(config_path);
    }
}
