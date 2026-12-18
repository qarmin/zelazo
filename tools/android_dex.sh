#!/usr/bin/env bash
# Rebuilds crates/zelazo-android/dex/bridge.dex from crates/zelazo-android/java (needs javac, the Android SDK's d8 and android.jar). The dex is committed, so a normal build needs none of these.
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
sdk="${ANDROID_HOME:?ANDROID_HOME is not set}"
d8="$(ls -d "$sdk"/build-tools/*/d8 | sort -V | tail -1)"
jar="$(ls -d "$sdk"/platforms/android-*/android.jar | sort -V | tail -1)"
work="$root/tmp/android_dex"
rm -rf "$work"
mkdir -p "$work/classes"
javac --release 8 -Xlint:-options -cp "$jar" -d "$work/classes" "$root"/crates/zelazo-android/java/rs/zelazo/bridge/*.java
"$d8" --min-api 26 --lib "$jar" --output "$work" "$work"/classes/rs/zelazo/bridge/*.class
cp "$work/classes.dex" "$root/crates/zelazo-android/dex/bridge.dex"
echo "built $(wc -c < "$root/crates/zelazo-android/dex/bridge.dex") bytes: crates/zelazo-android/dex/bridge.dex"
