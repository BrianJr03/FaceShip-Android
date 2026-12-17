//! `sb4 setup`: from a copy of the game to a launcher ready to play, in one program.
//!
//! Built with a release's source inside it (`SB4_SETUP_SOURCE` when it is compiled: see
//! `build.rs`), `sb4` is that release's setup program, and started with nothing (a double-click)
//! it runs this. Every question comes first, so that nobody has to wait by it: where Faceship goes,
//! which copy of the game (a disc image or an extracted folder of any of the four versions, found by
//! itself beside the program or in the usual folders, and chosen where there are several), the Wii's common key for an encrypted image (checked against the
//! disc), what building needs that is missing (Rust; on Windows Microsoft's C++ build tools; on
//! Linux and macOS the system's packages), the optional parts and the shortcuts. Then it works on
//! its own: it installs what was agreed to, unpacks the source, puts the game's files in
//! `extracted/` (a second version's in `extracted-<game ID>/`), builds everything as `sb4 build` does, adds shortcuts and starts the launcher.
//! Run again, or a newer one, it updates the same folder and keeps the game's files, the choices
//! and the HD pack. In a checkout, `sb4 setup` does the same with the checkout's own source.
//!
//! The setup programs of a release are built with the `gui` feature: then the questions are asked
//! in a small window (`gui.rs`), which runs this, with the answers as options and `--yes` for the
//! installs agreed to there, and shows how far it has got.

use crate::build::{OLDEST_RUST, RustVersion, command, oldest_rust_text};
use crate::{AnyResult, Args, build, build_options, checkout_root, is_checkout, require_game};
use sb4_disc::{DiscHeader, PartitionInfo, PartitionKind, PartitionReader, load_key_file, open_image, read_partition_table};
use sb4_hd::choices::{Choices, Part};
use sb4_settings::{Region, Settings};
use std::collections::BTreeSet;
use std::io::{BufRead, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(setup_source)]
const SOURCE: Option<&[u8]> = Some(include_bytes!(concat!(env!("OUT_DIR"), "/source.zip")));
#[cfg(not(setup_source))]
const SOURCE: Option<&[u8]> = None;

/// Whether this program carries a release's source, and so is the setup program.
pub fn is_setup_program() -> bool {
    SOURCE.is_some()
}

/// The file in Faceship's folder that lists the source files setup wrote, so that the next one
/// removes those a newer release no longer has, and nothing else.
const MANIFEST: &str = ".setup-files";

/// The disc images `sb4_disc` reads, by their names' endings.
pub(crate) const IMAGE_EXTENSIONS: &[&str] = &["iso", "wbfs", "ciso", "wia", "rvz"];

/// What the extracted game takes on the drive (1.3 GB), with a margin.
pub(crate) const GAME_GB: f64 = 2.0;

/// What a first install of Rust takes (the minimal profile and the build's caches), with a margin.
pub(crate) const RUST_GB: f64 = 1.5;

/// Microsoft's licence for its C++ build tools, which installing them accepts.
#[cfg(any(windows, feature = "gui"))]
pub(crate) const MICROSOFT_LICENCE: &str = "https://visualstudio.microsoft.com/license-terms/";

/// Where text is wrapped.
const WIDTH: usize = 96;

/// Files a file manager leaves in folders, which do not make a folder kept.
const LITTER: &[&str] = &[".DS_Store", "Thumbs.db", "desktop.ini"];

/// What setup's window keeps of what setup printed, in Faceship's folder.
pub(crate) const LOG: &str = "setup-log.txt";

/// What setup puts in its folder before it unpacks anything (the log, the C toolchain and SDL 3 it
/// downloaded, cargo's settings pointing at them), which do not make a folder one with other things
/// in it: a run that stopped after them is run again in the same folder.
const LEFT_BY_SETUP: &[&str] = &[LOG, "toolchain", "sdl", ".cargo"];

/// A person typing at this program, or nobody: then every question takes its default, and
/// nothing is installed, unless the installs were agreed to beforehand (`--yes`, which the setup
/// window gives once its Install button is pressed).
struct Ask {
    can: bool,
    agreed: bool,
}

impl Ask {
    /// The answer to `question`, trimmed; `None` when nobody can answer.
    fn line(&self, question: &str) -> Option<String> {
        if !self.can {
            return None;
        }
        print!("{question} ");
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        match std::io::stdin().lock().read_line(&mut answer) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(answer.trim().to_string()),
        }
    }

    fn yes(&self, question: &str, default: bool) -> bool {
        let hint = if default { "[Y/n]" } else { "[y/N]" };
        loop {
            let Some(answer) = self.line(&format!("{question} {hint}")) else { return default };
            match answer.to_ascii_lowercase().as_str() {
                "" => return default,
                "y" | "yes" => return true,
                "n" | "no" => return false,
                _ => println!("Please answer y or n."),
            }
        }
    }

    /// A yes to install something on this PC: only from a person who answers (Enter is yes, as
    /// the question shows), never from nobody or the end of the input.
    fn install(&self, question: &str) -> bool {
        if self.agreed {
            println!("{question} Yes (agreed to beforehand).");
            return true;
        }
        loop {
            let Some(answer) = self.line(&format!("{question} [Y/n]")) else { return false };
            match answer.to_ascii_lowercase().as_str() {
                "" | "y" | "yes" => return true,
                "n" | "no" => return false,
                _ => println!("Please answer y or n."),
            }
        }
    }
}

fn say(text: &str) {
    println!("{}", build::wrap(text, WIDTH));
}

fn heading(text: &str) {
    println!("\n== {text}");
}

/// A copy of the game: an extracted folder (the one with `sys` in it), or a disc image.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Game {
    Folder(PathBuf),
    Image(PathBuf),
}

