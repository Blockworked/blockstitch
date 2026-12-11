#!/usr/bin/env bash
# Clicks and drags the action button pieces of blocks on a real BlockCanvas
# (qmltestrunner, offscreen) and writes the signals sent to
# fixtures/buttons/trace.json for the GPUI buttons test.
# Usage: tests/parity/buttons.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/buttons"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
log="$state/log"
# The bundled font, as geometry.sh lays the documents out with.
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
FONTCONFIG_FILE="$state/fonts.conf" QT_FORCE_STDERR_LOGGING=1 QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/buttons/tst_ButtonTrace.qml" >"$log" 2>&1 || true
lines="$(grep -o "PARITY-BUTTONS .*" "$log" | sed "s/PARITY-BUTTONS //" || true)"
[[ $(printf '%s\n' "$lines" | grep -c .) == 2 ]] || { cat "$log" >&2; echo "no buttons trace" >&2; exit 1; }
printf '%s\n' "$lines" | python3 -c 'import json,sys; json.dump([json.loads(l) for l in sys.stdin if l.strip()], open(sys.argv[1], "w"), indent=0)' "$here/fixtures/buttons/trace.json"
echo "$here/fixtures/buttons/trace.json"
