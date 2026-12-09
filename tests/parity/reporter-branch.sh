#!/usr/bin/env bash
# Record a palette instruction dropped into an empty reporter branch.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
log="$(QT_QUICK_CONTROLS_STYLE=Basic "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" \
    "$here/../qml/tst_BranchReporter.qml" BranchReporter::test_paletteDropIntoEmptyReporterBranch)"
printf '%s\n' "$log" | sed -n 's/.*PARITY-REPORTER-BRANCH //p' |
    python3 -m json.tool > "$here/fixtures/palette-drag/reporter-branch.json"
