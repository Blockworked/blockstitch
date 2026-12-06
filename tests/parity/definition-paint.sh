#!/usr/bin/env bash
# Paints the real BlockDefinitionEditor in every state of
# definition-paint/states.json (qmltestrunner, offscreen), into
# fixtures/definition-paint/paint.json for the Rust paint test.
# Usage: tests/parity/definition-paint.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/definition-paint"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
FONTCONFIG_FILE="$state/fonts.conf" QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/definition-paint/tst_DefinitionPaint.qml" \
    >"$state/log" 2>&1 || true
grep -q "PARITY-DEFINITION-PAINT-DONE" "$state/log" || { tail -30 "$state/log" >&2; echo "no definition paint" >&2; exit 1; }
# An icon's body follows from its name, and a surface's outline from its shape.
python3 -c '
import json, sys
states = []
for line in open(sys.argv[1], encoding="utf-8"):
    at = line.find("PARITY-DEFINITION-PAINT ")
    if at < 0: continue
    s = json.loads(line[at + len("PARITY-DEFINITION-PAINT "):])
    for i in s["items"]:
        if "surface" in i: i.pop("svg", None)
        i.pop("body", None)
    states.append(s)
json.dump(states, open(sys.argv[2], "w"), indent=0, ensure_ascii=False)' "$state/log" "$here/fixtures/definition-paint/paint.json"
echo "$here/fixtures/definition-paint/paint.json"
