#!/usr/bin/env bash
# Dumps every Stitch control in Gallery.qml (Basic style, as Blockwork falls
# back to), offscreen, into fixtures/controls/<mode>.json for the Rust
# controls test. Usage: tests/parity/controls.sh
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
export FONTCONFIG_FILE="$state/fonts.conf" QT_QPA_PLATFORM=offscreen QT_QUICK_CONTROLS_STYLE=Basic
mkdir -p "$here/fixtures/controls"
for mode in dark light; do
    SCENE=Gallery.qml timeout 60 "$here/qml.sh" "$mode" dump >"$state/log" 2>&1 || true
    line="$(grep "PARITY-CONTROLS " "$state/log" | head -1 | sed 's/.*PARITY-CONTROLS //')"
    [[ -n $line ]] || { grep -iE "warn|error" "$state/log" >&2; echo "no controls dump" >&2; exit 1; }
    printf '%s' "$line" | python3 -c 'import json,sys; json.dump(json.load(sys.stdin), open(sys.argv[1], "w"), indent=0, ensure_ascii=False)' "$here/fixtures/controls/$mode.json"
    grep -iE "warn|error" "$state/log" | grep -v "PARITY-" | head -5 >&2 || true
    echo "$here/fixtures/controls/$mode.json"
done
