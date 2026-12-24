use crate::config::{default_config_path, Config};
use crate::plan::{parse_plan, read_plan};
use crate::storage::{PlanSchedule, Storage};
use chrono::{DateTime, Datelike, Duration as ChronoDuration, Local, NaiveDate, TimeZone};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const SCHEMA_VERSION: u32 = 1;

pub fn sequences_dir() -> PathBuf {
    default_config_path()
        .parent()
        .map(|p| p.join("sequences"))
        .unwrap_or_else(|| PathBuf::from("sequences"))
}

pub fn resolve_sequence_path(input: &str) -> PathBuf {
    let raw = input.trim();
    let mut path = PathBuf::from(raw);
    if let Some(rest) = raw.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            path = PathBuf::from(home).join(rest);
        }
    }
    if path.exists() || raw.contains('/') {
        return path;
    }
    let name = if raw.ends_with(".toml") {
        raw.to_string()
    } else {
        format!("{raw}.toml")
    };
    sequences_dir().join(name)
}

fn parse_date(value: &str, label: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d")
        .map_err(|e| format!("invalid {label} '{value}': {e}"))
}

fn parse_time_minutes(value: &str) -> Result<i64, String> {
    let parts: Vec<&str> = value.trim().split(':').collect();
    if parts.is_empty() || parts.len() > 2 {
        return Err(format!("invalid --time '{value}' (use HH:MM)"));
    }
    let hour: i64 = parts[0]
        .parse()
        .map_err(|_| format!("invalid --time '{value}' (use HH:MM)"))?;
    let minute: i64 = if parts.len() == 2 {
        parts[1]
            .parse()
            .map_err(|_| format!("invalid --time '{value}' (use HH:MM)"))?
    } else {
        0
    };
    if !(0..=23).contains(&hour) || !(0..=59).contains(&minute) {
        return Err(format!("invalid --time '{value}' (use HH:MM)"));
    }
    Ok(hour * 60 + minute)
}

fn parse_weekdays(value: &str) -> Result<i64, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("all") {
        return Ok(0);
    }
    let mut mask = 0i64;
    for token in value.split(',') {
        let key = token.trim().to_ascii_lowercase();
        if key.is_empty() {
            continue;
        }
        let bit = match key.as_str() {
            "mon" | "monday" | "1" => 0,
            "tue" | "tuesday" | "2" => 1,
            "wed" | "wednesday" | "3" => 2,
            "thu" | "thursday" | "4" => 3,
            "fri" | "friday" | "5" => 4,
            "sat" | "saturday" | "6" => 5,
            "sun" | "sunday" | "7" | "0" => 6,
            _ => return Err(format!("invalid weekday '{token}'")),
        };
        mask |= 1 << bit;
    }
    Ok(mask)
}

fn local_midnight_ms(date: NaiveDate) -> Result<i64, String> {
    let naive = date.and_hms_opt(0, 0, 0).ok_or("invalid date")?;
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|dt| dt.timestamp_millis())
        .ok_or_else(|| format!("cannot resolve local time for {date}"))
}

pub fn local_today_start_ms(now_ms: i64) -> i64 {
    let today = DateTime::<chrono::Utc>::from_timestamp_millis(now_ms)
        .map(|dt| dt.with_timezone(&Local).date_naive())
        .unwrap_or_else(|| Local::now().date_naive());
    local_midnight_ms(today).unwrap_or(now_ms)
}

fn occurrence_starts(
    start_date: NaiveDate,
    end_date: NaiveDate,
    time_minutes: i64,
    every_days: i64,
    weekdays_mask: i64,
) -> Result<Vec<i64>, String> {
    let mut out = Vec::new();
    let mut date = start_date;
    let step = every_days.max(1);
    while date <= end_date {
        let weekday = date.weekday().num_days_from_monday() as i64;
        let allowed = weekdays_mask == 0 || (weekdays_mask & (1 << weekday)) != 0;
        if allowed {
            let hour = (time_minutes / 60) as u32;
            let minute = (time_minutes % 60) as u32;
            let naive = date
                .and_hms_opt(hour, minute, 0)
                .ok_or_else(|| format!("invalid scheduled time on {date}"))?;
            let dt = Local
                .from_local_datetime(&naive)
                .earliest()
                .ok_or_else(|| format!("cannot resolve local time for {date}"))?;
            out.push(dt.timestamp_millis());
            if out.len() > 20_000 {
                return Err("schedule would create more than 20000 occurrences".into());
            }
        }
        date += ChronoDuration::days(step);
    }
    Ok(out)
}

