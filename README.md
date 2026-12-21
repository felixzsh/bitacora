# Bitacora

Where your time goes on Omarchy, powered by ActivityWatch.

Bitacora is an Omarchy shell plugin plus a small Rust watcher. It tracks the
focused Hyprland window and idle time, sends the data to ActivityWatch, and
shows focused time per app and category in the bar, with a panel containing
today's categories (the sunburst center shows total time and the weighted
productivity score, hover it for its tooltip), top apps, a day timeline, a 7-day trend and rotating
quick insight cards (longest session, switches, peak hour, top app/category/title,
change vs yesterday, last 7 days, active days, busiest day, away time).

## Requirements

- Omarchy (Hyprland)
- Rust (`cargo`) to build the watcher
- ActivityWatch installed and running — download it from
  <https://activitywatch.net/downloads/>. The Python or Rust server both work:
  Bitacora looks for `aw-server` or `aw-server-rust`, or you can point to it
  with `AW_SERVER_BIN=/path/to/aw-server`. Bitacora includes its own window and
  AFK watcher, so you do not need ActivityWatch's watchers running.

If no ActivityWatch server binary is found, `install.sh` stops and asks you to
install ActivityWatch first.

## Install

```bash
omarchy plugin add https://github.com/felixzsh/bitacora.git --enable
~/.config/omarchy/plugins/felixzsh.bitacora/install.sh
```

`install.sh` builds and installs the watcher (`~/.local/bin/bitacora`), creates
`~/.config/bitacora/config.toml` if missing, and enables systemd user units for
the watcher and, if no server is already answering on `http://127.0.0.1:5600`,
for the ActivityWatch server.

## Use

- Left click: open or close the panel
- Right click: toggle icon-only mode
- In the panel: **Day | Week | Month** and the arrows pick the chart range;
  click a bar to filter categories, apps and insights to that hour/day, click
  it again to clear the filter. The sunburst shows parent categories in its
  inner ring and children in the outer ring; click a parent to filter Top apps
  to all its children, or click a child to filter that child (click again to
  clear). Use the **Top apps** dropdown to switch the right column to **Top
  titles** or **Day by hour** (a horizontal stacked timeline for the 24 hours of
  the day), and back. The three cards under the chart rotate randomly every
  few seconds through a pool of insights; the yesterday comparison turns green
  with `+` when today is higher and red with `-` when lower.
- Gear button (top-right of **By category**): switches the whole panel to a
  visual category editor for ActivityWatch's real categories. It supports
  multiple category sets, parent + child categories (two levels), regex rules
  on children (case sensitivity, app/title fields, priority), colors,
  productivity scores, ignore in Bitacora totals, restore defaults and JSON
  import/export. The top-left arrow returns to the main panel. Changes are
  saved to ActivityWatch and apply to the panel on save.

## Configuration

`~/.config/bitacora/config.toml` holds general settings; restart
`bitacora-watcher.service` after changing `[general]`:

```toml
[general]
server = "http://127.0.0.1:5600"
poll_seconds = 1
heartbeat_seconds = 20
idle_seconds = 180
```

There is no local categories file. Bitacora reads the active categories
straight from ActivityWatch's server settings (`/api/0/settings`), the same
data the ActivityWatch WebUI edits. Edit them with the panel's gear editor or
with ActivityWatch itself:

- Supports `category_sets` with `active_set_ids` (first set wins, primary
  `tombstones` hide secondary names), legacy `classes`, and the shipped
  ActivityWatch defaults when nothing was saved yet.
- Bitacora simplifies categories to two levels (parent and child):
  - Parents group children, are created with no rule, and require color and a
    productivity score.
  - Children use a regex rule on `app` and/or `title` (`select_keys`),
    `ignore_case`, and optional integer `priority`; they inherit color and score
    from their parent by default.
  - Deeper ActivityWatch paths collapse to `Parent > Rest / Of / Path`.
- Rules otherwise follow ActivityWatch's format (`rule.type` `regex` or `none`,
  plus legacy root rules that already existed in ActivityWatch), and the deepest
  category path wins when no explicit integer `priority`/`weight` is set.
- `data.color` sets the category color (inherited from a parent when absent);
  `data.score` stores the productivity score.
- The optional `data.ignore: true` extension (the editor's "Ignore in Bitacora
  totals" toggle) drops matching time from Bitacora's totals; AFK time is
  always excluded.
- The category named `Uncategorized` is the fallback for unmatched windows.

## Data

ActivityWatch stays in charge of storage. Bitacora writes the standard buckets
`aw-watcher-window_<host>` and `aw-watcher-afk_<host>`, so ActivityWatch tools
and queries can read them too. Categories live in ActivityWatch's settings,
not in Bitacora's config.

## Update

```bash
omarchy plugin update felixzsh.bitacora
~/.config/omarchy/plugins/felixzsh.bitacora/install.sh
```

## Uninstall

```bash
~/.config/omarchy/plugins/felixzsh.bitacora/uninstall.sh
omarchy plugin remove felixzsh.bitacora
```

`uninstall.sh --purge` also removes `~/.config/bitacora`. ActivityWatch and its
data are left untouched.

## Development

The repo ships sample data in `tests/fixtures/report.json` and a generator in
`tests/mock-report.sh` that builds sample Day, Week and Month charts for the
selected period. Mock mode is only available when the installed plugin points
to a local checkout (not a GitHub install):

```bash
./dev/mock.sh on      # panel shows the sample data
./dev/mock.sh off     # back to real ActivityWatch data
./dev/mock.sh status  # check mode and plugin origin
```
