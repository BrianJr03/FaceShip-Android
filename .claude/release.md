# FaceShip Android release procedures

Read by the global `ship-it`, `hotfix-it` and `install-release` skills. Each section is this project's full procedure for that command; the skills' "Never" rules still apply.

## Release checklist (every release and hotfix)

- The APK holds nothing from the game: no `lib/*/libmain.so`, no launcher icon or `ship_hero` from `make-icon.sh`. The workflow checks this and fails; read its "Check the APK holds nothing from the game" step anyway.
- Built with `-Pfaceship.shared=true` (the workflow does), so `DEV_EXTRAS` is off.
- Signed with the release key: `apksigner verify --print-certs` shows the SHA-256 in `CLAUDE.local.md`, never `CN=Android Debug`.
- `faceship-<version>.apk.sha256` matches the downloaded APK.
- `RELEASE_NOTES.md` heading is `FaceShip Android <version>` and matches `versionName`. No em dashes.
- No keystore, `keystore.properties`, `*.password` or `local.properties` staged.

## Ship it

This repo ships straight from `android` (no PRs). If the current branch isn't `android`, ask whether to merge it into `android` first or ship that branch as-is.

1. **Release notes.** Follow the `release-notes` skill and the `## Release notes` block in CLAUDE.md. Draft from `git log <last-tag>..HEAD` (everything, for the first release) and `## [Unreleased]` in `CHANGELOG.md`. Rename `## [Unreleased]` to `## [<version>] - <date>`, start a fresh empty `## [Unreleased]`, and rewrite `RELEASE_NOTES.md` from that section.
2. **Version.** Ask what version to ship (minor for features, patch for fixes) and bump `versionCode` (+1). Update `versionName` / `versionCode` in `android/app/build.gradle.kts`.
3. **Build check.** `cd android && ./gradlew :app:compileReleaseKotlin :app:testDebugUnitTest lint` must pass.
4. **Commit** `chore: release <version>`, staged by explicit path.
5. **Push `android`.** The workflow has no push trigger, so nothing builds yet.
6. **Cut the release:**

   ```sh
   gh workflow run build-release.yml --ref android \
     -f create_release=true \
     -f release_tag=v<version> \
     -f release_name="FaceShip Android <version>" \
     -f prerelease=false
   ```

   Add `-f include_turnip=true` to also attach a Turnip package built from source (slow; only when Mesa's pin changed).
7. **Report and watch.** Run URL: `gh run list --workflow=build-release.yml --branch android --event workflow_dispatch --limit 1 --json url -q '.[0].url'`. When done, give the release URL (`gh release view v<version> --json url -q .url`) or the failure.
8. **Install the released APK** (see Install release).

## Hotfix it

The release keeps its tag and version; its APK is swapped for a rebuilt one.

1. **Target:** the latest release (`gh release view --json tagName -q .tagName`). It must equal `v<versionName>`. If not, stop and ask: a hotfix never changes `versionName` / `versionCode`.
2. **Release notes:** add one short user-facing line per fix under `### Fixed` in that version's `CHANGELOG.md` section and in `RELEASE_NOTES.md`.
3. **Build check** as above, **commit** on `android` by explicit path, **push**.
4. **Swap the APK:** `gh workflow run build-release.yml --ref android -f create_release=false -f release_tag=v<version>` (upload mode replaces the same-named APK and `.sha256`).
5. **Update the release text:** `gh release edit v<version> --notes-file RELEASE_NOTES.md`.
6. **Report** the run URL and confirm the assets were replaced (`gh release view v<version> --json assets -q '.assets[] | .name + " " + .updatedAt'`).

**Never** retag, delete the release, force-push, or change the version in a hotfix.

## Install release

Ask before installing on the Thor (serial `114202`): the user may be mid-game.

1. `gh release download v<version> --pattern 'faceship-<version>.apk*' --dir <scratchpad>`, then check the `.sha256`.
2. `apksigner verify --print-certs` (release key) and `aapt2 dump badging` (versionName / versionCode).
3. `adb -s 114202 install -r` updates `jr.brian.faceship` in place and keeps its data. A device with a locally built, debug-signed copy will refuse with a signature mismatch: stop and ask, never uninstall (uninstalling deletes `Android/data/jr.brian.faceship`, which holds the player's game files and saves).
4. Confirm with `adb -s 114202 shell dumpsys package jr.brian.faceship | grep versionName`.

The released APK has no game in it: Play works only once the game library is supplied separately.
