#!/usr/bin/env bash
# Record a drag that continues while an unrelated strand expands the canvas.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
log="$(QT_QUICK_CONTROLS_STYLE=Basic "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" \
    "$here/../qml/tst_DropHandoff.qml" DropHandoff::test_canvas_resize_during_drag)"
printf '%s\n' "$log" | sed -n 's/.*PARITY-DRAG-RESIZE //p' |
    python3 -c 'import json,sys; cases=[json.loads(line) for line in sys.stdin]; assert len(cases)==2; print(json.dumps(cases, indent=4))' > "$here/fixtures/drag/resize.json"
