# Focustime

Where your time goes on Omarchy, powered by ActivityWatch.

Focustime is an Omarchy shell plugin plus a small Rust watcher. It tracks the
focused Hyprland window and idle time, stores them in an ActivityWatch server
that Focustime installs and manages for you, and shows focused time per app and
category in the bar, with a panel containing
today's categories (the sunburst center shows total time and the weighted
productivity score, hover it for its tooltip), top apps, a day timeline, a 7-day trend and rotating
quick insight cards (longest session, switches, peak hour, top app/category/title,
change vs yesterday, last 7 days, active days, busiest day, away time).

## Requirements

- Omarchy (Hyprland)
- `curl` or `wget` (to download the release binaries)

That's all. No Rust toolchain, no ActivityWatch install, no AUR packages: every
Focustime release ships prebuilt binaries for `x86_64` and `aarch64`, and
`install.sh` sets up everything Focustime needs by itself.

- **Watcher:** `focustime`, installed to `~/.local/bin/focustime`.
- **Server:** the ActivityWatch `aw-server-rust` binary, downloaded to
  `~/.local/share/focustime/bin/aw-server-rust` and run as a systemd user
  service. Focustime's release workflow builds it from the exact commit of
  `aw-server-rust` pinned by the latest stable ActivityWatch release, so it
  stays in sync without you installing anything.
- **Watchers:** Focustime has its own window and AFK watcher, so ActivityWatch's
  own watchers are not needed either.

If an ActivityWatch server is already answering on `http://127.0.0.1:5600`,
Focustime uses it instead of starting its own. Point to a specific binary with
`AW_SERVER_BIN=/path/to/aw-server`.

## Install

```bash
omarchy plugin add https://github.com/felixzsh/focustime.git --enable
```

That is the only command. When the plugin loads, its service checks that the
watcher binary matches the plugin version and, if it is missing or outdated,
runs its bundled `install.sh` automatically. The bar shows **Setting up
Focustime** until it finishes; no terminal, `sudo` or Rust toolchain is needed.

The installer downloads the prebuilt watcher and the bundled ActivityWatch
server, creates `~/.config/focustime/config.toml` if missing, and enables the
systemd user units for both. Each download is verified against the release
`SHA256SUMS`, and re-running is idempotent (it skips binaries already at the
plugin version). If automatic setup fails after a few retries, the panel shows
the error with a **Retry** button.

To run the installer by hand (for example after a failed setup):

```bash
~/.config/omarchy/plugins/felixzsh.focustime/install.sh
```

If a release has no binary for your architecture, or you prefer to compile it,
set `FOCUSTIME_FROM_SOURCE=1` to build the watcher with `cargo`.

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

There is no local categories file. Focustime only reads the active categories
from ActivityWatch's server settings (`/api/0/settings`). Categories are
managed by ActivityWatch, not Focustime: edit them in the ActivityWatch Web UI
or through the ActivityWatch REST API (`GET /api/0/settings`,
`POST /api/0/settings/<key>`):

- Supports `category_sets` with `active_set_ids` (first set wins, primary
  `tombstones` hide secondary names), legacy `classes`, and the shipped
  ActivityWatch defaults when nothing was saved yet.
- Focustime simplifies categories to two levels (parent and child):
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
- The optional `data.ignore: true` extension drops matching time from
  Focustime's totals. The AFK watcher is a global always-on companion: its
  intervals mask every source, not just the focused window. Interval sources
  are intersected with non-AFK time; count metrics are scaled by the active
  fraction (instantaneous ones are dropped while AFK).
- The category named `Uncategorized` is the fallback for unmatched windows.

## Data

ActivityWatch stays in charge of storage. Focustime writes the standard buckets
`aw-watcher-window_<host>` and `aw-watcher-afk_<host>`, so ActivityWatch tools
and queries can read them too. The AFK watcher always runs alongside window
tracking and masks all source data, so away time never counts as focused time.
Categories live in ActivityWatch's settings, not in Focustime's config.

## Update

```bash
omarchy plugin update felixzsh.focustime
```

The plugin service detects the new `manifest.json` version and reinstalls the
matching binaries automatically.

## Uninstall

```bash
~/.config/omarchy/plugins/felixzsh.focustime/uninstall.sh
omarchy plugin remove felixzsh.focustime
```

`uninstall.sh` also removes the downloaded `aw-server-rust` binary in
`~/.local/share/focustime`. `uninstall.sh --purge` also removes
`~/.config/focustime`. ActivityWatch data in `~/.local/share/activitywatch` is
left untouched.

## Credits

Focustime reuses [ActivityWatch](https://activitywatch.net)'s
[`aw-server-rust`](https://github.com/ActivityWatch/aw-server-rust) (MPL-2.0)
as its storage server instead of asking you to install ActivityWatch yourself.
The binary is built unmodified from the commit that the latest ActivityWatch
release pins in its `aw-server-rust` submodule; its license and resolved
version are published with every Focustime release (`aw-server-rust-LICENSE`,
`versions.json`). Focustime is not affiliated with the ActivityWatch project.

## Development

Releases are built by `.github/workflows/release.yml` on every published
release (tag `vX.Y.Z` must equal `manifest.json` `version`). It publishes the
watcher and `aw-server-rust` for `x86_64` and `aarch64`, resolving the
`aw-server-rust` commit from the `aw-server-rust` submodule of the latest
ActivityWatch release (recorded in `versions.json` next to the assets).
`workflow_dispatch` builds the same artifacts without publishing, optionally
with an `aw_tag` input.

The repo ships sample data in `tests/fixtures/report.json` and a generator in
`tests/mock-report.sh` that builds sample Day, Week and Month charts for the
selected period. Mock mode is only available when the installed plugin points
to a local checkout (not a GitHub install):

```bash
./dev/mock.sh on      # panel shows the sample data
./dev/mock.sh off     # back to real ActivityWatch data
./dev/mock.sh status  # check mode and plugin origin
```
