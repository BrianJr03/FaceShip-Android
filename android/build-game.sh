#!/bin/sh
# Builds the game (from game/code, which `sb4 build` recompiled from your disc) as libmain.so
# for arm64 Android, and puts it in the app. Needs cargo-ndk and the Android NDK
# (ANDROID_NDK_HOME, or the newest under ANDROID_HOME/ndk).
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(dirname "$HERE")
SDK=${ANDROID_HOME:-$HOME/Library/Android/sdk}
if [ -z "${ANDROID_NDK_HOME:-}" ]; then
  ANDROID_NDK_HOME=$(ls -d "$SDK"/ndk/* 2>/dev/null | sort -V | tail -1)
  export ANDROID_NDK_HOME
fi
[ -d "$ROOT/game/code" ] || { echo "no game/code: run \`target/release/sb4 build\` first" >&2; exit 1; }
cd "$ROOT/game"
cargo ndk -t arm64-v8a --platform 31 rustc --release -p sb4-game --lib -- --cfg sb4_android_lib
mkdir -p "$HERE/app/src/main/jniLibs/arm64-v8a"
cp target/aarch64-linux-android/release/libmain.so "$HERE/app/src/main/jniLibs/arm64-v8a/"
echo "libmain.so in app/src/main/jniLibs/arm64-v8a"
