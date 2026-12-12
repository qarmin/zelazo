#!/bin/bash
cd "$(dirname "$0")/../.."
log=results/gpui-load.log
run() { # name, env, args...
  n=$1; e=$2; shift 2
  echo "$(date +%T) $n load: $(cut -d' ' -f1-3 /proc/loadavg)" >> $log
  EXTRA_ENV="$e" tools/run_scenario.sh gpui "$n" "$@" > /dev/null 2>&1 || echo "FAILED $n" >> $log
}
for r in 1 2; do
  run idle-r$r "" --scenario idle --duration-secs 10
  run video-1x1080p30-r$r "" --scenario video --streams 1 --res 1080 --fps 30 --duration-secs 10
  run video-4x1080p30-r$r "" --scenario video --streams 4 --res 1080 --fps 30 --duration-secs 10
  run video-9x1080p30-r$r "" --scenario video --streams 9 --res 1080 --fps 30 --duration-secs 10
  run video-4x4k30-r$r "" --scenario video --streams 4 --res 4k --fps 30 --duration-secs 10
  run video-1x4k60-r$r "" --scenario video --streams 1 --res 4k --fps 60 --duration-secs 10
  run video-4x1080p30-lp4-r$r "LP_NUM_THREADS=4" --scenario video --streams 4 --res 1080 --fps 30 --duration-secs 10
  run list-r$r "" --scenario list --duration-secs 10
  run list-table-r$r "GPUI_LIST_TABLE=1" --scenario list --duration-secs 10
  run editor-5mb-r$r "" --scenario editor --duration-secs 10
done
run editor-100k "" --scenario editor --text-bytes 100000 --duration-secs 10
run editor-1mb "" --scenario editor --text-bytes 1000000 --duration-secs 10
run widgets-r1 "" --scenario widgets --duration-secs 10
run list-100k-rows "" --scenario list --rows 100000 --duration-secs 10
echo "$(date +%T) DONE" >> $log
