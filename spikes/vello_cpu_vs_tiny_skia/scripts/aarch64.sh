#!/usr/bin/env bash
# Cross-architecture determinism: the same output hashes on x86_64 and on aarch64 under qemu-user.
set -euo pipefail
cd "$(dirname "$0")/.."
target=aarch64-unknown-linux-musl
mkdir -p ../../tmp/logs
cargo zigbuild --release --target "$target" --target-dir target/aarch64
cargo run --release -- hashes >../../tmp/logs/vello_hashes_x86.txt
qemu-aarch64 "target/aarch64/$target/release/spike-vello-cpu" hashes >../../tmp/logs/vello_hashes_aarch64.txt
diff <(tail -n +2 ../../tmp/logs/vello_hashes_x86.txt) <(tail -n +2 ../../tmp/logs/vello_hashes_aarch64.txt) && echo "IDENTICAL on x86_64 and aarch64"
