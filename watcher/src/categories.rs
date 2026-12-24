use regex::{Regex, RegexBuilder};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

// ActivityWatch's shipped default categories (aw-webui src/util/classes.ts).
// Used only when the server has no category settings saved yet.
const DEFAULT_CATEGORIES_JSON: &str = r##"[
  {
    "name": ["Work"],
    "rule": {
      "type": "regex",
      "regex": "Google Docs|Google Sheets|libreoffice|ReText|TextEdit|^Pages$|Obsidian"
    },
    "data": {"color": "#4ADE80", "score": 10}
  },
  {
    "name": ["Work", "Programming"],
    "rule": {
      "type": "regex",
      "regex": "GitHub|Stack Overflow|BitBucket|Gitlab|vim|Spyder|^kate$|Ghidra|Scite|iTerm|Visual Studio Code"
    }
  },
  {
    "name": ["Work", "Programming", "ActivityWatch"],
    "rule": {"type": "regex", "regex": "ActivityWatch|aw-", "ignore_case": true}
  },
  {"name": ["Work", "Image"], "rule": {"type": "regex", "regex": "GIMP|Inkscape"}},
  {"name": ["Work", "Video"], "rule": {"type": "regex", "regex": "Kdenlive"}},
  {"name": ["Work", "Audio"], "rule": {"type": "regex", "regex": "Audacity"}},
  {"name": ["Work", "3D"], "rule": {"type": "regex", "regex": "Blender"}},
  {"name": ["Media"], "rule": {"type": "none"}, "data": {"color": "#F87171"}},
  {
    "name": ["Media", "Games"],
    "rule": {"type": "regex", "regex": "Minecraft|RimWorld"},
    "data": {"color": "#FB923C"}
  },
  {
    "name": ["Media", "Video"],
    "rule": {"type": "regex", "regex": "YouTube|Plex|VLC"},
    "data": {"color": "#F87171"}
  },
  {
    "name": ["Media", "Social Media"],
    "rule": {
      "type": "regex",
      "regex": "reddit|Facebook|Twitter|Instagram|devRant|LinkedIn|Hacker News",
      "ignore_case": true
    },
    "data": {"color": "#FACC15"}
  },
  {
    "name": ["Media", "Music"],
    "rule": {"type": "regex", "regex": "Spotify|Deezer|Amazon Music", "ignore_case": true},
    "data": {"color": "#A3E635"}
  },
  {"name": ["Comms"], "rule": {"type": "none"}, "data": {"color": "#67E8F9"}},
  {
    "name": ["Comms", "IM"],
    "rule": {
      "type": "regex",
      "regex": "Messenger|Telegram|Signal|WhatsApp|Rambox|Slack|Riot|Element|Discord|Nheko|NeoChat|Mattermost|^Texts$"
    }
  },
  {
    "name": ["Comms", "Email"],
    "rule": {"type": "regex", "regex": "Gmail|Thunderbird|mutt|alpine|Superhuman"}
  },
  {"name": ["Uncategorized"], "rule": {"type": "none"}, "data": {"color": "#CCC"}}
]"##;

#[derive(Debug, Deserialize)]
struct RawCategory {
    name: Vec<String>,
    #[serde(default)]
    rule: Option<RawRule>,
    #[serde(default)]
    data: Option<RawData>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawRule {
    #[serde(rename = "type")]
    kind: Option<Value>,
    regex: Option<String>,
    ignore_case: Option<bool>,
    priority: Option<f64>,
    weight: Option<f64>,
    select_keys: Option<Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawData {
    color: Option<String>,
    ignore: Option<bool>,
    score: Option<Value>,
}

struct SetData {
    id: String,
    categories: Vec<RawCategory>,
    tombstones: Vec<String>,
}

struct Candidate {
    name: Vec<String>,
    regex: Option<Regex>,
    matches_app: bool,
    matches_title: bool,
    rank: i64,
    own_color: Option<String>,
    own_score: Option<f64>,
    ignore: bool,
}

#[derive(Debug, Clone)]
pub struct Category {
    pub id: String,
    pub label: String,
    pub color: String,
    pub score: f64,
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
            score: 0.0,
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

fn name_key(name: &[String]) -> String {
    serde_json::to_string(name).unwrap_or_default()
}

// Focustime's simplified taxonomy supports two levels: parent and child.
// Deeper ActivityWatch paths collapse into a single child label.
fn flatten_name(name: &[String]) -> Vec<String> {
    if name.len() <= 2 {
        return name.to_vec();
    }
    vec![name[0].clone(), name[1..].join(" / ")]
}

fn parse_categories(value: Option<&Value>) -> Vec<RawCategory> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| serde_json::from_value::<RawCategory>(item.clone()).ok())
        .filter(|cat| {
            !cat.name.is_empty()
                && cat.name.iter().all(|segment| !segment.trim().is_empty())
        })
        .collect()
}

fn default_categories() -> Vec<RawCategory> {
    serde_json::from_str(DEFAULT_CATEGORIES_JSON)
        .expect("embedded ActivityWatch defaults must be valid")
}

fn category_rank(name_len: usize, priority: Option<f64>, weight: Option<f64>) -> i64 {
    let explicit = priority.or(weight);
    match explicit {
        Some(n) if n.is_finite() && n.fract() == 0.0 => n as i64,
        _ => name_len as i64 * 10,
    }
}

fn parse_score(value: &Value) -> Option<f64> {
    let parsed = match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }?;
    parsed.is_finite().then_some(parsed)
}

