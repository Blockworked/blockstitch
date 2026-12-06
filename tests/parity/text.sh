#!/usr/bin/env bash
# Runs text/script.json through a real StitchTextField (qmltestrunner,
# offscreen, Basic style) and writes Qt's text, cursor and selection after
# every step to fixtures/text/trace.json for the Rust editing test.
# Usage: tests/parity/text.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/text"
log="$(mktemp)"; trap 'rm -f "$log"' EXIT
QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/text/tst_TextTrace.qml" >"$log" 2>&1 || true
line="$(grep -o "PARITY-TEXT .*" "$log" | head -1 | sed 's/PARITY-TEXT //')"
[[ -n $line ]] || { cat "$log" >&2; echo "no text trace" >&2; exit 1; }
printf '%s' "$line" | python3 -c 'import json,sys; json.dump(json.load(sys.stdin), open(sys.argv[1], "w"), indent=0, ensure_ascii=False)' "$here/fixtures/text/trace.json"
echo "$here/fixtures/text/trace.json"
