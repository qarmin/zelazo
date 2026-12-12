#!/bin/bash
# starts Xvfb :97 and dx serve --hot-patch; logs to /tmp/gpui-live/dx.log, pids to tmp/*.pid
cd "$(dirname "$0")/.."
Xvfb :97 -screen 0 1920x1200x24 -nolisten tcp >/dev/null 2>&1 &
echo $! > /tmp/gpui-live/xvfb.pid
sleep 1
export DISPLAY=:97
setsid nohup .dx/bin/dx serve --hot-patch --linux --bin spike-gpui --features hot-reload --interactive false --verbose --open false "--args=--scenario idle --duration-secs 900 --out /tmp/live.json" > /tmp/gpui-live/dx.log 2>&1 &
echo $! > /tmp/gpui-live/dx.pid
