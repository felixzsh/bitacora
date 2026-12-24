mod api;
mod aw;
mod categories;
mod config;
mod http;
mod hyprland;
mod idle;
mod mask;
mod migrate;
mod plan;
mod report;
mod schedule;
mod storage;

use chrono::{Local, NaiveDate, Utc};
use config::{default_config_path, Config};
use hyprland::Hyprland;
use storage::{IntervalPayload, IntervalWriter, Storage};
use std::path::PathBuf;
use std::process::{ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

fn install_signal_handlers() {
    let handler = on_signal as *const () as libc::sighandler_t;
    unsafe {
        libc::signal(libc::SIGINT, handler);
        libc::signal(libc::SIGTERM, handler);
    }
}

struct Opts {
    command: String,
    config: Option<PathBuf>,
    server: Option<String>,
    view: Option<String>,
    anchor: Option<String>,
    select_start_ms: Option<i64>,
    select_end_ms: Option<i64>,
    plan_session: Option<i64>,
    plan_key: Option<String>,
    plan_occurrence: Option<i64>,
    plan_sequence: Option<String>,
    plan_time: Option<String>,
    plan_from_date: Option<String>,
    plan_to_date: Option<String>,
    plan_every_days: Option<i64>,
    plan_weekdays: Option<String>,
    plan_name: Option<String>,
    from_db: Option<PathBuf>,
    window_bucket: Option<String>,
    afk_bucket: Option<String>,
    replace: bool,
    no_categories: bool,
    from: Option<String>,
    to: Option<String>,
    by: Option<String>,
    kind: Option<String>,
    app: Option<String>,
    category: Option<String>,
    limit: Option<usize>,
    extra: Vec<String>,
}

fn help() -> &'static str {
    r##"focustime — focused screen-time watcher for Hyprland / Omarchy

All commands except help/watch write one JSON object to stdout. Errors are
written to stderr with a non-zero exit code. Query responses usually include
"schema_version": 1. TIME accepts unix milliseconds, YYYY-MM-DD or
YYYY-MM-DDTHH:MM in local time; ranges are [from, to) (to is exclusive).

Usage:
  focustime help | --help
  focustime version
  focustime watch [--config PATH]
  focustime status [--config PATH]
  focustime report [--config PATH] [--view day|week|month]
    [--anchor YYYY-MM-DD] [--from TIME --to TIME]
    [--select-start-ms MS --select-end-ms MS]
    [--plan-session ID | --plan-key s:ID|o:ID]
  focustime summary [--config PATH] [--from TIME] [--to TIME]
    [--by app|title|category]
  focustime events [--config PATH] [--from TIME] [--to TIME]
    [--type window|afk|all] [--app TEXT] [--category ID] [--limit N]
  focustime categories [--config PATH]
  focustime plan start [SEQUENCE|PLAN.toml]
  focustime plan start --occurrence ID
  focustime plan next
  focustime plan status
  focustime plan stop
  focustime plan review [--from TIME] [--to TIME]
  focustime plan schedule --sequence NAME|FILE --time HH:MM
    --from-date YYYY-MM-DD [--to-date YYYY-MM-DD]
    [--every-days N] [--weekdays mon,tue,...] [--name NAME]
  focustime plan schedules
  focustime plan unschedule ID
  focustime plan occurrences [--from TIME] [--to TIME]
  focustime migrate [--config PATH] [--from-db PATH] [--server URL]
    [--window-bucket NAME] [--afk-bucket NAME] [--replace]
    [--no-categories]

Commands:
  watch        Track the active Hyprland window and idle state into SQLite
               (runs in the foreground; the systemd user service runs it)
  report       Full JSON report for the panel (today, week, chart, range)
  status       Current window, category, AFK, DB path and watcher freshness
  summary      Aggregated stats for any time range (JSON)
  events       Window/AFK events for any time range, classified (JSON)
  categories   Active categories and their source (JSON)
  plan         Time-block plans, sessions, schedules and occurrences (JSON)
  migrate      Import window/AFK events and categories from ActivityWatch
  version      Print the focustime version

Options:
  --config PATH   TOML config for this command (default ~/.config/focustime/config.toml)
  --from TIME, --to TIME
                  Range bounds: unix ms, YYYY-MM-DD or YYYY-MM-DDTHH:MM
                  (defaults: start of today and now; --to is exclusive)
  --by DIM        For summary: app, title or category
  --type KIND     For events: window, afk or all (default all)
  --app TEXT      For events: only window events whose app contains TEXT
  --category ID   For events: only window events in ID (or its children)
  --limit N       For events: max entries per stream (default 1000, 0 = all)
  --from-db PATH  ActivityWatch SQLite database to migrate from
                  (aw-server-rust sqlite.db or aw-server peewee db)
  --server URL    ActivityWatch server to migrate from
                  (default http://127.0.0.1:5600, falls back to --from-db)
  --window-bucket NAME, --afk-bucket NAME
                  Pick specific ActivityWatch buckets when migrating
  --replace       Clear existing Focustime events before importing
  --no-categories Skip importing ActivityWatch category settings
  --view VIEW     Chart range: day (default), week or month
  --anchor DATE   Date YYYY-MM-DD inside the chart range (default today)
  --select-start-ms MS, --select-end-ms MS
                  Optional selected bar interval (unix milliseconds)
  --plan-session ID
                  Plan session selected in the Plan chart
  --plan-key KEY  Plan chart item: s:ID (session) or o:ID (scheduled)
  --occurrence ID Start a pending scheduled plan occurrence
  --sequence NAME|FILE
                  Sequence name under sequences/ or a path to a sequence TOML
  --time HH:MM    Schedule start time (local)
  --from-date DATE, --to-date DATE
                  Inclusive local date range for a schedule (default: same day)
  --every-days N  Repeat every N days inside the date range (default 1)
  --weekdays LIST Restrict occurrences to weekdays, e.g. mon,tue,wed (local)
  --name NAME     Override the schedule display name

Configuration
=============
File: ~/.config/focustime/config.toml (override path with FOCUSTIME_CONFIG).
Restart the watcher after changing config: systemctl --user restart focustime-watcher.service

[general]
server = "http://127.0.0.1:5600"   # only used as a source for `focustime migrate`
poll_seconds = 1
heartbeat_seconds = 20
idle_seconds = 180                 # AFK threshold; 0 uses the default 180

[plan]
notifications = true               # desktop notifications for plans/schedules
notify_before_minutes = 5          # reminder before a block reaches planned time
notify_after_every_minutes = 5     # overtime reminder interval
notify_before_schedule_minutes = 5 # reminder before a scheduled plan starts
insights_window_days = 30          # recent window for accuracy/deviation cards

Categories
==========
Categories are defined in config.toml under [categories], using the same shape
as ActivityWatch category settings. Without [categories], the embedded
defaults are used. `focustime categories` prints the active categories and
where they came from; `summary --by category` and `events --category ID` use
the resulting category IDs.

[categories]
active_set_ids = ["main"]

[[categories.category_sets]]
id = "main"

[[categories.category_sets.categories]]
name = ["Work"]
[categories.category_sets.categories.rule]
type = "none"
[categories.category_sets.categories.data]
color = "#4ADE80"
score = 10

[[categories.category_sets.categories]]
name = ["Work", "Programming"]
[categories.category_sets.categories.rule]
type = "regex"
regex = "^code$|github|gitlab"
ignore_case = true
select_keys = ["app", "title"]
priority = 20

Rule keys: type = "regex" or "none"; regex; ignore_case; select_keys
(["app", "title"]); priority/weight. data.color, data.score and data.ignore
are inherited from parent categories. Legacy `classes` is also accepted.

Plans and reusable sequences
============================
A sequence is a TOML file in ~/.config/focustime/sequences/<name>.toml.
`focustime plan start NAME` (or a path to a .toml file) copies its blocks
into a new running session. With no argument, `plan start` uses
~/.config/focustime/plan.toml. Minimal sequence:

name = "Deep work"

[[blocks]]
name = "Email"
minutes = 25

[[blocks]]
name = "Code"
minutes = 50

Blocks are advanced manually with `focustime plan next`; `plan stop` ends
the active session; `plan start` starts a new one. `plan status` shows the
active session/blocks; `plan review --from TIME --to TIME` summarizes plans.
`report --plan-key s:ID` selects an existing session; `o:ID` selects a
scheduled occurrence. A session's planned blocks are shown in `report` and
its `plan.insights` include recent planned-vs-actual/accuracy/deviation plus
all-time streak and most-used sequence.

Scheduled plans (occurrences)
=============================
A schedule materializes a sequence at a local time inside an inclusive date
range. Required: --sequence, --time and --from-date. Optional: --to-date
(defaults to --from-date), --every-days (default 1), --weekdays (default all
days) and --name. Example:

  focustime plan schedule --sequence deep-work --time 09:00 --from-date 2026-02-02 --to-date 2026-02-27 --every-days 1 --weekdays mon,tue,wed,thu,fri

Overlapping occurrences are rejected. Pending occurrences never start
automatically. The watcher notifies `notify_before_schedule_minutes` before
the start with a Start action; start one manually with
`focustime plan start --occurrence ID`. An occurrence not started by the
local end of its day becomes `missed`. Discovery commands:
`plan schedules` (list schedules), `plan occurrences [--from --to]` (list
occurrences with IDs and status) and `plan unschedule ID` (remove a schedule).
The schedule command returns the created schedule/occurrence IDs in JSON.

Data and environment
====================
DB: ~/.local/share/focustime/focustime.db (override with FOCUSTIME_DB).
Config: ~/.config/focustime/config.toml (override with FOCUSTIME_CONFIG).
Sequences: <config dir>/sequences/<name>.toml (or an explicit file path).
The watcher tracks Hyprland window/AFK intervals locally; no network or
ActivityWatch server is needed at runtime. ActivityWatch is only read by
`migrate`. JSON output is suitable for agents: pipe to jq or parse stdout.
"##
}

fn parse_args(args: &[String]) -> Result<Opts, String> {
    let mut command = String::new();
    let mut config = None;
    let mut server = None;
    let mut view = None;
    let mut anchor = None;
    let mut select_start_ms = None;
    let mut select_end_ms = None;
    let mut plan_session = None;
    let mut plan_key = None;
    let mut plan_occurrence = None;
    let mut plan_sequence = None;
    let mut plan_time = None;
    let mut plan_from_date = None;
    let mut plan_to_date = None;
    let mut plan_every_days = None;
    let mut plan_weekdays = None;
    let mut plan_name = None;
    let mut from_db = None;
    let mut window_bucket = None;
    let mut afk_bucket = None;
    let mut replace = false;
    let mut no_categories = false;
    let mut from = None;
    let mut to = None;
    let mut by = None;
    let mut kind = None;
    let mut app = None;
    let mut category = None;
    let mut limit = None;
    let mut extra = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" | "help" => return Err("__help__".into()),
            "--config" => {
                i += 1;
                if i >= args.len() {
                    return Err("--config requires a path".into());
                }
                config = Some(PathBuf::from(&args[i]));
            }
            "--server" => {
                i += 1;
                if i >= args.len() {
                    return Err("--server requires a URL".into());
                }
                server = Some(args[i].clone());
            }
            "--from-db" => {
                i += 1;
                if i >= args.len() {
                    return Err("--from-db requires a path".into());
                }
                from_db = Some(PathBuf::from(&args[i]));
            }
            "--window-bucket" => {
                i += 1;
                if i >= args.len() {
                    return Err("--window-bucket requires a name".into());
                }
                window_bucket = Some(args[i].clone());
            }
            "--afk-bucket" => {
                i += 1;
                if i >= args.len() {
                    return Err("--afk-bucket requires a name".into());
                }
                afk_bucket = Some(args[i].clone());
            }
            "--replace" => replace = true,
            "--no-categories" => no_categories = true,
            "--from" => {
                i += 1;
                if i >= args.len() {
                    return Err("--from requires a time".into());
                }
                from = Some(args[i].clone());
            }
            "--to" => {
                i += 1;
                if i >= args.len() {
                    return Err("--to requires a time".into());
                }
                to = Some(args[i].clone());
            }
            "--by" => {
                i += 1;
                if i >= args.len() {
                    return Err("--by requires app, title or category".into());
                }
                by = Some(args[i].clone());
            }
            "--type" => {
                i += 1;
                if i >= args.len() {
                    return Err("--type requires window, afk or all".into());
                }
                kind = Some(args[i].clone());
            }
            "--app" => {
                i += 1;
                if i >= args.len() {
                    return Err("--app requires text".into());
                }
                app = Some(args[i].clone());
            }
            "--category" => {
                i += 1;
                if i >= args.len() {
                    return Err("--category requires an id".into());
                }
                category = Some(args[i].clone());
            }
            "--limit" => {
                i += 1;
                if i >= args.len() {
                    return Err("--limit requires a number".into());
                }
                limit = Some(
                    args[i]
                        .parse::<usize>()
                        .map_err(|_| "invalid --limit".to_string())?,
                );
            }
            "--view" => {
                i += 1;
                if i >= args.len() {
                    return Err("--view requires day, week or month".into());
                }
                view = Some(args[i].clone());
            }
            "--anchor" => {
                i += 1;
                if i >= args.len() {
                    return Err("--anchor requires a YYYY-MM-DD date".into());
                }
                anchor = Some(args[i].clone());
            }
            "--select-start-ms" => {
                i += 1;
                if i >= args.len() {
                    return Err("--select-start-ms requires milliseconds".into());
                }
                select_start_ms = Some(
                    args[i]
                        .parse::<i64>()
                        .map_err(|_| "invalid --select-start-ms".to_string())?,
                );
            }
            "--select-end-ms" => {
                i += 1;
                if i >= args.len() {
                    return Err("--select-end-ms requires milliseconds".into());
                }
                select_end_ms = Some(
                    args[i]
                        .parse::<i64>()
                        .map_err(|_| "invalid --select-end-ms".to_string())?,
                );
            }
            "--plan-session" => {
                i += 1;
                if i >= args.len() {
                    return Err("--plan-session requires an id".into());
                }
                plan_session = Some(
                    args[i]
                        .parse::<i64>()
                        .map_err(|_| "invalid --plan-session".to_string())?,
                );
            }
            "--plan-key" => {
                i += 1;
                if i >= args.len() {
                    return Err("--plan-key requires a key".into());
                }
                plan_key = Some(args[i].clone());
            }
            "--occurrence" => {
                i += 1;
                if i >= args.len() {
                    return Err("--occurrence requires an id".into());
                }
                plan_occurrence = Some(
                    args[i]
                        .parse::<i64>()
                        .map_err(|_| "invalid --occurrence".to_string())?,
                );
            }
            "--sequence" => {
                i += 1;
                if i >= args.len() {
                    return Err("--sequence requires a path or name".into());
                }
                plan_sequence = Some(args[i].clone());
            }
            "--time" => {
                i += 1;
                if i >= args.len() {
                    return Err("--time requires HH:MM".into());
                }
                plan_time = Some(args[i].clone());
            }
            "--from-date" => {
                i += 1;
                if i >= args.len() {
                    return Err("--from-date requires YYYY-MM-DD".into());
                }
                plan_from_date = Some(args[i].clone());
            }
            "--to-date" => {
                i += 1;
                if i >= args.len() {
                    return Err("--to-date requires YYYY-MM-DD".into());
                }
                plan_to_date = Some(args[i].clone());
            }
            "--every-days" => {
                i += 1;
                if i >= args.len() {
                    return Err("--every-days requires a number".into());
                }
                plan_every_days = Some(
                    args[i]
                        .parse::<i64>()
                        .map_err(|_| "invalid --every-days".to_string())?,
                );
            }
            "--weekdays" => {
                i += 1;
                if i >= args.len() {
                    return Err("--weekdays requires a comma list".into());
                }
                plan_weekdays = Some(args[i].clone());
            }
            "--name" => {
                i += 1;
                if i >= args.len() {
                    return Err("--name requires text".into());
                }
                plan_name = Some(args[i].clone());
            }
            arg if arg.starts_with("--config=") => {
                config = Some(PathBuf::from(&arg["--config=".len()..]));
            }
            arg if arg.starts_with("--server=") => {
                server = Some(arg["--server=".len()..].to_string());
            }
            arg if arg.starts_with("--from-db=") => {
                from_db = Some(PathBuf::from(&arg["--from-db=".len()..]));
            }
            arg if arg.starts_with("--window-bucket=") => {
                window_bucket = Some(arg["--window-bucket=".len()..].to_string());
            }
            arg if arg.starts_with("--afk-bucket=") => {
                afk_bucket = Some(arg["--afk-bucket=".len()..].to_string());
            }
            arg if arg.starts_with("--from=") => {
                from = Some(arg["--from=".len()..].to_string());
            }
            arg if arg.starts_with("--to=") => {
                to = Some(arg["--to=".len()..].to_string());
            }
            arg if arg.starts_with("--by=") => {
                by = Some(arg["--by=".len()..].to_string());
            }
            arg if arg.starts_with("--type=") => {
                kind = Some(arg["--type=".len()..].to_string());
            }
            arg if arg.starts_with("--app=") => {
                app = Some(arg["--app=".len()..].to_string());
            }
            arg if arg.starts_with("--category=") => {
                category = Some(arg["--category=".len()..].to_string());
            }
            arg if arg.starts_with("--limit=") => {
                limit = Some(
                    arg["--limit=".len()..]
                        .parse::<usize>()
                        .map_err(|_| "invalid --limit".to_string())?,
                );
            }
            arg if arg.starts_with("--view=") => {
                view = Some(arg["--view=".len()..].to_string());
            }
            arg if arg.starts_with("--anchor=") => {
                anchor = Some(arg["--anchor=".len()..].to_string());
            }
            arg if arg.starts_with("--select-start-ms=") => {
                select_start_ms = Some(
                    arg["--select-start-ms=".len()..]
                        .parse::<i64>()
                        .map_err(|_| "invalid --select-start-ms".to_string())?,
                );
            }
            arg if arg.starts_with("--select-end-ms=") => {
                select_end_ms = Some(
                    arg["--select-end-ms=".len()..]
                        .parse::<i64>()
                        .map_err(|_| "invalid --select-end-ms".to_string())?,
                );
            }
            arg if arg.starts_with("--plan-session=") => {
                plan_session = Some(
                    arg["--plan-session=".len()..]
                        .parse::<i64>()
                        .map_err(|_| "invalid --plan-session".to_string())?,
                );
            }
            arg if arg.starts_with("--plan-key=") => {
                plan_key = Some(arg["--plan-key=".len()..].to_string());
            }
            arg if arg.starts_with("--occurrence=") => {
                plan_occurrence = Some(
                    arg["--occurrence=".len()..]
                        .parse::<i64>()
                        .map_err(|_| "invalid --occurrence".to_string())?,
                );
            }
            arg if arg.starts_with("--sequence=") => {
                plan_sequence = Some(arg["--sequence=".len()..].to_string());
            }
            arg if arg.starts_with("--time=") => {
                plan_time = Some(arg["--time=".len()..].to_string());
            }
            arg if arg.starts_with("--from-date=") => {
                plan_from_date = Some(arg["--from-date=".len()..].to_string());
            }
            arg if arg.starts_with("--to-date=") => {
                plan_to_date = Some(arg["--to-date=".len()..].to_string());
            }
            arg if arg.starts_with("--every-days=") => {
                plan_every_days = Some(
                    arg["--every-days=".len()..]
                        .parse::<i64>()
                        .map_err(|_| "invalid --every-days".to_string())?,
                );
            }
            arg if arg.starts_with("--weekdays=") => {
                plan_weekdays = Some(arg["--weekdays=".len()..].to_string());
            }
            arg if arg.starts_with("--name=") => {
                plan_name = Some(arg["--name=".len()..].to_string());
            }
            arg if arg.starts_with('-') => {
                return Err(format!("unknown option: {arg}"));
            }
            other => {
                if command.is_empty() {
                    command = other.to_string();
                } else if command == "plan" || command == "migrate" {
                    extra.push(other.to_string());
                } else {
                    return Err(format!("unexpected argument: {other}"));
                }
            }
        }
        i += 1;
    }
    if command.is_empty() {
        command = "watch".into();
    }
    Ok(Opts {
        command,
        config,
        server,
        view,
        anchor,
        select_start_ms,
        select_end_ms,
        plan_session,
        plan_key,
        plan_occurrence,
        plan_sequence,
        plan_time,
        plan_from_date,
        plan_to_date,
        plan_every_days,
        plan_weekdays,
        plan_name,
        from_db,
        window_bucket,
        afk_bucket,
        replace,
        no_categories,
        from,
        to,
        by,
        kind,
        app,
        category,
        limit,
        extra,
    })
}

