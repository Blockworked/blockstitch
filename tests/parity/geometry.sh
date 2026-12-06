#!/usr/bin/env bash
# Dumps where the QML canvas lays out each document in docs/ (dump.js
# geometry), offscreen, into fixtures/geometry/<doc>.json for the Rust layout
# test. Usage: tests/parity/geometry.sh [doc.json...]   (default: every doc)
# MODE=light records the light theme, as <doc>-light.json.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
export FONTCONFIG_FILE="$state/fonts.conf" QT_QPA_PLATFORM=offscreen
mkdir -p "$here/fixtures/geometry"
docs=("$@"); [[ ${#docs[@]} -gt 0 ]] || docs=("$here"/docs/*.json)
for doc in "${docs[@]}"; do
    doc="$(cd "$(dirname "$doc")" && pwd)/$(basename "$doc")"
    mode="${MODE:-dark}"
    out="$here/fixtures/geometry/$(basename "$doc" .json)$([[ $mode == dark ]] || echo "-$mode").json"
    timeout 60 "$here/qml.sh" "$mode" geometry "doc=$doc" >"$state/log" 2>&1 || true
    line="$(grep "PARITY-GEOMETRY " "$state/log" | head -1 | sed 's/.*PARITY-GEOMETRY //')"
    [[ -n $line ]] || { grep -iE "warn|error" "$state/log" >&2; echo "$doc: no geometry" >&2; exit 1; }
    printf '%s' "$line" | python3 -c 'import json,sys; json.dump(json.load(sys.stdin), open(sys.argv[1], "w"), indent=0, ensure_ascii=False)' "$out"
    grep -iE "warn|error" "$state/log" | grep -v "PARITY-" | head -5 >&2 || true
    echo "$out"
done
