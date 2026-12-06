#!/usr/bin/env bash
# Right-clicks a grid over the documents on a real BlockCanvas (qmltestrunner,
# offscreen) and writes each menu that opens, and what its rows send, to
# fixtures/menu/trace.json for the Rust menu tests.
# Usage: tests/parity/menu.sh [qmltestrunner]   (QMLTESTRUNNER works too)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$here/fixtures/menu"
state="$(mktemp -d)"; trap 'rm -rf "$state"' EXIT
log="$state/log"
# The bundled font, as geometry.sh lays the documents out with.
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
FONTCONFIG_FILE="$state/fonts.conf" QML_XHR_ALLOW_FILE_READ=1 QT_QUICK_CONTROLS_STYLE=Basic LC_ALL=C.UTF-8 \
    "$here/../qml/run.sh" "${1:-${QMLTESTRUNNER:-qmltestrunner}}" "$here/menu/tst_MenuTrace.qml" >"$log" 2>&1 || true
line="$(grep -o "PARITY-MENU .*" "$log" | head -1 | sed "s/PARITY-MENU //" || true)"
[[ -n $line ]] || { cat "$log" >&2; echo "no menu trace" >&2; exit 1; }
printf '%s' "$line" | python3 -c 'import json,sys; json.dump(json.load(sys.stdin), open(sys.argv[1], "w"), indent=0)' "$here/fixtures/menu/trace.json"
echo "$here/fixtures/menu/trace.json"
