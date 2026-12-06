#!/usr/bin/env bash
# G4: the GPUI palette (bin/palette) against PalettePanel in Palette.qml, for
# a spread of palette-paint/states.json states of each palette/ config.
# Usage: tests/parity/palette-gpui.sh <out-dir> [state...]   (QML=<qml binary> as for qml.sh)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:?usage: palette-gpui.sh <out-dir> [state...]}"; shift; mkdir -p "$out"
states=("$@"); [[ ${#states[@]} -gt 0 ]] || states=(0 3 7 14 15 21 27 31 34 37 40)
crate="$here/../../crates/blockstitch-gpui"
(cd "$crate" && cargo build --bin palette)
for doc in blockstitch host; do
    for i in "${states[@]}"; do
        st="$(python3 -c "import json,sys; print(json.dumps(json.load(open(sys.argv[1]))[int(sys.argv[2])]))" "$here/palette-paint/states.json" "$i")"
        read -r w h < <(python3 -c "import json,sys; s=json.loads(sys.argv[1]); print(s.get('width',318), s.get('height',700))" "$st")
        name="$doc-$i"
        QT_QUICK_CONTROLS_STYLE=Basic SCENE=Palette.qml \
            "$here/capture.sh" "$out/qml-$name.png" 1 "$w" "$h" -- "$here/qml.sh" "doc=$here/palette/$doc.json" "shot=$st"
        "$here/capture.sh" "$out/gpui-$name.png" 1 "$w" "$h" -- \
            "$crate/target/debug/palette" "$here/fixtures/palette-paint/$doc.json" "$i"
        printf '%s %s ' "$name" "$st"
        python3 "$here/compare.py" "$out/qml-$name.png" "$out/gpui-$name.png" "$out/$name"
    done
done | tee "$out/metrics.txt"
