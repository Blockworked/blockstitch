#!/usr/bin/env bash
# G4: the GPUI dialogs (bin/dialog) against the QML ones (Dialogs.qml), in
# dialogs-paint/states.json's states.
# Usage: tests/parity/dialogs-gpui.sh <out-dir> [state...]   (QML=<qml binary> as for qml.sh)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:?usage: dialogs-gpui.sh <out-dir> [state...]}"; shift; mkdir -p "$out"
states=("$@"); [[ ${#states[@]} -gt 0 ]] || states=(0 1 2 3 4 5 6 7 8 9 10 11)
crate="$here/../../crates/blockstitch-gpui"
(cd "$crate" && cargo build --bin dialog)
for i in "${states[@]}"; do
    st="$(python3 -c "import json,sys; print(json.dumps(json.load(open(sys.argv[1]))[int(sys.argv[2])]))" "$here/dialogs-paint/states.json" "$i")"
    read -r w h < <(python3 -c "import json,sys; s=json.loads(sys.argv[1]); print(s.get('width',900), s.get('height',700))" "$st")
    QT_QUICK_CONTROLS_STYLE=Basic SCENE=Dialogs.qml \
        "$here/capture.sh" "$out/qml-$i.png" 1 "$w" "$h" -- "$here/qml.sh" "shot=$st"
    "$here/capture.sh" "$out/gpui-$i.png" 1 "$w" "$h" -- \
        "$crate/target/debug/dialog" "$here/fixtures/dialogs-paint/paint.json" "$i"
    printf '%s %s ' "$i" "$st"
    python3 "$here/compare.py" "$out/qml-$i.png" "$out/gpui-$i.png" "$out/$i"
done | tee "$out/metrics.txt"
