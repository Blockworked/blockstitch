#!/usr/bin/env bash
# Dumps each Stitch popup open in Popups.qml (Basic style), offscreen, into
# fixtures/popups/<case>-<mode>.json for the Rust popups test.
# Usage: tests/parity/popups.sh   (QML=<qml binary> as for qml.sh)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
export FONTCONFIG_FILE="$state/fonts.conf" QT_QPA_PLATFORM=offscreen QT_QUICK_CONTROLS_STYLE=Basic
mkdir -p "$here/fixtures/popups"
for which in combo menu dialog page scroll; do
    for mode in dark light; do
        out="$here/fixtures/popups/$which-$mode.json"
        SCENE=Popups.qml timeout 60 "$here/qml.sh" "$mode" "case=$which" dump >"$state/log" 2>&1 || true
        line="$(grep "PARITY-POPUP " "$state/log" | head -1 | sed 's/.*PARITY-POPUP //')"
        [[ -n $line ]] || { grep -iE "warn|error" "$state/log" >&2; echo "no popup dump" >&2; exit 1; }
        printf '%s' "$line" | python3 -c 'import json,sys; json.dump(json.load(sys.stdin), open(sys.argv[1], "w"), indent=0, ensure_ascii=False)' "$out"
        grep -iE "warn|error" "$state/log" | grep -v "PARITY-" | head -5 >&2 || true
        echo "$out"
    done
done
