# FaceShip on Android

The game and an app to start it from, for 64-bit ARM devices with Android 13 or newer: handhelds
with controls of their own (it was made on an AYN Thor) and phones with a gamepad. The app and the
port are Brian Jr's work ([FaceShip-Android](https://github.com/BrianJr03/FaceShip-Android)), taken
into this repository; they are under the same licence as the rest (GPL-3.0).

**Where it stands.** The game's library, the app and the mod bridge are here, and what they share
with the other systems is one source. It has been played on its author's devices as the fork had
it; what was changed in taking it in has not been run on a device yet. Without a gamepad there is
no way to play: there are no controls on the touch screen. No path tracing, upscaler kits or VR.

## What you need to play

Two things go on the device: the app (an APK, with nothing of the game in it), and one zip made
from your own copy of the game, which holds the game's program, its files and, if you like, the HD
texture pack. Both are made on a computer, from this checkout.

### The zip, from your game

Works on Windows, Linux and macOS. The computer needs:

- what [building FaceShip](../README.md) needs, and the game's files extracted (`extracted/`, which
  any FaceShip setup leaves);
- Rust's Android libraries: `rustup target add aarch64-linux-android`;
- Android's NDK, version 28 or newer: "NDK (Side by side)" in Android Studio's SDK Manager, or
  [on its own](https://developer.android.com/ndk/downloads) with `ANDROID_NDK_HOME` set to its folder.

Then, in the checkout:

```
sb4 android            # or: sb4 android --hd, with the HD pack `sb4 hd-pack` made
```

(`sb4` is `target/release/sb4`, or `cargo run --release -p sb4 --` before it.) It says what is
missing, recompiles the game, builds it for Android and writes `faceship-game-<game ID>-c<n>.zip`
to `FaceShip-bundles` in your home folder; `--out` names another. `<n>` is the number the app and
the game's library have to agree on, so an app of a later version may ask for a new zip.

Copy the zip to the device and pick it in the app with **Import game bundle**, or, with the device
on a cable, put it in the app's own folder, where the app finds it by itself:

```
adb push faceship-game-SB4E01-c1.zip /sdcard/Android/data/jr.brian.faceship/files/import/
```

It is your copy of the game: keep it on your own devices.

The app can also extract a disc image on the device itself (ISO, WBFS, WIA, RVZ). That gives it
the game's files only: the game's program still comes from the zip.

### The app

For macOS and Linux (or Git Bash on Windows). It needs the Android SDK and NDK, a JDK (17 or
newer), CMake and [`cargo-ndk`](https://github.com/bbqsrc/cargo-ndk).

```sh
android/fetch-sdl.sh              # SDL 3 for Android, checked against its SHA-256
android/build-front.sh            # the mod bridge (builds libarchive for it first)
android/build-adrenotools.sh      # loads a Vulkan driver of your choice
cd android && ./gradlew assembleRelease -Pfaceship.shared=true
```

`-Pfaceship.shared=true` is for an app that leaves your computer: it stops if anything of the game
is in the build. Without it, `android/build-game.sh` first puts the game's library in the app, and
`android/make-icon.sh` its icon, from your own files. `-Pfaceship.dev=true` makes a build that takes
the game's options from adb, which `scripts/check-mods.sh` needs; it is not for everyday use, since
any app on the device could pass it some.

## Graphics drivers

Qualcomm's own driver hangs on some of the game's shaders on the devices tried. **Settings, Vulkan
driver** in the app takes another: Mesa's Turnip as a driver package, which `android/build-turnip.sh`
builds from Mesa's source (macOS and Linux). The app keeps it in its own folder and loads it for the
game alone, through [libadrenotools](https://github.com/bylaws/libadrenotools).

## What is where

| | |
|---|---|
| `../game/android` | The game as Android's library: a package of its own over the same `main.rs` |
| `../game/app/src/android.rs` | Where Android starts the game, and the number the app checks |
| `app/` | The app (Kotlin, Jetpack Compose): mods, GameBanana, settings, the import, the start |
| `front/` | The mod bridge (Rust, JNI): the launcher's own code for mods, for the app |
| `ndk.sh` | Finds the NDK for the build scripts |

`../tools/sb4/src/android.rs` is `sb4 android`. How it all works is in
[PLAN.md](../PLAN.md#android).
