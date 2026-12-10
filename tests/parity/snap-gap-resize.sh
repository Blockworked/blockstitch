#!/usr/bin/env bash
# Record the zoomed snap preview, drop position and edit as a target mouth grows.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
log="$(QT_QUICK_CONTROLS_STYLE=Basic "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" \
    "$here/../qml/tst_DropHandoff.qml" DropHandoff::test_snap_gap_resize_during_drag)"
printf '%s\n' "$log" | sed -n 's/.*PARITY-SNAP-GAP-RESIZE //p' |
    python3 -m json.tool > "$here/fixtures/drag/snap-gap-resize.json"