fn validate_schedule_conflicts(
    starts: &[i64],
    planned_ms: i64,
    existing: &[(i64, String, i64, i64)],
) -> Result<(), String> {
    for pair in starts.windows(2) {
        if pair[0] + planned_ms > pair[1] {
            return Err(format!(
                "schedule occurrences overlap each other at {} and {}",
                format_local_ms(pair[0]),
                format_local_ms(pair[1])
            ));
        }
    }
    for start in starts {
        let end = start.saturating_add(planned_ms);
        for (_, other_name, other_start, other_end) in existing {
            if *start < *other_end && end > *other_start {
                return Err(format!(
                    "schedule conflicts with '{}' at {}",
                    other_name,
                    format_local_ms(*other_start)
                ));
            }
        }
    }
    Ok(())
}

fn format_local_ms(ms: i64) -> String {
    DateTime::<chrono::Utc>::from_timestamp_millis(ms)
        .map(|dt| dt.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| ms.to_string())
}

pub struct ScheduleInput {
    pub sequence: String,
    pub name: Option<String>,
    pub time: String,
    pub from_date: String,
    pub to_date: Option<String>,
    pub every_days: Option<i64>,
    pub weekdays: Option<String>,
}

pub struct ScheduleEditInput {
    pub sequence: Option<String>,
    pub name: Option<String>,
    pub time: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub every_days: Option<i64>,
    pub weekdays: Option<String>,
}

#[derive(Serialize)]
struct ScheduleOut {
    id: i64,
    name: String,
    sequence_path: String,
    time: String,
    start_date: String,
    end_date: String,
    every_days: i64,
    weekdays: Vec<String>,
    enabled: bool,
    created_ms: i64,
}

fn schedule_out(schedule: &PlanSchedule) -> ScheduleOut {
    let h = schedule.time_minutes / 60;
    let m = schedule.time_minutes % 60;
    let names = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    let mut weekdays = Vec::new();
    if schedule.weekdays_mask == 0 {
        weekdays.extend(names.iter().map(|s| s.to_string()));
    } else {
        for (i, name) in names.iter().enumerate() {
            if schedule.weekdays_mask & (1 << i) != 0 {
                weekdays.push((*name).to_string());
            }
        }
    }
    ScheduleOut {
        id: schedule.id,
        name: schedule.name.clone(),
        sequence_path: schedule.sequence_path.clone(),
        time: format!("{h:02}:{m:02}"),
        start_date: schedule.start_date.clone(),
        end_date: schedule.end_date.clone(),
        every_days: schedule.every_days,
        weekdays,
        enabled: schedule.enabled,
        created_ms: schedule.created_ms,
    }
}

#[derive(Serialize)]
struct ScheduleCreated {
    schema_version: u32,
    schedule: ScheduleOut,
    occurrence_count: usize,
    occurrences: Vec<i64>,
}

