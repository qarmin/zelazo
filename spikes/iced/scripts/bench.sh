#!/usr/bin/env bash
# usage: scripts/bench.sh <group>   groups: idle widgets list editor video lp
# Runs the measurement matrix sequentially through tools/run_scenario.sh (release build required) and logs load per run.
set -u
cd "$(dirname "$0")/../.."
R=tools/run_scenario.sh
run() {
  local name=$1; shift
  echo "load=$(cut -d' ' -f1 /proc/loadavg) :: $name :: $*"
  timeout 3000 $R iced "$name" "$@" 2>&1 | grep -v 'libEGL\|XDG\|^wrote'
  [ -f "results/iced-$name.json" ] && echo "load_after=$(cut -d' ' -f1 /proc/loadavg)" >> "results/iced-$name.load"
}
two() { local n=$1; shift; for i in 1 2; do run "$n-$i" "$@"; done; }
case $1 in
idle)
  for b in gpu cpu; do two idle-$b --scenario idle --backend $b; done
  for b in gpu cpu; do two widgets-$b --scenario widgets --backend $b; done ;;
list)
  for b in gpu cpu; do two list-$b --scenario list --backend $b; done
  two list-cpu-overlay --scenario list --backend cpu --debug-overlay
  two list-gpu-overlay --scenario list --backend gpu --debug-overlay ;;
editor)
  for b in gpu cpu; do
    for n in 100000 1000000; do EXTRA_ENV="SPIKE_ICED_EDITOR=stock" two editor-stock-$n-$b --scenario editor --text-bytes $n --backend $b --duration-secs 12; done
    EXTRA_ENV="SPIKE_ICED_EDITOR=stock" two editor-stock-5000000-$b --scenario editor --text-bytes 5000000 --backend $b --duration-secs 12
    for n in 100000 5000000; do EXTRA_ENV="SPIKE_ICED_EDITOR=custom" two editor-custom-$n-$b --scenario editor --text-bytes $n --backend $b --duration-secs 12; done
  done ;;
video)
  while read -r tag streams res fps; do
    for b in gpu cpu; do EXTRA_ENV="SPIKE_ICED_VIDEO=handle" two video-handle-$tag-$b --scenario video --streams $streams --res $res --fps $fps --backend $b; done
    EXTRA_ENV="SPIKE_ICED_VIDEO=shader" two video-shader-$tag-gpu --scenario video --streams $streams --res $res --fps $fps --backend gpu
  done <<'M'
1x1080p30 1 1080 30
4x1080p30 4 1080 30
9x1080p30 9 1080 30
4x4kp30 4 4k 30
1x4kp60 1 4k 60
M
  ;;
lp)
  LP_NUM_THREADS=4 two video-handle-4x1080p30-gpu-lp4 --scenario video --streams 4 --res 1080 --fps 30 --backend gpu
  LP_NUM_THREADS=4 EXTRA_ENV="SPIKE_ICED_VIDEO=shader" two video-shader-4x1080p30-gpu-lp4 --scenario video --streams 4 --res 1080 --fps 30 --backend gpu ;;
esac
