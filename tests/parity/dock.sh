#!/usr/bin/env bash
# Record tab, fold and resize gestures from Qt.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
log="$(QT_QUICK_CONTROLS_STYLE=Basic "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/dock/tst_DockTrace.qml")"
printf '%s\n' "$log" | sed -n 's/.*PARITY-DOCK //p' |
    python3 -m json.tool > "$here/fixtures/dock/trace.json"
