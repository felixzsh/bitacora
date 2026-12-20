mod aw;
mod categories;
mod config;
mod http;
mod hyprland;
mod idle;
mod report;

use aw::{AwBucket, AwClient};
use chrono::{DateTime, Local, NaiveDate, Utc};
use config::{default_config_path, Config};
use hyprland::Hyprland;
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::process::ExitCode;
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
    action: Option<String>,
    data: Option<String>,
    config: Option<PathBuf>,
    server: Option<String>,
    view: Option<String>,
    anchor: Option<String>,
    select_start_ms: Option<i64>,
    select_end_ms: Option<i64>,
}

fn help() -> &'static str {
    "bitacora — ActivityWatch watcher and reporter for Hyprland\n\
     \n\
     Usage:\n\
       bitacora watch  [--config PATH] [--server URL]\n\
       bitacora report [--config PATH] [--server URL]\n\
         [--view day|week|month] [--anchor YYYY-MM-DD]\n\
       bitacora categories get|save [--config PATH] [--server URL] [--data JSON]\n\
     \n\
     Commands:\n\
       watch        Track the active Hyprland window and idle state into ActivityWatch\n\
       report       Print a JSON summary of today and the last 7 days\n\
       categories   Read or save ActivityWatch's own category settings\n\
     \n\
     Options:\n\
       --config PATH   TOML config (default ~/.config/bitacora/config.toml)\n\
       --server URL    ActivityWatch server (default http://127.0.0.1:5600)\n\
       --view VIEW     Chart range: day (default), week or month\n\
       --anchor DATE   Date YYYY-MM-DD inside the chart range (default today)\n\
       --select-start-ms MS, --select-end-ms MS\n\
                       Optional selected bar interval (unix milliseconds)\n\
       --data JSON     Payload for `categories save` (category_sets,\n\
                       active_set_ids, classes)\n"
}

