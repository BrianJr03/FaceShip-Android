# FaceShip Android

Fork of tangerineturtle1/FaceShip (GPL-3.0-or-later): a Rust static recompilation of Super Mario Galaxy 2 with a Vulkan renderer. This fork adds an Android build for the AYN Thor. Upstream's own rules are in `CONTRIBUTING.md` and `PLAN.md`; they apply to anything meant to go upstream.

## Hard rules

- Nothing from the game in the repo or in an APK that leaves this machine: no extracted files, generated code (`game/code`), HD pack, saves, icon drawn from the game, or texture dumps. Players build from their own disc.
- Android changes stay behind `cfg(target_os = "android")`, `cfg(sb4_android_lib)` or a GPU check, so Windows, Linux and macOS behave exactly as before (upstream: Windows must not get slower or less stable).
- Third-party binaries are pinned by hash; prefer building from source (Turnip: `android/build-turnip.sh`).

## Layout

- `game/app/src/android.rs`: `SDL_main`, Android args (`--android-home`, `--android-env KEY=VALUE`).
- `crates/render/src/entry_split.rs`, `gpu.rs`: Adreno workarounds, libadrenotools driver loading, rotated-panel swapchain.
- `android/`: Gradle app (`jr.brian.faceship`), `fetch-sdl.sh`, `build-game.sh`, `build-adrenotools.sh`, `build-turnip.sh`, `build-libarchive.sh` (pinned libarchive for rar mods, linked into `android/front`; `host` builds it for `cargo test`), `make-icon.sh`.
- `android/front/src/theme_art.rs` (paths from `crates/look/src/assets.rs`) and the app's `themeart/`: the Galaxy theme's pictures, read from `extracted/` at run time and cached only in the app's `noBackupFilesDir/theme-art/v1`.
- On the device: `Android/data/jr.brian.faceship/files/` holds `extracted/`, `nand/`, `hd/pack`, `driver/` (AdrenoTools package), `sb4-recomp/` (settings, mods, crashes) and `game.log`.

## Squad

- Board: **#7** "FaceShip Android" (owner `BrianJr03`). Issues are off on the fork: tickets are board drafts.
- Base branch: `android` (the fork's default; renamed from `android-spike` on 2026-12-21). Each verified ticket is one commit pushed to `android`.
- Upstream contributions: one topic per branch named `upstream/<topic>`, cut from `upstream/main`, never from `android`, and following upstream's `CONTRIBUTING.md`. Opened only when the user says so. Keep `main` an exact mirror of `upstream/main`; bring upstream changes into `android` by merging `upstream/main`.
- Build + test: `cargo test -p sb4-render` and `cargo clippy -p sb4-render` for Rust, `cargo test` in `android/front` (own workspace); `android/build-game.sh` then `cd android && ./gradlew assembleRelease` for the app (JAVA_HOME = Android Studio's JBR). Kotlin/Compose app code: `./gradlew :app:compileReleaseKotlin :app:testDebugUnitTest` (AGP 9 has no release unit-test task). Native libraries: `android/build-front.sh` (mods bridge and Galaxy theme art; builds libarchive first), `android/build-libarchive.sh host` once before `cargo test` in `android/front`, `android/build-adrenotools.sh`, `android/build-turnip.sh`.
- Builds are allowed. The game build needs `game/code` from `target/release/sb4 build`.
- Verification: adb (install, launch with `--es args`, read `game.log`, frame logs, screenshots). Ask before installing on the Thor; the user may be mid-game. Never start or use an Android emulator/AVD without asking the user first. The user checks feel, controls and both screens.
- Dual-screen presentation follows Command Panel (`../command-panel`); single-screen devices must work too.
- Angles: Aloy covers gamepad focus on both screens and the SDL activity's lifecycle. Luigi covers GPU drivers, memory (HD pack), and anything that could reach upstream's desktop builds.

## Release

- No releases yet. APKs are built locally and installed with adb; nothing is published.
- Local APKs carry game-derived parts: `libmain.so` (from `game/code`) and, after `make-icon.sh`, the launcher icon (`app/icon-from-game`). Any APK meant to leave this machine is built with `./gradlew assembleRelease -Pfaceship.shared=true`, which leaves out the icon and fails while `libmain.so` is in `jniLibs`.

## Release notes

- None yet. When releases start, add the file and format here.
