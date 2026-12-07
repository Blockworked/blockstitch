#!/usr/bin/env bash
# Clicks and types on the real BlockDefinitionEditor and its popups as
# definition-gestures/script.json says (qmltestrunner, offscreen), into
# fixtures/definition-gestures/trace.json for the GPUI replay test.
# Usage: tests/parity/definition-gestures.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/definition-gestures"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
FONTCONFIG_FILE="$state/fonts.conf" QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/definition-gestures/tst_DefinitionGestures.qml" \
    >"$state/log" 2>&1 || true
grep -q "PARITY-DEFINITION-GESTURE-DONE" "$state/log" || { grep -v "PARITY-DEFINITION-GESTURE " "$state/log" | tail -30 >&2; echo "no definition popups" >&2; exit 1; }
python3 -c '
import json, sys
states = []
for line in open(sys.argv[1], encoding="utf-8"):
    at = line.find("PARITY-DEFINITION-GESTURE ")
    if at < 0: continue
    states.append(json.loads(line[at + len("PARITY-DEFINITION-GESTURE "):]))
json.dump(states, open(sys.argv[2], "w"), indent=0, ensure_ascii=False)' "$state/log" "$here/fixtures/definition-gestures/trace.json"
echo "$here/fixtures/definition-gestures/trace.json"
