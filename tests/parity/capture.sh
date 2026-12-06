#!/usr/bin/env bash
# Opens one frontend on a headless sway output and screenshots it once it
# prints a "PARITY-" line. Usage:
#   tests/parity/capture.sh <out.png> <scale> <width> <height> -- <command...>
# The command's "PARITY-DUMP" line, if any, is saved next to the image as .json.
# With <out.png> "-" it takes no screenshot: it waits for a "PARITY-BENCH" line
# (the GPUI canvas's `bench` argument) and prints it.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="$1"; scale="$2"; width="$3"; height="$4"; shift 4; [[ $1 == -- ]] && shift
state="$(mktemp -d)"; mkdir -m 700 "$state/xdg"
cleanup() { kill $(jobs -p) 2>/dev/null || true; wait 2>/dev/null || true; rm -rf "$state"; }
trap cleanup EXIT

# Both frontends get Atkinson Hyperlegible Next as the default sans-serif.
cat > "$state/fonts.conf" <<CONF
<?xml version="1.0"?><!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig><include ignore_missing="yes">/etc/fonts/fonts.conf</include><dir>$here/fonts</dir>
<alias binding="strong"><family>sans-serif</family><prefer><family>Atkinson Hyperlegible Next</family></prefer></alias></fontconfig>
CONF
export FONTCONFIG_FILE="$state/fonts.conf" XDG_RUNTIME_DIR="$state/xdg"
export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
# The window's logical size fills the output exactly: no bar, no border, no gaps.
pw=$(python3 -c "print(round($width*$scale))"); ph=$(python3 -c "print(round($height*$scale))")
printf 'output HEADLESS-1 resolution %sx%s scale %s\nxwayland disable\ndefault_border none\ndefault_floating_border none\nfont pango:monospace 1\nfor_window [title=".*"] border none\n' \
    "$pw" "$ph" "$scale" > "$state/sway.conf"
dbus-run-session -- true 2>/dev/null || true
sway -c "$state/sway.conf" >"$state/sway.log" 2>&1 &
for _ in $(seq 100); do ls "$state/xdg"/wayland-[0-9]* >/dev/null 2>&1 && break; sleep 0.1; done
export WAYLAND_DISPLAY=$(basename "$(ls "$state/xdg"/wayland-[0-9]* | grep -v lock | head -1)")
export SWAYSOCK=$(ls "$state/xdg"/sway-ipc.*.sock)
export QT_QPA_PLATFORM=wayland
"$@" >"$state/app.log" 2>&1 </dev/null &
if [[ $out == - ]]; then
    for _ in $(seq 1800); do grep -q "PARITY-BENCH\|panicked" "$state/app.log" && break; sleep 0.1; done
    grep -E "PARITY-BENCH|panicked" "$state/app.log" || { cat "$state/app.log" >&2; exit 1; }
    exit 0
fi
for _ in $(seq 600); do grep -q "PARITY-" "$state/app.log" && break; sleep 0.1; done
grep -q "PARITY-" "$state/app.log" || { cat "$state/app.log" >&2; echo "frontend never became ready" >&2; exit 1; }
sleep 0.5
grim "$out"
if grep -q "PARITY-DUMP " "$state/app.log"; then
    grep "PARITY-DUMP " "$state/app.log" | head -1 | sed 's/.*PARITY-DUMP //' > "${out%.png}.json"
fi
grep -iE "warn|error" "$state/app.log" | head -20 >&2 || true
