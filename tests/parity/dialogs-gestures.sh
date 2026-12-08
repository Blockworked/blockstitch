#!/usr/bin/env bash
# Drives the real dialogs through dialogs-gestures/script.json
# (qmltestrunner, offscreen), into fixtures/dialogs-gestures/trace.json for
# the Rust model and GPUI tests.
# Usage: tests/parity/dialogs-gestures.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/dialogs-gestures"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
FONTCONFIG_FILE="$state/fonts.conf" QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/dialogs-gestures/${TEST:-tst_DialogsGestures.qml}" \
    >"$state/log" 2>&1 || true
grep -q "PARITY-DIALOG-GESTURE-DONE" "$state/log" || { grep -v "PARITY-DIALOG-GESTURE " "$state/log" | tail -30 >&2; echo "no dialog gestures" >&2; exit 1; }
python3 -c '
import json, sys
steps = []
for line in open(sys.argv[1], encoding="utf-8"):
    at = line.find("PARITY-DIALOG-GESTURE ")
    if at >= 0: steps.append(json.loads(line[at + len("PARITY-DIALOG-GESTURE "):]))
json.dump(steps, open(sys.argv[2], "w"), indent=0, ensure_ascii=False)' "$state/log" "${OUT:-$here/fixtures/dialogs-gestures/trace.json}"
echo "${OUT:-$here/fixtures/dialogs-gestures/trace.json}"
