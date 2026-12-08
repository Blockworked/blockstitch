#!/usr/bin/env bash
# G4: the GPUI property form (bin/property) against PropertyForm
# (Property.qml), in property-paint/states.json's states.
# Usage: tests/parity/property-gpui.sh <out-dir> [state...]   (QML=<qml binary> as for qml.sh)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:?usage: property-gpui.sh <out-dir> [state...]}"; shift; mkdir -p "$out"
states=("$@"); [[ ${#states[@]} -gt 0 ]] || states=(0 3 4 5 7 8 9 11)
crate="$here/../../crates/blockstitch-gpui"
(cd "$crate" && cargo build --bin property)
for i in "${states[@]}"; do
    st="$(python3 -c "import json,sys; print(json.dumps(json.load(open(sys.argv[1]))[int(sys.argv[2])]))" "$here/property-paint/states.json" "$i")"
    QT_QUICK_CONTROLS_STYLE=Basic SCENE=Property.qml \
        "$here/capture.sh" "$out/qml-$i.png" 1 480 800 -- "$here/qml.sh" "shot=$st"
    "$here/capture.sh" "$out/gpui-$i.png" 1 480 800 -- \
        "$crate/target/debug/property" "$here/fixtures/property-paint/paint.json" "$here/property-paint/fields.json" "$i"
    printf '%s %s ' "$i" "$st"
    python3 "$here/compare.py" "$out/qml-$i.png" "$out/gpui-$i.png" "$out/$i"
done | tee "$out/metrics.txt"
