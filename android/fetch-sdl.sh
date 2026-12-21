#!/bin/sh
# Fetches SDL 3's Android package (pinned, checked by SHA-256) and puts its Java classes and
# arm64 library where the app build takes them. Neither is committed.
set -eu
VERSION=3.4.22
SHA256=803fe14168ce74c638b16a1188d845e893cc52f934795af4cd934861907c3907
HERE=$(cd "$(dirname "$0")" && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
curl --proto '=https' --tlsv1.2 -fsSL -o "$WORK/sdl.zip" \
  "https://github.com/libsdl-org/SDL/releases/download/release-$VERSION/SDL3-devel-$VERSION-android.zip"
echo "$SHA256  $WORK/sdl.zip" | shasum -a 256 -c - >/dev/null
unzip -q "$WORK/sdl.zip" "SDL3-$VERSION.aar" -d "$WORK"
unzip -q -o "$WORK/SDL3-$VERSION.aar" classes.jar 'prefab/modules/SDL3-shared/libs/android.arm64-v8a/libSDL3.so' -d "$WORK/aar"
mkdir -p "$HERE/app/libs" "$HERE/app/src/main/jniLibs/arm64-v8a"
cp "$WORK/aar/classes.jar" "$HERE/app/libs/sdl3.jar"
cp "$WORK/aar/prefab/modules/SDL3-shared/libs/android.arm64-v8a/libSDL3.so" "$HERE/app/src/main/jniLibs/arm64-v8a/"
echo "SDL $VERSION in app/libs and app/src/main/jniLibs"
