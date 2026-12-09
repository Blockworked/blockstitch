#!/usr/bin/env bash
# Record the host rows shown per block and the selected row's action.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
log="$(QT_QUICK_CONTROLS_STYLE=Basic "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" \
    "$here/../qml/tst_BlockMenu.qml" BlockMenu::test_hostEntriesFollowTheirWhen)"
printf '%s\n' "$log" | sed -n 's/.*PARITY-HOST-MENU //p' |
    python3 -m json.tool > "$here/fixtures/menu/host.json"
