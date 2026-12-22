# FaceShip Android

Fork of tangerineturtle1/FaceShip (GPL-3.0-or-later): a Rust static recompilation of Super Mario Galaxy 2 with a Vulkan renderer. This fork adds an Android build for the AYN Thor. Upstream's own rules are in `CONTRIBUTING.md` and `PLAN.md`; they apply to anything meant to go upstream.

## Hard rules

- Nothing from the game in the repo or in an APK that leaves this machine: no extracted files, generated code (`game/code`), HD pack, saves, icon drawn from the game, or texture dumps. Players build from their own disc.
- Android changes stay behind `cfg(target_os = "android")`, `cfg(sb4_android_lib)` or a GPU check, so Windows, Linux and macOS behave exactly as before (upstream: Windows must not get slower or less stable).
- Exception: cheat codes (`crates/cheats`, `game/app/src/cheats.rs`) are shared code on purpose, so they can go upstream. They do nothing unless `SB4_CHEATS` is set, and cost one check per frame otherwise.
- Third-party binaries are pinned by hash; prefer building from source (Turnip: `android/build-turnip.sh`).

## Layout

- `game/app/src/android.rs`: `SDL_main`, Android args (`--android-home`, `--android-env KEY=VALUE`).
- Library contract: bump `faceship_lib_contract!` (`android.rs`) and `FACESHIP_LIB_CONTRACT` (`GameLibrary.kt`) together whenever an older `libmain.so` would misbehave with the new app (SDL version in `fetch-sdl.sh`, the args or env the app passes, the JNI or hook libraries); the app then refuses older libraries as built for a different version.
- `crates/render/src/entry_split.rs`, `gpu.rs`: Adreno workarounds, libadrenotools driver loading, rotated-panel swapchain.
- `android/`: Gradle app (`jr.brian.faceship`), `fetch-sdl.sh`, `build-game.sh`, `build-adrenotools.sh`, `build-turnip.sh`, `build-libarchive.sh` (pinned libarchive for rar mods, linked into `android/front`; `host` builds it for `cargo test`), `make-icon.sh`, `make-game-bundle.sh` (disc to `faceship-game-<id>-c<contract>.zip` outside the repo, zipped by `scripts/pack-game-bundle.sh`; its `manifest.json` format is what the app's bundle import reads).
- `android/make-notices.sh` (with `scripts/notices.py`, `scripts/license-texts/`): writes the in-app open source licenses to `app/src/main/assets/licenses` from the pinned sources (SDL and the parts built into it, libadrenotools, libarchive, `android/front`'s crates, the release classpath). Run it after the native builds whenever a dependency changes and commit the output; CI runs it before `assembleRelease`.
- `android/front/src/theme_art.rs` (paths from `crates/look/src/assets.rs`) and the app's `themeart/`: the Galaxy theme's pictures, read from `extracted/` at run time and cached only in the app's `noBackupFilesDir/theme-art/v1`.
- `android/front/src/disc.rs` (upstream's `crates/disc`) and the app's `disc/`: the setup checklist's Extract from a disc image. The image is passed as a detached file descriptor (never copied); files go to `files/.extracting`, renamed to `extracted/` only when whole. ISO/WBFS/CISO need the player's own key file; no key is ever in the repo or tests.
- On the device: `Android/data/jr.brian.faceship/files/` holds `extracted/`, `nand/`, `hd/pack`, `driver/` (AdrenoTools package), `sb4-recomp/` (settings, mods, crashes) and `game.log`.

## UI

- No duplicate UI: anything the player can see shows once. Where the showcase and the deck panel are both on screen (the deck beside the showcase on one screen, as on the Thor with the launcher on its bottom screen, or the rail), a tab's content (header, list, empty state, its own buttons) lives in one of them; the other shows only what's unique to it (the tabs, Play) or nothing for that tab. Don't copy how an older tab does it without checking that tab on screen too.
- Check every layout before calling UI work done: both of the Thor's screens with FaceShip on each, the deck beside the showcase, the rail, stacked, and a single-screen phone. Screenshot each Thor screen: `adb -s 114202 shell dumpsys SurfaceFlinger --display-id` for the ids, then `adb -s 114202 shell screencap -d <id> -p > top.png`.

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

- Ships from: `android`, directly. Steps and checklist in `.claude/release.md`.
- Cut: push the release commit to `android`, then `gh workflow run build-release.yml --ref android -f create_release=true -f release_tag=v<version> -f release_name="FaceShip Android <version>"`. The workflow (`.github/workflows/build-release.yml`, manual only) builds the APK with `-Pfaceship.shared=true`, signs it with the repo secrets, fails if the APK holds `lib/*/libmain.so` or the game icon, and attaches `faceship-<version>.apk` plus its `.sha256`. `-f include_turnip=true` also attaches `turnip-<mesa version>-adrenotools.zip`. The release body is `RELEASE_NOTES.md`.
- Version: `versionName` / `versionCode` in `android/app/build.gradle.kts`; commit `chore: release <version>`.
- Build check: `cd android && ./gradlew :app:compileReleaseKotlin :app:testDebugUnitTest lint`.
- Hotfix: workflow upload mode (`create_release=false`, `release_tag=v<version>`); it replaces the same-named assets.
- Install: app id `jr.brian.faceship`, Thor serial `114202`. Local release signing from `android/keystore.properties` (gitignored, see `android/keystore.properties.example`); without it local release builds are debug-signed.
- Never put `libmain.so` (from `game/code`) or anything from `make-icon.sh` in a shared build. Local APKs carry both; any APK meant to leave this machine is built with `-Pfaceship.shared=true`, which leaves out the icon, turns off the adb development extras (`DEV_EXTRAS`) and fails while `libmain.so` is in `jniLibs`. CI never runs `build-game.sh` or `make-icon.sh`.

## Release notes

- Two files, both kept:
  - `CHANGELOG.md`: Keep a Changelog (`## [Unreleased]`, `### Added` / `### Changed` / `### Fixed`). Every user-facing commit adds its entry under `## [Unreleased]` in the same commit.
  - `RELEASE_NOTES.md`: the current release only (`FaceShip Android <version>` then plain bullets). The workflow uses it as the GitHub release body. Rewritten at release time from that version's changelog section.
- Version: `versionName` in `android/app/build.gradle.kts`; at release, `## [Unreleased]` becomes `## [<version>] - <date>`.
- No em dashes. Say plainly that the APK has nothing from the game in it.
