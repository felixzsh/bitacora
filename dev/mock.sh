#!/usr/bin/env bash
# Toggles Focustime's mock report for UI work. Only available when the plugin
# installed in Omarchy points to a local checkout (not a GitHub install).
set -euo pipefail

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PLUGIN_ID="felixzsh.focustime"
PLUGIN_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/omarchy/plugins/$PLUGIN_ID"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/focustime"
MARKER="$CONFIG_DIR/mock-report.json"
FIXTURE="$REPO_DIR/tests/fixtures/report.json"

usage() {
  cat <<'EOF'
Usage: dev/mock.sh [on|off|toggle|status]

  on      show tests/fixtures/report.json as the panel's report
  off     return to the real ActivityWatch report
  toggle  switch between both
  status  show whether mock mode is active and where the plugin points
EOF
}

fail() {
  echo "mock: $*" >&2
  exit 1
}

# A local install is either a symlink to the checkout, or a clone whose origin
# is a local directory rather than a remote host such as GitHub.
is_local_install() {
  [[ -e "$PLUGIN_DIR" ]] || return 1
  if [[ -L "$PLUGIN_DIR" ]]; then
    return 0
  fi
  [[ -d "$PLUGIN_DIR/.git" ]] || return 1
  local origin
  origin="$(git -C "$PLUGIN_DIR" remote get-url origin 2>/dev/null)" || return 1
  case "$origin" in
    *github.com* | *gitlab.com* | *codeberg.org* | *://*)
      if [[ "$origin" != file://* ]]; then
        return 1
      fi
      ;;
  esac
  origin="${origin#file://}"
  [[ -d "$origin" ]]
}

require_local_install() {
  if [[ ! -e "$PLUGIN_DIR" ]]; then
    fail "$PLUGIN_ID is not installed at $PLUGIN_DIR"
  fi
  if ! is_local_install; then
    fail "mock mode is only available when $PLUGIN_ID is installed from a local checkout (not GitHub)."
  fi
}

action="${1:-status}"
case "$action" in
  on)
    require_local_install
    [[ -f "$FIXTURE" ]] || fail "missing fixture: $FIXTURE"
    mkdir -p "$CONFIG_DIR"
    cp "$FIXTURE" "$MARKER"
    echo "Mock mode ON (${MARKER}). Open the panel to see the sample data."
    ;;
  off)
    rm -f "$MARKER"
    echo "Mock mode OFF. Open the panel to see real ActivityWatch data."
    ;;
  toggle)
    if [[ -f "$MARKER" ]]; then
      "$0" off
    else
      "$0" on
    fi
    ;;
  status)
    if [[ ! -e "$PLUGIN_DIR" ]]; then
      echo "plugin: not installed at $PLUGIN_DIR"
    elif is_local_install; then
      echo "plugin: local install ($PLUGIN_DIR)"
    else
      echo "plugin: non-local install ($PLUGIN_DIR); mock mode unavailable"
    fi
    if [[ -f "$MARKER" ]]; then
      echo "mock: ON ($MARKER)"
    else
      echo "mock: OFF"
    fi
    ;;
  -h | --help | help)
    usage
    ;;
  *)
    usage >&2
    exit 2
    ;;
esac
