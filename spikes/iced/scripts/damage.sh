#!/usr/bin/env bash
# Builds with the patched iced_tiny_skia (patches/iced_tiny_skia) into target-dmg and prints/outlines tiny-skia damage rects.
# usage: scripts/damage.sh --scenario list --backend cpu   (ICED_DAMAGE_DEBUG=1 stats only, =outline also draws magenta boxes)
cd "$(dirname "$0")/.."
CARGO_TARGET_DIR=target-dmg cargo build --config 'patch.crates-io.iced_tiny_skia.path="patches/iced_tiny_skia"' || exit 1
ICED_DAMAGE_DEBUG=${ICED_DAMAGE_DEBUG:-outline} target-dmg/debug/spike-iced "$@"