pub fn create_schedule(
    storage: &Storage,
    input: &ScheduleInput,
    now_ms: i64,
) -> Result<String, String> {
    let path = resolve_sequence_path(&input.sequence);
    let plan = read_plan(&path)?;
    let absolute = std::fs::canonicalize(&path).unwrap_or(path);
    let sequence_path = absolute.display().to_string();
    let name = input
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&plan.name)
        .to_string();
    let time_minutes = parse_time_minutes(&input.time)?;
    let start_date = parse_date(&input.from_date, "--from-date")?;
    let end_date = match input.to_date.as_deref() {
        Some(value) if !value.trim().is_empty() => parse_date(value, "--to-date")?,
        _ => start_date,
    };
    if end_date < start_date {
        return Err("--to-date must be on or after --from-date".into());
    }
    let every_days = input.every_days.unwrap_or(1).max(1);
    let weekdays_mask = match input.weekdays.as_deref() {
        Some(value) if !value.trim().is_empty() => parse_weekdays(value)?,
        _ => 0,
    };
    let planned_seconds: i64 = plan.blocks.iter().map(|(_, secs)| *secs).sum();
    if planned_seconds <= 0 {
        return Err("sequence has no planned time".into());
    }
    let planned_ms = planned_seconds.saturating_mul(1000);
    let starts = occurrence_starts(
        start_date,
        end_date,
        time_minutes,
        every_days,
        weekdays_mask,
    )?;
    if starts.is_empty() {
        return Err("no occurrences match this schedule".into());
    }
    let existing = storage.plan_occurrence_spans()?;
    validate_schedule_conflicts(&starts, planned_ms, &existing)?;
    let rows: Vec<(i64, i64)> = starts
        .iter()
        .map(|start| (*start, planned_seconds))
        .collect();
    let schedule = storage.insert_plan_schedule(
        &sequence_path,
        &name,
        time_minutes,
        &start_date.format("%Y-%m-%d").to_string(),
        &end_date.format("%Y-%m-%d").to_string(),
        every_days,
        weekdays_mask,
        now_ms,
        &rows,
    )?;
    let out = ScheduleCreated {
        schema_version: SCHEMA_VERSION,
        schedule: schedule_out(&schedule),
        occurrence_count: starts.len(),
        occurrences: starts,
    };
    serde_json::to_string(&out).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct ScheduleEdited {
    schema_version: u32,
    schedule: ScheduleOut,
    removed_occurrences: usize,
    occurrence_count: usize,
    occurrences: Vec<i64>,
}

