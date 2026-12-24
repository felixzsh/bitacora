const OVERVIEW: &str = r###"focustime — focused screen-time watcher for Hyprland / Omarchy

Usage:
  focustime <command> [options]
  focustime <command> --help
  focustime help [topic]

Every command except help and watch prints one JSON object to stdout; errors
are plain text on stderr with a non-zero exit. TIME accepts unix ms,
YYYY-MM-DD or YYYY-MM-DDTHH:MM in local time; ranges are [from, to).

Commands:
  watch       Track active Hyprland window and idle state into SQLite
  status      Current window/category, AFK, DB path and watcher freshness
  report      Full JSON report for the panel and Plan chart
  summary     Aggregated stats for any time range (--by app|title|category)
  events      Window/AFK events for any time range, classified
  categories  Active categories and where they came from
  plan        Time-block plans: start, next, status, stop, review, schedule
  migrate     Import events and categories from ActivityWatch
  version     Print the focustime version
  help        Show this overview or help for a command/topic

Run `focustime help <command>` or `focustime <command> --help` for details.
Plan actions also have their own help, for example:
  focustime help plan schedule
  focustime plan schedule --help

Topics:
  config      config.toml keys, defaults and reload behavior
  categories  Category rules and examples for config.toml
  sequences   Reusable plan/sequence TOML files
  schedules   Schedule flags, notifications and occurrence lifecycle
  data        Database/config/sequence paths and environment variables
  output      JSON contract, streams and discovery commands
  time        Accepted TIME formats and range defaults
"###;

const WATCH: &str = r###"Usage: focustime watch [--config PATH]

Track the active Hyprland window and AFK/idle state into SQLite. Runs in the
foreground; the systemd user service focustime-watcher.service runs it.
Writes intervals to ~/.local/share/focustime/focustime.db. Nothing is printed
to stdout during normal operation; errors go to stderr.
See `focustime help data` and `focustime help config`.
"###;

const STATUS: &str = r###"Usage: focustime status [--config PATH]

Print JSON describing the current window and category, AFK state, database
path and watcher freshness. Useful as a health check and for agents
discovering current runtime state.
"###;

const REPORT: &str = r###"Usage:
  focustime report [--config PATH] [--view day|week|month]
    [--anchor YYYY-MM-DD] [--from TIME --to TIME]
    [--select-start-ms MS --select-end-ms MS]
    [--plan-session ID | --plan-key s:ID|o:ID]

Full JSON report for the panel and the Plan chart.
Options:
  --view day|week|month   Chart range (default day)
  --anchor DATE           Date YYYY-MM-DD in the range (default today)
  --from TIME --to TIME   Custom range bounds (override view/anchor)
  --select-start-ms MS --select-end-ms MS
                          Selected bar interval (unix milliseconds)
  --plan-session ID       Preselect a plan session by numeric ID (s:ID)
  --plan-key s:ID|o:ID    Select a session or scheduled occurrence in Plan

JSON includes report data plus `plan` with active, sessions, occurrences,
selected_key, prev_key, next_key and insights (accuracy/deviation, streak,
most-used sequence). See `focustime help plan`.
"###;

const SUMMARY: &str = r###"Usage:
  focustime summary [--config PATH] [--from TIME] [--to TIME]
    [--by app|title|category]

Aggregated tracked seconds for the range [from, to). Defaults: start of today
to now. --by selects the grouping dimension (default app). Prints JSON.
See `focustime help time`.
"###;

const EVENTS: &str = r###"Usage:
  focustime events [--config PATH] [--from TIME] [--to TIME]
    [--type window|afk|all] [--app TEXT] [--category ID] [--limit N]

Window and AFK events for the range [from, to), with categories applied.
Options:
  --type window|afk|all   Stream to include (default all)
  --app TEXT              Only window events whose app contains TEXT
  --category ID           Only window events in category ID or its children
  --limit N               Max entries per stream (default 1000, 0 = all)
Prints JSON. Defaults for --from/--to: start of today to now.
"###;

const CATEGORIES: &str = r###"Categories
==========
Usage:
  focustime categories [--config PATH]
Print active categories with IDs/names/colors/rules and whether they came from
config.toml or the embedded defaults (JSON).

Define categories under [categories] in config.toml using the same shape as
ActivityWatch category settings (category_sets + active_set_ids, or legacy
classes). Without [categories], the embedded defaults apply.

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

