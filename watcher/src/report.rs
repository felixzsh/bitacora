use crate::aw::Event;
use crate::config::{Categories, Config};
use chrono::{DateTime, Datelike, Duration as ChronoDuration, Local, NaiveDate, TimeZone, Timelike, Utc};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize)]
pub struct CategoryOut {
    pub id: String,
    pub label: String,
    pub color: String,
    pub seconds: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppOut {
    pub app: String,
    pub seconds: f64,
    pub category: String,
    pub label: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SegmentOut {
    pub start_ms: i64,
    pub end_ms: i64,
    pub app: String,
    pub category: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CurrentOut {
    pub app: String,
    pub title: String,
    pub category: String,
    pub label: String,
    pub color: String,
    pub since_ms: i64,
    pub afk: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TodayOut {
    pub total_seconds: f64,
    pub afk_seconds: f64,
    pub categories: Vec<CategoryOut>,
    pub apps: Vec<AppOut>,
    pub segments: Vec<SegmentOut>,
    pub hours: Vec<f64>,
    pub longest_session_seconds: f64,
    pub longest_session_app: String,
    pub switches: u32,
    pub peak_hour: Option<u32>,
    pub first_active_ms: Option<i64>,
    pub last_active_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DayOut {
    pub date: String,
    pub weekday: u32,
    pub total_seconds: f64,
    pub category: String,
    pub label: String,
    pub color: String,
    pub is_today: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct WeekOut {
    pub start: String,
    pub days: Vec<DayOut>,
    pub total_seconds: f64,
    pub avg_seconds: f64,
    pub categories: Vec<CategoryOut>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub version: u32,
    pub generated_at: i64,
    pub now_ms: i64,
    pub date: String,
    pub day_start_ms: i64,
    pub available: bool,
    pub connected: bool,
    pub server: String,
    pub hostname: String,
    pub current: Option<CurrentOut>,
    pub afk: bool,
    pub today: TodayOut,
    pub week: WeekOut,
}

#[derive(Debug, Clone)]
struct Piece {
    start: i64,
    end: i64,
    app: String,
    cat: usize,
}

fn secs(ms: i64) -> f64 {
    ((ms as f64) / 10.0).round() / 100.0
}

fn local_midnight(date: NaiveDate) -> DateTime<Utc> {
    for h in 0..4 {
        if let Some(naive) = date.and_hms_opt(h, 0, 0) {
            if let Some(dt) = Local.from_local_datetime(&naive).earliest() {
                return dt.with_timezone(&Utc);
            }
        }
    }
    let naive = date.and_hms_opt(0, 0, 0).unwrap();
    Utc.from_utc_datetime(&naive)
}

pub fn range_start(now: DateTime<Utc>) -> DateTime<Utc> {
    let today = now.with_timezone(&Local).date_naive();
    let first = today - ChronoDuration::days(6);
    local_midnight(first)
}

fn add_hours(hours: &mut [f64; 24], start_ms: i64, end_ms: i64) {
    let mut cur = start_ms;
    while cur < end_ms {
        let Some(dt) = DateTime::<Utc>::from_timestamp_millis(cur) else {
            break;
        };
        let local = dt.with_timezone(&Local);
        let hour = local.hour() as usize;
        let ms_into_hour = ((local.minute() as i64 * 60 + local.second() as i64) * 1000
            + local.timestamp_subsec_millis() as i64)
            .rem_euclid(3_600_000);
        let remaining = (3_600_000 - ms_into_hour).max(1);
        let step = remaining.min(end_ms - cur);
        hours[hour] += step as f64 / 1000.0;
        cur += step;
    }
}

fn split_by_day(start_ms: i64, end_ms: i64) -> Vec<(NaiveDate, i64, i64)> {
    let mut out = Vec::new();
    let mut cur = start_ms;
    while cur < end_ms {
        let Some(dt) = DateTime::<Utc>::from_timestamp_millis(cur) else {
            break;
        };
        let date = dt.with_timezone(&Local).date_naive();
        let next_date = date.succ_opt().unwrap_or(date);
        let boundary = local_midnight(next_date)
            .timestamp_millis()
            .max(cur + 1)
            .min(end_ms);
        out.push((date, cur, boundary));
        cur = boundary;
    }
    out
}

fn merge_blocks(mut blocks: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    blocks.sort_by_key(|b| b.0);
    let mut out: Vec<(i64, i64)> = Vec::new();
    for (s, e) in blocks {
        if e <= s {
            continue;
        }
        match out.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => out.push((s, e)),
        }
    }
    out
}

fn subtract_blocks(start: i64, end: i64, blocks: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    let mut cursor = start;
    for &(bs, be) in blocks {
        if be <= cursor {
            continue;
        }
        if bs >= end {
            break;
        }
        if bs > cursor {
            out.push((cursor, bs.min(end)));
        }
        cursor = cursor.max(be);
        if cursor >= end {
            break;
        }
    }
    if cursor < end {
        out.push((cursor, end));
    }
    out
}

fn window_data(ev: &Event) -> (String, String) {
    let app = ev
        .data
        .get("app")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let title = ev
        .data
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    (app, title)
}

fn afk_status(ev: &Event) -> Option<bool> {
    match ev.data.get("status").and_then(Value::as_str) {
        Some("afk") => Some(true),
        Some("not-afk") => Some(false),
        _ => None,
    }
}

fn category_outputs(
    cat_ms: &HashMap<usize, i64>,
    cats: &Categories,
) -> Vec<CategoryOut> {
    let mut out: Vec<(String, String, String, i64)> = cat_ms
        .iter()
        .filter(|(_, ms)| **ms > 0)
        .map(|(idx, ms)| {
            let (id, label, color, _) = cats.info(*idx);
            (id.to_string(), label.to_string(), color.to_string(), *ms)
        })
        .collect();
    out.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.0.cmp(&b.0)));
    out.into_iter()
        .map(|(id, label, color, ms)| CategoryOut {
            id,
            label,
            color,
            seconds: secs(ms),
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn build_report(
    cfg: &Config,
    now: DateTime<Utc>,
    hostname: &str,
    server: &str,
    window_events: &[Event],
    afk_events: &[Event],
    available: bool,
) -> Report {
    let now_ms = now.timestamp_millis();
    let today_date = now.with_timezone(&Local).date_naive();
    let day_start_ms = local_midnight(today_date).timestamp_millis();
    let start = range_start(now);
    let range_start_ms = start.timestamp_millis();
    let range_end_ms = now_ms;
    let threshold_ms = (cfg.general.heartbeat_seconds * 3000.0).max(120_000.0) as i64;

    // --- Window intervals and AFK blocks -------------------------------
    let mut afk_blocks: Vec<(i64, i64)> = Vec::new();
    let mut latest_afk: Option<(i64, bool, i64)> = None;
    for ev in afk_events {
        let Some(is_afk) = afk_status(ev) else {
            continue;
        };
        let ev_start = ev.timestamp.timestamp_millis();
        let dur_ms = (ev.duration * 1000.0).round().max(0.0) as i64;
        let ev_end = ev_start.saturating_add(dur_ms);
        if ev_start <= now_ms + 5_000
            && latest_afk.map_or(true, |(ls, _, _)| ev_start >= ls)
        {
            latest_afk = Some((ev_start, is_afk, ev_end));
        }
        if !is_afk {
            continue;
        }
        let s = ev_start.max(range_start_ms);
        let e = ev_end.min(range_end_ms);
        if e > s {
            afk_blocks.push((s, e));
        }
    }
    let afk_blocks = merge_blocks(afk_blocks);
    let afk_now = matches!(
        latest_afk,
        Some((_, true, end)) if now_ms.saturating_sub(end) <= threshold_ms
    );

    let mut windows: Vec<(i64, i64, String, String)> = Vec::new();
    for ev in window_events {
        let dur_ms = (ev.duration * 1000.0).round().max(0.0) as i64;
        if dur_ms <= 0 {
            continue;
        }
        let ev_start = ev.timestamp.timestamp_millis();
        let ev_end = ev_start.saturating_add(dur_ms);
        let s = ev_start.max(range_start_ms);
        let e = ev_end.min(range_end_ms);
        if e <= s {
            continue;
        }
        let (app, title) = window_data(ev);
        if app.trim().is_empty() && title.trim().is_empty() {
            continue;
        }
        windows.push((s, e, app, title));
    }

    // --- Current window state ------------------------------------------
    let mut latest_window: Option<(i64, i64, String, String)> = None;
    for (s, e, app, title) in &windows {
        // Clipped windows lose the original start; use the end time to pick
        // the most recent event and approximate its start from raw events.
        let _ = s;
        if latest_window
            .as_ref()
            .map_or(true, |(_, le, _, _)| *e >= *le)
        {
            latest_window = Some((*s, *e, app.clone(), title.clone()));
        }
    }
    // Prefer the raw, unclipped start of the latest window event as `since`.
    let mut latest_raw: Option<(i64, i64, String, String)> = None;
    for ev in window_events {
        let dur_ms = (ev.duration * 1000.0).round().max(0.0) as i64;
        let ev_start = ev.timestamp.timestamp_millis();
        if ev_start > now_ms + 5_000 {
            continue;
        }
        let ev_end = ev_start.saturating_add(dur_ms);
        if latest_raw
            .as_ref()
            .map_or(true, |(ls, _, _, _)| ev_start >= *ls)
        {
            let (app, title) = window_data(ev);
            latest_raw = Some((ev_start, ev_end, app, title));
        }
    }
    let current = latest_raw.and_then(|(s, e, app, title)| {
        if now_ms.saturating_sub(e) > threshold_ms {
            return None;
        }
        if app.trim().is_empty() && title.trim().is_empty() {
            return None;
        }
        let idx = cfg.categories.classify(&app, &title);
        let (id, label, color, _) = cfg.categories.info(idx);
        Some(CurrentOut {
            app,
            title,
            category: id.to_string(),
            label: label.to_string(),
            color: color.to_string(),
            since_ms: s,
            afk: afk_now,
        })
    });

    // --- Focused pieces -------------------------------------------------
    let mut pieces: Vec<Piece> = Vec::new();
    for (s, e, app, title) in &windows {
        let cat = cfg.categories.classify(app, title);
        for (ps, pe) in subtract_blocks(*s, *e, &afk_blocks) {
            pieces.push(Piece {
                start: ps,
                end: pe,
                app: app.clone(),
                cat,
            });
        }
    }
    pieces.sort_by_key(|p| (p.start, p.end));

    // --- Week buckets ----------------------------------------------------
    let week_dates: Vec<NaiveDate> = (0..7)
        .rev()
        .map(|d| today_date - ChronoDuration::days(d))
        .collect();
    struct DayAccum {
        total_ms: i64,
        cats: HashMap<usize, i64>,
    }
    let mut week_map: HashMap<NaiveDate, DayAccum> = week_dates
        .iter()
        .map(|d| {
            (
                *d,
                DayAccum {
                    total_ms: 0,
                    cats: HashMap::new(),
                },
            )
        })
        .collect();

    let mut today_pieces: Vec<Piece> = Vec::new();
    for piece in &pieces {
        let (_, _, _, ignore) = cfg.categories.info(piece.cat);
        if ignore {
            continue;
        }
        for (date, s, e) in split_by_day(piece.start, piece.end) {
            let ms = e - s;
            if let Some(day) = week_map.get_mut(&date) {
                day.total_ms += ms;
                *day.cats.entry(piece.cat).or_insert(0) += ms;
            }
            if date == today_date {
                today_pieces.push(Piece {
                    start: s,
                    end: e,
                    app: piece.app.clone(),
                    cat: piece.cat,
                });
            }
        }
    }
    today_pieces.sort_by_key(|p| (p.start, p.end));

    // --- Today stats -----------------------------------------------------
    let mut today_cat_ms: HashMap<usize, i64> = HashMap::new();
    let mut app_map: HashMap<String, (i64, HashMap<usize, i64>)> = HashMap::new();
    let mut hours = [0.0f64; 24];
    let mut total_ms = 0i64;
    for p in &today_pieces {
        let ms = p.end - p.start;
        total_ms += ms;
        *today_cat_ms.entry(p.cat).or_insert(0) += ms;
        let entry = app_map
            .entry(p.app.clone())
            .or_insert_with(|| (0, HashMap::new()));
        entry.0 += ms;
        *entry.1.entry(p.cat).or_insert(0) += ms;
        add_hours(&mut hours, p.start, p.end);
    }

    let mut apps: Vec<AppOut> = app_map
        .into_iter()
        .map(|(app, (ms, cats))| {
            let (&best_cat, _) = cats
                .iter()
                .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
                .unwrap_or((&usize::MAX, &0));
            let (id, label, color, _) = cfg.categories.info(best_cat);
            AppOut {
                app,
                seconds: secs(ms),
                category: id.to_string(),
                label: label.to_string(),
                color: color.to_string(),
            }
        })
        .collect();
    apps.sort_by(|a, b| {
        b.seconds
            .partial_cmp(&a.seconds)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.app.cmp(&b.app))
    });

    // Segments for the day timeline.
    let mut segments: Vec<SegmentOut> = Vec::new();
    let mut seg_buf: Option<SegmentOut> = None;
    for p in &today_pieces {
        let (cat_id, _, _, _) = cfg.categories.info(p.cat);
        match seg_buf {
            Some(ref mut seg)
                if seg.app == p.app
                    && seg.category == cat_id
                    && p.start <= seg.end_ms + 1_500 =>
            {
                seg.end_ms = seg.end_ms.max(p.end);
            }
            _ => {
                if let Some(seg) = seg_buf.take() {
                    segments.push(seg);
                }
                seg_buf = Some(SegmentOut {
                    start_ms: p.start,
                    end_ms: p.end,
                    app: p.app.clone(),
                    category: cat_id.to_string(),
                });
            }
        }
    }
    if let Some(seg) = seg_buf.take() {
        segments.push(seg);
    }

    // Longest continuous same-app block (30s gap tolerance).
    let mut longest_ms = 0i64;
    let mut longest_app = String::new();
    let mut run: Option<(String, i64, i64)> = None;
    for p in &today_pieces {
        match run.take() {
            Some((app, s, e)) if app == p.app && p.start <= e + 30_000 => {
                run = Some((app, s, e.max(p.end)));
            }
            Some((app, s, e)) => {
                if e - s > longest_ms {
                    longest_ms = e - s;
                    longest_app = app;
                }
                run = Some((p.app.clone(), p.start, p.end));
            }
            None => run = Some((p.app.clone(), p.start, p.end)),
        }
    }
    if let Some((app, s, e)) = run {
        if e - s > longest_ms {
            longest_ms = e - s;
            longest_app = app;
        }
    }

    let mut switches = 0u32;
    let mut last_app: Option<&str> = None;
    for p in &today_pieces {
        if let Some(prev) = last_app {
            if prev != p.app {
                switches += 1;
            }
        }
        last_app = Some(&p.app);
    }

    let first_active_ms = today_pieces.first().map(|p| p.start);
    let last_active_ms = today_pieces.iter().map(|p| p.end).max();
    let peak_hour = hours
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .and_then(|(i, v)| if *v > 0.0 { Some(i as u32) } else { None });

    let afk_today_ms: i64 = afk_blocks
        .iter()
        .map(|&(s, e)| {
            let s = s.max(day_start_ms);
            let e = e.min(now_ms);
            (e - s).max(0)
        })
        .sum();

    let today = TodayOut {
        total_seconds: secs(total_ms),
        afk_seconds: secs(afk_today_ms),
        categories: category_outputs(&today_cat_ms, &cfg.categories),
        apps,
        segments,
        hours: hours.to_vec(),
        longest_session_seconds: secs(longest_ms),
        longest_session_app: longest_app,
        switches,
        peak_hour,
        first_active_ms,
        last_active_ms,
    };

    // --- Week stats ------------------------------------------------------
    let mut week_cat_ms: HashMap<usize, i64> = HashMap::new();
    let mut week_total_ms = 0i64;
    let mut days: Vec<DayOut> = Vec::new();
    for date in &week_dates {
        let accum = week_map.get(date).expect("week date present");
        week_total_ms += accum.total_ms;
        for (cat, ms) in &accum.cats {
            *week_cat_ms.entry(*cat).or_insert(0) += *ms;
        }
        let best_cat = accum
            .cats
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
            .map(|(idx, _)| *idx);
        let (id, label, color) = match best_cat {
            Some(idx) if accum.total_ms > 0 => {
                let (id, label, color, _) = cfg.categories.info(idx);
                (id, label, color)
            }
            _ => cfg.categories.fallback_info(),
        };
        days.push(DayOut {
            date: date.format("%Y-%m-%d").to_string(),
            weekday: date.weekday().number_from_monday(),
            total_seconds: secs(accum.total_ms),
            category: id.to_string(),
            label: label.to_string(),
            color: color.to_string(),
            is_today: *date == today_date,
        });
    }
    let week_total_seconds = secs(week_total_ms);
    let week = WeekOut {
        start: week_dates
            .first()
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
        days,
        total_seconds: week_total_seconds,
        avg_seconds: (week_total_seconds / 7.0 * 10.0).round() / 10.0,
        categories: category_outputs(&week_cat_ms, &cfg.categories),
    };

    Report {
        version: 1,
        generated_at: now.timestamp(),
        now_ms,
        date: today_date.format("%Y-%m-%d").to_string(),
        day_start_ms,
        available,
        connected: true,
        server: server.to_string(),
        hostname: hostname.to_string(),
        current,
        afk: afk_now,
        today,
        week,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::Path;

    fn test_config() -> Config {
        let text = r##"
[general]
heartbeat_seconds = 20
idle_seconds = 180

[fallback]
id = "other"
label = "Other"
color = "#8a8a8a"

[[category]]
id = "dev"
label = "Development"
color = "#7aa2f7"
match_apps = ["^code$"]
match_titles = ["(?i)github"]

[[category]]
id = "web"
label = "Web"
color = "#7dcfff"
match_apps = ["^firefox$"]

[[category]]
id = "ignored"
label = "Ignored"
color = "#565f89"
ignore = true
match_apps = ["^lock$"]
"##;
        Config::from_toml(text, Path::new("test.toml")).unwrap()
    }

    fn local_dt(date: NaiveDate, h: u32, m: u32) -> DateTime<Utc> {
        let naive = date.and_hms_opt(h, m, 0).unwrap();
        Local
            .from_local_datetime(&naive)
            .earliest()
            .unwrap()
            .with_timezone(&Utc)
    }

    fn event(date: NaiveDate, h: u32, m: u32, dur_secs: f64, data: Value) -> Event {
        Event {
            id: None,
            timestamp: local_dt(date, h, m),
            duration: dur_secs,
            data: data.as_object().unwrap().clone(),
        }
    }

    fn win(app: &str, title: &str) -> Value {
        json!({"app": app, "title": title})
    }

    fn afk(status: &str) -> Value {
        json!({"status": status})
    }

    #[test]
    fn afk_time_is_subtracted_and_ignored_categories_dropped() {
        let cfg = test_config();
        let date = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let now = local_dt(date, 15, 0);
        let windows = vec![
            event(date, 13, 0, 3600.0, win("code", "main.rs")),
            event(date, 14, 30, 1200.0, win("firefox", "GitHub")),
            event(date, 14, 50, 600.0, win("lock", "locked")),
        ];
        let afks = vec![event(date, 13, 30, 900.0, afk("afk"))];
        let report = build_report(
            &cfg,
            now,
            "host",
            "http://127.0.0.1:5600",
            &windows,
            &afks,
            true,
        );
        // code 45m + github 20m; lock ignored
        assert_eq!(report.today.total_seconds, 3900.0);
        assert_eq!(report.today.afk_seconds, 900.0);
        assert_eq!(report.today.categories[0].id, "dev");
        assert_eq!(report.today.categories[0].seconds, 3900.0);
        assert_eq!(report.today.apps.len(), 2);
        assert_eq!(report.today.apps[0].app, "code");
        assert_eq!(report.today.apps[0].seconds, 2700.0);
        assert_eq!(report.today.apps[1].category, "dev");
        assert_eq!(report.today.switches, 1);
        assert_eq!(report.today.longest_session_seconds, 1800.0);
        assert_eq!(report.today.longest_session_app, "code");
        assert_eq!(report.week.total_seconds, 3900.0);
        assert_eq!(report.week.days.len(), 7);
        assert!(report.week.days[6].is_today);
    }

    #[test]
    fn current_window_reports_afk_and_category() {
        let cfg = test_config();
        let date = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let now = local_dt(date, 15, 0);
        let windows = vec![event(date, 14, 50, 600.0, win("code", "main.rs"))];
        let afks = vec![
            event(date, 14, 0, 600.0, afk("not-afk")),
            event(date, 14, 58, 120.0, afk("afk")),
        ];
        let report = build_report(
            &cfg,
            now,
            "host",
            "http://127.0.0.1:5600",
            &windows,
            &afks,
            true,
        );
        let current = report.current.expect("current window");
        assert_eq!(current.app, "code");
        assert_eq!(current.category, "dev");
        assert!(current.afk);
        assert!(report.afk);
        // AFK from 14:58 to 15:00 removes 2 minutes from the focused total.
        assert_eq!(report.today.total_seconds, 480.0);
    }

    #[test]
    fn week_aggregates_previous_days() {
        let cfg = test_config();
        let today = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let yesterday = today - ChronoDuration::days(1);
        let now = local_dt(today, 12, 0);
        let windows = vec![
            event(yesterday, 10, 0, 1800.0, win("firefox", "docs")),
            event(today, 9, 0, 600.0, win("code", "lib.rs")),
        ];
        let report = build_report(
            &cfg,
            now,
            "host",
            "http://127.0.0.1:5600",
            &windows,
            &[],
            true,
        );
        assert_eq!(report.today.total_seconds, 600.0);
        assert_eq!(report.week.total_seconds, 2400.0);
        assert_eq!(report.week.days[5].total_seconds, 1800.0);
        assert_eq!(report.week.days[5].category, "web");
        assert_eq!(report.week.days[6].category, "dev");
        assert_eq!(report.week.avg_seconds, 342.9);
    }

    #[test]
    fn no_bucket_means_unavailable_and_empty() {
        let cfg = test_config();
        let now = Utc::now();
        let report = build_report(&cfg, now, "host", "http://127.0.0.1:5600", &[], &[], false);
        assert!(!report.available);
        assert_eq!(report.today.total_seconds, 0.0);
        assert!(report.current.is_none());
        assert!(report.today.peak_hour.is_none());
    }
}
