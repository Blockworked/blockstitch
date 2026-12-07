#!/usr/bin/env bash
# G4: the GPUI Make a Block (bin/definition) against BlockDefinitionEditor
# (Definition.qml), with each definition-popups/states.json popup open.
# Usage: tests/parity/definition-gpui.sh <out-dir> [state...]   (QML=<qml binary> as for qml.sh)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:?usage: definition-gpui.sh <out-dir> [state...]}"; shift; mkdir -p "$out"
states=("$@"); [[ ${#states[@]} -gt 0 ]] || states=(0 1 2 3 7 8 11 14 16 17)
crate="$here/../../crates/blockstitch-gpui"
(cd "$crate" && cargo build --bin definition)
for i in "${states[@]}"; do
    st="$(python3 -c "import json,sys; print(json.dumps(json.load(open(sys.argv[1]))[int(sys.argv[2])]))" "$here/definition-popups/states.json" "$i")"
    read -r w h < <(python3 -c "import json,sys; s=json.loads(sys.argv[1]); print(s.get('width',1000), s.get('height',800))" "$st")
    QT_QUICK_CONTROLS_STYLE=Basic SCENE=Definition.qml \
        "$here/capture.sh" "$out/qml-$i.png" 1 "$w" "$h" -- "$here/qml.sh" "shot=$st"
    "$here/capture.sh" "$out/gpui-$i.png" 1 "$w" "$h" -- \
        "$crate/target/debug/definition" "$here/fixtures/definition-popups/popups.json" "$i"
    printf '%s %s ' "$i" "$st"
    python3 "$here/compare.py" "$out/qml-$i.png" "$out/gpui-$i.png" "$out/$i"
done | tee "$out/metrics.txt"