[[categories.category_sets.categories]]
name = ["Uncategorized"]
[categories.category_sets.categories.rule]
type = "none"

Rule keys: type = "regex" or "none"; regex; ignore_case; select_keys
(["app", "title"]); priority/weight. data.color, data.score and data.ignore
are inherited from parent categories. Legacy `classes` is also accepted.
`summary --by category` and `events --category ID` use resulting IDs.
See also: `focustime help config`, `focustime help data`.
"###;

const SEQUENCES: &str = r###"Reusable plan sequences
=======================
Location: ~/.config/focustime/sequences/<name>.toml.
A value passed to `plan start` or `--sequence` is used as a path when the
file exists or the value contains `/`; otherwise it is resolved as a name
under the sequences directory (`.toml` added when missing). Config directory
follows FOCUSTIME_CONFIG (default ~/.config/focustime).

Minimal sequence TOML:
name = "Deep work"

[[blocks]]
name = "Email"
minutes = 25

[[blocks]]
name = "Code"
minutes = 50

Lifecycle:
  focustime plan start NAME        copy sequence blocks into a new session
  focustime plan start PATH.toml   use an explicit sequence file
  focustime plan start             use ~/.config/focustime/plan.toml
  focustime plan next              close current block and advance
  focustime plan status            show active session and blocks
  focustime plan stop              end the active session
  focustime plan review [--from TIME] [--to TIME]
Blocks advance manually with `plan next`; there is no auto-advance. Sessions
have IDs (`s:ID`) and scheduled occurrences have IDs (`o:ID`), accepted by
`report --plan-key`. See `focustime help plan start` and
`focustime help schedules`.
"###;

const SCHEDULES: &str = r###"Scheduled plans (occurrences)
=============================
Create a schedule:
  focustime plan schedule --sequence NAME|FILE --time HH:MM \
    --from-date YYYY-MM-DD [--to-date YYYY-MM-DD] \
    [--every-days N] [--weekdays mon,tue,...] [--name NAME]

Flags:
  --sequence NAME|FILE  required; sequence name or TOML path
  --time HH:MM          required; local start time
  --from-date DATE      required; YYYY-MM-DD inclusive local date
  --to-date DATE        optional; inclusive; defaults to --from-date
  --every-days N        optional; repeat every N days (default 1)
  --weekdays LIST       optional; mon,tue,wed,thu,fri (default all days)
  --name NAME           optional display name override

Example (weekdays in February 2026):
  focustime plan schedule --sequence deep-work --time 09:00 \
    --from-date 2026-02-02 --to-date 2026-02-27 \
    --every-days 1 --weekdays mon,tue,wed,thu,fri

The command materializes one occurrence per selected local date and rejects
overlapping occurrences. Statuses: scheduled -> started -> completed, or
missed. Occurrences never auto-start. The watcher notifies
notify_before_schedule_minutes before the start with a Start action; start
manually with:
  focustime plan start --occurrence ID
An occurrence not started by the end of its local day becomes missed.
Discovery/management:
  focustime plan schedules
  focustime plan edit ID [options]    # adjust pending/future occurrences
  focustime plan occurrences [--from TIME --to TIME]  # default today..+7d
  focustime plan unschedule ID
All return JSON. `plan edit` preserves started/completed occurrences and only
regenerates future pending ones. Started scheduled sessions appear in `report`
as o:ID. See `focustime help plan schedule`, `focustime help plan edit`,
`focustime help config`.
"###;

const PLAN: &str = r###"Plan commands
=============
Usage:
  focustime plan start [SEQUENCE|PLAN.toml]
  focustime plan start --occurrence ID
  focustime plan next
  focustime plan status
  focustime plan stop
  focustime plan review [--from TIME] [--to TIME]
  focustime plan schedule --sequence NAME|FILE --time HH:MM \
    --from-date DATE [--to-date DATE] [--every-days N] \
    [--weekdays mon,tue,...] [--name NAME]
  focustime plan edit ID [--sequence NAME|FILE] [--time HH:MM] \
    [--from-date DATE] [--to-date DATE] [--every-days N] \
    [--weekdays mon,tue,...] [--name NAME]
  focustime plan schedules
  focustime plan unschedule ID
  focustime plan occurrences [--from TIME] [--to TIME]

