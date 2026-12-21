#!/usr/bin/env python3
"""Generates a Bitacora mock report for any view (day/week/month) and anchor.

Dev-only helper used by tests/mock-report.sh when mock mode is enabled.
"""
import calendar
import json
import sys
from datetime import date, datetime, timedelta
from hashlib import sha256
from pathlib import Path

FIXTURE = Path(__file__).resolve().parent / "fixtures" / "report.json"

APPS = [
    ("herdr-app", "AI>Coding Agents", "AI>Coding Agents", "#bb9af7",
     "herdr — bitacora"),
    ("code", "Development>Code", "Development>Code", "#7aa2f7",
     "main.py - aw-nextblock - Visual Studio Code"),
    ("obsidian", "Knowledge>Notes & Docs", "Knowledge>Notes & Docs", "#e0af68",
     "Notas - Obsidian"),
    ("foot", "Development>Terminals", "Development>Terminals", "#7aa2f7",
     "felix@omarchy-pad: ~/Work"),
    ("zen-browser", "Browsing>General Web", "Browsing>General Web", "#7dcfff",
     "basecamp/omarchy - GitHub - Vivaldi"),
    ("slack", "Communication>Messaging", "Communication>Messaging", "#73daca",
     "Discord | General | Testing"),
    ("telegram", "Communication>Messaging", "Communication>Messaging", "#73daca",
     "Discord | General | Testing"),
    ("spotify", "Media>Music", "Media>Music", "#f7768e", "YouTube Music"),
    ("mpv", "Media>Video & Anime", "Media>Video & Anime", "#f7768e",
     "Pluribus_1x5.mp4 - mpv"),
]
CATEGORY_SCORE = {
    "AI>Coding Agents": 5,
    "AI>Assistant": 5,
    "Development>Code": 10,
    "Development>Terminals": 10,
    "Development>Multiplexer": 10,
    "Development>Dev Web": 10,
    "Development>Learning": 10,
    "Work>Test & Automation": 8,
    "Work>Remote Desktop": 8,
    "Work>Work Documents": 8,
    "Knowledge>Notes & Docs": 5,
    "Knowledge>Reference & Search": 5,
    "Communication>Messaging": 0,
    "Communication>Social": -2,
    "Media>Music": 0,
    "Media>Video & Anime": -4,
    "Media>Games": -8,
    "System>Files & Utilities": 0,
    "System>Screensaver": 0,
    "Browsing>General Web": -1,
    "Creative>Video Editing": 5,
    "Creative>Image Editing": 5,
    "Uncategorized": 0,
}
CATEGORY_META = {
    "AI>Coding Agents": ("AI>Coding Agents", "#bb9af7"),
    "Development>Code": ("Development>Code", "#7aa2f7"),
    "Development>Terminals": ("Development>Terminals", "#7aa2f7"),
    "Knowledge>Notes & Docs": ("Knowledge>Notes & Docs", "#e0af68"),
    "Browsing>General Web": ("Browsing>General Web", "#7dcfff"),
    "Communication>Messaging": ("Communication>Messaging", "#73daca"),
    "Media>Music": ("Media>Music", "#f7768e"),
    "Media>Video & Anime": ("Media>Video & Anime", "#f7768e"),
}


def hrand(key, salt=""):
    digest = sha256(f"{key}:{salt}".encode("utf-8")).digest()
    return int.from_bytes(digest[:8], "big")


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


def day_values(anchor_date, today, fixture):
    if anchor_date == today:
        hours = fixture.get("today", {}).get("hours", [])
        values = [float(hours[i]) if i < len(hours) else 0.0 for i in range(24)]
        return values, 15
    key = anchor_date.isoformat()
    start = 6 + hrand(key, "day-start") % 4
    end = 19 + hrand(key, "day-end") % 5
    values = []
    for h in range(24):
        r = hrand(key, f"hour-{h}")
        if h < start or h > end or r % 10 < 3:
            values.append(0.0)
        else:
            values.append(float(300 + r % 3300))
    if all(v == 0 for v in values):
        values[10] = 1800.0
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
            r = hrand(d.isoformat(), "week-day")
            if r % 6 == 0:
                values.append(0.0)
            elif d.weekday() >= 5:
                values.append(float(600 + r % 3600))
            else:
                values.append(float(3600 + r % 14000))
    return values


