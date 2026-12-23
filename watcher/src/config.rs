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

#[derive(Debug, Default, Deserialize)]
struct RawConfig {
    #[serde(default)]
    general: General,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub general: General,
    /// Filled from ActivityWatch settings by `focustime report`.
    pub categories: Categories,
    pub loaded_from: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            general: General::default(),
            categories: Categories::empty(),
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
        Ok(Config {
            general: normalize_general(raw.general),
            categories: Categories::empty(),
            loaded_from,
        })
    }

    #[cfg(test)]
    fn from_toml(text: &str, path: &Path) -> Result<Self, String> {
        let raw = parse_raw(text, path)?;
        Ok(Config {
            general: normalize_general(raw.general),
            categories: Categories::empty(),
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
    fn zero_idle_falls_back_to_default_afk_threshold() {
        let c = Config::from_toml("[general]\nidle_seconds = 0\n", Path::new("test.toml")).unwrap();
        assert_eq!(c.general.idle_seconds, 180);
    }

    #[test]
    fn missing_config_uses_defaults() {
        let c = Config::load(Path::new("/nonexistent/focustime/config.toml")).unwrap();
        assert_eq!(c.general.poll_seconds, 1.0);
        assert_eq!(c.general.server, "http://127.0.0.1:5600");
        assert!(c.loaded_from.is_none());
    }
}
