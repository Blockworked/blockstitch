#!/usr/bin/env bash
# Runs notes/script.json (comment and floating value gestures) on a real
# BlockCanvas (qmltestrunner, offscreen) and writes what each sent to
# fixtures/notes/trace.json.
# Usage: tests/parity/notes.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/notes"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
FONTCONFIG_FILE="$state/fonts.conf" QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/notes/tst_NotesTrace.qml" -maxwarnings 0 \
    >"$state/log" 2>&1 || true
grep -q "PARITY-NOTES-DONE" "$state/log" || { tail -30 "$state/log" >&2; echo "no notes trace" >&2; exit 1; }
python3 -c '
import json, sys
out = []
for line in open(sys.argv[1], encoding="utf-8"):
    at = line.find("PARITY-NOTES ")
    if at >= 0: out.append(json.loads(line[at + len("PARITY-NOTES "):]))
json.dump(out, open(sys.argv[2], "w"), indent=0)' "$state/log" "$here/fixtures/notes/trace.json"
echo "$here/fixtures/notes/trace.json"