Actions:
  start        Start a sequence, default plan.toml, or an occurrence
  next         Close the current block and start the next one
  status       Show the active session and blocks
  stop         End the active session
  review       Aggregate plan sessions/blocks over a time range
  schedule     Create a schedule of sequence occurrences
  edit         Adjust a schedule and regenerate future occurrences
  schedules    List schedules
  unschedule   Remove a schedule by ID and its unresolved occurrences
  occurrences  List occurrences with IDs, times and status

Run `focustime help plan <action>` or `focustime plan <action> --help`.
Topics: `focustime help sequences`, `focustime help schedules`,
`focustime help config`. All plan actions print JSON.
"###;

const PLAN_START: &str = r###"Usage:
  focustime plan start [SEQUENCE|PLAN.toml]
  focustime plan start --occurrence ID

Start a new plan session from a sequence:
  NAME          resolved to ~/.config/focustime/sequences/NAME.toml
  PATH          used directly if it exists or contains `/`
  no argument   uses ~/.config/focustime/plan.toml
With --occurrence ID, start the pending scheduled occurrence and copy its
sequence blocks into the session; the occurrence becomes started.
Prints JSON with the new session and blocks. See `focustime help sequences`
and `focustime help schedules`.
"###;

const PLAN_NEXT: &str = r###"Usage: focustime plan next

Close the current block of the active session and start its next block.
Prints the updated JSON. See `focustime plan status`.
"###;

const PLAN_STATUS: &str = r###"Usage: focustime plan status

Print JSON for the active plan session and its blocks (or inactive state).
"###;

const PLAN_STOP: &str = r###"Usage: focustime plan stop

End the active plan session and its current block. Prints JSON.
"###;

const PLAN_REVIEW: &str = r###"Usage: focustime plan review [--from TIME] [--to TIME]

Aggregate plan sessions and blocks over [from, to); defaults to start of today
to now. Prints JSON. See `focustime help time`.
"###;

const PLAN_SCHEDULE: &str = r###"Usage:
  focustime plan schedule --sequence NAME|FILE --time HH:MM \
    --from-date YYYY-MM-DD [--to-date YYYY-MM-DD] \
    [--every-days N] [--weekdays mon,tue,...] [--name NAME]

Required: --sequence, --time (local HH:MM), --from-date (YYYY-MM-DD).
Optional: --to-date (inclusive; default --from-date), --every-days (default
1), --weekdays (comma list mon,tue,...; default all days), --name (display
name override). Materializes occurrences for every selected local date in
the inclusive range and rejects overlapping occurrences. Prints JSON with
the created schedule and occurrence IDs. See `focustime help schedules` and
`focustime help plan edit`.
"###;

const PLAN_EDIT: &str = r###"Usage:
  focustime plan edit ID [--sequence NAME|FILE] [--time HH:MM] \
    [--from-date YYYY-MM-DD] [--to-date YYYY-MM-DD] \
    [--every-days N] [--weekdays mon,tue,...|all] [--name NAME]

Change an existing schedule in place. Any flag you omit keeps its current
value. At least one flag is required. --weekdays all clears the weekday
restriction; --name "" resets the display name to the sequence name.

Existing started/completed occurrences are preserved untouched. Pending and
notified occurrences are removed and regenerated for scheduled starts at or
after now, using the updated sequence/time/date/repeat settings. Overlaps
are rejected before writing anything.

Prints JSON:
  schedule, removed_occurrences, occurrence_count, occurrences (new starts).
See `focustime help schedules` and `focustime help plan schedule`.
"###;

const PLAN_SCHEDULES: &str = r###"Usage: focustime plan schedules

List schedules as JSON, including IDs, name, sequence, time, date range,
repeat settings and weekdays.
"###;

const PLAN_UNSCHEDULE: &str = r###"Usage: focustime plan unschedule ID

Remove the schedule with the numeric ID. Its unresolved occurrences are
deleted; started/completed occurrences are kept detached. Prints JSON.
"###;

const PLAN_OCCURRENCES: &str = r###"Usage: focustime plan occurrences [--from TIME] [--to TIME]

List scheduled occurrences as JSON: id, schedule_id, name, sequence_path,
scheduled_start_ms, scheduled_local, planned_seconds, status
(scheduled|started|completed|missed) and session_id. Default range is start
of today through seven days ahead; passing --from/--to uses the standard
range defaults. Start a pending occurrence with:
  focustime plan start --occurrence ID