def month_values(first, today, fixture):
    days = calendar.monthrange(first.year, first.month)[1]
    values = []
    for day in range(1, days + 1):
        d = date(first.year, first.month, day)
        r = hrand(d.isoformat(), "month-day")
        if (first.year, first.month) == (today.year, today.month):
            if d > today:
                seconds = 0.0
            elif d == today:
                seconds = float(fixture.get("today", {}).get("total_seconds") or 0.0)
            elif r % 7 == 0:
                seconds = 0.0
            elif d.weekday() >= 5:
                seconds = float(r % 3600)
            else:
                seconds = float(2400 + r % 13000)
        elif (first.year, first.month) > (today.year, today.month):
            seconds = 0.0
        else:
            if r % 6 == 0:
                seconds = 0.0
            elif d.weekday() >= 5:
                seconds = float(600 + r % 4000)
            else:
                seconds = float(2400 + r % 15000)
        values.append((d, seconds))
    return values


def split_minutes(total_seconds, weights):
    total_minutes = int(total_seconds // 60)
    if total_minutes <= 0:
        return [total_seconds] + [0.0] * (len(weights) - 1)
    raw = [w / sum(weights) * total_minutes for w in weights]
    minutes = [int(x) for x in raw]
    remaining = total_minutes - sum(minutes)
    order = sorted(range(len(raw)), key=lambda i: raw[i] - minutes[i], reverse=True)
    for i in order[:remaining]:
        minutes[i] += 1
    seconds = [m * 60.0 for m in minutes]
    biggest = max(range(len(minutes)), key=lambda i: minutes[i])
    seconds[biggest] += total_seconds - total_minutes * 60.0
    return seconds


def empty_selection(start_ms, end_ms):
    return {
        "start_ms": start_ms,
        "end_ms": end_ms,
        "total_seconds": 0.0,
        "afk_seconds": 0.0,
        "productivity_score": 0.0,
        "categories": [],
        "apps": [],
        "titles": [],
        "segments": [],
        "longest_session_seconds": 0.0,
        "longest_session_app": "",
        "switches": 0,
        "peak_hour": None,
    }


def make_selection(start_ms, end_ms, now_ms, view, anchor, bars):
    if end_ms <= start_ms:
        return None
    clip_end = min(end_ms, now_ms)
    duration = max(0.0, (clip_end - start_ms) / 1000.0)
    if duration <= 0:
        return empty_selection(start_ms, end_ms)

    try:
        start_dt = datetime.fromtimestamp(start_ms / 1000.0)
    except (OverflowError, OSError, ValueError):
        start_dt = None

    total = None
    peak_hour = None
    key = f"{view}:{start_ms}:{end_ms}:{anchor.isoformat()}"
    if start_dt is not None:
        if view == "day":
            if start_dt.date() == anchor:
                whole_day = (
                    end_ms - start_ms >= 20 * 3_600_000 and start_dt.hour == 0
                )
                if whole_day:
                    total = sum(float(b["seconds"]) for b in bars)
                    if total > 0 and bars:
                        best = max(
                            range(len(bars)), key=lambda i: bars[i]["seconds"]
                        )
                        if bars[best]["seconds"] > 0:
                            peak_hour = best
                elif 0 <= start_dt.hour < len(bars):
                    total = float(bars[start_dt.hour]["seconds"])
                    peak_hour = start_dt.hour
        else:
            day_iso = start_dt.date().isoformat()
            for bar in bars:
                if bar["date"] == day_iso:
                    total = float(bar["seconds"])
                    break
    if total is None:
        total = round(duration * (0.2 + (hrand(str(start_ms), "total") % 70) / 100.0), 2)
    total = round(total, 2)
    if total <= 0:
        return empty_selection(start_ms, end_ms)

    count = 1 + hrand(key, "count") % 5
    picked = sorted(APPS, key=lambda a: hrand(key, "pick:" + a[0]))[:count]
    weights = []
    for i, app in enumerate(picked):
        w = 5 + hrand(key, "w:" + app[0]) % 100
        if i == 0 and hrand(key, "dom") % 4 != 0:
            w *= 2 + hrand(key, "dom-x") % 5
        weights.append(w)
    app_seconds = split_minutes(total, weights)

    apps = []
    title_acc = {}
    for (app, cid, label, color, title), seconds in zip(picked, app_seconds):
        if seconds <= 0:
            continue
        rounded = round(seconds, 2)
        by_cat = [{"id": cid, "label": label, "color": color,
                   "seconds": rounded}]
        apps.append(
            {
                "app": app,
                "seconds": rounded,
                "category": cid,
                "label": label,
                "color": color,
                "by_category": by_cat,
            }
        )
        acc = title_acc.setdefault(
            title,
            {"seconds": 0.0, "category": cid, "label": label,
             "color": color, "by_category": []},
        )
        acc["seconds"] = round(acc["seconds"] + rounded, 2)
        existing = None
        for entry in acc["by_category"]:
            if entry["id"] == cid:
                existing = entry
                break
        if existing:
            existing["seconds"] = round(existing["seconds"] + rounded, 2)
        else:
            acc["by_category"].append(by_cat[0])
    apps.sort(key=lambda a: -a["seconds"])
    titles = [
        {"title": title, **acc} for title, acc in title_acc.items()
    ]
    titles.sort(key=lambda t: -t["seconds"])

    cat_seconds = {}
    for app in apps:
        cid = app["category"]
        cat_seconds[cid] = round(cat_seconds.get(cid, 0.0) + app["seconds"], 2)
    categories = []
    for cid, seconds in cat_seconds.items():
        if seconds > 0:
            label, color = CATEGORY_META[cid]
            categories.append(
                {"id": cid, "label": label, "color": color, "seconds": seconds}
            )
    categories.sort(key=lambda c: -c["seconds"])
    scored_total = sum(cat_seconds.values())
    productivity = (
        round(sum(seconds * CATEGORY_SCORE.get(cid, 0)
                  for cid, seconds in cat_seconds.items()) / scored_total, 1)
        if scored_total > 0 else 0.0
    )

    longest = round(
        min(total, max(60.0, total * (0.35 + hrand(key, "long") % 55 / 100.0))), 2
    )
    switches = hrand(key, "switches") % (3 * max(1, len(apps)) + 1)
    afk = round(min(total, total * ((hrand(key, "afk") % 8) / 100.0)), 2)
    if peak_hour is None:
        if view == "day" and start_dt is not None:
            peak_hour = start_dt.hour
        else:
            peak_hour = 8 + hrand(key, "peak") % 10
    segments = []
    cursor = start_ms
    for (app, cid, label, color, title), seconds in zip(picked, app_seconds):
        if seconds <= 0:
            continue
        seg_end = min(clip_end, cursor + int(round(seconds * 1000)))
        if seg_end > cursor:
            segments.append({
                "start_ms": cursor,
                "end_ms": seg_end,
                "app": app,
                "category": cid,
            })
            cursor = seg_end
        if cursor >= clip_end:
            break
    return {
        "start_ms": start_ms,
        "end_ms": end_ms,
        "total_seconds": total,
        "afk_seconds": afk,
        "productivity_score": productivity,
        "categories": categories,
        "apps": apps,
        "titles": titles,
        "segments": segments,
        "longest_session_seconds": longest,
        "longest_session_app": apps[0]["app"] if apps else "",
        "switches": switches,
        "peak_hour": peak_hour,
    }


def main(argv):
    view, anchor_arg, select_start, select_end = parse_args(argv)
    fixture = json.loads(FIXTURE.read_text())
    today = date.fromisoformat(fixture["date"])
    anchor = anchor_arg or today
    now_hour = (int(fixture["now_ms"]) - int(fixture["day_start_ms"])) // 3_600_000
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
    for key in ("apps", "titles"):
        for item in fixture.get("today", {}).get(key, []):
            if "by_category" not in item:
                item["by_category"] = [
                    {
                        "id": item.get("category", ""),
                        "label": item.get("label", ""),
                        "color": item.get("color", ""),
                        "seconds": item.get("seconds", 0.0),
                    }
                ]
    if select_start is not None and select_end is not None:
        fixture["selection"] = make_selection(
            select_start, select_end, int(fixture["now_ms"]), view, anchor, bars
        )
    else:
        fixture["selection"] = None
    print(json.dumps(fixture, separators=(",", ":")))


if __name__ == "__main__":
    main(sys.argv)
