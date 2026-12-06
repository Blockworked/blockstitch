#!/usr/bin/env bash
# Types into every one-line value field of the documents on a real BlockCanvas
# (qmltestrunner, offscreen) and writes what each sends, and what the canvas
# paints while typing, to fixtures/edit/trace.json for the Rust edit tests.
# Usage: tests/parity/edit.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/edit"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
log="$state/log"
# The bundled font, as geometry.sh lays the documents out with.
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
FONTCONFIG_FILE="$state/fonts.conf" QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/edit/tst_EditTrace.qml" >"$log" 2>&1 || true
line="$(grep -o "PARITY-EDIT .*" "$log" | head -1 | sed 's/PARITY-EDIT //')"
[[ -n $line ]] || { cat "$log" >&2; echo "no edit trace" >&2; exit 1; }
# A surface's outline follows from its shape and an icon's body from its
# name, so the scenes leave both out.
printf '%s' "$line" | python3 -c '
import json, sys
trace = json.load(sys.stdin)
for g in trace:
    for i in g["scene"] or []:
        if "surface" in i: i.pop("svg", None)
        i.pop("body", None)
json.dump(trace, open(sys.argv[1], "w"), indent=0)' "$here/fixtures/edit/trace.json"
echo "$here/fixtures/edit/trace.json"
