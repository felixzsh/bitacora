use crate::config::{default_config_path, Config};
use crate::report;
use crate::storage::{PlanBlock, PlanSession, Storage};
use chrono::{DateTime, Duration as ChronoDuration, Local, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const SCHEMA_VERSION: u32 = 1;

pub fn default_plan_path() -> PathBuf {
    default_config_path().with_file_name("plan.toml")
}

#[derive(Debug, Deserialize)]
struct RawPlanFile {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    blocks: Vec<RawPlanBlock>,
}

#[derive(Debug, Deserialize)]
struct RawPlanBlock {
    #[serde(default)]
    name: Option<String>,
    #[serde(default, alias = "duration")]
    duration_minutes: Option<f64>,
    #[serde(default)]
    duration_seconds: Option<f64>,
}

pub struct PlanFile {
    pub name: String,
    pub blocks: Vec<(String, i64)>,
}

pub fn parse_plan(text: &str, source: &str) -> Result<PlanFile, String> {
    let raw: RawPlanFile =
        toml::from_str(text).map_err(|e| format!("invalid plan {source}: {e}"))?;
    let name = raw
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Plan")
        .to_string();
    if raw.blocks.is_empty() {
        return Err(format!("plan {source} has no blocks"));
    }
    let mut blocks = Vec::with_capacity(raw.blocks.len());
    for (index, item) in raw.blocks.iter().enumerate() {
        let block_name = item
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("plan {source}: block {} has no name", index + 1))?
            .to_string();
        let seconds = if let Some(seconds) = item.duration_seconds {
            seconds
        } else if let Some(minutes) = item.duration_minutes {
            minutes * 60.0
        } else {
            return Err(format!(
                "plan {source}: block '{}' needs duration_minutes",
                block_name
            ));
        };
        if !seconds.is_finite() || seconds < 1.0 {
            return Err(format!(
                "plan {source}: block '{}' needs a positive duration",
                block_name
            ));
        }
        blocks.push((block_name, seconds.round() as i64));
    }
    Ok(PlanFile { name, blocks })
}

pub fn read_plan(path: &Path) -> Result<PlanFile, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read plan {}: {e}", path.display()))?;
    parse_plan(&text, &path.display().to_string())
}

#[derive(Serialize)]
struct PlanBlockView {
    id: i64,
    position: i64,
    name: String,
    status: String,
    planned_seconds: f64,
    started_ms: Option<i64>,
    ended_ms: Option<i64>,
    actual_seconds: f64,
    focused_seconds: f64,
    afk_seconds: f64,
    productivity_score: f64,
    categories: Vec<report::CategoryOut>,
    apps: Vec<report::AppOut>,
}

#[derive(Serialize)]
struct PlanSessionView {
    id: i64,
    name: String,
    started_ms: i64,
    ended_ms: Option<i64>,
    is_active: bool,
    is_scheduled: bool,
    source_path: Option<String>,
    planned_seconds_total: f64,
    actual_seconds_total: f64,
    focused_seconds_total: f64,
    blocks: Vec<PlanBlockView>,
}

#[derive(Serialize)]
struct PlanStatusOut {
    schema_version: u32,
    now_ms: i64,
    active: Option<PlanSessionView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    completed: Option<PlanSessionView>,
}

#[derive(Serialize)]
struct PlanActionOut {
    schema_version: u32,
    now_ms: i64,
    stopped: bool,
}

#[derive(Serialize)]
struct PlanReviewOut {
    schema_version: u32,
    now_ms: i64,
    from_ms: i64,
    to_ms: i64,
    sessions: Vec<PlanSessionView>,
}

#[derive(Serialize)]
pub struct PlanReportValue {
    schema_version: u32,
    now_ms: i64,
    active: Option<PlanSessionView>,
    sessions: Vec<PlanSessionView>,
    occurrences: Vec<PlanSessionView>,
    selected: Option<PlanSessionView>,
    selected_key: Option<String>,
    prev_key: Option<String>,
    next_key: Option<String>,
    insights: PlanInsightsOut,
}

#[derive(Serialize)]
struct PlanBlockDeviationOut {
    name: String,
    planned_seconds: f64,
    actual_seconds: f64,
    deviation_seconds: f64,
}

#[derive(Serialize)]
struct PlanSequenceUsageOut {
    name: String,
    sessions: i64,
}

