#!/usr/bin/env bash
# Edit-rebuild time of every workspace crate: after a one line edit to the crate's lib.rs or main.rs, how long does
# `cargo test --no-run -p <crate>` take? This is the loop an AI or a person runs all day, so it has a budget.
# The edit is reverted on exit. Run it with nothing else compiling. Exit code 1 when any crate is over the budget.
# env: BUDGET_SECONDS (default 3.0), TRIALS (default 3, the median counts)
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
budget=${BUDGET_SECONDS:-3.0}
trials=${TRIALS:-3}
sources=$(cargo metadata --no-deps --format-version 1 | python3 -I -c '
import json, os, sys
meta = json.load(sys.stdin)
for package in meta["packages"]:
    for target in package["targets"]:
        if "lib" in target["kind"] or "bin" in target["kind"]:
            print(package["name"] + "\t" + target["src_path"])
            break')
backup=$(mktemp -d)
current=""
restore() { [ -n "$current" ] && [ -f "$backup/orig" ] && cp "$backup/orig" "$current"; rm -rf "$backup"; }
trap restore EXIT
printf '%-28s %10s %10s\n' crate median_s status
over=0
while IFS=$'\t' read -r name source; do
  cargo test --no-run -p "$name" >/dev/null 2>&1 || { echo "cannot build $name"; exit 2; }
  cp "$source" "$backup/orig"; current=$source
  times=()
  for trial in $(seq 1 "$trials"); do
    echo "// build_times probe $trial" >> "$source"
    start=$(date +%s.%N)
    cargo test --no-run -p "$name" >/dev/null 2>&1
    times+=("$(echo "$(date +%s.%N) - $start" | bc)")
  done
  cp "$backup/orig" "$source"; current=""
  median=$(printf '%s\n' "${times[@]}" | sort -n | sed -n "$(( (trials + 1) / 2 ))p")
  status=ok
  if (( $(echo "$median > $budget" | bc -l) )); then status="OVER BUDGET"; over=1; fi
  printf '%-28s %10.2f %10s\n' "$name" "$median" "$status"
done <<< "$sources"
echo "budget: ${budget}s per crate (median of ${trials})"
exit $over
