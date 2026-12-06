#!/usr/bin/env bash
# G3: the GPUI gallery (bin/gallery) against Gallery.qml, dark and light at
# 1x and 2x. The GPUI side sizes from Qt's recorded text widths.
# Usage: tests/parity/gallery.sh <out-dir>   (QML=<qml binary> as for qml.sh)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:?usage: gallery.sh <out-dir>}"; mkdir -p "$out"
crate="$here/../../crates/blockstitch-gpui"
(cd "$crate" && cargo build --bin gallery)
for mode in dark light; do
    for scale in 1 2; do
        name="$mode-${scale}x"
        QT_QUICK_CONTROLS_STYLE=Basic SCENE=Gallery.qml \
            "$here/capture.sh" "$out/qml-$name.png" "$scale" 900 600 -- "$here/qml.sh" "$mode"
        "$here/capture.sh" "$out/gpui-$name.png" "$scale" 900 600 -- \
            "$crate/target/debug/gallery" "$here/fixtures/controls/$mode.json"
        printf '%s ' "$name"
        python3 "$here/compare.py" "$out/qml-$name.png" "$out/gpui-$name.png" "$out/$name"
    done
done | tee "$out/metrics.txt"