fn hostname() -> String {
    if let Ok(h) = std::fs::read_to_string("/proc/sys/kernel/hostname") {
        let h = h.trim();
        if !h.is_empty() {
            return sanitize_hostname(h);
        }
    }
    let h = std::env::var("HOSTNAME").unwrap_or_else(|_| "localhost".into());
    sanitize_hostname(h.trim())
}

fn sanitize_hostname(input: &str) -> String {
    let cleaned: String = input
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "localhost".into()
    } else {
        cleaned
    }
}

fn config_path(opts: &Opts) -> PathBuf {
    opts.config.clone().unwrap_or_else(default_config_path)
}

fn load_config(opts: &Opts) -> Result<Config, String> {
    Config::load(&config_path(opts))
}

fn server_for(cfg: &Config, opts: &Opts) -> String {
    opts.server
        .clone()
        .unwrap_or_else(|| cfg.general.server.clone())
}

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

pub(crate) fn ensure_wayland_display() {
    if std::env::var("WAYLAND_DISPLAY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
    {
        return;
    }
    let Some(runtime) = std::env::var("XDG_RUNTIME_DIR")
        .ok()
        .filter(|v| !v.is_empty())
    else {
        return;
    };
    let mut best: Option<(SystemTime, String)> = None;
    if let Ok(entries) = std::fs::read_dir(&runtime) {
        for entry in entries.flatten() {
            let name = match entry.file_name().into_string() {
                Ok(n) => n,
                Err(_) => continue,
            };
            if !name.starts_with("wayland-") || name.ends_with(".lock") {
                continue;
            }
            let ts = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            if best.as_ref().map_or(true, |(b, _)| ts > *b) {
                best = Some((ts, name));
            }
        }
    }
    if let Some((_, name)) = best {
        std::env::set_var("WAYLAND_DISPLAY", name);
    }
}

fn send_notification(title: &str, body: &str, actions: &[(&str, Vec<String>)]) {
    let mut omarchy_args = vec![
        "--app-name".into(),
        "Focustime".into(),
        title.into(),
        body.into(),
    ];
    for (label, argv) in actions {
        omarchy_args.push("--action".into());
        omarchy_args.push((*label).into());
        omarchy_args.extend(argv.iter().cloned());
    }
    let candidates: [(&str, Vec<String>); 2] = [
        ("omarchy-notification-send", omarchy_args),
        (
            "notify-send",
            vec![
                "-a".into(),
                "Focustime".into(),
                title.into(),
                body.into(),
            ],
        ),
    ];
    for (command, args) in candidates {
        let sent = std::process::Command::new(command)
            .args(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false);
        if sent {
            return;
        }
    }
}

fn run_watch(opts: &Opts) -> Result<(), String> {
    let cfg = load_config(opts)?;
    let cfg_path = config_path(opts);
    let bin_path = std::env::current_exe().ok();
    let next_argv = bin_path.as_ref().map(|bin| {
        vec![
            bin.display().to_string(),
            "plan".into(),
            "next".into(),
            "--config".into(),
            cfg_path.display().to_string(),
        ]
    });
    let db_path = storage::default_db_path();
    let storage = Storage::open(&db_path)?;
    let plan_storage = Storage::open(&db_path)?;
    let mut notify_state = plan::NotificationState::new();
    let mut last_plan_check_ms = 0i64;
    let heartbeat_ms = (cfg.general.heartbeat_seconds * 1000.0).max(1000.0) as i64;
    let poll = Duration::from_secs_f64(cfg.general.poll_seconds.max(0.25));

    if let Some(path) = &cfg.loaded_from {
        eprintln!(
            "[focustime] watching Hyprland -> {} (config {})",
            db_path.display(),
            path.display()
        );
    } else {
        eprintln!(
            "[focustime] watching Hyprland -> {} (default config)",
            db_path.display()
        );
    }

    install_signal_handlers();
    ensure_wayland_display();

    let mut writer = IntervalWriter::new(storage, heartbeat_ms);
    let stop_flag = Arc::new(AtomicBool::new(false));
    let mut idle_handle: Option<thread::JoinHandle<()>> = None;
    let mut hyprland: Option<Hyprland> = None;
    let mut logged_wait = false;

    loop {
        if STOP.load(Ordering::Relaxed) {
            stop_flag.store(true, Ordering::Relaxed);
            break;
        }

        if hyprland.is_none() {
            hyprland = Hyprland::discover();
            if hyprland.is_none() && !logged_wait {
                eprintln!("[focustime] waiting for Hyprland IPC socket…");
                logged_wait = true;
            }
        }

        if let Some(hypr) = &hyprland {
            let idle_finished = idle_handle
                .as_ref()
                .map_or(true, |handle| handle.is_finished());
            if idle_finished {
                if let Some(handle) = idle_handle.take() {
                    let _ = handle.join();
                }
                let db_clone = db_path.clone();
                let stop_clone = Arc::clone(&stop_flag);
                let timeout = cfg.general.idle_seconds;
                let heartbeat = cfg.general.heartbeat_seconds;
                idle_handle = Some(thread::spawn(move || {
                    idle::run_afk(db_clone, timeout, heartbeat, stop_clone);
                }));
            }
            match hypr.active_window() {
                Ok(window) => {
                    let payload = window.as_ref().map(|w| IntervalPayload::Window {
                        app: w.app.clone(),
                        title: w.title.clone(),
                    });
                    if let Err(e) = writer.update(now_ms(), payload) {
                        eprintln!("[focustime] storage: {e}");
                    }
                }
                Err(e) => {
                    eprintln!("[focustime] {}", e);
                }
            }
        }

        let check_ms = now_ms();
        if check_ms - last_plan_check_ms >= 2000 {
            last_plan_check_ms = check_ms;
            if let Err(e) = schedule::mark_missed(&plan_storage, check_ms) {
                eprintln!("[focustime] schedule: {e}");
            }
            match plan_storage.active_plan_session() {
                Ok(Some((session, blocks))) => {
                    if let Some(block) = blocks
                        .iter()
                        .find(|b| b.started_ms.is_some() && b.ended_ms.is_none())
                    {
                        let actions: Vec<(&str, Vec<String>)> = next_argv
                            .as_ref()
                            .map(|argv| vec![("Next", argv.clone())])
                            .unwrap_or_default();
                        for (title, body) in plan::collect_notifications(
                            &cfg,
                            &session,
                            block,
                            check_ms,
                            &mut notify_state,
                        ) {
                            send_notification(&title, &body, &actions);
                        }
                    }
                }
                Ok(None) => {}
                Err(e) => eprintln!("[focustime] plan: {e}"),
            }
            match schedule::due_notifications(&plan_storage, &cfg, check_ms) {
                Ok(due) => {
                    for item in due {
                        let mut actions: Vec<(&str, Vec<String>)> = Vec::new();
                        if let Some(bin) = &bin_path {
                            actions.push((
                                "Start",
                                vec![
                                    bin.display().to_string(),
                                    "plan".into(),
                                    "start".into(),
                                    "--occurrence".into(),
                                    item.id.to_string(),
                                    "--config".into(),
                                    cfg_path.display().to_string(),
                                ],
                            ));
                        }
                        send_notification(&item.title, &item.body, &actions);
                        if let Err(e) = plan_storage.mark_occurrence_notified(item.id, check_ms) {
                            eprintln!("[focustime] schedule: {e}");
                        }
                    }
                }
                Err(e) => eprintln!("[focustime] schedule: {e}"),
            }
        }

        let started = Instant::now();
        while started.elapsed() < poll {
            if STOP.load(Ordering::Relaxed) {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    let end_ms = now_ms();
    stop_flag.store(true, Ordering::Relaxed);
    if idle_handle.is_some() {
        // Give the idle thread its final flush before closing the window row.
        thread::sleep(Duration::from_millis(600));
    }
    if let Some(handle) = idle_handle.take() {
        let _ = handle.join();
    }
    writer.close(end_ms)?;
    Ok(())
}

fn load_query_config(opts: &Opts) -> Result<(Config, PathBuf), String> {
    let mut cfg = load_config(opts)?;
    api::ensure_categories(&mut cfg)?;
    Ok((cfg, config_path(opts)))
}

fn run_report(opts: &Opts) -> Result<(), String> {
    let (cfg, _) = load_query_config(opts)?;
    let db_path = storage::default_db_path();
    let storage = Storage::open(&db_path)?;
    let host = hostname();
    let now = Utc::now();
    let now_ms = now.timestamp_millis();
    let start = report::range_start(now);
    let start_ms = start.timestamp_millis();
    let view = match opts.view.as_deref().map(str::trim) {
        None | Some("") => report::View::Day,
        Some(value) => report::View::parse(value)
            .ok_or_else(|| format!("unknown view '{value}' (use day, week or month)"))?,
    };
    let today = now.with_timezone(&Local).date_naive();
    let anchor = match opts.anchor.as_deref().map(str::trim) {
        None | Some("") => today,
        Some(value) => NaiveDate::parse_from_str(value, "%Y-%m-%d")
            .map_err(|e| format!("invalid --anchor '{value}': {e}"))?,
    };

    let from_to_requested = opts.from.is_some() || opts.to.is_some();
    let select_requested = opts.select_start_ms.is_some() || opts.select_end_ms.is_some();
    if from_to_requested && select_requested {
        return Err(
            "--from/--to cannot be combined with --select-start-ms/--select-end-ms".into(),
        );
    }
    let selection = if from_to_requested {
        Some(api::resolve_range(
            opts.from.as_deref(),
            opts.to.as_deref(),
            now_ms,
        )?)
    } else {
        match (opts.select_start_ms, opts.select_end_ms) {
            (None, None) => None,
            (Some(s), Some(e)) if e > s => Some((s, e)),
            (Some(_), Some(_)) => {
                return Err("--select-end-ms must be greater than --select-start-ms".into())
            }
            _ => {
                return Err(
                    "--select-start-ms and --select-end-ms must be used together".into(),
                )
            }
        }
    };
    let (chart_start, chart_end) = report::chart_range(view, anchor);
    let mut query_start = start_ms.min(chart_start.timestamp_millis());
    let mut query_end = now_ms.max(chart_end.min(now).timestamp_millis());
    if let Some((s, e)) = selection {
        query_start = query_start.min(s);
        query_end = query_end.max(e);
    }
    let window_events = storage.window_events(query_start, query_end)?;
    let afk_events = storage.afk_events(query_start, query_end)?;
    let db_label = db_path.display().to_string();
    let report = report::build_report(
        &cfg,
        now,
        &host,
        &db_label,
        &window_events,
        &afk_events,
        true,
        view,
        anchor,
        &window_events,
        &afk_events,
        selection,
    );
    if let Err(e) = schedule::mark_missed(&storage, now_ms) {
        eprintln!("[focustime] schedule: {e}");
    }
    let plan_range = report::day_bounds(anchor);
    let plan_key = opts.plan_key.clone().or_else(|| {
        opts.plan_session.map(|id| format!("s:{id}"))
    });
    let plan_value = plan::report_value(
        &storage,
        &cfg,
        plan_range.0,
        plan_range.1,
        plan_key.as_deref(),
        now_ms,
    )?;
    let mut value = serde_json::to_value(&report).map_err(|e| e.to_string())?;
    value["plan"] = serde_json::to_value(&plan_value).map_err(|e| e.to_string())?;
    let json = serde_json::to_string(&value).map_err(|e| e.to_string())?;
    println!("{json}");
    Ok(())
}

fn run_status(opts: &Opts) -> Result<(), String> {
    let (cfg, _) = load_query_config(opts)?;
    let db_path = storage::default_db_path();
    let storage = Storage::open(&db_path)?;
    let json = api::status_json(&cfg, &storage, &db_path, now_ms())?;
    println!("{json}");
    Ok(())
}

fn run_summary(opts: &Opts) -> Result<(), String> {
    let (cfg, _) = load_query_config(opts)?;
    let (from_ms, to_ms) =
        api::resolve_range(opts.from.as_deref(), opts.to.as_deref(), now_ms())?;
    let db_path = storage::default_db_path();
    let storage = Storage::open(&db_path)?;
    let json = api::summary_json(&cfg, &storage, from_ms, to_ms, opts.by.as_deref())?;
    println!("{json}");
    Ok(())
}

fn run_events(opts: &Opts) -> Result<(), String> {
    let (cfg, _) = load_query_config(opts)?;
    let (from_ms, to_ms) =
        api::resolve_range(opts.from.as_deref(), opts.to.as_deref(), now_ms())?;
    let db_path = storage::default_db_path();
    let storage = Storage::open(&db_path)?;
    let limit = opts.limit.unwrap_or(1000);
    let json = api::events_json(
        &cfg,
        &storage,
        from_ms,
        to_ms,
        opts.kind.as_deref(),
        opts.app.as_deref(),
        opts.category.as_deref(),
        limit,
    )?;
    println!("{json}");
    Ok(())
}

fn run_plan(opts: &Opts) -> Result<(), String> {
    let (cfg, _) = load_query_config(opts)?;
    let db_path = storage::default_db_path();
    let storage = Storage::open(&db_path)?;
    let action = opts
        .extra
        .first()
        .map(String::as_str)
        .ok_or_else(|| "usage: focustime plan start|schedule|schedules|unschedule|occurrences|next|status|stop|review".to_string())?;
    let now = now_ms();
    let json = match action {
        "start" => {
            if opts.extra.len() > 2 {
                return Err("usage: focustime plan start [PLAN.toml] | start --occurrence ID".into());
            }
            if let Some(occ_id) = opts.plan_occurrence {
                plan::start_occurrence(&storage, &cfg, occ_id, now)?
            } else {
                let path = opts
                    .extra
                    .get(1)
                    .map(|value| schedule::resolve_sequence_path(value))
                    .unwrap_or_else(plan::default_plan_path);
                plan::start(&storage, &cfg, &path, now)?
            }
        }
        "schedule" => {
            let missing = |flag: &str| format!("missing {flag} for plan schedule");
            let input = schedule::ScheduleInput {
                sequence: opts.plan_sequence.clone().ok_or_else(|| missing("--sequence"))?,
                name: opts.plan_name.clone(),
                time: opts.plan_time.clone().ok_or_else(|| missing("--time"))?,
                from_date: opts
                    .plan_from_date
                    .clone()
                    .ok_or_else(|| missing("--from-date"))?,
                to_date: opts.plan_to_date.clone(),
                every_days: opts.plan_every_days,
                weekdays: opts.plan_weekdays.clone(),
            };
            schedule::create_schedule(&storage, &input, now)?
        }
        "schedules" => schedule::list_schedules_json(&storage)?,
        "unschedule" => {
            let id = opts
                .extra
                .get(1)
                .ok_or_else(|| "usage: focustime plan unschedule ID".to_string())?
                .parse::<i64>()
                .map_err(|_| "unschedule id must be a number".to_string())?;
            schedule::remove_schedule_json(&storage, id)?
        }
        "occurrences" => {
            let (from_ms, to_ms) = if opts.from.is_some() || opts.to.is_some() {
                api::resolve_range(opts.from.as_deref(), opts.to.as_deref(), now)?
            } else {
                (
                    schedule::local_today_start_ms(now),
                    now.saturating_add(7 * 24 * 3600 * 1000),
                )
            };
            schedule::list_occurrences_json(&storage, from_ms, to_ms, now)?
        }
        "next" => plan::next(&storage, &cfg, now)?,
        "status" => plan::status_json(&storage, &cfg, now)?,
        "stop" => plan::stop(&storage, now)?,
        "review" => {
            let (from_ms, to_ms) =
                api::resolve_range(opts.from.as_deref(), opts.to.as_deref(), now)?;
            plan::review_json(&storage, &cfg, from_ms, to_ms, now)?
        }
        other => {
            return Err(format!(
                "unknown plan action: {other} (use start, schedule, schedules, unschedule, occurrences, next, status, stop or review)"
            ))
        }
    };
    println!("{json}");
    Ok(())
}

fn run_categories(opts: &Opts) -> Result<(), String> {
    let (cfg, cfg_path) = load_query_config(opts)?;
    let path = if cfg_path.exists() {
        Some(cfg_path.as_path())
    } else {
        None
    };
    let json = api::categories_json(&cfg, path)?;
    println!("{json}");
    Ok(())
}

fn run_migrate(opts: &Opts) -> Result<(), String> {
    let cfg = load_config(opts)?;
    let cfg_path = config_path(opts);
    let host = hostname();
    let server = server_for(&cfg, opts);
    let text = migrate::run(&migrate::MigrateOptions {
        from_db: opts.from_db.as_deref(),
        server: &server,
        explicit_server: opts.server.is_some(),
        config_path: &cfg_path,
        host: &host,
        window_bucket: opts.window_bucket.as_deref(),
        afk_bucket: opts.afk_bucket.as_deref(),
        replace: opts.replace,
        no_categories: opts.no_categories,
    })?;
    println!("{text}");
    Ok(())
}

fn run(args: &[String]) -> Result<(), String> {
    let opts = parse_args(args)?;
    match opts.command.as_str() {
        "watch" => run_watch(&opts),
        "report" => run_report(&opts),
        "status" => run_status(&opts),
        "summary" => run_summary(&opts),
        "events" => run_events(&opts),
        "categories" => run_categories(&opts),
        "plan" => run_plan(&opts),
        "migrate" => run_migrate(&opts),
        "version" | "--version" => {
            println!("focustime {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        other => Err(format!("unknown command: {other}\n\n{}", help())),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e == "__help__" => {
            println!("{}", help());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("focustime: {e}");
            ExitCode::from(2)
        }
    }
}