#[derive(Serialize)]
struct PlanInsightsOut {
    window_days: u32,
    blocks_completed: u32,
    planned_seconds: f64,
    actual_seconds: f64,
    accuracy_percent: Option<f64>,
    overtime_blocks: u32,
    early_blocks: u32,
    most_deviated: Option<PlanBlockDeviationOut>,
    streak_days: u32,
    most_used_sequence: Option<PlanSequenceUsageOut>,
}

fn block_view(
    cfg: &Config,
    storage: &Storage,
    block: &PlanBlock,
    now_ms: i64,
) -> Result<PlanBlockView, String> {
    let (range_start, range_end, actual_seconds) = match (block.started_ms, block.ended_ms) {
        (Some(start), Some(end)) => {
            let end = end.max(start);
            (start, end, (end - start) as f64 / 1000.0)
        }
        (Some(start), None) => {
            let end = now_ms.max(start);
            (start, end, (end - start) as f64 / 1000.0)
        }
        _ => (0, 0, 0.0),
    };
    let (categories, apps, focused_seconds, afk_seconds, productivity_score) =
        if range_end > range_start {
            let window_events = storage.window_events(range_start, range_end)?;
            let afk_events = storage.afk_events(range_start, range_end)?;
            let now_dt = DateTime::<Utc>::from_timestamp_millis(now_ms)
                .unwrap_or_else(Utc::now);
            let selection = report::selection_for_range(
                cfg,
                now_dt,
                range_start,
                range_end,
                &window_events,
                &afk_events,
            );
            (
                selection.categories,
                selection.apps,
                selection.total_seconds,
                selection.afk_seconds,
                selection.productivity_score,
            )
        } else {
            (Vec::new(), Vec::new(), 0.0, 0.0, 0.0)
        };
    Ok(PlanBlockView {
        id: block.id,
        position: block.position,
        name: block.name.clone(),
        status: block.status.clone(),
        planned_seconds: block.planned_seconds as f64,
        started_ms: block.started_ms,
        ended_ms: block.ended_ms,
        actual_seconds,
        focused_seconds,
        afk_seconds,
        productivity_score,
        categories,
        apps,
    })
}

fn session_view(
    cfg: &Config,
    storage: &Storage,
    session: &PlanSession,
    blocks: &[PlanBlock],
    now_ms: i64,
) -> Result<PlanSessionView, String> {
    let mut views = Vec::with_capacity(blocks.len());
    for block in blocks {
        views.push(block_view(cfg, storage, block, now_ms)?);
    }
    let planned_seconds_total = views.iter().map(|b| b.planned_seconds).sum();
    let actual_seconds_total = views.iter().map(|b| b.actual_seconds).sum();
    let focused_seconds_total = views.iter().map(|b| b.focused_seconds).sum();
    Ok(PlanSessionView {
        id: session.id,
        name: session.name.clone(),
        started_ms: session.started_ms,
        ended_ms: session.ended_ms,
        is_active: session.ended_ms.is_none(),
        is_scheduled: false,
        source_path: session.source_path.clone(),
        planned_seconds_total,
        actual_seconds_total,
        focused_seconds_total,
        blocks: views,
    })
}

fn occurrence_view(occ: &crate::storage::PlanOccurrence) -> PlanSessionView {
    let parsed = crate::schedule::plan_occurrence_blocks(&occ.sequence_path).unwrap_or_default();
    let mut blocks = Vec::with_capacity(parsed.len());
    let mut planned_total = 0i64;
    for (index, (name, planned_seconds)) in parsed.iter().enumerate() {
        planned_total += *planned_seconds;
        blocks.push(PlanBlockView {
            id: -(index as i64 + 1),
            position: index as i64,
            name: name.clone(),
            status: "pending".into(),
            planned_seconds: *planned_seconds as f64,
            started_ms: None,
            ended_ms: None,
            actual_seconds: 0.0,
            focused_seconds: 0.0,
            afk_seconds: 0.0,
            productivity_score: 0.0,
            categories: Vec::new(),
            apps: Vec::new(),
        });
    }
    if planned_total <= 0 {
        planned_total = occ.planned_seconds;
    }
    PlanSessionView {
        id: occ.id,
        name: occ.name.clone(),
        started_ms: occ.scheduled_start_ms,
        ended_ms: None,
        is_active: false,
        is_scheduled: true,
        source_path: Some(occ.sequence_path.clone()),
        planned_seconds_total: planned_total as f64,
        actual_seconds_total: 0.0,
        focused_seconds_total: 0.0,
        blocks,
    }
}

