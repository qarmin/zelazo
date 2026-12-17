#!/usr/bin/env bash
# Builds the Android gallery, boots the AVD `zelazo` headless (needs /dev/kvm), installs and starts the app and takes a
# screenshot into tmp/screens/android.png. Logs: tmp/logs/android/. Leaves the emulator running; stop it with `adb emu kill`.
set -euo pipefail
cd "$(dirname "$0")/.."
ANDROID_NDK_HOME="$(ls -d "${ANDROID_HOME:?}"/ndk/*/ 2>/dev/null | sort -V | tail -1)"
ANDROID_NDK_HOME="${ANDROID_NDK_HOME%/}"
if [[ ! -f "${ANDROID_NDK_HOME}/source.properties" ]]; then
    echo "no NDK under ${ANDROID_HOME}/ndk (ANDROID_HOME=${ANDROID_HOME}); run tools/android_setup.sh" >&2
    exit 1
fi
export ANDROID_NDK_HOME ANDROID_SDK_ROOT="${ANDROID_HOME}"
echo "NDK: ${ANDROID_NDK_HOME}" >&2
PACKAGE=dev.zelazo.gallery
mkdir -p tmp/logs/android tmp/screens

(cd tools/android_gallery && cargo apk build --lib)
if ! adb get-state >/dev/null 2>&1; then
    setsid nohup "${ANDROID_HOME}/emulator/emulator" -avd zelazo -no-window -no-audio -no-snapshot -gpu swiftshader_indirect \
        > tmp/logs/android/emulator.log 2>&1 &
    adb wait-for-device
    until [[ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]]; do sleep 3; done
fi
adb install -r tools/android_gallery/target/debug/apk/zelazo-gallery.apk
adb logcat -c
adb shell am start -n "${PACKAGE}/android.app.NativeActivity"
sleep 8
adb exec-out screencap -p > tmp/screens/android.png
adb logcat -d | grep -iE "zelazo|rust|panic|FATAL|gallery" | tail -30 > tmp/logs/android/logcat.txt || true
echo "screenshot: tmp/screens/android.png, logcat: tmp/logs/android/logcat.txt"
