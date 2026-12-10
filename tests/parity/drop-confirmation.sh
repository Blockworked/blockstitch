#!/usr/bin/env bash
# Record animated branch drops from the Qt canvas.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
log="$(QT_QUICK_CONTROLS_STYLE=Basic "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" \
    "$here/../qml/tst_DropHandoff.qml" DropHandoff::test_detach_confirmation_does_not_reopen_source \
    DropHandoff::test_nested_drop_keeps_preview_position)"
printf '%s\n' "$log" | sed -n 's/.*PARITY-DROP-CONFIRMATION //p' |
    python3 -c 'import json,sys; rows=[json.loads(line) for line in sys.stdin]; assert len(rows)==5; print(json.dumps(rows, indent=4))' \
    > "$here/fixtures/drag/drop-confirmation.json"
