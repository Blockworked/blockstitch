#!/usr/bin/env bash
# Taps and drags the branch pieces of custom block headers' call-site
# previews and their parameter chips on a real BlockCanvas (qmltestrunner,
# offscreen) and writes the palette drag and Run branch signals sent to
# fixtures/header-drag/trace.json for the GPUI header drag test.
# Usage: tests/parity/header-drag.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/header-drag"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
log="$state/log"
# The bundled font, as geometry.sh lays the documents out with.
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
FONTCONFIG_FILE="$state/fonts.conf" QT_FORCE_STDERR_LOGGING=1 QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/header-drag/tst_HeaderDragTrace.qml" >"$log" 2>&1 || true
lines="$(grep -o "PARITY-HEADER-DRAG .*" "$log" | sed "s/PARITY-HEADER-DRAG //" || true)"
[[ $(printf '%s\n' "$lines" | grep -c .) == 2 ]] || { cat "$log" >&2; echo "no header-drag trace" >&2; exit 1; }
printf '%s\n' "$lines" | python3 -c 'import json,sys; json.dump([json.loads(l) for l in sys.stdin if l.strip()], open(sys.argv[1], "w"), indent=0)' "$here/fixtures/header-drag/trace.json"
echo "$here/fixtures/header-drag/trace.json"
