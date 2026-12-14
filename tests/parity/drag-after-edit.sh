#!/usr/bin/env bash
# Record the edits at drag start and release without a host refresh.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
log="$(QT_QPA_PLATFORM=offscreen QT_QUICK_CONTROLS_STYLE=Basic "$here/../qml/run.sh" \
    "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/drag/tst_DragAfterEditTrace.qml")" ||
    { printf '%s\n' "$log" >&2; exit 1; }
printf '%s\n' "$log" | sed -n 's/.*PARITY-DRAG-AFTER-EDIT //p' |
    python3 -m json.tool > "$here/fixtures/drag/after-edit.json"
