#!/usr/bin/env bash
# Installs Focustime: prebuilt watcher and ActivityWatch server, config and
# systemd user units. Idempotent; safe to re-run after `omarchy plugin update`.
# Set FOCUSTIME_FROM_SOURCE=1 to build the watcher with cargo instead of
# downloading it from the release. Set AW_SERVER_BIN=/path/to/binary to force
# a specific ActivityWatch server.
set -euo pipefail

PLUGIN_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
BIN="$BIN_DIR/focustime"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/focustime"
CONFIG_FILE="$CONFIG_DIR/config.toml"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
SERVER_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/focustime/bin"
SERVER_UNIT="focustime-server.service"
WATCHER_UNIT="focustime-watcher.service"
REPO="${FOCUSTIME_REPO:-felixzsh/focustime}"
SERVER_URL="http://127.0.0.1:5600"

say() { printf '\033[1m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[33mwarning:\033[0m %s\n' "$*" >&2; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

command -v systemctl >/dev/null 2>&1 || die "systemd is required"

# Serialize concurrent runs (plugin auto-setup and a manual install.sh).
CACHE_DIR="${XDG_CACHE_HOME:-$HOME/.cache}/focustime"
mkdir -p "$CACHE_DIR"
if command -v flock >/dev/null 2>&1; then
  exec 9>"$CACHE_DIR/install.lock"
  flock -w 180 9 || die "another Focustime install is still running"
fi

# --- Plugin version and release ---------------------------------------------
VERSION="$(sed -n 's/^[[:space:]]*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' \
  "$PLUGIN_DIR/manifest.json" | head -n1)"
[[ -n "$VERSION" ]] || die "could not read version from $PLUGIN_DIR/manifest.json"
RELEASE_BASE="https://github.com/$REPO/releases/download/v$VERSION"

case "$(uname -m)" in
  x86_64|amd64) ARCH="x86_64" ;;
  aarch64|arm64) ARCH="aarch64" ;;
  *) ARCH="" ;;
esac

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

fetch() { # url dest
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL --retry 3 --connect-timeout 10 -o "$2" "$1"
  elif command -v wget >/dev/null 2>&1; then
    wget -q -T 15 -O "$2" "$1"
  else
    die "curl or wget is required to download release binaries"
  fi
}

# SHA256SUMS is optional: when present, every downloaded asset is verified.
# Fetched lazily so a no-op run never touches the network.
CHECKSUMS=""
ensure_checksums() {
  [[ -n "$CHECKSUMS" ]] && return 0
  local file="$TMP_DIR/SHA256SUMS"
  if fetch "$RELEASE_BASE/SHA256SUMS" "$file" 2>/dev/null; then
    CHECKSUMS="$file"
    return 0
  fi
  return 1
}

verify_file() { # asset-name path
  local expected actual
  ensure_checksums || return 0
  [[ -f "$CHECKSUMS" ]] || return 0
  expected="$(awk -v f="$1" '$2 == f || $2 == "*" f { print $1; exit }' "$CHECKSUMS")"
  if [[ -z "$expected" ]]; then
    warn "no checksum for $1; skipping verification"
    return 0
  fi
  if ! command -v sha256sum >/dev/null 2>&1; then
    warn "sha256sum not found; skipping verification of $1"
    return 0
  fi
  actual="$(sha256sum "$2" | awk '{ print $1 }')"
  [[ "$actual" == "$expected" ]] \
    || die "checksum mismatch for $1 (expected $expected, got $actual)"
}

download_asset() { # asset-name dest
  local name="$1" dest="$2" tmp
  tmp="$(mktemp -p "$TMP_DIR")"
  if ! fetch "$RELEASE_BASE/$name" "$tmp" 2>/dev/null; then
    rm -f "$tmp"
    return 1
  fi
  verify_file "$name" "$tmp"
  install -Dm755 "$tmp" "$dest"
  rm -f "$tmp"
}

# --- Watcher binary ---------------------------------------------------------
build_watcher_from_source() {
  command -v cargo >/dev/null 2>&1 \
    || die "cargo is required to build focustime from source; install rust first"
  say "Building focustime from source"
  # Keep build artifacts outside the plugin directory: Omarchy's shell watches
  # ~/.config/omarchy/plugins recursively and reloads local plugins on changes.
  local target_dir="$CACHE_DIR/cargo-target"
  mkdir -p "$target_dir"
  CARGO_TARGET_DIR="$target_dir" cargo build --release \
    --manifest-path "$PLUGIN_DIR/watcher/Cargo.toml"
  install -Dm755 "$target_dir/release/focustime" "$BIN"
}

