#!/usr/bin/env bash
# Emits the canned report for UI screenshots (see look plugin).
set -euo pipefail
cat "$(dirname "$0")/fixtures/report.json"
