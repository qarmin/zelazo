#!/usr/bin/env bash
# Runs tools/mutter_title_bar_e2e.py (the buttons of winit's title bar under a real pointer) inside a private headless
# GNOME mutter in its own D-Bus session. Needs mutter, dbus-run-session and python3-gi.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
for tool in mutter dbus-run-session; do
  command -v "$tool" >/dev/null || { echo "$tool is missing (sudo apt install mutter dbus-bin)"; exit 2; }
done
python3 -c 'import gi' 2>/dev/null || { echo "python3-gi is missing (sudo apt install python3-gi)"; exit 2; }
cargo build -p zelazo-example-gallery
work=tmp/window-e2e-title-bar
mkdir -p "$work"
status="$work/status"
rm -f "$status"
# A path of a socket has at most 108 bytes, so the runtime directory is not below the project.
runtime=$(mktemp -d)
trap 'rm -rf "$runtime"' EXIT
env -u DISPLAY -u WAYLAND_DISPLAY GSETTINGS_BACKEND=memory XDG_RUNTIME_DIR="$runtime" dbus-run-session -- \
  mutter --headless --wayland --no-x11 --wayland-display "zelazo-title-bar-$$" --virtual-monitor 1920x1080 -- \
  bash -c "timeout 60 python3 tools/mutter_title_bar_e2e.py target/debug/gallery '$work'; echo \$? > '$status'" 2> "$work/mutter.log"
[ "$(cat "$status" 2>/dev/null)" = 0 ]
