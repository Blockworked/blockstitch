#!/usr/bin/env bash
# Record Qt's instruction edits for the GPUI field replay.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
log="$(QT_QUICK_CONTROLS_STYLE=Basic "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/fields/tst_FieldTrace.qml")"
printf '%s\n' "$log" | sed -n 's/.*PARITY-FIELDS //p' |
    python3 -m json.tool > "$here/fixtures/fields/trace.json"
printf '%s\n' "$log" | sed -n 's/.*PARITY-PALETTE-FIELDS //p' |
    python3 -m json.tool > "$here/fixtures/fields/palette.json"
printf '%s\n' "$log" | sed -n 's/.*PARITY-KEY-FIELDS //p' |
    python3 -m json.tool > "$here/fixtures/fields/key.json"
printf '%s\n' "$log" | sed -n 's/.*PARITY-FIELD-PAN //p' |
    python3 -m json.tool > "$here/fixtures/fields/pan.json"
printf '%s\n' "$log" | sed -n 's/.*PARITY-SETTINGS //p' |
    python3 -m json.tool > "$here/fixtures/fields/settings.json"
printf '%s\n' "$log" | sed -n 's/.*PARITY-REPORTER-SETTINGS //p' |
    python3 -m json.tool > "$here/fixtures/fields/reporter-settings.json"
printf '%s\n' "$log" | sed -n 's/.*PARITY-NESTED-SETTINGS //p' |
    python3 -m json.tool > "$here/fixtures/fields/nested-settings.json"
printf '%s\n' "$log" | sed -n 's/.*PARITY-OPERATOR-DRAFT //p' |
    python3 -m json.tool > "$here/fixtures/fields/operator-draft.json"
printf '%s\n' "$log" | sed -n 's/.*PARITY-INSTRUCTION-DRAFT //p' |
    python3 -m json.tool > "$here/fixtures/fields/instruction-draft.json"
