use crate::http;
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    pub timestamp: DateTime<Utc>,
    pub duration: f64,
    #[serde(default)]
    pub data: Map<String, Value>,
}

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

    pub fn base(&self) -> &str {
        &self.base
    }

    fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<&str>,
    ) -> Result<http::Response, http::HttpError> {
        http::request(&self.base, method, path, body)
    }

    pub fn list_buckets(&self) -> Result<HashMap<String, Value>, String> {
        let res = self
            .request("GET", "/api/0/buckets/", None)
            .map_err(|e| e.to_string())?;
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
        let res = self.request("GET", &path, None).map_err(|e| e.to_string())?;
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
        let res = self
            .request("GET", "/api/0/settings", None)
            .map_err(|e| e.to_string())?;
        if !(200..300).contains(&res.status) {
            return Err(format!("GET /api/0/settings -> HTTP {}", res.status));
        }
        serde_json::from_str(&res.body)
            .map_err(|e| format!("invalid settings response: {e}"))
    }

    pub fn post_setting(&self, key: &str, value: &Value) -> Result<(), String> {
        let path = format!("/api/0/settings/{}", encode(key));
        let body = serde_json::to_string(value).map_err(|e| e.to_string())?;
        let res = self
            .request("POST", &path, Some(&body))
            .map_err(|e| e.to_string())?;
        if (200..300).contains(&res.status) {
            Ok(())
        } else {
            let snippet: String = res.body.chars().take(160).collect();
            Err(format!(
                "POST settings/{key} -> HTTP {}: {}",
                res.status,
                snippet.trim()
            ))
        }
    }

    pub fn ensure_bucket(
        &self,
        id: &str,
        kind: &str,
        client: &str,
        hostname: &str,
    ) -> Result<(), String> {
        let path = format!("/api/0/buckets/{}", encode(id));
        let res = self.request("GET", &path, None).map_err(|e| e.to_string())?;
        if res.status == 200 {
            return Ok(());
        }
        if res.status != 404 {
            return Err(format!("GET bucket {id} -> HTTP {}", res.status));
        }
        let body = serde_json::json!({
            "id": id,
            "type": kind,
            "client": client,
            "hostname": hostname,
            "data": {},
        })
        .to_string();
        let res = self
            .request("POST", &path, Some(&body))
            .map_err(|e| e.to_string())?;
        if (200..300).contains(&res.status) || res.status == 409 {
            Ok(())
        } else {
            let snippet: String = res.body.chars().take(160).collect();
            Err(format!(
                "create bucket {id} -> HTTP {}: {}",
                res.status,
                snippet.trim()
            ))
        }
    }

    pub fn heartbeat(
        &self,
        bucket: &str,
        event: &Event,
        pulsetime: f64,
    ) -> Result<(), String> {
        let path = format!(
            "/api/0/buckets/{}/heartbeat?pulsetime={}",
            encode(bucket),
            pulsetime
        );
        let body = serde_json::to_string(event).map_err(|e| e.to_string())?;
        let res = self
            .request("POST", &path, Some(&body))
            .map_err(|e| e.to_string())?;
        if (200..300).contains(&res.status) {
            Ok(())
        } else {
            let snippet: String = res.body.chars().take(160).collect();
            Err(format!(
                "heartbeat {bucket} -> HTTP {}: {}",
                res.status,
                snippet.trim()
            ))
        }
    }
}

fn make_event(data: Map<String, Value>, now: DateTime<Utc>) -> Event {
    Event {
        id: None,
        timestamp: now,
        duration: 0.0,
        data,
    }
}

/// Streams heartbeats into one ActivityWatch bucket.
///
/// The server merges consecutive heartbeats with the same data when the gap
/// is within `pulsetime`. On a change we close the previous event at the
/// transition time and open the next one at that same time, so switching apps
/// stays accurate even though heartbeats are infrequent.
pub struct AwBucket {
    id: String,
    kind: &'static str,
    client: &'static str,
    hostname: String,
    pulsetime: f64,
    interval: Duration,
    sent: Option<Map<String, Value>>,
    ready: bool,
    last_send: Option<Instant>,
    retry_at: Option<Instant>,
    last_log: Option<Instant>,
}

