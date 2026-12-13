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

Windows, a Vulkan 1.3 GPU and a recent stable Rust.

```
cargo build --release -p sb4                      # the tools
target/release/sb4 recompile extracted            # generates game/code from your files
cd game && cargo build --release                  # the game: game/target/release/sb4-game.exe
cargo build --release -p sb4-launcher             # the launcher: target/release/sb4-launcher.exe
```

If the checkout sits in a deep folder, the Windows linker can fail with `LNK1104` (paths over 260
characters). Point cargo's intermediate files somewhere short first, for example
`set CARGO_BUILD_BUILD_DIR=C:\b\sb4`.

## Playing

Start `target/release/sb4-launcher.exe`, pick your extracted game folder if it does not find it
on its own, set your controls, and press Play. The game can also be started on its own from
`game/` with `target/release/sb4-game`; [PLAN.md](PLAN.md) lists its options.

## Status

The game boots, plays its opening with its music and sound, runs its menus and reaches the
first galaxy with keyboard, mouse or an XInput gamepad. It widens to any aspect ratio (21:9,
32:9 or custom) with menus that cover the whole width, and draws frames between the game's own
60 a second, uncapped or up to a cap, with MSAA. Left out on purpose: the Wii Remote
wrist-strap warning at boot and the HOME menu, which a PC game has no use for.
[PLAN.md](PLAN.md) has the phases, what exists and what is open.

## License

Starship's own code is free software under the GNU General Public License, version 3 or (at your
option) any later version; see [LICENSE](LICENSE). It covers this project's code only. The game,
its code and its assets belong to their owners and are not part of this repository.
