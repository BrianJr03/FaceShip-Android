//! `sb4`: command-line front end for the recompilation tools.

use sb4_disc::{
    BootInfo, DiscHeader, Fst, PartitionInfo, PartitionKind, PartitionReader,
    load_key_file, open_image, read_partition_table,
};
use sb4_dol::Dol;
use sb4_ppc::{Ins, Op};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

mod desktop;
mod sdl;

type AnyResult<T> = Result<T, Box<dyn Error>>;

/// The one game these tools build for: its six-character disc ID.
const GAME_ID: &str = "SB4E01";

const USAGE: &str = "\
sb4 — recompilation tools

USAGE:
  sb4 info <disc-image> [--common-key <file>]     Show disc header and partitions
  sb4 extract <disc-image> [--common-key <file>] [--out <dir>]
                                                  Decrypt and extract the game partition (the key
                                                  is not needed for WIA and RVZ images)
  sb4 dol <main.dol | extracted-dir>              Show executable sections
  sb4 disasm <main.dol | extracted-dir> <address> [count]
                                                  Disassemble from an address (hex)
  sb4 analyze <main.dol | extracted-dir>          Decode all code and report statistics
  sb4 functions <main.dol | extracted-dir> [--list indirect]
                                                  Discover functions and switch tables
  sb4 grep <main.dol | extracted-dir> <text> [limit]
                                                  List instructions whose disassembly contains <text>
  sb4 recompile <main.dol | extracted-dir> [--out <dir>] [--parts <n>] [--config <file>]
                                                  Generate Rust for every function (default out: game/code)
  sb4 build [extracted-dir] [--model <name>] [--no-hd] [--no-kits] [--no-desktop]
                                                  Build everything, from the checkout: recompile the
                                                  game, make the HD texture pack, fetch the upscaler
                                                  kits the game uses (Windows: hd/kits, checked
                                                  against their pins), build the launcher and the
                                                  game, each with its icon from the game's files
                                                  (default folder: extracted), and put SDL's SDL3.dll
                                                  beside the game (Windows). On Linux the icons are
                                                  PNG files beside the programs, the game uses the
                                                  system's SDL 3, and the launcher is put in the
                                                  desktop's app menu (not with --no-desktop)
  sb4 hd-pack [extracted-dir] [--model <name>] [--limit <n>]
                                                  Make or update the HD texture pack (hd/pack) alone:
                                                  every texture upscaled 4x per side on the GPU
  sb4 sdl                                         Put SDL3.dll beside the game alone (Windows): the
                                                  official SDL release, downloaded once into sdl/,
                                                  for PlayStation and Switch pads' motion, touchpad
                                                  and vibration

Disc images may be ISO, WBFS, CISO, WIA or RVZ. The common key file holds the 16-byte Wii
common key (raw bytes or 32 hex digits). It is not included with these tools; WIA and RVZ
images keep the game's data decrypted and need none. Alternatively, extract the disc with Dolphin and point the dol,
disasm and analyze commands at that folder.";

struct Args {
    positional: Vec<String>,
    flags: HashMap<String, String>,
}

/// Flags that take no value.
const SWITCHES: &[&str] = &["no-hd", "no-kits", "no-desktop"];

