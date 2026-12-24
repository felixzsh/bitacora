use crate::categories::Categories;
use crate::config::Config;
use crate::report;
use crate::storage::Storage;
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

pub const SCHEMA_VERSION: u32 = 1;

pub fn ensure_categories(cfg: &mut Config) -> Result<(), String> {
    if !cfg.categories_configured {
        cfg.categories = Categories::from_settings(&serde_json::json!({}))?;
    }
    Ok(())
}

fn local_ms(naive: NaiveDateTime) -> Result<i64, String> {
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|dt| dt.timestamp_millis())
        .ok_or_else(|| "invalid local time".to_string())
}

pub fn parse_bound(raw: &str) -> Result<i64, String> {
    let text = raw.trim();
    if text.is_empty() {
        return Err("empty time value".into());
    }
    if let Ok(ms) = text.parse::<i64>() {
        return Ok(ms);
    }
    if let Ok(date) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        let naive = date
            .and_hms_opt(0, 0, 0)
            .ok_or_else(|| format!("invalid date '{text}'"))?;
        return local_ms(naive);
    }
    for format in [
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(text, format) {
            return local_ms(dt);
        }
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(text) {
        return Ok(dt.timestamp_millis());
    }
    Err(format!(
        "invalid time '{raw}' (use unix ms, YYYY-MM-DD or YYYY-MM-DDTHH:MM)"
    ))
}

pub fn resolve_range(
    from: Option<&str>,
    to: Option<&str>,
    now_ms: i64,
) -> Result<(i64, i64), String> {
    let from_ms = match from {
        Some(value) => parse_bound(value)?,
        None => {
            let today = DateTime::<Utc>::from_timestamp_millis(now_ms)
                .map(|dt| dt.with_timezone(&Local).date_naive())
                .unwrap_or_else(|| Utc::now().with_timezone(&Local).date_naive());
            local_ms(
                today
                    .and_hms_opt(0, 0, 0)
                    .ok_or_else(|| "invalid local day".to_string())?,
            )?
        }
    };
    let to_ms = match to {
        Some(value) => parse_bound(value)?,
        None => now_ms,
    };
    if to_ms <= from_ms {
        return Err("--to must be after --from".into());
    }
    Ok((from_ms, to_ms))
}

#[derive(Serialize)]
struct StatusCurrent {
    app: String,
    title: String,
    category: String,
    label: String,
    color: String,
    since_ms: i64,
}

#[derive(Serialize)]
struct StatusCounts {
    window_events: i64,
    afk_events: i64,
}

#[derive(Serialize)]
struct StatusOut {
    schema_version: u32,
    now_ms: i64,
    db: String,
    afk: bool,
    current: Option<StatusCurrent>,
    last_window_end_ms: Option<i64>,
    last_afk_end_ms: Option<i64>,
    watcher_age_seconds: Option<f64>,
    watcher_fresh: bool,
    counts: StatusCounts,
}

