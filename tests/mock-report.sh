#!/usr/bin/env bash
# Emits a mock report for look-plugin previews and mock mode.
set -euo pipefail
exec python3 "$(cd "$(dirname "$0")" && pwd)/mock_report.py" "$@"
