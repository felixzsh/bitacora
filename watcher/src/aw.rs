use crate::http;
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    pub timestamp: DateTime<Utc>,
    pub duration: f64,
    #[serde(default)]
    pub data: Map<String, Value>,
}

/// Read-only ActivityWatch REST client, kept for `focustime migrate`.
#[derive(Clone)]
pub struct AwClient {
    base: String,
}

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

impl AwClient {
    pub fn new(server: &str) -> Self {
        let mut base = server.trim().trim_end_matches('/').to_string();
        if !base.starts_with("http://") && !base.starts_with("https://") {
            base = format!("http://{base}");
        }
        Self { base }
    }

    fn request(&self, path: &str) -> Result<http::Response, http::HttpError> {
        http::request(&self.base, "GET", path, None)
    }

    pub fn list_buckets(&self) -> Result<HashMap<String, Value>, String> {
        let res = self.request("/api/0/buckets/").map_err(|e| e.to_string())?;
        if !(200..300).contains(&res.status) {
            return Err(format!("GET /api/0/buckets/ -> HTTP {}", res.status));
        }
        serde_json::from_str(&res.body).map_err(|e| format!("invalid bucket list: {e}"))
    }

    pub fn get_events(
        &self,
        bucket: &str,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    ) -> Result<Vec<Event>, String> {
        let start = encode(&start.to_rfc3339_opts(SecondsFormat::Secs, true));
        let end = encode(&end.to_rfc3339_opts(SecondsFormat::Secs, true));
        let path = format!(
            "/api/0/buckets/{}/events?start={start}&end={end}&limit=-1",
            encode(bucket)
        );
        let res = self.request(&path).map_err(|e| e.to_string())?;
        if res.status == 404 {
            return Ok(Vec::new());
        }
        if !(200..300).contains(&res.status) {
            return Err(format!("GET events for {bucket} -> HTTP {}", res.status));
        }
        serde_json::from_str(&res.body)
            .map_err(|e| format!("invalid events for {bucket}: {e}"))
    }

    pub fn get_settings(&self) -> Result<Value, String> {
        let res = self.request("/api/0/settings").map_err(|e| e.to_string())?;
        if !(200..300).contains(&res.status) {
            return Err(format!("GET /api/0/settings -> HTTP {}", res.status));
        }
        serde_json::from_str(&res.body)
            .map_err(|e| format!("invalid settings response: {e}"))
    }
}
