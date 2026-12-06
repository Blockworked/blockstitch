#!/usr/bin/env bash
# Plays each scroll/<script>.json through the real SmoothScroll and
# CanvasZoom (Scroll.qml) and records the state after every step, into
# fixtures/scroll/<script>.json for the Rust scroll test.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
export FONTCONFIG_FILE="$state/fonts.conf" QT_QPA_PLATFORM=offscreen
mkdir -p "$here/fixtures/scroll"
docs=("$@"); [[ ${#docs[@]} -gt 0 ]] || docs=("$here"/scroll/*.json)
for doc in "${docs[@]}"; do
    doc="$(cd "$(dirname "$doc")" && pwd)/$(basename "$doc")"
    out="$here/fixtures/scroll/$(basename "$doc")"
    SCENE=Scroll.qml timeout 60 "$here/qml.sh" scroll "doc=$doc" >"$state/log" 2>&1 || true
    line="$(grep "PARITY-SCROLL " "$state/log" | head -1 | sed 's/.*PARITY-SCROLL //')"
    [[ -n $line ]] || { grep -iE "warn|error" "$state/log" >&2; echo "$doc: no scroll states" >&2; exit 1; }
    printf '%s' "$line" | python3 -c 'import json,sys; json.dump(json.load(sys.stdin), open(sys.argv[1], "w"), indent=0, ensure_ascii=False)' "$out"
    grep -iE "warn|error" "$state/log" | grep -v "PARITY-" | head -5 >&2 || true
    echo "$out"
done
