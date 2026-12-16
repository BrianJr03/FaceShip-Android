//! `sb4 setup`: from a copy of the game to a launcher ready to play, in one program.
//!
//! Built with a release's source inside it (`SB4_SETUP_SOURCE` when it is compiled: see
//! `build.rs`), `sb4` is that release's setup program, and started with nothing (a double-click)
//! it runs this. It asks where Starship goes and where the game is (a disc image or an extracted
//! folder, found by itself beside the program or in the usual folders), gets what building needs
//! (Rust; on Windows Microsoft's C++ build tools; on Linux and macOS the system's packages),
//! unpacks the source, extracts the disc, asks the build's questions, builds everything with
//! `sb4 build`, adds shortcuts and starts the launcher. Every question comes before the long work,
//! so that nobody has to wait by it. Run again, or a newer one, it updates the same folder and
//! keeps the game's files, the choices and the HD pack. In a checkout, `sb4 setup` does the same
//! with the checkout's own source.

use crate::{AnyResult, Args, build, build_options, checkout_root, is_checkout, require_game};
use sb4_disc::{DiscHeader, load_key_file, open_image};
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

/// The file in Starship's folder that lists the source files setup wrote, so that the next one
/// removes those a newer release no longer has, and nothing else.
const MANIFEST: &str = ".setup-files";

/// The disc images `sb4_disc` reads, by their names' endings.
const IMAGE_EXTENSIONS: &[&str] = &["iso", "wbfs", "ciso", "wia", "rvz"];

/// What the extracted game takes on the drive (1.3 GB), with a margin.
const GAME_GB: f64 = 2.0;

/// Where text is wrapped.
const WIDTH: usize = 96;

/// A person typing at this program, or nobody: then every question takes its default.
struct Ask {
    can: bool,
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

