#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ANDROID_HOME="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
export ANDROID_HOME
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$(ls -d "$ANDROID_HOME/ndk/"* 2>/dev/null | sort -V | tail -n1)}"
export ANDROID_JAR="${ANDROID_JAR:-$(ls "$ANDROID_HOME/platforms/android-"*/android.jar 2>/dev/null | sort -V | tail -n1)}"

PROFILE="${PROFILE:-release}"
ABIS="${ABIS:-arm64-v8a}"

CARGO_FLAGS=()
if [[ "$PROFILE" == "release" ]]; then
    CARGO_FLAGS+=(--release)
fi

TARGET_ARGS=()
for abi in $ABIS; do
    TARGET_ARGS+=(-t "$abi")
done

cd "$ROOT"
cargo ndk "${TARGET_ARGS[@]}" -P 29 -o android/app/src/main/jniLibs \
    build "${CARGO_FLAGS[@]}" -p katana-studio --lib

cd "$ROOT/android"
if [[ "$PROFILE" == "release" ]]; then
    ./gradlew assembleRelease testDebugUnitTest
    echo "APK: $ROOT/android/app/build/outputs/apk/release/app-release.apk"
else
    ./gradlew assembleDebug testDebugUnitTest
    echo "APK: $ROOT/android/app/build/outputs/apk/debug/app-debug.apk"
fi