impl AwBucket {
    pub fn new(
        id: String,
        kind: &'static str,
        client: &'static str,
        hostname: String,
        heartbeat_secs: f64,
    ) -> Self {
        let hb = heartbeat_secs.max(1.0);
        Self {
            id,
            kind,
            client,
            hostname,
            pulsetime: (hb * 3.0).max(5.0),
            interval: Duration::from_secs_f64(hb),
            sent: None,
            ready: false,
            last_send: None,
            retry_at: None,
            last_log: None,
        }
    }

    pub fn update(&mut self, aw: &AwClient, data: Option<Map<String, Value>>, now: DateTime<Utc>) {
        if !self.ready {
            if let Some(t) = self.retry_at {
                if Instant::now() < t {
                    return;
                }
            }
            match aw.ensure_bucket(&self.id, self.kind, self.client, &self.hostname) {
                Ok(()) => {
                    self.ready = true;
                    self.retry_at = None;
                }
                Err(e) => {
                    self.fail(&e);
                    return;
                }
            }
        }

        let same = match (&self.sent, &data) {
            (Some(sent), Some(new)) => sent == new,
            _ => false,
        };
        if same {
            let due = self.last_send.map_or(true, |t| t.elapsed() >= self.interval);
            if !due {
                return;
            }
            let event = make_event(data.unwrap_or_default(), now);
            match aw.heartbeat(&self.id, &event, self.pulsetime) {
                Ok(()) => self.last_send = Some(Instant::now()),
                Err(e) => self.fail(&e),
            }
            return;
        }

        match (&self.sent, data) {
            (None, None) => {}
            (Some(old), None) => {
                let event = make_event(old.clone(), now);
                match aw.heartbeat(&self.id, &event, self.pulsetime) {
                    Ok(()) => {
                        self.sent = None;
                        self.last_send = Some(Instant::now());
                    }
                    Err(e) => self.fail(&e),
                }
            }
            (None, Some(new)) => {
                let event = make_event(new.clone(), now);
                match aw.heartbeat(&self.id, &event, self.pulsetime) {
                    Ok(()) => {
                        self.sent = Some(new);
                        self.last_send = Some(Instant::now());
                    }
                    Err(e) => self.fail(&e),
                }
            }
            (Some(old), Some(new)) => {
                let close = make_event(old.clone(), now);
                if let Err(e) = aw.heartbeat(&self.id, &close, self.pulsetime) {
                    self.fail(&e);
                    return;
                }
                let open = make_event(new.clone(), now);
                match aw.heartbeat(&self.id, &open, self.pulsetime) {
                    Ok(()) => {
                        self.sent = Some(new);
                        self.last_send = Some(Instant::now());
                    }
                    Err(e) => {
                        self.sent = None;
                        self.fail(&e);
                    }
                }
            }
        }
    }

    /// Extends the current event to `now` and forgets it. Used on shutdown.
    pub fn close(&mut self, aw: &AwClient, now: DateTime<Utc>) {
        if !self.ready {
            return;
        }
        if let Some(old) = self.sent.clone() {
            let event = make_event(old, now);
            if aw.heartbeat(&self.id, &event, self.pulsetime).is_ok() {
                self.sent = None;
            }
        }
    }

    fn fail(&mut self, err: &str) {
        self.ready = false;
        self.retry_at = Some(Instant::now() + Duration::from_secs(2));
        let now = Instant::now();
        let should_log = self
            .last_log
            .map_or(true, |t| now.duration_since(t) >= Duration::from_secs(30));
        if should_log {
            eprintln!("[bitacora] {}: {}", self.id, err);
            self.last_log = Some(now);
        }
    }
}