See `focustime help schedules`.
"###;

const MIGRATE: &str = r###"Usage:
  focustime migrate [--config PATH] [--from-db PATH] [--server URL]
    [--window-bucket NAME] [--afk-bucket NAME] [--replace]
    [--no-categories]

Import ActivityWatch window/AFK events and categories into Focustime SQLite.
Sources: --from-db PATH (aw-server-rust sqlite.db or aw-server peewee db)
or --server URL (default config [general] server, falling back to --from-db
when available). Buckets default to ActivityWatch's current window/AFK
buckets; override with --window-bucket/--afk-bucket.
--replace clears existing Focustime events before importing.
--no-categories skips importing ActivityWatch category settings.
Prints JSON. Existing local data is untouched unless --replace is used.
"###;

const VERSION: &str = r###"Usage: focustime version

Print the focustime version string to stdout.
"###;

const CONFIG: &str = r###"Configuration
=============
File: ~/.config/focustime/config.toml
Override: --config PATH or FOCUSTIME_CONFIG.
Restart the watcher after editing:
  systemctl --user restart focustime-watcher.service

[general]
server = "http://127.0.0.1:5600"   # only a default source for migrate
poll_seconds = 1                  # Hyprland active-window polling interval
heartbeat_seconds = 20            # flush interval while unchanged
idle_seconds = 180                # AFK threshold; 0 uses the default 180

[plan]
notifications = true              # desktop notifications for plans/schedules
notify_before_minutes = 5         # reminder before a block reaches its plan
notify_after_every_minutes = 5    # overtime reminder interval
notify_before_schedule_minutes = 5 # reminder before a scheduled plan starts
insights_window_days = 30         # recent window for plan accuracy/deviation

idle_seconds = 0 becomes 180; notification intervals are capped;
insights_window_days is clamped to 1..3650. Plan streak and most-used
sequence in insights are all-time, not limited by insights_window_days.
Categories live in [categories] (see `focustime help categories`).
See also: `focustime help data`, `focustime help sequences`,
`focustime help schedules`.
"###;

const DATA: &str = r###"Data and environment
====================
SQLite database: ~/.local/share/focustime/focustime.db
  Override: FOCUSTIME_DB. `--config` does not move the database.
Configuration: ~/.config/focustime/config.toml
  Override: --config PATH for one command, or FOCUSTIME_CONFIG.
Sequences: <config dir>/sequences/<name>.toml
  Names resolve there; an existing path or a value containing `/` is used
  directly. Config directory follows FOCUSTIME_CONFIG.
Systemd user service: focustime-watcher.service (runs `focustime watch`).
Restart after config changes:
  systemctl --user restart focustime-watcher.service

Runtime is local: the watcher writes intervals to SQLite and needs no
network or ActivityWatch server. ActivityWatch is read only by
`focustime migrate` (from its SQLite DB or REST API).
"###;

const OUTPUT: &str = r###"JSON output
===========
Every command except `help` and `watch` prints one JSON object to stdout.
Errors are plain text on stderr with a non-zero exit code (normally 2).
Query responses usually include "schema_version": 1. Watcher diagnostics go
to stderr so stdout stays parseable. Pipe stdout to jq or parse it directly.

Discovery commands for agents:
  focustime status
  focustime categories
  focustime plan schedules
  focustime plan occurrences [--from TIME] [--to TIME]

Examples:
  focustime report --view week --anchor 2026-02-09 | jq .
  focustime summary --from 2026-02-01 --to 2026-02-08 --by category
See `focustime help time` for TIME formats and range defaults.
"###;

const TIME: &str = r###"Time formats and ranges
========================
TIME accepts:
  - unix milliseconds (for example 1700000000000)
  - YYYY-MM-DD (local midnight)
  - YYYY-MM-DDTHH:MM (local time)
Ranges are [from, to) (to is exclusive). For summary, events and plan review,
defaults are start of today and now. `report` defaults to --view day around
--anchor today. `plan occurrences` without --from/--to lists from start of
today through seven days ahead. Schedule dates are inclusive local dates,
and --time is local HH:MM.
"###;

