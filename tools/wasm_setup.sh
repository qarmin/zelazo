#!/usr/bin/env bash
# The browser tooling a build and a headless test run need, installed into the mounted ~/.cargo and ~/.rustup, so it is
# done once. wasm-opt (binaryen) and Chromium (Playwright, /opt/ms-playwright) come with the sandbox image.
set -euo pipefail

rustup target add wasm32-unknown-unknown >&2
command -v wasm-bindgen >/dev/null || cargo install --locked wasm-bindgen-cli >&2
command -v wasm-opt >/dev/null || echo "WARNING: wasm-opt is missing (binaryen, in the image after a rebuild)" >&2
test -d "${PLAYWRIGHT_BROWSERS_PATH:-/opt/ms-playwright}" || echo "WARNING: no Playwright browsers" >&2
echo "==> wasm tooling ready" >&2
