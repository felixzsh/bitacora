use regex::{Regex, RegexBuilder};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const DEFAULT_CATEGORIES_JSON: &str = include_str!("../../config/categories.json");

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

#[derive(Debug, Default, Deserialize)]
struct RawConfig {
    #[serde(default)]
    general: General,
}

// ActivityWatch category export format:
// { "id": "...", "categories": [{ "name": [...], "rule": {...}, "data": {...} }] }
#[derive(Debug, Deserialize)]
struct RawCategorySet {
    categories: Vec<RawAwCategory>,
}

#[derive(Debug, Deserialize)]
struct RawAwCategory {
    name: Vec<String>,
    rule: RawAwRule,
    #[serde(default)]
    data: RawAwData,
}

#[derive(Debug, Deserialize)]
struct RawAwRule {
    #[serde(rename = "type")]
    kind: Value,
    #[serde(default)]
    regex: Option<String>,
    #[serde(default)]
    ignore_case: Option<bool>,
    #[serde(default)]
    priority: Option<f64>,
    #[serde(default)]
    weight: Option<f64>,
    #[serde(default)]
    select_keys: Option<Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawAwData {
    color: Option<String>,
    // Bitacora extension stored in ActivityWatch's free-form `data` object.
    ignore: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct Category {
    pub id: String,
    pub label: String,
    pub color: String,
    pub ignore: bool,
    regex: Option<Regex>,
    matches_app: bool,
    matches_title: bool,
    rank: i64,
}

impl Category {
    fn fallback() -> Self {
        Self {
            id: "Uncategorized".into(),
            label: "Uncategorized".into(),
            color: "#8a8a8a".into(),
            ignore: false,
            regex: None,
            matches_app: false,
            matches_title: false,
            rank: 0,
        }
    }

    fn matches(&self, app: &str, title: &str) -> bool {
        let Some(re) = &self.regex else {
            return false;
        };
        (self.matches_app && re.is_match(app)) || (self.matches_title && re.is_match(title))
    }
}

#[derive(Debug, Clone)]
pub struct Categories {
    list: Vec<Category>,
    fallback: Category,
}

fn category_rank(name_len: usize, priority: Option<f64>, weight: Option<f64>) -> i64 {
    let explicit = priority.or(weight);
    match explicit {
        Some(n) if n.is_finite() && n.fract() == 0.0 => n as i64,
        _ => name_len as i64 * 10,
    }
}

fn compile_rule(id: &str, rule: &RawAwRule) -> Result<(Option<Regex>, bool, bool), String> {
    let kind = match &rule.kind {
        Value::String(s) => s.as_str(),
        Value::Null => "none",
        _ => {
            return Err(format!(
                "category '{id}': rule.type must be \"regex\" or \"none\""
            ))
        }
    };
    let pattern = match kind {
        "none" => return Ok((None, false, false)),
        "regex" => rule
            .regex
            .as_deref()
            .ok_or_else(|| format!("category '{id}': regex rule requires a regex string"))?,
        other => return Err(format!("category '{id}': unknown rule type '{other}'")),
    };
    if pattern.is_empty() {
        return Ok((None, false, false));
    }
    let re = RegexBuilder::new(pattern)
        .case_insensitive(rule.ignore_case.unwrap_or(false))
        .multi_line(true)
        .build()
        .map_err(|e| format!("category '{id}': invalid regex '{pattern}': {e}"))?;
    let (matches_app, matches_title) = match &rule.select_keys {
        None => (true, true),
        Some(keys) => {
            let cleaned: Vec<&str> = keys
                .iter()
                .map(String::as_str)
                .filter(|k| !k.is_empty())
                .collect();
            if cleaned.is_empty() {
                (true, true)
            } else {
                (cleaned.contains(&"app"), cleaned.contains(&"title"))
            }
        }
    };
    Ok((Some(re), matches_app, matches_title))
}

impl Categories {
    fn empty() -> Self {
        Self {
            list: Vec::new(),
            fallback: Category::fallback(),
        }
    }

    fn embedded() -> Self {
        Self::from_aw_json(DEFAULT_CATEGORIES_JSON)
            .expect("embedded config/categories.json must be valid")
    }

    /// Official ActivityWatch matching: highest explicit integer priority (or
    /// weight) wins, otherwise the deepest category name; ties keep file order.
    pub fn classify(&self, app: &str, title: &str) -> usize {
        let mut best: Option<(usize, i64)> = None;
        for (i, c) in self.list.iter().enumerate() {
            if c.matches(app, title) && best.map_or(true, |(_, rank)| c.rank > rank) {
                best = Some((i, c.rank));
            }
        }
        best.map(|(i, _)| i).unwrap_or(self.list.len())
    }

    /// Index returned by `classify` -> (id, label, color, ignore).
    pub fn info(&self, idx: usize) -> (&str, &str, &str, bool) {
        let c = self.list.get(idx).unwrap_or(&self.fallback);
        (&c.id, &c.label, &c.color, c.ignore)
    }

    pub fn fallback_info(&self) -> (&str, &str, &str) {
        (
            &self.fallback.id,
            &self.fallback.label,
            &self.fallback.color,
        )
    }

    pub fn from_aw_json(text: &str) -> Result<Self, String> {
        let raw: RawCategorySet =
            serde_json::from_str(text).map_err(|e| format!("invalid categories JSON: {e}"))?;
        let mut list = Vec::with_capacity(raw.categories.len());
        let mut fallback: Option<Category> = None;
        let mut seen = HashSet::new();
        for raw_c in raw.categories {
            let RawAwCategory { name, rule, data } = raw_c;
            if name.is_empty() || name.iter().any(|s| s.trim().is_empty()) {
                return Err("category name must be a non-empty array of strings".into());
            }
            let id = name.join(">");
            if !seen.insert(id.clone()) {
                return Err(format!("duplicate category name '{id}'"));
            }
            let color = data
                .color
                .filter(|c| !c.trim().is_empty())
                .unwrap_or_else(|| "#8a8a8a".into());
            let (regex, matches_app, matches_title) = compile_rule(&id, &rule)?;
            let rank = category_rank(name.len(), rule.priority, rule.weight);
            let c = Category {
                label: id.clone(),
                id,
                color,
                ignore: data.ignore.unwrap_or(false),
                regex,
                matches_app,
                matches_title,
                rank,
            };
            let is_uncategorized = name.len() == 1 && name[0].eq_ignore_ascii_case("uncategorized");
            if is_uncategorized {
                fallback = Some(Category {
                    ignore: false,
                    rank: 0,
                    ..c
                });
            } else {
                list.push(c);
            }
        }
        Ok(Self {
            list,
            fallback: fallback.unwrap_or_else(Category::fallback),
        })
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

fn parse_raw(text: &str, path: &Path) -> Result<RawConfig, String> {
    if text.trim().is_empty() {
        Ok(RawConfig::default())
    } else {
        toml::from_str(text).map_err(|e| format!("invalid config {}: {e}", path.display()))
    }
}

fn normalize_general(mut general: General) -> General {
    if general.server.trim().is_empty() {
        general.server = "http://127.0.0.1:5600".into();
    }
    general.poll_seconds = general.poll_seconds.clamp(0.25, 60.0);
    general.heartbeat_seconds = general
        .heartbeat_seconds
        .clamp(general.poll_seconds.max(1.0), 600.0);
    general.idle_seconds = general.idle_seconds.min(86_400);
    general
}

fn categories_path_for_config(config_path: &Path) -> PathBuf {
    config_path.with_file_name("categories.json")
}

impl Config {
    /// Load only `[general]` from config.toml (used by the watcher).
    pub fn load_general(path: &Path) -> Result<Self, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => Some(t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
        };
        let loaded_from = text.as_ref().map(|_| path.to_path_buf());
        let raw = parse_raw(text.as_deref().unwrap_or(""), path)?;
        Ok(Config {
            general: normalize_general(raw.general),
            categories: Categories::empty(),
            loaded_from,
        })
    }

    /// Load config.toml plus the sibling categories.json (used by the report).
    pub fn load(path: &Path) -> Result<Self, String> {
        let mut cfg = Self::load_general(path)?;
        let categories_path = categories_path_for_config(path);
        let text = match std::fs::read_to_string(&categories_path) {
            Ok(t) => Some(t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("cannot read {}: {e}", categories_path.display())),
        };
        cfg.categories = match text {
            Some(t) => Categories::from_aw_json(&t)
                .map_err(|e| format!("{}: {e}", categories_path.display()))?,
            None => Categories::embedded(),
        };
        Ok(cfg)
    }

    #[cfg(test)]
    pub fn from_sources(
        toml_text: &str,
        categories_text: &str,
        path: &Path,
    ) -> Result<Self, String> {
        let raw = parse_raw(toml_text, path)?;
        let categories = Categories::from_aw_json(categories_text)?;
        Ok(Config {
            general: normalize_general(raw.general),
            categories,
            loaded_from: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_CATEGORIES: &str = r##"
{
  "id": "test",
  "categories": [
    {
      "name": ["Development"],
      "rule": {
        "type": "regex",
        "regex": "^(code)$|github",
        "ignore_case": true,
        "priority": 50,
        "select_keys": ["app", "title"]
      },
      "data": {"color": "#7aa2f7"}
    },
    {
      "name": ["Web"],
      "rule": {
        "type": "regex",
        "regex": "^firefox$",
        "priority": 20,
        "select_keys": ["app"]
      },
      "data": {"color": "#7dcfff"}
    },
    {
      "name": ["Ignored"],
      "rule": {"type": "regex", "regex": "^lock$"},
      "data": {"color": "#565f89", "ignore": true}
    },
    {
      "name": ["Uncategorized"],
      "rule": {"type": "none"},
      "data": {"color": "#999999"}
    }
  ]
}
"##;

    fn cfg() -> Config {
        let text = "[general]\nheartbeat_seconds = 10\n";
        Config::from_sources(text, TEST_CATEGORIES, Path::new("test.toml")).unwrap()
    }

    #[test]
    fn priority_beats_file_order_and_titles_match() {
        let c = cfg();
        let i = c.categories.classify("firefox", "GitHub - Pull requests");
        assert_eq!(c.categories.info(i).0, "Development");
        let i = c.categories.classify("firefox", "News");
        assert_eq!(c.categories.info(i).0, "Web");
    }

    #[test]
    fn select_keys_limits_matched_fields() {
        let c = cfg();
        // "Web" only tests app, so a title containing firefox must not pick it.
        let i = c.categories.classify("unknown", "firefox");
        assert_eq!(c.categories.info(i).0, "Uncategorized");
    }

    #[test]
    fn explicit_priority_beats_category_order() {
        let cats = r##"
{
  "categories": [
    {"name": ["First"], "rule": {"type": "regex", "regex": "x", "priority": 10}},
    {"name": ["Second"], "rule": {"type": "regex", "regex": "x", "priority": 20}}
  ]
}
"##;
        let c = Categories::from_aw_json(cats).unwrap();
        let i = c.classify("other", "x");
        assert_eq!(c.info(i).0, "Second");
    }

    #[test]
    fn falls_back_to_uncategorized_with_custom_color() {
        let c = cfg();
        let i = c.categories.classify("unknown", "nothing");
        let (id, label, color, ignore) = c.categories.info(i);
        assert_eq!(id, "Uncategorized");
        assert_eq!(label, "Uncategorized");
        assert_eq!(color, "#999999");
        assert!(!ignore);
    }

    #[test]
    fn ignore_flag_is_kept_from_data() {
        let c = cfg();
        let i = c.categories.classify("lock", "");
        assert!(c.categories.info(i).3);
    }

    #[test]
    fn invalid_regex_is_reported() {
        let text = r#"{"categories":[{"name":["Bad"],
            "rule":{"type":"regex","regex":"("}}]}"#;
        let err = Categories::from_aw_json(text).unwrap_err();
        assert!(err.contains("category 'Bad': invalid regex"));
    }

    #[test]
    fn rejects_non_official_shapes() {
        let err =
            Categories::from_aw_json(r#"{"categories":[{"name":[],"rule":{"type":"none"}}]}"#)
                .unwrap_err();
        assert!(err.contains("non-empty"));
        let err =
            Categories::from_aw_json(r#"{"categories":[{"name":["X"],"rule":{}}]}"#).unwrap_err();
        assert!(err.contains("type"));
        let err = Categories::from_aw_json(r#"{"classes":[]}"#).unwrap_err();
        assert!(err.contains("categories"));
    }

    #[test]
    fn embedded_default_categories_are_valid() {
        let c = Categories::embedded();
        assert_eq!(c.info(c.classify("zen", "GitHub")).0, "Development");
        assert_eq!(c.info(c.classify("zen", "YouTube")).0, "Media");
        assert_eq!(c.info(c.classify("zen", "News")).0, "Browsing");
        let ignored = c.classify("omarchy-launch", "");
        assert_eq!(c.info(ignored).0, "Ignored");
        assert!(c.info(ignored).3);
        assert_eq!(c.info(c.classify("unknown", "")).0, "Uncategorized");
    }

    #[test]
    fn missing_config_uses_defaults() {
        let c = Config::load_general(Path::new("/nonexistent/bitacora/config.toml")).unwrap();
        assert_eq!(c.general.poll_seconds, 1.0);
        let c = Config::from_sources("", TEST_CATEGORIES, Path::new("missing.toml")).unwrap();
        assert_eq!(c.categories.classify("anything", "anything"), 3);
    }
}
