#!/bin/sh
# Builds android/front (the home screen's mods and the Galaxy theme's pictures from the player's
# game files, over JNI) as libfaceship_front.so for arm64 Android, and puts it in the app,
# building libarchive for it first when needed (build-libarchive.sh). Needs cargo-ndk, CMake and
# the Android NDK (ANDROID_NDK_HOME, or the newest under ANDROID_HOME/ndk). Needs no game files.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
SDK=${ANDROID_HOME:-$HOME/Library/Android/sdk}
if [ -z "${ANDROID_NDK_HOME:-}" ]; then
  ANDROID_NDK_HOME=$(ls -d "$SDK"/ndk/* 2>/dev/null | sort -V | tail -1)
  export ANDROID_NDK_HOME
fi
"$HERE/build-libarchive.sh" android
cd "$HERE/front"
cargo ndk -t arm64-v8a --platform 31 build --release
mkdir -p "$HERE/app/src/main/jniLibs/arm64-v8a"
cp target/aarch64-linux-android/release/libfaceship_front.so "$HERE/app/src/main/jniLibs/arm64-v8a/"
echo "libfaceship_front.so in app/src/main/jniLibs/arm64-v8a"
