#!/usr/bin/env bash
# G3: the GPUI popups (bin/popups) against Popups.qml, each case dark and
# light at 1x and 2x. The GPUI side sizes from Qt's recorded text widths.
# Usage: tests/parity/popups-gpui.sh <out-dir>   (QML=<qml binary> as for qml.sh)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:?usage: popups-gpui.sh <out-dir>}"; mkdir -p "$out"
crate="$here/../../crates/blockstitch-gpui"
(cd "$crate" && cargo build --bin popups)
for which in combo menu dialog page scroll; do
    for mode in dark light; do
        for scale in 1 2; do
            name="$which-$mode-${scale}x"
            QT_QUICK_CONTROLS_STYLE=Basic SCENE=Popups.qml \
                "$here/capture.sh" "$out/qml-$name.png" "$scale" 900 600 -- "$here/qml.sh" "$mode" "case=$which"
            "$here/capture.sh" "$out/gpui-$name.png" "$scale" 900 600 -- \
                "$crate/target/debug/popups" "$here/fixtures/popups/$which-$mode.json"
            printf '%s ' "$name"
            python3 "$here/compare.py" "$out/qml-$name.png" "$out/gpui-$name.png" "$out/$name"
        done
    done
done | tee "$out/metrics.txt"