fn active_view(
    cfg: &Config,
    storage: &Storage,
    now_ms: i64,
) -> Result<Option<PlanSessionView>, String> {
    let Some((session, blocks)) = storage.active_plan_session()? else {
        return Ok(None);
    };
    Ok(Some(session_view(cfg, storage, &session, &blocks, now_ms)?))
}

pub fn status_json(storage: &Storage, cfg: &Config, now_ms: i64) -> Result<String, String> {
    let active = active_view(cfg, storage, now_ms)?;
    serde_json::to_string(&PlanStatusOut {
        schema_version: SCHEMA_VERSION,
        now_ms,
        active,
        completed: None,
    })
    .map_err(|e| e.to_string())
}

pub fn start(
    storage: &Storage,
    cfg: &Config,
    plan_path: &Path,
    now_ms: i64,
) -> Result<String, String> {
    let plan = read_plan(plan_path)?;
    let source = plan_path.display().to_string();
    let (session, blocks) =
        storage.start_plan_session(&plan.name, &plan.blocks, Some(&source), now_ms)?;
    let view = session_view(cfg, storage, &session, &blocks, now_ms)?;
    serde_json::to_string(&PlanStatusOut {
        schema_version: SCHEMA_VERSION,
        now_ms,
        active: Some(view),
        completed: None,
    })
    .map_err(|e| e.to_string())
}

pub fn start_occurrence(
    storage: &Storage,
    cfg: &Config,
    occurrence_id: i64,
    now_ms: i64,
) -> Result<String, String> {
    let occ = storage
        .load_plan_occurrence(occurrence_id)?
        .ok_or_else(|| "unknown scheduled plan".to_string())?;
    if occ.status == "missed" {
        return Err("scheduled plan was missed".into());
    }
    if occ.status != "scheduled" {
        return Err(format!("scheduled plan is already {}", occ.status));
    }
    let today = crate::schedule::local_today_start_ms(now_ms);
    if occ.scheduled_start_ms < today {
        storage.mark_missed_occurrences(today)?;
        return Err("scheduled plan was missed".into());
    }
    let plan = read_plan(Path::new(&occ.sequence_path))?;
    let (session, blocks) = storage.start_plan_session_with_occurrence(
        &occ.name,
        &plan.blocks,
        Some(&occ.sequence_path),
        now_ms,
        Some(occ.id),
    )?;
    let view = session_view(cfg, storage, &session, &blocks, now_ms)?;
    serde_json::to_string(&PlanStatusOut {
        schema_version: SCHEMA_VERSION,
        now_ms,
        active: Some(view),
        completed: None,
    })
    .map_err(|e| e.to_string())
}

pub fn next(storage: &Storage, cfg: &Config, now_ms: i64) -> Result<String, String> {
    let Some((session, blocks)) = storage.next_plan_block(now_ms)? else {
        return Err("no active plan session".into());
    };
    let view = session_view(cfg, storage, &session, &blocks, now_ms)?;
    if session.ended_ms.is_some() {
        serde_json::to_string(&PlanStatusOut {
            schema_version: SCHEMA_VERSION,
            now_ms,
            active: None,
            completed: Some(view),
        })
    } else {
        serde_json::to_string(&PlanStatusOut {
            schema_version: SCHEMA_VERSION,
            now_ms,
            active: Some(view),
            completed: None,
        })
    }
    .map_err(|e| e.to_string())
}

pub fn stop(storage: &Storage, now_ms: i64) -> Result<String, String> {
    let stopped = storage.stop_plan_session(now_ms)?;
    if !stopped {
        return Err("no active plan session".into());
    }
    serde_json::to_string(&PlanActionOut {
        schema_version: SCHEMA_VERSION,
        now_ms,
        stopped,
    })
    .map_err(|e| e.to_string())
}

