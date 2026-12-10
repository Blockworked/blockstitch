#!/usr/bin/env bash
# Puts run and debug marks (running, paused, breakpoints, markers, flash) on
# each block of the documents on a real BlockCanvas (qmltestrunner,
# offscreen) and writes what each paints and what clicks send to
# fixtures/marks/trace.json for the GPUI marks test.
# Usage: tests/parity/marks.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/marks"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
log="$state/log"
# The bundled font, as geometry.sh lays the documents out with.
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
FONTCONFIG_FILE="$state/fonts.conf" QT_FORCE_STDERR_LOGGING=1 QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/marks/tst_MarksTrace.qml" >"$log" 2>&1 || true
lines="$(grep -o "PARITY-MARKS .*" "$log" | sed "s/PARITY-MARKS //" || true)"
[[ $(printf '%s\n' "$lines" | grep -c .) == 8 ]] || { cat "$log" >&2; echo "no marks trace" >&2; exit 1; }
printf '%s\n' "$lines" | python3 -c 'import json,sys; json.dump([json.loads(l) for l in sys.stdin if l.strip()], open(sys.argv[1], "w"), indent=0)' "$here/fixtures/marks/trace.json"
echo "$here/fixtures/marks/trace.json"