    /// A yes to install something on this PC: only from a person, never a default.
    fn install(&self, question: &str) -> bool {
        self.can && self.yes(question, true)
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
}

fn say(text: &str) {
    println!("{}", build::wrap(text, WIDTH));
}

fn heading(text: &str) {
    println!("\n== {text}");
}

/// A copy of the game: an extracted folder (the one with `sys` in it), or a disc image.
#[derive(Clone, Debug, PartialEq)]
enum Game {
    Folder(PathBuf),
    Image(PathBuf),
}

/// Everything, as the module says. `alone` is a start with no arguments (a double-click).
pub fn run(args: &Args, alone: bool) -> AnyResult<()> {
    let ask = Ask { can: build::on_a_terminal() };
    println!("Starship {} setup", env!("CARGO_PKG_VERSION"));
    println!();
    say(
        "This builds Starship on this PC from your own copy of the game: nothing of the game is downloaded, and \
         everything stays in one folder. The questions come first; then it works on its own, for about 15 minutes \
         the first time (longer if Rust or the build tools are installed first, and about 50 minutes more for the \
         HD texture pack if you choose it).",
    );
    if alone && !ask.can {
        say("Nobody can answer questions here, so every question takes its default.");
    }

    heading("Where Starship goes");
    let (root, unpack) = place(args, &ask)?;
    println!("Folder: {}", root.display());

    heading("Your game");
    let game = find_game(args, &ask, &root)?;
    let key = match &game {
        Game::Image(image) => key_for(image, args, &ask)?,
        Game::Folder(_) => None,
    };

    heading("What building needs");
    tools(&ask)?;

    if unpack {
        heading("Starship's source");
        unpack_source(&root)?;
    }

    heading("Optional parts");
    let options = build_options(args)?;
    let (mut choices, _, mut changed) = build::settle(&root, &options, ask.can, &mut std::io::stdin().lock(), &mut std::io::stdout(), &sb4_hd::choices::nvidia_card);
    if !changed {
        // Chosen at an earlier setup: kept, unless the player wants to change them (to add the
        // HD texture pack, say).
        println!("As chosen before (kept in hd/choices.txt).");
        if ask.yes("Change which optional parts are built?", false) {
            let parts: Vec<_> = sb4_hd::choices::Part::ALL.into_iter().filter(|part| build::KITS || !part.is_kit()).collect();
            let defaults = choices.wanted(&root, sb4_hd::choices::nvidia_card());
            for (part, on) in build::ask(&parts, &defaults, &mut std::io::stdin().lock(), &mut std::io::stdout()) {
                choices.set(part, on);
            }
            changed = true;
        }
    }
    if changed && let Err(e) = choices.write(&root) {
        println!("note: your choices could not be kept ({e}); the build asks again");
    }
    let shortcuts = cfg!(windows) && !args.flags.contains_key("no-shortcuts") && ask.yes("Put Starship on the desktop and in the Start menu?", true);

    println!();
    say("That is all the questions. The rest works on its own.");

    heading("The game's files");
    let folder = put_game(&root, &game, key.as_ref())?;

    heading("Building");
    build::build(&root, &folder, &options)?;

    if shortcuts {
        add_shortcuts(&root);
    }
    heading("Done");
    let launcher = root.join("target").join("release").join(format!("sb4-launcher{}", std::env::consts::EXE_SUFFIX));
    println!("The launcher: {}", launcher.display());
    say(
        "To update Starship later, run a newer setup program: it keeps your game's files, your choices and the HD pack. \
         To add or leave out an optional part, run this one again and change them.",
    );
    if launcher.is_file() && !args.flags.contains_key("no-start") {
        start_launcher(&launcher, &root);
    }
    Ok(())
}

/// Waits for Enter where a person started this program with nothing, so that the window it opened
/// does not close before what it says is read.
pub fn pause() {
    if build::on_a_terminal() {
        print!("\nPress Enter to close this window.");
        let _ = std::io::stdout().flush();
        let _ = std::io::stdin().lock().read_line(&mut String::new());
    }
}

// ---------------------------------------------------------------------------------------------
// Where Starship goes
// ---------------------------------------------------------------------------------------------

/// The folder Starship goes in, and whether this program's source is to be unpacked there.
fn place(args: &Args, ask: &Ask) -> AnyResult<(PathBuf, bool)> {
    if SOURCE.is_none() {
        let root = checkout_root()?;
        println!("This checkout's own source is built.");
        return Ok((root, false));
    }
    let mut root = match args.flags.get("out") {
        Some(dir) => absolute(Path::new(dir)),
        None => {
            // Beside this program when it is in a Starship folder already.
            let here = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
            let suggested = here.filter(|dir| is_install(dir)).unwrap_or_else(|| home().join("Starship"));
            match ask.line(&format!("Starship goes in {}.\nPress Enter for that, or type (or drag in) another folder:", suggested.display())) {
                Some(typed) if !typed.is_empty() => absolute(Path::new(&unquote(&typed))),
                _ => suggested,
            }
        }
    };
    if root.join(".git").exists() {
        println!("That is a git checkout: its own source is built, and nothing is unpacked into it.");
        return Ok((root, false));
    }
    // A folder with other things in it gets Starship in a folder of its own.
    if root.is_dir() && !is_install(&root) && std::fs::read_dir(&root)?.next().is_some() {
        root = root.join("Starship");
    }
    if root.is_file() {
        return Err(format!("{} is a file, not a folder: choose a folder for Starship", root.display()).into());
    }
    Ok((root, true))
}

/// A folder Starship was put in before, by setup or as a checkout.
fn is_install(dir: &Path) -> bool {
    is_checkout(dir) || dir.join(MANIFEST).is_file()
}

fn home() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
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

/// What `path` is, as a copy of this game: an error that says why when it is not one.
fn identify(path: &Path) -> Result<Game, String> {
    if path.is_dir() {
        let dir = [path.to_path_buf(), path.join("DATA")]
            .into_iter()
            .find(|dir| dir.join("sys").join("main.dol").is_file() && dir.join("sys").join("boot.bin").is_file())
            .ok_or_else(|| format!("{} is not an extracted game folder (it has no sys/main.dol)", path.display()))?;
        let mut id = [0u8; 6];
        std::fs::File::open(dir.join("sys").join("boot.bin"))
            .and_then(|mut f| f.read_exact(&mut id))
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        require_game(&String::from_utf8_lossy(&id), &path.display().to_string()).map_err(|e| e.to_string())?;
        return Ok(Game::Folder(dir));
    }
    if !path.is_file() {
        return Err(format!("{} was not found", path.display()));
    }
    let mut image = open_image(path).map_err(|e| format!("{} can't be read as a disc image: {e}", path.display()))?;
    let header = DiscHeader::read(image.as_mut()).map_err(|e| format!("{} can't be read as a disc image: {e}", path.display()))?;
    require_game(&header.game_id, &path.display().to_string()).map_err(|e| e.to_string())?;
    Ok(Game::Image(path.to_path_buf()))
}

/// Copies of the game where a player keeps such things: beside this program, in the folder it
/// was started from, and in Downloads, the desktop, Documents and the home folder (not below them).
fn found_games() -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)) {
        places.push(dir);
    }
    places.extend(std::env::current_dir().ok());
    let home = home();
    places.extend(["Downloads", "Desktop", "Documents"].iter().map(|name| home.join(name)));
    places.push(home);
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for place in places {
        if !seen.insert(place.clone()) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&place) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let image = path.is_file()
                && path.extension().and_then(|e| e.to_str()).is_some_and(|e| IMAGE_EXTENSIONS.iter().any(|known| e.eq_ignore_ascii_case(known)));
            let folder = path.is_dir() && (path.join("sys").join("boot.bin").is_file() || path.join("DATA").join("sys").join("boot.bin").is_file());
            if (image || folder) && identify(&path).is_ok() && !found.contains(&path) {
                found.push(path);
            }
        }
    }
    found
}

