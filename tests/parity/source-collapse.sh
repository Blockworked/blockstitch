#!/usr/bin/env bash
# Record the edit and collapsed source mouth after a block drop.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
log="$(QT_QUICK_CONTROLS_STYLE=Basic "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" \
    "$here/../qml/tst_DropHandoff.qml" DropHandoff::test_release_preserves_source_collapse)"
printf '%s\n' "$log" | sed -n 's/.*PARITY-SOURCE-COLLAPSE //p' |
    python3 -c 'import json,sys; rows=[json.loads(line) for line in sys.stdin]; assert len(rows)==2; print(json.dumps(rows, indent=4))' \
    > "$here/fixtures/drag/source-collapse.json"