fn parse_args(args: &[String]) -> Result<Opts, String> {
    let mut command = String::new();
    let mut action = None;
    let mut data = None;
    let mut config = None;
    let mut server = None;
    let mut view = None;
    let mut anchor = None;
    let mut select_start_ms = None;
    let mut select_end_ms = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" | "help" => return Err("__help__".into()),
            "--data" => {
                i += 1;
                if i >= args.len() {
                    return Err("--data requires JSON".into());
                }
                data = Some(args[i].clone());
            }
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
            arg if arg.starts_with("--data=") => {
                data = Some(arg["--data=".len()..].to_string());
            }
            arg if arg.starts_with("--config=") => {
                config = Some(PathBuf::from(&arg["--config=".len()..]));
            }
            arg if arg.starts_with("--server=") => {
                server = Some(arg["--server=".len()..].to_string());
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
            arg if arg.starts_with('-') => {
                return Err(format!("unknown option: {arg}"));
            }
            other => {
                if command.is_empty() {
                    command = other.to_string();
                } else if command == "categories" && action.is_none() {
                    action = Some(other.to_string());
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
        action,
        data,
        config,
        server,
        view,
        anchor,
        select_start_ms,
        select_end_ms,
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

fn window_data(app: &str, title: &str) -> Map<String, Value> {
    let mut data = Map::new();
    data.insert("app".into(), Value::String(app.to_string()));
    data.insert("title".into(), Value::String(title.to_string()));
    data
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

fn ensure_wayland_display() {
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

fn run_watch(opts: &Opts) -> Result<(), String> {
    let cfg = Config::load(&config_path(opts))?;
    let server = server_for(&cfg, opts);
    let aw = AwClient::new(&server);
    let host = hostname();
    let heartbeat = cfg.general.heartbeat_seconds;
    let poll = Duration::from_secs_f64(cfg.general.poll_seconds.max(0.25));

    if let Some(path) = &cfg.loaded_from {
        eprintln!(
            "[bitacora] watching Hyprland -> {} (config {})",
            server,
            path.display()
        );
    } else {
        eprintln!(
            "[bitacora] watching Hyprland -> {} (default config)",
            server
        );
    }

    install_signal_handlers();
    ensure_wayland_display();

    let window_bucket_id = format!("aw-watcher-window_{host}");
    let afk_bucket_id = format!("aw-watcher-afk_{host}");
    let mut window_bucket = AwBucket::new(
        window_bucket_id,
        "currentwindow",
        "aw-watcher-window",
        host.clone(),
        heartbeat,
    );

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
                eprintln!("[bitacora] waiting for Hyprland IPC socket…");
                logged_wait = true;
            }
        }

        if let Some(hypr) = &hyprland {
            if idle_handle.is_none() && cfg.general.idle_seconds > 0 {
                let aw_clone = aw.clone();
                let bucket = afk_bucket_id.clone();
                let host_clone = host.clone();
                let stop_clone = Arc::clone(&stop_flag);
                let timeout = cfg.general.idle_seconds;
                idle_handle = Some(thread::spawn(move || {
                    idle::run_afk(
                        aw_clone,
                        bucket,
                        host_clone,
                        timeout,
                        heartbeat,
                        stop_clone,
                    );
                }));
            }
            match hypr.active_window() {
                Ok(window) => {
                    let data = window
                        .as_ref()
                        .map(|w| window_data(&w.app, &w.title));
                    window_bucket.update(&aw, data, Utc::now());
                }
                Err(e) => {
                    eprintln!("[bitacora] {}", e);
                }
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

    // Best-effort flush so the last event ends at shutdown, not at the
    // previous periodic heartbeat.
    let now = Utc::now();
    stop_flag.store(true, Ordering::Relaxed);
    if idle_handle.is_some() {
        // Give the idle thread its final heartbeat before closing the window.
        thread::sleep(Duration::from_millis(600));
    }
    window_bucket.close(&aw, now);
    if let Some(handle) = idle_handle {
        let _ = handle.join();
    }
    Ok(())
}

fn find_bucket(
    buckets: &std::collections::HashMap<String, Value>,
    preferred: &str,
    kind: &str,
) -> Option<String> {
    if buckets.contains_key(preferred) {
        return Some(preferred.to_string());
    }
    let mut candidates: Vec<&String> = buckets
        .iter()
        .filter(|(_, b)| b.get("type").and_then(Value::as_str) == Some(kind))
        .map(|(id, _)| id)
        .collect();
    candidates.sort();
    candidates.first().map(|id| (*id).clone())
}

fn fetch_events(
    aw: &AwClient,
    bucket: Option<&str>,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Vec<aw::Event>, String> {
    match bucket {
        Some(id) => aw.get_events(id, start, end),
        None => Ok(Vec::new()),
    }
}

fn run_report(opts: &Opts) -> Result<(), String> {
    let mut cfg = load_config(opts)?;
    let server = server_for(&cfg, opts);
    let aw = AwClient::new(&server);
    let settings = aw.get_settings().map_err(|e| format!("categories: {e}"))?;
    cfg.categories = categories::Categories::from_settings(&settings)?;
    let host = hostname();
    let now = Utc::now();
    let start = report::range_start(now);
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

    let buckets = aw.list_buckets().map_err(|e| {
        format!(
            "cannot reach ActivityWatch at {server}: {e}\n\
             is aw-server running? try: systemctl --user status bitacora-server"
        )
    })?;
    let window_id = find_bucket(
        &buckets,
        &format!("aw-watcher-window_{host}"),
        "currentwindow",
    );
    let afk_id = find_bucket(
        &buckets,
        &format!("aw-watcher-afk_{host}"),
        "afkstatus",
    );

    let window_events = fetch_events(&aw, window_id.as_deref(), start, now)?;
    let afk_events = fetch_events(&aw, afk_id.as_deref(), start, now)?;
    let (chart_start, chart_end) = report::chart_range(view, anchor);
    let reuse = chart_start.timestamp_millis() >= start.timestamp_millis()
        || chart_start > now;
    let extra_chart = if !reuse {
        let end = chart_end.min(now);
        Some((
            fetch_events(&aw, window_id.as_deref(), chart_start, end)?,
            fetch_events(&aw, afk_id.as_deref(), chart_start, end)?,
        ))
    } else {
        None
    };
    let (chart_window, chart_afk) = match &extra_chart {
        Some((w, a)) => (w.as_slice(), a.as_slice()),
        None => (window_events.as_slice(), afk_events.as_slice()),
    };
    let available = window_id.is_some();
    let selection = match (opts.select_start_ms, opts.select_end_ms) {
        (None, None) => None,
        (Some(s), Some(e)) if e > s => Some((s, e)),
        (Some(_), Some(_)) => {
            return Err("--select-end-ms must be greater than --select-start-ms".into())
        }
        _ => {
            return Err("--select-start-ms and --select-end-ms must be used together".into())
        }
    };
    let report = report::build_report(
        &cfg,
        now,
        &host,
        aw.base(),
        &window_events,
        &afk_events,
        available,
        view,
        anchor,
        chart_window,
        chart_afk,
        selection,
    );
    let json = serde_json::to_string(&report).map_err(|e| e.to_string())?;
    println!("{json}");
    Ok(())
}

fn run_categories(opts: &Opts) -> Result<(), String> {
    let cfg = Config::load(&config_path(opts))?;
    let server = server_for(&cfg, opts);
    let aw = AwClient::new(&server);
    match opts.action.as_deref().unwrap_or("get") {
        "get" => {
            let settings = aw.get_settings()?;
            let json = serde_json::to_string(&settings).map_err(|e| e.to_string())?;
            println!("{json}");
            Ok(())
        }
        "save" => {
            let raw = opts
                .data
                .as_deref()
                .ok_or("categories save requires --data JSON")?;
            let payload: Value = serde_json::from_str(raw)
                .map_err(|e| format!("invalid --data JSON: {e}"))?;
            let obj = payload
                .as_object()
                .ok_or("categories save --data must be a JSON object")?;
            if obj.is_empty() {
                return Err("categories save --data has no settings to write".into());
            }
            for (key, value) in obj {
                match key.as_str() {
                    "category_sets" | "classes" => {
                        if !value.is_array() {
                            return Err(format!("{key} must be a JSON array"));
                        }
                    }
                    "active_set_ids" => {
                        let ids = value
                            .as_array()
                            .ok_or("active_set_ids must be a JSON array")?;
                        if !ids.iter().all(Value::is_string) {
                            return Err("active_set_ids must contain strings".into());
                        }
                    }
                    other => return Err(format!("unsupported settings key '{other}'")),
                }
            }
            for key in ["category_sets", "active_set_ids", "classes"] {
                if let Some(value) = obj.get(key) {
                    aw.post_setting(key, value)?;
                }
            }
            let settings = aw.get_settings()?;
            let json = serde_json::to_string(&settings).map_err(|e| e.to_string())?;
            println!("{json}");
            Ok(())
        }
        other => Err(format!(
            "unknown categories action '{other}' (use get or save)"
        )),
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let opts = parse_args(args)?;
    match opts.command.as_str() {
        "watch" => run_watch(&opts),
        "report" => run_report(&opts),
        "categories" => run_categories(&opts),
        "version" | "--version" => {
            println!("bitacora {}", env!("CARGO_PKG_VERSION"));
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
            eprintln!("bitacora: {e}");
            ExitCode::from(2)
        }
    }
}
