#!/usr/bin/env bash
# Headless render + compare of the floor spikes: no window server needed (wgpu offscreen on lavapipe, CPU path in plain memory).
# usage: scripts/headless_check.sh   (builds release first if needed). Prints one labelled result per check; exit 1 on a failed check.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
cd "$here"
cargo build --release -q
out=tmp/headless; mkdir -p "$out"
args="--scenario video --streams 4 --res 1080"
t0=$(date +%s.%N)
for fmt in rgba i420 nv12; do FLOOR_FORMAT=$fmt ./target/release/spike-floor $args --screenshot "$out/gpu-$fmt.png" 2>/dev/null; done
for mode in nearest rows fir-bilinear fir-box; do FLOOR_CPU_MODE=$mode ./target/release/floor-cpu $args --screenshot "$out/cpu-$mode.png" 2>/dev/null; done
./target/release/floor-cpu --scenario idle --debug-overlay --screenshot "$out/idle-overlay.png" >"$out/idle-hit-dump.txt" 2>/dev/null
echo "render time: $(awk -v s=$t0 -v e=$(date +%s.%N) 'BEGIN{printf "%.2f", e-s}') s for 9 images"
fail=0
check() { # label a b max_percent fuzz
  local r pct; r=$(../tools/compare.sh "$out/$2" "$out/$3" "$5"); pct=${r##* }; pct=${pct%\%}
  if awk -v p="$pct" -v m="$4" 'BEGIN{exit !(p<=m)}'; then echo "PASS $1: $r"; else echo "FAIL $1: $r (limit $4%)"; fail=1; fi
}
check "wgpu rgba vs wgpu i420 (colour conversion in shader)" gpu-rgba.png gpu-i420.png 0.5 3
check "wgpu i420 vs wgpu nv12 (must be identical)" gpu-i420.png gpu-nv12.png 0.0 0
check "wgpu rgba vs cpu nearest (filter differs)" gpu-rgba.png cpu-nearest.png 2 3
check "cpu nearest vs cpu rows (must be identical)" cpu-nearest.png cpu-rows.png 0.0 0
check "cpu fir-bilinear vs wgpu rgba (both bilinear-ish)" cpu-fir-bilinear.png gpu-rgba.png 2 3
r=$(../tools/compare.sh "$out/gpu-rgba.png" "$out/idle-overlay.png" 1); pct=${r##* }; pct=${pct%\%}
if awk -v p="$pct" 'BEGIN{exit !(p>50)}'; then echo "PASS negative control (video vs idle scene must differ): $r"; else echo "FAIL negative control: $r"; fail=1; fi
grep -q "RECEIVES INPUT" "$out/idle-hit-dump.txt" && echo "PASS hit-test dump has a winner: $(sed -n 2p "$out/idle-hit-dump.txt" | tr -s ' ')"
exit $fail
