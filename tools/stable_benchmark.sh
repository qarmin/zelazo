#!/usr/bin/env bash
# Compares the benchmarks of a base commit with the working tree, A-B-A on one machine: base, then the change, then
# the base again, so drift of the machine during the run shows as a difference between the two base runs. Builds are
# cached per commit in tmp/benchmark/builds; every run leaves its numbers and a report in tmp/benchmark/<run>/.
# Only warns: whether a change is acceptable is a human decision.
# usage: tools/stable_benchmark.sh REF [--quick] [--only SCENARIO]
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
ref=${1:?usage: tools/stable_benchmark.sh REF [--quick] [--only SCENARIO]}
shift
base=$(git rev-parse --verify "$ref^{commit}")
bench=tmp/benchmark
mkdir -p "$bench/builds"

binary_for_base() {
  local cached="$bench/builds/$base/zelazo-bench"
  if [ ! -x "$cached" ]; then
    local tree="$bench/worktrees/$base"
    [ -d "$tree" ] || git worktree add --detach "$tree" "$base" >/dev/null
    if [ ! -f "$tree/crates/zelazo-bench/Cargo.toml" ]; then
      echo "the base $ref ($base) predates the benchmarks" >&2
      exit 2
    fi
    (cd "$tree" && cargo build -q --release -p zelazo-bench --target-dir "$root/$bench/target")
    mkdir -p "$(dirname "$cached")"
    cp "$bench/target/release/zelazo-bench" "$cached"
    # The cached binary is all that is needed again; a left-over worktree would show in every `git worktree list`.
    git worktree remove --force "$tree"
  fi
  echo "$cached"
}

binary_for_change() {
  cargo build -q --release -p zelazo-bench
  if git diff --quiet HEAD && git diff --cached --quiet; then
    local head cached
    head=$(git rev-parse HEAD)
    cached="$bench/builds/$head/zelazo-bench"
    mkdir -p "$(dirname "$cached")"
    cp target/release/zelazo-bench "$cached"
    echo "$cached"
  else
    echo target/release/zelazo-bench
  fi
}

a=$(binary_for_base)
b=$(binary_for_change)
run="$bench/$(date +%Y%m%d-%H%M%S)"
mkdir -p "$run"
echo "--- A: $ref ($base)";   "$a" "$@" > "$run/a1.jsonl"
echo "--- B: working tree";   "$b" "$@" > "$run/b.jsonl"
echo "--- A again";           "$a" "$@" > "$run/a2.jsonl"
python3 -I tools/benchmark_report.py "$run" "$ref" | tee "$run/report.md"