/// Something to install before building, agreed to while the questions were asked.
#[derive(Debug)]
pub(crate) enum Install {
    /// Visual Studio Build Tools with the C++ workload, through winget.
    #[cfg(windows)]
    BuildTools,
    /// The C++ tools added to the Visual Studio at this path, by its installer.
    #[cfg(windows)]
    CppIntoVisualStudio { path: String, workload: &'static str },
    /// The system's packages the game needs that nothing else gives (the Vulkan loader, and SDL 3
    /// where the system has a package of it), each with its own command, run with the password.
    #[cfg(target_os = "linux")]
    Packages { commands: Vec<(crate::linux::Want, Vec<String>)>, elevate: crate::linux::Elevate },
    /// Faceship's own C toolchain (Zig), downloaded into its folder: no administrator rights.
    #[cfg(target_os = "linux")]
    Toolchain,
    /// SDL 3 from Debian's package, unpacked beside the programs, where the system has none.
    #[cfg(target_os = "linux")]
    Sdl,
    /// Apple's command line tools: macOS installs them in a window of its own.
    #[cfg(target_os = "macos")]
    AppleTools,
    /// MoltenVK and SDL 3 from their makers' releases, where Homebrew has none.
    #[cfg(target_os = "macos")]
    MacLibs { moltenvk: bool, sdl: bool },
    /// Rust, through rustup's installer.
    Rust,
    /// A newer Rust, through the rustup already there.
    RustUpdate { rustup: PathBuf },
}

/// Everything, as the module says. `alone` is a start with no arguments (a double-click).
pub fn run(args: &Args, alone: bool) -> AnyResult<()> {
    let ask = Ask { can: build::on_a_terminal(), agreed: args.flags.contains_key("yes") };
    println!("Faceship {} setup", env!("CARGO_PKG_VERSION"));
    println!();
    say(
        "This builds Faceship on this PC from your own copy of the game: nothing of the game is downloaded, and \
         everything stays in one folder. Rust, the build's libraries and any optional parts you choose come from the \
         internet. The questions come first; then it works on its own, for about 15 minutes the first time (longer if \
         Rust or the build tools are installed first, and about 50 minutes more for the HD texture pack).",
    );
    if alone && !ask.can {
        say("Nobody can answer questions here, so every question takes its default, and nothing is installed.");
    }

    heading("Where Faceship goes");
    let (root, unpack, remember) = place(args, &ask)?;
    println!("Folder: {}", root.display());

    heading("Your game");
    let chosen = find_game(args, &ask, &root)?;
    let game = &chosen.game;
    let key = match game {
        Game::Image(image) => key_for(image, args, &ask)?,
        Game::Folder(_) => None,
    };
    let dest = folder_for(&root, chosen.region);
    say_version_change(&root, chosen.region, &dest);

    heading("What building needs");
    let installs = plan_installs(&ask)?.list;

    heading("Optional parts");
    let options = build_options(args)?;
    let had_choices = Choices::path(&root).is_file();
    let (mut choices, mut wanted, mut changed) =
        build::settle(&root, &options, ask.can, &mut std::io::stdin().lock(), &mut std::io::stdout(), &sb4_hd::choices::nvidia_card);
    if had_choices && !changed {
        // Chosen at an earlier setup: kept, unless the player wants to change them (to add the
        // HD texture pack, say).
        println!("As chosen before (kept in hd/choices.txt).");
        if ask.yes("Change which optional parts are built?", false) {
            let parts: Vec<Part> = Part::ALL.into_iter().filter(|part| build::KITS || !part.is_kit()).collect();
            for (part, on) in build::ask(&parts, &wanted, &mut std::io::stdin().lock(), &mut std::io::stdout()) {
                choices.set(part, on);
            }
            wanted = choices.wanted(&root, sb4_hd::choices::nvidia_card());
            changed = true;
        }
    } else if !changed {
        let parts: Vec<String> = Part::ALL
            .into_iter()
            .filter(|part| build::KITS || !part.is_kit())
            .map(|part| format!("{}: {}", part.title(), if wanted.get(part) { "yes" } else { "no" }))
            .collect();
        println!("Built as they come: {}.", parts.join("; "));
    }
    let shortcuts = cfg!(windows) && !args.flags.contains_key("no-shortcuts") && ask.yes("Put Faceship on the desktop and in the Start menu?", true);

    // Room for all of it, before any of it starts.
    let mut need = build::needed_gb(&root, &wanted);
    if !matches!(game, Game::Folder(dir) if dir.starts_with(&dest)) {
        need += GAME_GB;
    }
    need += installs.iter().map(Install::gb).sum::<f64>();
    if let Some(free) = build::free_space_gb(&root)
        && free < need
    {
        return Err(format!(
            "there is not enough room on the drive: {free:.1} GB free, and this needs about {need:.1} GB. Free some space, or choose a folder on another drive, and run setup again"
        )
        .into());
    }

    println!();
    say("That is all the questions. The rest works on its own.");
    std::fs::create_dir_all(&root)?;

    if !installs.is_empty() {
        heading("Installing what building needs");
        for install in &installs {
            install.run(&root)?;
        }
    }
    check_rust()?;

    if unpack {
        heading("Faceship's source");
        unpack_source(&root)?;
        if remember {
            remember_folder(&root);
        }
    }
    if changed && let Err(e) = choices.write(&root) {
        println!("note: your choices could not be kept ({e}); the build asks again");
    }

    heading("The game's files");
    let folder = put_game(&root, &chosen, key.as_ref())?;
    tell_launcher(&root, &folder);

    heading("Building");
    build::build(&root, &folder, &options)?;

    if shortcuts {
        add_shortcuts(&root);
    }
    heading("Done");
    let launcher = launcher_path(&root);
    let later = if cfg!(windows) && shortcuts {
        "the Faceship shortcut on the desktop or in the Start menu, or "
    } else if cfg!(target_os = "linux") && !args.flags.contains_key("no-desktop") {
        "Faceship Launcher in the desktop's app menu, or "
    } else {
        ""
    };
    println!("To play later, start {later}{}", launcher.display());
    say(
        "To update Faceship, run a newer setup program and choose this folder: it keeps your game's files, your choices \
         and the HD pack. To add or leave out an optional part, run this one again and change them.",
    );
    if let Some(missing) = missing_to_play(&root) {
        say(&format!("The launcher is not started: {missing}"));
    } else if launcher.exists() && !args.flags.contains_key("no-start") {
        match start_launcher(&launcher, &root) {
            Ok(()) => say("The launcher is starting: choose your controls there and press Play."),
            Err(e) => println!("note: the launcher could not be started ({e}); start it from {}", launcher.display()),
        }
    }
    Ok(())
}

/// The program that plays: the launcher, or on macOS the app the build makes (the launcher and
/// the game in one).
pub(crate) fn launcher_path(root: &Path) -> PathBuf {
    let release = root.join("target").join("release");
    let app = release.join("Faceship.app");
    if cfg!(target_os = "macos") && app.is_dir() {
        return app;
    }
    release.join(format!("sb4-launcher{}", std::env::consts::EXE_SUFFIX))
}

/// Waits for Enter where a person started this program with nothing, so that the window it opened
/// does not close before what it says is read.
pub fn pause() {
    if build::on_a_terminal() {
        print!("\nPress Enter to finish.");
        let _ = std::io::stdout().flush();
        let _ = std::io::stdin().lock().read_line(&mut String::new());
    }
}

// ---------------------------------------------------------------------------------------------
// Where Faceship goes
// ---------------------------------------------------------------------------------------------

/// The folder Faceship goes in, whether this program's source is to be unpacked there, and
/// whether the folder was chosen here (and so is remembered for the next setup).
fn place(args: &Args, ask: &Ask) -> AnyResult<(PathBuf, bool, bool)> {
    if SOURCE.is_none() {
        if args.flags.contains_key("out") {
            return Err("--out is for the setup program: a checkout is built where it is".into());
        }
        let root = checkout_root()?;
        println!("This checkout's own source is built.");
        return Ok((root, false, false));
    }
    let (chosen, remember) = match args.flags.get("out") {
        Some(dir) => (absolute(Path::new(dir)), false),
        None => {
            let suggested = suggested_folder();
            let typed = ask.line(&format!("Faceship goes in {}.\nPress Enter for that, or type (or drag in) another folder:", suggested.display()));
            match typed {
                Some(typed) if !typed.is_empty() => (absolute(Path::new(&unquote(&typed))), true),
                _ => (suggested, ask.can),
            }
        }
    };
    let (root, unpack) = resolve_folder(&chosen)?;
    if !unpack {
        println!("That is a git checkout of Faceship: its own source is built, and nothing is unpacked into it.");
        return Ok((root, false, false));
    }
    Ok((root, true, remember))
}

/// What Faceship was called until version 1.0.0: its folder and its shortcuts had this name.
const OLD_NAME: &str = "Starship";

/// Where Faceship goes unless the player says otherwise: beside this program when it is in a
/// Faceship folder already, else where the last setup put it, else where one is in the home folder
/// under its old name, else Faceship in the home folder.
pub(crate) fn suggested_folder() -> PathBuf {
    let here = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    suggested_in(here, remembered_folder(), &home())
}

/// [`suggested_folder`] with the places it looks at given: the folder of this program, the one
/// the last setup remembered, and the home folder.
fn suggested_in(here: Option<PathBuf>, remembered: Option<PathBuf>, home: &Path) -> PathBuf {
    here.filter(|dir| is_install(dir))
        .or_else(|| remembered.filter(|dir| is_install(dir)))
        .or_else(|| Some(home.join(OLD_NAME)).filter(|dir| is_install(dir)))
        .unwrap_or_else(|| home.join("Faceship"))
}

/// The folder Faceship really goes in for a chosen one, and whether the source is unpacked there
/// (not into a git checkout of Faceship, which is built as it is). A folder with other things in
/// it gets Faceship in a folder of its own (the one already there, if it is there under its old
/// name).
pub(crate) fn resolve_folder(chosen: &Path) -> Result<(PathBuf, bool), String> {
    let mut root = chosen.to_path_buf();
    if root.join(".git").exists() && is_checkout(&root) {
        return Ok((root, false));
    }
    // Litter, and the log of a setup that stopped before it unpacked anything, leave a folder
    // empty.
    let full = |dir: &Path| {
        dir.is_dir()
            && !is_install(dir)
            && std::fs::read_dir(dir).is_ok_and(|entries| entries.flatten().any(|entry| {
                let name = entry.file_name();
                !LEFT_BY_SETUP.iter().any(|left| name == *left) && !LITTER.iter().any(|litter| name == *litter)
            }))
    };
    if full(&root) {
        let old = root.join(OLD_NAME);
        root = if is_install(&old) { old } else { root.join("Faceship") };
        if full(&root) {
            return Err(format!("{} has other things in it: choose another folder", root.display()));
        }
    }
    if root.is_file() {
        return Err(format!("{} is a file, not a folder: choose a folder for Faceship", root.display()));
    }
    Ok((root, true))
}

/// A folder Faceship was put in before, by setup (even an unpacking that was stopped) or as a
/// checkout.
pub(crate) fn is_install(dir: &Path) -> bool {
    is_checkout(dir) || dir.join(MANIFEST).is_file()
}

fn home() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// The file where setup keeps the folder it put Faceship in, beside the settings.
fn remembered_file() -> Option<PathBuf> {
    let dir = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else if cfg!(target_os = "macos") {
        home().join("Library").join("Application Support")
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".config"))
    };
    Some(dir.join("sb4-recomp").join("setup-folder.txt"))
}

fn remembered_folder() -> Option<PathBuf> {
    let text = std::fs::read_to_string(remembered_file()?).ok()?;
    Some(PathBuf::from(text.trim())).filter(|p| p.is_absolute())
}

pub(crate) fn remember_folder(root: &Path) {
    if let Some(file) = remembered_file() {
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(file, root.to_string_lossy().as_bytes());
    }
}

fn absolute(path: &Path) -> PathBuf {
    let path = match path.strip_prefix("~") {
        Ok(rest) if !cfg!(windows) => home().join(rest),
        _ => path.to_path_buf(),
    };
    std::path::absolute(&path).unwrap_or(path)
}

/// A path as a terminal pastes it when a file is dragged in: in quotes (Windows, and macOS for
/// some names), with `& ` before it (PowerShell), or with its spaces and signs escaped by
/// backslashes (macOS and Linux terminals).
fn unquote(typed: &str) -> String {
    let mut text = typed.trim();
    if let Some(rest) = text.strip_prefix("& ") {
        text = rest.trim();
    }
    for quote in ['"', '\''] {
        if text.len() >= 2 && text.starts_with(quote) && text.ends_with(quote) {
            return text[1..text.len() - 1].to_string();
        }
    }
    if cfg!(windows) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            c => out.push(c),
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// The game
// ---------------------------------------------------------------------------------------------

/// A copy of the game found, with the version it is of.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Found {
    pub game: Game,
    pub region: Region,
}

impl Found {
    /// What it is, as setup says it: "SB4P01, Europe (RVZ image)".
    pub(crate) fn describe(&self) -> String {
        let kind = match &self.game {
            Game::Folder(_) => "extracted folder".to_string(),
            Game::Image(path) => {
                let ending = path.extension().map(|e| e.to_string_lossy().to_ascii_uppercase()).unwrap_or_default();
                if ending.is_empty() { "disc image".to_string() } else { format!("{ending} image") }
            }
        };
        format!("{}, {} ({kind})", self.region.game_id(), self.region.name())
    }
}

/// The version's name in full, where it is chosen among others: "Super Mario Galaxy 2, Europe (SB4P01)".
pub(crate) fn version_name(region: Region) -> String {
    format!("Super Mario Galaxy 2, {} ({})", region.name(), region.game_id())
}

/// What `path` is, as a copy of this game, and of which version: an error that says why when it is not one.
pub(crate) fn inspect(path: &Path) -> Result<Found, String> {
    if path.is_dir() {
        let dir = [path.to_path_buf(), path.join("DATA")]
            .into_iter()
            .find(|dir| dir.join("sys").join("main.dol").is_file() && dir.join("sys").join("boot.bin").is_file())
            .ok_or_else(|| format!("{} is not an extracted game folder (it has no sys/main.dol)", path.display()))?;
        let mut id = [0u8; 6];
        std::fs::File::open(dir.join("sys").join("boot.bin"))
            .and_then(|mut f| f.read_exact(&mut id))
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        let region = region_of_id(&String::from_utf8_lossy(&id), path)?;
        return Ok(Found { game: Game::Folder(dir), region });
    }
    if !path.is_file() {
        return Err(format!("{} was not found", path.display()));
    }
    if has_ending(path, &["7z"]) {
        return Err(format!("{} is a .7z archive, which is not read: unpack it first (with 7-Zip), then use the disc image or folder that comes out", path.display()));
    }
    let mut image = open_image(path).map_err(|e| format!("{} can't be read as a disc image: {e}", path.display()))?;
    let header = DiscHeader::read(image.as_mut()).map_err(|e| format!("{} can't be read as a disc image: {e}", path.display()))?;
    let region = region_of_id(&header.game_id, path)?;
    Ok(Found { game: Game::Image(path.to_path_buf()), region })
}

/// The version with this game ID, or the words that say why there is none.
fn region_of_id(id: &str, path: &Path) -> Result<Region, String> {
    require_game(id, &path.display().to_string()).map_err(|e| e.to_string())?;
    Ok(Region::from_game_id(id).expect("require_game accepts the versions known"))
}

/// Where the game's files of each version are kept in Faceship's folder: the first version in
/// `extracted`, as it always was, each of the others in `extracted-<ID>`, so that a player who
/// changes version loses no files and extracts nothing twice.
fn folder_name(region: Region, first: bool) -> String {
    if first { "extracted".to_string() } else { format!("extracted-{}", region.game_id()) }
}

/// The game's files in `root`, each version's, in the order of the versions: the folder with
/// `sys` in it (Dolphin's `DATA` below a folder counts), and the folder setup keeps it in.
pub(crate) fn games_in(root: &Path) -> Vec<(Region, PathBuf)> {
    let mut found: Vec<(Region, PathBuf)> = Vec::new();
    for region in Region::ALL {
        for name in [folder_name(region, true), folder_name(region, false)] {
            let have = root.join(&name);
            if let Ok(Found { game: Game::Folder(dir), region: of }) = inspect(&have)
                && of == region
                && dir.starts_with(&have)
                && !found.iter().any(|(r, _)| *r == region)
            {
                found.push((region, dir));
            }
        }
    }
    found
}

