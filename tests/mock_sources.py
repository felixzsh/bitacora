#!/usr/bin/env python3
"""Mock source pipeline for Bitacora UI prototypes.

Reads raw ActivityWatch-style buckets from fixtures/events.json, applies the
global AFK mask, and derives per-source stats, dynamic top dimensions and
charts. Source definitions (unit, labels, category rules) live in
fixtures/sources.json.
"""
import calendar
import json
import re
from datetime import date, datetime, timedelta
from hashlib import sha256
from pathlib import Path

EVENTS = Path(__file__).resolve().parent / "fixtures" / "events.json"
DEFAULT_CATEGORY = ("Sin categoría", "#8a8a8a")


def hrand(key, salt=""):
    digest = sha256(f"{key}:{salt}".encode("utf-8")).digest()
    return int.from_bytes(digest[:8], "big")


def parse_ms(value):
    return int(datetime.fromisoformat(value).timestamp() * 1000)


def merge_blocks(blocks):
    out = []
    for s, e in sorted(blocks):
        if e <= s:
            continue
        if out and s <= out[-1][1]:
            out[-1] = (out[-1][0], max(out[-1][1], e))
        else:
            out.append((s, e))
    return out


def afk_blocks(bucket):
    blocks = []
    for ev in bucket.get("events", []):
        data = ev.get("data") or {}
        if data.get("status") != "afk":
            continue
        start = parse_ms(ev["timestamp"])
        dur_ms = int(round(float(ev.get("duration", 0.0)) * 1000.0))
        end = start + dur_ms
        if end > start:
            blocks.append((start, end))
    return merge_blocks(blocks)


def active_segments(start_ms, end_ms, blocks):
    if end_ms <= start_ms:
        return []
    out = []
    cursor = start_ms
    for bs, be in blocks:
        if be <= cursor:
            continue
        if bs >= end_ms:
            break
        if bs > cursor:
            out.append((cursor, min(bs, end_ms)))
        cursor = max(cursor, be)
        if cursor >= end_ms:
            break
    if cursor < end_ms:
        out.append((cursor, end_ms))
    return out


def active_fraction(start_ms, end_ms, blocks):
    if end_ms <= start_ms:
        return 0.0
    active = sum(e - s for s, e in active_segments(start_ms, end_ms, blocks))
    return max(0.0, min(1.0, active / float(end_ms - start_ms)))


def is_afk_at(ts_ms, blocks):
    return any(s <= ts_ms < e for s, e in blocks)


def parse_events(bucket):
    out = []
    for ev in bucket.get("events", []):
        start = parse_ms(ev["timestamp"])
        dur_ms = int(round(float(ev.get("duration", 0.0)) * 1000.0))
        out.append({
            "start": start,
            "end": start + max(0, dur_ms),
            "data": ev.get("data") or {},
        })
    return out


def source_number(unit, value):
    if unit == "count":
        return int(round(float(value)))
    return round(float(value), 2)


def format_duration(seconds):
    s = max(0, int(round(float(seconds))))
    if s < 60:
        return f"{s}s"
    h, rem = divmod(s, 3600)
    m = rem // 60
    if h > 0:
        return f"{h}h {m}m" if m else f"{h}h"
    return f"{m}m"


def format_value(unit, value):
    if unit == "count":
        return str(int(round(float(value))))
    return format_duration(value)


