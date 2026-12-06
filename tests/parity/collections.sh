#!/usr/bin/env bash
# Opens list and dict editor cards on a BlockCanvas in each state of
# collections/states.json (qmltestrunner, offscreen) and writes what they drew
# to fixtures/collections/paint.json for the Rust collection card test.
# Usage: tests/parity/collections.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/collections"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
FONTCONFIG_FILE="$state/fonts.conf" QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/collections/tst_CollectionsPaint.qml" -maxwarnings 0 \
    >"$state/log" 2>&1 || true
grep -q "PARITY-COLLECTIONS-DONE" "$state/log" || { tail -30 "$state/log" >&2; echo "no collection cards" >&2; exit 1; }
# An icon's body follows from its name, and a surface's outline from its shape.
python3 -c '
import json, sys
states = []
for line in open(sys.argv[1], encoding="utf-8"):
    at = line.find("PARITY-COLLECTIONS-STATE ")
    if at < 0: continue
    s = json.loads(line[at + len("PARITY-COLLECTIONS-STATE "):])
    for i in s["items"]:
        if "surface" in i: i.pop("svg", None)
        i.pop("body", None)
    states.append(s)
json.dump(states, open(sys.argv[2], "w"), indent=0, ensure_ascii=False)' "$state/log" "$here/fixtures/collections/paint.json"
echo "$here/fixtures/collections/paint.json"
