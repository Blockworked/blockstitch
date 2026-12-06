#!/usr/bin/env bash
# Captures the parity scene in QML and in the GPUI spike, at 1x and 2x, dark
# and light, on headless sway, and compares them. Needs sway, grim, Qt 6
# (qml6) and Python 3 with numpy and Pillow.
# Usage: tests/parity/run.sh <out-dir>
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="${1:?usage: run.sh <out-dir>}"; mkdir -p "$out"
spike="$here/../../crates/blockstitch-gpui/target/debug/spike"
[[ -x $spike ]] || (cd "$here/../../crates/blockstitch-gpui" && cargo build --bin spike)
for mode in dark light; do
    for scale in 1 2; do
        name="$mode-${scale}x"
        "$here/capture.sh" "$out/qml-$name.png" "$scale" 900 560 -- "$here/qml.sh" "$mode"
        "$here/capture.sh" "$out/gpui-$name.png" "$scale" 900 560 -- "$spike" "$out/qml-$name.json"
        printf '%s ' "$name"
        python3 "$here/compare.py" "$out/qml-$name.png" "$out/gpui-$name.png" "$out/$name" "$out/qml-$name.json"
    done
done | tee "$out/metrics.txt"
