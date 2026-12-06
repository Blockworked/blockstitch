#!/usr/bin/env bash
# Runs each palette/<config>.json through the real PalettePanel (Palette.qml)
# and records its sections and what each query shows, into
# fixtures/palette/<config>.json for the Rust palette test.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
export FONTCONFIG_FILE="$state/fonts.conf" QT_QPA_PLATFORM=offscreen
mkdir -p "$here/fixtures/palette"
docs=("$@"); [[ ${#docs[@]} -gt 0 ]] || docs=("$here"/palette/*.json)
for doc in "${docs[@]}"; do
    doc="$(cd "$(dirname "$doc")" && pwd)/$(basename "$doc")"
    out="$here/fixtures/palette/$(basename "$doc")"
    SCENE=Palette.qml timeout 60 "$here/qml.sh" palette "doc=$doc" >"$state/log" 2>&1 || true
    line="$(grep "PARITY-PALETTE " "$state/log" | head -1 | sed 's/.*PARITY-PALETTE //')"
    [[ -n $line ]] || { grep -iE "warn|error" "$state/log" >&2; echo "$doc: no palette dump" >&2; exit 1; }
    printf '%s' "$line" | python3 -c 'import json,sys; json.dump(json.load(sys.stdin), open(sys.argv[1], "w"), indent=0, ensure_ascii=False)' "$out"
    grep -iE "warn|error" "$state/log" | grep -v "PARITY-" | head -5 >&2 || true
    echo "$out"
done