/// The folder the game's files of `region` go in, in `root`: the one they are in, else `extracted`
/// when no other version has taken it, else `extracted-<ID>`.
pub(crate) fn folder_for(root: &Path, region: Region) -> PathBuf {
    let have = games_in(root);
    if let Some((_, dir)) = have.iter().find(|(r, _)| *r == region) {
        return top_of(root, dir);
    }
    let taken = have.iter().any(|(_, dir)| top_of(root, dir) == root.join("extracted"));
    root.join(folder_name(region, !taken))
}

/// The folder in `root` that a game folder is in (the game folder itself, or the one with `DATA`).
fn top_of(root: &Path, dir: &Path) -> PathBuf {
    match dir.strip_prefix(root).ok().and_then(|rel| rel.components().next()) {
        Some(first) => root.join(first.as_os_str()),
        None => dir.to_path_buf(),
    }
}

/// The places a player keeps a copy of the game: beside this program, in the folder it was
/// started from, and in Downloads, the desktop, Documents and the home folder (not below them).
fn usual_places() -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)) {
        places.push(dir);
    }
    places.extend(std::env::current_dir().ok());
    let home = home();
    places.extend(["Downloads", "Desktop", "Documents"].iter().map(|name| home.join(name)));
    places.push(home);
    let mut seen = BTreeSet::new();
    places.retain(|place| seen.insert(place.clone()));
    places
}

/// Copies of the game of any version where a player keeps such things, in the order of the
/// versions (North America first), each with its version.
pub(crate) fn found_games() -> Vec<Found> {
    let mut found: Vec<(PathBuf, Found)> = Vec::new();
    for place in usual_places() {
        let Ok(entries) = std::fs::read_dir(&place) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let image = path.is_file() && has_ending(&path, IMAGE_EXTENSIONS);
            let folder = path.is_dir() && (path.join("sys").join("boot.bin").is_file() || path.join("DATA").join("sys").join("boot.bin").is_file());
            if (image || folder)
                && let Ok(copy) = inspect(&path)
                && !found.iter().any(|(seen, _)| *seen == path)
            {
                found.push((path, copy));
            }
        }
    }
    // Stable: the copies of one version stay in the order they were found in.
    found.sort_by_key(|(_, copy)| Region::ALL.iter().position(|r| *r == copy.region));
    found.into_iter().map(|(_, copy)| copy).collect()
}

/// Whether `path` ends in one of `endings`, in any case.
fn has_ending(path: &Path, endings: &[&str]) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| endings.iter().any(|known| e.eq_ignore_ascii_case(known)))
}

/// 7-Zip archives that look like the game, in the places copies of it are looked for: setup does
/// not read them, and says to unpack one first when it is all there is.
pub(crate) fn found_archives() -> Vec<PathBuf> {
    let mut found = Vec::new();
    for place in usual_places() {
        let Ok(entries) = std::fs::read_dir(&place) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if path.is_file() && has_ending(&path, &["7z"]) && (name.contains("galaxy") || name.contains("sb4")) && !found.contains(&path) {
                found.push(path);
            }
        }
    }
    found
}

/// What to tell a player whose only copy of the game is a 7-Zip archive.
pub(crate) fn archive_words(archives: &[PathBuf]) -> String {
    let names: Vec<String> = archives.iter().map(|a| a.display().to_string()).collect();
    format!(
        "Found {}, but a .7z archive is not read: unpack it first (with 7-Zip), then run setup again with the disc image or folder that comes out.",
        names.join(" and ")
    )
}

/// The game's files in `root` that the copy plays from: the one of the version its program was
/// built for, else the first. None where there are none.
fn game_in_use(root: &Path) -> Option<(Region, PathBuf)> {
    let have = games_in(root);
    let built = sb4_settings::built::built_for(&build::game_programs(root).program());
    have.iter().find(|(region, _)| Some(*region) == built).or(have.first()).cloned()
}

/// The version of the game's files in `root` that the copy plays from.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub(crate) fn game_version_in_use(root: &Path) -> Option<Region> {
    game_in_use(root).map(|(region, _)| region)
}

/// What setup works from: the copy of the game, and the version it is of.
struct Chosen {
    game: Game,
    region: Region,
}

/// Asks which of `count` copies (numbered from 1) to use, through `ask`, which gives the answer
/// to a question, or `None` where nobody can answer. Enter and nobody take `default`; `None` is
/// 0, for another copy than those listed.
fn which_copy(ask: &mut dyn FnMut(&str) -> Option<String>, count: usize, default: usize, named: &dyn Fn(usize) -> String) -> Option<usize> {
    loop {
        let question = format!("Which one? Type its number (Enter for {}, or 0 for another):", default + 1);
        let Some(answer) = ask(&question) else {
            println!("Nobody can answer, so setup takes number {}: {}.", default + 1, named(default));
            return Some(default);
        };
        match answer.parse::<usize>() {
            _ if answer.is_empty() => return Some(default),
            Ok(0) => return None,
            Ok(n) if n <= count => return Some(n - 1),
            _ => println!("Please type a number from 0 to {count}."),
        }
    }
}

fn find_game(args: &Args, ask: &Ask, root: &Path) -> AnyResult<Chosen> {
    // A copy given on the command line is the one meant, whatever is in the folder already.
    if let Some(given) = args.positional.first() {
        let found = inspect(&absolute(Path::new(given)))?;
        println!("Game found: {}", found.describe());
        return Ok(Chosen { game: found.game, region: found.region });
    }
    // What is in the folder (each version's files), and what is lying about in the usual places,
    // except copies of the versions the folder has already.
    let have = games_in(root);
    let in_use = game_in_use(root).map(|(region, _)| region);
    let mut options: Vec<(Region, Option<PathBuf>, Option<Found>)> = Vec::new();
    for (region, dir) in &have {
        options.push((*region, Some(dir.clone()), None));
    }
    for copy in found_games() {
        if !have.iter().any(|(region, _)| *region == copy.region) {
            options.push((copy.region, None, Some(copy)));
        }
    }
    options.sort_by_key(|(region, _, _)| Region::ALL.iter().position(|r| r == region));
    let chosen = |(region, dir, copy): &(Region, Option<PathBuf>, Option<Found>)| -> Chosen {
        match (dir, copy) {
            (Some(dir), _) => Chosen { game: Game::Folder(dir.clone()), region: *region },
            (None, Some(copy)) => Chosen { game: copy.game.clone(), region: *region },
            (None, None) => unreachable!("an option is a folder or a copy"),
        }
    };
    let label = |(region, dir, copy): &(Region, Option<PathBuf>, Option<Found>)| -> String {
        match (dir, copy) {
            (Some(dir), _) => format!("{}: in Faceship's folder already ({})", version_name(*region), dir.display()),
            (None, Some(copy)) => match &copy.game {
                Game::Image(path) => format!("{}: {}", version_name(*region), path.display()),
                Game::Folder(path) => format!("{}: {}", version_name(*region), path.display()),
            },
            (None, None) => String::new(),
        }
    };
    // What Enter and "nobody can answer" take: the version in use, else the first.
    let default = options.iter().position(|(region, dir, _)| dir.is_some() && Some(*region) == in_use).unwrap_or(0);
    match options.len() {
        0 => {}
        1 => {
            if let (region, Some(dir), _) = &options[0] {
                println!("Your game's files ({}) are in {} already.", version_name(*region), dir.display());
                return Ok(chosen(&options[0]));
            }
            if ask.yes(&format!("Found your game: {}\nUse it?", label(&options[0])), true) {
                return Ok(chosen(&options[0]));
            }
        }
        _ => {
            println!("Found these copies of the game, one for each version:");
            for (i, option) in options.iter().enumerate() {
                println!("  {}. {}", i + 1, label(option));
            }
            let named = |n: usize| version_name(options[n].0);
            if let Some(n) = which_copy(&mut |question| ask.line(question), options.len(), default, &named) {
                return Ok(chosen(&options[n]));
            }
        }
    }
    if options.is_empty() {
        let archives = found_archives();
        if archives.is_empty() {
            say("No copy of the game was found beside this program or in your Downloads, Desktop or Documents.");
        } else {
            say(&archive_words(&archives));
        }
    }
    loop {
        let question = "Drag your disc image (ISO, WBFS, CISO, WIA or RVZ) or extracted game folder into this window, then press Enter:";
        let Some(typed) = ask.line(question) else {
            let archives = found_archives();
            let hint = if archives.is_empty() { String::new() } else { format!(" {}", archive_words(&archives)) };
            return Err(format!("no copy of the game was found: put your disc image beside this program and run it again, or give it as `sb4 setup <disc image>`.{hint}").into());
        };
        if typed.is_empty() {
            return Err("setup stopped: no game was given".into());
        }
        let path = absolute(Path::new(&unquote(&typed)));
        match inspect(&path) {
            Ok(found) => {
                println!("Game found: {}", found.describe());
                return Ok(Chosen { game: found.game, region: found.region });
            }
            Err(e) => println!("{e}. Try again, or press Enter alone to stop."),
        }
    }
}

/// Whether `key` opens the image's game partition: opening it checks the decrypted data against
/// the partition's own header, so a wrong key is told at once, not half way through extracting.
fn key_opens(image: &Path, key: &[u8; 16]) -> bool {
    let check = || -> Result<(), sb4_disc::Error> {
        let mut disc = open_image(image)?;
        let header = DiscHeader::read(disc.as_mut())?;
        let entries = read_partition_table(disc.as_mut())?;
        let entry = entries
            .iter()
            .find(|entry| entry.kind == PartitionKind::Data)
            .ok_or_else(|| sb4_disc::Error::Format("no game data partition".into()))?;
        let info = PartitionInfo::read(disc.as_mut(), *entry)?;
        PartitionReader::open(disc.as_mut(), &header, &info, Some(key))?;
        Ok(())
    };
    check().is_ok()
}

/// What to do about an encrypted image with no key.
const NO_KEY: &str = "this disc image is encrypted and needs the Wii's common key, which Faceship does not include. Put the key file \
    beside the image (with \"key\" in its name) and run setup again, or give it as --common-key <file>. Or make an RVZ \
    image of the game with Dolphin (right-click it, Convert File): an RVZ image needs no key";

/// Whether an image keeps the game encrypted (ISO, WBFS, CISO), and so needs the common key.
pub(crate) fn needs_key(image: &Path) -> AnyResult<bool> {
    let mut disc = open_image(image)?;
    let header = DiscHeader::read(disc.as_mut())?;
    Ok(!header.encryption_disabled && !disc.keeps_decrypted())
}

/// A key file beside the image or this program: a small file with "key" in its name that opens
/// the disc.
pub(crate) fn find_key_file(image: &Path) -> Option<PathBuf> {
    let mut places: Vec<PathBuf> = image.parent().map(Path::to_path_buf).into_iter().collect();
    places.extend(std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)));
    for place in places {
        let Ok(entries) = std::fs::read_dir(&place) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            let small = entry.metadata().is_ok_and(|m| m.is_file() && m.len() <= 128);
            if small
                && name.contains("key")
                && let Ok(key) = load_key_file(&path)
                && key_opens(image, &key)
            {
                return Some(path);
            }
        }
    }
    None
}

