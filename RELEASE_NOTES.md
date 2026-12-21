FaceShip Android 0.2.0

**This APK has nothing from the game in it.** You make the game from your own disc, and the app helps you bring it in.

Your current game library keeps working. Only the lost GPU fix below needs a new one (`android/make-game-bundle.sh` or `android/build-game.sh`, then import it).

### Added

- **A launcher icon of its own:** a ringed planet with a small moon, drawn for the app. It fits your launcher's icon shape and follows themed icons on Android 13 and later. Downloaded builds used to show Android's blank default icon.
- **App icon** in Settings > Appearance: keep the planet, or put the Starship on your home screen as a shortcut. The Starship is drawn on your device from your own game files and never leaves it. If your home screen app can't add shortcuts (many game frontends can't), **Save icon picture** saves it as a PNG wherever you choose, to set as FaceShip's icon there.
- **Avoid camera cutout** in Settings, on phones with a camera hole or notch. On by default: the game draws beside the camera with a black band there, and the menus keep clear of it. The AYN Thor has no cutout, so nothing changes there.
- **If the game crashes in its first 20 seconds with a custom Vulkan driver**, the next Play asks whether to use the system driver this time or keep the custom one. Your choice in Settings stays as it is. Backing out, swiping the game away or force stopping it never counts as a crash.
- **A warning about Qualcomm's own driver** on Adreno 7xx devices like the AYN Thor: Settings says under System driver that it loses the GPU a few seconds into the game and suggests a Turnip driver. You can still choose it, and the default is unchanged.
- **Import driver** in Settings > Vulkan driver: choose an AdrenoTools driver zip (like a Mesa Turnip release) from the file picker instead of copying it into the app's data folder by hand. The driver is checked, kept inside the app and put in use at once, and Settings says why if a zip can't be used. The `driver` folder still works as before.

### Changed

- **Vulkan drivers are kept inside the app**, ready for more than one. A Turnip package already in the `driver` folder moves in on its own and stays in use, so nothing changes for you.
- **Phones held upright** (and narrow windows) stack the menus like the Thor's two screens in one: the game card on top, the deck with its tabs and the Import and Play buttons below. Rotating keeps your tab and your place. The AYN Thor looks and works as before.
- **Tab names are never cut short:** on a narrow screen or with a large font, the L1 and R1 hints step aside first, then the names wrap.
- **On one screen**, the note about missing game files no longer sends you to "the top screen".

### Fixed

- **A driver package that names its library with a folder in it** is refused, and the system driver is used instead, so a bad package can't write over the app's own files.
- **The app no longer closes on start** on a phone held upright, such as a foldable's cover screen.
- **When the GPU driver gives up during play**, the game now saves and closes cleanly instead of crashing a second time inside the driver. *Needs a new game library.*

Check the download with the `.sha256` file next to the APK.