fn parse_args(raw: &[String]) -> AnyResult<Args> {
    let mut args = Args { positional: Vec::new(), flags: HashMap::new() };
    let mut it = raw.iter();
    while let Some(a) = it.next() {
        if let Some(name) = a.strip_prefix("--") {
            if SWITCHES.contains(&name) {
                args.flags.insert(name.to_string(), String::new());
                continue;
            }
            let value = it.next().ok_or_else(|| format!("--{name} needs a value"))?;
            args.flags.insert(name.to_string(), value.clone());
        } else {
            args.positional.push(a.clone());
        }
    }
    Ok(args)
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    match run(&raw) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(raw: &[String]) -> AnyResult<()> {
    let Some(command) = raw.first() else {
        println!("{USAGE}");
        return Ok(());
    };
    let args = parse_args(&raw[1..])?;
    let pos = |i: usize, what: &str| -> AnyResult<&str> {
        args.positional.get(i).map(String::as_str).ok_or_else(|| format!("missing {what}\n\n{USAGE}").into())
    };
    match command.as_str() {
        "info" => info(Path::new(pos(0, "disc image")?), args.flags.get("common-key").map(Path::new)),
        "extract" => {
            let key = args.flags.get("common-key").map(Path::new);
            let out = args.flags.get("out").map(String::as_str).unwrap_or("extracted");
            extract(Path::new(pos(0, "disc image")?), key, Path::new(out))
        }
        "dol" => dol_info(&load_dol(Path::new(pos(0, "main.dol path")?))?),
        "disasm" => {
            let dol = load_dol(Path::new(pos(0, "main.dol path")?))?;
            let addr = parse_hex(pos(1, "address")?)?;
            let count = args.positional.get(2).map(|s| s.parse::<u32>()).transpose()?.unwrap_or(32);
            disasm(&dol, addr, count)
        }
        "analyze" => analyze(&load_dol(Path::new(pos(0, "main.dol path")?))?),
        "grep" => {
            let dol = load_dol(Path::new(pos(0, "main.dol path")?))?;
            let limit = args.positional.get(2).map(|s| s.parse::<usize>()).transpose()?.unwrap_or(40);
            grep(&dol, pos(1, "text to search for")?, limit)
        }
        "recompile" => {
            check_game_folder(Path::new(pos(0, "main.dol path")?))?;
            let dol = load_dol(Path::new(pos(0, "main.dol path")?))?;
            let out = args.flags.get("out").map(String::as_str).unwrap_or("game/code");
            let parts = args.flags.get("parts").map(|s| s.parse::<usize>()).transpose()?.unwrap_or(96);
            let config = args.flags.get("config").map(String::as_str).unwrap_or("game/sb4.cfg");
            recompile(&dol, Path::new(out), parts, Path::new(config))
        }
        "functions" if args.flags.contains_key("from") => {
            let dol = load_dol(Path::new(pos(0, "main.dol path")?))?;
            let from = parse_hex(&args.flags["from"])?;
            let to = args.flags.get("to").map(|s| parse_hex(s)).transpose()?.unwrap_or(from + 0x400);
            functions_in(&dol, from, to)
        }
        "functions" => functions(&load_dol(Path::new(pos(0, "main.dol path")?))?, args.flags.get("list").is_some_and(|v| v == "indirect")),
        "build" | "hd-pack" => {
            let no_hd = args.flags.contains_key("no-hd");
            let no_kits = args.flags.contains_key("no-kits");
            let no_desktop = args.flags.contains_key("no-desktop");
            let root = checkout_root()?;
            let game = root.join(args.positional.first().map(String::as_str).unwrap_or("extracted"));
            let model = args.flags.get("model").map(String::as_str);
            check_game_folder(&game)?;
            if command == "hd-pack" {
                hd_pack(&root, &game, model, args.flags.get("limit").map(String::as_str))
            } else {
                build(&root, &game, model, no_hd, no_kits, no_desktop)
            }
        }
        "sdl" => {
            if !cfg!(windows) {
                return Err("SDL3.dll is for the Windows game; on Linux the game uses the system's SDL 3 (libSDL3.so.0): install it with your system's packages".into());
            }
            let root = checkout_root()?;
            Ok(sdl::place(&root.join("sdl"), &sdl_dirs(&root))?)
        }
        "help" | "--help" | "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("unknown command `{other}`\n\n{USAGE}").into()),
    }
}

/// The checkout these tools belong to: the working folder when it is one, else the one this
/// program was built in (`<checkout>/target/<profile>/sb4`).
fn checkout_root() -> AnyResult<PathBuf> {
    let is_checkout = |dir: &Path| dir.join("game").join("Cargo.toml").is_file() && dir.join("tools").join("hd-pack").join("Cargo.toml").is_file();
    let cwd = std::env::current_dir()?;
    if is_checkout(&cwd) {
        return Ok(cwd);
    }
    let exe = std::env::current_exe()?;
    exe.ancestors()
        .find(|dir| is_checkout(dir))
        .map(Path::to_path_buf)
        .ok_or_else(|| "run this from the checkout (the folder with game/ and tools/)".into())
}

/// Fails with a plain sentence when `found`, a game ID, is not the game these tools build for.
fn require_game(found: &str, what: &str) -> AnyResult<()> {
    if found == GAME_ID {
        return Ok(());
    }
    Err(format!("{what} is the game {found}, but Starship is made for {GAME_ID} only; use a copy of {GAME_ID}").into())
}

/// Checks the game's ID in `sys/boot.bin` of an extracted folder (or beside a `main.dol` given
/// by itself), when that file is there: another region's folder would fail only after a long
/// analysis, with an error that does not say why.
fn check_game_folder(path: &Path) -> AnyResult<()> {
    // Wherever it is beside the folder or file given: the folder with `sys` in it, a Dolphin
    // extraction's, the `files` folder itself, or the one that holds `main.dol`.
    let beside = path.parent().unwrap_or(path);
    let places = [path.join("sys"), path.join("DATA").join("sys"), beside.join("sys"), path.to_path_buf(), beside.to_path_buf()];
    let is_files = path.file_name().is_some_and(|name| name.eq_ignore_ascii_case("files"));
    let places = places.iter().enumerate().filter(|(i, _)| match i {
        2 => is_files,
        4 => !path.is_dir(),
        _ => true,
    });
    let Some(boot) = places.map(|(_, dir)| dir.join("boot.bin")).find(|boot| boot.is_file()) else { return Ok(()) };
    let mut id = [0u8; 6];
    let read = std::fs::File::open(boot).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut id));
    if read.is_ok() {
        require_game(&String::from_utf8_lossy(&id), &format!("{}", path.display()))?;
    }
    Ok(())
}

