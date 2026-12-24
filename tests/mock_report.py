#!/usr/bin/env python3
"""Generates a Focustime mock report for any view (day/week/month) and anchor.

Dev-only helper used by tests/mock-report.sh when mock mode is enabled.
"""
import calendar
import copy
import json
import sys
from datetime import date, datetime, timedelta
from hashlib import sha256
from pathlib import Path

FIXTURE = Path(__file__).resolve().parent / "fixtures" / "report.json"

APPS = [
    ("herdr-app", "AI>Coding Agents", "AI>Coding Agents", "#bb9af7",
     "herdr — focustime"),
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
    plan_key = None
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
        elif arg == "--plan-key" and i + 1 < len(argv):
            plan_key = argv[i + 1]
            i += 2
        elif arg.startswith("--plan-key="):
            plan_key = arg.split("=", 1)[1]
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
    return view, anchor_date, select_start, select_end, plan_key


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


def source_total(source, today_stats):
    if "total" in today_stats and today_stats["total"] is not None:
        return float(today_stats["total"])
    return float(sum(float(v) for v in today_stats.get("hours") or []))


def source_number(source, value):
    if source.get("unit") == "count":
        return int(round(float(value)))
    return round(float(value), 2)


def scale_source_items(source, items, ratio):
    out = []
    for item in items or []:
        item_copy = copy.deepcopy(item)
        raw = item_copy.get("value", item_copy.get("seconds", 0))
        value = source_number(source, float(raw or 0) * ratio)
        if value <= 0:
            continue
        if "value" in item_copy:
            item_copy["value"] = value
        else:
            item_copy["seconds"] = value
        for child in item_copy.get("by_category") or []:
            child["seconds"] = source_number(
                source, float(child.get("seconds") or 0) * ratio)
        out.append(item_copy)
    return out


def scale_source_stats(source, stats, ratio, selection):
    out = copy.deepcopy(stats)
    total = source_total(source, stats)
    out["total"] = source_number(source, total * ratio)
    out["breakdown"] = scale_source_items(
        source, stats.get("breakdown"), ratio)
    new_lists = {}
    for key, section in (stats.get("lists") or {}).items():
        section_copy = copy.deepcopy(section)
        section_copy["items"] = scale_source_items(
            source, section.get("items"), ratio)
        new_lists[key] = section_copy
    out["lists"] = new_lists
    segments = []
    start = int(selection.get("start_ms", 0))
    end = int(selection.get("end_ms", 0))
    for seg in stats.get("segments") or []:
        seg_start = max(int(seg.get("start_ms", 0)), start)
        seg_end = min(int(seg.get("end_ms", 0)), end)
        if seg_end > seg_start:
            clipped = copy.deepcopy(seg)
            clipped["start_ms"] = seg_start
            clipped["end_ms"] = seg_end
            segments.append(clipped)
    out["segments"] = segments
    return out


def scale_seconds_items(items, ratio):
    out = []
    for item in items or []:
        item_copy = copy.deepcopy(item)
        item_copy["seconds"] = round(
            float(item_copy.get("seconds") or 0) * ratio, 2)
        if item_copy["seconds"] <= 0:
            continue
        for child in item_copy.get("by_category") or []:
            child["seconds"] = round(
                float(child.get("seconds") or 0) * ratio, 2)
        out.append(item_copy)
    return out


def source_day_values(source, today_stats, anchor_date, today):
    if anchor_date > today:
        return [0.0] * 24
    hours = today_stats.get("hours") or []
    if anchor_date == today and hours:
        return [float(hours[i]) if i < len(hours) else 0.0
                for i in range(24)]
    total = source_total(source, today_stats)
    key = f"{anchor_date.isoformat()}:{source.get('id')}"
    scale = 0.25 + (hrand(key, "scale") % 110) / 100.0
    day_total = total * scale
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


def source_week_values(source, today_stats, monday, today):
    total = source_total(source, today_stats)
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
                value = total * (
                    0.25 + (hrand(key, "w") % 110) / 100.0)
        elif monday > current_monday:
            value = 0.0
        else:
            r = hrand(key, "w")
            value = 0.0 if r % 6 == 0 else total * (
                0.25 + (r % 110) / 100.0)
        values.append(value)
    return values


def source_month_values(source, today_stats, first, today):
    days = calendar.monthrange(first.year, first.month)[1]
    total = source_total(source, today_stats)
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


def build_source_chart(source, today_stats, view, anchor, today, now_hour):
    bars = []
    if view == "day":
        values = source_day_values(source, today_stats, anchor, today)
        for h, value in enumerate(values):
            bars.append(
                {
                    "date": anchor.isoformat(),
                    "value": source_number(source, value),
                    "is_current": anchor == today and h == now_hour,
                    "is_future": anchor > today
                        or (anchor == today and h > now_hour),
                }
            )
    elif view == "week":
        monday = anchor - timedelta(days=anchor.weekday())
        values = source_week_values(source, today_stats, monday, today)
        for i, value in enumerate(values):
            d = monday + timedelta(days=i)
            bars.append(
                {
                    "date": d.isoformat(),
                    "value": source_number(source, value),
                    "is_current": d == today,
                    "is_future": d > today,
                }
            )
    else:
        first = anchor.replace(day=1)
        for d, value in source_month_values(
                source, today_stats, first, today):
            bars.append(
                {
                    "date": d.isoformat(),
                    "value": source_number(source, value),
                    "is_current": d == today,
                    "is_future": d > today,
                }
            )
    total = sum(float(bar["value"]) for bar in bars)
    return {
        "view": view,
        "anchor": anchor.isoformat(),
        "week_number": anchor.isocalendar().week
            if view == "week" else None,
        "total": source_number(source, total),
        "bars": bars,
    }


def source_bar_start_ms(bar, index, view, anchor):
    if view == "day":
        d = datetime(anchor.year, anchor.month, anchor.day,
                     index, 0, 0)
    else:
        day = date.fromisoformat(bar["date"])
        d = datetime(day.year, day.month, day.day)
    return int(d.timestamp() * 1000)


def source_bar_end_ms(bar, index, view, anchor):
    start = source_bar_start_ms(bar, index, view, anchor)
    return start + (3_600_000 if view == "day" else 86_400_000)


def selection_source_value(chart, selection, view, anchor):
    start = selection.get("start_ms")
    end = selection.get("end_ms")
    if start is None or end is None:
        return 0.0
    total = 0.0
    for i, bar in enumerate(chart.get("bars", [])):
        bar_start = source_bar_start_ms(bar, i, view, anchor)
        bar_end = source_bar_end_ms(bar, i, view, anchor)
        if bar_end > start and bar_start < end:
            total += float(bar.get("value") or 0.0)
    return total


PLAN_CATEGORIES = [
    ("Development>Code", "Development>Code", "#7aa2f7"),
    ("Communication>Messaging", "Communication>Messaging", "#73daca"),
    ("Knowledge>Notes & Docs", "Knowledge>Notes & Docs", "#e0af68"),
    ("Browsing>General Web", "Browsing>General Web", "#7dcfff"),
    ("AI>Coding Agents", "AI>Coding Agents", "#bb9af7"),
    ("Media>Music", "Media>Music", "#f7768e"),
]

MOCK_PLAN_SESSIONS = [
    {
        "id": 101,
        "name": "Early bird kickoff",
        "day_offset": 0,
        "start_hour": 7.75,
        "source": "/mock/sequences/early-bird.toml",
        "blocks": [
            ("Plan the day", 15, 12),
            ("Deep work: parser", 45, 53),
            ("Quick triage", 10, 8),
            ("Review overnight notes", 35, 41),
            ("Stand-up", 25, 19),
            ("Deep work: schedule engine", 50, 58),
            ("Inbox and replies", 20, 26),
            ("Design review", 30, 24),
            ("Tidy notes", 15, 11),
        ],
    },
    {
        "id": 104,
        "name": "Afternoon quick sprint",
        "day_offset": 0,
        "start_hour": 12.75,
        "source": "/mock/sequences/quick-sprint.toml",
        "blocks": [
            ("Bug triage", 10, 8),
            ("Fix chart hit testing", 20, 22),
            ("Review notifications", 30, 17),
            ("Rebuild watcher", 15, 14),
            ("Check mock data", 15, 11),
            ("Commit cleanup", 35, 23),
            ("Read changelog", 10, 9),
            ("Wrap up", 15, 16),
        ],
    },
    {
        "id": 102,
        "name": "Yesterday full focus day",
        "day_offset": -1,
        "start_hour": 9.0,
        "source": "/mock/sequences/full-focus-day.toml",
        "blocks": [
            ("Morning planning", 20, 17),
            ("Deep work: CLI flags", 45, 52),
            ("Deep work: storage", 40, 38),
            ("Coffee break notes", 15, 19),
            ("API review", 30, 26),
            ("Inbox and replies", 20, 24),
            ("Write tests", 35, 41),
            ("Refactor helpers", 30, 28),
            ("Document commands", 25, 22),
            ("Pair debug session", 40, 45),
            ("Tidy backlog", 20, 18),
            ("Evening wrap-up", 15, 18),
        ],
    },
    {
        "id": 103,
        "name": "Two days ago study block",
        "day_offset": -2,
        "start_hour": 10.0,
        "source": "/mock/sequences/study.toml",
        "blocks": [
            ("Read SQLite notes", 30, 26),
            ("Flashcards", 20, 24),
            ("Summarize findings", 25, 25),
            ("Read chrono docs", 30, 33),
            ("Practice lifetimes", 35, 31),
            ("Write notes", 20, 22),
            ("Review examples", 25, 21),
            ("Quick quiz", 15, 17),
            ("Check references", 20, 18),
            ("Plan next study block", 15, 16),
        ],
    },
    {
        "id": 105,
        "name": "Weekend admin and reading",
        "day_offset": -4,
        "start_hour": 11.5,
        "source": "/mock/sequences/weekend-admin.toml",
        "blocks": [
            ("Inbox cleanup", 20, 34),
            ("Bills and paperwork", 15, 12),
            ("Read article", 25, 21),
            ("Long walk notes", 10, 8),
            ("Tidy desktop", 20, 17),
            ("Backup notes", 15, 23),
            ("Read book chapter", 40, 46),
            ("Recipe planning", 15, 11),
            ("Review week", 30, 25),
            ("Plan Sunday", 20, 16),
            ("Journal", 15, 18),
        ],
    },
    {
        "id": 106,
        "name": "Release day marathon",
        "day_offset": -6,
        "start_hour": 8.0,
        "source": "/mock/sequences/release-day.toml",
        "blocks": [
            ("Plan release", 20, 18),
            ("Build artifacts", 30, 41),
            ("Smoke test", 25, 22),
            ("Fix packaging", 35, 47),
            ("Changelog pass", 20, 15),
            ("Tag release", 10, 8),
            ("Verify downloads", 20, 17),
            ("Announcement draft", 25, 31),
            ("Update docs", 30, 26),
            ("Reply to feedback", 20, 24),
            ("Triage bugs", 35, 29),
            ("Cleanup branches", 20, 16),
            ("Retro notes", 15, 20),
            ("Wrap up", 15, 13),
        ],
    },
]

MOCK_PLAN_OCCURRENCES = [
    {
        "id": 207,
        "name": "Today evening wrap-up",
        "day_offset": 0,
        "hour": 17.0,
        "source": "/mock/sequences/evening-wrap.toml",
        "blocks": [
            ("Tidy notes", 15),
            ("Check tomorrow plan", 20),
            ("Inbox zero", 10),
            ("Review commits", 25),
            ("Read changelog", 15),
            ("Journal", 20),
            ("Prep tomorrow clothes", 5),
            ("Shut down", 10),
        ],
    },
    {
        "id": 201,
        "name": "Tomorrow workday",
        "day_offset": 1,
        "hour": 9.0,
        "source": "/mock/sequences/workday.toml",
        "blocks": [
            ("Plan the day", 20),
            ("Deep work: core feature", 45),
            ("Inbox and replies", 20),
            ("Deep work: tests", 40),
            ("Code review", 30),
            ("Lunch notes", 15),
            ("Fix failing cases", 35),
            ("Document changes", 25),
            ("Sync with team", 30),
            ("Wrap up", 20),
        ],
    },
    {
        "id": 202,
        "name": "Wednesday deep work",
        "day_offset": 2,
        "hour": 9.0,
        "source": "/mock/sequences/deep-work.toml",
        "blocks": [
            ("Plan the day", 20),
            ("Design session", 40),
            ("Deep work: storage", 45),
            ("Short break notes", 15),
            ("Deep work: notifications", 40),
            ("Code review", 30),
            ("Inbox and replies", 20),
            ("Deep work: migrations", 45),
            ("Test pass", 35),
            ("Write docs", 25),
            ("Check schedules", 20),
            ("Wrap up", 20),
        ],
    },
    {
        "id": 208,
        "name": "Evening wind-down",
        "day_offset": 3,
        "hour": 19.0,
        "source": "/mock/sequences/wind-down.toml",
        "blocks": [
            ("Tidy desktop", 10),
            ("Read article", 25),
            ("Journal", 15),
            ("Plan tomorrow", 20),
            ("Stretch notes", 10),
            ("Reading chapter", 30),
            ("Podcast notes", 15),
            ("Sleep prep", 10),
        ],
    },
    {
        "id": 203,
        "name": "Weekly review",
        "day_offset": 4,
        "hour": 16.0,
        "source": "/mock/sequences/weekly-review.toml",
        "blocks": [
            ("Collect notes", 20),
            ("Review goals", 25),
            ("Check time stats", 20),
            ("Clean screenshots", 15),
            ("Plan next week", 25),
            ("Read changelog", 15),
            ("Tidy backlog", 20),
            ("Wrap up", 15),
        ],
    },
    {
        "id": 204,
        "name": "Full planning day",
        "day_offset": 5,
        "hour": 8.5,
        "source": "/mock/sequences/full-planning-day.toml",
        "blocks": [
            ("Plan the day", 20),
            ("Deep work: release", 45),
            ("Inbox and replies", 20),
            ("Deep work: scheduler", 45),
            ("Design review", 30),
            ("Short break notes", 15),
            ("Deep work: panel view", 40),
            ("Code review", 30),
            ("Write tests", 35),
            ("Document commands", 25),
            ("Check mock data", 20),
            ("Sync with team", 25),
            ("Tidy backlog", 20),
            ("Wrap up", 20),
        ],
    },
    {
        "id": 206,
        "name": "Early study sprint",
        "day_offset": 7,
        "hour": 7.0,
        "source": "/mock/sequences/early-study.toml",
        "blocks": [
            ("Read notes", 20),
            ("Flashcards", 15),
            ("Practice exercise", 35),
            ("Project sketch", 30),
            ("Review mistakes", 20),
            ("Read chapter", 40),
            ("Summarize", 15),
            ("Plan next session", 15),
            ("Wrap up", 10),
        ],
    },
]


def split_plan_categories(total_seconds, key):
    if total_seconds <= 0:
        return []
    count = 1 + hrand(key, "cat-n") % 3
    weights = [
        5 + hrand(key, f"cat-w{i}") % 100 for i in range(count)
    ]
    seconds = split_minutes(total_seconds, weights)
    out = []
    for i in range(count):
        if seconds[i] <= 0:
            continue
        cid, label, color = PLAN_CATEGORIES[
            (hrand(key, f"cat-i{i}") + i) % len(PLAN_CATEGORIES)
        ]
        out.append({
            "id": cid,
            "label": label,
            "color": color,
            "seconds": round(seconds[i], 2),
        })
    return out


def mock_plan_block(block_id, position, name, planned, status,
                    started_ms, ended_ms, actual, key):
    focused = actual if status != "pending" else 0.0
    categories = split_plan_categories(focused, key) if focused > 0 else []
    return {
        "id": block_id,
        "position": position,
        "name": name,
        "status": status,
        "planned_seconds": float(planned),
        "started_ms": started_ms,
        "ended_ms": ended_ms,
        "actual_seconds": float(actual),
        "focused_seconds": float(focused),
        "afk_seconds": 0.0,
        "productivity_score": 6.0 if focused > 0 else 0.0,
        "categories": categories,
        "apps": [],
    }


def build_mock_plan_session(spec, today_day_start_ms):
    day_start = today_day_start_ms + spec["day_offset"] * 86_400_000
    cursor = day_start + int(spec["start_hour"] * 3_600_000)
    started_ms = cursor
    blocks = []
    planned_total = 0.0
    actual_total = 0.0
    for i, (name, planned_min, actual_min) in enumerate(spec["blocks"]):
        planned = planned_min * 60
        actual = actual_min * 60
        b_start = cursor
        b_end = b_start + actual * 1000
        cursor = b_end
        planned_total += planned
        actual_total += actual
        blocks.append(mock_plan_block(
            spec["id"] * 100 + i + 1, i, name, planned, "done",
            b_start, b_end, actual, f"session:{spec['id']}:{i}",
        ))
    return {
        "id": spec["id"],
        "name": spec["name"],
        "started_ms": started_ms,
        "ended_ms": cursor,
        "is_active": False,
        "is_scheduled": False,
        "source_path": spec["source"],
        "planned_seconds_total": planned_total,
        "actual_seconds_total": actual_total,
        "focused_seconds_total": actual_total,
        "blocks": blocks,
    }


def build_mock_occurrence(spec, today_day_start_ms):
    day_start = today_day_start_ms + spec["day_offset"] * 86_400_000
    start_ms = day_start + int(spec["hour"] * 3_600_000)
    blocks = []
    planned_total = 0.0
    for i, (name, planned_min) in enumerate(spec["blocks"]):
        planned = planned_min * 60
        planned_total += planned
        blocks.append(mock_plan_block(
            spec["id"] * 100 + i + 1, i, name, planned, "pending",
            None, None, 0, f"occurrence:{spec['id']}:{i}",
        ))
    return {
        "id": spec["id"],
        "name": spec["name"],
        "started_ms": start_ms,
        "ended_ms": None,
        "is_active": False,
        "is_scheduled": True,
        "source_path": spec["source"],
        "planned_seconds_total": planned_total,
        "actual_seconds_total": 0.0,
        "focused_seconds_total": 0.0,
        "blocks": blocks,
    }


def build_mock_plan(anchor, today, day_start_ms, now_ms, plan_key):
    sessions = [
        build_mock_plan_session(spec, day_start_ms)
        for spec in MOCK_PLAN_SESSIONS
    ]
    occurrences = [
        build_mock_occurrence(spec, day_start_ms)
        for spec in MOCK_PLAN_OCCURRENCES
    ]
    items = []
    for view in sessions:
        items.append((view["started_ms"], f"s:{view['id']}", view))
    for view in occurrences:
        items.append((view["started_ms"], f"o:{view['id']}", view))
    items.sort(key=lambda item: (item[0], item[1]))

    delta_days = (anchor - today).days
    anchor_start = day_start_ms + delta_days * 86_400_000
    anchor_end = anchor_start + 86_400_000
    day_sessions = [
        view for view in sessions
        if anchor_start <= view["started_ms"] < anchor_end
    ]
    day_occurrences = [
        view for view in occurrences
        if anchor_start <= view["started_ms"] < anchor_end
    ]

    selected_index = -1
    if plan_key:
        for i, (_, key, _) in enumerate(items):
            if key == plan_key:
                selected_index = i
                break
    if selected_index < 0:
        day_items = [
            (i, key, view) for i, (_, key, view) in enumerate(items)
            if key.startswith("s:") and anchor_start <= view["started_ms"] < anchor_end
        ]
        if not day_items:
            day_items = [
                (i, key, view) for i, (_, key, view) in enumerate(items)
                if key.startswith("o:") and anchor_start <= view["started_ms"] < anchor_end
            ]
        if day_items:
            selected_index = day_items[-1][0]

    selected = items[selected_index][2] if selected_index >= 0 else None
    selected_key = items[selected_index][1] if selected_index >= 0 else None
    prev_key = items[selected_index - 1][1] if selected_index > 0 else None
    next_key = (
        items[selected_index + 1][1]
        if selected_index >= 0 and selected_index + 1 < len(items)
        else None
    )
    return {
        "schema_version": 1,
        "now_ms": now_ms,
        "active": None,
        "sessions": day_sessions,
        "occurrences": day_occurrences,
        "selected": selected,
        "selected_key": selected_key,
        "prev_key": prev_key,
        "next_key": next_key,
    }


def build_mock_plan_insights():
    blocks_completed = 0
    planned_total = 0.0
    actual_total = 0.0
    abs_dev_total = 0.0
    overtime = 0
    early = 0
    most = None
    for spec in MOCK_PLAN_SESSIONS:
        if spec["day_offset"] < -30:
            continue
        for i, (name, planned_min, actual_min) in enumerate(spec["blocks"]):
            planned = planned_min * 60.0
            actual = actual_min * 60.0
            dev = actual - planned
            blocks_completed += 1
            planned_total += planned
            actual_total += actual
            abs_dev_total += abs(dev)
            if dev > 0:
                overtime += 1
            elif dev < 0:
                early += 1
            if most is None or abs(dev) > abs(most["deviation_seconds"]):
                most = {
                    "name": name,
                    "planned_seconds": planned,
                    "actual_seconds": actual,
                    "deviation_seconds": dev,
                }
    accuracy = None
    if planned_total > 0:
        accuracy = round(100.0 * (1.0 - abs_dev_total / planned_total), 1)

    offsets = {spec["day_offset"] for spec in MOCK_PLAN_SESSIONS}
    cursor = 0 if 0 in offsets else -1
    streak = 0
    while cursor in offsets:
        streak += 1
        cursor -= 1

    usage = {}
    for spec in MOCK_PLAN_SESSIONS:
        key = spec["source"]
        entry = usage.setdefault(key, {
            "name": spec["name"],
            "sessions": 0,
            "latest": -10**9,
        })
        entry["sessions"] += 1
        if spec["day_offset"] >= entry["latest"]:
            entry["latest"] = spec["day_offset"]
            entry["name"] = spec["name"]
    most_used = None
    if usage:
        picked = max(usage.values(), key=lambda e: (e["sessions"], e["latest"]))
        most_used = {"name": picked["name"], "sessions": picked["sessions"]}

    return {
        "window_days": 30,
        "blocks_completed": blocks_completed,
        "planned_seconds": round(planned_total, 1),
        "actual_seconds": round(actual_total, 1),
        "accuracy_percent": accuracy,
        "overtime_blocks": overtime,
        "early_blocks": early,
        "most_deviated": most,
        "streak_days": streak,
        "most_used_sequence": most_used,
    }


def mock_bar_segments(key, total_seconds):
    return [
        {
            "id": cat["id"],
            "label": cat["label"],
            "color": cat["color"],
            "seconds": cat["seconds"],
        }
        for cat in split_plan_categories(total_seconds, key)
    ]


def main(argv):
    view, anchor_arg, select_start, select_end, plan_key = parse_args(argv)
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
    for idx, bar in enumerate(bars):
        bar["segments"] = mock_bar_segments(
            f"chart:{view}:{anchor.isoformat()}:{idx}", bar["seconds"]
        )
    fixture["chart"] = chart
    plan_data = build_mock_plan(
        anchor, today, int(fixture["day_start_ms"]),
        int(fixture["now_ms"]), plan_key,
    )
    plan_data["insights"] = build_mock_plan_insights()
    fixture["plan"] = plan_data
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
