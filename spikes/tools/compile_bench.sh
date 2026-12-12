#!/usr/bin/env bash
# usage: compile_bench.sh <spike_dir>  -> appends one TSV row to results/compile.tsv
# Measures clean dev, clean release, incremental edit dev/release (appends a comment to src/main.rs), binary sizes.
# Uses the user's global cargo config (clang + mold). Run it with nothing else compiling, or the numbers are noise.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
dir=$(cd "$1" && pwd); toolkit=$(basename "$dir")
pkg=$(sed -n 's/^name *= *"\(.*\)"/\1/p' "$dir/Cargo.toml" | head -1)
cd "$dir"
t() { local s=$(date +%s.%N); "$@" >/dev/null 2>"$dir/.build.log" || { echo "FAILED: $*" >&2; tail -20 "$dir/.build.log" >&2; exit 1; }; awk -v s="$s" -v e="$(date +%s.%N)" 'BEGIN{printf "%.1f", e-s}'; }
cp src/main.rs /tmp/.main.rs.bak.$$; trap 'cp /tmp/.main.rs.bak.$$ src/main.rs; rm -f /tmp/.main.rs.bak.$$' EXIT
rm -rf target
cd=$(t cargo build)
dev_edit=$(echo "// bench $RANDOM" >> src/main.rs; t cargo build)
dev_edit2=$(echo "// bench $RANDOM" >> src/main.rs; t cargo build)
cr=$(t cargo build --release)
rel_edit=$(echo "// bench $RANDOM" >> src/main.rs; t cargo build --release)
size() { du -m "target/$1/$pkg" | cut -f1; }
pk=$(grep -c '^name = ' Cargo.lock)
mkdir -p "$root/results"
[ -f "$root/results/compile.tsv" ] || printf 'toolkit\tdate\tclean_dev_s\tdev_edit_s\tdev_edit2_s\tclean_release_s\trelease_edit_s\tdev_bin_mb\trelease_bin_mb\tpackages\n' > "$root/results/compile.tsv"
printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$toolkit" "$(date +%F)" "$cd" "$dev_edit" "$dev_edit2" "$cr" "$rel_edit" "$(size debug)" "$(size release)" "$pk" | tee -a "$root/results/compile.tsv"
