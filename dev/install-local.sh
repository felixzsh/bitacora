#!/usr/bin/env bash
# Links this checkout as the local Omarchy plugin and installs the watcher
# from source, so the plugin points at this repo instead of GitHub releases.
set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ID="felixzsh.focustime"
OLD_ID="felixzsh.bitacora"
PLUGINS_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/omarchy/plugins"
LINK="$PLUGINS_DIR/$ID"

say() { printf '\033[1m==>\033[0m %s\n' "$*"; }
die() { printf 'error: %s\n' "$*" >&2; exit 1; }

mkdir -p "$PLUGINS_DIR"

# Install the binary before linking the plugin so its Service.qml finds a
# matching version on load and does not start a concurrent self-install.
say "Installing watcher from source"
FOCUSTIME_FROM_SOURCE=1 "$REPO/install.sh"

if [[ -e "$PLUGINS_DIR/$OLD_ID" || -L "$PLUGINS_DIR/$OLD_ID" ]]; then
  say "Removing old $OLD_ID install"
  omarchy plugin remove "$OLD_ID" --yes
fi

if [[ -L "$LINK" ]]; then
  if [[ "$(readlink -f "$LINK")" != "$REPO" ]]; then
    die "$LINK points to $(readlink "$LINK"); remove it first"
  fi
  say "Already linked: $LINK -> $REPO"
elif [[ -e "$LINK" ]]; then
  die "$LINK exists and is not a symlink; remove it first"
else
  ln -s "$REPO" "$LINK"
  say "Linked $LINK -> $REPO"
fi

omarchy-shell shell rescanPlugins >/dev/null
discovered=0
for ((attempt = 0; attempt < 40; attempt++)); do
  if omarchy plugin list --json \
      | jq -e --arg id "$ID" 'any(.[]; .id == $id)' >/dev/null; then
    discovered=1
    break
  fi
  sleep 0.05
done
(( discovered )) || die "plugin $ID was not discovered after rescanPlugins"

omarchy plugin enable "$ID" right
say "Done"
