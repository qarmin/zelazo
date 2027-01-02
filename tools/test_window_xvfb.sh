#!/usr/bin/env bash
# Runs the editor and camera_wall examples in a real window on a private X server (Xvfb) and checks it end to end: input through X,
# pixels on screen equal to the reference CPU frame, nothing presented while idle, the clipboard shared with another
# program. See tools/window_e2e.py.
# Needs Xvfb, xdotool and ImageMagick (import, convert); the GPU may be a software one (lavapipe).
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
for tool in xvfb-run xdotool import convert; do
  command -v "$tool" >/dev/null || { echo "$tool is missing (sudo apt install xvfb xdotool imagemagick)"; exit 2; }
done
profile=${WINDOW_E2E_PROFILE:-dev}
cargo build --profile "$profile" -p zelazo-example-editor -p zelazo-example-camera_wall -p zelazo-example-file_table -p zelazo-example-log_viewer -p zelazo-example-dashboard -p zelazo-example-canvas_graph -p zelazo-example-gallery
cargo build --profile "$profile" -p zelazo-shell --example clipboard_probe --example quit_probe
work=tmp/window-e2e
mkdir -p "$work"
target="target/$([ "$profile" = dev ] && echo debug || echo "$profile")"
# Every way of drawing: the GPU renderers, wgpu and glow (compared with a tolerance), and the CPU frame shown as a
# texture (exact), wgpu once more on a display with one and a half pixels per unit of layout, and all of them without
# the render thread (everything on the window's thread).
for run in gpu:1:1 glow:1:1 cpu:1:1 gpu:1.5:1 gpu:1:0 glow:1:0 cpu:1:0; do
  IFS=: read -r renderer scale thread <<<"$run"
  echo "--- ZELAZO_RENDERER=$renderer, display scale $scale, ZELAZO_RENDER_THREAD=$thread"
  # Without WAYLAND_DISPLAY winit must take the X server started here, not the desktop's compositor.
  # The caret starts steady, so the screen can be compared with a screenshot; the script switches blinking on itself.
  env -u WAYLAND_DISPLAY ZELAZO_RENDERER="$renderer" WINIT_X11_SCALE_FACTOR="$scale" ZELAZO_CARET_BLINK=0 \
    ZELAZO_RENDER_THREAD="$thread" xvfb-run -a -s "-screen 0 1280x800x24" \
    python3 -I tools/window_e2e.py "$target/editor" "$work/$renderer-x$scale-thread$thread" "$target/examples/clipboard_probe"
done
# The glow renderer once more as it draws where there is only OpenGL ES 2.0: six vertices a quad, no integers in shaders.
echo "--- ZELAZO_RENDERER=glow, ZELAZO_GL_API=gles2"
env -u WAYLAND_DISPLAY ZELAZO_RENDERER=glow ZELAZO_GL_API=gles2 WINIT_X11_SCALE_FACTOR=1 ZELAZO_CARET_BLINK=0 \
  xvfb-run -a -s "-screen 0 1280x800x24" \
  python3 -I tools/window_e2e.py "$target/editor" "$work/glow-gles2" "$target/examples/clipboard_probe"
env -u WAYLAND_DISPLAY ZELAZO_RENDERER=glow ZELAZO_GL_API=gles2 xvfb-run -a -s "-screen 0 1280x800x24" \
  python3 -I tools/gallery_e2e.py "$target/gallery" "$work/gallery-glow-gles2"
# How a window opens: the pixels asked for on a display that reports a scale of 2 (--unscaled), without a border, fixed.
echo "--- window modes"
env -u WAYLAND_DISPLAY ZELAZO_RENDERER=cpu WINIT_X11_SCALE_FACTOR=2 xvfb-run -a -s "-screen 0 1280x800x24" \
  python3 -I tools/window_mode_e2e.py "$target/editor" "$work/modes"
echo "--- quitting while a task runs"
env -u WAYLAND_DISPLAY xvfb-run -a -s "-screen 0 1280x800x24" python3 -I tools/quit_e2e.py "$target/examples/quit_probe"
# Renderers that fail while the editor runs: the next one takes the window over.
echo "--- failing renderers"
env -u WAYLAND_DISPLAY WINIT_X11_SCALE_FACTOR=1 ZELAZO_CARET_BLINK=0 xvfb-run -a -s "-screen 0 1280x800x24" \
  python3 -I tools/fallback_e2e.py "$target/editor" "$work/fallback"
# Live video: simulated MJPEG cameras on their own threads drive the window without input, with every renderer.
for renderer in gpu glow cpu; do
  echo "--- camera wall, ZELAZO_RENDERER=$renderer"
  env -u WAYLAND_DISPLAY ZELAZO_RENDERER="$renderer" xvfb-run -a -s "-screen 0 1280x800x24" \
    python3 -I tools/camera_wall_e2e.py "$target/camera_wall" "$work/camera-wall-$renderer"
done
# The table: a real drag on a column grip, the wheel over the rows, a click and End.
for renderer in gpu cpu; do
  echo "--- file table, ZELAZO_RENDERER=$renderer"
  env -u WAYLAND_DISPLAY ZELAZO_RENDERER="$renderer" xvfb-run -a -s "-screen 0 1280x800x24" \
    python3 -I tools/file_table_e2e.py "$target/file_table" "$work/file-table-$renderer"
done
# A live log: lines from a chain of background tasks arrive without input, the filter is typed through X.
echo "--- log viewer"
env -u WAYLAND_DISPLAY xvfb-run -a -s "-screen 0 1280x800x24" \
  python3 -I tools/log_viewer_e2e.py "$target/log_viewer" "$work/log-viewer"
# Two windows painted by one thread, each with an OpenGL context of its own to make current in turn.
echo "--- log viewer, ZELAZO_RENDERER=glow, ZELAZO_RENDER_THREAD=0"
env -u WAYLAND_DISPLAY ZELAZO_RENDERER=glow ZELAZO_RENDER_THREAD=0 xvfb-run -a -s "-screen 0 1280x800x24" \
  python3 -I tools/log_viewer_e2e.py "$target/log_viewer" "$work/log-viewer-glow-one-thread"
# Live readings of this machine drive the window and its chart without input.
echo "--- dashboard"
env -u WAYLAND_DISPLAY xvfb-run -a -s "-screen 0 1280x800x24" \
  python3 -I tools/dashboard_e2e.py "$target/dashboard" "$work/dashboard"
# A node graph: a real mouse drag moves a card and its edges, a port and a card connect.
for renderer in gpu cpu; do
  echo "--- canvas graph, ZELAZO_RENDERER=$renderer"
  env -u WAYLAND_DISPLAY ZELAZO_RENDERER="$renderer" xvfb-run -a -s "-screen 0 1280x800x24" \
    python3 -I tools/canvas_graph_e2e.py "$target/canvas_graph" "$work/canvas-graph-$renderer"
done
# Hot reload level 2: a touched source rebuilds and restarts settings in the state it had.
echo "--- hot restart"
env -u WAYLAND_DISPLAY xvfb-run -a python3 -I tools/hot_restart_e2e.py
# Every widget: the gallery's tabs clicked through, the screen against the reference on every page, every renderer.
for renderer in gpu glow cpu; do
  echo "--- gallery, ZELAZO_RENDERER=$renderer"
  env -u WAYLAND_DISPLAY ZELAZO_RENDERER="$renderer" xvfb-run -a -s "-screen 0 1280x800x24" \
    python3 -I tools/gallery_e2e.py "$target/gallery" "$work/gallery-$renderer"
done
