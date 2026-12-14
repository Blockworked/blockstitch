#!/usr/bin/env bash
# Record the edits at boolean sockets and the values left behind during a drag.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
log="$(QT_QPA_PLATFORM=offscreen QT_QUICK_CONTROLS_STYLE=Basic "$here/../qml/run.sh" \
    "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/value/tst_BooleanSlotTrace.qml")" ||
    { printf '%s\n' "$log" >&2; exit 1; }
printf '%s\n' "$log" | sed -n 's/.*PARITY-BOOLEAN-SLOT //p' |
    python3 -m json.tool > "$here/fixtures/value/boolean-slot.json"
