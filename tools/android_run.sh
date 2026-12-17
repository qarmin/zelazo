#!/usr/bin/env bash
# Deploys the Android gallery (tools/android_gallery) and starts it, then saves a screenshot to tmp/screens/android.png.
#   tools/android_run.sh              to the connected device (adb); when none is connected, boots the AVD `zelazo`
#   tools/android_run.sh --emulator   always the emulator (headless, needs /dev/kvm; leave it with `adb emu kill`)
# Only the ABI of the target is built. ANDROID_SERIAL picks one of several devices. Logs: tmp/logs/android/.
set -euo pipefail
cd "$(dirname "$0")/.."
ANDROID_NDK_HOME="$(ls -d "${ANDROID_HOME:?}"/ndk/*/ 2>/dev/null | sort -V | tail -1)"
ANDROID_NDK_HOME="${ANDROID_NDK_HOME%/}"
if [[ ! -f "${ANDROID_NDK_HOME}/source.properties" ]]; then
    echo "no NDK under ${ANDROID_HOME}/ndk (ANDROID_HOME=${ANDROID_HOME}); run tools/android_setup.sh" >&2
    exit 1
fi
export ANDROID_NDK_HOME ANDROID_SDK_ROOT="${ANDROID_HOME}"
PACKAGE=dev.zelazo.gallery
mkdir -p tmp/logs/android tmp/screens

connected() { [[ -n "$(adb devices | awk 'NR > 1 && $2 == "device"')" ]]; }
if [[ "${1:-}" == --emulator ]] && ! adb devices | grep -q '^emulator-.*device$'; then
    setsid nohup "${ANDROID_HOME}/emulator/emulator" -avd zelazo -no-window -no-audio -no-snapshot -gpu swiftshader_indirect \
        > tmp/logs/android/emulator.log 2>&1 &
    adb wait-for-device
elif [[ "${1:-}" != --emulator ]] && ! connected; then
    echo "no device connected, booting the emulator" >&2
    exec "$0" --emulator
fi
until [[ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]]; do sleep 3; done

case "$(adb shell getprop ro.product.cpu.abi | tr -d '\r')" in
    arm64-v8a) TARGET=aarch64-linux-android ;;
    armeabi-v7a) TARGET=armv7-linux-androideabi ;;
    x86_64) TARGET=x86_64-linux-android ;;
    x86) TARGET=i686-linux-android ;;
    *) echo "unknown ABI" >&2; exit 1 ;;
esac
echo "building for ${TARGET}" >&2
(cd tools/android_gallery && cargo apk build --lib --target "${TARGET}")
APK=tools/android_gallery/target/debug/apk/zelazo-gallery.apk
ls -lh "${APK}" >&2
adb install -r "${APK}"
adb logcat -c
adb shell am start -n "${PACKAGE}/android.app.NativeActivity"
sleep 8
adb exec-out screencap -p > tmp/screens/android.png
adb logcat -d | grep -E "RustStdoutStderr|panic|FATAL" | tail -30 > tmp/logs/android/logcat.txt || true
echo "screenshot: tmp/screens/android.png, logcat: tmp/logs/android/logcat.txt"
