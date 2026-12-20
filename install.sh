#!/usr/bin/env bash
# Installs Bitacora: Rust watcher, config and systemd user units.
# Requires aw-server-rust to be installed already (see README).
# Idempotent; safe to re-run after `git pull`.
set -euo pipefail

PLUGIN_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
BIN="$BIN_DIR/bitacora"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/bitacora"
CONFIG_FILE="$CONFIG_DIR/config.toml"
CATEGORIES_FILE="$CONFIG_DIR/categories.json"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
SERVER_UNIT="bitacora-server.service"
WATCHER_UNIT="bitacora-watcher.service"

say() { printf '\033[1m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[33mwarning:\033[0m %s\n' "$*" >&2; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

command -v cargo >/dev/null 2>&1 \
  || die "cargo is required to build the watcher (install rust first)"
command -v systemctl >/dev/null 2>&1 || die "systemd is required"

# --- ActivityWatch server (aw-server-rust) --------------------------------
# Expected to be installed already (see README, Requisitos). Fail early
# with a clear message instead of trying to install packages.
SERVER_BIN="${AW_SERVER_BIN:-}"
if [[ -z "$SERVER_BIN" ]]; then
  SERVER_BIN="$(command -v aw-server-rust || command -v aw-server || true)"
fi
if [[ -z "$SERVER_BIN" ]]; then
  for candidate in "$BIN_DIR/aw-server" "$BIN_DIR/aw-server-rust"; do
    if [[ -x "$candidate" ]]; then
      SERVER_BIN="$candidate"
      break
    fi
  done
fi
if [[ -z "$SERVER_BIN" ]]; then
  die "falta un servidor de ActivityWatch (aw-server o aw-server-rust). Instala ActivityWatch desde https://activitywatch.net/downloads/ o indica su ruta con AW_SERVER_BIN=/ruta/al/binario"
fi
if [[ ! -x "$SERVER_BIN" ]]; then
  die "el servidor de ActivityWatch no es ejecutable o no existe: $SERVER_BIN"
fi

say "Building bitacora"
cargo build --release --manifest-path "$PLUGIN_DIR/watcher/Cargo.toml"
install -Dm755 "$PLUGIN_DIR/watcher/target/release/bitacora" "$BIN"

# --- Config ----------------------------------------------------------------
mkdir -p "$CONFIG_DIR"
if [[ ! -f "$CONFIG_FILE" ]]; then
  install -m 644 "$PLUGIN_DIR/config/config.toml" "$CONFIG_FILE"
  say "Wrote default config to $CONFIG_FILE"
else
  say "Keeping existing config at $CONFIG_FILE"
fi
if [[ ! -f "$CATEGORIES_FILE" ]]; then
  install -m 644 "$PLUGIN_DIR/config/categories.json" "$CATEGORIES_FILE"
  say "Wrote default categories to $CATEGORIES_FILE"
else
  say "Keeping existing categories at $CATEGORIES_FILE"
fi

# --- systemd user units ----------------------------------------------------
mkdir -p "$UNIT_DIR"

server_running=false
if command -v curl >/dev/null 2>&1 \
    && curl -sf --max-time 2 http://127.0.0.1:5600/api/0/info >/dev/null 2>&1; then
  server_running=true
fi

if "$server_running"; then
  say "An ActivityWatch server already answers on :5600; leaving it alone"
  rm -f "$UNIT_DIR/$SERVER_UNIT"
  wants_line=""
else
  say "Writing $SERVER_UNIT"
  cat > "$UNIT_DIR/$SERVER_UNIT" <<EOF
[Unit]
Description=ActivityWatch server for Bitacora
After=network.target

[Service]
Type=simple
ExecStart="$SERVER_BIN"
Restart=on-failure
RestartSec=3

[Install]
WantedBy=default.target
EOF
  wants_line="Wants=$SERVER_UNIT
After=graphical-session.target $SERVER_UNIT"
fi

say "Writing $WATCHER_UNIT"
cat > "$UNIT_DIR/$WATCHER_UNIT" <<EOF
[Unit]
Description=Bitacora watcher (Hyprland windows + idle)
After=graphical-session.target
${wants_line}
StartLimitIntervalSec=60
StartLimitBurst=10

[Service]
Type=simple
ExecStart="$BIN" watch --config "$CONFIG_FILE"
Restart=on-failure
RestartSec=5
Nice=5

[Install]
WantedBy=default.target
EOF

systemctl --user daemon-reload
if ! "$server_running"; then
  systemctl --user enable --now "$SERVER_UNIT"
fi
systemctl --user enable --now "$WATCHER_UNIT"

say "Installed"
echo "  binary     : $BIN"
echo "  config     : $CONFIG_FILE"
echo "  categories : $CATEGORIES_FILE"
echo "  logs   : journalctl --user -u $WATCHER_UNIT -f"
echo "  status : systemctl --user status $WATCHER_UNIT"
if [[ -n "$SERVER_BIN" ]]; then
  echo "  server : $SERVER_BIN"
fi
