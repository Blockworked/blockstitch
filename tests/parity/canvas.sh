#!/usr/bin/env bash
# G2: the GPUI canvas (bin/canvas) against the QML canvas, both laying out the
# same document. Every geometry fixture at 1x and 2x, then basic at zoom 0.7
# and 1.4, then the large document's frame times.
# Usage: tests/parity/canvas.sh <out-dir>   (QML=<qml binary> as for qml.sh)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:?usage: canvas.sh <out-dir>}"; mkdir -p "$out"
crate="$here/../../crates/blockstitch-gpui"
(cd "$crate" && cargo build --bin canvas && cargo build --release --bin canvas)
canvas="$crate/target/debug/canvas"
metric() {
    printf '%s ' "$1"
    python3 "$here/compare.py" "$out/qml-$1.png" "$out/gpui-$1.png" "$out/$1"
}
for f in "$here"/fixtures/geometry/*.json; do
    name="$(basename "$f" .json)"; doc="$here/docs/${name%-light}.json"
    mode=dark; [[ $name == *-light ]] && mode=light
    size=$(python3 -c "import json,sys; d=json.load(open(sys.argv[1])); print(d.get('width',900), d.get('height',560))" "$doc")
    for scale in 1 2; do
        "$here/capture.sh" "$out/qml-$name-${scale}x.png" "$scale" $size -- "$here/qml.sh" "$mode" "doc=$doc"
        "$here/capture.sh" "$out/gpui-$name-${scale}x.png" "$scale" $size -- "$canvas" "$f"
        metric "$name-${scale}x"
    done
done | tee "$out/metrics.txt"
for zoom in 0.7 1.4; do
    for scale in 1 2; do
        name="zoom$zoom-${scale}x"
        "$here/capture.sh" "$out/qml-$name.png" "$scale" 900 560 -- "$here/qml.sh" dark "doc=$here/docs/basic.json" "zoom=$zoom"
        "$here/capture.sh" "$out/gpui-$name.png" "$scale" 900 560 -- "$canvas" "$here/fixtures/geometry/basic.json" "zoom=$zoom"
        metric "$name"
    done
done | tee -a "$out/metrics.txt"
"$here/capture.sh" - 1 1280 800 -- "$crate/target/release/canvas" "$here/fixtures/large/large.json" bench | tee -a "$out/metrics.txt"
