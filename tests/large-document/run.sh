#!/usr/bin/env bash
# Generate the neutral-host fixture and time its core and QML authoring paths.
set -euo pipefail
out="${1:?Usage: tests/large-document/run.sh OUTPUT_DIRECTORY [QML_RUNS]}"
runs="${2:-5}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
cd "$(dirname "$0")/../.."
cp tests/large-document/tst_LargeDocument.qml "$out/"
{
    uname -srmo
    rustc --version
    LC_ALL=C lscpu | sed -n 's/^Model name:[[:space:]]*//p'
    printf 'Qt platform: %s\n' "${QT_QPA_PLATFORM:-offscreen}"
} | tee "$out/environment.log"
cargo run --locked --release -p blockstitch-core --example large_document -- "$out" | tee "$out/core.log"
for ((i = 1; i <= runs; i++)); do
    QML_XHR_ALLOW_FILE_READ=1 tests/qml/run.sh "${QMLTESTRUNNER:-qmltestrunner}" "$out/tst_LargeDocument.qml" \
        | tee "$out/qml-$i.log"
done
