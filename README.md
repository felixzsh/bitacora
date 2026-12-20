# Bitacora

Where your time goes on Omarchy, powered by ActivityWatch.

Bitacora is an Omarchy shell plugin plus a small Rust watcher. It tracks the
focused Hyprland window and idle time, sends the data to ActivityWatch, and
shows focused time per app and category in the bar, with a panel containing
today's categories, top apps, a day timeline, a 7-day trend and quick insights.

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
`~/.config/bitacora/config.toml` and `categories.json` if missing, and enables
systemd user units for the watcher and, if no server is already answering on
`http://127.0.0.1:5600`, for the ActivityWatch server.

## Use

- Left click: open or close the panel
- Right click: toggle icon-only mode
- In the panel: **Day | Week | Month** and the arrows pick the chart range;
  click a bar to filter categories, apps and insights to that hour/day, click
  it again to clear the filter; click a ring slice to filter Top apps to that
  category (click again to clear)
- Gear button (top-right of **By category**): switches the whole panel to a
  visual category editor for ActivityWatch's real categories. It supports
  multiple category sets, nested categories, regex rules (case sensitivity,
  app/title fields, priority), colors, productivity scores, restore defaults
  and JSON import/export. The top-left arrow returns to the main panel. Changes
  are saved to ActivityWatch's own settings, not to Bitacora's
  `categories.json`.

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

Categories for Bitacora's report live in `~/.config/bitacora/categories.json`
(it uses ActivityWatch's official category export format). They are separate
from ActivityWatch's own categories, which the panel's gear editor reads and
writes through the ActivityWatch server. Category changes apply on the next
refresh.

```json
{
  "id": "bitacora",
  "categories": [
    {
      "name": ["Development"],
      "rule": {
        "type": "regex",
        "regex": "^(code|zed|neovim)$|github|gitlab",
        "ignore_case": true,
        "priority": 50,
        "select_keys": ["app", "title"]
      },
      "data": { "color": "#7aa2f7" }
    },
    {
      "name": ["Uncategorized"],
      "rule": { "type": "none" },
      "data": { "color": "#8a8a8a" }
    }
  ]
}
```

- `name` is the category path; Bitacora uses the joined path (e.g. `Work>Programming`)
  as the category name.
- `rule.type` is `regex` or `none`. Patterns use Rust regex syntax;
  `ignore_case` makes matching case-insensitive.
- `select_keys` controls which event fields are tested: `app` (window
  class) and/or `title` (window title). Omit it to test both.
- If several categories match, the highest explicit integer `priority`
  (or `weight`) wins, otherwise the deepest `name` path; ties keep file order.
- `data.color` sets the ring slice color. Bitacora also supports an optional
  `data.ignore: true` extension to exclude a category's time from totals
  (ActivityWatch ignores unknown fields); AFK time is always excluded.
- The category named `Uncategorized` (normally with `rule.type = "none"`) is the
  fallback for unmatched windows; if absent, a built-in one is used. A fuller
  example ships in `config/categories.json`.

This file has the same shape as ActivityWatch's category export
(`{ "id", "categories" }`), so you can import it in ActivityWatch's settings
today or sync it later; Bitacora does not read ActivityWatch's own copy yet.

## Data

ActivityWatch stays in charge of storage. Bitacora writes the standard buckets
`aw-watcher-window_<host>` and `aw-watcher-afk_<host>`, so ActivityWatch tools
and queries can read them too.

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
