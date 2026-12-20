use serde_json::Value;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub app: String,
    pub title: String,
}

pub struct Hyprland {
    socket_dir: PathBuf,
}

fn has_socket(dir: &Path) -> bool {
    dir.join(".socket.sock").exists()
}

fn scan(base: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(base).ok()?;
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !has_socket(&path) {
            continue;
        }
        let ts = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        if best.as_ref().map_or(true, |(b, _)| ts > *b) {
            best = Some((ts, path));
        }
    }
    best.map(|(_, p)| p)
}

impl Hyprland {
    /// Finds the Hyprland IPC directory from the environment, or by scanning
    /// the runtime directory. This lets the systemd user service work without
    /// importing compositor variables.
    pub fn discover() -> Option<Self> {
        let runtime = std::env::var("XDG_RUNTIME_DIR")
            .ok()
            .filter(|s| !s.is_empty());
        if let Ok(sig) = std::env::var("HYPRLAND_INSTANCE_SIGNATURE") {
            if !sig.trim().is_empty() {
                let mut candidates = Vec::new();
                if let Some(rt) = &runtime {
                    candidates.push(PathBuf::from(rt).join("hypr").join(&sig));
                }
                candidates.push(PathBuf::from("/tmp/hypr").join(&sig));
                for dir in candidates {
                    if has_socket(&dir) {
                        return Some(Self { socket_dir: dir });
                    }
                }
            }
        }
        let mut bases = Vec::new();
        if let Some(rt) = &runtime {
            bases.push(PathBuf::from(rt).join("hypr"));
        }
        bases.push(PathBuf::from("/tmp/hypr"));
        for base in bases {
            if let Some(dir) = scan(&base) {
                return Some(Self { socket_dir: dir });
            }
        }
        None
    }

    fn request(&self, command: &str) -> Result<String, String> {
        let path = self.socket_dir.join(".socket.sock");
        let mut stream = UnixStream::connect(&path)
            .map_err(|e| format!("connect {}: {e}", path.display()))?;
        stream
            .set_read_timeout(Some(Duration::from_millis(700)))
            .ok();
        stream
            .set_write_timeout(Some(Duration::from_millis(300)))
            .ok();
        stream
            .write_all(command.as_bytes())
            .map_err(|e| format!("write Hyprland IPC: {e}"))?;
        let mut out = Vec::new();
        stream
            .read_to_end(&mut out)
            .map_err(|e| format!("read Hyprland IPC: {e}"))?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    pub fn active_window(&self) -> Result<Option<Window>, String> {
        let raw = self.request("j/activewindow")?;
        if raw.trim().is_empty() {
            return Ok(None);
        }
        let value: Value =
            serde_json::from_str(&raw).map_err(|e| format!("invalid activewindow JSON: {e}"))?;
        if !value.is_object() {
            return Ok(None);
        }
        let text = |key: &str| -> String {
            value
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let class = text("class");
        let initial = text("initialClass");
        let app = if !class.trim().is_empty() {
            class
        } else {
            initial
        };
        let title: String = text("title").chars().take(512).collect();
        if app.trim().is_empty() {
            return Ok(None);
        }
        Ok(Some(Window { app, title }))
    }
}
