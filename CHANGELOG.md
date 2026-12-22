# Changelog

All notable changes to FaceShip Android (the Android app in `android/`) are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added
- Cheat codes: a Cheats tab beside Discover. Import your own Gecko code file (Dolphin's game settings `.ini` or a `.txt` code list) and turn each code on or off. Codes that read and write the game's memory work, including pointer and condition codes. Codes that change the game's program (`C2`, and `04` writes into the program) are listed but can't be turned on yet. FaceShip comes with no codes. A game built before this version keeps working, but runs no codes until you build or import it again; the Cheats tab says so. A file made for another version of the game shows a warning.

## [0.3.1] - 2026-12-21

### Added
- Touch controls are now a whole gamepad on screen: the left stick (still appearing under your thumb), a right stick, the D-pad, A, B, X, Y, LB, RB, LT, RT, Back, Start, and L3 and R3 (pressing a stick in). They're labeled the way the game's prompts name them, so the title screen's "Press A and RT" works: hold A and RT with two fingers at once. A tap on the picture still aims the Star Pointer and shoots.
- Move, resize and hide the touch controls: Edit layout in Settings > Touch controls, or Touch controls on the pause screen while you play. Drag a control to move it, pinch it (or pick it and use Smaller and Larger) to resize it, and hide the ones you don't use, like L3 and R3. Controls stay on screen and clear of the edges you swipe from; ones that overlap another or the pause button are outlined so you can fix them. Reset to default puts them back, and Done (or Back) saves. A phone, an unfolded or larger screen and an upright window each keep their own layout, so a foldable has one for each screen. Your layouts are backed up with your settings.

### Changed
- The touch buttons now follow a gamepad's layout instead of the Wii Remote's: A, B, X and Y bottom right with RB and RT above them, LT and LB above the stick, the D-pad beside the stick (above it on an unfolded or larger screen), the right stick and Back and Start between. They shrink evenly to fit a smaller window but never below a comfortable size, and keep clear of the pause button. Z, C, + and Spin are gone: X and Y shake (spin), and the other buttons do what the game's gamepad settings say.

### Fixed
- Crash reports in the narrow deck beside the game (a foldable unfolded, or one screen with the rail) put Share and Delete under the report instead of squeezing its date and name into a column one letter wide.

## [0.3.0] - 2026-12-21

### Added
- Back now opens the pause screen in game, and Back again (or B) goes back to the game; on a question like Quit to mods, Back closes the question first. This works with a phone's gesture or navigation bar and the AYN Thor's Back key, from either of the Thor's screens. Select and the other gamepad buttons still go to the game.
- Pause button in Settings > In game: hide the pause button over the game if you'd rather pause with Back. The first time you play with it hidden, a short "Back pauses" note shows in its corner.
- Touch controls, for playing on a phone or tablet without a gamepad: a stick that appears under your left thumb, A, B, Z, C, + and a Spin button on the right, and a tap on the picture to aim the Star Pointer and shoot. Settings > Touch controls has Auto (the default: shown when no gamepad is connected, hidden as soon as you press a gamepad button and back when you touch the screen), On and Off, and how solid the controls look. On the AYN Thor, with its own controller, they never show. The first time they show, a short hint explains moving, aiming and pausing.

### Fixed
- On Android 16 and later, Back no longer closes the game at once, which could cut off a save in progress. Quit to mods in the pause screen is still the way out, and it still asks first.

## [0.2.0] - 2026-12-21

### Added
- FaceShip has its own launcher icon: a ringed planet with a small moon, drawn for the app (nothing in it comes from the game). It adapts to your launcher's icon shape and, on Android 13 and later, follows themed icons. Before, downloaded builds showed Android's blank default icon.
- Avoid camera cutout in Settings, on phones whose screen has a camera hole or notch (the AYN Thor has none, so nothing changes there). On by default: the game draws beside the camera with a black band there instead of under it, and the menus keep their buttons and text clear of it. Off draws everything to the screen's edge, under the camera. The menus follow at once; the game on its next start.
- If the game crashes in its first 20 seconds with a custom Vulkan driver, the next Play asks first: use the system driver this time, or keep the custom driver. Your choice in Settings stays as it is, and Settings says why it asks until a start with that driver goes well. Backing out, swiping the game away or force stopping it never counts as a crash.
- App icon in Settings > Appearance: keep the planet, or put the Starship on your home screen as a shortcut. The Starship is drawn on your device from your own game files (the APK still has nothing from the game in it) and never leaves it; the app drawer keeps the planet. Pressing the Starship again redraws it, and to go back to the planet you remove the shortcut from your home screen. If your home screen app can't add shortcuts (many game frontends can't), Save icon picture saves the Starship as a PNG wherever you choose, to set as FaceShip's icon there.
- On devices with an Adreno 7xx GPU and Qualcomm's own driver, like the AYN Thor, Settings now says under System driver that this driver loses the GPU a few seconds into the game and suggests a Turnip driver. The System driver can still be chosen, and the default is unchanged.
- Import driver in Settings > Vulkan driver opens the file picker, so you can choose an AdrenoTools driver zip (like a Mesa Turnip release) wherever you saved it, instead of copying the package into the app's data folder by hand. The driver is checked, kept inside the app and put in use at once, and Settings says which one is in use or, in plain words, why a zip can't be used. The `driver` folder still works as before.

