# Starship Launcher

The launcher for **Starship**, the PC recompilation of SB4E01. It picks the game files, edits
every setting the runtime reads, rebinds controls, plays the game's music, and starts the game.
It writes `%APPDATA%\sb4-recomp\settings.toml` (the schema is the `sb4-settings` crate in
`crates/settings`).

## Screens and navigation

The window has no Windows title bar: the name and minimize / maximize / close buttons (the
game's own marks) sit straight over the sky at the top, with no band or line dividing them
from the rest. Drag along the top to move the window; double-click there to maximize; drag any
edge or corner to resize. On Windows 11 the window has rounded corners and a thin orange edge,
the orange of the logo's "2".

Below it, the game's logo sits top left with "Starship Launcher" under it. A large menu runs
down the left. An orange bar, an arrow and a Luma mark the item the pointer is on, or, with
the pointer elsewhere, the item the keys or a click last chose. On Settings the open page's
name stays gold while the bar is on another item, and pointing at an item does not turn the
page: a click or Enter does. The right panel shows the chosen screen. Key hints along the
bottom are the game's own button pictures. On Home the panel about the game sits level with the
menu, in the middle of the space to its right.

Everything reacts to the pointer at once, with no easing. A short tick plays when the pointer
reaches another menu item or list line; other controls light up silently. Each sound waits a
moment before it can play again, and the tick keeps quiet right after a louder sound, so quick
movements never pile sounds up.

| Screen | Menu | Panel |
|---|---|---|
| Home | Play, Game Files, Settings, Music, Quit | Mario's portrait, the game's title, Installed or what is missing, and the game / files / recomp / music facts |
| Game Files | Game Folder, Disc Image, Common Key, Reload Look, Back | The three paths with Browse and Clear, and what was read from the game |
| Settings | Display, Graphics, Audio, Controls, Back | That page's settings, ending in "Reset This Page" |
| Music | Shuffle, Music on/off, Back | Every track the launcher can play, named as the game names them |

Keyboard and gamepad work everywhere: Up/Down (or the D-pad and left stick) move, Enter / Space
/ A selects, Escape / Backspace / B goes back. On Settings, Right or Select steps into the page;
in a page, Left/Right change the focused row, Select flips switches and opens lists. On Home,
Back moves to Quit, and Back again quits.

Settings save themselves 0.6 s after the last change; "Saved" fades in beside the page title.

The renderer is wgpu with **Vulkan only** (no Direct3D, OpenGL or fallback), as is the game.
If no Vulkan driver is present the launcher says so and exits.

## Everything on screen and everything you hear comes from the game

The launcher has **no artwork, fonts, shapes, sound effects or music of its own**, and no
stand-ins for them. All of it is read from the player's extracted game folder each time the
launcher starts, decoded in memory, and never copied or cached.

| What you see or hear | Where it comes from in the game files |
|---|---|
| All text | The game's message font (`LocalizeData/<language>/LayoutData/Font.arc`), with an outline and a gold or white gradient |
| Key hints, arrows, music notes | The game's button picture font (`PictureFont.brfnt` in the same archive) |
| Title logo | The title layout (`LayoutData/TitleLogo.arc`): each picture placed where the layout file puts it |
| Window icon | The squarest solid picture of that logo |
| Main backdrop | The world map skies of Worlds 1 to 6 and World S (`LayoutData/ResultMapBG.arc`), enlarged smoothly with a slow pan of its own (it does not follow the pointer); every 10 s another one, picked at random, fades in |
| Star field and glow over the skies | The title-screen sky model (`ObjectData/BeyondTitleSky.arc`) |
| Panels, list boxes, Mario's frame, the stick rings | The system window (`LayoutData/SysInfoWindow.arc`, `MySysInfoWindow.tpl`): its ring in orange round a night-blue inside, over the same shape as a shadow, as the game's own windows are built |
| Boxes that hold text (paths, lists, steppers, bindings, choices), the menu bar, list highlights, slider tracks, the scroll handle | The galaxy name plate (`LayoutData/GalaxyNamePlate.arc`, `MyFileNamePlate.tpl`), with its outline piece as the shadow and, on a lit box, as an orange edge |
| Buttons (Browse, Play a Sound and the like) | The select button piece the game's pause menu and system windows use: white with a blue rim over a shadow, with the game's cyan shine while pointed at; the main action's button is orange |
| "Saved" and other short messages | The talk balloon (`LayoutData/TalkBalloonStretch.arc`), white with dark text |
| Rules under headings, between choices, under the Home portrait, scroll tracks | The dotted line from the galaxy information window (`MyDotLine.tpl`) repeated |
| Scroll arrows | The Star Bit bank's up/down arrow (`LayoutData/StarPieceBank.arc`) |
| Discs | The select button's corner piece as the game draws it |
| Menu arrow, list arrows | The Mii-select arrow |
| Luma beside the menu, the mark beside "Starship Launcher" | The Luma icons from the game's layouts |
| Mario's portrait | His face icon from the game's layouts |
| Ticks and crosses | The game's own check and cross marks |
| Slider knobs, track markers | The power star |
| Minimize / maximize / close | The game's minus, square and cross marks |
| Flat fills, dimming | The solid filler texture the game stretches for its own fades |
| Pointer | The game's pointing hand, open or gripping, each with its own shadow |
| Tick / select / back / play sounds | The game's own menu sound effects, played from its sound bank, the tick at a sixth of full volume and select and back at a third |
| Music | Any of the game's streams (see below), with its own loop point |

The only things the launcher supplies are the words, the layout, and the colours the game's
pieces are tinted with.

Because of this the launcher cannot draw anything without the game. If it has no usable game
folder when it starts, it asks for one with the operating system's own message and folder
dialogs, and opens its window only once the game's font and button piece have been read.

Screenshots show game art, so none are kept in the repository.

## Music

The Music screen lists the title theme, the Starship Mario themes, the world maps (World 1 to
World S) and every galaxy with a recorded stream: 42 tracks on the North American disc. Names
come from the game itself: `ScenarioBgmInfo` (stage → music), `MultiBgmInfo` (music → stream
file) and the galaxy names in `GalaxyName.msbt`. Sequenced music the game plays from notes is
left out. The chosen track is remembered (`launcher.music_track`); Shuffle (`music_shuffle`)
picks another when one ends.

## Building and running

```
cargo build -p sb4-launcher --release
target/release/sb4-launcher
```

If the checkout sits in a very deep folder, the Windows linker can fail with `LNK1104` because
intermediate file paths pass 260 characters. Point cargo's intermediate files somewhere short:

```
set CARGO_BUILD_BUILD_DIR=C:\b\sb4
```

On a first run from a development checkout the launcher starts with `<checkout>/extracted` as
the game folder when it holds a valid game.

Play saves the settings and starts `sb4-game --settings <path to settings.toml>`. The game
program is looked for beside the launcher, then in a development checkout at
`game/target/<profile>/`. If it is not there, the launcher says so and still saves.

## Command line

```
--settings <file>              use this settings file instead of the default one
--silent                       do not open an audio device
--list-assets <folder> [text]  list what the launcher finds in an extracted game folder; with
                               [text], also list pictures, sound effects and waves matching it,
                               and the windows and pictures of matching layout archives
--dump-assets <folder> <text> <out>
                               write matching pictures (PNG) and sounds (WAV) to <out>
--screenshot <file.png>        save a picture of the window, then quit
--page <name>                  open on home, files, music, settings, or a settings page:
                               display, graphics, audio, controls
--play  --open-list <name>  --size <w>x<h>  --pointer <x>,<y>  --pointer-held
                               set up the window for a scripted screenshot
```

A scripted run (`--screenshot`) never opens dialogs: without a usable game folder it prints
what is missing and exits.

## Choosing different game assets

The automatic choices can be replaced in `launcher-theme.toml`, next to `settings.toml`, using
the references `--list-assets` prints:

```toml
body_font = "LocalizeData/UsEnglish/LayoutData/Font.arc:MessageFont26.brfnt"
logo = "LayoutData/TitleLogo.arc:timg/MyTitleLogo.tpl#0"       # one picture instead of the layout
backdrop = ["ObjectData/GalaxySky.arc:GalaxySky.bdl#0"]        # tiled layers, back to front
music = "AudioRes/Stream/SMG2_mario_ship01_strm.ast"           # used when no track is chosen

[sounds]
hover = "SE_SY_CURSOR_1"       # a sound effect, by the game's own name for it
select = "SE_SY_DECIDE_1"
back = "SE_SY_CANCEL_1"
play = "SE_SY_TITLE_BUTTON_A"
```

## Code map

| Path | What it does |
|---|---|
| `src/formats/` | Readers for the game's formats: Yaz0, RARC and U8 archives, GX textures, TPL, BTI and model textures, BRFNT fonts, BRLYT layouts, BCSV tables, MSBT text, AST music streams, wave tables and ADPCM, the sound bank and its sound-effect sequences |
| `src/gamefiles.rs` | Finds and checks the disc image, key file and extracted folder |
| `src/assets.rs` | Chooses the look, world skies, sounds and music from the game files; listing and dumping |
| `src/jukebox.rs` | Names the game's music streams from its own tables and text |
| `src/ui/theme.rs` | Draws text, frames, fills, pictures, skies, logo and pointer from the game's pieces |
| `src/ui/widgets.rs` | The menu and the controls, assembled from those |
| `src/ui/mod.rs` | Colours, sounds and keyboard / gamepad navigation shared by every screen |
| `src/pages.rs` | The layout and the four screens |
| `src/state.rs` | What the screens edit: settings, focus, sky rotation, auto-save |
| `src/app.rs` | Start-up, the borderless window and its title strip, music jobs, overlays |
| `src/audio.rs` | Output mixing: crossfaded looping music and one-shot sound effects |
| `src/capture.rs`, `src/monitors.rs` | Key, mouse and gamepad capture and menu moves; real monitor modes |
| `src/click_tests.rs` | Drives the interface with synthetic clicks and keys and checks the settings |

Tests need game-shaped data, so they build a small folder of flat-colour test patterns in the
game's formats (`formats/encode.rs`, compiled for tests only). None of it is in the launcher.

Sound effects are played the way the game builds them: a few notes of a sampled instrument,
with the notes, instrument, samples and release time read from the sound bank. Only the
commands those short sequences use are understood; a sound that uses anything else is refused
rather than guessed at (`--list-assets <folder> SE_SY_` shows which are playable).
