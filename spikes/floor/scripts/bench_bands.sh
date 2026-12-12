#!/usr/bin/env bash
# fast_image_resize has its own rayon parallelism (feature "rayon"), so FLOOR_BANDS=1 with FLOOR_THREADS=8 uses only its internal split.
here=$(cd "$(dirname "$0")" && pwd)
run() { name=$1; envs=$2; shift 2
  EXTRA_ENV="$envs" SHOT_AT=5 "$here/run_bin.sh" floor-cpu "$name" "$@" --duration-secs 10 2>&1 | grep -E "^load" | tr '\n' ' '; echo " $name"; }
for r in 1 2; do
  for mode in fir-bilinear fir-box; do
    for c in "4x4k30:--streams 4 --res 4k --fps 30" "1x4k60:--streams 1 --res 4k --fps 60" "9x1080p30:--streams 9 --res 1080 --fps 30"; do
      run "cpu-$mode-t8b1-${c%%:*}-r$r" "FLOOR_CPU_MODE=$mode FLOOR_THREADS=8 FLOOR_BANDS=1" --scenario video ${c#*:}
    done
  done
  run "cpu-fir-bilinear-t4b1-4x4k30-r$r" "FLOOR_CPU_MODE=fir-bilinear FLOOR_THREADS=4 FLOOR_BANDS=1" --scenario video --streams 4 --res 4k --fps 30
done
