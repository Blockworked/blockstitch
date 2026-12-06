#!/usr/bin/env bash
# Runs the gestures of collections/script.json on list and dict editor cards
# (qmltestrunner, offscreen) and writes the signals each sent to
# fixtures/collections/trace.json for the GPUI card test.
# Usage: tests/parity/collections-trace.sh [qmltestrunner]   (QMLTESTRUNNER works too)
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
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/collections/tst_CollectionsTrace.qml" -maxwarnings 0 \
    >"$state/log" 2>&1 || true
grep -q "PARITY-CARDS-DONE" "$state/log" || { tail -30 "$state/log" >&2; echo "no card trace" >&2; exit 1; }
python3 -c '
import json, sys
out = []
for line in open(sys.argv[1], encoding="utf-8"):
    at = line.find("PARITY-CARDS ")
    if at >= 0: out.append(json.loads(line[at + len("PARITY-CARDS "):]))
json.dump(out, open(sys.argv[2], "w"), indent=1, ensure_ascii=False)' "$state/log" "$here/fixtures/collections/trace.json"
echo "$here/fixtures/collections/trace.json"