/// Whether the key in `file` opens the image: an error that says why not.
pub(crate) fn check_key_file(image: &Path, file: &Path) -> Result<(), String> {
    match load_key_file(file) {
        Ok(key) if key_opens(image, &key) => Ok(()),
        Ok(_) => Err("that key does not open this disc image: it is not the Wii's common key".into()),
        Err(e) => Err(format!("that key file can't be used: {e}")),
    }
}

/// The Wii's common key, for an image that keeps the game encrypted (ISO, WBFS, CISO): given,
/// found beside the image or this program (a small file with "key" in its name that opens the
/// disc), or dragged in.
fn key_for(image: &Path, args: &Args, ask: &Ask) -> AnyResult<Option<[u8; 16]>> {
    if !needs_key(image)? {
        return Ok(None);
    }
    if let Some(file) = args.flags.get("common-key") {
        let key = load_key_file(Path::new(file))?;
        if !key_opens(image, &key) {
            return Err(format!("the key in {file} does not open this disc image: it is not the Wii's common key").into());
        }
        return Ok(Some(key));
    }
    if let Some(path) = find_key_file(image) {
        println!("The common key: {}", path.display());
        return Ok(Some(load_key_file(&path)?));
    }
    say(
        "This disc image keeps the game encrypted, so reading it needs the Wii's common key, which Faceship does not \
         include. (An RVZ or WIA image made with Dolphin needs no key.)",
    );
    loop {
        let Some(typed) = ask.line("Drag the key file (16 bytes, or 32 hex digits in a text file) into this window, then press Enter:") else {
            return Err(NO_KEY.into());
        };
        if typed.is_empty() {
            return Err(NO_KEY.into());
        }
        let file = absolute(Path::new(&unquote(&typed)));
        match check_key_file(image, &file) {
            Ok(()) => return Ok(Some(load_key_file(&file)?)),
            Err(e) => println!("T{}. Try again, or press Enter alone to stop.", e.strip_prefix('t').unwrap_or(&e)),
        }
    }
}

/// Tells a player who builds over a copy made for another version that it is changed, and what
/// stays: the saves (each version has its own) and the other version's game files.
fn say_version_change(root: &Path, region: Region, dest: &Path) {
    let program = build::game_programs(root).program();
    let Some(built) = sb4_settings::built::built_for(&program) else { return };
    if built == region {
        return;
    }
    let mut words = format!(
        "This copy of Faceship was built for {}. It is changed to {} now: the game is built again for it, which takes some minutes the first time for each version. \
         Your saves stay, since each version has its own.",
        built.name(),
        region.name()
    );
    if let Some((_, old)) = games_in(root).into_iter().find(|(r, _)| *r == built) {
        words.push_str(&format!(" {}'s game files stay in {}.", built.name(), top_of(root, &old).display()));
    }
    if !dest.exists() {
        words.push_str(&format!(" {}'s go in {}.", region.name(), dest.display()));
    }
    say(&words);
}

/// Points the launcher's settings at the game's files that were just put in place, when it has
/// none chosen and they are not in the folder it looks in by itself (`extracted`), or its choice
/// is one of this copy's folders of game files (another version's, then): a choice of the
/// player's own, elsewhere, is left as it is.
fn tell_launcher(root: &Path, folder: &Path) {
    match tell_launcher_in(&Settings::default_path(), root, folder) {
        Ok(true) => println!("The launcher is told where the game's files are ({}).", folder.display()),
        Ok(false) => {}
        Err(e) => println!("note: the launcher could not be told where the game's files are ({e}); choose {} on its Game Files screen", folder.display()),
    }
}

/// `tell_launcher` for the settings file `path`: whether it was changed.
fn tell_launcher_in(path: &Path, root: &Path, folder: &Path) -> Result<bool, String> {
    let mut settings = if path.is_file() { Settings::load_from(path).map_err(|e| format!("{}: {e}", path.display()))? } else { Settings::default() };
    let needs = match &settings.game.extracted_dir {
        Some(dir) if dir == folder => false,
        Some(dir) => dir.starts_with(root),
        None => folder != root.join("extracted"),
    };
    if !needs {
        return Ok(false);
    }
    settings.game.extracted_dir = Some(folder.to_path_buf());
    settings.save_to(path).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Puts the game's files in their folder of `root` (see `folder_for`), from the image or the
/// folder: built in a `.partial` folder first, which becomes the folder once whole.
fn put_game(root: &Path, chosen: &Chosen, key: Option<&[u8; 16]>) -> AnyResult<PathBuf> {
    let game = &chosen.game;
    let dest = folder_for(root, chosen.region);
    let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "extracted".into());
    if let Game::Folder(dir) = game
        && dir.starts_with(&dest)
    {
        println!("Already there.");
        return Ok(dest);
    }
    if let Some((_, have)) = games_in(root).into_iter().find(|(region, _)| *region == chosen.region) {
        // The same version's files are there: nothing to copy or extract again.
        println!("The game's files for {} are in {} already.", chosen.region.name(), top_of(root, &have).display());
        return Ok(top_of(root, &have));
    }
    if dest.exists() {
        // Something that is not a whole game folder: kept, under another name.
        let empty = std::fs::read_dir(&dest).is_ok_and(|mut d| d.next().is_none());
        if empty {
            std::fs::remove_dir(&dest)?;
        } else {
            let aside = (1..).map(|n| root.join(format!("{name}.old-{n}"))).find(|p| !p.exists()).expect("a free name");
            std::fs::rename(&dest, &aside)?;
            println!("{} was not a whole game folder: it is kept as {} (yours to delete).", dest.display(), aside.display());
        }
    }
    let partial = root.join(format!("{name}.partial"));
    let marker = partial.join(".sb4-setup-partial");
    if partial.exists() {
        let ours = marker.is_file() || std::fs::read_dir(&partial).is_ok_and(|mut d| d.next().is_none());
        if !ours {
            return Err(format!("{} is in the way: move or remove it, and run setup again", partial.display()).into());
        }
        std::fs::remove_dir_all(&partial)?;
    }
    std::fs::create_dir_all(&partial)?;
    std::fs::write(&marker, b"")?;
    let mut shown = usize::MAX;
    let mut progress = |done: usize, total: usize| {
        let percent = (done * 100).checked_div(total).unwrap_or(100);
        if percent / 5 != shown {
            shown = percent / 5;
            print!("\r  {percent}%");
            let _ = std::io::stdout().flush();
        }
    };
    match game {
        Game::Image(image) => {
            println!("Extracting {} ...", image.display());
            sb4_disc::extract_image(image, key, &partial, |done, total, _| {
                progress(done, total);
                Ok(())
            })?;
        }
        Game::Folder(dir) => {
            println!("Copying {} ...", dir.display());
            let mut files = Vec::new();
            list_files(dir, &mut files)?;
            for (i, file) in files.iter().enumerate() {
                let to = partial.join(file.strip_prefix(dir)?);
                if let Some(parent) = to.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::copy(file, &to).map_err(|e| sb4_kits::net::file_error(&to, &e))?;
                progress(i + 1, files.len());
            }
        }
    }
    println!();
    std::fs::remove_file(&marker)?;
    std::fs::rename(&partial, &dest)?;
    println!("The game's files are in {}.", dest.display());
    Ok(dest)
}

fn list_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            list_files(&entry.path(), out)?;
        } else {
            out.push(entry.path());
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// What building needs
// ---------------------------------------------------------------------------------------------

/// What building needs that is missing: the installs, and what the player is told besides.
pub(crate) struct Needs {
    pub list: Vec<Install>,
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub notes: Vec<String>,
}

/// What is missing for the build, each install asked about now and done once every question is
/// answered. A missing part that nobody agrees to install stops setup here, before anything is
/// done, where the build could not go without it.
fn plan_installs(ask: &Ask) -> AnyResult<Needs> {
    let mut needs = Needs { list: Vec::new(), notes: Vec::new() };
    #[cfg(windows)]
    needs.list.extend(plan_build_tools(ask)?);
    #[cfg(target_os = "linux")]
    plan_linux(ask, &mut needs)?;
    #[cfg(target_os = "macos")]
    plan_mac(ask, &mut needs)?;
    needs.list.extend(plan_rust(ask)?);
    Ok(needs)
}

/// What building needs that is missing, as setup's window shows it before Install is pressed
/// (which agrees to them): an error when something is missing that setup cannot install.
#[cfg(feature = "gui")]
pub(crate) fn planned_installs() -> AnyResult<Needs> {
    plan_installs(&Ask { can: false, agreed: true })
}

impl Install {
    /// What this install is, in a few words, with its size.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub(crate) fn describe(&self) -> String {
        match self {
            #[cfg(windows)]
            Install::BuildTools => "Microsoft's C++ build tools (about 5 GB)".into(),
            #[cfg(windows)]
            Install::CppIntoVisualStudio { .. } => "the C++ tools for your Visual Studio".into(),
            #[cfg(target_os = "linux")]
            Install::Packages { commands, .. } => format!("the system's package for {} (with your password)", commands.iter().map(|(want, _)| want.name()).collect::<Vec<_>>().join(" and ")),
            #[cfg(target_os = "linux")]
            Install::Toolchain => format!("a C toolchain, Zig (about {} MB, no password)", crate::toolchain::download_mb()),
            #[cfg(target_os = "linux")]
            Install::Sdl => "SDL 3 (under 1 MB, no password)".into(),
            #[cfg(target_os = "macos")]
            Install::AppleTools => "Apple's command line tools (about 1 GB, macOS installs them)".into(),
            #[cfg(target_os = "macos")]
            Install::MacLibs { moltenvk, sdl } => {
                let parts: Vec<&str> = [(*moltenvk, "MoltenVK (about 60 MB)"), (*sdl, "SDL 3 (about 29 MB)")].iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect();
                parts.join(" and ")
            }
            Install::Rust => "Rust (about 1 GB)".into(),
            Install::RustUpdate { .. } => "a newer Rust".into(),
        }
    }

    /// What this takes on the drive, in gigabytes, with a margin.
    pub(crate) fn gb(&self) -> f64 {
        match self {
            Install::Rust => RUST_GB,
            #[cfg(target_os = "linux")]
            Install::Toolchain => crate::toolchain::DISK_GB + 0.1,
            #[cfg(target_os = "macos")]
            Install::AppleTools => 1.5,
            #[cfg(target_os = "macos")]
            Install::MacLibs { .. } => 0.3,
            _ => 0.0,
        }
    }

    /// Whether installing this accepts Microsoft's licence.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub(crate) fn is_microsoft(&self) -> bool {
        #[cfg(windows)]
        if matches!(self, Install::BuildTools | Install::CppIntoVisualStudio { .. }) {
            return true;
        }
        false
    }
}