pub fn review_json(
    storage: &Storage,
    cfg: &Config,
    from_ms: i64,
    to_ms: i64,
    now_ms: i64,
) -> Result<String, String> {
    let mut sessions = Vec::new();
    for (session, blocks) in storage.plan_sessions_between(from_ms, to_ms)? {
        sessions.push(session_view(cfg, storage, &session, &blocks, now_ms)?);
    }
    serde_json::to_string(&PlanReviewOut {
        schema_version: SCHEMA_VERSION,
        now_ms,
        from_ms,
        to_ms,
        sessions,
    })
    .map_err(|e| e.to_string())
}

fn parse_plan_key(key: &str) -> Option<(&str, i64)> {
    let (kind, raw_id) = key.trim().split_once(':')?;
    let id = raw_id.parse::<i64>().ok()?;
    if kind == "s" || kind == "o" {
        Some((kind, id))
    } else {
        None
    }
}

pub fn report_value(
    storage: &Storage,
    cfg: &Config,
    from_ms: i64,
    to_ms: i64,
    selected_key: Option<&str>,
    now_ms: i64,
) -> Result<PlanReportValue, String> {
    let active = active_view(cfg, storage, now_ms)?;
    let pairs = storage.plan_sessions_between(from_ms, to_ms)?;
    let mut sessions = Vec::new();
    for (session, blocks) in &pairs {
        sessions.push(session_view(cfg, storage, session, blocks, now_ms)?);
    }
    let occurrence_rows = storage.occurrences_between(from_ms, to_ms)?;
    let mut occurrences = Vec::new();
    for occ in &occurrence_rows {
        occurrences.push(occurrence_view(occ));
    }
    let mut selected: Option<PlanSessionView> = None;
    let mut chosen_key: Option<String> = None;
    if let Some(key) = selected_key.and_then(parse_plan_key) {
        match key.0 {
            "s" => {
                if let Ok((session, blocks)) = storage.load_plan_session(key.1) {
                    selected = Some(session_view(cfg, storage, &session, &blocks, now_ms)?);
                    chosen_key = Some(format!("s:{}", session.id));
                }
            }
            "o" => {
                if let Some(occ) = storage.load_plan_occurrence(key.1)? {
                    if occ.status == "scheduled" {
                        selected = Some(occurrence_view(&occ));
                        chosen_key = Some(format!("o:{}", occ.id));
                    }
                }
            }
            _ => {}
        }
    }
    if chosen_key.is_none() {
        if let Some((session, blocks)) = pairs.last() {
            selected = Some(session_view(cfg, storage, session, blocks, now_ms)?);
            chosen_key = Some(format!("s:{}", session.id));
        } else if let Some(occ) = occurrence_rows.last() {
            selected = Some(occurrence_view(occ));
            chosen_key = Some(format!("o:{}", occ.id));
        }
    }
    let mut prev_key = None;
    let mut next_key = None;
    if let Some(key) = chosen_key.as_deref().and_then(parse_plan_key) {
        let time_ms = match key.0 {
            "s" => storage
                .load_plan_session(key.1)
                .ok()
                .map(|(s, _)| s.started_ms),
            "o" => storage
                .load_plan_occurrence(key.1)
                .ok()
                .flatten()
                .map(|o| o.scheduled_start_ms),
            _ => None,
        };
        if let Some(time_ms) = time_ms {
            prev_key = storage.plan_nav_neighbor(time_ms, key.0, key.1, -1)?;
            next_key = storage.plan_nav_neighbor(time_ms, key.0, key.1, 1)?;
        }
    }
    let insights = build_plan_insights(storage, cfg, now_ms)?;
    Ok(PlanReportValue {
        schema_version: SCHEMA_VERSION,
        now_ms,
        active,
        sessions,
        occurrences,
        selected,
        selected_key: chosen_key,
        prev_key,
        next_key,
        insights,
    })
}

