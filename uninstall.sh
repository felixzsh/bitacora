#!/usr/bin/env bash
# Stops and removes Focustime's user units, its watcher binary and the
# ActivityWatch server binary downloaded by install.sh.
# Keeps config and ActivityWatch data unless --purge is passed.
set -euo pipefail

BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
BIN="$BIN_DIR/focustime"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/focustime"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
SERVER_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/focustime"
WATCHER_UNIT="focustime-watcher.service"
SERVER_UNIT="focustime-server.service"

systemctl --user disable --now "$WATCHER_UNIT" 2>/dev/null || true
systemctl --user disable --now "$SERVER_UNIT" 2>/dev/null || true
rm -f "$UNIT_DIR/$WATCHER_UNIT" "$UNIT_DIR/$SERVER_UNIT"
systemctl --user daemon-reload 2>/dev/null || true
rm -f "$BIN"
rm -rf "$SERVER_DIR"

if [[ ${1:-} == "--purge" ]]; then
  rm -rf "$CONFIG_DIR"
  echo "Removed config directory $CONFIG_DIR"
fi

echo "Removed Focustime watcher, units and any downloaded server binary."
echo "ActivityWatch data stays in ~/.local/share/activitywatch unless deleted."
echo "A system-installed ActivityWatch (e.g. aw-server from AUR) was not removed."
