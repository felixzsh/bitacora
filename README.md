# Focustime

Where your time goes on Omarchy, powered by ActivityWatch.

Focustime is an Omarchy shell plugin plus a small Rust watcher. It tracks the
focused Hyprland window and idle time, stores them in an ActivityWatch server
that Focustime installs and manages for you, and shows focused time per app and
category in the bar, with a panel containing today's categories, a sunburst
chart, top apps, a day timeline, a 7-day trend and insight cards.

## Install

```bash
omarchy plugin add https://github.com/felixzsh/focustime.git --enable
```

That is the only command. On first load the plugin sets itself up: the bar
shows **Setting up Focustime** for a few seconds and then the widget is ready.

It installs two prebuilt binaries for `x86_64` and `aarch64`, verified against
the release `SHA256SUMS`:

- `focustime` → `~/.local/bin/focustime`: watcher for Hyprland windows and idle.
- `aw-server-rust` → `~/.local/share/focustime/bin/aw-server-rust`: ActivityWatch
  storage server, built from the commit pinned by the latest ActivityWatch
  release (MPL-2.0, see [Credits](#credits)).

It also writes `~/.config/focustime/config.toml` if missing and enables the
user units `focustime-server.service` and `focustime-watcher.service`.

An ActivityWatch server already answering on `http://127.0.0.1:5600` is reused,
along with its data in `~/.local/share/activitywatch`. Use
`AW_SERVER_BIN=/path/to/aw-server` to point to a specific server binary.

If setup fails, the panel shows the error with a **Retry** button. The manual
installer is `~/.config/omarchy/plugins/felixzsh.focustime/install.sh`.

## Use

- Left click: open or close the panel
- Right click: toggle icon-only mode
- In the panel: **Day | Week | Month** and the arrows pick the chart range;
  click a bar to filter categories, apps and insights to that hour/day, click
  it again to clear the filter. The sunburst shows parent categories in its
  inner ring and children in the outer ring; click a parent to filter Apps
  to all its children, or click a child to filter that child (click again to
  clear). Click an app in **Apps** to see only that app's **Titles**
  (a tag with `×` clears it). Use the **Apps** dropdown to switch the right
  column to **Titles** or **Day by hour** (a horizontal stacked timeline for
  the 24 hours of the day), and back. Click a colored block in **Day by hour**
  to filter apps and insights to that hour and category (click it again to
  clear). The two cards under the chart page insights
  automatically every 20 seconds, and the `‹` `›` buttons move them by hand;
  the yesterday comparison turns green
  with `+` when today is higher and red with `-` when lower.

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

Categories can be defined in ActivityWatch (Web UI or `/api/0/settings`) or
locally in `config.toml` under a `[categories]` table using the same shape as
ActivityWatch settings (`category_sets` + `active_set_ids`, or legacy
`classes`). When `[categories]` is present in the file it overrides the server
settings. Children match windows with a regex rule on `app` and/or `title`,
inherit color and productivity score from their parent, and `data.ignore = true`
drops matching time from Focustime's totals. `Uncategorized` is the fallback
for unmatched windows; `config/config.toml` ships a commented example.

## Data

Focustime writes the standard buckets `aw-watcher-window_<host>` and
`aw-watcher-afk_<host>` in ActivityWatch, so ActivityWatch tools can read them
too. Away time is masked out of all totals.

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

`uninstall.sh` removes the watcher, units and downloaded `aw-server-rust`;
`--purge` also removes `~/.config/focustime`. ActivityWatch data stays in
`~/.local/share/activitywatch`.

## Credits

Focustime reuses [ActivityWatch](https://activitywatch.net)'s
[`aw-server-rust`](https://github.com/ActivityWatch/aw-server-rust) (MPL-2.0) as
its storage server. The binary is built unmodified from the commit pinned by the
latest ActivityWatch release; its license and resolved version are published
with every Focustime release (`aw-server-rust-LICENSE`, `versions.json`).
