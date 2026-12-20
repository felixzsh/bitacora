#!/usr/bin/env bash
# Stops and removes Activity Tracker's user units and binary.
# Keeps config and ActivityWatch data unless --purge is passed.
set -euo pipefail

BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
BIN="$BIN_DIR/activity-tracker"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/activity-tracker"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
WATCHER_UNIT="activity-tracker-watcher.service"
SERVER_UNIT="activity-tracker-server.service"

systemctl --user disable --now "$WATCHER_UNIT" 2>/dev/null || true
systemctl --user disable --now "$SERVER_UNIT" 2>/dev/null || true
rm -f "$UNIT_DIR/$WATCHER_UNIT" "$UNIT_DIR/$SERVER_UNIT"
systemctl --user daemon-reload 2>/dev/null || true
rm -f "$BIN"

if [[ ${1:-} == "--purge" ]]; then
  rm -rf "$CONFIG_DIR"
  echo "Removed config directory $CONFIG_DIR"
fi

echo "Removed Activity Tracker watcher and units."
echo "ActivityWatch data stays in ~/.local/share/activitywatch unless deleted."
echo "The aw-server package (e.g. aw-server-rust-git) was not removed."
