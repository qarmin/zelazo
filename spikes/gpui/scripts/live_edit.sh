#!/bin/bash
# usage: live_edit.sh <name> <python-replace-old> <python-replace-new>; edits src/idle.rs, times until the Xvfb screen changes
cd "$(dirname "$0")/.."
export DISPLAY=:97
h() { import -window root -crop 1000x500+0+0 +repage rgb:- | md5sum | cut -c1-12; }
before=$(h)
python3 - "$2" "$3" <<'PY'
import sys
p='src/idle.rs'; s=open(p).read()
assert sys.argv[1] in s, "pattern not found"
open(p,'w').write(s.replace(sys.argv[1], sys.argv[2], 1))
PY
t0=$(date +%s.%N)
for i in $(seq 1 600); do
  now=$(h)
  if [ "$now" != "$before" ]; then
    t1=$(date +%s.%N); echo "$1: visible after $(echo "$t1 - $t0" | bc) s"; import -window root /tmp/gpui-live/live_$1.png; exit 0
  fi
  sleep 0.1
done
echo "$1: NOT visible after 60 s"
