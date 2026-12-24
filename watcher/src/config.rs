use crate::categories::Categories;
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct General {
    pub server: String,
    pub poll_seconds: f64,
    pub heartbeat_seconds: f64,
    pub idle_seconds: u64,
}

impl Default for General {
    fn default() -> Self {
        Self {
            server: "http://127.0.0.1:5600".into(),
            poll_seconds: 1.0,
            heartbeat_seconds: 20.0,
            idle_seconds: 180,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct PlanConfig {
    pub notifications: bool,
    pub notify_before_minutes: u32,
    pub notify_after_every_minutes: u32,
    pub notify_before_schedule_minutes: u32,
    pub insights_window_days: u32,
}

impl Default for PlanConfig {
    fn default() -> Self {
        Self {
            notifications: true,
            notify_before_minutes: 5,
            notify_after_every_minutes: 5,
            notify_before_schedule_minutes: 5,
            insights_window_days: 30,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct RawConfig {
    #[serde(default)]
    general: General,
    #[serde(default)]
    plan: PlanConfig,
    /// Optional `[categories]` table mirroring ActivityWatch's settings shape
    /// (`category_sets` + `active_set_ids`, or legacy `classes`).
    #[serde(default)]
    categories: Option<toml::Value>,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub general: General,
    pub plan: PlanConfig,
    /// Locally defined categories from `[categories]`; otherwise filled from
    /// ActivityWatch settings by `focustime report`.
    pub categories: Categories,
    pub categories_configured: bool,
    pub loaded_from: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            general: General::default(),
            plan: PlanConfig::default(),
            categories: Categories::empty(),
            categories_configured: false,
            loaded_from: None,
        }
    }
}

pub fn default_config_path() -> PathBuf {
    if let Ok(p) = std::env::var("FOCUSTIME_CONFIG") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".config"))
        })
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("focustime").join("config.toml")
}

fn parse_raw(text: &str, path: &Path) -> Result<RawConfig, String> {
    if text.trim().is_empty() {
        Ok(RawConfig::default())
    } else {
        toml::from_str(text).map_err(|e| format!("invalid config {}: {e}", path.display()))
    }
}

fn categories_from_toml(
    value: Option<toml::Value>,
    path: &Path,
) -> Result<(Categories, bool), String> {
    let Some(value) = value else {
        return Ok((Categories::empty(), false));
    };
    let json = serde_json::to_value(&value)
        .map_err(|e| format!("invalid [categories] in {}: {e}", path.display()))?;
    let categories = Categories::from_settings(&json)
        .map_err(|e| format!("invalid [categories] in {}: {e}", path.display()))?;
    Ok((categories, true))
}

fn normalize_plan(mut plan: PlanConfig) -> PlanConfig {
    plan.notify_before_minutes = plan.notify_before_minutes.min(1440);
    plan.notify_after_every_minutes = plan.notify_after_every_minutes.clamp(1, 1440);
    plan.notify_before_schedule_minutes = plan.notify_before_schedule_minutes.min(1440);
    plan.insights_window_days = plan.insights_window_days.clamp(1, 3650);
    plan
}