def field_schema(events, meta):
    labels = meta.get("field_labels") or {}
    order = []
    kinds = {}
    values = {}
    for ev in events:
        for key, value in ev["data"].items():
            if key not in kinds:
                order.append(key)
                kinds[key] = None
                values[key] = []
            if isinstance(value, bool):
                kind = "bool"
            elif isinstance(value, (int, float)):
                kind = "number"
            else:
                kind = "text"
            current = kinds[key]
            if current is None:
                kinds[key] = kind
            elif current != kind:
                if "text" in (current, kind) or "bool" in (current, kind):
                    kinds[key] = "text"
                else:
                    kinds[key] = "number"
            values[key].append(value)
    dimensions = []
    metrics = []
    for key in order:
        label = labels.get(key, key)
        if kinds[key] == "number":
            avg_mode = any(
                isinstance(v, float) and not float(v).is_integer()
                for v in values[key]
            )
            metrics.append({
                "key": key,
                "label": label,
                "mode": "avg" if avg_mode else "sum",
            })
        else:
            dimensions.append({
                "key": key,
                "label": label,
                "kind": kinds[key],
            })
    return dimensions, metrics


def display_field_value(value):
    if isinstance(value, bool):
        return "Sí" if value else "No"
    return str(value)


def classify(data, rules):
    for rule in rules or []:
        field = rule.get("field")
        value = data.get(field)
        if value is None:
            continue
        if re.search(rule.get("regex", ""), str(value), re.IGNORECASE):
            return (
                rule.get("category", DEFAULT_CATEGORY[0]),
                rule.get("color", DEFAULT_CATEGORY[1]),
            )
    return DEFAULT_CATEGORY


def add_hours(hours, start_ms, end_ms, seconds):
    total_ms = int(round(seconds * 1000.0))
    if total_ms <= 0 or end_ms <= start_ms:
        return
    # Spread proportionally across the active segments.
    span = end_ms - start_ms
    cur = start_ms
    while cur < end_ms:
        dt = datetime.fromtimestamp(cur / 1000.0)
        hour = dt.hour
        next_hour = dt.replace(minute=0, second=0, microsecond=0) + timedelta(hours=1)
        boundary = int(next_hour.timestamp() * 1000)
        seg_end = min(end_ms, boundary)
        if seg_end <= cur:
            seg_end = min(end_ms, cur + 1)
        portion = seconds * (seg_end - cur) / float(span)
        hours[hour] += portion
        cur = seg_end


