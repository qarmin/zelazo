#!/usr/bin/env bash
# usage: measure.sh <project>... ; appends rows to ../../results/floor-stack.tsv, deletes each target dir afterwards.
# Sequential on purpose. load1 = 1-minute loadavg at start / end of each build (compare with other agents compiling).
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=$(cd "$here/../.." && pwd)/results/floor-stack.tsv
[ -f "$out" ] || printf 'project\tdate\tclean_dev_s\tdev_edit_s\tclean_release_s\tdev_bin_mb\trelease_bin_mb\tlock_packages\tcompiled_crates_dev\ttarget_mb_dev\ttarget_mb_release\tload_dev\tload_edit\tload_release\tstatus\n' > "$out"
load() { cut -d' ' -f1 /proc/loadavg; }
for p in "$@"; do
  cd "$here/$p" || continue
  rm -rf target; status=ok
  l0=$(load); s=$(date +%s.%N); cargo build >"$here/$p/.dev.log" 2>&1 || status=dev_failed; e=$(date +%s.%N); l1=$(load)
  cd_s=$(awk -v s=$s -v e=$e 'BEGIN{printf "%.1f", e-s}'); crates=$(grep -c '^ *Compiling' "$here/$p/.dev.log")
  dev_mb=$(du -m "target/debug/$p" 2>/dev/null | cut -f1); tdev=$(du -sm target | cut -f1)
  cp src/main.rs .main.bak; echo "// edit $RANDOM" >> src/main.rs
  l2=$(load); s=$(date +%s.%N); cargo build >/dev/null 2>&1 || status=edit_failed; e=$(date +%s.%N); l3=$(load)
  edit_s=$(awk -v s=$s -v e=$e 'BEGIN{printf "%.1f", e-s}'); cp .main.bak src/main.rs; rm .main.bak
  l4=$(load); s=$(date +%s.%N); cargo build --release >"$here/$p/.rel.log" 2>&1 || status=release_failed; e=$(date +%s.%N); l5=$(load)
  rel_s=$(awk -v s=$s -v e=$e 'BEGIN{printf "%.1f", e-s}')
  rel_mb=$(du -m "target/release/$p" 2>/dev/null | cut -f1); trel=$(du -sm target | cut -f1)
  pk=$(grep -c '^name = ' Cargo.lock)
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$p" "$(date +%F)" "$cd_s" "$edit_s" "$rel_s" "$dev_mb" "$rel_mb" "$pk" "$crates" "$tdev" "$trel" "$l0-$l1" "$l2-$l3" "$l4-$l5" "$status" | tee -a "$out"
  rm -rf target
done
