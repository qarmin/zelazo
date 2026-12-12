#!/usr/bin/env bash
# usage: run_bin.sh <bin> <result-name> [app args...]  (like tools/run_scenario.sh but selects any bin of spike-floor)
# writes spikes/results/floor-<result-name>.json and .png (X screenshot at SHOT_AT s). env: SHOT_AT, LP_NUM_THREADS, EXTRA_ENV="A=1 B=2"
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
results=$(cd "$here/.." && pwd)/results
bin="$here/target/release/$1"; name=$2; shift 2
[ -x "$bin" ] || { echo "missing $bin"; exit 2; }
mkdir -p "$results"
exec 9>/tmp/zelazo-bench.lock
flock 9
disp=$((100 + RANDOM % 800))
Xvfb ":$disp" -screen 0 1920x1200x24 -nolisten tcp >/dev/null 2>&1 &
xpid=$!
trap 'kill $xpid 2>/dev/null || true' EXIT
sleep 0.5
( sleep "${SHOT_AT:-4}"; DISPLAY=":$disp" import -window root "$results/floor-$name.png" 2>/dev/null || true ) &
echo "load: $(cut -d' ' -f1-3 /proc/loadavg)" >&2
env DISPLAY=":$disp" ${EXTRA_ENV:-} "$bin" "$@" --out "$results/floor-$name.json"
wait %2 2>/dev/null || true
echo "load after: $(cut -d' ' -f1-3 /proc/loadavg)" >&2
