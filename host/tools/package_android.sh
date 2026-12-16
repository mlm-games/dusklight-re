#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
HOST_BUILD=${HOST_BUILD:-$ROOT/target}
GAME_LIB=${GAME_LIB:-$ROOT/../build/paired-android/libdusklight_game.so}
STAGE=${STAGE:-$ROOT/platforms/android/app/src/main/jniLibs/arm64-v8a}
STRIP=${STRIP:-${ANDROID_NDK_HOME:?set ANDROID_NDK_HOME}/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip}
mkdir -p "$STAGE"
"$STRIP" --strip-debug -o "$STAGE/libmain.so" "$HOST_BUILD/aarch64-linux-android/release/libdusklight_host.so"
"$STRIP" --strip-debug -o "$STAGE/libdusklight_game.so" "$GAME_LIB"
ls -lh "$STAGE"
