//! Global presence mask built from the AFK watcher bucket.
//!
//! AFK is not a selectable source: every source adapter must normalize its
//! events and then pass them through this mask before aggregating time or
//! counts. That keeps focused time, music, input metrics and future sources
//! on the same presence rule.

use crate::aw::Event;

pub fn afk_status(ev: &Event) -> Option<bool> {
    match ev.data.get("status").and_then(|v| v.as_str()) {
        Some("afk") => Some(true),
        Some("not-afk") => Some(false),
        _ => None,
    }
}

#[derive(Debug, Clone, Default)]
pub struct AfkMask {
    /// Merged, sorted AFK intervals in epoch milliseconds.
    blocks: Vec<(i64, i64)>,
}

impl AfkMask {
    /// Collect every `afkstatus: afk` interval from the AFK bucket.
    pub fn from_events(events: &[Event]) -> Self {
        let mut blocks = Vec::new();
        for ev in events {
            if afk_status(ev) != Some(true) {
                continue;
            }
            let start = ev.timestamp.timestamp_millis();
            let dur_ms = (ev.duration * 1000.0).round().max(0.0) as i64;
            let end = start.saturating_add(dur_ms);
            if end > start {
                blocks.push((start, end));
            }
        }
        Self::from_blocks(blocks)
    }

    pub fn from_blocks(mut blocks: Vec<(i64, i64)>) -> Self {
        blocks.retain(|(s, e)| e > s);
        blocks.sort_by_key(|b| b.0);
        let mut merged: Vec<(i64, i64)> = Vec::new();
        for (s, e) in blocks {
            match merged.last_mut() {
                Some(last) if s <= last.1 => last.1 = last.1.max(e),
                _ => merged.push((s, e)),
            }
        }
        Self { blocks: merged }
    }

    pub fn blocks(&self) -> &[(i64, i64)] {
        &self.blocks
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// True when `ts_ms` falls inside an AFK interval.
    pub fn is_afk_at(&self, ts_ms: i64) -> bool {
        let idx = self.blocks.partition_point(|&(s, _)| s <= ts_ms);
        idx > 0 && ts_ms < self.blocks[idx - 1].1
    }

    /// Active (non-AFK) sub-intervals of `[start_ms, end_ms)`.
    pub fn active_segments(&self, start_ms: i64, end_ms: i64) -> Vec<(i64, i64)> {
        if end_ms <= start_ms {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut cursor = start_ms;
        for &(bs, be) in &self.blocks {
            if be <= cursor {
                continue;
            }
            if bs >= end_ms {
                break;
            }
            if bs > cursor {
                out.push((cursor, bs.min(end_ms)));
            }
            cursor = cursor.max(be);
            if cursor >= end_ms {
                break;
            }
        }
        if cursor < end_ms {
            out.push((cursor, end_ms));
        }
        out
    }

    /// Milliseconds of AFK inside `[start_ms, end_ms)`.
    pub fn afk_ms(&self, start_ms: i64, end_ms: i64) -> i64 {
        if end_ms <= start_ms {
            return 0;
        }
        let mut total = 0i64;
        for &(bs, be) in &self.blocks {
            if be <= start_ms {
                continue;
            }
            if bs >= end_ms {
                break;
            }
            let s = bs.max(start_ms);
            let e = be.min(end_ms);
            if e > s {
                total += e - s;
            }
        }
        total
    }

    pub fn active_ms(&self, start_ms: i64, end_ms: i64) -> i64 {
        (end_ms - start_ms).max(0) - self.afk_ms(start_ms, end_ms)
    }

    pub fn active_fraction(&self, start_ms: i64, end_ms: i64) -> f64 {
        if end_ms <= start_ms {
            return 0.0;
        }
        (self.active_ms(start_ms, end_ms) as f64 / (end_ms - start_ms) as f64).clamp(0.0, 1.0)
    }

    /// Mask an interval event's duration (milliseconds).
    pub fn mask_interval(&self, start_ms: i64, end_ms: i64) -> Vec<(i64, i64)> {
        self.active_segments(start_ms, end_ms)
    }

    /// Mask a count measured over `[start_ms, end_ms)` by its active fraction.
    /// Instantaneous counts are kept only when they happen while active.
    pub fn mask_count(&self, start_ms: i64, end_ms: i64, count: f64) -> f64 {
        if count == 0.0 {
            return 0.0;
        }
        if end_ms <= start_ms {
            return if self.is_afk_at(start_ms) { 0.0 } else { count };
        }
        count * self.active_fraction(start_ms, end_ms)
    }

    pub fn mask_instant_count(&self, ts_ms: i64, count: f64) -> f64 {
        if self.is_afk_at(ts_ms) {
            0.0
        } else {
            count
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use serde_json::json;

    fn event(start_ms: i64, dur_secs: f64, status: &str) -> Event {
        Event {
            id: None,
            timestamp: Utc.timestamp_millis_opt(start_ms).unwrap(),
            duration: dur_secs,
            data: json!({"status": status}).as_object().unwrap().clone(),
        }
    }

    #[test]
    fn extracts_and_merges_afk_blocks() {
        let mask = AfkMask::from_events(&[
            event(1_000, 10.0, "afk"),
            event(5_000, 5.0, "afk"), // overlaps the first block
            event(20_000, 10.0, "not-afk"),
            event(30_000, 2.0, "afk"),
        ]);
        assert_eq!(mask.blocks(), &[(1_000, 11_000), (30_000, 32_000)]);
        assert!(mask.is_afk_at(5_000));
        assert!(!mask.is_afk_at(11_000));
        assert!(!mask.is_afk_at(25_000));
        assert!(mask.is_afk_at(31_999));
    }

    #[test]
    fn active_segments_subtract_afk_blocks() {
        let mask = AfkMask::from_blocks(vec![(4_000, 6_000), (8_000, 10_000)]);
        assert_eq!(
            mask.active_segments(0, 12_000),
            vec![(0, 4_000), (6_000, 8_000), (10_000, 12_000)]
        );
        assert_eq!(mask.afk_ms(0, 12_000), 4_000);
        assert_eq!(mask.active_ms(0, 12_000), 8_000);
        assert_eq!(mask.active_fraction(0, 12_000), 8_000.0 / 12_000.0);
    }

    #[test]
    fn masks_counts_and_instant_events() {
        let mask = AfkMask::from_blocks(vec![(2_000, 6_000)]);
        // Half of this event happened while AFK.
        assert_eq!(mask.mask_count(0, 8_000, 100.0), 50.0);
        // Fully inside AFK.
        assert_eq!(mask.mask_count(3_000, 5_000, 100.0), 0.0);
        // Instantaneous event inside/outside AFK.
        assert_eq!(mask.mask_instant_count(3_000, 7.0), 0.0);
        assert_eq!(mask.mask_instant_count(1_000, 7.0), 7.0);
        // No AFK means nothing is changed.
        let empty = AfkMask::default();
        assert_eq!(empty.mask_count(0, 10_000, 42.0), 42.0);
        assert_eq!(empty.mask_instant_count(5_000, 42.0), 42.0);
    }
}