/// Runs a program, failing with `what` if it does not succeed.
fn run_step(what: &str, dir: &Path, program: &str, args: &[&std::ffi::OsStr]) -> AnyResult<()> {
    let mut command = std::process::Command::new(program);
    command.args(args).current_dir(dir);
    if program == "cargo" && long_checkout(dir) && std::env::var_os("CARGO_BUILD_BUILD_DIR").is_none() {
        // Cargo's own files for a crate sit about 120 characters below the build folder, and
        // the linker cannot open paths past Windows' 260: from a deep checkout they go to a short
        // folder of each workspace's own, under Cargo's home. The programs stay in `target`.
        command.env("CARGO_BUILD_BUILD_DIR", "{cargo-cache-home}/build/{workspace-path-hash}");
    }
    let status = command.status().map_err(|e| format!("{what}: could not start {program}: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("{what} failed ({status})").into()) }
}

/// A checkout deep enough that Cargo's files in its `target` folder (and in
/// `tools/hd-pack/target`) would pass Windows' 260-character path limit.
fn long_checkout(dir: &Path) -> bool {
    cfg!(windows) && std::path::absolute(dir).map_or(dir.as_os_str().len(), |p| p.as_os_str().len()) > 110
}

/// `sb4 hd-pack`: builds the pack builder, then the pack. The builder skips the work when the
/// pack is up to date and resumes where an earlier run stopped.
fn hd_pack(root: &Path, game: &Path, model: Option<&str>, limit: Option<&str>) -> AnyResult<()> {
    let manifest = root.join("tools").join("hd-pack").join("Cargo.toml");
    let (pack, models) = (root.join("hd").join("pack"), root.join("hd").join("models"));
    use std::ffi::OsStr;
    let mut args: Vec<&OsStr> = ["run", "--release", "--quiet", "--manifest-path"].into_iter().map(OsStr::new).collect();
    args.extend([manifest.as_os_str(), OsStr::new("--"), OsStr::new("build"), game.as_os_str()]);
    args.extend([OsStr::new("--pack"), pack.as_os_str(), OsStr::new("--models"), models.as_os_str()]);
    if let Some(model) = model {
        args.extend([OsStr::new("--model"), OsStr::new(model)]);
    }
    if let Some(limit) = limit {
        args.extend([OsStr::new("--limit"), OsStr::new(limit)]);
    }
    run_step("the HD texture pack", root, "cargo", &args)
}

/// What `sb4 build` says of the HD texture pack when it could not be made.
const HD_NOT_MADE: &str = "the one from before, if there is one, stays in use; run `sb4 hd-pack` to try again";

/// The note printed where the pack step failed and the build goes on.
fn hd_note(error: &dyn Error) -> String {
    format!("note: {error}; {HD_NOT_MADE}")
}

/// `sb4 build`: everything, in order, from the player's extracted game files.
fn build(root: &Path, game: &Path, model: Option<&str>, no_hd: bool, no_kits: bool, no_desktop: bool) -> AnyResult<()> {
    let started = std::time::Instant::now();
    // The upscaler kits are Windows programs: on Linux the game is built without them.
    let kits = !no_kits && cfg!(windows);
    let steps = 5 + usize::from(!no_hd) + usize::from(kits);
    let mut step = 0;
    let mut heading = |what: &str| {
        step += 1;
        println!("\n==> [{step}/{steps}] {what}");
    };
    let os = |s: &'static str| -> &std::ffi::OsStr { s.as_ref() };

    heading("Recompiling the game's code (game/code)");
    recompile(&load_dol(game)?, &root.join("game").join("code"), 96, &root.join("game").join("sb4.cfg"))?;

    // The pack is optional: when it cannot be made, the launcher and the game are built all the same.
    let mut hd_failed = false;
    if !no_hd {
        heading("HD texture pack (hd/pack)");
        if let Err(e) = hd_pack(root, game, model, None) {
            println!("{}", hd_note(&*e));
            hd_failed = true;
        }
    }

    // The upscaler kits are their makers' programs, fetched here and never kept in the
    // repository; each is optional, so the game is built without one that cannot be fetched.
    if kits {
        heading("Upscaler kits (hd/kits)");
        let manifest = root.join("tools").join("hd-pack").join("Cargo.toml");
        let kits = root.join("hd").join("kits");
        let args = [os("run"), os("--release"), os("--quiet"), os("--manifest-path"), manifest.as_os_str(), os("--"), os("kits"), os("--dir"), kits.as_os_str()];
        if let Err(e) = run_step("fetching the upscaler kits", root, "cargo", &args) {
            println!("note: {e}; the game is built without the kits it could not fetch");
        }
    }

    // The launcher comes before the game: it is the program that writes both icons, and each
    // program takes its icon in as it is built.
    let build_launcher = || run_step("building the launcher", root, "cargo", &[os("build"), os("--release"), os("-p"), os("sb4-launcher")]);
    heading("Building the launcher (target/release)");
    build_launcher()?;

    // Each program's icon is a picture from the player's game files (its HD copy when the pack
    // is built): the ship for the launcher, the save file's icon for the game. A program whose
    // icon cannot be written is built all the same. On Windows each goes into its program file;
    // on Linux it is a picture beside the program, which the game's window and the desktop's
    // entries show.
    let release = root.join("target").join("release");
    let game_release = root.join("game").join("target").join("release");
    let (game_icon, launcher_icon) = match cfg!(windows) {
        true => (root.join("game").join("app").join("icon.ico"), root.join("launcher").join("icon.ico")),
        false => (game_release.join("sb4-game.png"), release.join("sb4-launcher.png")),
    };
    heading(&format!(
        "The programs' icons ({}, {})",
        game_icon.strip_prefix(root).unwrap_or(&game_icon).display(),
        launcher_icon.strip_prefix(root).unwrap_or(&launcher_icon).display()
    ));
    let write_icon = |flag: &'static str, icon: &Path, program: &str| -> bool {
        let args = [os("run"), os("--release"), os("--quiet"), os("-p"), os("sb4-launcher"), os("--"), os(flag), game.as_os_str(), icon.as_os_str()];
        match run_step("writing the icon", root, "cargo", &args) {
            Ok(()) => true,
            Err(e) => {
                let kept = if icon.is_file() { "keeps the icon it had" } else { "gets no program icon" };
                println!("note: {e}; {program} {kept}");
                false
            }
        }
    };
    // The game's first: once the launcher's own icon is there, Cargo builds the launcher again
    // before running it.
    write_icon("--write-game-icon", &game_icon, "the game");
    if write_icon("--write-icon", &launcher_icon, "the launcher") && cfg!(windows) {
        // Building again puts the icon in the launcher's program file. The launcher is built
        // already: if this fails (a launcher left open cannot be written over), the game is
        // still built, and the launcher keeps the program file it has.
        if let Err(e) = build_launcher() {
            println!("note: {e}; the launcher's program file keeps the icon it had");
        }
    }

    heading("Building the game (game/target/release)");
    run_step("building the game", &root.join("game"), "cargo", &[os("build"), os("--release")])?;

    // Optional: a game without SDL3.dll reads gamepads as it always has, so a download that
    // fails (no network, say) leaves the build done.
    if cfg!(windows) {
        heading(&format!("Gamepad motion, touchpad and vibration (SDL {} beside the game)", sdl::VERSION));
        if let Err(e) = sdl::place(&root.join("sdl"), &sdl_dirs(root)) {
            let release = root.join("game").join("target").join("release").join("SDL3.dll");
            let kept = if release.is_file() {
                "the game keeps the SDL3.dll it has"
            } else {
                "the game reads PlayStation and Switch pads without their motion, touchpad and vibration"
            };
            println!("note: {e}; {kept}");
        }
    } else {
        heading("SDL 3 and the desktop's app menu");
        linux_desktop(&release, &game_release, &launcher_icon, &game_icon, no_desktop);
    }

    println!("\nBuilt in {:.0} s. Start the launcher: target/release/sb4-launcher", started.elapsed().as_secs_f64());
    if hd_failed {
        println!("The HD texture pack is not finished: {HD_NOT_MADE}");
    }
    Ok(())
}

/// Linux: says where the game's SDL 3 is (or what to install), and puts the programs' entries
/// in the desktop's app menu.
fn linux_desktop(release: &Path, game_release: &Path, launcher_icon: &Path, game_icon: &Path, no_desktop: bool) {
    match desktop::sdl3(game_release) {
        Some(found) => println!("The game's SDL 3: {}", found.display()),
        None => println!(
            "note: SDL 3 (libSDL3.so.0, 3.2 or newer) was not found. The game needs it for its window, sound \
             and gamepads: install your system's SDL 3 (libsdl3-0 on Debian and Ubuntu, SDL3 on Fedora, \
             sdl3 on Arch), or put a libSDL3.so.0 you built beside the game"
        ),
    }
    if no_desktop {
        return;
    }
    let (launcher, game) = (release.join("sb4-launcher"), game_release.join("sb4-game"));
    let entries = [
        desktop::Entry {
            id: "sb4-launcher",
            name: "Starship Launcher",
            comment: "Settings, game files and Play",
            program: &launcher,
            icon: launcher_icon,
            listed: true,
        },
        desktop::Entry { id: "sb4-game", name: "Starship", comment: "The game, started from the launcher", program: &game, icon: game_icon, listed: false },
    ];
    match desktop::install(&entries) {
        Ok(files) => {
            for file in files {
                println!("wrote {}", file.display());
            }
            println!("The launcher is in your desktop's app menu as Starship Launcher.");
        }
        Err(e) => println!("note: {e}; start the launcher from target/release/sb4-launcher"),
    }
}

/// Where the game's program is built: `SDL3.dll` goes beside it in each (the debug folder only
/// when there is one).
fn sdl_dirs(root: &Path) -> Vec<PathBuf> {
    let target = root.join("game").join("target");
    let mut dirs = vec![target.join("release")];
    if target.join("debug").is_dir() {
        dirs.push(target.join("debug"));
    }
    dirs
}

fn parse_hex(s: &str) -> AnyResult<u32> {
    let digits = s.trim_start_matches("0x").trim_start_matches("0X");
    Ok(u32::from_str_radix(digits, 16).map_err(|_| format!("`{s}` is not a hex address"))?)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn info(image_path: &Path, key_path: Option<&Path>) -> AnyResult<()> {
    let mut image = open_image(image_path)?;
    let header = DiscHeader::read(image.as_mut())?;
    println!("Container:   {}", image.kind());
    println!("Game ID:     {}", header.game_id);
    println!("Title:       {}", header.title);
    println!("Disc / rev:  {} / {}", header.disc_number, header.revision);
    println!(
        "Encryption:  {}",
        if header.encryption_disabled {
            "disabled (plain image)"
        } else if image.keeps_decrypted() {
            "kept decrypted by the image (no key needed)"
        } else {
            "encrypted (common key needed)"
        }
    );
    println!();
    println!("Partitions:");
    let entries = read_partition_table(image.as_mut())?;
    let mut data = None;
    for entry in &entries {
        let p = PartitionInfo::read(image.as_mut(), *entry)?;
        println!(
            "  {:<8} at {:#011x}  title {}  key index {}  data at {:#011x}, {:.1} MiB",
            format!("{:?}", p.kind),
            p.offset,
            hex(&p.title_id),
            p.common_key_index,
            p.data_offset,
            p.data_size as f64 / (1 << 20) as f64
        );
        if p.kind == PartitionKind::Data {
            data = Some(p);
        }
    }
    let Some(data) = data else {
        return Err("no game data partition found".into());
    };
    if key_path.is_none() && !header.encryption_disabled && !image.keeps_decrypted() {
        println!("\nPass --common-key <file> to also read the file system.");
        return Ok(());
    }
    let key = key_path.map(load_key_file).transpose()?;
    let mut part = PartitionReader::open(image.as_mut(), &header, &data, key.as_ref())?;
    let boot = BootInfo::read(&mut part)?;
    let fst = Fst::read(&mut part, &boot)?;
    let total: u64 = fst.files.iter().map(|f| f.size as u64).sum();
    println!();
    println!("Key OK: game partition decrypts.");
    println!("main.dol at {:#x}, FST at {:#x} ({} bytes)", boot.dol_offset, boot.fst_offset, boot.fst_size);
    println!(
        "{} files in {} folders, {:.1} MiB",
        fst.files.len(),
        fst.dirs.len(),
        total as f64 / (1 << 20) as f64
    );
    Ok(())
}

fn extract(image_path: &Path, key_path: Option<&Path>, out: &Path) -> AnyResult<()> {
    let mut image = open_image(image_path)?;
    let header = DiscHeader::read(image.as_mut())?;
    require_game(&header.game_id, &format!("{}", image_path.display()))?;
    if key_path.is_none() && !header.encryption_disabled && !image.keeps_decrypted() {
        return Err(format!("this {} image is encrypted: extract needs --common-key <file>", image.kind()).into());
    }
    let key = key_path.map(load_key_file).transpose()?;
    drop(image);
    println!("Extracting {} ({}) to {}", header.game_id, header.title, out.display());
    let summary = sb4_disc::extract_image(image_path, key.as_ref(), out, |done, total, path| {
        if done % 200 == 0 {
            println!("  [{done}/{total}] {path}");
        }
        Ok(())
    })?;
    println!(
        "Done: {} files, {:.1} MiB. Executable: {}",
        summary.files,
        summary.bytes as f64 / (1 << 20) as f64,
        out.join("sys").join("main.dol").display()
    );
    Ok(())
}

/// Accepts a path to `main.dol`, or an extracted-disc folder containing `sys/main.dol`.
fn load_dol(path: &Path) -> AnyResult<Dol> {
    let file: PathBuf = if path.is_dir() {
        ["sys/main.dol", "DATA/sys/main.dol", "main.dol"]
            .iter()
            .map(|rel| path.join(rel))
            .find(|p| p.is_file())
            .ok_or_else(|| format!("no sys/main.dol under {}", path.display()))?
    } else {
        path.to_path_buf()
    };
    let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(Dol::parse(bytes)?)
}

fn dol_info(dol: &Dol) -> AnyResult<()> {
    println!("Entry point: {:#010x}", dol.entry);
    println!("BSS:         {:#010x}..{:#010x} ({} bytes)", dol.bss_address, dol.bss_address + dol.bss_size, dol.bss_size);
    println!();
    println!("{:<8} {:>12} {:>12} {:>10}", "section", "address", "end", "size");
    for s in &dol.sections {
        println!("{:<8} {:>#12x} {:>#12x} {:>10}", s.name(), s.address, s.end(), s.size);
    }
    let code: u32 = dol.text_sections().map(|s| s.size).sum();
    println!("\nCode: {} bytes ({} instructions)", code, code / 4);
    Ok(())
}

fn disasm(dol: &Dol, start: u32, count: u32) -> AnyResult<()> {
    for i in 0..count {
        let addr = start.wrapping_add(i * 4);
        let Some(code) = dol.read_u32(addr) else {
            return Err(format!("{addr:#010x} is not inside the executable").into());
        };
        println!("{addr:08x}  {code:08x}  {}", Ins::new(code, addr));
    }
    Ok(())
}

fn analyze(dol: &Dol) -> AnyResult<()> {
    let mut histogram: BTreeMap<Op, u64> = BTreeMap::new();
    let mut call_targets: BTreeSet<u32> = BTreeSet::new();
    let mut bad_calls = 0u64;
    let mut illegal: Vec<(u32, u32)> = Vec::new();
    let (mut total, mut zero, mut returns, mut indirect_jumps, mut indirect_calls, mut paired) =
        (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);

    println!("{:<8} {:>12} {:>10} {:>10} {:>10}", "section", "address", "words", "zero", "undecoded");
    for section in dol.text_sections() {
        let (mut s_zero, mut s_illegal) = (0u64, 0u64);
        for (addr, code) in dol.words(section) {
            total += 1;
            if code == 0 {
                s_zero += 1;
                continue;
            }
            let ins = Ins::new(code, addr);
            *histogram.entry(ins.op).or_default() += 1;
            match ins.op {
                Op::Illegal => {
                    s_illegal += 1;
                    illegal.push((addr, code));
                }
                Op::B if ins.lk() => {
                    let target = ins.branch_target().unwrap();
                    if dol.is_code(target) {
                        call_targets.insert(target);
                    } else {
                        bad_calls += 1;
                    }
                }
                Op::Bclr if ins.is_blr() => returns += 1,
                Op::Bcctr if ins.lk() => indirect_calls += 1,
                Op::Bcctr => indirect_jumps += 1,
                _ => {}
            }
            if ins.op.is_paired_single() {
                paired += 1;
            }
        }
        zero += s_zero;
        println!(
            "{:<8} {:>#12x} {:>10} {:>10} {:>10}",
            section.name(),
            section.address,
            section.size / 4,
            s_zero,
            s_illegal
        );
    }

    // Code addresses stored in data: vtables, function-pointer tables, jump tables.
    let mut data_pointers: BTreeSet<u32> = BTreeSet::new();
    for section in dol.data_sections() {
        for (_, word) in dol.words(section) {
            if dol.is_code(word) {
                data_pointers.insert(word);
            }
        }
    }
    let pointer_only = data_pointers.difference(&call_targets).count();

    println!();
    println!("Instructions:            {total}");
    println!("  zero padding:          {zero}");
    println!("  undecoded (non-zero):  {}", illegal.len());
    println!("  paired-single:         {paired}");
    println!("Direct call targets:     {}", call_targets.len());
    println!("  calls leaving code:    {bad_calls}");
    println!("Returns (blr):           {returns}");
    println!("Indirect calls (bctrl):  {indirect_calls}");
    println!("Indirect jumps (bctr):   {indirect_jumps}");
    println!("Code pointers in data:   {} ({} not also direct call targets)", data_pointers.len(), pointer_only);
    println!("Entry point:             {:#010x}", dol.entry);

    if !illegal.is_empty() {
        println!("\nFirst undecoded words:");
        for (addr, code) in illegal.iter().take(12) {
            println!("  {addr:08x}  {code:08x}");
        }
    }

    let mut top: Vec<_> = histogram.into_iter().filter(|(op, _)| *op != Op::Illegal).collect();
    top.sort_by(|a, b| b.1.cmp(&a.1));
    println!("\nDistinct instructions used: {} of {}", top.len(), Op::ALL.len() - 1);
    println!("Most common:");
    for (op, n) in top.iter().take(20) {
        println!("  {:<10} {n}", op.mnemonic());
    }
    Ok(())
}

/// Lists the functions whose entry lies in `[from, to)`, with how they were found and their size.
fn functions_in(dol: &Dol, from: u32, to: u32) -> AnyResult<()> {
    let analysis = sb4_recomp::Analysis::run(dol);
    for f in analysis.functions.iter().filter(|f| f.entry >= from && f.entry < to) {
        let end = f.blocks.iter().map(|b| b.end).max().unwrap_or(f.entry);
        println!("{:08x}  {:<8} {:>5} instructions, {:>3} blocks, ends {:08x}", f.entry, format!("{:?}", f.kind), f.instruction_count(), f.blocks.len(), end);
    }
    Ok(())
}

fn functions(dol: &Dol, list_indirect: bool) -> AnyResult<()> {
    let started = std::time::Instant::now();
    let analysis = sb4_recomp::Analysis::run(dol);
    let s = &analysis.stats;
    println!("Functions:               {}", analysis.functions.len());
    println!("  from calls:            {}", s.call_entries);
    println!("  after another function:{}", s.gap_entries);
    println!("  from pointers only:    {}", s.pointer_entries);
    println!("Blocks:                  {}", s.blocks);
    println!("Instructions reached:    {}", s.covered_instructions);
    println!("Instructions emitted:    {} (shared tails repeat)", s.emitted_instructions);
    println!("Largest function:        {:#010x} ({} instructions)", s.largest_function.0, s.largest_function.1);
    println!("Switch tables recovered: {} ({} case targets)", s.jump_tables, s.jump_table_targets);
    println!("Indirect jumps (bctr):   {} left as indirect tail calls", s.indirect_jumps.len());
    println!("Analysis time:           {:.2}s", started.elapsed().as_secs_f64());
    if list_indirect {
        for addr in &s.indirect_jumps {
            println!("  {addr:08x}");
        }
    }
    Ok(())
}

fn recompile(dol: &Dol, out: &Path, parts: usize, config_path: &Path) -> AnyResult<()> {
    let started = std::time::Instant::now();
    let config = if config_path.is_file() {
        let text = std::fs::read_to_string(config_path)?;
        sb4_recomp::Config::parse(&text).map_err(|e| format!("{}: {e}", config_path.display()))?
    } else {
        println!("note: no config at {}; generating a plain translation", config_path.display());
        sb4_recomp::Config::default()
    };
    let entries: Vec<u32> = config.entries.iter().copied().collect();
    let analysis = sb4_recomp::Analysis::run_with(dol, &entries);
    for addr in config.hooks.keys().chain(&config.noreturn) {
        if !analysis.entries.contains_key(addr) {
            return Err(format!("{}: {addr:#010x} is not a function entry", config_path.display()).into());
        }
    }
    let options = sb4_recomp::Options { parts, config, ..Default::default() };
    let stats = sb4_recomp::generate(&analysis, dol.entry, out, &options)?;
    println!("Functions:      {}", stats.functions);
    println!("Instructions:   {}", stats.instructions);
    println!("Code crates:    {} (+ table crate) in {}", stats.parts, out.display());
    println!("Rust source:    {:.1} MiB", stats.source_bytes as f64 / (1 << 20) as f64);
    println!("Files written:  {} ({} unchanged)", stats.files_written, stats.files_unchanged);
    println!("Unknown direct targets: {}", stats.unknown_targets);
    println!("Hooked functions: {}", stats.hooked);
    if stats.unimplemented.is_empty() {
        println!("Unimplemented instructions: none");
    } else {
        println!("Unimplemented instructions (trap at run time):");
        for (why, n) in &stats.unimplemented {
            println!("  {n:>6}  {why}");
        }
    }
    println!("Time:           {:.2}s", started.elapsed().as_secs_f64());
    Ok(())
}

fn grep(dol: &Dol, needle: &str, limit: usize) -> AnyResult<()> {
    let mut shown = 0;
    let mut total = 0;
    for section in dol.text_sections() {
        for (addr, code) in dol.words(section) {
            if code == 0 {
                continue;
            }
            let text = Ins::new(code, addr).to_string();
            if text.contains(needle) {
                total += 1;
                if shown < limit {
                    println!("{addr:08x}  {text}");
                    shown += 1;
                }
            }
        }
    }
    println!("{total} matches");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_games_folder_is_refused_at_once() {
        let dir = std::env::temp_dir().join(format!("sb4-game-id-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sys")).unwrap();
        assert!(check_game_folder(&dir).is_ok(), "no boot.bin: nothing to check");
        std::fs::write(dir.join("sys").join("boot.bin"), b"SB4E01 more").unwrap();
        assert!(check_game_folder(&dir).is_ok());
        std::fs::write(dir.join("sys").join("boot.bin"), b"SB4P01 more").unwrap();
        let said = check_game_folder(&dir).unwrap_err().to_string();
        assert!(said.contains("SB4P01") && said.contains("SB4E01"), "{said}");
        assert!(check_game_folder(&dir.join("sys").join("main.dol")).is_err(), "a main.dol given by itself");
        std::fs::create_dir_all(dir.join("files")).unwrap();
        assert!(check_game_folder(&dir.join("files")).is_err(), "the files folder");
        assert!(check_game_folder(&dir.join("sys")).is_err(), "the folder main.dol is in");
        assert!(require_game("SB4E01", "x").is_ok() && require_game("RMGE01", "this disc").unwrap_err().to_string().contains("RMGE01"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_pack_step_says_how_to_try_again() {
        let note = hd_note(&*Box::<dyn Error>::from("the HD texture pack failed (exit code: 1)"));
        assert!(note.starts_with("note: the HD texture pack failed") && note.contains("`sb4 hd-pack`"), "{note}");
    }

    #[test]
    fn switches_take_no_value() {
        let raw: Vec<String> = ["extracted", "--no-hd", "--model", "hdcube3"].iter().map(|s| s.to_string()).collect();
        let args = parse_args(&raw).unwrap();
        assert_eq!(args.positional, ["extracted"]);
        assert!(args.flags.contains_key("no-hd"));
        assert_eq!(args.flags["model"], "hdcube3");
        assert!(parse_args(&["--no-hd".to_string()]).is_ok(), "last on the line");
        assert!(parse_args(&["--model".to_string()]).is_err(), "a flag with no value");
    }
}
