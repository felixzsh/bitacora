#!/usr/bin/env python3
"""Generates a Bitacora mock report for any view (day/week/month) and anchor.

Dev-only helper used by tests/mock-report.sh when mock mode is enabled.
"""
import calendar
import json
import sys
from datetime import date, datetime, timedelta
from pathlib import Path

FIXTURE = Path(__file__).resolve().parent / "fixtures" / "report.json"


def parse_args(argv):
    view = "day"
    anchor = ""
    select_start = None
    select_end = None
    i = 1  # skip the "report" subcommand
    while i < len(argv):
        arg = argv[i]
        if arg == "--view" and i + 1 < len(argv):
            view = argv[i + 1]
            i += 2
        elif arg.startswith("--view="):
            view = arg.split("=", 1)[1]
            i += 1
        elif arg == "--anchor" and i + 1 < len(argv):
            anchor = argv[i + 1]
            i += 2
        elif arg.startswith("--anchor="):
            anchor = arg.split("=", 1)[1]
            i += 1
        elif arg == "--select-start-ms" and i + 1 < len(argv):
            select_start = int(argv[i + 1])
            i += 2
        elif arg.startswith("--select-start-ms="):
            select_start = int(arg.split("=", 1)[1])
            i += 1
        elif arg == "--select-end-ms" and i + 1 < len(argv):
            select_end = int(argv[i + 1])
            i += 2
        elif arg.startswith("--select-end-ms="):
            select_end = int(arg.split("=", 1)[1])
            i += 1
        elif arg in ("--config", "--server") and i + 1 < len(argv):
            i += 2
        else:
            i += 1
    if view not in ("day", "week", "month"):
        view = "day"
    if anchor:
        try:
            anchor_date = date.fromisoformat(anchor)
        except ValueError:
            anchor_date = None
    else:
        anchor_date = None
    return view, anchor_date, select_start, select_end


def pseudo(anchor, salt):
    seed = sum(ord(c) for c in anchor) * 31 + salt * 17
    seed = (seed * 1103515245 + 12345) & 0x7FFFFFFF
    return seed


def day_values(anchor_date, today, fixture):
    if anchor_date == today:
        hours = fixture.get("today", {}).get("hours", [])
        values = [float(hours[i]) if i < len(hours) else 0.0 for i in range(24)]
        return values, 15
    values = []
    for h in range(24):
        if 8 <= h <= 21:
            values.append(float(600 + pseudo(anchor_date.isoformat(), h) % 2400))
        else:
            values.append(0.0)
    return values, None


def week_values(monday, today, fixture):
    current_monday = today - timedelta(days=today.weekday())
    by_date = {
        d.get("date"): float(d.get("total_seconds") or 0.0)
        for d in fixture.get("week", {}).get("days", [])
    }
    values = []
    for i in range(7):
        d = monday + timedelta(days=i)
        if monday == current_monday:
            if d > today:
                values.append(0.0)
            elif d == today:
                values.append(float(fixture.get("today", {}).get("total_seconds") or 0.0))
            else:
                values.append(by_date.get(d.isoformat(), 0.0))
        elif monday > current_monday:
            values.append(0.0)
        else:
            if d.weekday() >= 5:
                values.append(float(1200 + pseudo(d.isoformat(), 1) % 3600))
            else:
                values.append(float(7200 + pseudo(d.isoformat(), 1) % 9000))
    return values


def month_values(first, today, fixture):
    days = calendar.monthrange(first.year, first.month)[1]
    values = []
    for day in range(1, days + 1):
        d = date(first.year, first.month, day)
        if (first.year, first.month) == (today.year, today.month):
            if d > today:
                values.append((d, 0.0))
            elif d == today:
                values.append((d, float(fixture.get("today", {}).get("total_seconds") or 0.0)))
            elif d.weekday() >= 5:
                values.append((d, 0.0))
            else:
                values.append((d, float(2400 + pseudo(d.isoformat(), 3) % 12000)))
        elif (first.year, first.month) > (today.year, today.month):
            values.append((d, 0.0))
        else:
            values.append((d, float(1800 + pseudo(d.isoformat(), 3) % 13000)))
    return values


