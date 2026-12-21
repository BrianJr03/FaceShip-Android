FaceShip Android 0.1.0

The first release of FaceShip Android, a home screen and mod manager for FaceShip on the AYN Thor and other arm64 Android handhelds (Android 13 or newer).

**This APK has nothing from the game in it.** You make the game from your own disc, and the app helps you bring it in.

### Setting up the game

- **Import game bundle (easiest):** on your computer, `android/make-game-bundle.sh` turns your own disc into one zip with the game files, the game library and, if you want, the HD pack. Copy it to the phone and import it from the setup checklist in one step.
- **Extract from a disc image:** the app can take the game files out of your own disc image on the device (RVZ and WIA as they are; ISO, WBFS and CISO need your own Wii common key file, which FaceShip doesn't include). The game library still comes from a computer.
- **Copy over USB:** copy the extracted files and import the game library on its own.
- Every import is checked first and can be canceled. A canceled or failed import changes nothing.
- Until the game is in place, Play reads Set up the game and opens the checklist.

### The app

- **Two screens or one:** on a dual-screen device the top screen is a showcase and the bottom screen is a control deck with Loadout, Discover and Settings. On one screen, the deck docks as a side rail.
- **Loadout:** starts from the game, with Play and Mods (to find mods in Discover) and the game's logo from your own game files. Below it, turn mods on and off, reorder them, see each mod's files and cover art, and save named loadouts.
- **Discover:** browse and search GameBanana, filter by sort, category or Riivolution only, and install zip, 7z or rar mods in one press. Mods you already have update in place.
- **During play:** the bottom screen shows the mods in this run, time played, Report a problem and Quit to mods.
- **Full screen:** the system bars stay hidden; swipe in from an edge to see them for a moment.
- **Safe after a crash:** a crash card suggests the likely mod to turn off and offers to play once without mods.
- **Five themes:** Observatory, Dawn, Deep space, OLED black and Galaxy, which draws its sky, Starship and Star Pointer from your own game files on the device. The Star Pointer can be turned off in Settings.
- **Settings:** game files and HD pack status, the Vulkan driver (the system's or a Turnip package), crash reports, themes, and open source licenses (Settings > About).

### Fixes

- Mods that are off now start at the left of their row in the Loadout list, so their names have room, and the highlight around the first and last items in the Loadout and Settings lists is no longer cut off. With one screen, Save as new and Import a mod are now icons at the top of the Loadout card, leaving more room for your mods, and the empty loadout picker says None saved.

Check the download with the `.sha256` file next to the APK.
