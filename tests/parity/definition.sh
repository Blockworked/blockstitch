#!/usr/bin/env bash
# Runs the cases of definition/script.json on a real BlockDefinitionEditor
# (qmltestrunner, offscreen) and writes its state after every step to
# fixtures/definition/trace.json for the Rust definition test.
# Usage: tests/parity/definition.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/definition"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/definition/tst_DefinitionTrace.qml" \
    >"$state/log" 2>&1 || true
grep -q "PARITY-DEFINITION-DONE" "$state/log" || { tail -30 "$state/log" >&2; echo "no definition trace" >&2; exit 1; }
python3 -c '
import json, sys
out = []
for line in open(sys.argv[1], encoding="utf-8"):
    at = line.find("PARITY-DEFINITION ")
    if at >= 0: out.append(json.loads(line[at + len("PARITY-DEFINITION "):]))
json.dump(out, open(sys.argv[2], "w"), indent=0, ensure_ascii=False)' "$state/log" "$here/fixtures/definition/trace.json"
echo "$here/fixtures/definition/trace.json"