install_watcher() {
  if [[ "${FOCUSTIME_FROM_SOURCE:-0}" == 1 ]]; then
    build_watcher_from_source
    return
  fi
  if [[ -x "$BIN" && "$("$BIN" version 2>/dev/null || true)" == "focustime $VERSION" ]]; then
    say "focustime $VERSION already installed at $BIN"
    return
  fi
  if [[ -n "$ARCH" ]]; then
    say "Downloading focustime $VERSION ($ARCH)"
    if download_asset "focustime-linux-$ARCH" "$BIN"; then
      say "Installed focustime $VERSION at $BIN"
      return
    fi
    warn "could not download focustime-linux-$ARCH from release v$VERSION"
  else
    warn "unsupported architecture: $(uname -m)"
  fi
  if command -v cargo >/dev/null 2>&1; then
    build_watcher_from_source
  else
    die "no prebuilt focustime for this system and cargo is not installed"
  fi
}

install_watcher

# --- ActivityWatch server (aw-server-rust) ----------------------------------
server_answers() {
  if command -v curl >/dev/null 2>&1; then
    curl -sf --max-time 2 "$SERVER_URL/api/0/info" >/dev/null 2>&1
  elif command -v wget >/dev/null 2>&1; then
    wget -q -T 2 -O /dev/null "$SERVER_URL/api/0/info" >/dev/null 2>&1
  else
    return 1
  fi
}

server_running=false
if server_answers; then
  server_running=true
fi

SERVER_BIN=""
resolve_server() {
  local candidate
  if [[ -n "${AW_SERVER_BIN:-}" ]]; then
    [[ -x "$AW_SERVER_BIN" ]] || die "AW_SERVER_BIN is not executable: $AW_SERVER_BIN"
    SERVER_BIN="$AW_SERVER_BIN"
    return
  fi
  for candidate in \
      "$(command -v aw-server-rust || true)" \
      "$(command -v aw-server || true)" \
      "$BIN_DIR/aw-server" \
      "$BIN_DIR/aw-server-rust" \
      "$SERVER_DIR/aw-server-rust"; do
    if [[ -n "$candidate" && -x "$candidate" ]]; then
      SERVER_BIN="$candidate"
      return
    fi
  done
  # A server already answering on :5600 does not need a binary from us.
  [[ "$server_running" == true ]] && return
  if [[ -n "$ARCH" ]]; then
    say "Downloading aw-server-rust ($ARCH)"
    if download_asset "aw-server-rust-linux-$ARCH" "$SERVER_DIR/aw-server-rust"; then
      SERVER_BIN="$SERVER_DIR/aw-server-rust"
      return
    fi
    warn "could not download aw-server-rust-linux-$ARCH from release v$VERSION"
  fi
  die "could not download the bundled aw-server-rust and no ActivityWatch server was found; check your network, or install ActivityWatch from https://activitywatch.net/downloads/ or set AW_SERVER_BIN=/path/to/binary"
}

resolve_server

# --- Config -----------------------------------------------------------------
mkdir -p "$CONFIG_DIR"
if [[ ! -f "$CONFIG_FILE" ]]; then
  install -m 644 "$PLUGIN_DIR/config/config.toml" "$CONFIG_FILE"
  say "Wrote default config to $CONFIG_FILE"
else
  say "Keeping existing config at $CONFIG_FILE"
fi

# --- systemd user units -----------------------------------------------------
mkdir -p "$UNIT_DIR"

if "$server_running"; then
  say "An ActivityWatch server already answers on :5600; leaving it alone"
  # Keep the unit if it is the one running the server; otherwise remove ours.
  if ! systemctl --user is-active --quiet "$SERVER_UNIT" 2>/dev/null; then
    rm -f "$UNIT_DIR/$SERVER_UNIT"
  fi
  wants_line=""
  after_server=""
else
  say "Writing $SERVER_UNIT"
  cat > "$UNIT_DIR/$SERVER_UNIT" <<EOF
[Unit]
Description=ActivityWatch server for Focustime
After=network.target

[Service]
Type=simple
ExecStart="$SERVER_BIN"
Restart=on-failure
RestartSec=3

[Install]
WantedBy=default.target
EOF
  wants_line="Wants=$SERVER_UNIT"
  after_server=" $SERVER_UNIT"
fi

say "Writing $WATCHER_UNIT"
cat > "$UNIT_DIR/$WATCHER_UNIT" <<EOF
[Unit]
Description=Focustime watcher (Hyprland windows + idle)
After=graphical-session.target omarchy-hyprland.service${after_server}
PartOf=graphical-session.target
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
WantedBy=graphical-session.target
EOF

systemctl --user daemon-reload
if ! "$server_running"; then
  systemctl --user enable --now "$SERVER_UNIT"
fi
# Reenable so the unit leaves default.target and joins graphical-session.target.
systemctl --user disable "$WATCHER_UNIT" >/dev/null 2>&1 || true
systemctl --user enable --now "$WATCHER_UNIT"
systemctl --user restart "$WATCHER_UNIT"

say "Installed"
echo "  binary : $BIN"
echo "  config : $CONFIG_FILE"
echo "  logs   : journalctl --user -u $WATCHER_UNIT -f"
echo "  status : systemctl --user status $WATCHER_UNIT"
if [[ -n "$SERVER_BIN" ]]; then
  echo "  server : $SERVER_BIN"
fi
