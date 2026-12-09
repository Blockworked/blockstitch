#!/usr/bin/env bash
# Runs palette-drag/script.json (begin right of the canvas, eight moves, end)
# through PaletteDragController onto a real BlockCanvas (qmltestrunner,
# offscreen) and writes each submitted edit to fixtures/palette-drag/trace.json.
# Usage: tests/parity/palette-drag.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/palette-drag"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
log="$state/log"
# The bundled font, as geometry.sh lays the documents out with.
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
FONTCONFIG_FILE="$state/fonts.conf" QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/palette-drag/tst_PaletteDragTrace.qml" -maxwarnings 0 >"$log" 2>&1 || true
grep -q "PARITY-PALETTE-DRAG-DONE" "$log" || { tail -30 "$log" >&2; echo "no palette drag trace" >&2; exit 1; }
sed -n 's/.*PARITY-PALETTE-LANDING //p' "$log" |
    python3 -m json.tool > "$here/fixtures/palette-drag/landing.json"
sed -n 's/.*PARITY-PALETTE-VARIABLE //p' "$log" |
    python3 -m json.tool > "$here/fixtures/palette-drag/variable.json"
sed -n 's/.*PARITY-TRASH //p' "$log" |
    python3 -m json.tool > "$here/fixtures/palette-drag/trash.json"
sed -n 's/.*PARITY-PALETTE-FACTORIES //p' "$log" |
    python3 -m json.tool > "$here/fixtures/palette-drag/factories.json"
# A surface's outline follows from its shape and an icon's body from its
# name, so the scenes leave both out.
python3 -c '
import json, sys
trace = []
for line in open(sys.argv[1], encoding="utf-8"):
    at = line.find("PARITY-PALETTE-DRAG ")
    if at < 0: continue
    g = json.loads(line[at + len("PARITY-PALETTE-DRAG "):])
    for i in g["scene"] or []:
        if "surface" in i: i.pop("svg", None)
        i.pop("body", None)
    trace.append(g)
# Measures once for the whole trace.
seen, measures = set(), []
for g in trace:
    for m in g.pop("measures"):
        k = json.dumps(m, sort_keys=True)
        if k not in seen:
            seen.add(k); measures.append(m)
json.dump({"gestures": trace, "measures": measures}, open(sys.argv[2], "w"), indent=0)' "$log" "$here/fixtures/palette-drag/trace.json"
echo "$here/fixtures/palette-drag/trace.json"
