# Focustime

Where your time goes on Omarchy.

Focustime is an Omarchy shell plugin plus a small Rust watcher. It tracks the
focused Hyprland window and idle time, stores them in its own local SQLite
database, and shows focused time per app and category in the bar, with a panel
containing today's categories, a sunburst chart, top apps, stacked
Day/Week/Month bars and insight cards.

![Focustime preview](preview.png)

## Install

```bash
omarchy plugin add https://github.com/felixzsh/focustime.git --enable
```

That is the only command. On first load the plugin sets itself up: the bar
shows **Setting up Focustime** for a few seconds and then the widget is ready.

It downloads one prebuilt binary for `x86_64` or `aarch64`, verified against
the release `SHA256SUMS`: `focustime` → `~/.local/bin/focustime`, a single
watcher/reporter binary that records to `~/.local/share/focustime/focustime.db`.

It also writes `~/.config/focustime/config.toml` if missing and enables the user
unit `focustime-watcher.service`.

If setup fails, the panel shows the error with a **Retry** button. The manual
installer is `~/.config/omarchy/plugins/felixzsh.focustime/install.sh`.

### Migrate from ActivityWatch (optional)

Coming from ActivityWatch (including Focustime 0.1.0)? Import its window/AFK
history and category settings into the Focustime database and `config.toml`:

```bash
focustime migrate
```

It reads a running ActivityWatch server on `http://127.0.0.1:5600` or, if that
is not reachable, an `aw-server-rust` / `aw-server` Python database. Use
`--from-db PATH` or `--server URL` to choose one explicitly, `--replace` to
clear Focustime events first, and `--window-bucket`/`--afk-bucket` to pick
specific buckets.

## Use

- Left click: open or close the panel
- Right click: toggle icon-only mode
- In the panel: **Plan | Day | Week | Month** picks the chart grouping;
  bars are stacked by category (plan blocks in Plan, hours in Day, days in
  Week/Month). Click a colored segment to filter categories, apps and insights
  to that block/hour/day plus that category; click below the bar or on the
  empty slot to filter the whole block/hour/day; click the same selection
  again to clear it. In Plan the arrows move to the previous/next plan session
  (same day or skipping days) and **Next** appears beside the chart while the
  shown plan is active. The sunburst shows parent categories in its inner ring
  and children in the outer ring; click a parent to filter Apps to all its
  children, or click a child to filter that child (click again to clear). Click
  an app in **Apps** to see only that app's **Titles** (a tag with `×` clears
  it). Use the **Apps** dropdown to switch the right column between **Apps**
  and **Titles**. The two cards under the chart page insights automatically
  every 20 seconds, and the `‹` `›` buttons move them by hand; the yesterday
  comparison turns green with `+` when today is higher and red with `-` when
  lower.

## Time-block plans

Define flexible sequential blocks in a TOML file (the planned durations are
estimates; you advance manually when you move on):

```toml
name = "Morning deep work"

[[blocks]]
name = "Design"
duration_minutes = 45

[[blocks]]
name = "Implementation"
duration_minutes = 90
```

```bash
focustime plan start plan.toml   # defaults to ~/.config/focustime/plan.toml
focustime plan next              # close current block, start next (or finish)
focustime plan status            # current block, elapsed vs planned (JSON)
focustime plan stop
focustime plan review            # planned vs actual per block (JSON)
```

Bind `focustime plan next` to a Hyprland shortcut for quick switching. The
watcher sends desktop notifications before a block reaches its planned
duration and on overtime (`[plan]` in `config.toml`), with a **Next** action
button when sent through `omarchy-notification-send`.

While a plan is active, the bar widget cycles every few seconds between the
active plan name, the current block with its elapsed and remaining (or
overtime in red) time, and the total focused time today. The hover tooltip
shows the plan, current block and total today.

In the panel, **Plan** in the chart selector is enabled when the anchor day
has a plan session. Each bar is one block of the shown session: its height is
actual time, colored by category, with a bright line marking the planned
time (and a faint outline) so you can see finished early or overtime at a
glance. Pending blocks appear only as planned outlines. The arrows move
between recorded plan sessions in time, and **Next** appears beside the chart
for the active session.

## CLI / agent queries

`focustime` exposes JSON commands for agents and scripts (no server or port):

```bash
focustime status                       # current window, category, AFK, DB, watcher freshness
focustime summary --from YYYY-MM-DD --to YYYY-MM-DD [--by app|title|category]
focustime events [--from TIME] [--to TIME] [--type window|afk|all] \
  [--app TEXT] [--category ID] [--limit N]
focustime categories                   # active categories and their source
focustime report [--from TIME] [--to TIME]   # full panel report (today/week/chart)
```

Time bounds accept unix milliseconds, `YYYY-MM-DD` or `YYYY-MM-DDTHH:MM`
(local time; `--to` is exclusive, defaults are start of today and now). Each
command prints JSON with `schema_version: 1`, timestamps in ms and seconds as
`*_seconds`.

## Configuration

`~/.config/focustime/config.toml` holds general settings; restart
`focustime-watcher.service` after changing `[general]`:

```toml
[general]
server = "http://127.0.0.1:5600"
poll_seconds = 1
heartbeat_seconds = 20
idle_seconds = 180
```

Categories are defined in `config.toml` under `[categories]` using the same
shape as ActivityWatch settings (`category_sets` + `active_set_ids`, or legacy
`classes`); without that table the embedded defaults apply. Children match
windows with a regex rule on `app` and/or `title`, inherit color and
productivity score from their parent, and `data.ignore = true` drops matching
time from Focustime's totals. `Uncategorized` is the fallback for unmatched
windows; `config/config.toml` ships a commented example.

## Data

Everything lives in `~/.local/share/focustime/focustime.db`: merged window
intervals (`app`, `title`) and AFK intervals. Away time is masked out of all
totals at report time, so editing category rules reclassifies the whole history.
The `server` key in `[general]` is only used as the default ActivityWatch source
for `focustime migrate`.

## Update

```bash
omarchy plugin update felixzsh.focustime
```

The plugin service detects the new version and reinstalls the matching binaries
automatically.

## Uninstall

```bash
~/.config/omarchy/plugins/felixzsh.focustime/uninstall.sh
omarchy plugin remove felixzsh.focustime
```

`uninstall.sh` removes the watcher and its unit; `--purge` also removes
`~/.config/focustime` and the Focustime database. ActivityWatch data in
`~/.local/share/activitywatch` is left untouched.

## Credits

Focustime's data model and category rules are inspired by
[ActivityWatch](https://activitywatch.net); `focustime migrate` can import
existing ActivityWatch data.
