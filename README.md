# Starship

A static recompilation, in Rust, of the USA release of a Wii game (game ID `SB4E01`), with a
Vulkan renderer and its own launcher. Every PowerPC function in the game's executable is
translated ahead of time into Rust and runs natively against a Rust reimplementation of the
console: no emulator core, no interpreter, no JIT.

## Bring your own game

This repository holds no game code, data, assets or console keys. You need your own copy of the
game, extracted to a folder: for example with Dolphin (right-click the game, Properties,
Filesystem, Extract Entire Disc) into `extracted/` in the checkout. The recompiler reads it and
generates the game's code into `game/code`. That folder, the extracted files, saves (`game/nand`)
and build output are all git-ignored and stay on your machine. The launcher's look and sound also
come from your extracted files, read at run time.

## Building

Windows (or x86-64 Linux: see [Building on Linux](#building-on-linux)), a Vulkan 1.3 GPU and a
recent stable Rust.

```
cargo build --release -p sb4                      # the tools
target/release/sb4 build                          # everything, from extracted/
```

`sb4 build` recompiles the game's code into `game/code`, makes the HD texture pack, builds the
launcher (`target/release/sb4-launcher.exe`) and the game (`game/target/release/sb4-game.exe`),
and gives each its icon from your game's files: the launcher the game's picture of the ship, the
game its save file's icon. Each step skips what is already up to date. `sb4 build --no-hd`
leaves the pack out; if the pack cannot be made, the build says so and goes on, and `sb4 hd-pack`
tries it again. A pack that has to be made again is built in `hd/pack.next` while the old one
stays in use, and takes its place when finished.

**Gamepads.** Last, `sb4 build` puts `SDL3.dll` beside the game. It is from
[SDL](https://github.com/libsdl-org/SDL) 3.4.22, the official Windows release, downloaded once
into `sdl/` and checked against a pinned SHA-256, under the zlib licence. Through it, PlayStation
and Switch pads point by turning and by their touchpad, spin with a shake, and vibrate. If the
download fails, the build still finishes and those pads are read without these features;
`sb4 sdl` tries again on its own.

**HD texture pack.** Every texture stored in your game files (models, menus, HUD, fonts, effects)
upscaled 4x per side on your GPU by neural networks, with the game's own mipmaps rebuilt to
match, and compressed as BC7 into `hd/pack` (about 1.2 GB). The console's dither is taken out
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
maps, depth). The first build takes about an hour on a fast GPU; `sb4 hd-pack` makes or finishes it alone and picks up where an interrupted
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
target/release/sb4 hd-pack                        # the HD texture pack: hd/pack
cargo build --release -p sb4-launcher             # the launcher: target/release/sb4-launcher.exe
target/release/sb4-launcher --write-game-icon extracted game/app/icon.ico
target/release/sb4-launcher --write-icon extracted launcher/icon.ico
cargo build --release -p sb4-launcher             # the launcher again, now with its icon
cd game && cargo build --release                  # the game: game/target/release/sb4-game.exe
target/release/sb4 sdl                            # SDL3.dll beside the game (from the checkout)
```

If the checkout sits in a deep folder, the Windows linker can fail with `LNK1104` (paths over 260
characters). Point cargo's intermediate files somewhere short first, for example
`set CARGO_BUILD_BUILD_DIR=C:\b\sb4`.

## Building on Linux

x86-64 Linux, on Wayland or X11, with a Vulkan 1.3 driver (Mesa's RADV or ANV, or NVIDIA's
own) and a recent stable Rust. Besides those, the build needs a C toolchain, pkg-config and
libudev's development files (the launcher reads gamepads through it). The game and the launcher
need the Vulkan loader and SDL 3.2 or newer. SDL gives the game its window, sound and gamepads,
and the launcher its sound and the list of screens. Both programs load SDL as they start, so no
ALSA or PipeWire headers are needed: SDL plays through whatever the system uses.

```
sudo apt install build-essential pkg-config libudev-dev libvulkan1 mesa-vulkan-drivers libsdl3-0   # Debian 13, Ubuntu 25.04 and newer
sudo dnf install gcc pkgconf-pkg-config systemd-devel vulkan-loader mesa-vulkan-drivers SDL3       # Fedora 42 and newer
sudo pacman -S --needed base-devel systemd-libs vulkan-icd-loader sdl3                            # Arch, with vulkan-radeon, vulkan-intel or nvidia-utils
```

Ubuntu 24.04 and older have no SDL 3 package. Build SDL 3.2 or newer from
[its source](https://github.com/libsdl-org/SDL/releases) and either install it, or put its
`libSDL3.so.0` beside the game (`game/target/release`), where the game looks first.

```
sh sb4.sh build                                   # builds the tools, then everything, from extracted/
```

`sb4.sh` builds `sb4` and runs it; `cargo build --release -p sb4` and `target/release/sb4 build` do
the same. On Linux, `sb4 build` leaves out the upscaler kits (DLSS, FSR 3, XeSS and their frame
generation are Windows programs) and SDL3.dll. Each program's icon is a PNG file beside it:
`target/release/sb4-launcher.png` and `game/target/release/sb4-game.png`. Last, the build puts
`sb4-launcher.desktop` and `sb4-game.desktop` in `~/.local/share/applications`, so the launcher
is in the desktop's app menu as Starship Launcher, and the game's window has its name and icon.
`--no-desktop` leaves them out. The build also says where the game's SDL 3 is, or that none was
found. The programs are `target/release/sb4-launcher` and `game/target/release/sb4-game`.

What is different from Windows:

- **Graphics.** The upscaler and frame generation rows are not shown. Path tracing uses the
  port's own denoiser. Reflex is offered where NVIDIA's driver has `VK_NV_low_latency2`.
- **HDR.** HDR10 works where the desktop offers it to games: KDE Plasma 6 on Wayland, or
  gamescope. Elsewhere the picture is SDR. Linux does not say whether a screen can show HDR, so
  the settings say so. The brightness comes from the settings and the HDR calibration.
- **Windows and screens.** SDL uses Wayland where there is one, else X11
  (`SDL_VIDEO_DRIVER=x11` picks X11). Screens are named as SDL names them.
- **Sound.** The game and the launcher play on the device chosen in the settings, or follow the
  desktop's default device. The console's surround goes to rear speakers where the device has
  them.
- **VR.** OpenXR runtimes are found the Linux way:
  `~/.config/openxr/1/active_runtime.json`, then `/etc/xdg/openxr/1/`. For example, Monado or
  SteamVR. It has not been tried with a headset.

## Playing

Start `target/release/sb4-launcher.exe` (on Linux `target/release/sb4-launcher`, which `sb4
build` also puts in the desktop's app menu as Starship Launcher), pick your extracted game folder
if it does not find it on its own, set your controls, and press Play. The game can also be started on its own from
`game/` with `target/release/sb4-game`; [PLAN.md](PLAN.md) lists its options.

A texture pack made for the game in the Dolphin emulator's format (a folder of `tex1_...` PNG or
DDS pictures) can be shown too: choose its folder under Graphics in the launcher. Its pictures
come before the HD pack's copies. To make one, turn on Dump textures there (the game then writes
each texture it shows to `texture-dump` beside the settings file), or write them all at once with
`sb4-hd-pack export <game-folder> <out-folder>`; [PLAN.md](PLAN.md), "Texture packs and texture
dumping", says what is read and what is not. Dumped pictures are game data: keep them out of the
repository.

## Status

The game boots, plays its opening with its music and sound (the sounds the Wii Remote's speaker
makes come from the PC's speakers), runs its menus and reaches the first galaxy with keyboard,
mouse or an XInput gamepad. It widens to any aspect ratio (21:9, 32:9 or custom) with menus that
cover the whole width, and draws frames between the game's own 60 a second, uncapped or up to a
cap, with MSAA. Left out on purpose: the Wii Remote wrist-strap warning at boot and the HOME
menu, which a PC game has no use for.
[PLAN.md](PLAN.md) has the phases, what exists and what is open.

## License

Starship's own code is free software under the GNU General Public License, version 3 or (at your
option) any later version; see [LICENSE](LICENSE). It covers this project's code only. The game,
its code and its assets belong to their owners and are not part of this repository.
