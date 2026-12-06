#!/usr/bin/env bash
# Runs value/script.json (press, eight moves, release per gesture) through a
# real BlockCanvas (qmltestrunner, offscreen) and writes what each value drop
# emits to fixtures/value/trace.json for the Rust drag test.
# Usage: tests/parity/value.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/value"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
log="$state/log"
# The bundled font, as geometry.sh lays the documents out with.
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
FONTCONFIG_FILE="$state/fonts.conf" QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/value/tst_ValueTrace.qml" >"$log" 2>&1 || true
line="$(grep -o "PARITY-VALUE .*" "$log" | head -1 | sed 's/PARITY-VALUE //')"
[[ -n $line ]] || { cat "$log" >&2; echo "no value trace" >&2; exit 1; }
# A surface's outline follows from its shape and an icon's body from its
# name, so the scenes leave both out.
printf '%s' "$line" | python3 -c '
import json, sys
trace = json.load(sys.stdin)
for g in trace:
    for i in g["scene"] or []:
        if "surface" in i: i.pop("svg", None)
        i.pop("body", None)
json.dump(trace, open(sys.argv[1], "w"), indent=0)' "$here/fixtures/value/trace.json"
echo "$here/fixtures/value/trace.json"
