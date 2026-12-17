#!/usr/bin/env bash
# Installs the Android SDK, NDK and (with --emulator) an emulator image into $ANDROID_HOME, once. The directory is a host
# mount (claude_prepare.sh), so it survives new containers and image rebuilds; every step is skipped when already done.
#   tools/android_setup.sh              cmdline-tools, platform-tools, platform, build-tools, NDK, rust targets, cargo-apk
#   tools/android_setup.sh --emulator   also the emulator, a system image and an AVD named zelazo (about 2 GB more)
# Logs go to stderr.
set -euo pipefail

ANDROID_HOME="${ANDROID_HOME:?ANDROID_HOME is not set (it is in the sandbox image)}"
CMDLINE_TOOLS_ZIP="${CMDLINE_TOOLS_ZIP:-commandlinetools-linux-11076708_latest.zip}"
PLATFORM="${ANDROID_PLATFORM:-android-35}"
BUILD_TOOLS="${ANDROID_BUILD_TOOLS:-35.0.0}"
NDK="${ANDROID_NDK_VERSION:-27.2.12479018}"
IMAGE="${ANDROID_SYSTEM_IMAGE:-system-images;${PLATFORM};google_apis;x86_64}"
AVD_NAME=zelazo
EMULATOR=0
[[ "${1:-}" == --emulator ]] && EMULATOR=1

log() { echo "==> $*" >&2; }

command -v java >/dev/null || { echo "java is missing (the image has default-jdk-headless)" >&2; exit 1; }
mkdir -p "${ANDROID_HOME}" "${ANDROID_USER_HOME:-${ANDROID_HOME}/.user}"

SDKMANAGER="${ANDROID_HOME}/cmdline-tools/latest/bin/sdkmanager"
if [[ ! -x "${SDKMANAGER}" ]]; then
    log "downloading command line tools"
    tmp="$(mktemp -d)"
    trap 'rm -rf "${tmp}"' EXIT
    curl -fsSL "https://dl.google.com/android/repository/${CMDLINE_TOOLS_ZIP}" -o "${tmp}/tools.zip"
    unzip -q "${tmp}/tools.zip" -d "${tmp}/unpacked"
    mkdir -p "${ANDROID_HOME}/cmdline-tools"
    rm -rf "${ANDROID_HOME}/cmdline-tools/latest"
    mv "${tmp}/unpacked/cmdline-tools" "${ANDROID_HOME}/cmdline-tools/latest"
fi

installed() { [[ -e "${ANDROID_HOME}/$1" ]]; }
sdk() { yes | "${SDKMANAGER}" --sdk_root="${ANDROID_HOME}" "$@" >&2 || true; }

log "licenses"
yes | "${SDKMANAGER}" --sdk_root="${ANDROID_HOME}" --licenses >/dev/null 2>&1 || true

installed platform-tools/adb || { log "platform-tools"; sdk "platform-tools"; }
installed "platforms/${PLATFORM}" || { log "platform ${PLATFORM}"; sdk "platforms;${PLATFORM}"; }
installed "build-tools/${BUILD_TOOLS}" || { log "build-tools ${BUILD_TOOLS}"; sdk "build-tools;${BUILD_TOOLS}"; }
installed "ndk/${NDK}" || { log "NDK ${NDK}"; sdk "ndk;${NDK}"; }
ln -sfn "${ANDROID_HOME}/ndk/${NDK}" "${ANDROID_HOME}/ndk-current"

log "rust targets and cargo tools"
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android wasm32-unknown-unknown >&2
command -v cargo-apk >/dev/null || cargo install --locked cargo-apk >&2

if [[ "${EMULATOR}" == 1 ]]; then
    installed emulator/emulator || { log "emulator"; sdk "emulator"; }
    installed "${IMAGE//;//}" || { log "system image ${IMAGE}"; sdk "${IMAGE}"; }
    if ! "${ANDROID_HOME}/cmdline-tools/latest/bin/avdmanager" list avd 2>/dev/null | grep -q "Name: ${AVD_NAME}"; then
        log "AVD ${AVD_NAME}"
        echo no | "${ANDROID_HOME}/cmdline-tools/latest/bin/avdmanager" create avd -n "${AVD_NAME}" -k "${IMAGE}" --force >&2
    fi
    [[ -w /dev/kvm ]] || log "WARNING: /dev/kvm is not available in this container, the emulator will not start"
fi

log "done: ANDROID_HOME=${ANDROID_HOME}, NDK ${NDK}"
