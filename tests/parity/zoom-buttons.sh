#!/usr/bin/env bash
# Record the view transform after each canvas zoom button click.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
log="$(QT_QUICK_CONTROLS_STYLE=Basic "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" \
    "$here/../qml/tst_CanvasView.qml" CanvasView::test_zoom_buttons_keep_center_and_reset_origin)"
printf '%s\n' "$log" | sed -n 's/.*PARITY-ZOOM-BUTTONS //p' |
    python3 -m json.tool > "$here/fixtures/scroll-view/zoom-buttons.json"