def split_minutes(total_seconds, weights):
    total_minutes = int(total_seconds // 60)
    if total_minutes <= 0:
        return [total_seconds] + [0.0] * (len(weights) - 1)
    out = []
    allocated = 0.0
    for idx, share in enumerate(weights):
        if idx == len(weights) - 1:
            out.append(round(max(0.0, total_seconds - allocated), 2))
        else:
            seconds = float(int(total_minutes * share) * 60)
            out.append(seconds)
            allocated += seconds
    return out


def make_selection(start_ms, end_ms, now_ms, day_start_ms, view, anchor, bars):
    if end_ms <= start_ms:
        return None
    clip_end = min(end_ms, now_ms)
    duration = max(0.0, (clip_end - start_ms) / 1000.0)
    if duration <= 0:
        return {
            "start_ms": start_ms,
            "end_ms": end_ms,
            "total_seconds": 0.0,
            "afk_seconds": 0.0,
            "categories": [],
            "apps": [],
            "longest_session_seconds": 0.0,
            "longest_session_app": "",
            "switches": 0,
            "peak_hour": None,
        }
    seed = pseudo(str(start_ms), 11)
    total = None
    try:
        start_dt = datetime.fromtimestamp(start_ms / 1000.0)
    except (OverflowError, OSError, ValueError):
        start_dt = None
    if start_dt is not None:
        if view == "day":
            if start_dt.date() == anchor and 0 <= start_dt.hour < len(bars):
                total = float(bars[start_dt.hour]["seconds"])
        else:
            day_iso = start_dt.date().isoformat()
            for bar in bars:
                if bar["date"] == day_iso:
                    total = float(bar["seconds"])
                    break
    if total is None:
        total = round(duration * (0.28 + (seed % 55) / 100.0), 2)
    total = round(total, 2)
    if total <= 0:
        return {
            "start_ms": start_ms,
            "end_ms": end_ms,
            "total_seconds": 0.0,
            "afk_seconds": 0.0,
            "categories": [],
            "apps": [],
            "longest_session_seconds": 0.0,
            "longest_session_app": "",
            "switches": 0,
            "peak_hour": None,
        }
    weights = [
        ("development", "Development", "#7aa2f7", 0.62),
        ("communication", "Communication", "#9ece6a", 0.20),
        ("browsing", "Browsing", "#7dcfff", 0.12),
        ("media", "Media", "#bb9af7", 0.06),
    ]
    categories = []
    cat_seconds = split_minutes(total, [w[3] for w in weights])
    for (cid, label, color, _), seconds in zip(weights, cat_seconds):
        if seconds > 0:
            categories.append(
                {"id": cid, "label": label, "color": color, "seconds": seconds}
            )
    categories.sort(key=lambda c: -c["seconds"])
    app_defs = [
        ("herdr-app", "development", "Development", "#7aa2f7", 0.38),
        ("code", "development", "Development", "#7aa2f7", 0.24),
        ("zen-browser", "browsing", "Browsing", "#7dcfff", 0.16),
        ("slack", "communication", "Communication", "#9ece6a", 0.13),
        ("spotify", "media", "Media", "#bb9af7", 0.09),
    ]
    apps = []
    app_seconds = split_minutes(total, [w[4] for w in app_defs])
    for (app, cid, label, color, _), seconds in zip(app_defs, app_seconds):
        if seconds > 0:
            apps.append(
                {
                    "app": app,
                    "seconds": seconds,
                    "category": cid,
                    "label": label,
                    "color": color,
                }
            )
    apps.sort(key=lambda a: -a["seconds"])
    longest = round(min(total, max(60.0, total * (0.45 + (seed % 25) / 100.0))), 2)
    if view == "day" and start_dt is not None:
        peak_hour = start_dt.hour
    else:
        peak_hour = 9 + seed % 9
    return {
        "start_ms": start_ms,
        "end_ms": end_ms,
        "total_seconds": total,
        "afk_seconds": round(min(total, total * 0.04), 2),
        "categories": categories,
        "apps": apps,
        "longest_session_seconds": longest,
        "longest_session_app": "herdr-app" if apps else "",
        "switches": seed % 9,
        "peak_hour": peak_hour,
    }


def main(argv):
    view, anchor_arg, select_start, select_end = parse_args(argv)
    fixture = json.loads(FIXTURE.read_text())
    today = date.fromisoformat(fixture["date"])
    anchor = anchor_arg or today
    now_hour = (
        (int(fixture["now_ms"]) - int(fixture["day_start_ms"])) // 3_600_000
    )
    bars = []
    if view == "day":
        values, _ = day_values(anchor, today, fixture)
        for h, seconds in enumerate(values):
            bars.append(
                {
                    "date": anchor.isoformat(),
                    "seconds": round(seconds, 2),
                    "is_current": anchor == today and h == now_hour,
                    "is_future": anchor > today or (anchor == today and h > now_hour),
                }
            )
    elif view == "week":
        monday = anchor - timedelta(days=anchor.weekday())
        values = week_values(monday, today, fixture)
        for i, seconds in enumerate(values):
            d = monday + timedelta(days=i)
            bars.append(
                {
                    "date": d.isoformat(),
                    "seconds": round(seconds, 2),
                    "is_current": d == today,
                    "is_future": d > today,
                }
            )
    else:
        first = anchor.replace(day=1)
        for d, seconds in month_values(first, today, fixture):
            bars.append(
                {
                    "date": d.isoformat(),
                    "seconds": round(seconds, 2),
                    "is_current": d == today,
                    "is_future": d > today,
                }
            )
    chart = {
        "view": view,
        "anchor": anchor.isoformat(),
        "week_number": anchor.isocalendar().week if view == "week" else None,
        "total_seconds": round(sum(b["seconds"] for b in bars), 2),
        "bars": bars,
    }
    fixture["chart"] = chart
    if select_start is not None and select_end is not None:
        fixture["selection"] = make_selection(
            select_start, select_end, int(fixture["now_ms"]),
            int(fixture["day_start_ms"]), view, anchor, bars
        )
    else:
        fixture["selection"] = None
    print(json.dumps(fixture, separators=(",", ":")))


if __name__ == "__main__":
    main(sys.argv)