pub fn edit_schedule(
    storage: &Storage,
    id: i64,
    input: &ScheduleEditInput,
    now_ms: i64,
) -> Result<String, String> {
    if input.sequence.is_none()
        && input.name.is_none()
        && input.time.is_none()
        && input.from_date.is_none()
        && input.to_date.is_none()
        && input.every_days.is_none()
        && input.weekdays.is_none()
    {
        return Err("plan edit requires at least one of --sequence, --time, \
--from-date, --to-date, --every-days, --weekdays or --name"
            .into());
    }
    mark_missed(storage, now_ms)?;
    let old = storage
        .load_plan_schedule(id)?
        .ok_or_else(|| format!("schedule {id} not found"))?;
    let sequence_value = input
        .sequence
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let sequence_path = if let Some(value) = sequence_value {
        let path = resolve_sequence_path(value);
        let absolute = std::fs::canonicalize(&path).unwrap_or(path);
        absolute.display().to_string()
    } else {
        old.sequence_path.clone()
    };
    let plan = read_plan(Path::new(&sequence_path))?;
    let name = match input.name.as_deref() {
        Some(value) if !value.trim().is_empty() => value.trim().to_string(),
        Some(_) => plan.name.clone(),
        None if sequence_value.is_some() => plan.name.clone(),
        None => old.name.clone(),
    };
    let time_minutes = match input.time.as_deref() {
        Some(value) => parse_time_minutes(value)?,
        None => old.time_minutes,
    };
    let start_date = match input.from_date.as_deref() {
        Some(value) if !value.trim().is_empty() => parse_date(value, "--from-date")?,
        _ => parse_date(&old.start_date, "--from-date")?,
    };
    let end_date = match input.to_date.as_deref() {
        Some(value) if !value.trim().is_empty() => parse_date(value, "--to-date")?,
        _ => parse_date(&old.end_date, "--to-date")?,
    };
    if end_date < start_date {
        return Err("--to-date must be on or after --from-date".into());
    }
    let every_days = input.every_days.unwrap_or(old.every_days).max(1);
    let weekdays_mask = match input.weekdays.as_deref() {
        Some(value) => parse_weekdays(value)?,
        None => old.weekdays_mask,
    };
    let planned_seconds: i64 = plan.blocks.iter().map(|(_, secs)| *secs).sum();
    if planned_seconds <= 0 {
        return Err("sequence has no planned time".into());
    }
    let planned_ms = planned_seconds.saturating_mul(1000);
    let mut starts = occurrence_starts(
        start_date,
        end_date,
        time_minutes,
        every_days,
        weekdays_mask,
    )?;
    starts.retain(|start| *start >= now_ms);
    let existing = storage.plan_occurrence_spans_for_edit(id)?;
    validate_schedule_conflicts(&starts, planned_ms, &existing)?;
    let rows: Vec<(i64, i64)> = starts
        .iter()
        .map(|start| (*start, planned_seconds))
        .collect();
    let start_text = start_date.format("%Y-%m-%d").to_string();
    let end_text = end_date.format("%Y-%m-%d").to_string();
    let Some((schedule, removed)) = storage.update_plan_schedule(
        id,
        &sequence_path,
        &name,
        time_minutes,
        &start_text,
        &end_text,
        every_days,
        weekdays_mask,
        &rows,
    )? else {
        return Err(format!("schedule {id} not found"));
    };
    let out = ScheduleEdited {
        schema_version: SCHEMA_VERSION,
        schedule: schedule_out(&schedule),
        removed_occurrences: removed,
        occurrence_count: starts.len(),
        occurrences: starts,
    };
    serde_json::to_string(&out).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct ScheduleList {
    schema_version: u32,
    schedules: Vec<ScheduleOut>,
}

pub fn list_schedules_json(storage: &Storage) -> Result<String, String> {
    let schedules = storage
        .list_plan_schedules()?
        .iter()
        .map(schedule_out)
        .collect();
    serde_json::to_string(&ScheduleList {
        schema_version: SCHEMA_VERSION,
        schedules,
    })
    .map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct ScheduleRemoved {
    schema_version: u32,
    removed: bool,
    id: i64,
}

pub fn remove_schedule_json(storage: &Storage, id: i64) -> Result<String, String> {
    serde_json::to_string(&ScheduleRemoved {
        schema_version: SCHEMA_VERSION,
        removed: storage.remove_plan_schedule(id)?,
        id,
    })
    .map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct OccurrenceOut {
    id: i64,
    schedule_id: Option<i64>,
    name: String,
    sequence_path: String,
    scheduled_start_ms: i64,
    scheduled_local: String,
    planned_seconds: i64,
    status: String,
    session_id: Option<i64>,
}

fn occurrence_out(occ: &crate::storage::PlanOccurrence) -> OccurrenceOut {
    OccurrenceOut {
        id: occ.id,
        schedule_id: occ.schedule_id,
        name: occ.name.clone(),
        sequence_path: occ.sequence_path.clone(),
        scheduled_start_ms: occ.scheduled_start_ms,
        scheduled_local: format_local_ms(occ.scheduled_start_ms),
        planned_seconds: occ.planned_seconds,
        status: occ.status.clone(),
        session_id: occ.session_id,
    }
}

#[derive(Serialize)]
struct OccurrenceList {
    schema_version: u32,
    now_ms: i64,
    from_ms: i64,
    to_ms: i64,
    occurrences: Vec<OccurrenceOut>,
}

pub fn list_occurrences_json(
    storage: &Storage,
    from_ms: i64,
    to_ms: i64,
    now_ms: i64,
) -> Result<String, String> {
    storage.mark_missed_occurrences(local_today_start_ms(now_ms))?;
    let occurrences = storage
        .occurrences_between(from_ms, to_ms)?
        .iter()
        .map(occurrence_out)
        .collect();
    serde_json::to_string(&OccurrenceList {
        schema_version: SCHEMA_VERSION,
        now_ms,
        from_ms,
        to_ms,
        occurrences,
    })
    .map_err(|e| e.to_string())
}

pub fn mark_missed(storage: &Storage, now_ms: i64) -> Result<usize, String> {
    storage.mark_missed_occurrences(local_today_start_ms(now_ms))
}

pub struct DueOccurrence {
    pub id: i64,
    pub title: String,
    pub body: String,
}

pub fn due_notifications(
    storage: &Storage,
    cfg: &Config,
    now_ms: i64,
) -> Result<Vec<DueOccurrence>, String> {
    if !cfg.plan.notifications {
        return Ok(Vec::new());
    }
    mark_missed(storage, now_ms)?;
    let lead_ms = cfg.plan.notify_before_schedule_minutes as i64 * 60_000;
    let due = storage.due_schedule_occurrences(now_ms.saturating_add(lead_ms))?;
    let mut out = Vec::new();
    for occ in due {
        let remaining_ms = occ.scheduled_start_ms - now_ms;
        let body = if remaining_ms > 0 {
            let minutes = (remaining_ms + 59_999) / 60_000;
            format!("Starts in {minutes}m")
        } else {
            "Ready to start".to_string()
        };
        out.push(DueOccurrence {
            id: occ.id,
            title: format!("Scheduled plan: {}", occ.name),
            body,
        });
    }
    Ok(out)
}

pub fn plan_occurrence_blocks(
    sequence_path: &str,
) -> Result<Vec<(String, i64)>, String> {
    let path = Path::new(sequence_path);
    let plan = read_plan(path)?;
    Ok(plan.blocks)
}

pub fn sequence_name(path: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    parse_plan(&text, path).ok().map(|p| p.name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Storage;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(1);

    fn temp_paths() -> (PathBuf, PathBuf) {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = PathBuf::from("/tmp").join(format!(
            "focustime-schedule-test-{}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let seq = dir.join("focus.toml");
        std::fs::write(
            &seq,
            "name = \"Focus\"\n[[blocks]]\nname = \"Design\"\nduration_minutes = 10\n[[blocks]]\nname = \"Code\"\nduration_minutes = 5\n",
        )
        .unwrap();
        (seq, dir.join("test.db"))
    }

    fn input(seq: &Path, from: &str, to: &str, weekdays: Option<&str>) -> ScheduleInput {
        ScheduleInput {
            sequence: seq.display().to_string(),
            name: None,
            time: "09:00".into(),
            from_date: from.into(),
            to_date: Some(to.into()),
            every_days: Some(1),
            weekdays: weekdays.map(str::to_string),
        }
    }

    #[test]
    fn schedule_crud_overlap_and_report_selection() {
        let (seq, db) = temp_paths();
        let storage = Storage::open(&db).unwrap();
        let created: serde_json::Value = serde_json::from_str(
            &create_schedule(
                &storage,
                &input(&seq, "2030-01-07", "2030-01-13", Some("mon,wed,fri")),
                1,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(created["occurrence_count"], 3);
        let starts: Vec<i64> = created["occurrences"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        assert!(starts.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(storage.list_plan_schedules().unwrap().len(), 1);

        // Overlapping schedule is rejected.
        let conflict = create_schedule(
            &storage,
            &input(&seq, "2030-01-09", "2030-01-09", None),
            1,
        )
        .unwrap_err();
        assert!(conflict.contains("conflicts"));

        // A scheduled occurrence can be selected in the report as a ghost plan.
        let occs = storage
            .occurrences_between(starts[0], starts[0] + 1)
            .unwrap();
        let occ = &occs[0];
        let key = format!("o:{}", occ.id);
        let report = crate::plan::report_value(
            &storage,
            &Config::default(),
            starts[0] - 1,
            starts[0] + 24 * 3600 * 1000,
            Some(&key),
            starts[0] + 60_000,
        )
        .unwrap();
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(value["selected_key"], key);
        assert_eq!(value["selected"]["is_scheduled"], true);
        assert_eq!(value["selected"]["blocks"].as_array().unwrap().len(), 2);
        assert_eq!(value["selected"]["blocks"][0]["status"], "pending");
        assert_eq!(value["selected"]["blocks"][0]["planned_seconds"], 600.0);

        // The notification fires once before the scheduled start.
        let cfg = Config::default();
        let due = due_notifications(&storage, &cfg, starts[0] - 5 * 60_000).unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].id, occ.id);
        assert_eq!(due[0].body, "Starts in 5m");
        storage.mark_occurrence_notified(occ.id, starts[0] - 5 * 60_000).unwrap();
        assert!(due_notifications(&storage, &cfg, starts[0] - 5 * 60_000)
            .unwrap()
            .is_empty());

        // Starting the occurrence creates a real session and finishes it.
        let started: serde_json::Value = serde_json::from_str(
            &crate::plan::start_occurrence(
                &storage,
                &Config::default(),
                occ.id,
                starts[0] + 60_000,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(started["active"]["name"], "Focus");
        assert_eq!(
            storage.load_plan_occurrence(occ.id).unwrap().unwrap().status,
            "started"
        );
        crate::plan::next(&storage, &Config::default(), starts[0] + 120_000).unwrap();
        crate::plan::next(&storage, &Config::default(), starts[0] + 180_000).unwrap();
        assert_eq!(
            storage.load_plan_occurrence(occ.id).unwrap().unwrap().status,
            "completed"
        );

        // A later date marks the remaining pending occurrences as missed.
        let missed = mark_missed(&storage, starts[2] + 86_400_000).unwrap();
        assert_eq!(missed, 2);
        assert!(storage
            .occurrences_between(starts[1] - 1, starts[2] + 1)
            .unwrap()
            .is_empty());

        let removed: serde_json::Value =
            serde_json::from_str(&remove_schedule_json(&storage, 1).unwrap()).unwrap();
        assert_eq!(removed["removed"], true);
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn edit_schedule_preserves_history_and_regenerates_future() {
        let (seq, db) = temp_paths();
        let storage = Storage::open(&db).unwrap();
        let created: serde_json::Value = serde_json::from_str(
            &create_schedule(
                &storage,
                &input(&seq, "2030-01-07", "2030-01-11", None),
                1,
            )
            .unwrap(),
        )
        .unwrap();
        let schedule_id = created["schedule"]["id"].as_i64().unwrap();
        let starts: Vec<i64> = created["occurrences"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap())
            .collect();
        assert_eq!(starts.len(), 5);
        let first_occ = storage
            .occurrences_between(starts[0], starts[0] + 1)
            .unwrap()[0]
            .id;
        rusqlite::Connection::open(&db)
            .unwrap()
            .execute(
                "UPDATE plan_occurrences SET status = 'completed' WHERE id = ?1",
                [first_occ],
            )
            .unwrap();

        let edited: serde_json::Value = serde_json::from_str(
            &edit_schedule(
                &storage,
                schedule_id,
                &ScheduleEditInput {
                    sequence: None,
                    name: Some("Edited".into()),
                    time: Some("10:00".into()),
                    from_date: None,
                    to_date: None,
                    every_days: Some(2),
                    weekdays: Some("all".into()),
                },
                starts[1],
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(edited["schedule"]["name"], "Edited");
        assert_eq!(edited["schedule"]["time"], "10:00");
        assert_eq!(edited["schedule"]["start_date"], "2030-01-07");
        assert_eq!(edited["schedule"]["end_date"], "2030-01-11");
        assert_eq!(edited["schedule"]["every_days"], 2);
        assert_eq!(edited["schedule"]["weekdays"].as_array().unwrap().len(), 7);
        assert_eq!(edited["removed_occurrences"], 4);
        assert_eq!(edited["occurrence_count"], 2);
        assert_eq!(edited["occurrences"].as_array().unwrap().len(), 2);

        let kept = storage.load_plan_occurrence(first_occ).unwrap().unwrap();
        assert_eq!(kept.status, "completed");
        assert_eq!(kept.name, "Focus");
        assert_eq!(kept.schedule_id, Some(schedule_id));
        let pending = storage
            .occurrences_between(starts[1], starts[1] + 5 * 86_400_000)
            .unwrap();
        assert_eq!(pending.len(), 2);
        assert!(pending.iter().all(|occ| occ.name == "Edited"));
        let h = pending[0].scheduled_start_ms;
        let local_time = format_local_ms(h);
        assert!(local_time.ends_with("10:00"), "{local_time}");

        let empty = ScheduleEditInput {
            sequence: None,
            name: None,
            time: None,
            from_date: None,
            to_date: None,
            every_days: None,
            weekdays: None,
        };
        let err = edit_schedule(&storage, schedule_id, &empty, starts[1]).unwrap_err();
        assert!(err.contains("requires at least one"));
        let missing = edit_schedule(
            &storage,
            999,
            &ScheduleEditInput {
                time: Some("11:00".into()),
                ..empty
            },
            starts[1],
        )
        .unwrap_err();
        assert!(missing.contains("not found"));
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }
}
