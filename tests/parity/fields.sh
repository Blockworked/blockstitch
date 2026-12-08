#!/usr/bin/env bash
# Record Qt's instruction edits for the GPUI field replay.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
log="$(QT_QUICK_CONTROLS_STYLE=Basic "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/fields/tst_FieldTrace.qml")"
printf '%s\n' "$log" | sed -n 's/.*PARITY-FIELDS //p' |
    python3 -m json.tool > "$here/fixtures/fields/trace.json"
