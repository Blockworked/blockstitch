#!/usr/bin/env bash
# Opens the bigger text editor from a BlockCanvas as expand/script.json says
# (qmltestrunner, offscreen) and writes what each gesture clicked and sent
# and the signals sent to fixtures/expand/trace.json for the GPUI test.
# Usage: tests/parity/expand.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/expand"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
FONTCONFIG_FILE="$state/fonts.conf" QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/expand/tst_ExpandTrace.qml" -maxwarnings 0 \
    >"$state/log" 2>&1 || true
grep -q "PARITY-EXPAND-DONE" "$state/log" || { tail -30 "$state/log" >&2; echo "no expand trace" >&2; exit 1; }
python3 -c '
import json, sys
out = []
for line in open(sys.argv[1], encoding="utf-8"):
    at = line.find("PARITY-EXPAND ")
    if at >= 0: out.append(json.loads(line[at + len("PARITY-EXPAND "):]))
json.dump(out, open(sys.argv[2], "w"), indent=1, ensure_ascii=False)' "$state/log" "$here/fixtures/expand/trace.json"
echo "$here/fixtures/expand/trace.json"
