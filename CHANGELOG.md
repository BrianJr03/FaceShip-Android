# Changelog

All notable changes to FaceShip Android (the Android app in `android/`) are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added
- A home screen for the game on Android, built for a gamepad first and touch second. The release APK holds the front end only: nothing from the game is in it, and Play needs the game built from your own disc.
- Two screens or one: on a dual-screen device like the AYN Thor the top screen is a showcase and the bottom screen is a control deck with Loadout, Discover and Settings tabs (L1 and R1) and a fixed Play button. On one screen, or with Use the second screen turned off, the deck docks as a side rail and Select moves between the two.
- Loadout: turn mods on and off (X), reorder them (Y, or drag on the deck), see each mod's Riivolution files, cover art and load order, and save named loadouts to switch between.
- Discover: browse and search GameBanana, filter by sort, category or Riivolution only, and install zip, 7z or rar mods in one press. A mod you already have updates in place, and Discover says when a mod isn't a Riivolution mod before you download it.
- During play, the bottom screen shows the mods in this run, time played, Report a problem and Quit to mods. With one screen, the same panel opens from a pause button.
- Safe after a crash: a crash card suggests the likely mod to turn off and offers to play once without mods. Nothing changes until you choose.
- Settings: game files and HD pack status, the Vulkan driver (the system's or a Turnip package), crash reports to share or delete, the theme, animated stars, and the second screen.
- Open source licenses in Settings (About): every library, font and Rust crate in the app with its full license text, and the app's own GPL-3.0 notice with links to its source code and the upstream FaceShip project.
- First launch: if the game files are missing, a checklist shows where to copy them and notices them as they arrive.
- Without the game library (built from your own disc, never in the APK), Play reads Set up the game and opens the setup checklist, which lists the game library and says why it's missing or can't be used.
- Five themes applied to both screens at once: Observatory, Dawn, Deep space, OLED black, and Galaxy, which draws its logo, sky and Star Pointer from your own game files once they're in place.