def compute_stats(meta, events, dimensions, metrics_meta, afk, start_ms, end_ms):
    unit = meta.get("unit", "duration")
    rules = meta.get("category_rules") or []
    total = 0.0
    cat_acc = {}
    hours = [0.0] * 24
    segments = []
    tops = {d["key"]: {} for d in dimensions}
    metric_acc = {
        m["key"]: {
            "sum": 0.0,
            "weight": 0.0,
            "weighted": 0.0,
            "max": 0.0,
            "count": 0,
        }
        for m in metrics_meta
    }
    if end_ms <= start_ms:
        return empty_stats(meta, dimensions, metrics_meta)

    for ev in events:
        s = max(ev["start"], start_ms)
        e = min(ev["end"], end_ms)
        if e <= s:
            continue
        full_ms = max(1, ev["end"] - ev["start"])
        if unit == "count":
            if full_ms <= 0:
                continue
            frac = active_fraction(s, e, afk)
            if (ev["end"] - ev["start"]) > 0:
                # Scale counts relative to the whole event when partially masked.
                active_abs = sum(
                    pe - ps for ps, pe in active_segments(s, e, afk)
                )
                frac = active_abs / float(full_ms)
            if frac <= 0:
                continue
            raw = sum(
                float(v) for v in ev["data"].values()
                if isinstance(v, (int, float)) and not isinstance(v, bool)
            )
            value = raw * frac
            if value <= 0:
                continue
            cat, color = classify(ev["data"], rules) if rules else (None, None)
            total += value
            if cat is not None:
                acc = cat_acc.setdefault(cat, {"value": 0.0, "color": color})
                acc["value"] += value
            hour = datetime.fromtimestamp(s / 1000.0).hour
            hours[hour] += value
            for dim in dimensions:
                raw_val = ev["data"].get(dim["key"])
                if raw_val is None:
                    continue
                label = display_field_value(raw_val)
                entry = tops[dim["key"]].setdefault(
                    label, {"value": 0.0, "by_category": {}}
                )
                entry["value"] += value
                if cat is not None:
                    entry["by_category"][cat] = (
                        entry["by_category"].get(cat, 0.0) + value
                    )
            for key, acc_m in metric_acc.items():
                raw_m = ev["data"].get(key)
                if not isinstance(raw_m, (int, float)) or isinstance(raw_m, bool):
                    continue
                scaled = float(raw_m) * frac
                acc_m["sum"] += scaled
                acc_m["weight"] += frac
                acc_m["weighted"] += float(raw_m) * frac
                acc_m["max"] = max(acc_m["max"], scaled)
                acc_m["count"] += 1
            continue

        active = active_segments(s, e, afk)
        active_ms = sum(pe - ps for ps, pe in active)
        if active_ms <= 0:
            continue
        value = active_ms / 1000.0
        frac = active_ms / float(full_ms)
        cat, color = classify(ev["data"], rules) if rules else (None, None)
        total += value
        if cat is not None:
            acc = cat_acc.setdefault(cat, {"value": 0.0, "color": color})
            acc["value"] += value
        for ps, pe in active:
            if cat is not None:
                segments.append({
                    "start_ms": ps,
                    "end_ms": pe,
                    "category": cat,
                })
            add_hours(hours, ps, pe, (pe - ps) / 1000.0)
        for dim in dimensions:
            raw_val = ev["data"].get(dim["key"])
            if raw_val is None:
                continue
            label = display_field_value(raw_val)
            entry = tops[dim["key"]].setdefault(
                label, {"value": 0.0, "by_category": {}}
            )
            entry["value"] += value
            if cat is not None:
                entry["by_category"][cat] = (
                    entry["by_category"].get(cat, 0.0) + value
                )
        for key, acc_m in metric_acc.items():
            raw_m = ev["data"].get(key)
            if not isinstance(raw_m, (int, float)) or isinstance(raw_m, bool):
                continue
            scaled = float(raw_m) * frac
            acc_m["sum"] += scaled
            acc_m["weight"] += frac
            acc_m["weighted"] += float(raw_m) * frac
            acc_m["max"] = max(acc_m["max"], scaled)
            acc_m["count"] += 1

    breakdown = []
    for cat, acc in cat_acc.items():
        if acc["value"] <= 0:
            continue
        breakdown.append({
            "id": cat,
            "label": cat,
            "color": acc["color"],
            "value": source_number(unit, acc["value"]),
        })
    breakdown.sort(key=lambda item: -item["value"])

    tops_out = {}
    for dim in dimensions:
        key = dim["key"]
        entries = []
        for label, acc in tops[key].items():
            if acc["value"] <= 0:
                continue
            by_cat = sorted(
                ((cat, val) for cat, val in acc["by_category"].items() if val > 0),
                key=lambda pair: -pair[1],
            )
            top_cat = by_cat[0][0] if by_cat else ""
            color = cat_acc.get(top_cat, {}).get("color", "#7aa2f7")
            entries.append({
                "label": label,
                "value": source_number(unit, acc["value"]),
                "color": color,
                "category": top_cat,
                "by_category": [
                    {"id": cat, "seconds": source_number(unit, val)}
                    for cat, val in by_cat
                ],
            })
        entries.sort(key=lambda item: (-item["value"], item["label"]))
        tops_out[key] = entries

    metrics_out = []
    for m in metrics_meta:
        acc = metric_acc[m["key"]]
        avg = acc["weighted"] / acc["weight"] if acc["weight"] > 0 else 0.0
        value = avg if m["mode"] == "avg" else acc["sum"]
        metrics_out.append({
            "key": m["key"],
            "label": m["label"],
            "mode": m["mode"],
            "value": round(value, 2) if m["mode"] == "avg" else source_number("count", value),
            "avg": round(avg, 2),
            "max": round(acc["max"], 2),
            "count": acc["count"],
        })

    peak_hour = None
    peak_val = 0.0
    for hour, val in enumerate(hours):
        if val > peak_val:
            peak_val = val
            peak_hour = hour

    segments.sort(key=lambda seg: (seg["start_ms"], seg["end_ms"]))
    total_out = source_number(unit, total)
    insights = []
    for dim in dimensions:
        entries = tops_out.get(dim["key"]) or []
        if not entries:
            continue
        top = entries[0]
        pct = round(top["value"] / total_out * 100) if total_out > 0 else 0
        insights.append({
            "title": dim["label"],
            "value": top["label"],
            "caption": f"{format_value(unit, top['value'])} · {pct}%",
        })
    for metric in metrics_out:
        insights.append({
            "title": metric["label"],
            "value": (
                f"{metric['value']:.1f}"
                if metric["mode"] == "avg"
                else format_value("count", metric["value"])
            ),
            "caption": "media" if metric["mode"] == "avg" else "total",
        })
    if peak_hour is not None:
        insights.append({
            "title": "Hora pico",
            "value": f"{peak_hour:02d}:00",
            "caption": format_value(unit, peak_val),
        })

    return {
        "total": total_out,
        "hours": [source_number(unit, v) for v in hours],
        "breakdown": breakdown,
        "tops": tops_out,
        "metrics": metrics_out,
        "segments": segments,
        "insights": insights,
        "peak_hour": peak_hour,
    }


