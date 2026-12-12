#!/usr/bin/env bash
# Runs tools/mutter_e2e.py inside a private headless GNOME mutter (Wayland and Xwayland with a window manager, virtual
# 2560x1600 and 1920x1080 monitors) in its own D-Bus session, so the checks can change the monitors and minimize
# windows without touching the desktop. GSETTINGS_BACKEND=memory keeps mutter's settings out of the user's dconf.
# Needs mutter, Xwayland, dbus-run-session and gdbus; the GPU may be a software one.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
for tool in mutter Xwayland dbus-run-session gdbus wmctrl xprop; do
  command -v "$tool" >/dev/null || { echo "$tool is missing (sudo apt install mutter xwayland dbus-bin libglib2.0-bin wmctrl x11-utils)"; exit 2; }
done
profile=${WINDOW_E2E_PROFILE:-dev}
cargo build --profile "$profile" -p zelazo-example-gallery -p zelazo-example-camera_wall
work=tmp/window-e2e-mutter
mkdir -p "$work"
target="target/$([ "$profile" = dev ] && echo debug || echo "$profile")"
display="zelazo-e2e-$$"
status="$work/status"
rm -f "$status"
# mutter's own exit status does not carry the command's, so the command leaves its status in a file.
env -u DISPLAY -u WAYLAND_DISPLAY GSETTINGS_BACKEND=memory dbus-run-session -- \
  mutter --headless --wayland --wayland-display "$display" --virtual-monitor 2560x1600 --virtual-monitor 1920x1080 -- \
  bash -c "python3 -I tools/mutter_e2e.py '$target/gallery' '$target/camera_wall' '$work'; echo \$? > '$status'" \
  2> >(grep -v -E 'dbus-daemon|fusermount|libmutter-Message|experimental feature|SpiRegistry|GNOME_KEYRING|pixman|^\*\*\* BUG \*\*\*$|^$' >&2)
[ "$(cat "$status" 2>/dev/null)" = 0 ]
