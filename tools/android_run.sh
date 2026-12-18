#!/usr/bin/env bash
# Deploys the Android gallery (tools/android_gallery) and starts it, then follows its log (also saved to
# tmp/logs/android/logcat.txt) until Ctrl+C; with --detach it saves a screenshot to tmp/screens/android.png and returns.
#   tools/android_run.sh              to the connected device (adb); when none is connected, boots the AVD `zelazo`
#   tools/android_run.sh --emulator   always the emulator (headless, needs /dev/kvm; leave it with `adb emu kill`)
#   tools/android_run.sh --detach     start and return (`just androidd`)
#   tools/android_run.sh --debug       the unoptimized build (fast to build, several times slower to run: not for judging
#                                      how scrolling feels); the default is the optimized `phone` profile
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
if [[ " $* " == *" --emulator "* ]] && ! adb devices | grep -q '^emulator-.*device$'; then
    setsid nohup "${ANDROID_HOME}/emulator/emulator" -avd zelazo -no-window -no-audio -no-snapshot -gpu swiftshader_indirect \
        > tmp/logs/android/emulator.log 2>&1 &
    adb wait-for-device
elif [[ " $* " != *" --emulator "* ]] && ! connected; then
    echo "no device connected, booting the emulator" >&2
    exec "$0" --emulator "$@"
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
PROFILE=phone
KEYSTORE=tmp/android/phone.keystore
if [[ ! -f "${KEYSTORE}" ]]; then
    mkdir -p tmp/android
    keytool -genkeypair -keystore "${KEYSTORE}" -storepass android -keypass android -alias zelazo -keyalg RSA -keysize 2048 \
        -validity 10000 -dname "CN=zelazo test build" >&2
fi
for arg in "$@"; do [[ "${arg}" == --debug ]] && PROFILE=dev; done
(cd tools/android_gallery && cargo apk build --lib --target "${TARGET}" --profile "${PROFILE}" ${ANDROID_FEATURES:+--features "${ANDROID_FEATURES}"})
APK=tools/android_gallery/target/$([[ "${PROFILE}" == dev ]] && echo debug || echo "${PROFILE}")/apk/zelazo-gallery.apk
ls -lh "${APK}" >&2
# A build signed with another key (debug against phone) cannot update the installed one: it is removed first.
adb install -r "${APK}" || { adb uninstall "${PACKAGE}" >/dev/null; adb install "${APK}"; }
adb logcat -c
adb shell am start -n "${PACKAGE}/android.app.NativeActivity" >&2
if [[ " $* " == *" --detach "* ]]; then
    sleep 8
    adb exec-out screencap -p > tmp/screens/android.png
    adb logcat -d | grep -E "RustStdoutStderr|panic|FATAL" | tail -30 > tmp/logs/android/logcat.txt || true
    echo "screenshot: tmp/screens/android.png, logcat: tmp/logs/android/logcat.txt"
    exit 0
fi
APP_PID=""
for _ in $(seq 20); do
    APP_PID="$(adb shell pidof "${PACKAGE}" | tr -d '\r')" && [[ -n "${APP_PID}" ]] && break
    sleep 0.5
done
[[ -n "${APP_PID}" ]] || { echo "the app did not start" >&2; adb logcat -d | grep -E "panic|FATAL" | tail -30; exit 1; }
echo "following the log of pid ${APP_PID} (saved to tmp/logs/android/logcat.txt), Ctrl+C to stop" >&2
trap 'adb shell am force-stop "${PACKAGE}"; echo "stopped ${PACKAGE}" >&2; exit 0' INT TERM
# The file keeps everything; the terminal skips the buffer queue chatter of the graphics stack and anything below warnings except the app's own output.
adb logcat -v time --pid="${APP_PID}" | tee tmp/logs/android/logcat.txt | grep --line-buffered -E 'RustStdoutStderr| [WEF]/' | grep --line-buffered -v -E 'BLASTBufferQueue|graphicBufferId|mTimestamp='