### Changed
- Vulkan drivers are now kept inside the app, ready for more than one. A Turnip package already in the `driver` folder moves in on its own and stays in use, so nothing changes for you, and the game no longer copies it from shared storage at every start.

- On a phone held upright or in a narrow window, the menus now stack like the Thor's two screens in one: the game card (or the setup checklist) on top at full width, and the full deck below with its tabs and the Import and Play buttons under your thumb. Settings shows once, and searching or naming a loadout gives the keyboard the whole screen. Rotating or resizing keeps your tab, your place in the lists and which half the controller was in. The AYN Thor looks and works as before.
- The deck's tab names are never cut short: on a narrow screen or with a large font the L1 and R1 hints step aside first, then the names wrap.
- On one screen, the deck's note about missing game files no longer sends you to "the top screen".

### Fixed
- A Vulkan driver package whose meta.json names its library with a folder in it (like `../` or a full path) is now refused and the system driver is used instead, so a bad package can't write over the app's own files. A driver that was only partly copied is never loaded.
- The app no longer closes on start on a phone held upright (for example a foldable's cover screen).
- When the GPU driver gave up during play ("the logical device has been lost"), the game crashed a second time on its way out, inside the driver. It now saves and closes cleanly, with only the first error in the crash report. Needs a new game library.

## [0.1.1] - 2026-12-21

### Added
- Crash reports now name the file a crash happened in on Android (the game library, the GPU driver or another library) and how far into it, so a driver crash can be told from a game one.

### Changed
- The game is up to date with FaceShip 1.1.3. On the AYN Thor with a Turnip driver, alpha-tested edges (grass, flowers, fences) are smoothed again; Qualcomm's own driver keeps its workarounds.
- The game's frame cap now follows the screen's refresh rate by default (Monitor refresh) instead of drawing as fast as it can: the same frame rate, steadier, with less work for the GPU. This is for new settings: once settings have been saved (changing any game setting or turning a mod on or off saves them), the frame cap stays as it was until you change it in the game's settings menu.

### Fixed
- Saves, settings and game.log copied into the app's folder over USB or adb (restoring a backup, say) stayed read-only to the app, and game.log silently stopped updating. The game now takes these files over as its own (same contents) before it starts, and says when a file it needs can't be written (in game.log, or in the system log when game.log itself can't be opened).

## [0.1.0] - 2026-12-21

### Added
- A home screen for the game on Android, built for a gamepad first and touch second. The release APK holds the front end only: nothing from the game is in it, and Play needs the game built from your own disc.
- Two screens or one: on a dual-screen device like the AYN Thor the top screen is a showcase and the bottom screen is a control deck with Loadout, Discover and Settings tabs (L1 and R1) and a fixed Play button. On one screen, or with Use the second screen turned off, the deck docks as a side rail and Select moves between the two.
- Loadout: it starts from the game, a card with Play and Mods (which opens Discover), whose picture is the game's logo taken from your own game files in every theme, or a drawn planet until then or with Use game art off. Under it, your mods: turn them on and off (A or X), reorder them (Y, or drag on the deck), and see the focused mod's Riivolution files in its row on the bottom screen (under the mods with one screen). Save named loadouts to switch between.
- Discover: browse and search GameBanana, filter by sort, category or Riivolution only, and install zip, 7z or rar mods in one press. A mod you already have updates in place, and Discover says when a mod isn't a Riivolution mod before you download it.
- During play, the bottom screen shows the mods in this run, time played, Report a problem and Quit to mods. With one screen, the same panel opens from a pause button.
- Safe after a crash: a crash card suggests the likely mod to turn off and offers to play once without mods. Nothing changes until you choose.
- Settings: game files and HD pack status, the Vulkan driver (the system's or a Turnip package), crash reports to share or delete, the theme, animated stars, and the second screen.
- Open source licenses in Settings (About): every library, font and Rust crate in the app with its full license text, and the app's own GPL-3.0 notice with links to its source code and the upstream FaceShip project.
- First launch: if the game files are missing, a checklist shows where to copy them and notices them as they arrive.
- Import game bundle, the setup checklist's first button: bring the game files, the game library and your HD pack in one step from the zip `android/make-game-bundle.sh` makes from your own disc, picked with the file picker or copied over adb to `Android/data/jr.brian.faceship/files/import/`. It checks the bundle and the free space first, shows file and byte counts with Cancel, and swaps everything in only once it is all unpacked, so a canceled or failed import changes nothing. An import cut short by the app closing is finished or cleaned up at the next start. Importing just the library file stays as Import library file only.
- `android/make-game-bundle.sh` makes the game bundle from your own disc in one command on your computer: it extracts the disc, builds the game library and optionally the HD pack, and zips them with a manifest into `faceship-game-<game ID>-c<contract>.zip`, outside the checkout.
- Extract from a disc image: with the game files missing, the setup checklist can take the game out of your own disc image on the device, so only building the game library needs a computer. RVZ and WIA images work as they are; ISO, WBFS and CISO images ask for your Wii common key file, which FaceShip doesn't include. It checks the game and the free space first, shows its progress, can be canceled, and never leaves a half-extracted folder.
- Without the game library (built from your own disc, never in the APK), Play reads Set up the game and opens the setup checklist, which lists the game library and says why it's missing or can't be used.
- Import the game library you built from your own disc (`android/build-game.sh`) from the setup checklist: pick `libmain.so` with the system file picker, or copy it over adb to `Android/data/jr.brian.faceship/files/import/` and press Check again. The copy shows its progress and can be canceled, is checked before it replaces the old one, and is never backed up. Remove game library (pressed twice) deletes it. A library that fails to load is marked Can't be used instead of failing on every Play.
- A game library built for a different version of FaceShip Android is refused on import and at Play, with a note to rebuild it with `android/build-game.sh` from this version.
- Full screen: the status and navigation bars stay hidden on the home screen, in the game and in the pause and crash report screens; swipe in from the edge to see them for a moment. On the AYN Thor's bottom screen the system may keep showing its gesture bar, and the deck's buttons stay clear of it.
- Five themes applied to both screens at once: Observatory, Dawn, Deep space, OLED black, and Galaxy, which draws its sky and Star Pointer from your own game files once they're in place.
- Star Pointer on focus, under the Galaxy theme in Settings: turn it off to mark the gamepad focus with the glow alone.

### Fixed
- Mods that are off now start at the left of their row in the Loadout list, so their names have room, and the highlight around the first and last items in the Loadout and Settings lists is no longer cut off. With one screen, Save as new and Import a mod are now icons at the top of the Loadout card, leaving more room for your mods, and the empty loadout picker says None saved.
