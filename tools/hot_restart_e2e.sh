#!/usr/bin/env bash
# Hot reload level 2 end to end (needs an X server, run under xvfb-run): settings starts through tools/hot_restart.py,
# the protocol moves it to the appearance page, a source is touched, and after the rebuild and restart the new
# process must show the same page.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
mkdir -p tmp/hot
log=tmp/hot/e2e.log
python3 -I tools/hot_restart.py settings > "$log" 2>&1 &
hot=$!
cleanup() { kill "$hot" 2>/dev/null || true; sleep 1; pkill -x settings 2>/dev/null || true; }
trap cleanup EXIT
for _ in $(seq 1 600); do grep -q "started pid" "$log" 2>/dev/null && break; sleep 0.1; done
call() {
  python3 -I -c 'import json, socket, sys
c = socket.socket(socket.AF_UNIX); c.connect("tmp/hot/settings.sock")
c.sendall((sys.argv[1] + "\n").encode()); print(c.makefile("r").readline())' "$1"
}
call '{"jsonrpc":"2.0","id":1,"method":"input","params":{"action":"click","target":{"key":"nav-appearance"}}}' > /dev/null
call '{"jsonrpc":"2.0","id":1,"method":"input","params":{"action":"focus","target":{"key":"compact"}}}' > /dev/null
touch examples/settings/src/tr.rs
for _ in $(seq 1 1200); do grep -q "restarted pid" "$log" && break; sleep 0.2; done
grep -q "restarted pid" "$log" || { echo "FAILED: no restart"; cat "$log"; exit 1; }
tree=$(call '{"jsonrpc":"2.0","id":2,"method":"tree"}')
if echo "$tree" | grep -q '"appearance-title"' && [ "$(call '{"jsonrpc":"2.0","id":3,"method":"ui"}' | grep -c '"focus":"compact"')" = 1 ]; then
  echo "ok     $(grep 'restarted pid' "$log" | sed 's/.*restarted/restarted/')"
  echo "hot restart e2e passed"
else
  echo "FAILED: the restarted window lost its page or its focus"; cat "$log"; exit 1
fi
