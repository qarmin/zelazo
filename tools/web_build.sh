#!/usr/bin/env bash
# Usage: [WEB_APP=eguirs] tools/web_build.sh [--release | --deploy]
# Builds the gallery for wasm32-unknown-unknown and lays out a page in tmp/web: index.html, the wasm module and its script.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
profile=dev
dir=debug
case "${1:-}" in
    --release) profile=release; dir=release ;;
    --deploy) profile=deploy; dir=deploy ;;
esac
out="$root/tmp/web"
mkdir -p "$out"
cd "$root/tools/web_gallery"
features=()
if [[ "${WEB_APP:-gallery}" == eguirs ]]; then features=(--no-default-features --features eguirs); fi
cargo build --target wasm32-unknown-unknown --profile "$profile" "${features[@]}" >&2
wasm="target/wasm32-unknown-unknown/$dir/zelazo_example_web_gallery.wasm"
wasm-bindgen --target web --no-typescript --out-dir "$out" "$wasm" >&2
if [[ "$profile" != dev ]] && command -v wasm-opt >/dev/null; then
    wasm-opt -O2 --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-simd --enable-mutable-globals --enable-reference-types \
        -o "$out/zelazo_example_web_gallery_bg.wasm" "$out/zelazo_example_web_gallery_bg.wasm" >&2
fi
cp "$root/tools/web/index.html" "$out/index.html"
ls -l "$out" >&2
