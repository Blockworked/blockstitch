#!/usr/bin/env bash
# Drives a real PropertyForm through property-gestures/script.json
# (qmltestrunner, offscreen), into fixtures/property-gestures/ for the Rust
# model and GPUI tests.
# Usage: tests/parity/property-gestures.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/property-gestures"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
FONTCONFIG_FILE="$state/fonts.conf" QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/property-gestures/tst_PropertyGestures.qml" \
    >"$state/log" 2>&1 || true
grep -q "PARITY-PROPERTY-GESTURE-DONE" "$state/log" || { grep -v "PARITY-PROPERTY-GESTURE " "$state/log" | tail -30 >&2; echo "no property gestures" >&2; exit 1; }
python3 -c '
import json, sys
steps = []
host = []
for line in open(sys.argv[1], encoding="utf-8"):
    at = line.find("PARITY-PROPERTY-GESTURE ")
    if at >= 0: steps.append(json.loads(line[at + len("PARITY-PROPERTY-GESTURE "):]))
    at = line.find("PARITY-PROPERTY-HOST ")
    if at >= 0: host.append(json.loads(line[at + len("PARITY-PROPERTY-HOST "):]))
if len(host) != 1: sys.exit("expected one property host editor trace")
json.dump(host[0], open(sys.argv[3], "w"), indent=0, ensure_ascii=False)
json.dump(steps, open(sys.argv[2], "w"), indent=0, ensure_ascii=False)' "$state/log" "$here/fixtures/property-gestures/trace.json" "$here/fixtures/property-gestures/host-editor.json"
echo "$here/fixtures/property-gestures/trace.json"