fn option_takes_value(arg: &str) -> bool {
    matches!(
        arg,
        "--config"
            | "--server"
            | "--from-db"
            | "--window-bucket"
            | "--afk-bucket"
            | "--from"
            | "--to"
            | "--by"
            | "--type"
            | "--app"
            | "--category"
            | "--limit"
            | "--view"
            | "--anchor"
            | "--select-start-ms"
            | "--select-end-ms"
            | "--plan-session"
            | "--plan-key"
            | "--occurrence"
            | "--sequence"
            | "--time"
            | "--from-date"
            | "--to-date"
            | "--every-days"
            | "--weekdays"
            | "--name"
    )
}

pub fn request(args: &[String]) -> Option<Vec<String>> {
    let mut wants_help = false;
    let mut topics: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "help" || arg == "-h" || arg == "--help" {
            wants_help = true;
            i += 1;
            continue;
        }
        if arg.starts_with('-') {
            if !arg.contains('=') && option_takes_value(arg) {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if topics.len() < 2 {
            topics.push(arg.to_string());
        }
        i += 1;
    }
    if wants_help {
        Some(topics)
    } else {
        None
    }
}

pub fn text(topics: &[String]) -> String {
    let first = topics.first().map(String::as_str).unwrap_or("");
    let second = topics.get(1).map(String::as_str);
    if first == "plan" {
        return match second {
            None | Some("plan") => PLAN.to_string(),
            Some("start") => PLAN_START.to_string(),
            Some("next") => PLAN_NEXT.to_string(),
            Some("status") => PLAN_STATUS.to_string(),
            Some("stop") => PLAN_STOP.to_string(),
            Some("review") => PLAN_REVIEW.to_string(),
            Some("schedule") => PLAN_SCHEDULE.to_string(),
            Some("edit") => PLAN_EDIT.to_string(),
            Some("schedules") => PLAN_SCHEDULES.to_string(),
            Some("unschedule") => PLAN_UNSCHEDULE.to_string(),
            Some("occurrences") => PLAN_OCCURRENCES.to_string(),
            Some(other) => format!("Unknown plan action `{other}`.\n\n{PLAN}"),
        };
    }
    let page = match first {
        "" | "help" | "overview" => OVERVIEW,
        "watch" => WATCH,
        "status" => STATUS,
        "report" => REPORT,
        "summary" => SUMMARY,
        "events" => EVENTS,
        "categories" | "category" => CATEGORIES,
        "sequences" | "sequence" | "plans" => SEQUENCES,
        "schedules" | "schedule" => SCHEDULES,
        "config" | "configuration" => CONFIG,
        "data" | "paths" | "environment" | "env" => DATA,
        "output" | "json" => OUTPUT,
        "time" | "times" => TIME,
        "migrate" => MIGRATE,
        "version" => VERSION,
        other => return format!("Unknown help topic `{other}`.\n\n{OVERVIEW}"),
    };
    page.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn help_request_is_navigable_by_command_and_action() {
        let topics = request(&args(&["plan", "schedule", "--help"])).unwrap();
        assert_eq!(topics, args(&["plan", "schedule"]));
        let page = text(&topics);
        assert!(page.starts_with("Usage:"));
        assert!(page.contains("--from-date"));
        assert!(page.contains("help schedules"));

        let topics = request(&args(&["plan", "edit", "7", "--time", "10:00", "--help"])).unwrap();
        assert_eq!(topics, args(&["plan", "edit"]));
        assert!(text(&topics).contains("removed_occurrences"));

        let topics = request(&args(&["plan", "--occurrence", "12", "--help"])).unwrap();
        assert_eq!(topics, args(&["plan"]));
        assert!(text(&topics).contains("Plan commands"));

        let topics = request(&args(&["--help", "report"])).unwrap();
        assert_eq!(topics, args(&["report"]));
        assert!(text(&topics).contains("--plan-key"));
    }

    #[test]
    fn help_request_topics_and_values() {
        let topics = request(&args(&["help", "categories"])).unwrap();
        assert_eq!(topics, args(&["categories"]));
        assert!(text(&topics).contains("[[categories.category_sets]]"));

        let topics = request(&args(&["help"])).unwrap();
        assert!(topics.is_empty());
        let overview = text(&topics);
        assert!(overview.contains("Topics:"));
        assert!(overview.contains("focustime help plan schedule"));

        assert!(request(&args(&["summary", "--by", "category"])).is_none());
        assert!(request(&args(&["plan", "start", "--name", "--help"])).is_none());
    }
}
