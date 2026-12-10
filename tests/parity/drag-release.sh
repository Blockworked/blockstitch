#!/usr/bin/env bash
# Record block and palette landings at each zoom and at the canvas edge.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
log="$(QT_QUICK_CONTROLS_STYLE=Basic "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" \
    "$here/../qml/tst_DropHandoff.qml" DropHandoff::test_release_to_document)"
printf '%s\n' "$log" | sed -n 's/.*PARITY-RELEASE-TO-DOCUMENT //p' |
    python3 -c '
import json, sys
cases = [json.loads(line) for line in sys.stdin]
assert len(cases) == 12
for case in cases:
    if case["palette"]:
        case["edits"][0]["instruction"]["id"] = "inserted"
        case["confirmed"][-1]["instructions"][0]["id"] = "inserted"
print(json.dumps(cases, indent=4))
' > "$here/fixtures/drag/release.json"