def empty_stats(meta, dimensions, metrics_meta):
    unit = meta.get("unit", "duration")
    return {
        "total": 0 if unit == "count" else 0.0,
        "hours": [0] * 24 if unit == "count" else [0.0] * 24,
        "breakdown": [],
        "tops": {d["key"]: [] for d in dimensions},
        "metrics": [
            {"key": m["key"], "label": m["label"], "mode": m["mode"],
             "value": 0, "avg": 0.0, "max": 0.0, "count": 0}
            for m in metrics_meta
        ],
        "segments": [],
        "insights": [],
        "peak_hour": None,
    }


def source_day_hours(source, full_stats):
    return [float(v) for v in full_stats.get("hours", [])]


def source_day_values(source, unit, total, anchor_date, today, hours):
    if anchor_date > today:
        return [0.0] * 24
    if anchor_date == today and hours:
        return [float(v) for v in hours]
    key = f"{anchor_date.isoformat()}:{source.get('id')}"
    scale = 0.25 + (hrand(key, "scale") % 110) / 100.0
    day_total = float(total) * scale
    start = 7 + hrand(key, "start") % 4
    end = 18 + hrand(key, "end") % 5
    weights = []
    for h in range(24):
        if h < start or h > end:
            weights.append(0.0)
        else:
            weights.append(1.0 + hrand(key, f"h{h}") % 100)
    weight_sum = sum(weights)
    if weight_sum <= 0:
        return [0.0] * 24
    return [day_total * w / weight_sum for w in weights]


def source_week_values(source, unit, total, monday, today):
    total = float(total)
    current_monday = today - timedelta(days=today.weekday())
    values = []
    for i in range(7):
        d = monday + timedelta(days=i)
        key = f"{d.isoformat()}:{source.get('id')}"
        if monday == current_monday:
            if d > today:
                value = 0.0
            elif d == today:
                value = total
            else:
                value = total * (0.25 + (hrand(key, "w") % 110) / 100.0)
        elif monday > current_monday:
            value = 0.0
        else:
            r = hrand(key, "w")
            value = 0.0 if r % 6 == 0 else total * (
                0.25 + (r % 110) / 100.0)
        values.append(value)
    return values


