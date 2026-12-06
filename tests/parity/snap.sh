#!/usr/bin/env bash
# Sweeps a dragged ghost over each document in docs/ (snap.js) and records
# where BlockCanvas.findSnap attaches it, into fixtures/snap/<doc>.json for
# the Rust snap test. Usage: tests/parity/snap.sh [doc.json...]
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
export FONTCONFIG_FILE="$state/fonts.conf" QT_QPA_PLATFORM=offscreen
mkdir -p "$here/fixtures/snap"
docs=("$@"); [[ ${#docs[@]} -gt 0 ]] || docs=("$here"/docs/*.json)
for doc in "${docs[@]}"; do
    doc="$(cd "$(dirname "$doc")" && pwd)/$(basename "$doc")"
    out="$here/fixtures/snap/$(basename "$doc")"
    timeout 60 "$here/qml.sh" dark snap "doc=$doc" >"$state/log" 2>&1 || true
    line="$(grep "PARITY-SNAP " "$state/log" | head -1 | sed 's/.*PARITY-SNAP //')"
    [[ -n $line ]] || { grep -iE "warn|error" "$state/log" >&2; echo "$doc: no snap sweep" >&2; exit 1; }
    printf '%s' "$line" | python3 -c 'import json,sys; json.dump(json.load(sys.stdin), open(sys.argv[1], "w"), indent=0, ensure_ascii=False)' "$out"
    grep -iE "warn|error" "$state/log" | grep -v "PARITY-" | head -5 >&2 || true
    echo "$out"
done
