#!/usr/bin/env bash
# Paints the real PalettePanel in every state of palette-paint/states.json
# for each palette/<config>.json (qmltestrunner, offscreen), into
# fixtures/palette-paint/<config>.json for the Rust palette paint test.
# Usage: tests/parity/palette-paint.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/palette-paint"
state="$(mktemp -d)"; trap 'rm -rf "$state" "$here/palette-paint/.doc.json"' EXIT
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
for doc in "$here"/palette/*.json; do
    out="$here/fixtures/palette-paint/$(basename "$doc")"
    cp "$doc" "$here/palette-paint/.doc.json"
    FONTCONFIG_FILE="$state/fonts.conf" QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
        "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/palette-paint/tst_PalettePaint.qml" \
        >"$state/log" 2>&1 || true
    grep -q "PARITY-PALETTE-DONE" "$state/log" || { tail -30 "$state/log" >&2; echo "no palette paint for $doc" >&2; exit 1; }
    # An icon's body follows from its name, and a surface's outline from its shape.
    python3 -c '
import json, sys
states = []
for line in open(sys.argv[1], encoding="utf-8"):
    at = line.find("PARITY-PALETTE-STATE ")
    if at < 0: continue
    s = json.loads(line[at + len("PARITY-PALETTE-STATE "):])
    for i in s["items"]:
        if "surface" in i: i.pop("svg", None)
        i.pop("body", None)
    states.append(s)
json.dump({"states": states, "document": json.load(open(sys.argv[2]))}, open(sys.argv[3], "w"), indent=0, ensure_ascii=False)' \
        "$state/log" "$doc" "$out"
    echo "$out"
done