fn normalize_general(mut general: General) -> General {
    if general.server.trim().is_empty() {
        general.server = "http://127.0.0.1:5600".into();
    }
    general.poll_seconds = general.poll_seconds.clamp(0.25, 60.0);
    general.heartbeat_seconds = general
        .heartbeat_seconds
        .clamp(general.poll_seconds.max(1.0), 600.0);
    // AFK is always active: 0 falls back to the default threshold instead of
    // disabling idle tracking.
    if general.idle_seconds == 0 {
        general.idle_seconds = 180;
    }
    general.idle_seconds = general.idle_seconds.min(86_400);
    general
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => Some(t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
        };
        let loaded_from = text.as_ref().map(|_| path.to_path_buf());
        let raw = parse_raw(text.as_deref().unwrap_or(""), path)?;
        let (categories, categories_configured) =
            categories_from_toml(raw.categories, path)?;
        Ok(Config {
            general: normalize_general(raw.general),
            plan: normalize_plan(raw.plan),
            categories,
            categories_configured,
            loaded_from,
        })
    }

    #[cfg(test)]
    fn from_toml(text: &str, path: &Path) -> Result<Self, String> {
        let raw = parse_raw(text, path)?;
        let (categories, categories_configured) =
            categories_from_toml(raw.categories, path)?;
        Ok(Config {
            general: normalize_general(raw.general),
            plan: normalize_plan(raw.plan),
            categories,
            categories_configured,
            loaded_from: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_general_values() {
        let c = Config::from_toml(
            "[general]\npoll_seconds = 0.01\nheartbeat_seconds = 0\nidle_seconds = 999999\n",
            Path::new("test.toml"),
        )
        .unwrap();
        assert_eq!(c.general.poll_seconds, 0.25);
        assert_eq!(c.general.heartbeat_seconds, 1.0);
        assert_eq!(c.general.idle_seconds, 86_400);
    }

    #[test]
    fn plan_insights_window_is_clamped() {
        let c = Config::from_toml(
            "[plan]\ninsights_window_days = 0\n",
            Path::new("test.toml"),
        )
        .unwrap();
        assert_eq!(c.plan.insights_window_days, 1);
        let c = Config::from_toml(
            "[plan]\ninsights_window_days = 99999\n",
            Path::new("test.toml"),
        )
        .unwrap();
        assert_eq!(c.plan.insights_window_days, 3650);
    }

    #[test]
    fn zero_idle_falls_back_to_default_afk_threshold() {
        let c = Config::from_toml("[general]\nidle_seconds = 0\n", Path::new("test.toml")).unwrap();
        assert_eq!(c.general.idle_seconds, 180);
    }

    #[test]
    fn missing_config_uses_defaults() {
        let c = Config::load(Path::new("/nonexistent/focustime/config.toml")).unwrap();
        assert_eq!(c.general.poll_seconds, 1.0);
        assert_eq!(c.general.server, "http://127.0.0.1:5600");
        assert_eq!(c.plan.insights_window_days, 30);
        assert!(c.loaded_from.is_none());
        assert!(!c.categories_configured);
    }

    #[test]
    fn categories_from_config_parse_like_activitywatch_settings() {
        let c = Config::from_toml(
            r##"
[categories]
active_set_ids = ["main"]

[[categories.category_sets]]
id = "main"

[[categories.category_sets.categories]]
name = ["Dev"]
[categories.category_sets.categories.rule]
type = "none"
[categories.category_sets.categories.data]
color = "#7aa2f7"
score = 8

[[categories.category_sets.categories]]
name = ["Dev", "Code"]
[categories.category_sets.categories.rule]
type = "regex"
regex = "^code$"
select_keys = ["app"]

[[categories.category_sets.categories]]
name = ["Uncategorized"]
[categories.category_sets.categories.rule]
type = "none"
"##,
            Path::new("test.toml"),
        )
        .unwrap();
        assert!(c.categories_configured);
        let idx = c.categories.classify("code", "main.rs");
        let (id, _, color, _) = c.categories.info(idx);
        assert_eq!(id, "Dev>Code");
        assert_eq!(color, "#7aa2f7");
        assert_eq!(c.categories.score(idx), 8.0);
        let idx = c.categories.classify("other", "x");
        assert_eq!(c.categories.info(idx).0, "Uncategorized");
    }

    #[test]
    fn legacy_classes_in_config_are_supported() {
        let c = Config::from_toml(
            r##"
[[categories.classes]]
name = ["Web"]
[categories.classes.rule]
type = "regex"
regex = "firefox"
[categories.classes.data]
color = "#7dcfff"
"##,
            Path::new("test.toml"),
        )
        .unwrap();
        assert!(c.categories_configured);
        let idx = c.categories.classify("firefox", "News");
        assert_eq!(c.categories.info(idx).0, "Web");
    }

    #[test]
    fn plan_defaults_and_overrides_are_loaded() {
        let defaults = Config::from_toml("", Path::new("test.toml")).unwrap();
        assert!(defaults.plan.notifications);
        assert_eq!(defaults.plan.notify_before_minutes, 5);
        assert_eq!(defaults.plan.notify_after_every_minutes, 5);

        let custom = Config::from_toml(
            "[plan]\nnotifications = false\nnotify_before_minutes = 0\nnotify_after_every_minutes = 0\n",
            Path::new("test.toml"),
        )
        .unwrap();
        assert!(!custom.plan.notifications);
        assert_eq!(custom.plan.notify_before_minutes, 0);
        assert_eq!(custom.plan.notify_after_every_minutes, 1);
    }

    #[test]
    fn empty_categories_table_uses_embedded_defaults() {
        let c = Config::from_toml("[categories]\n", Path::new("test.toml")).unwrap();
        assert!(c.categories_configured);
        let idx = c.categories.classify("spotify", "");
        assert_eq!(c.categories.info(idx).0, "Media>Music");
    }
}