impl Install {
    fn run(&self, root: &Path) -> AnyResult<()> {
        let _ = root;
        match self {
            #[cfg(windows)]
            Install::BuildTools => {
                let workload = "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended";
                let status = command("winget")
                    .args(["install", "--id", "Microsoft.VisualStudio.2022.BuildTools", "--exact", "--source", "winget"])
                    .args(["--accept-package-agreements", "--accept-source-agreements", "--override", workload])
                    .status();
                if let Err(e) = status {
                    return Err(format!("winget could not start: {e}. {}", cpp_by_hand()).into());
                }
                if !msvc_found() {
                    return Err(format!("the C++ build tools were not installed. {}", cpp_by_hand()).into());
                }
                println!("Microsoft C++ build tools: installed.");
            }
            #[cfg(windows)]
            Install::CppIntoVisualStudio { path, workload } => {
                let status = command(vs_installer_dir().join("setup.exe"))
                    .args(["modify", "--installPath", path, "--add", workload, "--includeRecommended", "--passive", "--norestart"])
                    .status();
                if let Err(e) = status {
                    return Err(format!("the Visual Studio Installer could not start: {e}. {}", cpp_by_hand()).into());
                }
                if !msvc_found() {
                    return Err(format!("the C++ tools were not added to Visual Studio. {}", cpp_by_hand()).into());
                }
                println!("Microsoft C++ build tools: added.");
            }
            #[cfg(target_os = "linux")]
            Install::Packages { commands, elevate } => {
                let failed = crate::linux::run_packages(commands, *elevate);
                if !failed.is_empty() {
                    say(&format!(
                        "{} could not be installed from the system's packages (a refused password, no network, or no such package here). The build goes on: what Faceship can download itself it does, and what is still missing is said at the end.",
                        failed.join(" and ")
                    ));
                }
            }
            #[cfg(target_os = "linux")]
            Install::Toolchain => {
                crate::toolchain::install(root)?;
            }
            #[cfg(target_os = "linux")]
            Install::Sdl => {
                // A package may have given it by now; else Debian's, kept in sdl/ and put beside the
                // programs once they are built. It is for running, not for building: a download that
                // fails does not stop the build, and the end says what is missing.
                if !crate::libs::system_sdl_version().is_some_and(|version| version >= crate::libs::SDL_OLDEST) {
                    match crate::libs::linux_sdl(&root.join("sdl")) {
                        Ok(library) => {
                            if let Err(e) = crate::libs::sdl_loads(&library) {
                                say(&format!("SDL 3 was fetched but does not load on this system ({e}). {}. The build goes on.", crate::libs::sdl_load_hint(&e)));
                            }
                        }
                        Err(e) => say(&format!("SDL 3 could not be fetched ({e}). The build goes on, and the game does not start until SDL 3 is installed.")),
                    }
                }
            }
            #[cfg(target_os = "macos")]
            Install::AppleTools => install_apple_tools()?,
            #[cfg(target_os = "macos")]
            Install::MacLibs { moltenvk, sdl } => {
                // For running, not for building: a download that fails does not stop the build,
                // and the end says what is missing.
                let cache = root.join("sdl");
                if *moltenvk
                    && let Err(e) = crate::libs::mac_moltenvk(&cache)
                {
                    say(&format!("MoltenVK could not be fetched ({e}). The build goes on, and the game does not start until MoltenVK is installed (`brew install molten-vk`)."));
                }
                if *sdl
                    && let Err(e) = crate::libs::mac_sdl(&cache)
                {
                    say(&format!("SDL 3 could not be fetched ({e}). The build goes on without it."));
                }
            }
            Install::Rust => install_rust()?,
            Install::RustUpdate { rustup } => {
                let ok = command(rustup).args(["update", "stable"]).status().is_ok_and(|s| s.success());
                if !ok {
                    return Err("`rustup update stable` did not succeed: run it in a terminal, then run setup again".into());
                }
            }
        }
        Ok(())
    }
}

/// The host's name for rustup's installer.
fn rustup_target() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("windows", "aarch64") => "aarch64-pc-windows-msvc",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        _ => return None,
    })
}

/// The checksum a `.sha256` file gives (its first word), when it is one.
fn sha256_in(text: &str) -> Option<String> {
    let word = text.split_whitespace().next()?.to_ascii_lowercase();
    (word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit())).then_some(word)
}

/// A program of Rust's: in rustup's own folder (`~/.cargo/bin`) first, which is the one builds
/// use (it is put first on their path), else on the path.
fn rust_program(name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("CARGO_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".cargo"));
    build::find_on_path(name, Some(home.join("bin").as_os_str())).or_else(|| build::find_on_path(name, std::env::var_os("PATH").as_deref()))
}

fn installed_rust() -> Option<RustVersion> {
    let out = command(rust_program("rustc")?).arg("--version").output().ok()?;
    build::rust_version(&String::from_utf8_lossy(&out.stdout))
}

fn plan_rust(ask: &Ask) -> AnyResult<Option<Install>> {
    let oldest = oldest_rust_text();
    if build::cargo_found() {
        let Some(version) = installed_rust().filter(|version| *version < OLDEST_RUST) else {
            println!("Rust: found.");
            return Ok(None);
        };
        println!("Rust {} is here, and Faceship needs {oldest} or newer.", build::rust_version_text(version));
        let Some(rustup) = rust_program("rustup") else {
            say(&format!(
                "This Rust is your system's own (from its packages), which Faceship does not touch. rustup's own Rust {oldest} or newer is installed next to it, in your home folder (about 1 GB), and builds use that one."
            ));
            if !ask.install("Install Rust through rustup now?") {
                return Err(format!("Rust {oldest} or newer is needed: install it from https://rustup.rs, then run setup again").into());
            }
            rustup_target().ok_or("rustup has no installer for this system: install Rust from https://rustup.rs and run setup again")?;
            return Ok(Some(Install::Rust));
        };
        if !ask.install("Update Rust now (rustup update stable)?") {
            return Err(format!("Rust {oldest} or newer is needed: run `rustup update stable`, then run setup again").into());
        }
        return Ok(Some(Install::RustUpdate { rustup }));
    }
    say(
        "Rust, the language Faceship is written in, is needed to build it. Its installer, rustup, comes from rust-lang.org: \
         it puts Rust in your user folder (about 1 GB) and adds it to your PATH.",
    );
    if !ask.install("Install Rust now?") {
        return Err("Rust is needed to build the game: install it from https://rustup.rs and run setup again".into());
    }
    rustup_target().ok_or("rustup has no installer for this system: install Rust from https://rustup.rs and run setup again")?;
    Ok(Some(Install::Rust))
}

/// Rust, installed by rustup's installer from rust-lang.org, checked against the checksum
/// rust-lang.org gives for it. It is downloaded into a new folder of its own (made new, and on
/// Linux and macOS only for this user, so that nobody else can swap the file), and run from there.
fn install_rust() -> AnyResult<()> {
    let target = rustup_target().ok_or("rustup has no installer for this system")?;
    let file = format!("rustup-init{}", std::env::consts::EXE_SUFFIX);
    let url = format!("https://static.rust-lang.org/rustup/dist/{target}/{file}");
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("faceship-setup-{}-{nanos}", std::process::id()));
    #[allow(unused_mut)] // the folder is set to this user only where there are such modes
    let mut folder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        folder.mode(0o700);
    }
    folder.create(&dir).map_err(|e| format!("a folder for the Rust installer could not be made ({}): {e}", dir.display()))?;
    let result = (|| -> AnyResult<()> {
        let (init, sums) = (dir.join(&file), dir.join(format!("{file}.sha256")));
        println!("Downloading {url} ...");
        sb4_kits::net::download_capped(&format!("{url}.sha256"), &sums, 4096)?;
        sb4_kits::net::download_capped(&url, &init, 64 << 20)?;
        let want = std::fs::read_to_string(&sums).ok().and_then(|text| sha256_in(&text));
        let got = {
            use sha2::{Digest, Sha256};
            Sha256::digest(std::fs::read(&init)?).iter().map(|b| format!("{b:02x}")).collect::<String>()
        };
        if want.as_deref() != Some(got.as_str()) {
            return Err("the Rust installer did not match the checksum rust-lang.org gives for it, so it was not run: try again, or install Rust from https://rustup.rs".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&init, std::fs::Permissions::from_mode(0o700))?;
        }
        // (A Rust from the system's packages is no reason to refuse: rustup's goes beside it.)
        let status = command(&init).args(["-y", "--profile", "minimal", "--default-toolchain", "stable"]).env("RUSTUP_INIT_SKIP_PATH_CHECK", "yes").status();
        match status {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(format!("the Rust installer stopped ({status}): install Rust from https://rustup.rs and run setup again").into()),
            Err(e) => Err(format!("the Rust installer could not start: {e}").into()),
        }
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result?;
    println!("Rust: installed.");
    Ok(())
}

/// After the installs: cargo, and a new enough Rust, are there.
fn check_rust() -> AnyResult<()> {
    if !build::cargo_found() {
        return Err("Rust's cargo was not found: install Rust from https://rustup.rs (or open a new window), then run setup again".into());
    }
    if let Some(version) = installed_rust()
        && version < OLDEST_RUST
    {
        return Err(format!("Rust {} is here, and Faceship needs {} or newer: run `rustup update stable`, then run setup again", build::rust_version_text(version), oldest_rust_text()).into());
    }
    Ok(())
}

#[cfg(windows)]
fn vs_installer_dir() -> PathBuf {
    let programs = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"));
    programs.join("Microsoft Visual Studio").join("Installer")
}

/// What vswhere says of the newest Visual Studio with `requires` (none: any), as asked.
#[cfg(windows)]
fn vswhere(requires: Option<&str>, property: &str) -> Option<String> {
    let mut vswhere = command(vs_installer_dir().join("vswhere.exe"));
    vswhere.args(["-latest", "-products", "*"]);
    if let Some(component) = requires {
        vswhere.args(["-requires", component]);
    }
    let out = vswhere.args(["-property", property]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !text.is_empty()).then_some(text)
}

/// Whether Microsoft's C++ build tools (the compiler, the linker and the Windows SDK, which
/// Rust needs on Windows) are installed, as the Visual Studio Installer's vswhere reports.
#[cfg(windows)]
fn msvc_found() -> bool {
    vswhere(Some("Microsoft.VisualStudio.Component.VC.Tools.x86.x64"), "installationPath").is_some()
}

#[cfg(windows)]
fn cpp_by_hand() -> &'static str {
    "Install Visual Studio Build Tools with \"Desktop development with C++\" from https://visualstudio.microsoft.com/visual-cpp-build-tools/, then run setup again"
}