fn find_game(args: &Args, ask: &Ask, root: &Path) -> AnyResult<Game> {
    let have = root.join("extracted");
    if identify(&have) == Ok(Game::Folder(have.clone())) {
        println!("Your game's files are in {} already.", have.display());
        return Ok(Game::Folder(have));
    }
    if let Some(given) = args.positional.first() {
        let game = identify(&absolute(Path::new(given)))?;
        println!("The game: {given}");
        return Ok(game);
    }
    let found = found_games();
    match found.len() {
        0 => {}
        1 => {
            if ask.yes(&format!("Found your game: {}\nUse it?", found[0].display()), true) {
                return Ok(identify(&found[0])?);
            }
        }
        _ => {
            println!("Found these copies of the game:");
            for (i, path) in found.iter().enumerate() {
                println!("  {}. {}", i + 1, path.display());
            }
            loop {
                let Some(answer) = ask.line("Which one? Type its number (Enter for 1, or 0 for another):") else { return Ok(identify(&found[0])?) };
                match answer.parse::<usize>() {
                    _ if answer.is_empty() => return Ok(identify(&found[0])?),
                    Ok(0) => break,
                    Ok(n) if n <= found.len() => return Ok(identify(&found[n - 1])?),
                    _ => println!("Please type a number from 0 to {}.", found.len()),
                }
            }
        }
    }
    if found.is_empty() {
        say("No copy of the game was found beside this program or in your Downloads, Desktop or Documents.");
    }
    loop {
        let question = "Drag your disc image (ISO, WBFS, CISO, WIA or RVZ) or extracted game folder into this window, then press Enter:";
        let Some(typed) = ask.line(question) else {
            return Err("no copy of the game was found: put your disc image beside this program and run it again, or give it as `sb4 setup <disc image>`".into());
        };
        if typed.is_empty() {
            return Err("setup stopped: no game was given".into());
        }
        match identify(&absolute(Path::new(&unquote(&typed)))) {
            Ok(game) => return Ok(game),
            Err(e) => println!("{e}. Try again, or press Enter alone to stop."),
        }
    }
}

/// The Wii's common key, for an image that keeps the game encrypted (ISO, WBFS, CISO): given,
/// found beside the image or this program (a small file with "key" in its name), or dragged in.
fn key_for(image: &Path, args: &Args, ask: &Ask) -> AnyResult<Option<[u8; 16]>> {
    let mut disc = open_image(image)?;
    let header = DiscHeader::read(disc.as_mut())?;
    if header.encryption_disabled || disc.keeps_decrypted() {
        return Ok(None);
    }
    if let Some(file) = args.flags.get("common-key") {
        return Ok(Some(load_key_file(Path::new(file))?));
    }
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
            {
                println!("The common key: {}", path.display());
                return Ok(Some(key));
            }
        }
    }
    say(
        "This disc image keeps the game encrypted, so reading it needs the Wii's common key, which Starship does not \
         include. (An RVZ or WIA image made with Dolphin needs no key.)",
    );
    loop {
        let Some(typed) = ask.line("Drag the key file (16 bytes, or 32 hex digits in a text file) into this window, then press Enter:") else {
            return Err("this disc image is encrypted and needs the Wii's common key: put the key file beside the image (with \"key\" in its name), or give it as --common-key <file>".into());
        };
        if typed.is_empty() {
            return Err("setup stopped: no common key was given".into());
        }
        match load_key_file(&absolute(Path::new(&unquote(&typed)))) {
            Ok(key) => return Ok(Some(key)),
            Err(e) => println!("That key file can't be used: {e}. Try again, or press Enter alone to stop."),
        }
    }
}

