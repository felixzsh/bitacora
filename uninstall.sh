#!/usr/bin/env bash
# Stops and removes Focustime's user units and watcher binary.
# Keeps config and the Focustime database unless --purge is passed.
set -euo pipefail

BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
BIN="$BIN_DIR/focustime"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/focustime"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/focustime"
WATCHER_UNIT="focustime-watcher.service"
LEGACY_SERVER_UNIT="focustime-server.service"

systemctl --user disable --now "$WATCHER_UNIT" 2>/dev/null || true
systemctl --user disable --now "$LEGACY_SERVER_UNIT" 2>/dev/null || true
rm -f "$UNIT_DIR/$WATCHER_UNIT" "$UNIT_DIR/$LEGACY_SERVER_UNIT"
systemctl --user daemon-reload 2>/dev/null || true
rm -f "$BIN"
rm -rf "$DATA_DIR/bin"

if [[ ${1:-} == "--purge" ]]; then
  rm -rf "$CONFIG_DIR"
  rm -f "$DATA_DIR/focustime.db" "$DATA_DIR/focustime.db-wal" \
    "$DATA_DIR/focustime.db-shm"
  echo "Removed config directory $CONFIG_DIR and Focustime database"
fi

echo "Removed Focustime watcher and units."
echo "Focustime data stays in $DATA_DIR unless --purge is passed."
echo "ActivityWatch data in ~/.local/share/activitywatch was not touched."