fn round_one(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn build_plan_insights(
    storage: &Storage,
    cfg: &Config,
    now_ms: i64,
) -> Result<PlanInsightsOut, String> {
    let window_days = cfg.plan.insights_window_days.max(1) as i64;
    let since_ms = now_ms.saturating_sub(window_days * 86_400_000);
    let pairs = storage.plan_sessions_between(since_ms, now_ms.saturating_add(1))?;
    let mut blocks_completed = 0u32;
    let mut planned_total = 0.0f64;
    let mut actual_total = 0.0f64;
    let mut abs_dev_total = 0.0f64;
    let mut overtime_blocks = 0u32;
    let mut early_blocks = 0u32;
    let mut most: Option<(f64, PlanBlockDeviationOut)> = None;
    for (_session, blocks) in pairs {
        for block in blocks {
            let (Some(start), Some(end)) = (block.started_ms, block.ended_ms) else {
                continue;
            };
            if end < since_ms || start > now_ms {
                continue;
            }
            let planned = block.planned_seconds.max(0) as f64;
            let actual = ((end.max(start) - start).max(0) as f64) / 1000.0;
            let dev = actual - planned;
            blocks_completed += 1;
            planned_total += planned;
            actual_total += actual;
            abs_dev_total += dev.abs();
            if dev > 0.0 {
                overtime_blocks += 1;
            } else if dev < 0.0 {
                early_blocks += 1;
            }
            if most.as_ref().map_or(true, |(m, _)| dev.abs() > m.abs()) {
                most = Some((
                    dev,
                    PlanBlockDeviationOut {
                        name: block.name.clone(),
                        planned_seconds: planned,
                        actual_seconds: actual,
                        deviation_seconds: dev,
                    },
                ));
            }
        }
    }
    let accuracy_percent = if planned_total > 0.0 {
        Some(round_one(
            (100.0 * (1.0 - abs_dev_total / planned_total)).clamp(0.0, 100.0),
        ))
    } else {
        None
    };
    let today = DateTime::<Utc>::from_timestamp_millis(now_ms)
        .map(|dt| dt.with_timezone(&Local).date_naive())
        .unwrap_or_else(|| Local::now().date_naive());
    let dates: HashSet<NaiveDate> = storage
        .plan_session_start_times()?
        .into_iter()
        .filter_map(|ms| {
            DateTime::<Utc>::from_timestamp_millis(ms)
                .map(|dt| dt.with_timezone(&Local).date_naive())
        })
        .collect();
    let mut cursor = if dates.contains(&today) {
        today
    } else {
        today - ChronoDuration::days(1)
    };
    let mut streak_days = 0u32;
    while dates.contains(&cursor) {
        streak_days += 1;
        cursor -= ChronoDuration::days(1);
    }
    let most_used_sequence = storage
        .most_used_sequence()?
        .map(|(name, sessions)| PlanSequenceUsageOut { name, sessions });
    Ok(PlanInsightsOut {
        window_days: window_days as u32,
        blocks_completed,
        planned_seconds: round_one(planned_total),
        actual_seconds: round_one(actual_total),
        accuracy_percent,
        overtime_blocks,
        early_blocks,
        most_deviated: most.map(|(_, block)| block),
        streak_days,
        most_used_sequence,
    })
}

pub struct NotificationState {
    session_id: Option<i64>,
    seen: HashSet<String>,
}

impl NotificationState {
    pub fn new() -> Self {
        Self {
            session_id: None,
            seen: HashSet::new(),
        }
    }
}

fn minutes_text(seconds: i64) -> String {
    let minutes = seconds as f64 / 60.0;
    if (minutes.fract()).abs() < f64::EPSILON {
        format!("{}", minutes as i64)
    } else {
        format!("{minutes:.1}")
    }
}

pub fn collect_notifications(
    cfg: &Config,
    session: &PlanSession,
    block: &PlanBlock,
    now_ms: i64,
    state: &mut NotificationState,
) -> Vec<(String, String)> {
    if !cfg.plan.notifications {
        return Vec::new();
    }
    if state.session_id != Some(session.id) {
        state.session_id = Some(session.id);
        state.seen.clear();
    }
    let Some(start) = block.started_ms else {
        return Vec::new();
    };
    let elapsed_ms = now_ms - start;
    if elapsed_ms < 0 {
        return Vec::new();
    }
    let planned_ms = block.planned_seconds.saturating_mul(1000);
    let mut out = Vec::new();
    let before_minutes = cfg.plan.notify_before_minutes as i64;
    if before_minutes > 0 {
        let before_ms = planned_ms - before_minutes * 60_000;
        if elapsed_ms >= before_ms && elapsed_ms < planned_ms {
            let key = format!("before:{}", block.id);
            if state.seen.insert(key) {
                out.push((
                    session.name.clone(),
                    format!("{} ends in {} minutes", block.name, before_minutes),
                ));
            }
        }
    }
    if elapsed_ms >= planned_ms {
        let over_ms = elapsed_ms - planned_ms;
        let interval_ms = cfg.plan.notify_after_every_minutes as i64 * 60_000;
        let intervals = if interval_ms > 0 { over_ms / interval_ms } else { 0 };
        if intervals == 0 {
            let key = format!("at:{}", block.id);
            if state.seen.insert(key) {
                out.push((
                    session.name.clone(),
                    format!(
                        "{} reached {} minutes",
                        block.name,
                        minutes_text(block.planned_seconds)
                    ),
                ));
            }
        } else {
            let key = format!("overtime:{}:{}", block.id, intervals);
            if state.seen.insert(key) {
                out.push((
                    session.name.clone(),
                    format!(
                        "Overtime: +{}m for {}",
                        over_ms / 60_000,
                        block.name
                    ),
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::categories::Categories;
    use serde_json::json;
    use std::path::PathBuf;

    fn temp_path(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "focustime-plan-{}-{tag}-{nanos}.db",
            std::process::id()
        ))
    }

    fn test_cfg() -> Config {
        let mut cfg = Config::default();
        cfg.categories = Categories::from_settings(&json!({
            "classes": [
                {"name": ["Dev"], "rule": {"type": "regex", "regex": "^code$",
                 "select_keys": ["app"]}, "data": {"color": "#7aa2f7"}},
                {"name": ["Web"], "rule": {"type": "regex", "regex": "^firefox$",
                 "select_keys": ["app"]}, "data": {"color": "#7dcfff"}},
                {"name": ["Uncategorized"], "rule": {"type": "none"}}
            ]
        }))
        .unwrap();
        cfg.categories_configured = true;
        cfg
    }

    #[test]
    fn parses_toml_plans_and_rejects_invalid_ones() {
        let plan = parse_plan(
            r#"
name = "Morning"
[[blocks]]
name = "Design"
duration_minutes = 45
[[blocks]]
name = "Code"
duration = 1.5
"#,
            "test.toml",
        )
        .unwrap();
        assert_eq!(plan.name, "Morning");
        assert_eq!(plan.blocks.len(), 2);
        assert_eq!(plan.blocks[0].1, 2700);
        assert_eq!(plan.blocks[1].1, 90);
        assert!(parse_plan("", "empty.toml").is_err());
        assert!(parse_plan(
            "[[blocks]]\nname = \"x\"\nduration_minutes = 0\n",
            "bad.toml"
        )
        .is_err());
        assert!(parse_plan("[[blocks]]\nname = \"x\"\n", "bad2.toml").is_err());
    }

    #[test]
    fn plan_session_lifecycle_and_review_stats() {
        let path = temp_path("flow");
        let storage = Storage::open(&path).unwrap();
        let cfg = test_cfg();
        let t0 = 1_700_000_000_000i64;
        let (session, blocks) = storage
            .start_plan_session(
                "Morning",
                &[("Design".into(), 1800), ("Code".into(), 900)],
                Some("plan.toml"),
                t0,
            )
            .unwrap();
        assert_eq!(session.name, "Morning");
        assert_eq!(blocks[0].status, "active");
        assert_eq!(blocks[1].status, "pending");
        assert!(storage
            .start_plan_session("Other", &[("X".into(), 60)], None, t0)
            .is_err());

        // Work happens during the first block.
        storage
            .import_window_event(t0 + 60_000, t0 + 660_000, "code", "main.rs", true)
            .unwrap();
        let status: serde_json::Value =
            serde_json::from_str(&status_json(&storage, &cfg, t0 + 660_000).unwrap()).unwrap();
        let block = &status["active"]["blocks"][0];
        assert_eq!(block["actual_seconds"], 660.0);
        assert_eq!(block["focused_seconds"], 600.0);
        assert_eq!(block["categories"][0]["id"], "Dev");

        // Next closes block 1 and starts block 2.
        let next_json: serde_json::Value =
            serde_json::from_str(&next(&storage, &cfg, t0 + 660_000).unwrap()).unwrap();
        assert_eq!(next_json["active"]["blocks"][0]["status"], "done");
        assert_eq!(next_json["active"]["blocks"][0]["ended_ms"], t0 + 660_000);
        assert_eq!(next_json["active"]["blocks"][1]["status"], "active");

        // Last next finishes the session.
        let done: serde_json::Value =
            serde_json::from_str(&next(&storage, &cfg, t0 + 800_000).unwrap()).unwrap();
        assert!(done["active"].is_null());
        assert_eq!(done["completed"]["ended_ms"], t0 + 800_000);
        assert_eq!(done["completed"]["blocks"][1]["ended_ms"], t0 + 800_000);

        let review: serde_json::Value = serde_json::from_str(
            &review_json(&storage, &cfg, t0 - 1000, t0 + 900_000, t0 + 900_000).unwrap(),
        )
        .unwrap();
        assert_eq!(review["sessions"][0]["name"], "Morning");

        let planned = storage
            .start_plan_session("Evening", &[("Read".into(), 300)], None, t0 + 900_000)
            .unwrap();
        assert_eq!(planned.0.name, "Evening");
        assert!(storage.stop_plan_session(t0 + 960_000).unwrap());
        assert!(storage.active_plan_session().unwrap().is_none());
        assert!(!storage.stop_plan_session(t0 + 970_000).unwrap());

        let morning_key = format!("s:{}", session.id);
        let evening_key = format!("s:{}", planned.0.id);
        let morning = report_value(
            &storage,
            &cfg,
            t0 - 1000,
            t0 + 1_000_000,
            Some(&morning_key),
            t0 + 970_000,
        )
        .unwrap();
        assert_eq!(morning.selected.as_ref().unwrap().name, "Morning");
        assert_eq!(morning.prev_key, None);
        assert_eq!(morning.next_key, Some(evening_key.clone()));
        assert_eq!(morning.sessions.len(), 2);
        let morning_value = serde_json::to_value(&morning).unwrap();
        let insights = &morning_value["insights"];
        assert_eq!(insights["blocks_completed"], 3);
        assert!(insights["accuracy_percent"].as_f64().unwrap() > 0.0);
        assert_eq!(insights["streak_days"], 1);
        assert_eq!(insights["most_used_sequence"]["sessions"], 1);
        assert!(insights["most_deviated"]["name"].is_string());

        let evening = report_value(
            &storage,
            &cfg,
            t0 - 1000,
            t0 + 1_000_000,
            Some(&evening_key),
            t0 + 970_000,
        )
        .unwrap();
        assert_eq!(evening.selected.as_ref().unwrap().name, "Evening");
        assert_eq!(evening.prev_key, Some(morning_key));
        assert_eq!(evening.next_key, None);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn notifications_fire_before_at_and_overtime_once() {
        let mut cfg = Config::default();
        cfg.plan.notify_before_minutes = 5;
        cfg.plan.notify_after_every_minutes = 5;
        let session = PlanSession {
            id: 1,
            name: "Morning".into(),
            started_ms: 0,
            ended_ms: None,
            source_path: None,
            occurrence_id: None,
        };
        let block = PlanBlock {
            id: 7,
            session_id: 1,
            position: 0,
            name: "Design".into(),
            planned_seconds: 1800,
            started_ms: Some(0),
            ended_ms: None,
            status: "active".into(),
        };
        let mut state = NotificationState::new();
        // 20m in: nothing yet.
        assert!(collect_notifications(&cfg, &session, &block, 1_200_000, &mut state).is_empty());
        // 26m in: before notification (5m left).
        let before = collect_notifications(&cfg, &session, &block, 1_560_000, &mut state);
        assert_eq!(before.len(), 1);
        assert!(before[0].1.contains("ends in 5 minutes"));
        assert!(collect_notifications(&cfg, &session, &block, 1_590_000, &mut state).is_empty());
        // 30m in: reached planned.
        let at = collect_notifications(&cfg, &session, &block, 1_800_000, &mut state);
        assert_eq!(at.len(), 1);
        assert!(at[0].1.contains("reached 30 minutes"));
        assert!(collect_notifications(&cfg, &session, &block, 1_830_000, &mut state).is_empty());
        // 36m in: 5m overtime interval.
        let over = collect_notifications(&cfg, &session, &block, 2_160_000, &mut state);
        assert_eq!(over.len(), 1);
        assert!(over[0].1.contains("Overtime: +6m"));
        cfg.plan.notifications = false;
        assert!(collect_notifications(&cfg, &session, &block, 2_500_000, &mut state).is_empty());
    }
}
