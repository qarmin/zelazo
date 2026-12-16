#!/usr/bin/env bash
# Cross-architecture determinism: the same output hashes on x86_64 and on aarch64 under qemu-user.
set -euo pipefail
cd "$(dirname "$0")/.."
target=aarch64-unknown-linux-musl
mkdir -p ../../tmp/logs
cargo zigbuild --release --target "$target" --target-dir target/aarch64
cargo run --release -- hashes >../../tmp/logs/vello_hashes_x86.txt
qemu-aarch64 "target/aarch64/$target/release/spike-vello-cpu" hashes >../../tmp/logs/vello_hashes_aarch64.txt
diff <(grep -v '^arch' ../../tmp/logs/vello_hashes_x86.txt | grep -v '^LEVELS') <(grep -v '^arch' ../../tmp/logs/vello_hashes_aarch64.txt | grep -v '^LEVELS') && echo "IDENTICAL on x86_64 and aarch64"
echo "x86_64 levels with differing output:"; grep LEVELS ../../tmp/logs/vello_hashes_x86.txt | grep -v "distinct outputs 1 of"
echo "aarch64 levels with differing output:"; grep LEVELS ../../tmp/logs/vello_hashes_aarch64.txt | grep -v "distinct outputs 1 of" || echo "none"

# 32-bit ARM (Cortex-A9 class): fearless_simd has no SIMD level for it, vello_cpu runs the scalar fallback
cargo build --release --target armv7-unknown-linux-gnueabihf --target-dir target/armv7
qemu-arm -L /usr/arm-linux-gnueabihf target/armv7/armv7-unknown-linux-gnueabihf/release/spike-vello-cpu hashes >../../tmp/logs/vello_hashes_armv7.txt
diff <(grep -v '^arch' ../../tmp/logs/vello_hashes_x86.txt | grep -v '^LEVELS') <(grep -v '^arch' ../../tmp/logs/vello_hashes_armv7.txt | grep -v '^LEVELS') || echo "armv7 differs from x86_64 in the lines above"
