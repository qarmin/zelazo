#!/usr/bin/env bash
# Prioritised floor matrix (pass 1 over all configs, then pass 2). usage: bench_matrix.sh   Results: spikes/results/floor-<name>.json, log in tmp/bench.log
# Skips names that already have a json result. Takes the shared benchmark lock per run (inside run_bin.sh).
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
CASES=("1x1080p30:--streams 1 --res 1080 --fps 30" "4x1080p30:--streams 4 --res 1080 --fps 30" "9x1080p30:--streams 9 --res 1080 --fps 30" "4x4k30:--streams 4 --res 4k --fps 30" "1x4k60:--streams 1 --res 4k --fps 60")
run() { # name envs bin args...
  local name=$1 envs=$2 bin=$3; shift 3
  [ -f "$here/../../results/floor-$name.json" ] && return
  EXTRA_ENV="$envs" SHOT_AT=5 "$here/run_bin.sh" "$bin" "$name" "$@" --duration-secs 10 2>&1 | grep -E "^load" | tr '\n' ' '; echo " $name"
}
for r in 1 2; do
  for fmt in rgba i420; do for c in "${CASES[@]}"; do
    run "gpu-$fmt-${c%%:*}-r$r" "FLOOR_FORMAT=$fmt" spike-floor --scenario video ${c#*:}
  done; done
  for mt in "nearest 1" "rows 1" "fir-bilinear 1" "fir-box 1" "rows 8" "fir-bilinear 8"; do
    set -- $mt
    for c in "${CASES[@]}"; do
      run "cpu-$1-t$2-${c%%:*}-r$r" "FLOOR_CPU_MODE=$1 FLOOR_THREADS=$2" floor-cpu --scenario video ${c#*:}
    done
  done
  for c in "${CASES[@]:0:1}" "${CASES[@]:3:1}"; do
    run "gpu-nv12-${c%%:*}-r$r" "FLOOR_FORMAT=nv12" spike-floor --scenario video ${c#*:}
  done
  for fmt in rgba i420; do run "gpu-$fmt-4x1080p30-lp4-r$r" "FLOOR_FORMAT=$fmt LP_NUM_THREADS=4" spike-floor --scenario video --streams 4 --res 1080 --fps 30; done
  c=${CASES[3]}
  run "cpu-fir-nearest-t1-${c%%:*}-r$r" "FLOOR_CPU_MODE=fir-nearest FLOOR_THREADS=1" floor-cpu --scenario video ${c#*:}
  run "cpu-nearest-t8-${c%%:*}-r$r" "FLOOR_CPU_MODE=nearest FLOOR_THREADS=8" floor-cpu --scenario video ${c#*:}
  run "cpu-fir-box-t8-${c%%:*}-r$r" "FLOOR_CPU_MODE=fir-box FLOOR_THREADS=8" floor-cpu --scenario video ${c#*:}
done