fn build_candidate(name: Vec<String>, raw: &RawCategory) -> Candidate {
    let rule = raw.rule.as_ref();
    let is_regex = matches!(rule.and_then(|r| r.kind.as_ref()), Some(Value::String(kind)) if kind == "regex");
    let (regex, matches_app, matches_title) = if is_regex {
        let rule = rule.expect("rule present when type is regex");
        let pattern = rule.regex.as_deref().unwrap_or("");
        if pattern.is_empty() {
            (None, false, false)
        } else {
            match RegexBuilder::new(pattern)
                .case_insensitive(rule.ignore_case.unwrap_or(false))
                .multi_line(true)
                .build()
            {
                Ok(re) => {
                    let (app, title) = match &rule.select_keys {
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
                    (Some(re), app, title)
                }
                Err(_) => (None, false, false),
            }
        }
    } else {
        (None, false, false)
    };
    let (priority, weight) = match rule {
        Some(r) => (r.priority, r.weight),
        None => (None, None),
    };
    let name_len = name.len();
    Candidate {
        name,
        regex,
        matches_app,
        matches_title,
        rank: category_rank(name_len, priority, weight),
        own_color: raw
            .data
            .as_ref()
            .and_then(|d| d.color.as_deref())
            .filter(|c| !c.trim().is_empty())
            .map(str::to_string),
        own_score: raw
            .data
            .as_ref()
            .and_then(|d| d.score.as_ref())
            .and_then(parse_score),
        ignore: raw
            .data
            .as_ref()
            .and_then(|d| d.ignore)
            .unwrap_or(false),
    }
}

fn inherited_color(name: &[String], own_colors: &HashMap<String, String>) -> Option<String> {
    for len in (1..=name.len()).rev() {
        let prefix = &name[..len];
        if let Some(color) = own_colors.get(&name_key(prefix)) {
            return Some(color.clone());
        }
    }
    None
}

fn inherited_score(name: &[String], own_scores: &HashMap<String, f64>) -> Option<f64> {
    for len in (1..=name.len()).rev() {
        let prefix = &name[..len];
        if let Some(score) = own_scores.get(&name_key(prefix)) {
            return Some(*score);
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct CategoryView {
    pub id: String,
    pub label: String,
    pub color: String,
    pub score: f64,
    pub ignore: bool,
}

impl Categories {
    /// Placeholder used before the report loads ActivityWatch settings.
    pub fn empty() -> Self {
        Self {
            list: Vec::new(),
            fallback: Category::fallback(),
        }
    }

    /// Build the active category list from ActivityWatch's `/api/0/settings`.
    /// Supports category sets (priority order + tombstones), legacy `classes`
    /// and the shipped defaults when nothing was saved yet.
    pub fn from_settings(settings: &Value) -> Result<Self, String> {
        let object = settings
            .as_object()
            .ok_or("ActivityWatch settings must be a JSON object")?;
        let mut sets: Vec<SetData> = Vec::new();
        if let Some(items) = object.get("category_sets").and_then(Value::as_array) {
            for item in items {
                let Some(obj) = item.as_object() else { continue };
                let Some(id) = obj.get("id").and_then(Value::as_str) else {
                    continue;
                };
                if id.is_empty() || sets.iter().any(|s| s.id == id) {
                    continue;
                }
                let categories = parse_categories(obj.get("categories"));
                let tombstones = obj
                    .get("tombstones")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                sets.push(SetData {
                    id: id.to_string(),
                    categories,
                    tombstones,
                });
            }
        }
        let mut active_ids: Vec<String> = object
            .get("active_set_ids")
            .and_then(Value::as_array)
            .map(|arr| {
                let mut ids = Vec::new();
                for value in arr {
                    let Some(id) = value.as_str() else { continue };
                    if sets.iter().any(|s| s.id == id) && !ids.iter().any(|x| x == id) {
                        ids.push(id.to_string());
                    }
                }
                ids
            })
            .unwrap_or_default();
        if sets.is_empty() {
            let legacy = match object.get("classes").and_then(Value::as_array) {
                Some(_) => parse_categories(object.get("classes")),
                None => default_categories(),
            };
            sets.push(SetData {
                id: "default".into(),
                categories: legacy,
                tombstones: Vec::new(),
            });
            active_ids = vec!["default".into()];
        } else if active_ids.is_empty() {
            active_ids = vec![sets[0].id.clone()];
        }

        let ordered: Vec<&SetData> = active_ids
            .iter()
            .filter_map(|id| sets.iter().find(|s| &s.id == id))
            .collect();
        let hidden: HashSet<&str> = ordered
            .first()
            .map(|set| set.tombstones.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let mut seen: HashSet<String> = HashSet::new();
        let mut merged: Vec<&RawCategory> = Vec::new();
        for (index, set) in ordered.iter().enumerate() {
            for raw in &set.categories {
                let key = name_key(&raw.name);
                if seen.contains(&key) || (index > 0 && hidden.contains(key.as_str())) {
                    continue;
                }
                seen.insert(key);
                merged.push(raw);
            }
        }
        let candidates: Vec<Candidate> = merged
            .into_iter()
            .map(|raw| build_candidate(flatten_name(&raw.name), raw))
            .collect();

        let mut own_colors: HashMap<String, String> = HashMap::new();
        let mut own_scores: HashMap<String, f64> = HashMap::new();
        for candidate in &candidates {
            if let Some(color) = &candidate.own_color {
                own_colors
                    .entry(name_key(&candidate.name))
                    .or_insert_with(|| color.clone());
            }
            if let Some(score) = candidate.own_score {
                own_scores
                    .entry(name_key(&candidate.name))
                    .or_insert(score);
            }
        }

        let mut fallback: Option<Category> = None;
        let mut list = Vec::with_capacity(candidates.len());
        for candidate in candidates {
            let color = inherited_color(&candidate.name, &own_colors)
                .unwrap_or_else(|| "#8a8a8a".into());
            let score = inherited_score(&candidate.name, &own_scores).unwrap_or(0.0);
            let id = candidate.name.join(">");
            let is_uncategorized = candidate.name.len() == 1
                && candidate.name[0].eq_ignore_ascii_case("uncategorized");
            if is_uncategorized {
                fallback = Some(Category {
                    id,
                    label: "Uncategorized".into(),
                    color,
                    score,
                    ignore: false,
                    regex: None,
                    matches_app: false,
                    matches_title: false,
                    rank: 0,
                });
                continue;
            }
            list.push(Category {
                label: id.clone(),
                id,
                color,
                score,
                ignore: candidate.ignore,
                regex: candidate.regex,
                matches_app: candidate.matches_app,
                matches_title: candidate.matches_title,
                rank: candidate.rank,
            });
        }

        Ok(Self {
            list,
            fallback: fallback.unwrap_or_else(Category::fallback),
        })
    }

    /// Official ActivityWatch matching: highest explicit integer priority (or
    /// weight) wins, otherwise the deepest category name; ties keep order.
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
        (&self.fallback.id, &self.fallback.label, &self.fallback.color)
    }

    pub fn views(&self) -> Vec<CategoryView> {
        self.list
            .iter()
            .map(|c| CategoryView {
                id: c.id.clone(),
                label: c.label.clone(),
                color: c.color.clone(),
                score: c.score,
                ignore: c.ignore,
            })
            .collect()
    }

    pub fn score(&self, idx: usize) -> f64 {
        self.list.get(idx).unwrap_or(&self.fallback).score
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn legacy_settings(classes: Value) -> Value {
        json!({ "classes": classes })
    }

    fn test_categories() -> Categories {
        Categories::from_settings(&legacy_settings(json!([
            {
                "name": ["dev"],
                "rule": {"type": "regex", "regex": "^(code)$|github", "ignore_case": true},
                "data": {"color": "#7aa2f7"}
            },
            {
                "name": ["web"],
                "rule": {"type": "regex", "regex": "^firefox$", "select_keys": ["app"]},
                "data": {"color": "#7dcfff"}
            },
            {
                "name": ["ignored"],
                "rule": {"type": "regex", "regex": "^lock$"},
                "data": {"color": "#565f89", "ignore": true}
            },
            {
                "name": ["Uncategorized"],
                "rule": {"type": "none"},
                "data": {"color": "#999999"}
            }
        ])))
        .unwrap()
    }

    #[test]
    fn legacy_classes_classify_like_before() {
        let c = test_categories();
        let i = c.classify("firefox", "GitHub - Pull requests");
        assert_eq!(c.info(i).0, "dev");
        let i = c.classify("firefox", "News");
        assert_eq!(c.info(i).0, "web");
        let i = c.classify("code", "main.rs");
        assert_eq!(c.info(i).0, "dev");
        let i = c.classify("unknown", "nothing");
        let (id, label, color, ignore) = c.info(i);
        assert_eq!(id, "Uncategorized");
        assert_eq!(label, "Uncategorized");
        assert_eq!(color, "#999999");
        assert!(!ignore);
    }

    #[test]
    fn category_score_is_inherited_and_can_be_overridden() {
        let settings = json!({
            "category_sets": [{
                "id": "main",
                "categories": [
                    {
                        "name": ["Dev"],
                        "rule": {"type": "none"},
                        "data": {"color": "#7aa2f7", "score": 8}
                    },
                    {
                        "name": ["Dev", "Code"],
                        "rule": {"type": "regex", "regex": "^code$", "select_keys": ["app"]}
                    },
                    {
                        "name": ["Dev", "Game"],
                        "rule": {"type": "regex", "regex": "^game$", "select_keys": ["app"]},
                        "data": {"score": "-2"}
                    }
                ]
            }],
            "active_set_ids": ["main"]
        });
        let c = Categories::from_settings(&settings).unwrap();
        let i = c.classify("code", "");
        assert_eq!(c.info(i).0, "Dev>Code");
        assert_eq!(c.score(i), 8.0);
        let i = c.classify("game", "");
        assert_eq!(c.score(i), -2.0);
        let i = c.classify("other", "");
        assert_eq!(c.score(i), 0.0);
    }

    #[test]
    fn select_keys_and_ignored_extension_are_honoured() {
        let c = test_categories();
        let i = c.classify("unknown", "firefox");
        assert_eq!(c.info(i).0, "Uncategorized");
        let i = c.classify("lock", "");
        assert!(c.info(i).3);
    }

    #[test]
    fn category_sets_merge_with_priority_tombstones_and_inherited_colors() {
        let hidden_key = name_key(&["Hidden".into()]);
        let settings = json!({
            "category_sets": [
                {
                    "id": "mine",
                    "categories": [
                        {
                            "name": ["Work"],
                            "rule": {"type": "regex", "regex": "docs", "priority": 10},
                            "data": {"color": "#4ADE80"}
                        },
                        {
                            "name": ["Work", "Code"],
                            "rule": {"type": "regex", "regex": "code", "priority": 20}
                        }
                    ],
                    "tombstones": [hidden_key]
                },
                {
                    "id": "shared",
                    "categories": [
                        {
                            "name": ["Work"],
                            "rule": {"type": "regex", "regex": "shared", "priority": 99},
                            "data": {"color": "#FF0000"}
                        },
                        {
                            "name": ["Hidden"],
                            "rule": {"type": "regex", "regex": "docs", "priority": 100}
                        },
                        {
                            "name": ["Other"],
                            "rule": {"type": "regex", "regex": "docs", "priority": 15},
                            "data": {"color": "#123456"}
                        }
                    ]
                }
            ],
            "active_set_ids": ["mine", "shared"]
        });
        let c = Categories::from_settings(&settings).unwrap();
        // Primary "Work" shadows shared "Work"; shared "Other" wins by priority
        // over primary "Work"; hidden shared category is skipped.
        let i = c.classify("unknown", "docs");
        assert_eq!(c.info(i).0, "Other");
        let i = c.classify("unknown", "code");
        let (id, _, color, _) = c.info(i);
        assert_eq!(id, "Work>Code");
        assert_eq!(color, "#4ADE80");
        let i = c.classify("unknown", "shared");
        assert_eq!(c.info(i).0, "Uncategorized");
    }

    #[test]
    fn missing_settings_use_activitywatch_defaults() {
        let c = Categories::from_settings(&json!({})).unwrap();
        let i = c.classify("firefox", "GitHub");
        let (id, _, color, _) = c.info(i);
        assert_eq!(id, "Work>Programming");
        assert_eq!(color, "#4ADE80");
        let i = c.classify("spotify", "");
        assert_eq!(c.info(i).0, "Media>Music");
        // Three-level ActivityWatch defaults collapse to two levels.
        let i = c.classify("activitywatch", "");
        assert_eq!(c.info(i).0, "Work>Programming / ActivityWatch");
    }

    #[test]
    fn empty_classes_stay_empty_and_invalid_regex_is_skipped() {
        let c = Categories::from_settings(&legacy_settings(json!([]))).unwrap();
        let i = c.classify("anything", "anything");
        assert_eq!(c.info(i).0, "Uncategorized");

        let c = Categories::from_settings(&legacy_settings(json!([
            {"name": ["Bad"], "rule": {"type": "regex", "regex": "("}}
        ])))
        .unwrap();
        let i = c.classify("anything", "anything");
        assert_eq!(c.info(i).0, "Uncategorized");
    }
}
