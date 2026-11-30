#!/usr/bin/env bash
# Save, reopen, project and reveal the large fixture through both hosts.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
probe="$root/tests/large-document/hosts"
work="$(realpath "${1:?Usage: run-hosts.sh BLOCKWORK_WORKTREE BLOCKLOOM_WORKTREE NEW_OUTPUT_DIRECTORY}")"
loom="$(realpath "${2:?Set BLOCKLOOM_WORKTREE}")"
mkdir "${3:?Set NEW_OUTPUT_DIRECTORY}"
out="$(realpath "$3")"
runner="${QMLTESTRUNNER:-/usr/lib/qt6/bin/qmltestrunner}"

for host in "$work" "$loom"; do
    if ! grep -Fq "\"$root\"" "$host/.cargo/config.toml"; then
        echo "Point $host at $root with just blockstitch-local before running this probe." >&2
        exit 1
    fi
done

name=targeted_definition_reveal_probe
work_source="$work/blockwork-core/examples/$name.rs"
loom_source="$loom/blockloom-app/examples/$name.rs"
if [[ -e "$work_source" || -e "$loom_source" ]]; then
    echo "A host already contains $name.rs. Use isolated worktrees." >&2
    exit 1
fi
trap 'rm -f "$work_source" "$loom_source"' EXIT
install -Dm644 "$probe/blockwork.rs" "$work_source"
install -Dm644 "$probe/blockloom.rs" "$loom_source"
cp "$probe/HostReveal.js" "$probe"/tst_*.qml "$out/"

export XDG_CONFIG_HOME="$out/config"
export XDG_DATA_HOME="$out/data"
export BLOCKLOOM_DATA_DIR="$out/blockloom-data"
export QML_XHR_ALLOW_FILE_READ=1
export QT_QPA_PLATFORM=offscreen
export QML_DISABLE_DISK_CACHE=1

(cd "$root" && cargo run --locked -p blockstitch-core --example large_document -- "$out") | tee "$out/core.log"
(cd "$work" && cargo run --locked -p blockwork-core --no-default-features --example "$name" -- "$out")
(cd "$loom" && cargo run --locked -p blockloom-app --example "$name" -- "$out")

BLOCKWORK_QML_TESTS="$out/tst_BlockworkReveal.qml" BLOCKWORK_QML_TEST_RUNNER="$runner" \
    python3 "$work/blockwork-qt/tests/run.py" "$root" | tee "$out/blockwork-qml.log"
python3 "$probe/stage_blockloom.py" "$root" "$loom" "$out/imports"
QT_QUICK_BACKEND=software "$runner" -import "$out/imports" -input "$out/tst_BlockloomReveal.qml" | tee "$out/blockloom-qml.log"
