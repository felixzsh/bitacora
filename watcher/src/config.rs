use regex::Regex;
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
struct RawCategory {
    id: String,
    label: Option<String>,
    color: Option<String>,
    #[serde(default)]
    match_apps: Vec<String>,
    #[serde(default)]
    match_titles: Vec<String>,
    #[serde(default)]
    ignore: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
struct RawFallback {
    id: String,
    label: String,
    color: String,
}

impl Default for RawFallback {
    fn default() -> Self {
        Self {
            id: "uncategorized".into(),
            label: "Uncategorized".into(),
            color: "#8a8a8a".into(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct RawConfig {
    #[serde(default)]
    general: General,
    #[serde(default)]
    fallback: RawFallback,
    #[serde(default)]
    category: Vec<RawCategory>,
}

#[derive(Debug, Clone)]
pub struct Category {
    pub id: String,
    pub label: String,
    pub color: String,
    pub ignore: bool,
    app_res: Vec<Regex>,
    title_res: Vec<Regex>,
}

impl Category {
    fn matches_title(&self, title: &str) -> bool {
        self.title_res.iter().any(|re| re.is_match(title))
    }

    fn matches_app(&self, app: &str) -> bool {
        self.app_res.iter().any(|re| re.is_match(app))
    }
}

#[derive(Debug, Clone)]
pub struct Categories {
    list: Vec<Category>,
    fallback: Category,
}

impl Categories {
    /// First matching title rule wins, then the first matching app rule.
    /// Titles are more specific than the app name (e.g. a browser window
    /// showing GitHub belongs to Development, not Browsing).
    pub fn classify(&self, app: &str, title: &str) -> usize {
        for (i, c) in self.list.iter().enumerate() {
            if c.matches_title(title) {
                return i;
            }
        }
        for (i, c) in self.list.iter().enumerate() {
            if c.matches_app(app) {
                return i;
            }
        }
        self.list.len()
    }

    /// Index returned by `classify` -> (id, label, color, ignore).
    pub fn info(&self, idx: usize) -> (&str, &str, &str, bool) {
        let c = self.list.get(idx).unwrap_or(&self.fallback);
        (&c.id, &c.label, &c.color, c.ignore)
    }

    pub fn fallback_info(&self) -> (&str, &str, &str) {
        (&self.fallback.id, &self.fallback.label, &self.fallback.color)
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub general: General,
    pub categories: Categories,
    pub loaded_from: Option<PathBuf>,
}

pub fn default_config_path() -> PathBuf {
    if let Ok(p) = std::env::var("BITACORA_CONFIG") {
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
    base.join("bitacora").join("config.toml")
}

fn compile_category(
    id: String,
    label: Option<String>,
    color: Option<String>,
    apps: &[String],
    titles: &[String],
    ignore: bool,
) -> Result<Category, String> {
    let compile = |patterns: &[String], kind: &str| -> Result<Vec<Regex>, String> {
        patterns
            .iter()
            .map(|p| {
                Regex::new(p).map_err(|e| {
                    format!("category '{id}': invalid {kind} regex '{p}': {e}")
                })
            })
            .collect()
    };
    Ok(Category {
        label: label.unwrap_or_else(|| id.clone()),
        color: color.unwrap_or_else(|| "#8a8a8a".into()),
        app_res: compile(apps, "match_apps")?,
        title_res: compile(titles, "match_titles")?,
        id,
        ignore,
    })
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => Some(t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
        };
        let loaded_from = text.as_ref().map(|_| path.to_path_buf());
        let cfg = match text {
            Some(t) => Self::from_toml(&t, path)?,
            None => Self::from_toml("", path)?,
        };
        Ok(Config {
            loaded_from,
            ..cfg
        })
    }

    pub fn from_toml(text: &str, path: &Path) -> Result<Self, String> {
        let raw: RawConfig = if text.trim().is_empty() {
            RawConfig::default()
        } else {
            toml::from_str(text)
                .map_err(|e| format!("invalid config {}: {e}", path.display()))?
        };

        let mut general = raw.general;
        if general.server.trim().is_empty() {
            general.server = "http://127.0.0.1:5600".into();
        }
        general.poll_seconds = general.poll_seconds.clamp(0.25, 60.0);
        general.heartbeat_seconds = general
            .heartbeat_seconds
            .clamp(general.poll_seconds.max(1.0), 600.0);
        general.idle_seconds = general.idle_seconds.min(86_400);

        let mut seen = std::collections::HashSet::new();
        let mut list = Vec::with_capacity(raw.category.len());
        for c in &raw.category {
            if c.id.trim().is_empty() {
                return Err("category id must not be empty".into());
            }
            if c.id == raw.fallback.id || !seen.insert(c.id.clone()) {
                return Err(format!("duplicate category id '{}'", c.id));
            }
            list.push(compile_category(
                c.id.clone(),
                c.label.clone(),
                c.color.clone(),
                &c.match_apps,
                &c.match_titles,
                c.ignore,
            )?);
        }

        let fallback = compile_category(
            raw.fallback.id.clone(),
            Some(raw.fallback.label.clone()),
            Some(raw.fallback.color.clone()),
            &[],
            &[],
            false,
        )?;

        Ok(Config {
            general,
            categories: Categories { list, fallback },
            loaded_from: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        let text = r##"
[general]
heartbeat_seconds = 10
[fallback]
id = "uncategorized"
label = "Uncategorized"
color = "#999999"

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
ignore = true
match_apps = ["^lock$"]
"##;
        Config::from_toml(text, Path::new("test.toml")).unwrap()
    }

    #[test]
    fn title_rule_beats_app_rule() {
        let c = cfg();
        let i = c.categories.classify("firefox", "GitHub - Pull requests");
        assert_eq!(c.categories.info(i).0, "dev");
        let i = c.categories.classify("firefox", "News");
        assert_eq!(c.categories.info(i).0, "web");
    }

    #[test]
    fn falls_back_when_nothing_matches() {
        let c = cfg();
        let i = c.categories.classify("unknown", "nothing");
        assert_eq!(c.categories.info(i).0, "uncategorized");
        assert!(!c.categories.info(i).3);
    }

    #[test]
    fn ignore_flag_is_kept() {
        let c = cfg();
        let i = c.categories.classify("lock", "");
        assert!(c.categories.info(i).3);
    }

    #[test]
    fn invalid_regex_is_reported() {
        let text = "[[category]]\nid = \"x\"\nmatch_apps = [\"(\"]\n";
        let err = Config::from_toml(text, Path::new("bad.toml")).unwrap_err();
        assert!(err.contains("invalid match_apps regex"));
    }

    #[test]
    fn missing_file_uses_defaults() {
        let c = Config::from_toml("", Path::new("missing.toml")).unwrap();
        assert_eq!(c.general.poll_seconds, 1.0);
        assert_eq!(c.categories.classify("anything", "anything"), 0);
    }
}