def source_month_values(source, unit, total, first, today):
    days = calendar.monthrange(first.year, first.month)[1]
    total = float(total)
    values = []
    for day in range(1, days + 1):
        d = date(first.year, first.month, day)
        key = f"{d.isoformat()}:{source.get('id')}"
        r = hrand(key, "m")
        if (first.year, first.month) == (today.year, today.month):
            if d > today:
                value = 0.0
            elif d == today:
                value = total
            elif r % 7 == 0:
                value = 0.0
            else:
                value = total * (0.25 + (r % 110) / 100.0)
        elif (first.year, first.month) > (today.year, today.month):
            value = 0.0
        else:
            value = 0.0 if r % 6 == 0 else total * (
                0.25 + (r % 110) / 100.0)
        values.append((d, value))
    return values


def build_chart(source, full_stats, view, anchor, today, now_ms):
    unit = source.get("unit", "duration")
    total = full_stats["total"]
    bars = []
    if view == "day":
        values = source_day_values(
            source, unit, total, anchor, today, full_stats.get("hours")
        )
        for h, value in enumerate(values):
            bars.append({
                "date": anchor.isoformat(),
                "value": source_number(unit, value),
                "is_current": anchor == today and h == now_ms // 3_600_000,
                "is_future": anchor > today,
            })
        # Mark future hours accurately using local day start.
        day_start = int(datetime(
            anchor.year, anchor.month, anchor.day
        ).timestamp() * 1000)
        for h, bar in enumerate(bars):
            bar["is_current"] = (
                anchor == today and day_start + h * 3_600_000 <= now_ms
                < day_start + (h + 1) * 3_600_000
            )
            bar["is_future"] = anchor > today or (
                anchor == today and day_start + h * 3_600_000 > now_ms
            )
    elif view == "week":
        monday = anchor - timedelta(days=anchor.weekday())
        values = source_week_values(source, unit, total, monday, today)
        for i, value in enumerate(values):
            d = monday + timedelta(days=i)
            bars.append({
                "date": d.isoformat(),
                "value": source_number(unit, value),
                "is_current": d == today,
                "is_future": d > today,
            })
    else:
        first = anchor.replace(day=1)
        for d, value in source_month_values(
                source, unit, total, first, today):
            bars.append({
                "date": d.isoformat(),
                "value": source_number(unit, value),
                "is_current": d == today,
                "is_future": d > today,
            })
    total_bars = sum(float(bar["value"]) for bar in bars)
    return {
        "view": view,
        "anchor": anchor.isoformat(),
        "week_number": anchor.isocalendar().week if view == "week" else None,
        "total": source_number(unit, total_bars),
        "bars": bars,
    }


def build_sources(catalog, events_data, today, now_ms, day_start_ms,
                  view, anchor, selection):
    buckets = events_data.get("buckets") or {}
    afk_bucket = buckets.get("afk") or {}
    blocks = afk_blocks(afk_bucket)
    selection_range = None
    if selection:
        start = selection.get("start_ms")
        end = selection.get("end_ms")
        if start is not None and end is not None and end > start:
            selection_range = (
                max(int(start), day_start_ms - 86_400_000),
                min(int(end), now_ms),
            )
    out = []
    parsed_cache = {}
    for meta in catalog.get("sources", []):
        source = json.loads(json.dumps(meta))
        if source.get("id") == "focus":
            out.append(source)
            continue
        bucket_key = source.get("bucket")
        bucket = buckets.get(bucket_key) or {}
        if bucket_key not in parsed_cache:
            parsed_cache[bucket_key] = parse_events(bucket)
        events = parsed_cache[bucket_key]
        dimensions, metrics_meta = field_schema(events, source)
        source["dimensions"] = dimensions
        source["metrics"] = metrics_meta
        today_end = min(now_ms, day_start_ms + 86_400_000)
        full_stats = compute_stats(
            source, events, dimensions, metrics_meta, blocks,
            day_start_ms, today_end,
        )
        if selection_range:
            stats = compute_stats(
                source, events, dimensions, metrics_meta, blocks,
                selection_range[0], selection_range[1],
            )
        else:
            stats = full_stats
        source["stats"] = stats
        source["chart"] = build_chart(
            source, full_stats, view, anchor, today, now_ms
        )
        out.append(source)
    return out