pub fn status_json(
    cfg: &Config,
    storage: &Storage,
    db_path: &Path,
    now_ms: i64,
) -> Result<String, String> {
    let threshold_ms = (cfg.general.heartbeat_seconds * 3000.0).max(120_000.0) as i64;
    let latest_w = storage.latest_window_event()?;
    let latest_a = storage.latest_afk_event()?;
    let event_end = |event: &crate::aw::Event| -> i64 {
        event.timestamp.timestamp_millis()
            + (event.duration * 1000.0).round().max(0.0) as i64
    };
    let last_window_end_ms = latest_w.as_ref().map(event_end);
    let last_afk_end_ms = latest_a.as_ref().map(event_end);
    let afk = latest_a
        .as_ref()
        .and_then(|e| e.data.get("status").and_then(Value::as_str))
        .map(|status| {
            status == "afk"
                && last_afk_end_ms
                    .map_or(false, |end| now_ms.saturating_sub(end) <= threshold_ms)
        })
        .unwrap_or(false);
    let current = latest_w.as_ref().and_then(|event| {
        let start = event.timestamp.timestamp_millis();
        let end = event_end(event);
        if start > now_ms + 5_000 || now_ms.saturating_sub(end) > threshold_ms {
            return None;
        }
        let app = event
            .data
            .get("app")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let title = event
            .data
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if app.trim().is_empty() && title.trim().is_empty() {
            return None;
        }
        let idx = cfg.categories.classify(&app, &title);
        let (category, label, color, _) = cfg.categories.info(idx);
        Some(StatusCurrent {
            app,
            title,
            category: category.to_string(),
            label: label.to_string(),
            color: color.to_string(),
            since_ms: start,
        })
    });
    let last_activity = last_window_end_ms.max(last_afk_end_ms);
    let watcher_age_seconds = last_activity
        .map(|end| (now_ms.saturating_sub(end).max(0) as f64) / 1000.0);
    let watcher_fresh = last_activity
        .map_or(false, |end| now_ms.saturating_sub(end) <= threshold_ms);
    let (window_events, afk_events) = storage.event_counts()?;
    serde_json::to_string(&StatusOut {
        schema_version: SCHEMA_VERSION,
        now_ms,
        db: db_path.display().to_string(),
        afk,
        current,
        last_window_end_ms,
        last_afk_end_ms,
        watcher_age_seconds,
        watcher_fresh,
        counts: StatusCounts {
            window_events,
            afk_events,
        },
    })
    .map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct SummaryOut {
    schema_version: u32,
    from_ms: i64,
    to_ms: i64,
    total_seconds: f64,
    afk_seconds: f64,
    productivity_score: f64,
    longest_session_seconds: f64,
    longest_session_app: String,
    switches: u32,
    peak_hour: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    items: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    categories: Option<Vec<report::CategoryOut>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    apps: Option<Vec<report::AppOut>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    titles: Option<Vec<report::TitleOut>>,
}

pub fn summary_json(
    cfg: &Config,
    storage: &Storage,
    from_ms: i64,
    to_ms: i64,
    by: Option<&str>,
) -> Result<String, String> {
    if to_ms <= from_ms {
        return Err("--to must be after --from".into());
    }
    let now = Utc::now();
    let window_events = storage.window_events(from_ms, to_ms)?;
    let afk_events = storage.afk_events(from_ms, to_ms)?;
    let selection = report::build_selection(
        cfg,
        now,
        from_ms,
        to_ms,
        &window_events,
        &afk_events,
    );
    let mut out = SummaryOut {
        schema_version: SCHEMA_VERSION,
        from_ms,
        to_ms,
        total_seconds: selection.total_seconds,
        afk_seconds: selection.afk_seconds,
        productivity_score: selection.productivity_score,
        longest_session_seconds: selection.longest_session_seconds,
        longest_session_app: selection.longest_session_app.clone(),
        switches: selection.switches,
        peak_hour: selection.peak_hour,
        by: None,
        items: None,
        categories: None,
        apps: None,
        titles: None,
    };
    match by.map(str::trim).filter(|s| !s.is_empty()) {
        None => {
            out.categories = Some(selection.categories);
            out.apps = Some(selection.apps);
            out.titles = Some(selection.titles);
        }
        Some("category") | Some("categories") => {
            out.by = Some("category".into());
            out.items = Some(serde_json::to_value(&selection.categories).map_err(|e| e.to_string())?);
        }
        Some("app") | Some("apps") => {
            out.by = Some("app".into());
            out.items = Some(serde_json::to_value(&selection.apps).map_err(|e| e.to_string())?);
        }
        Some("title") | Some("titles") => {
            out.by = Some("title".into());
            out.items = Some(serde_json::to_value(&selection.titles).map_err(|e| e.to_string())?);
        }
        Some(other) => {
            return Err(format!(
                "unknown --by '{other}' (use app, title or category)"
            ))
        }
    }
    serde_json::to_string(&out).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct WindowEventOut {
    start_ms: i64,
    end_ms: i64,
    seconds: f64,
    app: String,
    title: String,
    category: String,
    label: String,
    color: String,
}

#[derive(Serialize)]
struct AfkEventOut {
    start_ms: i64,
    end_ms: i64,
    seconds: f64,
    status: String,
}

#[derive(Serialize)]
struct EventsOut {
    schema_version: u32,
    from_ms: i64,
    to_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    window: Option<Vec<WindowEventOut>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    afk: Option<Vec<AfkEventOut>>,
    limit: usize,
    truncated: bool,
}

pub fn events_json(
    cfg: &Config,
    storage: &Storage,
    from_ms: i64,
    to_ms: i64,
    kind: Option<&str>,
    app_filter: Option<&str>,
    category_filter: Option<&str>,
    limit: usize,
) -> Result<String, String> {
    if to_ms <= from_ms {
        return Err("--to must be after --from".into());
    }
    let kind = kind.map(str::trim).unwrap_or("all");
    let want_window = matches!(kind, "" | "all" | "window");
    let want_afk = matches!(kind, "" | "all" | "afk");
    if !want_window && !want_afk {
        return Err(format!(
            "unknown --type '{kind}' (use window, afk or all)"
        ));
    }
    let app_needle = app_filter.map(|s| s.to_lowercase());
    let category_filter = category_filter.map(str::to_string);
    let mut truncated = false;
    let mut window_out = None;
    if want_window {
        let mut items = Vec::new();
        for event in storage.window_events(from_ms, to_ms)? {
            let start = event.timestamp.timestamp_millis().max(from_ms);
            let end = (event.timestamp.timestamp_millis()
                + (event.duration * 1000.0).round().max(0.0) as i64)
                .min(to_ms);
            if end <= start {
                continue;
            }
            let app = event
                .data
                .get("app")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let title = event
                .data
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let idx = cfg.categories.classify(&app, &title);
            let (category, label, color, _) = cfg.categories.info(idx);
            if let Some(needle) = &app_needle {
                if !app.to_lowercase().contains(needle) {
                    continue;
                }
            }
            if let Some(filter) = &category_filter {
                if category != filter && !category.starts_with(&format!("{filter}>")) {
                    continue;
                }
            }
            if limit > 0 && items.len() >= limit {
                truncated = true;
                break;
            }
            items.push(WindowEventOut {
                start_ms: start,
                end_ms: end,
                seconds: (end - start) as f64 / 1000.0,
                app,
                title,
                category: category.to_string(),
                label: label.to_string(),
                color: color.to_string(),
            });
        }
        window_out = Some(items);
    }
    let mut afk_out = None;
    if want_afk {
        let mut items = Vec::new();
        for event in storage.afk_events(from_ms, to_ms)? {
            let start = event.timestamp.timestamp_millis().max(from_ms);
            let end = (event.timestamp.timestamp_millis()
                + (event.duration * 1000.0).round().max(0.0) as i64)
                .min(to_ms);
            if end <= start {
                continue;
            }
            if limit > 0 && items.len() >= limit {
                truncated = true;
                break;
            }
            items.push(AfkEventOut {
                start_ms: start,
                end_ms: end,
                seconds: (end - start) as f64 / 1000.0,
                status: event
                    .data
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            });
        }
        afk_out = Some(items);
    }
    serde_json::to_string(&EventsOut {
        schema_version: SCHEMA_VERSION,
        from_ms,
        to_ms,
        window: window_out,
        afk: afk_out,
        limit,
        truncated,
    })
    .map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct CategoryEntryOut {
    id: String,
    label: String,
    color: String,
    score: f64,
    ignore: bool,
}

#[derive(Serialize)]
struct FallbackOut {
    id: String,
    label: String,
    color: String,
}

#[derive(Serialize)]
struct CategoriesOut {
    schema_version: u32,
    source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    config_path: Option<String>,
    categories: Vec<CategoryEntryOut>,
    fallback: FallbackOut,
}

pub fn categories_json(
    cfg: &Config,
    config_path: Option<&Path>,
) -> Result<String, String> {
    let entries = cfg
        .categories
        .views()
        .into_iter()
        .map(|c| CategoryEntryOut {
            id: c.id,
            label: c.label,
            color: c.color,
            score: c.score,
            ignore: c.ignore,
        })
        .collect();
    let (fid, flabel, fcolor) = cfg.categories.fallback_info();
    serde_json::to_string(&CategoriesOut {
        schema_version: SCHEMA_VERSION,
        source: if cfg.categories_configured {
            "config".into()
        } else {
            "default".into()
        },
        config_path: config_path.map(|p| p.display().to_string()),
        categories: entries,
        fallback: FallbackOut {
            id: fid.to_string(),
            label: flabel.to_string(),
            color: fcolor.to_string(),
        },
    })
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use serde_json::json;
    use std::path::PathBuf;

    fn temp_path(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "focustime-api-{}-{tag}-{nanos}.db",
            std::process::id()
        ))
    }

    fn test_cfg() -> Config {
        let mut cfg = Config::default();
        let settings = json!({
            "classes": [
                {"name": ["Dev"], "rule": {"type": "regex", "regex": "^code$",
                 "select_keys": ["app"]}, "data": {"color": "#7aa2f7"}},
                {"name": ["Web"], "rule": {"type": "regex", "regex": "firefox",
                 "select_keys": ["app"]}, "data": {"color": "#7dcfff"}},
                {"name": ["Uncategorized"], "rule": {"type": "none"}}
            ]
        });
        cfg.categories = Categories::from_settings(&settings).unwrap();
        cfg.categories_configured = true;
        cfg.general.heartbeat_seconds = 20.0;
        cfg
    }

    #[test]
    fn parses_time_bounds_and_ranges() {
        assert_eq!(parse_bound("12345").unwrap(), 12345);
        let now = 1_798_000_000_000i64;
        let (from, to) = resolve_range(Some("2026-12-20"), Some("2026-12-21"), now).unwrap();
        assert!(to > from);
        assert_eq!(to - from, 24 * 3_600_000);
        assert!(resolve_range(Some("bad"), None, now).is_err());
        assert!(resolve_range(Some("2026-12-21"), Some("2026-12-20"), now).is_err());
    }

    #[test]
    fn summary_events_status_and_categories_work() {
        let path = temp_path("all");
        let storage = Storage::open(&path).unwrap();
        let now_ms = Utc::now().timestamp_millis();
        let base = ((now_ms - 3_600_000) / 60_000) * 60_000;
        storage
            .import_window_event(base, base + 600_000, "code", "main.rs", true)
            .unwrap();
        storage
            .import_window_event(base + 600_000, base + 900_000, "firefox", "GitHub", true)
            .unwrap();
        storage
            .import_afk_event(base, base + 300_000, "afk", true)
            .unwrap();
        let cfg = test_cfg();

        let summary: Value =
            serde_json::from_str(&summary_json(&cfg, &storage, base, base + 900_000, None).unwrap())
                .unwrap();
        assert_eq!(summary["schema_version"], 1);
        assert_eq!(summary["total_seconds"], 600.0); // 900 raw - 300 afk
        assert_eq!(summary["afk_seconds"], 300.0);
        assert_eq!(summary["apps"][0]["app"], "code");
        assert!(summary["categories"].is_array());

        let by_cat: Value = serde_json::from_str(
            &summary_json(&cfg, &storage, base, base + 900_000, Some("category")).unwrap(),
        )
        .unwrap();
        assert_eq!(by_cat["by"], "category");
        assert_eq!(by_cat["items"][0]["id"], "Dev");
        assert!(by_cat["apps"].is_null());

        let events: Value = serde_json::from_str(
            &events_json(
                &cfg,
                &storage,
                base,
                base + 900_000,
                Some("window"),
                None,
                Some("Web"),
                10,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(events["window"][0]["app"], "firefox");
        assert_eq!(events["window"][0]["category"], "Web");
        assert!(events["afk"].is_null());

        let limited: Value = serde_json::from_str(
            &events_json(
                &cfg,
                &storage,
                base,
                base + 900_000,
                None,
                None,
                None,
                1,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(limited["window"].as_array().unwrap().len(), 1);
        assert_eq!(limited["afk"].as_array().unwrap().len(), 1);
        assert_eq!(limited["truncated"], true);

        // Status sees the latest window event (stale for `now` only if far).
        let status: Value = serde_json::from_str(
            &status_json(&cfg, &storage, &path, base + 900_000).unwrap(),
        )
        .unwrap();
        assert_eq!(status["schema_version"], 1);
        assert_eq!(status["current"]["app"], "firefox");
        assert_eq!(status["current"]["category"], "Web");
        assert_eq!(status["counts"]["window_events"], 2);

        let categories: Value =
            serde_json::from_str(&categories_json(&cfg, Some(Path::new("/cfg.toml"))).unwrap())
                .unwrap();
        assert_eq!(categories["source"], "config");
        assert_eq!(categories["categories"][0]["id"], "Dev");
        assert_eq!(categories["fallback"]["id"], "Uncategorized");

        let _ = std::fs::remove_file(path);
    }
}