#[cfg(windows)]
fn plan_build_tools(ask: &Ask) -> AnyResult<Option<Install>> {
    if msvc_found() {
        println!("Microsoft C++ build tools: found.");
        return Ok(None);
    }
    let licence = format!("Saying yes accepts Microsoft's licence for them ({MICROSOFT_LICENCE}).");
    // A Visual Studio without its C++ tools: they are added to it, by its own installer.
    if let Some(path) = vswhere(None, "installationPath") {
        let build_tools = vswhere(None, "productId").is_some_and(|id| id.ends_with("BuildTools"));
        let workload = if build_tools { "Microsoft.VisualStudio.Workload.VCTools" } else { "Microsoft.VisualStudio.Workload.NativeDesktop" };
        say(&format!(
            "Visual Studio is installed ({path}) without its C++ tools, which the game is compiled with. Its installer can add \
             them (\"Desktop development with C++\", a few GB); Windows asks to let it make changes. {licence}"
        ));
        if !ask.install("Add them now?") {
            return Err(cpp_by_hand().into());
        }
        return Ok(Some(Install::CppIntoVisualStudio { path, workload }));
    }
    say(&format!(
        "The game is compiled with Microsoft's C++ build tools (Visual Studio Build Tools: the compiler, the linker and the \
         Windows SDK, about 5 GB), free and installed by Windows' own winget; Windows asks to let the installer make \
         changes. {licence}"
    ));
    if !ask.install("Install them now?") {
        return Err(cpp_by_hand().into());
    }
    if command("winget").arg("--version").stdout(Stdio::null()).status().is_err() {
        return Err(format!("winget is not on this PC. {}", cpp_by_hand()).into());
    }
    Ok(Some(Install::BuildTools))
}

#[cfg(target_os = "linux")]
fn on_path(name: &str) -> Option<PathBuf> {
    build::find_on_path(name, std::env::var_os("PATH").as_deref())
}

/// Linux: what building and playing need, decided from what is found (`linux.rs`) and said
/// before anything is installed. The C toolchain and SDL 3 are downloaded into Faceship's own
/// folder (no password); the system's packages are offered only for what cannot be had otherwise.
#[cfg(target_os = "linux")]
fn plan_linux(ask: &Ask, needs: &mut Needs) -> AnyResult<()> {
    let facts = crate::linux::gather();
    let mut plan = crate::linux::plan(&facts);
    if plan.notes.is_empty() {
        println!("System: a C compiler, the Vulkan loader and SDL 3 are here.");
    }
    for note in &plan.notes {
        say(note);
    }
    needs.notes = plan.notes.clone();
    if plan.toolchain && !facts.supported_processor {
        return Err("there is no C compiler that works here, and Faceship has no toolchain of its own for this processor: install one with your system's packages (README.md, \"Building on Linux\"), then run setup again".into());
    }
    if plan.toolchain || plan.sdl {
        let what: Vec<String> = [(plan.toolchain, format!("the C toolchain (about {} MB)", crate::toolchain::download_mb())), (plan.sdl, "SDL 3 (under 1 MB)".to_string())]
            .into_iter()
            .filter_map(|(on, text)| on.then_some(text))
            .collect();
        let agreed = ask.install(&format!("Download {} now? No password is asked.", what.join(" and ")));
        if !agreed {
            if plan.toolchain {
                return Err("a C compiler is needed to build: run setup again and agree to download Faceship's own, or install one with your system's packages (README.md, \"Building on Linux\")".into());
            }
            say("The build goes on without SDL 3, and the game does not start until it is installed.");
            plan.sdl = false;
        }
    }
    if let Some(elevate) = plan.elevate.filter(|_| !plan.packages.is_empty()) {
        println!("The system's packages for what is missing come with:");
        for (_, args) in &plan.packages {
            println!("  {}{}", if elevate == crate::linux::Elevate::Root { "" } else { "sudo " }, crate::linux::shell_line(args));
        }
        if ask.install("Run those now? (your password is asked for when the work starts)") {
            needs.list.push(Install::Packages { commands: plan.packages.clone(), elevate });
        } else {
            say("The build goes on without them, and the game does not start until they are installed.");
        }
    }
    if plan.toolchain {
        needs.list.push(Install::Toolchain);
    }
    if plan.sdl {
        needs.list.push(Install::Sdl);
    }
    Ok(())
}

/// Whether Apple's command line tools are installed and their compiler works. (`cc` is not
/// asked before `xcode-select -p` says they are there: without them it opens the installer.)
#[cfg(target_os = "macos")]
fn apple_tools_ready() -> bool {
    command("xcode-select").arg("-p").output().is_ok_and(|out| out.status.success()) && crate::toolchain::system_cc_works().is_ok()
}

/// Apple's command line tools: their installer is started (macOS shows it in a window of its
/// own), and this waits for it to finish, then goes on by itself.
#[cfg(target_os = "macos")]
fn install_apple_tools() -> AnyResult<()> {
    say(
        "macOS is opening a window to install Apple's command line tools. In it, press Install, agree to the licence, and wait: it takes a few minutes. \
         Setup goes on by itself once it is done; you do not need to run it again.",
    );
    let _ = command("xcode-select").arg("--install").status();
    let started = std::time::Instant::now();
    let mut told = 0;
    while !apple_tools_ready() {
        // Tools that are there but whose licence nobody agreed to (a full Xcode) do not become
        // ready by waiting: Apple's compiler says so, and only a password can agree to it.
        if command("xcode-select").arg("-p").output().is_ok_and(|out| out.status.success())
            && let Err(why) = crate::toolchain::system_cc_works()
            && why.to_ascii_lowercase().contains("license")
        {
            return Err("Xcode's licence has not been agreed to: run `sudo xcodebuild -license` in Terminal, then run setup again".into());
        }
        let minutes = started.elapsed().as_secs() / 60;
        if minutes >= 90 {
            return Err("Apple's command line tools were not installed within 90 minutes: run `xcode-select --install` in Terminal, finish it, then run setup again".into());
        }
        if minutes >= told + 2 {
            told = minutes;
            println!("Still waiting for Apple's installer ({minutes} minutes): press Install in its window, then Agree. If you closed it, run `xcode-select --install` in Terminal.");
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
    println!("Apple's command line tools: installed.");
    Ok(())
}

/// macOS: Apple's command line tools, and MoltenVK and SDL 3 where Homebrew has none (their
/// makers' releases, into Faceship's folder: Homebrew is not needed). The Vulkan loader is not:
/// the game loads MoltenVK itself.
#[cfg(target_os = "macos")]
fn plan_mac(ask: &Ask, needs: &mut Needs) -> AnyResult<()> {
    if apple_tools_ready() {
        println!("Apple's command line tools: found.");
    } else {
        say("Apple's command line tools (the compiler and the linker) are needed. Setup starts their installer, which macOS shows in a window of its own: press Install there, agree to the licence, and wait. Setup goes on by itself when it is done.");
        if !ask.install("Install them now?") {
            return Err("Apple's command line tools are needed: run `xcode-select --install` in Terminal, then run setup again".into());
        }
        needs.list.push(Install::AppleTools);
    }
    let moltenvk = crate::bundle::homebrew_library("molten-vk", "libMoltenVK.dylib").is_none();
    let sdl = crate::bundle::homebrew_library("sdl3", "libSDL3.dylib").is_none();
    if moltenvk || sdl {
        let what: Vec<&str> = [(moltenvk, "MoltenVK (about 60 MB, from Khronos)"), (sdl, "SDL 3 (about 29 MB, from SDL)")].iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect();
        say(&format!("{} come from their makers' own releases into Faceship's folder: Homebrew is not needed.", what.join(" and ")));
        if !ask.install("Download them now?") {
            if moltenvk {
                return Err("MoltenVK is needed to play: run setup again and agree to download it, or run `brew install molten-vk`".into());
            }
            say("The build goes on without SDL 3: PlayStation and Switch pads then lack their motion, touchpad and vibration.");
        } else {
            needs.list.push(Install::MacLibs { moltenvk, sdl });
        }
    } else {
        println!("MoltenVK and SDL 3: found (Homebrew's).");
    }
    Ok(())
}

/// What the game cannot start without that is still missing, said as what to do; `None` when
/// nothing is.
pub(crate) fn missing_to_play(root: &Path) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        let beside = root.join("game").join("target").join("release").join("libSDL3.so.0");
        if !crate::libs::system_sdl_version().is_some_and(|version| version >= crate::libs::SDL_OLDEST) && !beside.exists() {
            return Some("the game needs SDL 3.2 or newer, which is not installed, and could not be downloaded. Run setup again with a network connection, or install your system's SDL 3 package (README.md, \"Building on Linux\"), then start the launcher.".into());
        }
        if !crate::libs::system_has("libvulkan.so.1") {
            return Some("the Vulkan loader (libvulkan.so.1) is not installed. Install it with your system's packages (SteamOS has it already; Ubuntu: libvulkan1; Fedora: vulkan-loader), then start the launcher.".into());
        }
    }
    #[cfg(target_os = "macos")]
    if crate::bundle::homebrew_library("molten-vk", "libMoltenVK.dylib").is_none() && !root.join("sdl").join("libMoltenVK.dylib").is_file() {
        return Some("MoltenVK was not found: run setup again with a network connection, or `brew install molten-vk`, then start the app.".into());
    }
    let _ = root;
    None
}

// ---------------------------------------------------------------------------------------------
// The source
// ---------------------------------------------------------------------------------------------

/// Whether `rel` stays inside the folder it is joined to.
fn inside(rel: &Path) -> bool {
    rel.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Whether a folder on the way from `root` to `path` is a link (a symlink or a junction), which a
/// removal would follow out of Faceship's folder.
fn through_link(root: &Path, path: &Path) -> bool {
    path.ancestors().skip(1).take_while(|dir| *dir != root).any(|dir| std::fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_symlink()))
        || std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// The key a name is compared by where the drive tells no capitals apart (Windows, macOS): a file
/// renamed only in its capitals is the same file there, not one to remove.
fn same_name(name: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) { name.to_lowercase() } else { name.to_string() }
}

/// Removes `dir` if nothing but a file manager's litter is left in it.
fn remove_if_empty(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    let names: Vec<_> = entries.flatten().map(|entry| entry.file_name()).collect();
    if !names.iter().all(|name| LITTER.iter().any(|litter| name.as_os_str() == *litter)) {
        return false;
    }
    for name in &names {
        let _ = std::fs::remove_file(dir.join(name));
    }
    std::fs::remove_dir(dir).is_ok()
}

/// Writes the source this program carries into `root`: files that are the same already are left
/// as they are (so that cargo does not build them again), and the files the last setup wrote that
/// this release no longer has are removed, with folders that are left empty. The list of what it
/// writes goes first (with the old one's), so that an unpacking stopped half way leaves a folder
/// the next setup knows as its own.
fn unpack_source(root: &Path) -> AnyResult<()> {
    let Some(source) = SOURCE else { return Ok(()) };
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(source))?;
    std::fs::create_dir_all(root)?;
    let manifest = root.join(MANIFEST);
    let old: BTreeSet<String> = std::fs::read_to_string(&manifest).map(|text| text.lines().map(str::to_string).collect()).unwrap_or_default();
    let mut new = BTreeSet::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        if let Some(rel) = entry.enclosed_name().filter(|_| !entry.is_dir()) {
            new.insert(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    let write_list = |names: &BTreeSet<String>| -> std::io::Result<()> {
        let list: Vec<&str> = names.iter().map(String::as_str).collect();
        std::fs::write(&manifest, list.join("\n") + "\n")
    };
    write_list(&old.union(&new).cloned().collect())?;
    let (mut written, mut same) = (0, 0);
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(rel) = entry.enclosed_name() else { continue };
        let path = root.join(&rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&path)?;
            continue;
        }
        let mut data = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut data)?;
        if std::fs::read(&path).is_ok_and(|have| have == data) {
            same += 1;
        } else {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, &data).map_err(|e| sb4_kits::net::file_error(&path, &e))?;
            written += 1;
        }
    }
    let kept: BTreeSet<String> = new.iter().map(|name| same_name(name)).collect();
    let mut removed = 0;
    for gone in old.difference(&new) {
        let rel = Path::new(gone);
        if !inside(rel) || kept.contains(&same_name(gone)) {
            continue;
        }
        let path = root.join(rel);
        if through_link(root, &path) {
            continue;
        }
        if path.is_file() && std::fs::remove_file(&path).is_ok() {
            removed += 1;
            // Folders left empty: an empty crate folder would stop the workspace from loading.
            for dir in path.ancestors().skip(1).take_while(|dir| *dir != root) {
                if !remove_if_empty(dir) {
                    break;
                }
            }
        }
    }
    write_list(&new)?;
    println!("Written: {written} files ({same} were the same already{}).", if removed > 0 { format!(", {removed} old ones removed") } else { String::new() });
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// At the end
// ---------------------------------------------------------------------------------------------

