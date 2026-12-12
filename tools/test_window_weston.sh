#!/usr/bin/env bash
# Runs tools/wayland_headless_e2e.py against a Wayland compositor without a monitor: weston with its headless backend, so
# the window runs through winit's Wayland path next to the Xvfb one (tools/test_window_xvfb.sh).
# Needs weston; the GPU may be a software one (lavapipe).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
command -v weston >/dev/null || { echo "weston is missing (sudo apt install weston)"; exit 2; }
profile=${WINDOW_E2E_PROFILE:-dev}
cargo build --profile "$profile" -p zelazo-example-gallery
work=tmp/window-e2e-weston
mkdir -p "$work"
target="target/$([ "$profile" = dev ] && echo debug || echo "$profile")"
display="zelazo-weston-$$"
runtime=$(mktemp -d)
chmod 700 "$runtime"
export XDG_RUNTIME_DIR="$runtime"
weston --backend=headless --socket="$display" --width=1280 --height=800 --idle-time=0 >"$work/weston.log" 2>&1 &
weston_pid=$!
trap 'kill "$weston_pid" 2>/dev/null || true; rm -rf "$runtime"' EXIT
for _ in $(seq 1 50); do
  [ -S "$runtime/$display" ] && break
  sleep 0.1
done
[ -S "$runtime/$display" ] || { echo "weston did not start, see $work/weston.log"; exit 1; }
env -u DISPLAY WAYLAND_DISPLAY="$display" python3 -I tools/wayland_headless_e2e.py "$target/gallery" "$work"
