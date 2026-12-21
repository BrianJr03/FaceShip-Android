FaceShip Android 0.1.1

**This APK has nothing from the game in it.** You make the game from your own disc, and the app helps you bring it in.

**Rebuild your game library for this release** (`android/make-game-bundle.sh` or `android/build-game.sh`, then import it). The app works with your current library, but the game-side fixes below only arrive with a new one.

### Changed

- **Up to date with FaceShip 1.1.3.** On the AYN Thor with a Turnip driver, alpha-tested edges (grass, flowers, fences) are smoothed again. Qualcomm's own driver keeps its workarounds. *Needs a new game library.*
- **Frame cap follows the screen by default** (Monitor refresh): the same frame rate, steadier, with less work for the GPU. This applies to new settings; if you've saved settings before, change the frame cap in the game's settings menu. *Needs a new game library.*

### Fixed

- **Saves and settings copied in over USB or adb** (restoring a backup, say) stayed read-only to the app, and the game's log silently stopped updating. The app now takes these files over as its own, with the same contents, before the game starts.
- **Crash reports name the file a crash happened in** (the game, the GPU driver or another library) and how far into it. *Needs a new game library.*

Check the download with the `.sha256` file next to the APK.