/// The script that makes the shortcuts, over the folders `SHORTCUT_FOLDERS` names.
#[cfg(windows)]
const SHORTCUT_SCRIPT: &str = "$shell = New-Object -ComObject WScript.Shell; \
    foreach ($dir in @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop'))) { \
    $old = Join-Path $dir ($env:SB4_OLD_NAME + '.lnk'); \
    if ((Test-Path -LiteralPath $old) -and ($shell.CreateShortcut($old).TargetPath -eq $env:SB4_LAUNCHER)) { Remove-Item -LiteralPath $old } \
    $path = Join-Path $dir 'Faceship.lnk'; \
    if ((Test-Path -LiteralPath $path) -and ($shell.CreateShortcut($path).TargetPath -ne $env:SB4_LAUNCHER)) { Write-Output \"kept $path\"; continue } \
    $link = $shell.CreateShortcut($path); \
    $link.TargetPath = $env:SB4_LAUNCHER; $link.WorkingDirectory = $env:SB4_ROOT; \
    $link.IconLocation = $env:SB4_LAUNCHER + ',0'; $link.Description = 'Faceship Launcher'; $link.Save(); \
    Write-Output \"made $path\" }";
/// The part of the script a test swaps for folders of its own, so that no desktop is touched.
#[cfg(all(windows, test))]
const SHORTCUT_FOLDERS: &str = "@([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop'))";

/// Faceship's launcher on the desktop and in the Start menu, as shortcuts made by Windows' own
/// scripting (the paths go in as variables, so that no name needs quoting).
#[cfg(windows)]
fn add_shortcuts(root: &Path) {
    let launcher = root.join("target").join("release").join("sb4-launcher.exe");
    if !launcher.is_file() {
        return;
    }
    // A shortcut named Faceship that starts another copy (one put there by hand, say) is left as
    // it is. One with the old name that starts this copy gives way to the new one.
    let output = command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", SHORTCUT_SCRIPT])
        .env("SB4_LAUNCHER", &launcher)
        .env("SB4_ROOT", root)
        .env("SB4_OLD_NAME", OLD_NAME)
        .stdin(Stdio::null())
        .output();
    match output {
        Ok(out) if out.status.success() => {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                if let Some(path) = line.strip_prefix("made ") {
                    println!("Shortcut: {path}");
                } else if let Some(path) = line.strip_prefix("kept ") {
                    println!("note: {path} starts another copy of Faceship, so it was left as it is");
                }
            }
        }
        _ => println!("note: the shortcuts could not be made; start the launcher from {}", launcher.display()),
    }
}

#[cfg(not(windows))]
fn add_shortcuts(_root: &Path) {}

/// Starts the launcher on its own, so that it stays when this program's window closes.
pub(crate) fn start_launcher(launcher: &Path, root: &Path) -> std::io::Result<()> {
    // An app is started as the Finder starts one.
    let mut command = if launcher.extension().is_some_and(|e| e == "app") {
        let mut open = Command::new("open");
        open.arg(launcher);
        open
    } else {
        Command::new(launcher)
    };
    command.current_dir(root).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        command.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    command.spawn().map(drop)
}

