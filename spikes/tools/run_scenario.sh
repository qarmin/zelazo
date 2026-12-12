#!/usr/bin/env bash
# usage: run_scenario.sh <spike_dir> <name> [app args...]
# Runs target/release/<package> under a private Xvfb (llvmpipe, i.e. no real GPU), writes results/<toolkit>-<name>.json
# and results/<toolkit>-<name>.png (X screenshot taken SHOT_AT seconds after start, default 4).
# env: SHOT_AT, LP_NUM_THREADS (llvmpipe threads), EXTRA_ENV="A=1 B=2"
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
dir=$(cd "$1" && pwd); name=$2; shift 2
toolkit=$(basename "$dir")
pkg=$(sed -n 's/^name *= *"\(.*\)"/\1/p' "$dir/Cargo.toml" | head -1)
bin="$dir/target/release/$pkg"
[ -x "$bin" ] || { echo "missing $bin (cargo build --release first)"; exit 2; }
mkdir -p "$root/results"
exec 9>/tmp/zelazo-bench.lock
flock 9
disp=$((100 + RANDOM % 800))
Xvfb ":$disp" -screen 0 1920x1200x24 -nolisten tcp >/dev/null 2>&1 &
xpid=$!
trap 'kill $xpid 2>/dev/null || true' EXIT
sleep 0.5
( sleep "${SHOT_AT:-4}"; DISPLAY=":$disp" import -window root "$root/results/$toolkit-$name.png" 2>/dev/null || true ) &
env DISPLAY=":$disp" ${EXTRA_ENV:-} "$bin" "$@" --out "$root/results/$toolkit-$name.json"
wait %2 2>/dev/null || true
echo "wrote $root/results/$toolkit-$name.json"
