# FaceShip

A static recompilation, in Rust, of a Wii game, Super Mario Galaxy 2, from your own copy of its
disc: the North American, European, Japanese or Asian version (see
[The game's versions](#the-games-versions)), with a Vulkan renderer and its own launcher. Every PowerPC function in the game's executable is
translated ahead of time into Rust and runs natively against a Rust reimplementation of the
console: no emulator core, no interpreter, no JIT.

**Version 1.0.1.** Windows is the main platform, and the one the game has been played on. The
Linux and macOS ports are experimental: on Linux a contributor has run the title screen and the
intro on an AMD card, and no more is known; the game has not yet been run on a Mac. 1.0.1 repairs
the setup programs of 1.0.0 on all three systems, works around a crash of one graphics driver on
Linux, and brings the name FaceShip to the programs (see [Status](#status)); the game plays the
same.

## What it does

- **The whole game.** Every one of the 250 missions and the eight world maps has been visited on
  Windows, with the game's music and sound (the Wii Remote speaker's sounds come from the PC's
  speakers), its languages (the North American disc's English, French and Spanish; see
  [The game's versions](#the-games-versions) for the others) and its saves.
- **Any screen.** Any aspect ratio (16:9, 21:9, 32:9 or custom) with the 3D view widened, not
  stretched, and the menus covering the whole width. Windowed, borderless or exclusive
  fullscreen, on any screen.
- **Any frame rate.** The game keeps its own 60 ticks a second, and frames are drawn between them,
  uncapped or up to a cap, so the picture moves at your screen's rate.
- **Graphics.** Vulkan, MSAA, an internal resolution from 480p to 4320p, native HDR (HDR10 and
  scRGB) with a calibration screen, and on Windows the upscalers NVIDIA DLSS (with Ray
  Reconstruction and frame generation), AMD FSR 3 (with frame generation) and Intel XeSS; on Linux
  and macOS the game's own FSR 3.1 upscaler (not yet run there). NVIDIA
  Reflex on Windows, and on Linux where NVIDIA's driver offers it. On macOS, HDR through EDR and a
  Low latency mode (experimental).
- **Path tracing.** The whole game can be path traced: light, shadows, light from around and
  reflections, on any GPU with Vulkan ray tracing. NVIDIA cards can use DLSS Ray Reconstruction
  as the denoiser; other cards use the port's own. With the HD texture pack built, surfaces are
  lit as what they are made of: relief, roughness, metal, and lava that gives light of its own.
- **HD textures.** An optional pack of the game's own textures upscaled 4x per side, made on your
  PC from your game files. Texture packs in the Dolphin emulator's format work too, and the
  game can dump its textures to make one.
- **Controls.** Keyboard and mouse, XInput gamepads, and PlayStation and Switch pads through SDL 3
  (pointing by turning the pad or by its touchpad, a shake for the spin, vibration). Every action
  can be rebound, with button prompts for the pad in use. A second player can join on a second
  pad, the mouse or a VR headset's controllers (Co-Star Mode). A real Wii Remote paired with the
  computer can be played as on the console, with its Nunchuk, its pointer by a sensor bar, its
  own shakes and tilts and its vibration (off until switched on; written to the remote's known
  protocol and tested against a simulated remote, not yet with a real one in hand).
- **In the game.** A settings menu (F2) with every option, a real pause, fast-forward, text speed,
  saves kept with backups, and crash reports that are kept. An optional Discord status shows the level,
  stars and lives you have (Game page; off with one switch; see PLAN.md for what it needs); it and
  the button prompts follow the game's language, in all seven of them.
- **VR.** A theater mode through OpenXR: the game on a big screen in a room of its own.
- **The launcher.** Dressed in the game's own graphics, music and sounds (read from your files
  at run time), with every setting, the controls, the game files, the saves and updates.

Left out on purpose: the Wii Remote wrist-strap warning at boot and the HOME menu, which a PC game
has no use for.

## Platforms

| | Windows 10 and 11, x64 | Linux, x86-64 (experimental) | macOS, Apple Silicon (experimental) |
|---|---|---|---|
| Where it stands | played through | builds and passes its tests; the game runs headless; run with a window by a contributor, on one AMD card, to the title screen and the intro | the tools build; built and run with a stand-in for the game's code; the full game not yet run on a Mac |
| Setup program | run from a disc's files to a built launcher | run up to the build, under WSL | built on GitHub; not yet run |
| Path tracing | yes | with the port's own denoiser; not yet seen on a Linux GPU | no (MoltenVK has no ray tracing) |
| FSR 3.1 upscaler | AMD's program, or the game's own passes | the game's own passes (not yet run on Linux) | the game's own passes (not yet run on a Mac) |
| DLSS, XeSS, frame generation | yes | no | no |
| NVIDIA Reflex | yes | where NVIDIA's driver offers it | a Low latency mode in its place |
| HDR | yes | KDE Plasma 6 on Wayland, or gamescope | through EDR, on screens that have it |
| HD texture pack builder | yes | not yet tried (`sb4 build --no-hd` leaves it out) | through Metal; not yet tried |
| VR | yes | not tried with a headset | no |

The game needs a GPU with Vulkan 1.3: on macOS through MoltenVK. The launcher draws with Vulkan
on Windows and Linux, and with Metal on macOS.

## Bring your own game

This repository and its releases hold no game code, data, assets or console keys. The game's
program is made on your PC from your own copy of the game, so it is never in a release. The
launcher's look and sound also come from your game files, read at run time.

You need your own copy of the game, of any of its versions, extracted to a folder: `extracted/` in
the checkout (a second version goes in `extracted-<game ID>/`, such as `extracted-SB4P01/`). Either
let the tools do it:

```
target/release/sb4 extract <disc image> --out extracted
```

or let the setup program do it (see [Installing](#installing)), or use the launcher's Extract
Disc, or Dolphin (right-click the game, Properties, Filesystem, Extract Entire Disc). WIA and RVZ
images need nothing else. WBFS, ISO and CISO images are encrypted: they also need the Wii's
common key, which you supply as a file with `--common-key <file>` (the setup program looks for a
small file with "key" in its name beside the image or itself, checks it against the disc, and
otherwise asks for it).

The recompiler reads the extracted folder and generates the game's code into `game/code`. That
folder, the extracted files, saves (`game/nand`), the HD pack and build output are all
git-ignored and stay on your machine.

## The game's versions

Four versions of the disc can be used. A disc image or an extracted folder of any of them is
found and named by the setup program, and the launcher.

| Version | Game ID | Languages |
|---|---|---|
| North America | `SB4E01` | English, French, Spanish |
| Europe | `SB4P01` | English, French, German, Italian, Spanish |
| Japan | `SB4J01` | Japanese |
| Asia (Taiwan and Hong Kong) | `SB4W01` | Traditional Chinese |

Korea's (`SB4K01`) is not supported yet: setup says so. Another game is refused, and a `.7z`
archive is not read (unpack it first, then give setup the disc image or folder that comes out).

- **The same in all four:** the levels, the art and the music, the controls, the graphics, the HD
  texture pack (one pack serves all four) and the saves: a save made in one version also loads in
  the others, though each version keeps its own.
- **What differs:** the game's own text and fonts, and so its languages (the table above; Japan's
  and Asia's have one, so the language setting cannot be changed there), about a hundred
  textures that have words in them (Europe's 165, Japan's 114, Asia's 103), and the game's
  program, which is built from your disc and is for one version at a time. The launcher's own
  words are in English, French and Spanish, and in English for the other languages. The button
  prompts and the Discord status are in the game's language, in all seven: English, French,
  German, Italian, Spanish, Japanese and Chinese.
- **Changing version:** run the setup program again with the other disc image or folder (it
  asks which one when it finds several). The copy is changed to that version: the first
  version's game files stay in `extracted/`, the next one's go in `extracted-<game ID>/`, no
  save is touched, and the game's program is built again for the new version, some minutes the
  first time for each. In the launcher, choose the other version's folder on the Game Files
  screen: Play then offers to put the right program in place, in a second where it was built
  before. In a checkout, `sb4 build <folder> --game-only` makes the game's program for that
  folder's version and nothing else.

## Installing

The simplest way is the setup program, one file that does everything. From the repository's
Releases page, download the one for your system:

- Windows 10 and 11: `FaceShip-Setup-v1.0.1-windows-x64.exe`
- Linux, x86-64 (experimental): `FaceShip-Setup-v1.0.1-linux-x86_64`
- macOS, Apple Silicon (experimental): `FaceShip-Setup-v1.0.1-macos-arm64.zip`

Put your disc image (or extracted game folder) beside it, or leave it in your Downloads, Desktop
or Documents folder, and start it:

- **Windows:** double-click it. It is not signed, so Windows may say "Windows protected your
  PC": choose More info, then Run anyway.
- **Linux:** allow it to run as a program (in the file manager's Properties, or
  `chmod +x FaceShip-Setup-v1.0.1-linux-x86_64` in a terminal), then double-click it or start it
  from a terminal. Its window needs Vulkan; where none can open, it asks in a terminal instead.
  On a Steam Deck, do this in Desktop Mode (Steam button, Power, Switch to Desktop). Playing in
  Game Mode has not been tried.
- **macOS:** the download is a zip with one app in it, `FaceShip Setup`. Safari unpacks it by
  itself; otherwise double-click the zip. Then double-click `FaceShip Setup`. It is not signed
  with an Apple developer account, so the first time macOS says it could not verify it and
  does not open it: press Done, open System Settings, Privacy & Security, scroll down to
  "FaceShip Setup was blocked", press Open Anyway and confirm. (On macOS 14 and older:
  right-click the app, Open, Open.) After that a double-click starts it. The same from
  Terminal, in the folder it was downloaded to:
  `xattr -dr com.apple.quarantine "FaceShip Setup.app"`, then `open "FaceShip Setup.app"`.
  macOS asks whether it may look in your Downloads folder, then your Desktop, then your
  Documents: that is where it looks for your copy of the game. Keep the game in one of those
  three, or choose it with the button in the window: the first time, macOS starts a downloaded
  app from a place of its own, so a game put beside the app is not seen.

A small window opens, with everything on one page: your game (found by itself and named, with a
list to choose from where several versions are found; or chosen with a button or dropped on the
window), the Wii's common key if your image is encrypted, where FaceShip goes (a `FaceShip`
folder in your home folder, unless you choose another; a copy that version 1.0.0 put in a
`Starship` folder is found and updated where it is), the optional
parts (see [Building](#building)), on Windows the desktop and Start menu shortcuts, and where
Steam is found, adding FaceShip to it (for Big Picture and the Steam Deck; Steam has to be
closed when the setup ends, or run the setup again later). It says
what it installs first and how much room it needs. Press Install, and it works on its own,
showing how far it has got:

1. It installs what building needs where it is missing: Rust (from rust-lang.org, checked
   against its checksum, and added to your PATH); on Windows, Microsoft's C++ build tools
   (through winget, or by Microsoft's own installer where winget is not there, about 5 GB,
   and it waits until Microsoft's installer is done); on Linux, a C toolchain of its own (Zig,
   from ziglang.org, about 54 MB) and SDL 3 (Debian's build of it) where the system has none,
   downloaded into FaceShip's folder with no password; on macOS, Apple's command line tools (it
   starts their installer and waits for it), and MoltenVK and SDL 3 from their makers'
   releases. What it will install is said in the window before Install is pressed, with the
   sizes.
2. It unpacks FaceShip's source, which it carries, into its folder.
3. It extracts your game into `extracted/` there (or `extracted-<game ID>/` where another
   version is in `extracted/` already).
4. It builds the launcher and the game from your game's files, as `sb4 build` does.
5. It adds the shortcuts, and the Steam entry if you chose it. Then Play starts the launcher.

What it printed is kept in `setup-log.txt` in FaceShip's folder.

What each system needs first:

- **Windows:** nothing; the setup program installs the rest.
- **Linux:** a system with glibc 2.39 or newer for the setup program itself (Ubuntu 24.04,
  Debian 13, Fedora 40, a Steam Deck's SteamOS and newer ones; on an older system, build from a
  checkout with `sh sb4.sh build`), and the Vulkan loader (`libvulkan.so.1`), which comes with
  the graphics driver (a Steam Deck has it). Nothing else is needed to build: no compiler, no
  `pkg-config`, no development packages. Where there is no working C compiler (SteamOS has
  none), setup downloads its own, and where there is no SDL 3 (Ubuntu 24.04), it downloads
  that too, both into FaceShip's folder with no password. Only where the Vulkan loader or SDL 3
  is missing and the system's packages can give it (never on SteamOS) does setup offer to
  install it with your password, which you may decline.
- **macOS:** nothing. Setup starts Apple's command line tools' installer where they are
  missing, which macOS shows in a window of its own (press Install, agree, wait), and goes on
  by itself when it is done. (Where Xcode is installed and its licence was never agreed to,
  setup says so and stops: agree to it, then run setup again.) Homebrew's packages are used
  where they are installed.

If a Windows setup program is started on Linux through Wine or Proton, it says so at once and
tells where the Linux one is: use the Linux one.

The first time takes about 15 minutes on a recent PC: more when Rust or the build tools are
installed first, and about 50 minutes more on a fast GPU for the HD texture pack. Your game is
never downloaded; the internet is needed for Rust, the build's libraries and the optional parts.
If your image is encrypted and you have no key file, make an RVZ image of it with Dolphin (right-
click the game, Convert File), which needs none.

To update, run a newer setup program: it offers the folder it used last, and keeps your game's
files, your choices and the HD pack. (Version 1.0.0 was called
Starship: a copy in a folder named Starship is updated where it is.) To add or leave out an optional part, run it again and
change them. `SHA256SUMS.txt` on the release lists the programs' checksums. The setup program is
`sb4` with the release's source in it, so it takes `sb4`'s commands too, from a terminal:
`FaceShip-Setup-v1.0.1-windows-x64.exe setup <disc image> --out <folder>` asks its questions
there instead (`--common-key <file>`, `--no-shortcuts`, `--no-steam`, `--no-start`, `--yes` to agree to the
installs beforehand, and `sb4 build`'s options also work). On Windows it is a windowed program,
so start it with `start /wait` in cmd, or `Start-Process -Wait -NoNewWindow` in PowerShell, for
the terminal to wait for it.

Or clone the repository with git (or take the source of a release from its page) and build it
as [Building](#building) says. In a checkout, `target/release/sb4 setup` does all of the above
but the unpacking, with the checkout's own source. The launcher's updates need a git checkout:
they fetch the new source and build it from your game files (see [Updates](#updates)).

## Building

Windows (or macOS: see [macOS](#macos); or x86-64 Linux: see
[Building on Linux](#building-on-linux)), a Vulkan 1.3 GPU and a stable Rust of 1.99.1 or newer
([rustup](https://rustup.rs); on Windows with the Visual Studio Build Tools' C++ workload, which
rustup offers to install).

```
cargo build --release -p sb4                      # the tools
target/release/sb4 build                          # everything, from extracted/
```

`sb4 build` recompiles the game's code into `game/code`, builds the launcher
(`target/release/sb4-launcher.exe`) and the game (`game/target/release/sb4-game.exe`) with their
icons from your game's files (the ship for the launcher, the save file's icon for the game), and
fetches what you chose of the optional parts below. Each step skips what is already up to date,
and the launcher and the game build side by side (`--sequential` builds one at a time).
At the end it lists what was installed, what was not, and how to add it. The first build takes
a few minutes for the programs, and about 50 minutes more on a fast GPU if you choose the HD pack.

**Optional parts.** Each is your choice: `--hd` or `--no-hd` for the HD texture pack, `--dlss`,
`--fsr` and `--xess` (or `--no-...`) for the upscaler kits. The first build on a terminal asks
once what each is for, how long or how big, and its default (DLSS only where there is an NVIDIA
card); a build with no terminal asks nothing and takes the defaults. The choice is kept in
`hd/choices.txt` for the next build and for the launcher's updates, whose Updates screen has the
HD texture pack and NVIDIA DLSS as rows. Turning a part off never removes what is built or
fetched: a finished pack stays in use, and turning it on again goes on where it stopped. The
launcher also installs, rebuilds and uninstalls the pack itself (Graphics settings, HD textures; Updates, HD Pack):
it says what is there, what making it takes and the models it downloads, asks first, builds
in the background with a bar, and an uninstall frees the room and keeps updates from making it again.
The build uses the same graphics card as the game, so it stops when a game starts (what it made is
kept) and goes on by itself when the game ends.
`sb4 build --dry-run` says what would be built.

**Upscaler kits.** Each is its maker's own program, fetched from the maker's release page into
`hd/kits` (never into the repository), checked against a pinned hash, and optional: AMD FSR
(73 MB; upscaling and frame generation, any graphics card), Intel XeSS (77 MB; any graphics card),
and NVIDIA DLSS (276 MB; the Streamline kit with Ray Reconstruction, frame generation and Reflex;
GeForce RTX cards only). NVIDIA's programs come under NVIDIA's own licences, which are kept with
them in `hd/kits/dlss`, and while DLSS is on in the game, NVIDIA's driver updater runs at each
start and contacts NVIDIA. `sb4 kits --list` lists the kits; `sb4 kits <kit>` fetches one alone.

If the checkout is deep, the Windows linker can fail with `LNK1104` (paths over 260 characters):
`sb4 build` then points cargo's intermediate files at a short folder itself, and says when the
folder is too deep to build in at all. It also stops at once, saying what to do, when cargo or
the game files are missing, when the drive is too full, or when the launcher or the game is
still running.

**Gamepads.** Last, `sb4 build` puts `SDL3.dll` beside the game. It is from
[SDL](https://github.com/libsdl-org/SDL) 3.4.22, the official Windows release, downloaded once
into `sdl/` and checked against a pinned SHA-256, under the zlib licence. Through it, PlayStation
and Switch pads point by turning and by their touchpad, spin with a shake, and vibrate. If the
download fails, the build still finishes and those pads are read without these features;
`sb4 sdl` tries again on its own.

**HD texture pack** (optional, as above). Every texture stored in your game files (models, menus, HUD, fonts, effects)
upscaled 4x per side on your GPU by neural networks, with the game's own mipmaps rebuilt to
match, and compressed as BC7 into `hd/pack` (about 1.3 GB). The console's dither is taken out
of each texture first, so the networks do not redraw it as hatching; a copy takes strong lines
from one faithful network and finer detail only where every network draws it, so what one of
them invents (cells on stone, strokes on bark) does not get in; it may sharpen only where the
original has an edge or grain to sharpen, so glows and gradients stay soft; and colour the
networks shifted is put back. No texture is left out for a bad copy: one the networks cannot
draw well gets a gentler copy or a plain smooth enlargement. Only textures of one colour, ones
whose copy would be the same picture, and any the review's list marks to be left as they are
(one the game reads as numbers, where a changed texel would change the effect; the list names
none at present) have no copy in the pack. Nor do the parts of Mii faces: they are kept in the
Mii library's own file, which the builder does not read, and put together while the game runs.
In the game a few more still show their originals: the hundred or so textures whose smaller
mip levels are painted to change with distance (cloud layers, lava, some grass), whose copies
are not finished, and any texture while a draw reads it as numbers and not as a picture (warp
maps, depth). The first build takes about 50 minutes on a fast GPU; `sb4 hd-pack` makes or finishes it alone and picks up where an interrupted
run stopped. The models' weights are downloaded once into `hd/models` and checked against a pinned
SHA-256. The game and the launcher both draw from the pack by default; Settings, Graphics, HD
textures turns it off for both. Like the rest of your game's files, the pack is git-ignored. Four models share
the work:
[4x-PBRify_UpscalerV4](https://github.com/Kim2091/Kim2091-Models) by Kim2091 (CC0), made for
material surfaces (rock, soil, wood, metal), and three of Venomalia's
[HDcube](https://github.com/Venomalia/HDcube) models, trained on GameCube and Wii textures:
4xHDcube3, the faithful one that draws strong lines (outlines, lettering, faces and eyes),
4xHDcubeDigital-A, a second faithful one, and 4xHDcube-Alpha for transparency and font letter
shapes, which keeps cut-out edges and text outlines smooth. `sb4 hd-pack --model <name>` picks
another surface model; `sb4-hd-pack build` also takes `--drawn-model`, `--agreeing-model` and
`--alpha-model`, and `tools/hd-pack/target/release/sb4-hd-pack models` lists them all.

By hand, the same steps are:

```
target/release/sb4 recompile extracted            # generates game/code from your files
target/release/sb4 hd-pack                        # the HD texture pack: hd/pack (optional)
target/release/sb4 kits fsr xess dlss             # the upscaler kits: hd/kits (optional)
cargo build --release -p sb4-launcher             # the launcher: target/release/sb4-launcher.exe
target/release/sb4-launcher --write-game-icon extracted game/app/icon.ico
target/release/sb4-launcher --write-icon extracted launcher/icon.ico
cargo build --release -p sb4-launcher             # the launcher again, now with its icon
cd game && cargo build --release                  # the game: game/target/release/sb4-game.exe
target/release/sb4 sdl                            # SDL3.dll beside the game (from the checkout)
```

### macOS

The macOS port is new. It was built and run on an Apple Silicon Mac with a stand-in for the
game's generated code, but the full game has not been run on one yet, so expect rough edges:
the app, HDR, Low latency, fullscreen modes and the GPU load below were tried with small test
programs and tests, not yet with the full game.
It needs an Apple Silicon Mac, a recent stable Rust and Apple's command line tools. Homebrew is not
needed: setup starts the tools' installer where they are missing (macOS shows it in a window of
its own; setup waits for it and goes on by itself), and gets MoltenVK (which draws Vulkan through
Metal) from Khronos' release on GitHub and SDL 3 from SDL's own `.dmg`, checked against the
SHA-256 GitHub lists for each, into `sdl/`. Homebrew's own are used where they are installed. The
game loads MoltenVK itself where there is no Vulkan loader, so no loader is needed. SDL 3 is
optional, for gamepad motion, touchpad and vibration. By hand, with Homebrew:

```
brew install molten-vk sdl3
cargo build --release -p sb4                      # the tools
target/release/sb4 build                          # everything, from extracted/
```

`sb4 build` on a Mac ends by making `target/release/FaceShip.app`: one app with the launcher and
the game, which plays on a Mac without Homebrew, because MoltenVK and SDL (and the Vulkan
loader, where Homebrew has it) are copied into it. Start it by double-clicking it, or with
`open target/release/FaceShip.app`.
`sb4 app` makes it again alone from the programs already built. Its icon is the ship from your
game files. It is signed ad hoc and not notarized, so on another Mac the first start has to be
allowed: System Settings, Privacy & Security, Open Anyway (on macOS 14 and older: right-click,
Open). It asks for the macOS the copied libraries were built for (Homebrew's, on the
Mac that builds it). It says it is a game, which is what macOS gives Game Mode to in fullscreen;
whether it does for the game the launcher starts has not been tried yet. Run
from the app, the game keeps its saves in `~/Library/Application Support/sb4-recomp/nand`, not
inside the app, and the launcher uses that folder too. An app left inside the checkout finds the
checkout for updates and the game files, and an update makes the app again. An app moved to
Applications uses the game folder the settings name, and says that updates need a checkout. The
programs also run on their own as before: `target/release/sb4-launcher` and
`game/target/release/sb4-game`, with their saves in `game/nand`.

`sb4 build` leaves out what is for Windows: the upscaler kits, which are Windows libraries (it
does not ask about them), and the programs' `.ico` icons. For gamepads it copies Homebrew's
`libSDL3.dylib` beside the game (or SDL's own release, which setup downloads); without SDL it goes on,
and the pads are read without motion, touchpad and vibration. `sb4 sdl` does that step alone.
`SB4_SDL3_PATH` names another SDL 3 library, and `SB4_VULKAN_LIB` another Vulkan loader. The HD
texture pack is made on the Mac's GPU through Metal, with the same models and the same checks.

**HDR** uses EDR, on a screen that can show it: a MacBook Pro's XDR display, a Pro Display XDR,
or an HDR monitor with High Dynamic Range turned on under System Settings, Displays. Elsewhere
the Display page says so and the game stays in SDR. The picture goes out as extended linear
sRGB, so there is no HDR format to choose. A Mac says no nits, so 203 nits stands for the white
of the Mac's own windows, which follows the brightness setting: an automatic paper white makes
the HUD as bright as that white, and 406 makes it twice as bright. In the game the peak is how
far above that white the screen reaches now, which is less the brighter the screen is set; the
launcher, which shows no HDR itself, says the most the screen can reach. Calibrate HDR works as
on Windows.

**Low latency** (Graphics, off by default) is the Mac's counterpart of NVIDIA Reflex: the screen
holds two frames and no more, and each frame starts as the one before reaches the screen, so
what you do shows sooner. It is for when the Mac keeps up with the screen; a frame that takes
longer than a refresh drops the rate a step (to 60 on a 120 Hz screen). With VSync off it keeps
one frame ahead of the screen. It needs a MoltenVK that can wait for a present, as Homebrew's
and the app's can. A Boost chosen on Windows is On here.

**Fullscreen** switches the monitor to the resolution and refresh rate you choose, as exclusive
fullscreen does on Windows (a ProMotion screen lists 120, 60, 50 and 48 Hz; Automatic keeps the
current rate). The monitor keeps that mode only while the game is in front: Cmd+Tab, Cmd+H,
leaving fullscreen (Ctrl+Cmd+F or the green button) and the game's end, even a crash, give the
desktop its mode back. Where the monitor lists no such mode the game plays borderless and says
so in its log. Borderless is the system's own fullscreen at the desktop's mode.

The performance overlay's GPU load on a Mac is the whole graphics card's, marked "GPU (all)"
(macOS keeps no figure for one program), so other apps using it raise it too. Where macOS gives
none, the overlay estimates the game's own, marked "GPU", as before.

**MetalFX** (Graphics, Upscaler) is Apple's own upscaler, part of macOS, and the Mac's
counterpart of DLSS and XeSS: nothing to download. It is given what the other upscalers are
(the picture drawn smaller, depth, motion and the jitter) and runs on the graphics card through
Metal, between the picture's Vulkan work before and after it. It needs a MoltenVK that hands over
its Metal objects (`VK_EXT_metal_objects`), as Homebrew's and the app's do. On a Mac it is the
faster upscaler by far: on an M5 Pro at 3024x1896 MetalFX took 2.2 ms a picture, the game's own
FSR 6.9 (and 13 before its picture was decoded once a pixel).

**Frame interpolation** (frames drawn between the game's) works on a Mac as elsewhere. Apple's
graphics card lowers its clock while it has little to do, so a picture costs two or three times
as much drawn alone at 60 a second as with frames between: the game tries frames between again
after a while whatever a picture seemed to cost, and keeps them where they fit (on that M5 Pro at
1080p, 145 to 160 pictures a second in most galaxies, the game at 60).

**VSync** on a Mac shows fewer pictures than the screen could (40 to 58 a second on that Mac, and
fewer with Low latency on); with it off, the picture keeps up. Not yet known why.

Not on macOS: path tracing (MoltenVK has no ray tracing), DLSS and XeSS and the frame
generation (Windows libraries), and VR. The FSR upscaler is the game's own passes. In the game, Cmd+, opens the settings menu as F2 does,
and Ctrl+Cmd+F switches fullscreen. The settings file is kept in
`~/Library/Application Support/sb4-recomp`.

## Building on Linux

To try the Linux setup on your own PC or a Steam Deck and report back, see [tools/linux-test](tools/linux-test/README.md).

x86-64 Linux, on Wayland or X11, with a Vulkan 1.3 driver (Mesa's RADV or ANV, or NVIDIA's
own) and a stable Rust of 1.99.1 or newer (`sh sb4.sh` offers to install or update it). Building needs nothing from the system's packages: not `pkg-config`,
not libudev's development files (the launcher reads gamepads through SDL, as the game does), and
not a C compiler that works, which a Steam Deck lacks. Some crates the build uses compile C
(bzip2, lzma and the TLS library), so `sh sb4.sh` and the setup program test the system's `cc` by
compiling and linking a small program, and where it cannot, download Zig (ziglang.org, 0.15.2,
checked against its SHA-256) into `toolchain/` and point cargo at it, through `.cargo/config.toml`
(a block between two marked lines, which you may delete to build with the system's compiler
again). That needs no password and touches nothing of the system. The folder must allow programs
to run from it (an SD card mounted `noexec` does not). The game and the launcher need the Vulkan
loader and SDL 3.2 or newer at run time. SDL gives the game its window, sound and gamepads, and
the launcher its sound, its gamepads and the list of screens. Both programs load SDL as they
start, so no ALSA or PipeWire headers are needed: SDL plays through whatever the system uses.

```
sudo apt install libvulkan1 mesa-vulkan-drivers libsdl3-0    # Debian 13, Ubuntu 25.04 and newer
sudo dnf install vulkan-loader mesa-vulkan-drivers SDL3      # Fedora 42 and newer
sudo pacman -S --needed vulkan-icd-loader sdl3               # Arch, with vulkan-radeon, vulkan-intel or nvidia-utils
```

None of that is needed for the build, only to run, and the SDL package not at all: where the
system has no SDL 3 (Ubuntu 24.04), the build puts Debian 13's `libSDL3.so.0` (SDL
3.2.10, from deb.debian.org, checked against its SHA-256) beside the programs, where they look
first. That build of SDL needs glibc 2.38 or newer: on an older system (Ubuntu 22.04, Debian
12) it does not load, the build says so, and SDL 3 has to be built from its source. On SteamOS nothing is installed into the system at all: its files are read-only and an
update would wipe them.

```
sh sb4.sh build                                   # builds the tools, then everything, from extracted/
```

`sb4.sh` builds `sb4` (fetching the C toolchain first where the system has no working compiler) and runs it; `cargo build --release -p sb4` and `target/release/sb4 build` do
the same. On Linux, `sb4 build` leaves out the upscaler kits (DLSS, FSR 3, XeSS and their
frame generation are Windows programs; the FSR upscaler is the game's own) and SDL3.dll. Each program's icon is a PNG file beside it:
`target/release/sb4-launcher.png` and `game/target/release/sb4-game.png`. Last, the build puts
`sb4-launcher.desktop` and `sb4-game.desktop` in `~/.local/share/applications`, so the launcher
is in the desktop's app menu as FaceShip Launcher, and the game's window has its name and icon.
`--no-desktop` leaves them out. The build also says where the game's SDL 3 is, or that none was
found. The programs are `target/release/sb4-launcher` and `game/target/release/sb4-game`.

What is different from Windows:

- **Graphics.** The AMD FSR 3.1 upscaler is there: the game runs its own passes of it (AMD's
  source, MIT licence), with nothing to download. The XeSS and DLSS rows and frame generation are
  not shown (their kits are Windows programs). Path tracing uses the
  port's own denoiser. Reflex is offered where NVIDIA's driver has `VK_NV_low_latency2`.
- **AMD cards.** Mesa 26.3.0 and 26.3.1 have a driver crash at the title screen, which the game
  works around by itself (it says so in its log). Mesa 26.3.2 or newer does not have it.
- **HDR.** HDR10 works where the desktop offers it to games: KDE Plasma 6 on Wayland, or
  gamescope. Elsewhere the picture is SDR. Linux does not say whether a screen can show HDR, so
  the settings say so. The brightness comes from the settings and the HDR calibration.
- **Windows and screens.** SDL uses Wayland where there is one, else X11
  (`SDL_VIDEO_DRIVER=x11` picks X11). Screens are named as SDL names them.
- **Sound.** The game and the launcher play on the device chosen in the settings, or follow the
  desktop's default device. The console's surround goes to rear speakers where the device has
  them.
- **VR.** The VR server that runs is used: WiVRn, Monado or SteamVR (ALVR through it), a
  Flatpak's too, by its own runtime. Then the runtime the system names as active:
  `active_runtime.x86_64.json` or `active_runtime.json` in `~/.config/openxr/1/`, then in
  `/etc/xdg/openxr/1/`. The VR page's VR server row puts one first; `XR_RUNTIME_JSON` names one
  alone. It has not been tried with a headset.

## Playing

Start `target/release/sb4-launcher.exe` (on Linux and macOS `target/release/sb4-launcher`, which
`sb4 build` on Linux also puts in the desktop's app menu as FaceShip Launcher), pick your game
folder or disc image if it does not find it on its own, set your controls, and press Play. The
launcher stays open while you play. The game can also be started on its own: from `game/`, run
`target/release/sb4-game` (`.exe` on Windows). [PLAN.md](PLAN.md) lists its options.

To start it from Steam (Big Picture, or the Steam Deck's Game Mode), `target/release/sb4 steam`
adds the launcher to Steam as a non-Steam game, for every Steam user on the PC, on Windows and
Linux. Close Steam first (Steam > Exit): while it runs, it writes its own list over the one
added to. Running it again updates the entry instead of adding another, and keeps what you set
on it in Steam.

In the game, F2 opens the settings menu (on macOS also Cmd+,): graphics, sound, controls and the
game's own options, and Quit Game. Settings are kept in one file the launcher and the game share
(on Windows in `%APPDATA%\sb4-recomp`).

**A real Wii Remote.** Under Controls, switch on *Play with a real Wii Remote*, pair the remote
with the computer's Bluetooth and press a button on it. On Windows, as other programs that read
Wii Remotes describe it (not tried here): in Control Panel's Devices and Printers choose Add a
device, hold 1 and 2 on the remote so its lights blink, pick it (it is listed as Nintendo
RVL-CNT-01, a later remote as Nintendo RVL-CNT-01-TR), and when a code is asked for go on
without one (the remote has none that can be typed); a remote paired this way may want pairing
again each time it has been switched off. The remote's
buttons are the game's own, a Nunchuk plugged into it is read, and its shakes and tilts are
yours: the spin is a shake, and the Star Ball and Fluzzard are steered by holding the remote as
the game shows. It points by a sensor bar whose lights are on (the console's own bar with the
console on, a bar with its own power, or two candles a hand apart); say under Controls whether
the bar is above or below the screen. Without a bar the mouse keeps pointing. The keyboard, the
mouse and gamepads go on working beside it, its Home button held a moment opens the settings
menu, and a second remote can be the second player's (Second player, *Second Wii Remote*). To switch a
remote off, hold its power button. This was written to the remote's known protocol and tested
against a simulated remote; it has not been tried with a real one yet ([PLAN.md](PLAN.md), "A
real Wii Remote", says what is and is not checked). If you try one, the game's log (its
`[input]` lines) says how far it got: please send it with your report. On Linux the system's own driver also talks
to a paired remote and the device needs to be readable by your user. On macOS the game finds
and connects the remote itself over Bluetooth, as the Dolphin emulator's macOS build does: it
need not be paired in System Settings. With the setting on, press 1 and 2 together (or the
red button under the battery cover) so its lights blink, and the game's Bluetooth search
should find it within a few seconds. The first time, macOS asks whether FaceShip may use Bluetooth: allow it
(Privacy & Security, Bluetooth). This needs the game run from FaceShip.app, whose Info.plist
says why it uses Bluetooth; a remote that macOS has connected as a HID device itself is read
through SDL instead. The macOS way has not been tried with a real remote at all: its
`[input] Bluetooth:` lines say how far it got (a search, a remote found, the connection, each
of its two channels, the first report).

A texture pack made for the game in the Dolphin emulator's format (a folder of `tex1_...` PNG or
DDS pictures) can be shown too: choose its folder under Graphics in the launcher. Its pictures
come before the HD pack's copies; a texture it has no picture for, or whose file cannot be read,
keeps the HD pack's copy (or the game's own). A pack laid out as Dolphin has it, a folder for
each game ID (`SB4E01`, `SB4P01`, `SB4J01`, `SB4W01`, or `SB4` for any version), is read whole,
as a texture is the same picture in every version: where two folders have a picture for the
same texture, the one of the version you play comes first, then `SB4`. To make one, turn on
Dump textures there (the game then writes each texture it shows to `texture-dump` beside the
settings file, in a folder named for the version, `SB4E01` for instance; a texture another
version dumped already is not dumped again), or write them all at once with
`sb4-hd-pack export <game-folder> <out-folder>`; [PLAN.md](PLAN.md), "Texture packs and texture
dumping", says what is read and what is not. Dumped pictures are game data: keep them out of the
repository.

## Updates

A copy made by the setup program is updated by running a newer setup program (its Updates screen
says so). In a git checkout, the launcher looks for a new version as it starts (Settings, Updates). It
follows releases (`vMAJOR.MINOR.PATCH` tags on `main`, whose notes it shows), or every new commit
of `main` if you choose nightly. An update fetches the new source into the checkout and builds it
with `sb4 build` from your own game files, keeping your choices of the optional parts. The
launcher holds no password or token: it goes through the git program, signed in as you are.
See [launcher/README.md](launcher/README.md), "Updates".

## Is it safe?

Only what was checked is written here; [PLAN.md](PLAN.md), "Is it safe? The audit of 16 December
2026", has the numbers.

- **Which Rust.** The stable one from [rust-lang.org](https://www.rust-lang.org), never nightly: the
  code uses no unstable feature. Rust 1.99.1 is the oldest asked for, because 1.96.1, 1.97.1,
  1.98.1 and 1.99.1 are point releases that fixed bugs in the compiler (code it compiled wrongly),
  and the newer the stable release, the fewer such bugs are left in it. Setup, `sb4 build` and
  `sh sb4.sh` update an older Rust that came with rustup (`rustup update stable`) and say what to
  do for any other. The newest stable one is fine, and is what rustup gives. On Windows it is the
  one for Microsoft's tools (`x86_64-pc-windows-msvc`, rustup's default there): where the default
  Rust is for the GNU tools (`x86_64-pc-windows-gnu`), setup and `sb4 build` add rustup's stable
  Rust for Microsoft's tools beside it, and builds use that one.
- **What "unsafe" means.** Rust checks memory use for you, except in blocks marked `unsafe`, where
  the programmer promises it by hand. It is not a label for dangerous software, and not another
  version of Rust: it is part of the stable language, and every program that talks to a graphics
  card, a window system or a C library (Vulkan, SDL, Windows) has such blocks, as the libraries it
  uses do. This project has 871 by hand, and about a quarter say in a comment why they are sound.
  They are in the graphics, window, audio, gamepad and system-call code and in the memory the
  recompiled game runs in, and the code that translates the game has about 50,000 more
  (calls between its parts, written by `sb4 recompile`). The crates that read your game's disc
  image and files, the settings, the texture packs and the downloads have none, and the compiler is
  told to refuse any (`#![forbid(unsafe_code)]`); the readers are also tried with damaged and
  hostile files in the tests.
- **What it downloads, and from where.** All over https, from the maker's own page, and each file
  is compared with a fixed SHA-256 (a git object id for AMD's files) before it is used; one that
  does not match is deleted. Rust's installer (static.rust-lang.org, checked against the checksum
  rust-lang.org gives); the upscaler kits you choose, from AMD, Intel and NVIDIA's GitHub pages;
  SDL 3 (libsdl-org's GitHub on Windows and macOS, Debian's package archive on Linux); MoltenVK
  (Khronos' GitHub, macOS); Zig, a C compiler, on a Linux that has none (ziglang.org); the
  upscaling models for the HD pack, from their authors' GitHub pages; the Rust libraries
  (crates.io, locked to exact versions by `Cargo.lock`). The launcher's updates go through your own
  `git` to GitHub. On Linux and macOS setup asks before installing system packages (your system's
  package manager, Homebrew); on Windows, before installing Microsoft's build tools (winget).
- **What it sends.** Nothing but those requests, which carry no account, name or identifier of
  yours. The game and the launcher have no network code of their own (the only HTTP client is the
  one in setup and the build tools that fetches the files above). The Discord status is on until
  you switch "Discord status" off on the Game page. While it is on and the Discord app is open on
  the same computer, the game tells that app (over a local pipe or socket, not the internet) the
  level you are in, your stars and your lives, when you began playing, the game's name and the
  game's process number; Discord then shows it on your profile. Off, the game does not even connect
  to Discord.
- **How to check.** `rustc --version`; `git grep -n "https://"` lists every address in the source;
  `cargo tree --locked` lists every library; `git grep -nw unsafe -- crates launcher tools` lists
  every `unsafe`; the pinned checksums are in `crates/kits/src/lib.rs`, `tools/hd-pack/src/models.rs`
  and `tools/sb4/src/sdl.rs`.

## Status

1.0.0 is the first release. On Windows the whole game plays: every mission and world map has
been visited, and each option above was tried in the game ([PLAN.md](PLAN.md) has the
measurements). The Linux port builds and passes its tests, and the game runs headless (no window,
built and run under WSL). With a window and a GPU it has been run by a contributor, to the title
screen and the intro on an AMD card (KDE Plasma 6, and inside gamescope); its sound and its pads
there have not been reported on. The macOS
port was built and run on a Mac with a stand-in for the game's code, but the game itself has not
yet run on a Mac. Expect rough edges on both. The Windows setup program was run from a disc's
files to a built launcher; the Linux one was run under WSL up to the build; the macOS one is
built by GitHub Actions and has not yet been run.

1.0.1 is a repair of the setup programs, and the first release under the name FaceShip in the
programs themselves (the window, the launcher, the folder and the shortcuts say FaceShip; a
copy that 1.0.0 set up is found and updated where it is):

- **Windows.** A PC with a Visual Studio and no C++ tools was told the tools "were not added"
  and sent to a page of Microsoft's that no longer exists. Setup now waits until Microsoft's
  installer is really done before it looks for the tools, falls back on Microsoft's own
  installer of the Build Tools (downloaded from Microsoft, run only with Microsoft's signature
  on it) where winget is missing or does not do it, and names an address that is there.
- **Linux.** On a Steam Deck the system's packages cannot be installed, and the build stopped
  with "linker `cc` not found". Setup no longer needs them: where no C compiler works it
  downloads one of its own (Zig) into FaceShip's folder, with no password, and the launcher
  reads gamepads through SDL, so that libudev's development files and pkg-config are not needed.
- **macOS.** The setup program was a bare file that a double-click could not start. It is now
  an app in a zip, `FaceShip Setup`, and it no longer needs Homebrew.
- **Setup's window.** On a system that has much to say before Install (a Linux with read-only
  system files and no C compiler), the window's last lines were drawn over the box above them.
  Each page now gives its buttons their room first, and the rest scrolls where the window is too
  short for it; the window is made taller where the screen has the room, and can be resized. What
  setup installs first has a box of its own, and the notes are shorter and say each thing once.
- **Linux, AMD cards.** With Mesa 26.3.0 or 26.3.1 the game crashed at the title screen, about
  two seconds after its window opened (seen on a Radeon 660M): a crash in the driver (RADV),
  which Mesa 26.3.2 mended. The game works around it on those two versions (adriadam10's
  work). Its log now names the graphics card and its driver at every start, and the launcher's
  box after a crash gives the crash report's path once, without the log's last lines, which
  said nothing of the crash.

How far these repairs were tried. The three paragraphs that follow are of the setup programs as
they stood before the last changes (the window's layout, the name written FaceShip, the shorter
notes, the driver workaround and what is shown after a crash); the paragraph after them is of
those. (The setup programs that were run to their end last are builds of the commit two before
the last, made as the release's are. The two after it give setup's window its own look on a
system set to light, which is said below, and change this README and PLAN.md.)

On Windows, on one PC (Windows 11), for real: with no Visual Studio at all setup installed
Microsoft's build tools through winget, and with winget taken away through Microsoft's own
installer; where the Build Tools were there without their C++ part it added it. Each time it
went on to build the launcher and the game from the game's files, in a new folder, and both
started. That PC has Windows' permission prompts switched off, so one thing was not met for
real there: the Visual Studio Installer handing its work to a second process and coming back
first, which is the likely cause of the report's message (on that PC the 1.0.0 setup did not
fail either). That, a cancelled install, an installer already open, a restart asked for and a
download Windows does not confirm were tried against stand-ins for Microsoft's programs: the
1.0.0 setup gives the report's message there, and this one waits and goes on. Not tried: a PC
with the permission prompts on, and Windows 10.

On Linux, in a bare Ubuntu 24.04 on GitHub's runner, with no compiler, no C headers and no
Rust: `sb4.sh` and the setup tool each fetched the toolchain from nothing and built with it,
the launcher and the setup program were compiled and linked by it and need nothing of the
system but its C library, SDL 3 was fetched, and the tests passed (but for one about memory,
left out there, which fails on Linux whatever compiles it). The setup program itself has not
yet been run through to a built game on Linux: its one run on a system without a compiler was
under WSL 1, where the toolchain it fetched cannot run, and it stopped there and said so. The
game was not built with the toolchain (it is made from your own files), and nothing has run
on a Steam Deck yet.

On macOS, the app was built, unpacked and opened on GitHub's macOS 26 runner, where its window
came up, and the setup tool's tests passed there; the question macOS asks at the first start
of a download, and a whole setup, have not been tried on a Mac.

The last changes. On the same Windows PC the setup program was run twice to its end: into a new
folder (built in 3 min 15 s), and over a copy that 1.0.0 had unpacked into a Starship folder,
which it found and updated where it was. The launcher and the game started each time. The
launcher of a git checkout of 1.0.0 found 1.0.1 on a local copy of the repository, installed
it, and started as FaceShip Launcher. Setup's window is drawn by tests without a screen (its
fullest first page at four sizes, a failed setup with a long message), on Windows and on Linux,
and was looked at on Windows filled with the lines of the Linux report, at its full height and
squeezed short. It has not been seen on a Linux desktop, where how far it may grow is the
desktop's to grant.

On GitHub's runners, on the commit two before the last: the Linux trial passed again (a bare
Ubuntu 24.04 with no compiler: the toolchain fetched, the programs built with it, 1,118 tests),
and the macOS app was built and opened, its window in the new layout, and the setup tool's 93
tests passed on the Mac. That window's picture showed one more fault, which 1.0.0 had too: on a
system set to a light look (the runner; Windows as it comes) the window took the toolkit's
light look, grey buttons and dark words on its dark blue. It has its own look everywhere now,
which a test draws under both; the macOS app of the release itself is built and opened on a
runner once more before it is published.

The driver workaround was tried by its author on a Radeon 660M: with Mesa 26.3.1 the game
crashed at the title in seven runs of seven, and with the workaround it ran on, the title and
the intro drawn. Whether the report that led to it (a crash two seconds after the window
opened, on Bazzite, the card not known) was that crash is not known: neither the game's log nor
its crash report named the card or its driver then.

Known gaps:

- In the HD pack, the textures whose smaller mip levels are painted to change with distance
  (cloud layers, lava, some grass) still show their originals.
- On Linux, the game has been seen on one PC with a GPU, to the title screen and the intro; its
  sound and pads have not been reported on; the HD texture pack builder has not been tried
  (build with `sb4 build --no-hd`); VR has not been tried with a headset; and HDR needs KDE
  Plasma 6 on Wayland or gamescope.
- On macOS there is no path tracing, upscaler or VR; a Low latency mode stands in for Reflex, and
  HDR goes through EDR. `sb4 build` makes `FaceShip.app`, which has not yet been tried on another
  Mac.

[PLAN.md](PLAN.md) has the design, the measurements and what is open.

## Contributing

Pull requests are welcome: [CONTRIBUTING.md](CONTRIBUTING.md) says what one needs and how to
try the game without playing it.

## License

FaceShip's own code is free software under the GNU General Public License, version 3 or (at your
option) any later version; see [LICENSE](LICENSE). It covers this project's code only. The game,
its code and its assets belong to their owners and are not part of this repository or its
releases.
