#!/usr/bin/env bash
# Builds every test of the workspace for aarch64 (static musl, via cargo-zigbuild) and runs it under qemu-user.
# Golden images, pinned glyph positions and scene hashes must match the ones made on x86_64: this is the cross-architecture determinism check.
# usage: tools/test_qemu_aarch64.sh [cargo test filter args are not supported; it runs everything]
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
target=aarch64-unknown-linux-musl
command -v qemu-aarch64 >/dev/null || { echo "qemu-aarch64 is missing (sudo apt install qemu-user)"; exit 2; }
rustup target list --installed | grep -qx "$target" || rustup target add "$target"
dir=${CARGO_TARGET_DIR_AARCH64:-target/qemu-aarch64}
executables=$(cargo zigbuild --workspace --tests --release --target "$target" --target-dir "$dir" --message-format=json 2>/dev/null \
  | python3 -I -c '
import json, sys
for line in sys.stdin:
    try: message = json.loads(line)
    except ValueError: continue
    if message.get("reason") == "compiler-artifact" and message.get("profile", {}).get("test") and message.get("executable"):
        print(message["executable"])')
[ -n "$executables" ] || { echo "no test executables were built"; exit 1; }
failed=0
for executable in $executables; do
  name=$(basename "$executable")
  # A static binary under qemu cannot load a graphics driver; the GPU tests say so themselves with this variable.
  if output=$(ZELAZO_NO_GPU=1 qemu-aarch64 "$executable" 2>&1); then
    echo "ok     $name  $(echo "$output" | grep -E '^test result' | head -1)"
  else
    echo "FAILED $name"; echo "$output" | tail -20; failed=1
  fi
done
exit $failed