/// Puts the game's files in `<root>/extracted`, from the image or the folder: built in a
/// `.partial` folder first, which becomes `extracted` once whole.
fn put_game(root: &Path, game: &Game, key: Option<&[u8; 16]>) -> AnyResult<PathBuf> {
    let dest = root.join("extracted");
    if *game == Game::Folder(dest.clone()) {
        println!("Already there.");
        return Ok(dest);
    }
    if dest.exists() {
        // Something that is not a whole game folder: kept, under another name.
        let empty = std::fs::read_dir(&dest).is_ok_and(|mut d| d.next().is_none());
        if empty {
            std::fs::remove_dir(&dest)?;
        } else {
            let aside = (1..).map(|n| root.join(format!("extracted.old-{n}"))).find(|p| !p.exists()).expect("a free name");
            std::fs::rename(&dest, &aside)?;
            println!("{} was not a whole game folder: it is kept as {}.", dest.display(), aside.display());
        }
    }
    if let Some(free) = build::free_space_gb(root)
        && free < GAME_GB
    {
        return Err(format!("there is not enough room on the drive: {free:.1} GB free, and the game's files need about {GAME_GB:.0} GB. Free some space and run setup again").into());
    }
    let partial = root.join("extracted.partial");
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

fn tools(ask: &Ask) -> AnyResult<()> {
    #[cfg(windows)]
    windows_build_tools(ask)?;
    #[cfg(target_os = "linux")]
    linux_packages(ask);
    #[cfg(target_os = "macos")]
    mac_packages(ask)?;
    rust(ask)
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

/// Rust, installed by rustup from rust-lang.org where cargo is not found.
fn rust(ask: &Ask) -> AnyResult<()> {
    if build::cargo_found() {
        println!("Rust: found.");
        return Ok(());
    }
    say(
        "Rust, the language Starship is written in, is needed to build it. Its installer, rustup, comes from \
         rust-lang.org and puts Rust in your user folder (about 1 GB).",
    );
    if !ask.install("Install Rust now?") {
        return Err("Rust is needed to build the game: install it from https://rustup.rs and run setup again".into());
    }
    let target = rustup_target().ok_or("rustup has no installer for this system: install Rust from https://rustup.rs and run setup again")?;
    let file = format!("rustup-init{}", std::env::consts::EXE_SUFFIX);
    let url = format!("https://static.rust-lang.org/rustup/dist/{target}/{file}");
    let dir = std::env::temp_dir().join(format!("starship-setup-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let (init, sums) = (dir.join(&file), dir.join(format!("{file}.sha256")));
    println!("Downloading {url} ...");
    let fetched = sb4_kits::net::download_capped(&format!("{url}.sha256"), &sums, 4096).and_then(|()| sb4_kits::net::download_capped(&url, &init, 64 << 20));
    if let Err(e) = fetched {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(format!("{e}\nOr install Rust from https://rustup.rs and run setup again").into());
    }
    let want = std::fs::read_to_string(&sums).ok().and_then(|text| sha256_in(&text));
    let got = {
        use sha2::{Digest, Sha256};
        let bytes = std::fs::read(&init)?;
        Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>()
    };
    if want.as_deref() != Some(got.as_str()) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err("the Rust installer did not match the checksum rust-lang.org gives for it, so it was not run: try again, or install Rust from https://rustup.rs".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&init, std::fs::Permissions::from_mode(0o755))?;
    }
    let status = Command::new(&init).args(["-y", "--profile", "minimal", "--default-toolchain", "stable"]).status();
    let _ = std::fs::remove_dir_all(&dir);
    match status {
        Ok(status) if status.success() => {}
        Ok(status) => return Err(format!("the Rust installer stopped ({status}): install Rust from https://rustup.rs and run setup again").into()),
        Err(e) => return Err(format!("the Rust installer could not start: {e}").into()),
    }
    if !build::cargo_found() {
        return Err("Rust was installed, but its cargo was not found: open a new window and run setup again".into());
    }
    println!("Rust: installed.");
    Ok(())
}

/// Whether Microsoft's C++ build tools (the compiler, the linker and the Windows SDK, which
/// Rust needs on Windows) are installed, as the Visual Studio Installer's vswhere reports.
#[cfg(windows)]
fn msvc_found() -> bool {
    let programs = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"));
    let vswhere = programs.join(r"Microsoft Visual Studio\Installer\vswhere.exe");
    Command::new(vswhere)
        .args(["-latest", "-products", "*", "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "-property", "installationPath"])
        .output()
        .is_ok_and(|out| out.status.success() && !String::from_utf8_lossy(&out.stdout).trim().is_empty())
}

#[cfg(windows)]
fn windows_build_tools(ask: &Ask) -> AnyResult<()> {
    const PAGE: &str = "https://visualstudio.microsoft.com/visual-cpp-build-tools/";
    if msvc_found() {
        println!("Microsoft C++ build tools: found.");
        return Ok(());
    }
    say(
        "The game is compiled with Microsoft's C++ build tools (Visual Studio Build Tools: the compiler, the linker \
         and the Windows SDK, about 5 GB). They are free, under Microsoft's licence, and are installed by Windows' own \
         winget; Windows asks to let the installer make changes.",
    );
    if !ask.install("Install them now?") {
        return Err(format!("the C++ build tools are needed: install Visual Studio Build Tools with \"Desktop development with C++\" from {PAGE}, then run setup again").into());
    }
    if Command::new("winget").arg("--version").stdout(Stdio::null()).status().is_err() {
        return Err(format!("winget is not on this PC: install Visual Studio Build Tools with \"Desktop development with C++\" from {PAGE}, then run setup again").into());
    }
    let workload = "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended";
    for id in ["Microsoft.VisualStudio.2022.BuildTools", "Microsoft.VisualStudio.BuildTools"] {
        let status = Command::new("winget")
            .args(["install", "--id", id, "--exact", "--source", "winget", "--accept-package-agreements", "--accept-source-agreements", "--override", workload])
            .status();
        if msvc_found() {
            println!("Microsoft C++ build tools: installed.");
            return Ok(());
        }
        if let Err(e) = status {
            return Err(format!("winget could not start: {e}").into());
        }
    }
    Err(format!("the C++ build tools were not installed: install Visual Studio Build Tools with \"Desktop development with C++\" from {PAGE}, then run setup again").into())
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn on_path(name: &str) -> Option<PathBuf> {
    build::find_on_path(name, std::env::var_os("PATH").as_deref())
}

/// What the build and the game need from the system's packages, with the command that installs
/// them, run (with sudo) on the player's yes.
#[cfg(target_os = "linux")]
fn linux_packages(ask: &Ask) {
    let library = |name: &str| {
        ["/usr/lib", "/usr/lib64", "/usr/local/lib", "/usr/lib/x86_64-linux-gnu", "/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu", "/lib/aarch64-linux-gnu"]
            .iter()
            .any(|dir| Path::new(dir).join(name).exists())
    };
    let udev = || Command::new("pkg-config").args(["--exists", "libudev"]).status().is_ok_and(|s| s.success());
    let checks: [(&str, bool); 5] = [
        ("a C compiler", on_path("cc").is_some()),
        ("pkg-config", on_path("pkg-config").is_some()),
        ("libudev's development files", udev()),
        ("the Vulkan loader", library("libvulkan.so.1")),
        ("SDL 3", library("libSDL3.so.0")),
    ];
    let missing: Vec<&str> = checks.iter().filter(|(_, there)| !there).map(|(what, _)| *what).collect();
    if missing.is_empty() {
        println!("System packages: found.");
        return;
    }
    println!("Not found: {}.", missing.join(", "));
    type Commands = (&'static str, &'static [&'static str], &'static [&'static str]);
    let manager: Option<Commands> = if on_path("apt-get").is_some() {
        Some(("apt-get", &["install", "-y", "build-essential", "pkg-config", "libudev-dev", "libvulkan1", "mesa-vulkan-drivers"], &["install", "-y", "libsdl3-0"]))
    } else if on_path("dnf").is_some() {
        Some(("dnf", &["install", "-y", "gcc", "pkgconf-pkg-config", "systemd-devel", "vulkan-loader", "mesa-vulkan-drivers"], &["install", "-y", "SDL3"]))
    } else if on_path("pacman").is_some() {
        Some(("pacman", &["-S", "--needed", "--noconfirm", "base-devel", "systemd-libs", "vulkan-icd-loader"], &["-S", "--needed", "--noconfirm", "sdl3"]))
    } else {
        None
    };
    let Some((program, base, sdl)) = manager else {
        say("Install them with your system's packages (README.md, \"Building on Linux\", lists them); the build goes on, and stops if they are needed.");
        return;
    };
    println!("They come with:\n  sudo {program} {}\n  sudo {program} {}", base.join(" "), sdl.join(" "));
    if !ask.install("Run those now? (sudo asks for your password)") {
        say("The build goes on without them, and stops if they are needed.");
        return;
    }
    for args in [base, sdl] {
        let ok = Command::new("sudo").arg(program).args(args).status().is_ok_and(|s| s.success());
        if !ok {
            println!("`sudo {program} {}` did not succeed.", args.join(" "));
        }
    }
    if !library("libSDL3.so.0") {
        say(
            "SDL 3 is still missing (Ubuntu 24.04 and older have no package of it). The game needs SDL 3.2 or newer for its \
             window: build it from https://github.com/libsdl-org/SDL/releases and install it, or put its libSDL3.so.0 \
             beside the game (game/target/release).",
        );
    }
}

/// Apple's command line tools and Homebrew's Vulkan loader, MoltenVK and SDL 3.
#[cfg(target_os = "macos")]
fn mac_packages(ask: &Ask) -> AnyResult<()> {
    let tools = Command::new("xcode-select").arg("-p").output().is_ok_and(|out| out.status.success());
    if !tools {
        say("Apple's command line tools (the compiler and the linker) are needed. macOS now offers to install them: finish that, then run setup again.");
        let _ = Command::new("xcode-select").arg("--install").status();
        return Err("run setup again once Apple's command line tools are installed".into());
    }
    let brew = on_path("brew").or_else(|| ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"].iter().map(PathBuf::from).find(|p| p.is_file()));
    let Some(brew) = brew else {
        say("Homebrew is needed for the Vulkan loader, MoltenVK and SDL 3. Install it as https://brew.sh says, then run setup again.");
        return Err("install Homebrew (https://brew.sh), then run setup again".into());
    };
    let prefix = Command::new(&brew)
        .arg("--prefix")
        .output()
        .ok()
        .map(|out| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| PathBuf::from("/opt/homebrew"));
    let packages = [("vulkan-loader", "libvulkan.1.dylib"), ("molten-vk", "libMoltenVK.dylib"), ("sdl3", "libSDL3.dylib")];
    let missing: Vec<&str> = packages.iter().filter(|(_, lib)| !prefix.join("lib").join(lib).exists()).map(|(name, _)| *name).collect();
    if missing.is_empty() {
        println!("Homebrew's packages: found.");
        return Ok(());
    }
    if ask.install(&format!("Starship needs Homebrew's {}. Install them now (brew install {})?", missing.join(", "), missing.join(" "))) {
        let ok = Command::new(&brew).arg("install").args(&missing).status().is_ok_and(|s| s.success());
        if !ok {
            println!("`brew install {}` did not succeed.", missing.join(" "));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// The source
// ---------------------------------------------------------------------------------------------

/// Whether `rel` stays inside the folder it is joined to.
fn inside(rel: &Path) -> bool {
    rel.components().all(|c| matches!(c, Component::Normal(_)))
}

/// Writes the source this program carries into `root`: files that are the same already are left
/// as they are (so that cargo does not build them again), and the files the last setup wrote that
/// this release no longer has are removed, with folders that are left empty.
fn unpack_source(root: &Path) -> AnyResult<()> {
    let Some(source) = SOURCE else { return Ok(()) };
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(source))?;
    std::fs::create_dir_all(root)?;
    let manifest = root.join(MANIFEST);
    let old: BTreeSet<String> = std::fs::read_to_string(&manifest).map(|text| text.lines().map(str::to_string).collect()).unwrap_or_default();
    let mut new = BTreeSet::new();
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
        new.insert(rel.to_string_lossy().replace('\\', "/"));
    }
    let mut removed = 0;
    for gone in old.difference(&new) {
        let rel = Path::new(gone);
        if !inside(rel) {
            continue;
        }
        let path = root.join(rel);
        if path.is_file() && std::fs::remove_file(&path).is_ok() {
            removed += 1;
            // Folders left empty: an empty crate folder would stop the workspace from loading.
            for dir in path.ancestors().skip(1).take_while(|dir| *dir != root) {
                if std::fs::remove_dir(dir).is_err() {
                    break;
                }
            }
        }
    }
    let list: Vec<&str> = new.iter().map(String::as_str).collect();
    std::fs::write(&manifest, list.join("\n") + "\n")?;
    println!("Written: {written} files ({same} were the same already{}).", if removed > 0 { format!(", {removed} old ones removed") } else { String::new() });
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// At the end
// ---------------------------------------------------------------------------------------------

/// Starship's launcher on the desktop and in the Start menu, as shortcuts made by Windows' own
/// scripting (the paths go in as variables, so that no name needs quoting).
#[cfg(windows)]
fn add_shortcuts(root: &Path) {
    let launcher = root.join("target").join("release").join("sb4-launcher.exe");
    if !launcher.is_file() {
        return;
    }
    // A shortcut named Starship that starts another copy (one put there by hand, say) is left as
    // it is.
    let script = "$shell = New-Object -ComObject WScript.Shell; \
        foreach ($dir in @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop'))) { \
        $path = Join-Path $dir 'Starship.lnk'; \
        if ((Test-Path -LiteralPath $path) -and ($shell.CreateShortcut($path).TargetPath -ne $env:SB4_LAUNCHER)) { Write-Output \"kept $path\"; continue } \
        $link = $shell.CreateShortcut($path); \
        $link.TargetPath = $env:SB4_LAUNCHER; $link.WorkingDirectory = $env:SB4_ROOT; \
        $link.IconLocation = $env:SB4_LAUNCHER + ',0'; $link.Description = 'Starship Launcher'; $link.Save(); \
        Write-Output \"made $path\" }";
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("SB4_LAUNCHER", &launcher)
        .env("SB4_ROOT", root)
        .stdin(Stdio::null())
        .output();
    match output {
        Ok(out) if out.status.success() => {
            for line in String::from_utf8_lossy(&out.stdout).lines() {
                if let Some(path) = line.strip_prefix("made ") {
                    println!("Shortcut: {path}");
                } else if let Some(path) = line.strip_prefix("kept ") {
                    println!("note: {path} starts another copy of Starship, so it was left as it is");
                }
            }
        }
        _ => println!("note: the shortcuts could not be made; start the launcher from {}", launcher.display()),
    }
}

#[cfg(not(windows))]
fn add_shortcuts(_root: &Path) {}

/// Starts the launcher on its own, so that it stays when this program's window closes.
fn start_launcher(launcher: &Path, root: &Path) {
    let mut command = Command::new(launcher);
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
    match command.spawn() {
        Ok(_) => say("The launcher is starting: choose your controls there and press Play."),
        Err(e) => println!("note: the launcher could not be started ({e}); start it from {}", launcher.display()),
    }
}

/// Where a Linux desktop started this program with no terminal (a double-click in a file
/// manager): opens it again in one, so that it can ask its questions. False when none is found.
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
    fn a_folder_that_is_not_the_game_is_told_apart() {
        let dir = std::env::temp_dir().join(format!("sb4-setup-test-{}", std::process::id()));
        let sys = dir.join("game").join("sys");
        std::fs::create_dir_all(&sys).unwrap();
        assert!(identify(&dir.join("game")).unwrap_err().contains("no sys/main.dol"));
        std::fs::write(sys.join("main.dol"), b"").unwrap();
        std::fs::write(sys.join("boot.bin"), b"RMGE01").unwrap();
        assert!(identify(&dir.join("game")).unwrap_err().contains("SB4E01"));
        std::fs::write(sys.join("boot.bin"), b"SB4E01").unwrap();
        assert_eq!(identify(&dir.join("game")), Ok(Game::Folder(dir.join("game"))));
        assert!(identify(&dir.join("missing.iso")).unwrap_err().contains("not found"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
