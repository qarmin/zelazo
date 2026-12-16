#!/usr/bin/env bash
# Clean release build time (dependencies included) and binary size of four tiny programs: baseline, tiny-skia, vello_cpu, both.
set -euo pipefail
cd "$(dirname "$0")/.."
out=$(realpath -m ../../tmp/spikes/vello/size)
mkdir -p "$out"
declare -A deps=(
  [baseline]=""
  [skia]='tiny-skia = "0.12.0"'
  [vello]='vello_cpu = "0.5.0"'
  [vello_min]='vello_cpu = { version = "0.5.0", default-features = false, features = ["std", "u8_pipeline"] }'
  [both]=$'tiny-skia = "0.12.0"\nvello_cpu = "0.5.0"'
)
for variant in baseline skia vello vello_min both; do
  dir=$(mktemp -d "$out/build.XXXXXX")
  mkdir "$dir/src"
  cp Cargo.lock "$dir/"
  cp "size_probe/${variant%_min}.rs" "$dir/src/main.rs"
  printf '[package]\nname = "probe"\nversion = "0.1.0"\nedition = "2024"\n\n[workspace]\n\n[dependencies]\n%s\n\n[profile.release]\ndebug = 0\n' "${deps[$variant]}" >"$dir/Cargo.toml"
  start=$(date +%s.%N)
  (cd "$dir" && cargo build --release --quiet 2>"$out/$variant.log")
  end=$(date +%s.%N)
  bin="$dir/target/release/probe"
  strip -o "$bin.stripped" "$bin"
  printf '%s jobs=%s build_s=%.1f binary_bytes=%d stripped_bytes=%d\n' "$variant" "${CARGO_BUILD_JOBS:-all}" "$(echo "$end - $start" | bc)" "$(stat -c %s "$bin")" "$(stat -c %s "$bin.stripped")"
  rm -rf "$dir"
done
