#!/usr/bin/env bash
# Moves the pointer over a grid on the documents on a real BlockCanvas
# (qmltestrunner, offscreen) and writes the silhouettes painted after each move
# to fixtures/hover/trace.json for the GPUI hover test.
# Usage: tests/parity/hover.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/hover"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
log="$state/log"
# The bundled font, as geometry.sh lays the documents out with.
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
FONTCONFIG_FILE="$state/fonts.conf" QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/hover/tst_HoverTrace.qml" >"$log" 2>&1 || true
lines="$(grep -o "PARITY-HOVER .*" "$log" | sed "s/PARITY-HOVER //" || true)"
[[ $(printf '%s\n' "$lines" | grep -c .) == 6 ]] || { cat "$log" >&2; echo "no hover trace" >&2; exit 1; }
printf '%s\n' "$lines" | python3 -c 'import json,sys; json.dump([json.loads(l) for l in sys.stdin if l.strip()], open(sys.argv[1], "w"), indent=0)' "$here/fixtures/hover/trace.json"
echo "$here/fixtures/hover/trace.json"