/// Where a Linux desktop started this program with no terminal (a double-click in a file
/// manager): opens it again in one, so that it can ask its questions. False when none is found.
/// The copy it opens has a terminal, so it never opens another.
#[cfg(target_os = "linux")]
pub fn reopen_in_terminal() -> bool {
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let terminals: [(&str, &[&str]); 9] = [
        ("x-terminal-emulator", &["-e"]),
        ("gnome-terminal", &["--"]),
        ("kgx", &["--"]),
        ("konsole", &["-e"]),
        ("xfce4-terminal", &["-x"]),
        ("alacritty", &["-e"]),
        ("kitty", &[]),
        ("foot", &[]),
        ("xterm", &["-e"]),
    ];
    terminals.iter().any(|(terminal, args)| on_path(terminal).is_some() && Command::new(terminal).args(*args).arg(&exe).spawn().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_of_which_copy_takes_a_number_enter_nobody_and_zero() {
        let named = |n: usize| format!("copy {n}");
        let asked = |answers: &[&str], count: usize, default: usize| {
            let mut left = answers.iter().map(|a| a.to_string());
            let mut questions = 0;
            let chosen = which_copy(&mut |_| { questions += 1; left.next() }, count, default, &named);
            (chosen, questions)
        };
        assert_eq!(asked(&["2"], 4, 0), (Some(1), 1));
        assert_eq!(asked(&["4"], 4, 0), (Some(3), 1));
        assert_eq!(asked(&[""], 4, 2), (Some(2), 1), "Enter takes the one offered");
        assert_eq!(asked(&["0"], 4, 0), (None, 1), "0 is for another copy");
        assert_eq!(asked(&[], 4, 1), (Some(1), 1), "the end of the input takes the one offered");
        assert_eq!(asked(&["rubbish", "5", "-1", "1.5", "3"], 4, 0), (Some(2), 5), "what is not a number from 0 to 4 asks again");
        assert_eq!(asked(&["x"], 3, 2), (Some(2), 2), "the end of the input after rubbish takes the one offered");
    }

    #[test]
    fn dragged_paths_lose_their_quotes_and_escapes() {
        assert_eq!(unquote("  \"C:\\Games\\My Disc.wbfs\" "), "C:\\Games\\My Disc.wbfs");
        assert_eq!(unquote("& 'C:\\Games\\My Disc.rvz'"), "C:\\Games\\My Disc.rvz");
        assert_eq!(unquote("'/home/a/My Disc.iso'"), "/home/a/My Disc.iso");
        if cfg!(windows) {
            assert_eq!(unquote("C:\\Games\\disc.iso"), "C:\\Games\\disc.iso");
        } else {
            assert_eq!(unquote("/Users/a/My\\ Disc\\ \\(USA\\).rvz "), "/Users/a/My Disc (USA).rvz");
        }
    }

    #[test]
    fn a_sha256_file_gives_its_first_word() {
        let hash = "a".repeat(64);
        assert_eq!(sha256_in(&format!("{hash} *rustup-init.exe\n")), Some(hash.clone()));
        assert_eq!(sha256_in(&format!("{}  ./rustup-init", hash.to_ascii_uppercase())), Some(hash));
        assert_eq!(sha256_in("<html>Not Found</html>"), None);
        assert_eq!(sha256_in(""), None);
    }

    #[test]
    fn every_system_built_for_has_a_rust_installer() {
        assert!(rustup_target().is_some());
    }

    #[test]
    fn removed_files_stay_inside_the_folder() {
        assert!(inside(Path::new("crates/old/src/lib.rs")));
        assert!(!inside(Path::new("../outside.txt")));
        assert!(!inside(Path::new("/etc/passwd")));
        assert!(!inside(Path::new("crates/../../x")));
    }

    #[test]
    fn a_folder_with_litter_only_is_removed() {
        let dir = std::env::temp_dir().join(format!("sb4-setup-litter-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".DS_Store"), b"x").unwrap();
        std::fs::write(dir.join("Thumbs.db"), b"x").unwrap();
        assert!(remove_if_empty(&dir) && !dir.exists());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("notes.txt"), b"mine").unwrap();
        assert!(!remove_if_empty(&dir) && dir.join("notes.txt").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_folder_setup_stopped_in_after_its_downloads_is_used_again_where_it_is() {
        let parent = std::env::temp_dir().join(format!("sb4-setup-rerun-{}", std::process::id()));
        let dir = parent.join("Faceship [SD 1] (copy)");
        for left in ["toolchain", "sdl", ".cargo"] {
            std::fs::create_dir_all(dir.join(left)).unwrap();
        }
        std::fs::write(dir.join(LOG), b"the last run").unwrap();
        assert_eq!(resolve_folder(&dir).unwrap(), (dir.clone(), true), "the downloads are not other things");
        // A folder with something of the player's in it still gets a folder of its own.
        std::fs::write(dir.join("notes.txt"), b"mine").unwrap();
        assert_eq!(resolve_folder(&dir).unwrap().0, dir.join("Faceship"));
        std::fs::remove_dir_all(&parent).unwrap();
    }

    /// A copy made by version 1.0.0, which was called Starship, in a home folder of its own.
    fn old_install(name: &str) -> (PathBuf, PathBuf) {
        let home = std::env::temp_dir().join(format!("sb4-setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let install = home.join(OLD_NAME);
        std::fs::create_dir_all(&install).unwrap();
        std::fs::write(install.join(MANIFEST), "Cargo.toml\ncrates/old/src/lib.rs\n").unwrap();
        (home, install)
    }

    #[test]
    fn a_copy_made_under_the_old_name_is_the_folder_offered_for_the_update() {
        let (home, install) = old_install("offered");
        // Where it is remembered, and where it is not (the home folder's Starship), and with
        // another remembered folder that is no copy of Faceship at all.
        assert_eq!(suggested_in(None, Some(install.clone()), &home), install);
        assert_eq!(suggested_in(None, None, &home), install);
        assert_eq!(suggested_in(None, Some(home.join("gone")), &home), install);
        // Run from inside it: that one.
        assert_eq!(suggested_in(Some(install.clone()), None, &home), install);
        // Nothing of either name: a new Faceship folder.
        assert_eq!(suggested_in(None, None, &home.join("elsewhere")), home.join("elsewhere").join("Faceship"));
        // A folder the player points at that holds the old copy among other things gives the old copy.
        std::fs::write(home.join("notes.txt"), b"mine").unwrap();
        assert_eq!(resolve_folder(&home).unwrap(), (install.clone(), true));
        // And the old copy itself is taken as it is.
        assert_eq!(resolve_folder(&install).unwrap(), (install, true));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn the_old_shortcut_of_this_copy_gives_way_and_another_copys_does_not() {
        let (home, install) = old_install("shortcuts");
        let (start, desktop) = (home.join("start"), home.join("desktop"));
        std::fs::create_dir_all(&start).unwrap();
        std::fs::create_dir_all(&desktop).unwrap();
        let launcher = install.join("target").join("release").join("sb4-launcher.exe");
        std::fs::create_dir_all(launcher.parent().unwrap()).unwrap();
        std::fs::write(&launcher, b"MZ").unwrap();
        let other = home.join("other.exe");
        std::fs::write(&other, b"MZ").unwrap();
        let shortcut = |path: &Path, target: &Path| {
            let script = "$l = (New-Object -ComObject WScript.Shell).CreateShortcut($env:T_LINK); $l.TargetPath = $env:T_TARGET; $l.Save()";
            let status = command("powershell").args(["-NoProfile", "-NonInteractive", "-Command", script]).env("T_LINK", path).env("T_TARGET", target).status().unwrap();
            assert!(status.success());
        };
        // The Start menu has the old shortcut to this copy; the desktop has one called Faceship to another.
        shortcut(&start.join("Starship.lnk"), &launcher);
        shortcut(&desktop.join("Faceship.lnk"), &other);
        let script = SHORTCUT_SCRIPT.replace(SHORTCUT_FOLDERS, "@($env:T_START, $env:T_DESKTOP)");
        let out = command("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .env("SB4_LAUNCHER", &launcher)
            .env("SB4_ROOT", &install)
            .env("SB4_OLD_NAME", OLD_NAME)
            .env("T_START", &start)
            .env("T_DESKTOP", &desktop)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success(), "{said}{}", String::from_utf8_lossy(&out.stderr));
        assert!(!start.join("Starship.lnk").exists(), "the old shortcut to this copy is gone");
        assert!(start.join("Faceship.lnk").exists() && said.contains("made"), "{said}");
        assert!(said.contains("kept") && desktop.join("Faceship.lnk").exists(), "the one to another copy stays: {said}");
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_wine_notice_names_the_linux_program_and_where_to_get_it() {
        let notice = wine_notice("9.0");
        assert!(notice.contains("Wine or Proton (9.0)") && notice.contains("linux-x86_64") && notice.contains("github.com/tangerineturtle1/Faceship"));
        assert!(notice.contains(env!("CARGO_PKG_VERSION")));
    }

    fn game_folder(dir: &Path, id: &str) {
        let sys = dir.join("sys");
        std::fs::create_dir_all(&sys).unwrap();
        std::fs::write(sys.join("main.dol"), b"").unwrap();
        std::fs::write(sys.join("boot.bin"), id.as_bytes()).unwrap();
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sb4-setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn each_version_is_named_and_the_others_are_told_apart_in_words() {
        let dir = scratch("versions");
        for region in Region::ALL {
            game_folder(&dir.join(region.game_id()), region.game_id());
            let found = inspect(&dir.join(region.game_id())).unwrap();
            assert_eq!(found.region, region);
            assert!(found.describe().starts_with(&format!("{}, {} (extracted folder)", region.game_id(), region.name())));
        }
        assert_eq!(version_name(Region::Europe), "Super Mario Galaxy 2, Europe (SB4P01)");
        game_folder(&dir.join("korea"), "SB4K01");
        let korea = inspect(&dir.join("korea")).unwrap_err();
        assert!(korea.contains("Korean version") && korea.contains("not supported yet"), "{korea}");
        game_folder(&dir.join("other"), "RMGE01");
        assert!(inspect(&dir.join("other")).unwrap_err().contains("another game (RMGE01)"));
        std::fs::write(dir.join("Super Mario Galaxy 2.7z"), b"7z").unwrap();
        let archive = inspect(&dir.join("Super Mario Galaxy 2.7z")).unwrap_err();
        assert!(archive.contains("unpack it first"), "{archive}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_first_version_takes_extracted_and_each_other_has_a_folder_of_its_own() {
        let root = scratch("layout");
        assert_eq!(folder_for(&root, Region::Europe), root.join("extracted"));
        game_folder(&root.join("extracted"), "SB4P01");
        assert_eq!(folder_for(&root, Region::Europe), root.join("extracted"), "the one it is in");
        assert_eq!(folder_for(&root, Region::NorthAmerica), root.join("extracted-SB4E01"));
        assert_eq!(folder_for(&root, Region::Asia), root.join("extracted-SB4W01"));
        game_folder(&root.join("extracted-SB4E01"), "SB4E01");
        // Dolphin's layout, `DATA` below the folder, counts as that version's.
        game_folder(&root.join("extracted-SB4J01").join("DATA"), "SB4J01");
        assert_eq!(folder_for(&root, Region::NorthAmerica), root.join("extracted-SB4E01"));
        assert_eq!(folder_for(&root, Region::Japan), root.join("extracted-SB4J01"));
        let have = games_in(&root);
        assert_eq!(have.iter().map(|(region, _)| *region).collect::<Vec<_>>(), [Region::NorthAmerica, Region::Europe, Region::Japan], "in the order of the versions");
        assert_eq!(top_of(&root, &have[2].1), root.join("extracted-SB4J01"));
        // A folder that holds another version's files than its name says is not taken for them.
        game_folder(&root.join("extracted-SB4W01"), "SB4E01");
        assert_eq!(games_in(&root).len(), 3);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_second_version_is_put_beside_the_first_and_the_first_stays() {
        let root = scratch("put");
        let first = scratch("put-first");
        game_folder(&first, "SB4E01");
        std::fs::create_dir_all(first.join("files")).unwrap();
        std::fs::write(first.join("files").join("a.bin"), b"america").unwrap();
        let second = scratch("put-second");
        game_folder(&second, "SB4P01");
        std::fs::write(second.join("sys").join("extra.bin"), b"europe").unwrap();
        let america = Chosen { game: Game::Folder(first.clone()), region: Region::NorthAmerica };
        let europe = Chosen { game: Game::Folder(second.clone()), region: Region::Europe };
        assert_eq!(put_game(&root, &america, None).unwrap(), root.join("extracted"));
        assert_eq!(put_game(&root, &europe, None).unwrap(), root.join("extracted-SB4P01"));
        assert_eq!(std::fs::read(root.join("extracted").join("files").join("a.bin")).unwrap(), b"america", "America's files were left where they were");
        assert!(root.join("extracted-SB4P01").join("sys").join("extra.bin").is_file());
        // Again, the same version: nothing is copied or moved aside.
        assert_eq!(put_game(&root, &europe, None).unwrap(), root.join("extracted-SB4P01"));
        assert!(std::fs::read_dir(&root).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains("old") && !e.file_name().to_string_lossy().contains("partial")));
        for dir in [&root, &first, &second] {
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn the_launcher_is_pointed_at_the_folder_unless_it_is_the_players_own_choice() {
        let root = scratch("tell");
        let settings = root.join("settings").join("settings.toml");
        let chosen = |dir: Option<&str>| {
            let mut s = Settings::default();
            s.game.extracted_dir = dir.map(PathBuf::from);
            s.save_to(&settings).unwrap();
        };
        let read = || Settings::load_from(&settings).unwrap().game.extracted_dir;
        let default = root.join("extracted");
        let other = root.join("extracted-SB4P01");
        // The folder the launcher looks in by itself, and no settings yet: nothing is written.
        assert_eq!(tell_launcher_in(&settings, &root, &default), Ok(false));
        assert!(!settings.exists());
        assert_eq!(tell_launcher_in(&settings, &root, &other), Ok(true));
        assert_eq!(read(), Some(other.clone()));
        // Back to the first version's folder: the choice that was one of this copy's is changed.
        assert_eq!(tell_launcher_in(&settings, &root, &default), Ok(true));
        assert_eq!(read(), Some(default.clone()));
        // A folder the player chose elsewhere stays theirs.
        let theirs = std::env::temp_dir().join("their-own-game-files");
        chosen(Some(theirs.to_str().unwrap()));
        assert_eq!(tell_launcher_in(&settings, &root, &other), Ok(false));
        assert_eq!(read(), Some(theirs));
        // Settings that cannot be read are not written over.
        std::fs::write(&settings, "not [ toml").unwrap();
        assert!(tell_launcher_in(&settings, &root, &other).is_err());
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), "not [ toml");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_folder_that_is_not_the_game_is_told_apart() {
        let dir = std::env::temp_dir().join(format!("sb4-setup-test-{}", std::process::id()));
        let sys = dir.join("game").join("sys");
        std::fs::create_dir_all(&sys).unwrap();
        assert!(inspect(&dir.join("game")).unwrap_err().contains("no sys/main.dol"));
        std::fs::write(sys.join("main.dol"), b"").unwrap();
        std::fs::write(sys.join("boot.bin"), b"RMGE01").unwrap();
        assert!(inspect(&dir.join("game")).unwrap_err().contains("SB4E01"));
        std::fs::write(sys.join("boot.bin"), b"SB4E01").unwrap();
        assert_eq!(inspect(&dir.join("game")).map(|found| found.game), Ok(Game::Folder(dir.join("game"))));
        assert!(inspect(&dir.join("missing.iso")).unwrap_err().contains("not found"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

// ---------------------------------------------------------------------------------------------
// Wine and Proton
// ---------------------------------------------------------------------------------------------

/// What a player is told who started the Windows setup program on Linux through Wine or Proton
/// (a Steam Deck player tried it): it would build a Windows game that Linux cannot run well, so
/// it stops at once, and says where the Linux program is.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn wine_notice(wine: &str) -> String {
    format!(
        "This is Faceship's Windows setup program, and it is running under Wine or Proton ({wine}). It cannot build for this system: Faceship has a Linux setup program of its own, which builds the Linux game, and needs no Wine.\n\n\
         Download Faceship-Setup-v{}-linux-x86_64 from the Releases page of https://github.com/tangerineturtle1/Faceship, allow it to run as a program (chmod +x, or the file manager's Properties), and start it. On a Steam Deck, do this in Desktop Mode.",
        env!("CARGO_PKG_VERSION")
    )
}

/// The version of Wine this program runs under, when it does: Wine's own `ntdll.dll` has a function
/// no Windows has, which asks it.
#[cfg(windows)]
pub(crate) fn wine_version() -> Option<String> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    let name: Vec<u16> = "ntdll.dll\0".encode_utf16().collect();
    // SAFETY: a null-terminated name of a library every Windows program has loaded.
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    if module.is_null() {
        return None;
    }
    // SAFETY: a null-terminated function name.
    let function = unsafe { GetProcAddress(module, c"wine_get_version".as_ptr().cast()) }?;
    // SAFETY: Wine's function takes nothing and returns its version as a C string.
    let version = unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn() -> *const std::ffi::c_char>(function)() };
    // SAFETY: the string is Wine's own, ended by a zero.
    (!version.is_null()).then(|| unsafe { std::ffi::CStr::from_ptr(version) }.to_string_lossy().into_owned())
}

/// Says the notice where a windowed program can: in a message box, and on the terminal it was
/// started from.
#[cfg(windows)]
pub(crate) fn tell_wine(notice: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MessageBoxW};
    eprintln!("{notice}");
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() };
    // SAFETY: two null-terminated strings, and no owner window.
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(notice).as_ptr(), wide("Faceship setup").as_ptr(), MB_OK | MB_ICONINFORMATION) };
}
