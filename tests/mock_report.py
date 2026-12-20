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
    return view, anchor_date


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


def main(argv):
    view, anchor_arg = parse_args(argv)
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
    print(json.dumps(fixture, separators=(",", ":")))


if __name__ == "__main__":
    main(sys.argv)
