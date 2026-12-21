#!/bin/sh
# Builds Mesa's Turnip (the open Vulkan driver for Adreno GPUs, on Qualcomm's kgsl kernel
# interface) from a pinned Mesa release, for arm64 Android, and packages it as an AdrenoTools
# driver (meta.json and the library) in android/turnip/out. Put that folder's two files in the
# app's driver/ folder on the device. Needs the Android NDK, Python 3, glslangValidator and
# bison 3 (on a Mac: `brew install glslang bison`); meson, ninja and Mesa's Python modules are
# installed into a virtual environment under android/turnip.
set -eu
MESA_TAG=mesa-26.3.2
API=31
HERE=$(cd "$(dirname "$0")" && pwd)
WORK="$HERE/turnip"
SDK=${ANDROID_HOME:-$HOME/Library/Android/sdk}
NDK=${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/* 2>/dev/null | sort -V | tail -1)}
case "$(uname -s)" in
  Darwin) HOST=darwin-x86_64 ;;
  *) HOST=linux-x86_64 ;;
esac
BIN="$NDK/toolchains/llvm/prebuilt/$HOST/bin"
mkdir -p "$WORK"

if [ ! -x "$WORK/venv/bin/meson" ]; then
  python3 -m venv "$WORK/venv"
  "$WORK/venv/bin/pip" install -q meson ninja mako pyyaml packaging
fi
PATH="$WORK/venv/bin:$PATH"
# macOS's own bison is 2.3; Homebrew's is kept out of the PATH.
if command -v brew >/dev/null 2>&1 && [ -x "$(brew --prefix bison)/bin/bison" ]; then
  PATH="$(brew --prefix bison)/bin:$PATH"
fi
export PATH

if [ ! -d "$WORK/mesa/.git" ]; then
  git clone -q --depth 1 --branch "$MESA_TAG" https://gitlab.freedesktop.org/mesa/mesa.git "$WORK/mesa"
fi

cat > "$WORK/android-aarch64.ini" <<INI
[binaries]
ar = '$BIN/llvm-ar'
c = ['$BIN/aarch64-linux-android$API-clang']
cpp = ['$BIN/aarch64-linux-android$API-clang++']
c_ld = 'lld'
cpp_ld = 'lld'
strip = '$BIN/llvm-strip'
pkg-config = ['/usr/bin/false']

[built-in options]
cpp_link_args = ['-static-libstdc++']

[host_machine]
system = 'android'
cpu_family = 'aarch64'
cpu = 'armv8'
endian = 'little'
INI

BUILD="$WORK/build"
if [ ! -f "$BUILD/build.ninja" ]; then
  meson setup "$BUILD" "$WORK/mesa" --cross-file "$WORK/android-aarch64.ini" --wrap-mode=nodownload \
    -Dbuildtype=release -Db_ndebug=true \
    -Dplatforms=android -Dplatform-sdk-version=$API -Dandroid-stub=true -Dandroid-libbacktrace=disabled \
    -Dgallium-drivers= -Dvulkan-drivers=freedreno -Dfreedreno-kmds=kgsl \
    -Dopengl=false -Degl=disabled -Dgles1=disabled -Dgles2=disabled -Dglx=disabled -Dgbm=disabled \
    -Dllvm=disabled -Dzstd=disabled -Dvalgrind=disabled -Dxmlconfig=disabled
fi
ninja -C "$BUILD" src/freedreno/vulkan/libvulkan_freedreno.so

OUT="$WORK/out"
LIB=vulkan.turnip.so
mkdir -p "$OUT"
"$BIN/llvm-strip" -o "$OUT/$LIB" "$BUILD/src/freedreno/vulkan/libvulkan_freedreno.so"
VERSION=$(cat "$WORK/mesa/VERSION")
cat > "$OUT/meta.json" <<JSON
{
  "schemaVersion": 1,
  "name": "Mesa Turnip $VERSION",
  "description": "Built from $MESA_TAG by FaceShip's android/build-turnip.sh",
  "author": "Mesa",
  "packageVersion": "1",
  "vendor": "Mesa",
  "driverVersion": "$VERSION",
  "minApi": $API,
  "libraryName": "$LIB"
}
JSON
echo "Turnip $VERSION in $OUT"
