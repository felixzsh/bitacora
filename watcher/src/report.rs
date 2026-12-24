use crate::aw::Event;
use crate::categories::Categories;
use crate::config::Config;
use crate::mask::{afk_status, AfkMask};
use chrono::{
    DateTime, Datelike, Duration as ChronoDuration, Local, NaiveDate, TimeZone, Timelike, Utc,
};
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
    pub by_category: Vec<CategoryOut>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TitleOut {
    pub title: String,
    pub seconds: f64,
    pub category: String,
    pub label: String,
    pub color: String,
    pub by_category: Vec<CategoryOut>,
    pub by_app: Vec<AppOut>,
}

// title -> (total ms, ms per category, ms per app with its own category split)
type TitleAgg = (i64, HashMap<usize, i64>, HashMap<String, (i64, HashMap<usize, i64>)>);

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
    pub productivity_score: f64,
    pub categories: Vec<CategoryOut>,
    pub apps: Vec<AppOut>,
    pub titles: Vec<TitleOut>,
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
pub struct ChartSegment {
    pub id: String,
    pub label: String,
    pub color: String,
    pub seconds: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChartBar {
    pub date: String,
    pub seconds: f64,
    pub is_current: bool,
    pub is_future: bool,
    pub segments: Vec<ChartSegment>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChartOut {
    pub view: String,
    pub anchor: String,
    pub week_number: Option<u32>,
    pub total_seconds: f64,
    pub bars: Vec<ChartBar>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DayContextOut {
    pub date: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub total_seconds: f64,
    pub categories: Vec<CategoryOut>,
    pub segments: Vec<SegmentOut>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SelectionOut {
    pub start_ms: i64,
    pub end_ms: i64,
    pub total_seconds: f64,
    pub afk_seconds: f64,
    pub productivity_score: f64,
    pub categories: Vec<CategoryOut>,
    pub apps: Vec<AppOut>,
    pub titles: Vec<TitleOut>,
    pub segments: Vec<SegmentOut>,
    pub longest_session_seconds: f64,
    pub longest_session_app: String,
    pub switches: u32,
    pub peak_hour: Option<u32>,
    // Full local day containing the selection, so the panel can keep showing
    // the day-by-hour chart while lists filter to a narrower hour selection.
    pub day: Option<DayContextOut>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Day,
    Week,
    Month,
}

impl View {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "day" => Some(View::Day),
            "week" => Some(View::Week),
            "month" => Some(View::Month),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            View::Day => "day",
            View::Week => "week",
            View::Month => "month",
        }
    }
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
    pub chart: ChartOut,
    pub selection: Option<SelectionOut>,
}

#[derive(Debug, Clone)]
struct Piece {
    start: i64,
    end: i64,
    app: String,
    title: String,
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

fn period_dates(view: View, anchor: NaiveDate) -> (NaiveDate, NaiveDate) {
    match view {
        View::Day => (anchor, anchor.succ_opt().unwrap_or(anchor)),
        View::Week => {
            let monday =
                anchor - ChronoDuration::days(anchor.weekday().num_days_from_monday() as i64);
            (monday, monday + ChronoDuration::days(7))
        }
        View::Month => {
            let first = anchor.with_day(1).unwrap_or(anchor);
            let next = if first.month() == 12 {
                NaiveDate::from_ymd_opt(first.year() + 1, 1, 1)
            } else {
                NaiveDate::from_ymd_opt(first.year(), first.month() + 1, 1)
            }
            .unwrap_or_else(|| first.succ_opt().unwrap_or(first));
            (first, next)
        }
    }
}

pub fn day_bounds(date: NaiveDate) -> (i64, i64) {
    (
        local_midnight(date).timestamp_millis(),
        local_midnight(date + ChronoDuration::days(1)).timestamp_millis(),
    )
}

pub fn chart_range(view: View, anchor: NaiveDate) -> (DateTime<Utc>, DateTime<Utc>) {
    let (start, end) = period_dates(view, anchor);
    (local_midnight(start), local_midnight(end))
}

fn local_hour_ms(date: NaiveDate, hour: u32) -> i64 {
    if hour >= 24 {
        return local_midnight(date.succ_opt().unwrap_or(date)).timestamp_millis();
    }
    match date.and_hms_opt(hour, 0, 0) {
        Some(naive) => Local
            .from_local_datetime(&naive)
            .earliest()
            .map(|dt| dt.with_timezone(&Utc).timestamp_millis())
            .unwrap_or_else(|| local_midnight(date).timestamp_millis() + hour as i64 * 3_600_000),
        None => local_midnight(date).timestamp_millis() + hour as i64 * 3_600_000,
    }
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

fn category_outputs(cat_ms: &HashMap<usize, i64>, cats: &Categories) -> Vec<CategoryOut> {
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

fn best_category(
    cats: &HashMap<usize, i64>,
    categories: &Categories,
) -> (String, String, String, Vec<CategoryOut>) {
    let (&best_cat, _) = cats
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
        .unwrap_or((&usize::MAX, &0));
    let (id, label, color, _) = categories.info(best_cat);
    (
        id.to_string(),
        label.to_string(),
        color.to_string(),
        category_outputs(cats, categories),
    )
}

fn app_outputs(
    map: HashMap<String, (i64, HashMap<usize, i64>)>,
    categories: &Categories,
) -> Vec<AppOut> {
    let mut out: Vec<AppOut> = map
        .into_iter()
        .map(|(app, (ms, cats))| {
            let (category, label, color, by_category) = best_category(&cats, categories);
            AppOut {
                app,
                seconds: secs(ms),
                category,
                label,
                color,
                by_category,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.seconds
            .partial_cmp(&a.seconds)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.app.cmp(&b.app))
    });
    out
}

fn title_outputs(map: HashMap<String, TitleAgg>, categories: &Categories) -> Vec<TitleOut> {
    let mut out: Vec<TitleOut> = map
        .into_iter()
        .map(|(title, (ms, cats, apps))| {
            let (category, label, color, by_category) = best_category(&cats, categories);
            TitleOut {
                title,
                seconds: secs(ms),
                category,
                label,
                color,
                by_category,
                by_app: app_outputs(apps, categories),
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.seconds
            .partial_cmp(&a.seconds)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.title.cmp(&b.title))
    });
    out
}

fn productivity_score(cat_ms: &HashMap<usize, i64>, categories: &Categories) -> f64 {
    let mut weighted = 0.0f64;
    let mut total_ms = 0i64;
    for (idx, ms) in cat_ms {
        if *ms <= 0 {
            continue;
        }
        total_ms += *ms;
        weighted += (*ms as f64) * categories.score(*idx);
    }
    if total_ms <= 0 {
        return 0.0;
    }
    let value = weighted / total_ms as f64;
    (value * 10.0).round() / 10.0
}

fn build_segments(pieces: &[Piece], categories: &Categories) -> Vec<SegmentOut> {
    let mut segments: Vec<SegmentOut> = Vec::new();
    let mut seg_buf: Option<SegmentOut> = None;
    for p in pieces {
        let (cat_id, _, _, _) = categories.info(p.cat);
        match seg_buf {
            Some(ref mut seg)
                if seg.app == p.app && seg.category == cat_id && p.start <= seg.end_ms + 1_500 =>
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
    segments
}

pub fn build_chart(
    cfg: &Config,
    view: View,
    anchor: NaiveDate,
    now: DateTime<Utc>,
    window_events: &[Event],
    afk_events: &[Event],
) -> ChartOut {
    let now_ms = now.timestamp_millis();
    let (start_date, end_date) = period_dates(view, anchor);
    let p_start = local_midnight(start_date).timestamp_millis();
    let p_end = local_midnight(end_date).timestamp_millis();
    let clip_end = p_end.min(now_ms).max(p_start);
    let count = match view {
        View::Day => 24,
        View::Week => 7,
        View::Month => (end_date - start_date).num_days().max(1) as usize,
    };
    let mut buckets = vec![0i64; count];
    // Per-bucket category totals: category id -> (label, color, ms).
    let mut bucket_cats: Vec<HashMap<String, (String, String, i64)>> =
        (0..count).map(|_| HashMap::new()).collect();

    let mask = AfkMask::from_events(afk_events);

    for ev in window_events {
        let dur_ms = (ev.duration * 1000.0).round().max(0.0) as i64;
        if dur_ms <= 0 {
            continue;
        }
        let ev_start = ev.timestamp.timestamp_millis();
        let ev_end = ev_start.saturating_add(dur_ms);
        let s = ev_start.max(p_start);
        let e = ev_end.min(clip_end);
        if e <= s {
            continue;
        }
        let (app, title) = window_data(ev);
        let cat_idx = cfg.categories.classify(&app, &title);
        let (cat_id, cat_label, cat_color, ignore) = cfg.categories.info(cat_idx);
        if ignore {
            continue;
        }
        for (ps, pe) in mask.active_segments(s, e) {
            match view {
                View::Day => {
                    let mut cur = ps;
                    while cur < pe {
                        let Some(dt) = DateTime::<Utc>::from_timestamp_millis(cur) else {
                            break;
                        };
                        let local = dt.with_timezone(&Local);
                        let hour = local.hour() as usize;
                        let ms_into_hour = ((local.minute() as i64 * 60 + local.second() as i64)
                            * 1000
                            + local.timestamp_subsec_millis() as i64)
                            .rem_euclid(3_600_000);
                        let step = (3_600_000 - ms_into_hour).max(1).min(pe - cur);
                        if hour < count {
                            buckets[hour] += step;
                            let entry = bucket_cats[hour]
                                .entry(cat_id.to_string())
                                .or_insert_with(|| {
                                    (cat_label.to_string(), cat_color.to_string(), 0)
                                });
                            entry.2 += step;
                        }
                        cur += step;
                    }
                }
                View::Week | View::Month => {
                    for (date, s2, e2) in split_by_day(ps, pe) {
                        let idx = (date - start_date).num_days();
                        if idx >= 0 && (idx as usize) < count {
                            let bucket = idx as usize;
                            buckets[bucket] += e2 - s2;
                            let entry = bucket_cats[bucket]
                                .entry(cat_id.to_string())
                                .or_insert_with(|| {
                                    (cat_label.to_string(), cat_color.to_string(), 0)
                                });
                            entry.2 += e2 - s2;
                        }
                    }
                }
            }
        }
    }

    let date_str = |d: NaiveDate| d.format("%Y-%m-%d").to_string();
    let mut bars = Vec::with_capacity(count);
    for i in 0..count {
        let (date, s, e) = match view {
            View::Day => (
                start_date,
                local_hour_ms(start_date, i as u32),
                local_hour_ms(start_date, i as u32 + 1),
            ),
            View::Week | View::Month => {
                let d = start_date + ChronoDuration::days(i as i64);
                (
                    d,
                    local_midnight(d).timestamp_millis(),
                    local_midnight(d + ChronoDuration::days(1)).timestamp_millis(),
                )
            }
        };
        let mut segments: Vec<ChartSegment> = bucket_cats[i]
            .iter()
            .filter_map(|(id, (label, color, ms))| {
                let seconds = secs(*ms);
                if seconds <= 0.0 {
                    return None;
                }
                Some(ChartSegment {
                    id: id.clone(),
                    label: label.clone(),
                    color: color.clone(),
                    seconds,
                })
            })
            .collect();
        segments.sort_by(|a, b| {
            b.seconds
                .partial_cmp(&a.seconds)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.id.cmp(&b.id))
        });
        bars.push(ChartBar {
            date: date_str(date),
            seconds: secs(buckets[i]),
            is_current: now_ms >= s && now_ms < e,
            is_future: s > now_ms,
            segments,
        });
    }
    let total_ms: i64 = buckets.iter().sum();
    ChartOut {
        view: view.as_str().to_string(),
        anchor: date_str(anchor),
        week_number: if view == View::Week {
            Some(anchor.iso_week().week())
        } else {
            None
        },
        total_seconds: secs(total_ms),
        bars,
    }
}

pub(crate) fn selection_for_range(
    cfg: &Config,
    now: DateTime<Utc>,
    sel_start: i64,
    sel_end: i64,
    window_events: &[Event],
    afk_events: &[Event],
) -> SelectionOut {
    let now_ms = now.timestamp_millis();
    let clip_end = sel_end.min(now_ms);
    let valid = clip_end > sel_start;

    let mask = AfkMask::from_events(afk_events);
    let afk_ms: i64 = if valid {
        mask.afk_ms(sel_start, clip_end)
    } else {
        0
    };

    let mut pieces: Vec<Piece> = Vec::new();
    if valid {
        for ev in window_events {
            let dur_ms = (ev.duration * 1000.0).round().max(0.0) as i64;
            if dur_ms <= 0 {
                continue;
            }
            let ev_start = ev.timestamp.timestamp_millis();
            let ev_end = ev_start.saturating_add(dur_ms);
            let s = ev_start.max(sel_start);
            let e = ev_end.min(clip_end);
            if e <= s {
                continue;
            }
            let (app, title) = window_data(ev);
            let cat = cfg.categories.classify(&app, &title);
            let (_, _, _, ignore) = cfg.categories.info(cat);
            if ignore {
                continue;
            }
            for (ps, pe) in mask.active_segments(s, e) {
                pieces.push(Piece {
                    start: ps,
                    end: pe,
                    app: app.clone(),
                    title: title.trim().to_string(),
                    cat,
                });
            }
        }
    }
    pieces.sort_by_key(|p| (p.start, p.end));

    let mut today_cat_ms: HashMap<usize, i64> = HashMap::new();
    let mut app_map: HashMap<String, (i64, HashMap<usize, i64>)> = HashMap::new();
    let mut title_map: HashMap<String, TitleAgg> = HashMap::new();
    let mut hours = [0.0f64; 24];
    let mut total_ms = 0i64;
    for p in &pieces {
        let ms = p.end - p.start;
        total_ms += ms;
        *today_cat_ms.entry(p.cat).or_insert(0) += ms;
        let entry = app_map
            .entry(p.app.clone())
            .or_insert_with(|| (0, HashMap::new()));
        entry.0 += ms;
        *entry.1.entry(p.cat).or_insert(0) += ms;
        if !p.title.is_empty() {
            let entry = title_map
                .entry(p.title.clone())
                .or_insert_with(|| (0, HashMap::new(), HashMap::new()));
            entry.0 += ms;
            *entry.1.entry(p.cat).or_insert(0) += ms;
            let app_entry = entry
                .2
                .entry(p.app.clone())
                .or_insert_with(|| (0, HashMap::new()));
            app_entry.0 += ms;
            *app_entry.1.entry(p.cat).or_insert(0) += ms;
        }
        add_hours(&mut hours, p.start, p.end);
    }

    let apps = app_outputs(app_map, &cfg.categories);
    let titles = title_outputs(title_map, &cfg.categories);
    let segments = build_segments(&pieces, &cfg.categories);

    let mut longest_ms = 0i64;
    let mut longest_app = String::new();
    let mut run: Option<(String, i64, i64)> = None;
    for p in &pieces {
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
    for p in &pieces {
        if let Some(prev) = last_app {
            if prev != p.app {
                switches += 1;
            }
        }
        last_app = Some(&p.app);
    }

    let peak_hour = hours
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .and_then(|(i, v)| if *v > 0.0 { Some(i as u32) } else { None });

    let productivity = productivity_score(&today_cat_ms, &cfg.categories);
    SelectionOut {
        start_ms: sel_start,
        end_ms: sel_end,
        total_seconds: secs(total_ms),
        afk_seconds: secs(afk_ms),
        productivity_score: productivity,
        categories: category_outputs(&today_cat_ms, &cfg.categories),
        apps,
        titles,
        segments,
        longest_session_seconds: secs(longest_ms),
        longest_session_app: longest_app,
        switches,
        peak_hour,
        day: None,
    }
}

fn local_day_bounds(ts_ms: i64, fallback_date: NaiveDate) -> (NaiveDate, i64, i64) {
    let date = DateTime::<Utc>::from_timestamp_millis(ts_ms)
        .map(|dt| dt.with_timezone(&Local).date_naive())
        .unwrap_or(fallback_date);
    let start = local_midnight(date).timestamp_millis();
    let end = local_midnight(date.succ_opt().unwrap_or(date)).timestamp_millis();
    (date, start, end)
}

pub(crate) fn build_selection(
    cfg: &Config,
    now: DateTime<Utc>,
    sel_start: i64,
    sel_end: i64,
    window_events: &[Event],
    afk_events: &[Event],
) -> SelectionOut {
    let mut sel = selection_for_range(cfg, now, sel_start, sel_end, window_events, afk_events);
    let today = now.with_timezone(&Local).date_naive();
    let (date, day_start, day_end) = local_day_bounds(sel_start, today);
    let day = selection_for_range(cfg, now, day_start, day_end, window_events, afk_events);
    sel.day = Some(DayContextOut {
        date: date.format("%Y-%m-%d").to_string(),
        start_ms: day_start,
        end_ms: day_end,
        total_seconds: day.total_seconds,
        categories: day.categories,
        segments: day.segments,
    });
    sel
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
    view: View,
    anchor: NaiveDate,
    chart_window_events: &[Event],
    chart_afk_events: &[Event],
    selection: Option<(i64, i64)>,
) -> Report {
    let now_ms = now.timestamp_millis();
    let today_date = now.with_timezone(&Local).date_naive();
    let day_start_ms = local_midnight(today_date).timestamp_millis();
    let start = range_start(now);
    let range_start_ms = start.timestamp_millis();
    let range_end_ms = now_ms;
    let threshold_ms = (cfg.general.heartbeat_seconds * 3000.0).max(120_000.0) as i64;

    // --- Window intervals and AFK blocks -------------------------------
    let mut latest_afk: Option<(i64, bool, i64)> = None;
    for ev in afk_events {
        let Some(is_afk) = afk_status(ev) else {
            continue;
        };
        let ev_start = ev.timestamp.timestamp_millis();
        let dur_ms = (ev.duration * 1000.0).round().max(0.0) as i64;
        let ev_end = ev_start.saturating_add(dur_ms);
        if ev_start <= now_ms + 5_000 && latest_afk.map_or(true, |(ls, _, _)| ev_start >= ls) {
            latest_afk = Some((ev_start, is_afk, ev_end));
        }
    }
    let mask = AfkMask::from_events(afk_events);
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
        for (ps, pe) in mask.active_segments(*s, *e) {
            pieces.push(Piece {
                start: ps,
                end: pe,
                app: app.clone(),
                title: title.trim().to_string(),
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
                    title: piece.title.clone(),
                    cat: piece.cat,
                });
            }
        }
    }
    today_pieces.sort_by_key(|p| (p.start, p.end));

    // --- Today stats -----------------------------------------------------
    let mut today_cat_ms: HashMap<usize, i64> = HashMap::new();
    let mut app_map: HashMap<String, (i64, HashMap<usize, i64>)> = HashMap::new();
    let mut title_map: HashMap<String, TitleAgg> = HashMap::new();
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
        if !p.title.is_empty() {
            let entry = title_map
                .entry(p.title.clone())
                .or_insert_with(|| (0, HashMap::new(), HashMap::new()));
            entry.0 += ms;
            *entry.1.entry(p.cat).or_insert(0) += ms;
            let app_entry = entry
                .2
                .entry(p.app.clone())
                .or_insert_with(|| (0, HashMap::new()));
            app_entry.0 += ms;
            *app_entry.1.entry(p.cat).or_insert(0) += ms;
        }
        add_hours(&mut hours, p.start, p.end);
    }

    let apps = app_outputs(app_map, &cfg.categories);
    let titles = title_outputs(title_map, &cfg.categories);

    // Segments for the day timeline.
    let segments = build_segments(&today_pieces, &cfg.categories);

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

    let afk_today_ms = mask.afk_ms(day_start_ms, now_ms);

    let today = TodayOut {
        total_seconds: secs(total_ms),
        afk_seconds: secs(afk_today_ms),
        productivity_score: productivity_score(&today_cat_ms, &cfg.categories),
        categories: category_outputs(&today_cat_ms, &cfg.categories),
        apps,
        titles,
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

    let chart = build_chart(
        cfg,
        view,
        anchor,
        now,
        chart_window_events,
        chart_afk_events,
    );
    let selection = selection.map(|(start_ms, end_ms)| {
        build_selection(
            cfg,
            now,
            start_ms,
            end_ms,
            chart_window_events,
            chart_afk_events,
        )
    });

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
        chart,
        selection,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn test_config() -> Config {
        let settings = json!({
            "classes": [
                {
                    "name": ["dev"],
                    "rule": {
                        "type": "regex",
                        "regex": "^(code)$|github",
                        "ignore_case": true,
                        "select_keys": ["app", "title"]
                    },
                    "data": {"color": "#7aa2f7", "score": 10}
                },
                {
                    "name": ["web"],
                    "rule": {"type": "regex", "regex": "^firefox$", "select_keys": ["app"]},
                    "data": {"color": "#7dcfff", "score": -3}
                },
                {
                    "name": ["ignored"],
                    "rule": {"type": "regex", "regex": "^lock$"},
                    "data": {"color": "#565f89", "ignore": true}
                },
                {
                    "name": ["Uncategorized"],
                    "rule": {"type": "none"},
                    "data": {"color": "#8a8a8a"}
                }
            ]
        });
        Config {
            categories: Categories::from_settings(&settings).unwrap(),
            ..Config::default()
        }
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
            View::Day,
            date,
            &windows,
            &afks,
            None,
        );
        // code 45m + github 20m; lock ignored
        assert_eq!(report.today.total_seconds, 3900.0);
        assert_eq!(report.today.afk_seconds, 900.0);
        assert_eq!(report.today.productivity_score, 10.0);
        assert_eq!(report.today.categories[0].id, "dev");
        assert_eq!(report.today.categories[0].seconds, 3900.0);
        assert_eq!(report.today.apps.len(), 2);
        assert_eq!(report.today.apps[0].app, "code");
        assert_eq!(report.today.apps[0].seconds, 2700.0);
        assert_eq!(report.today.apps[1].category, "dev");
        assert_eq!(report.today.titles.len(), 2);
        assert_eq!(report.today.titles[0].title, "main.rs");
        assert_eq!(report.today.titles[0].seconds, 2700.0);
        assert_eq!(report.today.titles[0].by_app.len(), 1);
        assert_eq!(report.today.titles[0].by_app[0].app, "code");
        assert_eq!(report.today.titles[0].by_app[0].seconds, 2700.0);
        assert_eq!(report.today.titles[1].title, "GitHub");
        assert_eq!(report.today.titles[1].category, "dev");
        assert_eq!(report.today.titles[1].by_app[0].app, "firefox");
        assert_eq!(report.today.titles[1].by_app[0].seconds, 1200.0);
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
            View::Day,
            date,
            &windows,
            &afks,
            None,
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
            View::Day,
            today,
            &windows,
            &[],
            None,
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
        let date = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let report = build_report(
            &cfg,
            now,
            "host",
            "http://127.0.0.1:5600",
            &[],
            &[],
            false,
            View::Day,
            date,
            &[],
            &[],
            None,
        );
        assert!(!report.available);
        assert_eq!(report.today.total_seconds, 0.0);
        assert!(report.current.is_none());
        assert!(report.today.peak_hour.is_none());
    }

    #[test]
    fn chart_day_has_24_bars_and_marks_current_hour() {
        let cfg = test_config();
        let date = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let now = local_dt(date, 15, 0);
        let windows = vec![
            event(date, 10, 0, 1800.0, win("code", "main.rs")),
            event(date, 14, 30, 1800.0, win("code", "lib.rs")),
        ];
        let chart = build_chart(&cfg, View::Day, date, now, &windows, &[]);
        assert_eq!(chart.view, "day");
        assert_eq!(chart.bars.len(), 24);
        assert_eq!(chart.bars[10].seconds, 1800.0);
        assert_eq!(chart.bars[14].seconds, 1800.0);
        assert!(chart.bars[15].is_current);
        assert!(chart.bars[16].is_future);
        assert!(!chart.bars[10].is_current);
        assert_eq!(chart.bars[10].segments.len(), 1);
        assert_eq!(chart.bars[10].segments[0].id, "dev");
        assert_eq!(chart.bars[10].segments[0].color, "#7aa2f7");
        assert_eq!(chart.bars[10].segments[0].seconds, 1800.0);
        assert!(chart.bars[11].segments.is_empty());
        assert_eq!(chart.total_seconds, 3600.0);
    }

    #[test]
    fn chart_week_keeps_future_days_empty() {
        let cfg = test_config();
        let today = NaiveDate::from_ymd_opt(2026, 12, 16).unwrap(); // Wednesday
        let monday = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let now = local_dt(today, 12, 0);
        let windows = vec![event(monday, 10, 0, 3600.0, win("code", "main.rs"))];
        let chart = build_chart(&cfg, View::Week, today, now, &windows, &[]);
        assert_eq!(chart.bars.len(), 7);
        assert_eq!(chart.week_number, Some(51));
        assert_eq!(chart.bars[0].seconds, 3600.0);
        assert!(chart.bars[2].is_current);
        assert!(chart.bars[3].is_future);
        assert_eq!(chart.bars[3].seconds, 0.0);
        assert_eq!(chart.bars[0].segments.len(), 1);
        assert_eq!(chart.bars[0].segments[0].id, "dev");
        assert_eq!(chart.bars[0].segments[0].seconds, 3600.0);
        assert!(chart.bars[3].segments.is_empty());
        assert!(chart.bars[6].is_future);
    }

    #[test]
    fn chart_month_has_one_bar_per_day() {
        let cfg = test_config();
        let date = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let now = local_dt(date, 15, 0);
        let windows = vec![event(date, 10, 0, 900.0, win("code", "main.rs"))];
        let chart = build_chart(&cfg, View::Month, date, now, &windows, &[]);
        assert_eq!(chart.bars.len(), 31);
        assert_eq!(chart.bars[19].seconds, 900.0);
        assert!(chart.bars[19].is_current);
        assert!(chart.bars[20].is_future);
        assert_eq!(chart.total_seconds, 900.0);
    }

    #[test]
    fn productivity_is_weighted_across_categories() {
        let cfg = test_config();
        let date = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let now = local_dt(date, 15, 0);
        let windows = vec![
            event(date, 10, 0, 1800.0, win("code", "main.rs")),
            event(date, 11, 0, 1800.0, win("firefox", "docs")),
        ];
        let report = build_report(
            &cfg,
            now,
            "host",
            "http://127.0.0.1:5600",
            &windows,
            &[],
            true,
            View::Day,
            date,
            &windows,
            &[],
            None,
        );
        // 30m at +10 and 30m at -3 -> +3.5.
        assert_eq!(report.today.productivity_score, 3.5);
    }

    #[test]
    fn selection_filters_stats_and_subtracts_afk() {
        let cfg = test_config();
        let date = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let now = local_dt(date, 15, 0);
        let windows = vec![event(date, 9, 0, 7200.0, win("code", "main.rs"))];
        let afks = vec![event(date, 10, 0, 900.0, afk("afk"))];
        let sel_start = local_dt(date, 9, 30).timestamp_millis();
        let sel_end = local_dt(date, 10, 30).timestamp_millis();
        let report = build_report(
            &cfg,
            now,
            "host",
            "http://127.0.0.1:5600",
            &windows,
            &afks,
            true,
            View::Day,
            date,
            &windows,
            &afks,
            Some((sel_start, sel_end)),
        );
        let sel = report.selection.expect("selection");
        assert_eq!(sel.total_seconds, 2700.0);
        assert_eq!(sel.afk_seconds, 900.0);
        assert_eq!(sel.productivity_score, 10.0);
        assert_eq!(sel.categories[0].id, "dev");
        assert_eq!(sel.categories[0].seconds, 2700.0);
        assert_eq!(sel.apps[0].app, "code");
        assert_eq!(sel.apps[0].seconds, 2700.0);
        assert_eq!(sel.apps[0].by_category[0].id, "dev");
        assert_eq!(sel.apps[0].by_category[0].seconds, 2700.0);
        assert_eq!(sel.titles.len(), 1);
        assert_eq!(sel.titles[0].title, "main.rs");
        assert_eq!(sel.titles[0].seconds, 2700.0);
        assert_eq!(sel.titles[0].by_category[0].seconds, 2700.0);
        assert_eq!(sel.titles[0].by_app[0].app, "code");
        assert_eq!(sel.titles[0].by_app[0].seconds, 2700.0);
        assert_eq!(sel.segments.len(), 2);
        let seg_seconds: f64 = sel
            .segments
            .iter()
            .map(|s| (s.end_ms - s.start_ms) as f64 / 1000.0)
            .sum();
        assert_eq!(seg_seconds, 2700.0);
        assert!(sel.segments.iter().all(|s| s.category == "dev"));
        assert_eq!(sel.longest_session_seconds, 1800.0);
        assert_eq!(sel.switches, 0);
        let sel_day = sel.day.as_ref().expect("day context");
        assert_eq!(sel_day.date, "2026-12-20");
        assert_eq!(sel_day.start_ms, local_dt(date, 0, 0).timestamp_millis());
        assert_eq!(sel_day.end_ms, local_dt(date.succ_opt().unwrap(), 0, 0).timestamp_millis());
        assert_eq!(sel_day.total_seconds, 6300.0);

        // Selecting the 10:00-11:00 bar must match the chart bar exactly.
        let chart = build_chart(&cfg, View::Day, date, now, &windows, &afks);
        let hour_start = local_dt(date, 10, 0).timestamp_millis();
        let hour_end = local_dt(date, 11, 0).timestamp_millis();
        let hour = build_selection(&cfg, now, hour_start, hour_end, &windows, &afks);
        assert_eq!(chart.bars[10].seconds, hour.total_seconds);
        let cat_sum: f64 = hour.categories.iter().map(|c| c.seconds).sum();
        let app_sum: f64 = hour.apps.iter().map(|a| a.seconds).sum();
        assert_eq!(cat_sum, hour.total_seconds);
        assert_eq!(app_sum, hour.total_seconds);
        // The hour selection keeps the full day context for the timeline.
        let hour_day = hour.day.as_ref().expect("day context for hour");
        assert_eq!(hour_day.total_seconds, 6300.0);
        assert!(hour_day.segments.len() > hour.segments.len());
        let day_seg_seconds: f64 = hour_day
            .segments
            .iter()
            .map(|s| (s.end_ms - s.start_ms) as f64 / 1000.0)
            .sum();
        assert_eq!(day_seg_seconds, 6300.0);
    }
}
