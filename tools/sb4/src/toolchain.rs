//! A C toolchain of Faceship's own, for a Linux where there is none that works.
//!
//! Building Faceship compiles some C (the disc image readers' bzip2 and lzma, the TLS library's
//! assembly) and links every program with the system's `cc`. A Steam Deck has none: SteamOS is
//! read-only, ships no compiler, no system headers and no development files of the C library,
//! asks for a password nobody set, and loses what pacman puts in at the next update. So setup
//! downloads Zig (its official release from ziglang.org: clang, lld, and the headers and linking
//! stubs of every glibc version in one folder) into `toolchain/` beside the source, which needs
//! no administrator rights and touches nothing of the system, and cargo is told to use it.
//!
//! Zig is not a drop-in `cc`, as `cargo-zigbuild` found: rustc passes `-lgcc_s`, which Zig has no
//! library of (its unwinder is `-lunwind`), and a target that Zig must be told (`-target`, with
//! the glibc version to link against, so that nothing of the system's C library is looked for).
//! Each tool cargo is pointed at is therefore a small script that runs this program as
//! `sb4 zig-wrap <zig> <tool> <arguments>`, which fixes the arguments (response files too, which
//! rustc uses for a long link line) and runs Zig. Cargo is pointed at them by
//! `<checkout>/.cargo/config.toml`, so that everything cargo builds under the folder uses them
//! with nothing set by hand: the launcher, the game, the HD pack builder, and the launcher's own
//! updates later. The block is Faceship's and removable (see [`CONFIG_BEGIN`]).
//!
//! Which program is a C compiler is decided by using it: a tiny program is compiled and linked
//! ([`system_cc_works`]), since SteamOS may have a `cc` that cannot link anything.

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use crate::archive;
use crate::build::command;
use std::path::{Path, PathBuf};

/// The Zig release Faceship builds with: 0.15.2, whose `zig cc` builds Rust's own C dependencies
/// (the same pairing `cargo-zigbuild` is tested with). The files and their SHA-256 are those
/// ziglang.org's own `download/index.json` lists for it.
pub const ZIG_VERSION: &str = "0.15.2";

/// The glibc the programs are linked against: 2.17 is the oldest Rust's standard library runs on, so
/// that the programs run on any glibc newer than that (all the system's own is newer).
pub const GLIBC: &str = "2.17";

/// A Zig release file.
pub struct Pin {
    pub arch: &'static str,
    pub sha256: &'static str,
    /// The size of the download, as ziglang.org lists it.
    pub bytes: u64,
}

pub const PINS: &[Pin] = &[
    Pin { arch: "x86_64", sha256: "02aa270f183da276e5b5920b1dac44a63f1a49e55050ebde3aecc9eb82f93239", bytes: 53_733_924 },
    Pin { arch: "aarch64", sha256: "958ed7d1e00d0ea76590d27666efbf7a932281b3d7ba0c6b01b0ff26498f667f", bytes: 49_471_996 },
];

/// What the toolchain takes on the drive once unpacked, with a margin: in gigabytes.
pub const DISK_GB: f64 = 0.5;

/// What the download is, in megabytes, as setup says it before Install is pressed.
pub fn download_mb() -> u64 {
    pin().map_or(54, |pin| (pin.bytes + 500_000) / 1_000_000)
}

/// The pin for this system's processor.
pub fn pin() -> Option<&'static Pin> {
    PINS.iter().find(|pin| pin.arch == std::env::consts::ARCH)
}

pub fn url(pin: &Pin) -> String {
    format!("https://ziglang.org/download/{ZIG_VERSION}/zig-{}-linux-{ZIG_VERSION}.tar.xz", pin.arch)
}

/// Rust's name for the system's processor and library, which cargo's settings are named by.
pub fn host_triple() -> String {
    format!("{}-unknown-linux-gnu", std::env::consts::ARCH)
}

/// Zig's name for what is built: the processor, Linux, and the glibc to link against.
fn zig_target() -> String {
    format!("{}-linux-gnu.{GLIBC}", std::env::consts::ARCH)
}

/// The tools cargo is pointed at, each a script by this name.
const KINDS: [&str; 4] = ["cc", "c++", "ar", "ranlib"];

/// Where the toolchain is: everything in one folder, which removing leaves nothing of.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub dir: PathBuf,
}

impl Layout {
    pub fn in_checkout(root: &Path) -> Layout {
        Layout { dir: root.join("toolchain") }
    }

    pub fn zig_dir(&self) -> PathBuf {
        self.dir.join(format!("zig-{ZIG_VERSION}"))
    }

    pub fn zig(&self) -> PathBuf {
        self.zig_dir().join("zig")
    }

    pub fn bin(&self) -> PathBuf {
        self.dir.join("bin")
    }

    /// This program's copy that the scripts run (`zig-wrap`).
    pub fn tool(&self) -> PathBuf {
        self.bin().join("faceship-toolchain")
    }

    pub fn script(&self, kind: &str) -> PathBuf {
        self.bin().join(format!("faceship-{}", kind.replace('+', "p")))
    }

    pub fn cache(&self) -> PathBuf {
        self.dir.join("cache")
    }
}

// ---------------------------------------------------------------------------------------------
// The wrappers
// ---------------------------------------------------------------------------------------------

/// `text` as one word of a POSIX shell: in single quotes, so that spaces, brackets and every
/// other character of a folder's name are what they are.
pub fn sh_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// The script cargo runs for one tool.
pub fn script_text(layout: &Layout, kind: &str) -> String {
    format!(
        "#!/bin/sh\n# Written by Faceship's setup: the C toolchain it downloaded (Zig), made to take rustc's and cc's arguments.\nexec {} zig-wrap {} {} \"$@\"\n",
        sh_quote(&layout.tool().to_string_lossy()),
        sh_quote(&layout.zig().to_string_lossy()),
        sh_quote(kind)
    )
}

/// One argument as Zig is to get it: none for what Zig takes no part in, another for what it
/// names differently.
fn mend(arg: &str) -> Option<&str> {
    match arg {
        // Zig has no libgcc_s: its own unwinder, which has the same functions, is libunwind.
        "-lgcc_s" | "-lgcc_eh" => Some("-lunwind"),
        // The compiler's runtime is built in.
        "-lgcc" => None,
        // The target is given to Zig once, by the wrapper, with its glibc.
        arg if arg.starts_with("--target=") => None,
        arg => Some(arg),
    }
}

/// The arguments for Zig from those a compiler or linker was called with.
pub fn mend_args(args: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "-target" {
            args.next();
        } else if let Some(arg) = mend(arg) {
            out.push(arg.to_string());
        }
    }
    out
}

/// The text of a response file (`@file`, which rustc uses when a link line is too long) with the
/// same changes made line by line; none when nothing in it changes.
pub fn mend_response(text: &str) -> Option<String> {
    let mut changed = false;
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        match mend(line) {
            Some(same) if same == line => out.push_str(line),
            Some(other) => {
                changed = true;
                out.push_str(other);
            }
            None => {
                changed = true;
                continue;
            }
        }
        out.push('\n');
    }
    changed.then_some(out)
}

/// The command a wrapped tool runs: Zig's own program and the arguments it gets.
pub fn zig_args(kind: &str, args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    match kind {
        "cc" | "c++" => {
            out.push(kind.to_string());
            out.extend(["-target".to_string(), zig_target()]);
            // Zig turns the undefined-behaviour checks on at no optimisation, which the C of the
            // crates built here (zlib's, bzip2's, the TLS library's) is not written to pass.
            out.push("-fno-sanitize=undefined".to_string());
        }
        other => out.push(other.to_string()),
    }
    out.extend(mend_args(args));
    out
}

/// `sb4 zig-wrap <zig> <tool> <arguments>`: what the scripts run. Returns the exit code.
pub fn wrap(args: &[String]) -> i32 {
    let (Some(zig), Some(kind)) = (args.first(), args.get(1)) else {
        eprintln!("faceship toolchain: usage: zig-wrap <zig> <cc|c++|ar|ranlib> <arguments>");
        return 2;
    };
    let zig = PathBuf::from(zig);
    let layout = Layout { dir: zig.parent().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default() };
    let mut mended = Vec::new();
    let mut made = Vec::new();
    for arg in &args[2..] {
        let rewritten = arg.strip_prefix('@').and_then(|file| {
            let text = std::fs::read_to_string(file).ok()?;
            let new = mend_response(&text)?;
            let path = layout.cache().join(format!("response-{}-{}.txt", std::process::id(), made.len()));
            std::fs::create_dir_all(layout.cache()).ok()?;
            std::fs::write(&path, new).ok()?;
            made.push(path.clone());
            Some(format!("@{}", path.display()))
        });
        mended.push(rewritten.unwrap_or_else(|| arg.clone()));
    }
    let cache = layout.cache();
    let status = std::process::Command::new(&zig)
        .args(zig_args(kind, &mended))
        .env("ZIG_GLOBAL_CACHE_DIR", &cache)
        .env("ZIG_LOCAL_CACHE_DIR", &cache)
        .status();
    for path in made {
        let _ = std::fs::remove_file(path);
    }
    match status {
        Ok(status) => status.code().unwrap_or(1),
        Err(e) => {
            eprintln!("faceship toolchain: Zig ({}) could not be started: {e}", zig.display());
            127
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Cargo's settings
// ---------------------------------------------------------------------------------------------

/// The first and last line of the block this program owns in the checkout's cargo settings.
pub const CONFIG_BEGIN: &str = "# >>> faceship toolchain: written by Faceship's setup; delete these lines to build with the system's compiler";
pub const CONFIG_END: &str = "# <<< faceship toolchain";

/// A string as TOML writes it.
fn toml_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The block of cargo settings that points cargo, its build scripts and the `cc` crate at the
/// toolchain.
pub fn config_block(layout: &Layout, triple: &str) -> String {
    let path = |kind: &str| toml_string(&layout.script(kind).to_string_lossy());
    let env = triple.replace('-', "_");
    format!(
        "{CONFIG_BEGIN}\n[target.{triple}]\nlinker = {cc}\n\n[env]\nCC_{env} = {cc}\nCXX_{env} = {cxx}\nAR_{env} = {ar}\nRANLIB_{env} = {ranlib}\n# The TLS library builds with the C compiler, and needs no CMake.\nAWS_LC_SYS_CMAKE_BUILDER = \"0\"\n{CONFIG_END}\n",
        cc = path("cc"),
        cxx = path("c++"),
        ar = path("ar"),
        ranlib = path("ranlib"),
    )
}

/// `existing` settings without Faceship's block.
pub fn without_block(existing: &str) -> String {
    let (Some(begin), Some(end)) = (existing.find(CONFIG_BEGIN), existing.find(CONFIG_END)) else {
        return existing.to_string();
    };
    if end < begin {
        return existing.to_string();
    }
    let after = &existing[end + CONFIG_END.len()..];
    let mut text = existing[..begin].trim_end().to_string();
    let rest = after.trim_start_matches('\n');
    if !text.is_empty() && !rest.is_empty() {
        text.push('\n');
    }
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(rest);
    text
}

/// The settings file with Faceship's block in it (an older block replaced), or what is wrong:
/// settings of the player's own that already set the linker of this target.
pub fn merge_config(existing: Option<&str>, block: &str, triple: &str) -> Result<String, String> {
    let kept = existing.map(without_block).unwrap_or_default();
    if kept.contains(&format!("[target.{triple}]")) {
        return Err(format!(
            ".cargo/config.toml already has settings of its own for [target.{triple}]: remove them (Faceship's toolchain sets the linker there), or set that linker to a working C compiler and run setup again"
        ));
    }
    let mut text = kept.trim_end().to_string();
    if !text.is_empty() {
        text.push_str("\n\n");
    }
    text.push_str(block);
    Ok(text)
}

fn config_path(root: &Path) -> PathBuf {
    root.join(".cargo").join("config.toml")
}

/// Whether the checkout's cargo settings point at a toolchain.
pub fn configured(root: &Path) -> bool {
    std::fs::read_to_string(config_path(root)).is_ok_and(|text| text.contains(CONFIG_BEGIN))
}

fn write_config(root: &Path, layout: &Layout) -> Result<(), String> {
    let path = config_path(root);
    let existing = std::fs::read_to_string(&path).ok();
    let text = merge_config(existing.as_deref(), &config_block(layout, &host_triple()), &host_triple())?;
    if existing.as_deref() == Some(text.as_str()) {
        return Ok(());
    }
    std::fs::create_dir_all(path.parent().expect("a file has a folder")).map_err(|e| sb4_kits::net::file_error(&path, &e))?;
    std::fs::write(&path, text).map_err(|e| sb4_kits::net::file_error(&path, &e))
}

/// Takes the block away: the system's compiler works (again).
fn remove_config(root: &Path) {
    let path = config_path(root);
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    if !text.contains(CONFIG_BEGIN) {
        return;
    }
    let rest = without_block(&text);
    let _ = if rest.trim().is_empty() { std::fs::remove_file(&path) } else { std::fs::write(&path, rest) };
}

// ---------------------------------------------------------------------------------------------
// What works
// ---------------------------------------------------------------------------------------------

/// The C file that is compiled and linked to see that a compiler works: it needs the C library's
/// headers and its math library, as the dependencies' C does.
const PROBE: &str = "#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n#include <math.h>\nint main(int argc, char **argv) {\n    char *text = malloc(16);\n    strcpy(text, \"ok\");\n    printf(\"%s %f\\n\", text, sqrt((double)argc + 3.0));\n    free(text);\n    return 0;\n}\n";

/// A folder for a probe, made new.
fn probe_dir(label: &str) -> Result<PathBuf, String> {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("faceship-probe-{label}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(dir)
}

/// The last lines a failed program printed, for what is said of it.
pub fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

/// Compiles and links the probe with `cc` (a program name or path), and runs it when it can.
fn try_cc(cc: &std::ffi::OsStr, label: &str) -> Result<(), String> {
    let dir = probe_dir(label)?;
    let result = (|| {
        let source = dir.join("probe.c");
        std::fs::write(&source, PROBE).map_err(|e| e.to_string())?;
        let out = command(cc).arg(&source).arg("-o").arg(dir.join("probe")).args(if cfg!(target_os = "linux") { vec!["-lm", "-lgcc_s"] } else { vec!["-lm"] }).output().map_err(|e| format!("{} could not be started: {e}", cc.to_string_lossy()))?;
        if !out.status.success() {
            return Err(last_lines(&String::from_utf8_lossy(&out.stderr), 6));
        }
        // Running it shows that what was linked can start (a drive that does not allow programs
        // fails here, as the build would later).
        match command(dir.join("probe")).output() {
            Ok(run) if String::from_utf8_lossy(&run.stdout).starts_with("ok") => Ok(()),
            Ok(run) => Err(format!("the test program ran but said {:?}", String::from_utf8_lossy(&run.stdout))),
            Err(e) => Err(format!("the test program was built but could not run: {e}")),
        }
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}


/// Whether the system's `cc` compiles and links a program: decided by doing it. Err says why not.
pub fn system_cc_works() -> Result<(), String> {
    try_cc(std::ffi::OsStr::new("cc"), "system")
}

/// Whether a folder lets programs run from it (a drive can be mounted so that they cannot: an SD
/// card often is), checked by running a script written there.
pub fn allows_programs(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| sb4_kits::net::file_error(dir, &e))?;
    let script = dir.join(format!(".faceship-run-test-{}", std::process::id()));
    std::fs::write(&script, "#!/bin/sh\nexit 0\n").map_err(|e| sb4_kits::net::file_error(&script, &e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700));
    }
    let ran = std::process::Command::new(&script).status();
    let _ = std::fs::remove_file(&script);
    match ran {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("a test program in {} stopped with {status}", dir.display())),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Err(format!(
            "the drive that holds {} does not allow programs to run from it (an SD card or a drive mounted \"noexec\"), and the build runs programs it makes there. Choose a folder on the internal drive (your home folder), or mount the drive so that it allows programs, and run setup again",
            dir.display()
        )),
        Err(e) => Err(format!("a test program could not be run from {}: {e}", dir.display())),
    }
}

// ---------------------------------------------------------------------------------------------
// Installing
// ---------------------------------------------------------------------------------------------

/// Whether the files of the toolchain are all in place, and Zig runs.
fn installed(layout: &Layout) -> bool {
    let zig = layout.zig();
    zig.is_file()
        && layout.tool().is_file()
        && KINDS.iter().all(|kind| layout.script(kind).is_file())
        && command(&zig).arg("version").output().is_ok_and(|out| out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == ZIG_VERSION)
}

/// Writes the scripts and this program's copy that they run.
fn write_wrappers(layout: &Layout) -> Result<(), String> {
    let bin = layout.bin();
    std::fs::create_dir_all(&bin).map_err(|e| sb4_kits::net::file_error(&bin, &e))?;
    let exe = std::env::current_exe().map_err(|e| format!("this program's own file was not found: {e}"))?;
    let tool = layout.tool();
    let part = bin.join("faceship-toolchain.part");
    std::fs::copy(&exe, &part).map_err(|e| sb4_kits::net::file_error(&tool, &e))?;
    make_executable(&part)?;
    std::fs::rename(&part, &tool).map_err(|e| sb4_kits::net::file_error(&tool, &e))?;
    for kind in KINDS {
        let script = layout.script(kind);
        std::fs::write(&script, script_text(layout, kind)).map_err(|e| sb4_kits::net::file_error(&script, &e))?;
        make_executable(&script)?;
    }
    Ok(())
}

fn make_executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    let _ = path;
    Ok(())
}

/// Downloads Zig into the layout, checked against its pin, and unpacks it.
fn fetch_zig(layout: &Layout) -> Result<(), String> {
    let pin = pin().ok_or_else(|| format!("Faceship has no C toolchain for this processor ({}): install a C compiler with your system's packages (README.md, \"Building on Linux\")", std::env::consts::ARCH))?;
    let url = url(pin);
    std::fs::create_dir_all(&layout.dir).map_err(|e| sb4_kits::net::file_error(&layout.dir, &e))?;
    let file = layout.dir.join(format!("zig-{ZIG_VERSION}.tar.xz"));
    let part = layout.dir.join(format!("zig-{ZIG_VERSION}.tar.xz.part"));
    let kept = archive::sha256_file(&file).ok().filter(|sum| sum == pin.sha256);
    if kept.is_none() {
        println!("Downloading Zig {ZIG_VERSION} (about {} MB) from {url} ...", download_mb());
        let _ = std::fs::remove_file(&part);
        sb4_kits::net::download_capped(&url, &part, pin.bytes * 2)?;
        let got = archive::sha256_file(&part).map_err(|e| format!("{}: {e}", part.display()))?;
        if got != pin.sha256 {
            let _ = std::fs::remove_file(&part);
            return Err(format!("the download of Zig has SHA-256 {got}, and ziglang.org lists {}: it was not used. Try again; if it happens again, the file at {url} may have changed, and Faceship needs an update", pin.sha256));
        }
        std::fs::rename(&part, &file).map_err(|e| sb4_kits::net::file_error(&file, &e))?;
    }
    println!("Unpacking Zig (about {DISK_GB} GB on the drive) ...");
    let target = layout.zig_dir();
    let partial = layout.dir.join(format!("zig-{ZIG_VERSION}.partial"));
    let _ = std::fs::remove_dir_all(&partial);
    let _ = std::fs::remove_dir_all(&target);
    let reader = std::fs::File::open(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let unpacked = archive::unpack_tar(liblzma::read::XzDecoder::new(std::io::BufReader::new(reader)), &partial, 1, &|name| !name.starts_with("doc/"));
    let unpacked = match unpacked {
        Ok(done) => done,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&partial);
            // A file that is damaged in a way its checksum did not catch is fetched again next time.
            let _ = std::fs::remove_file(&file);
            return Err(format!("Zig could not be unpacked: {e}. If the drive is full, free some space. If the folder is on an SD card or drive formatted as FAT or exFAT, which cannot hold the links and program files a build needs, choose a folder on the internal drive (your home folder). Then run setup again"));
        }
    };
    std::fs::rename(&partial, &target).map_err(|e| sb4_kits::net::file_error(&target, &e))?;
    let _ = std::fs::remove_file(&file);
    println!("Zig: {} files unpacked.", unpacked.files);
    Ok(())
}

/// What the wrapped compiler does with a program, to know the whole chain works: the same test as
/// for the system's `cc`, through the scripts cargo is pointed at.
fn probe_toolchain(layout: &Layout) -> Result<(), String> {
    try_cc(layout.script("cc").as_os_str(), "zig").map_err(|e| format!("the toolchain was installed but does not build a test program: {e}"))
}

/// Installs the toolchain in the checkout and points cargo at it, or says why not.
pub fn install(root: &Path) -> Result<Layout, String> {
    let layout = Layout::in_checkout(root);
    allows_programs(&layout.dir)?;
    if !installed(&layout) {
        if layout.zig().is_file() {
            println!("The toolchain's files are there; its scripts are written again.");
        } else {
            fetch_zig(&layout)?;
        }
        write_wrappers(&layout)?;
    }
    if !command(layout.zig()).arg("version").output().is_ok_and(|out| out.status.success()) {
        // Unpacked, but not runnable (a damaged unpacking, or another kind of processor): it is
        // taken away so that the next run fetches it again.
        let _ = std::fs::remove_dir_all(layout.zig_dir());
        return Err("Zig was unpacked but does not start on this system: run setup again to fetch it again; if it fails again, install a C compiler with your system's packages (README.md, \"Building on Linux\")".into());
    }
    write_config(root, &layout)?;
    probe_toolchain(&layout)?;
    println!("C toolchain: Zig {ZIG_VERSION} in {}.", layout.dir.display());
    Ok(layout)
}

/// What a build needs of the C toolchain, done before it starts: nothing where the system's `cc`
/// works, else the toolchain (installed if it is not), so that no build begins that cannot link.
pub fn ensure(root: &Path) -> Result<(), String> {
    let layout = Layout::in_checkout(root);
    if configured(root) && installed(&layout) {
        // Written again where the folder was moved.
        return write_config(root, &layout);
    }
    match system_cc_works() {
        Ok(()) => {
            remove_config(root);
            Ok(())
        }
        Err(why) => {
            println!("This system has no working C compiler ({}). Faceship's own toolchain is used.", why.lines().next().unwrap_or("none was found"));
            install(root).map(|_| ())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout { dir: PathBuf::from("/run/media/deck/SD1/Backups/Recomps/Super Mario Galaxy 2 (Faceship)/Faceship's [files]/toolchain") }
    }

    #[test]
    fn rustcs_arguments_are_made_ones_zig_takes() {
        let args: Vec<String> = ["-m64", "obj.o", "-Wl,--as-needed", "-lgcc_s", "-lutil", "--target=x86_64-unknown-linux-gnu", "-target", "x86_64-linux-gnu", "-lgcc", "-lc"].map(String::from).to_vec();
        assert_eq!(mend_args(&args), ["-m64", "obj.o", "-Wl,--as-needed", "-lunwind", "-lutil", "-lc"]);
        let cc = zig_args("cc", &["a.c".to_string(), "-c".to_string()]);
        assert_eq!(cc[..3], ["cc".to_string(), "-target".to_string(), format!("{}-linux-gnu.{GLIBC}", std::env::consts::ARCH)]);
        assert!(cc.contains(&"-fno-sanitize=undefined".to_string()) && cc.ends_with(&["a.c".to_string(), "-c".to_string()]));
        assert_eq!(zig_args("ar", &["cq".to_string(), "lib.a".to_string()]), ["ar", "cq", "lib.a"]);
    }

    #[test]
    fn a_response_file_is_mended_line_by_line_and_left_alone_when_nothing_changes() {
        assert_eq!(mend_response("-m64\nobj one.o\n-lgcc_s\n--target=x\n-lc\n").unwrap(), "-m64\nobj one.o\n-lunwind\n-lc\n");
        assert_eq!(mend_response("-m64\nobj.o\n-lc\n"), None);
    }

    #[test]
    fn a_folder_with_spaces_brackets_and_quotes_in_its_name_is_one_word_in_the_script() {
        assert_eq!(sh_quote("a b (c) [d]"), "'a b (c) [d]'");
        assert_eq!(sh_quote("it's"), "'it'\\''s'");
        let text = script_text(&layout(), "c++");
        assert!(text.starts_with("#!/bin/sh\n"));
        assert!(text.contains(&format!("exec {} zig-wrap {} 'c++'", sh_quote(&layout().tool().to_string_lossy()), sh_quote(&layout().zig().to_string_lossy()))));
        assert!(text.contains("Faceship'\\''s [files]"));
        assert!(text.trim_end().ends_with("'c++' \"$@\""));
        assert_eq!(layout().script("c++").file_name().unwrap(), "faceship-cpp");
    }

    #[test]
    fn the_cargo_block_names_the_linker_and_the_c_tools_of_the_target() {
        let block = config_block(&layout(), "x86_64-unknown-linux-gnu");
        assert!(block.starts_with(CONFIG_BEGIN) && block.trim_end().ends_with(CONFIG_END));
        assert!(block.contains(&format!("[target.x86_64-unknown-linux-gnu]\nlinker = {}", toml_string(&layout().script("cc").to_string_lossy()))));
        for key in ["CC_x86_64_unknown_linux_gnu", "CXX_x86_64_unknown_linux_gnu", "AR_x86_64_unknown_linux_gnu", "RANLIB_x86_64_unknown_linux_gnu"] {
            assert!(block.contains(&format!("{key} = ")), "{key}");
        }
        assert!(block.contains("AWS_LC_SYS_CMAKE_BUILDER = \"0\""));
        // The text is valid TOML in the parts that matter: quoted strings with backslashes escaped.
        assert_eq!(toml_string("a\\b\"c"), "\"a\\\\b\\\"c\"");
    }

    #[test]
    fn the_block_is_added_replaced_and_removed_and_the_players_own_settings_stay() {
        let triple = "x86_64-unknown-linux-gnu";
        let block = config_block(&layout(), triple);
        let first = merge_config(None, &block, triple).unwrap();
        assert_eq!(first, block);
        // Run again: the same file.
        assert_eq!(merge_config(Some(&first), &block, triple).unwrap(), first);
        let own = "[build]\njobs = 4\n";
        let mixed = merge_config(Some(own), &block, triple).unwrap();
        assert!(mixed.starts_with("[build]\njobs = 4\n\n# >>> faceship"));
        let moved = Layout { dir: PathBuf::from("/other/toolchain") };
        let again = merge_config(Some(&mixed), &config_block(&moved, triple), triple).unwrap();
        assert!(again.contains(&moved.script("cc").to_string_lossy().replace('\\', "\\\\")) && !again.contains("Faceship's [files]") && again.starts_with("[build]\njobs = 4\n"));
        assert_eq!(without_block(&mixed).trim(), "[build]\njobs = 4");
        assert_eq!(without_block(&first), "");
        assert_eq!(without_block("[build]\n"), "[build]\n");
        // A linker the player set for this target is not overridden silently.
        let theirs = "[target.x86_64-unknown-linux-gnu]\nlinker = \"clang\"\n";
        assert!(merge_config(Some(theirs), &block, triple).unwrap_err().contains("already has settings"));
    }

    #[test]
    fn the_pins_are_ziglang_orgs_and_the_bootstrap_script_has_the_same() {
        for pin in PINS {
            assert_eq!(pin.sha256.len(), 64);
            assert!(pin.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(url(pin).ends_with(&format!("zig-{}-linux-{ZIG_VERSION}.tar.xz", pin.arch)));
        }
        let script = include_str!("../../../sb4.sh");
        for pin in PINS {
            assert!(script.contains(pin.sha256), "sb4.sh lacks the pin for {}", pin.arch);
        }
        assert!(script.contains(&format!("ZIG_VERSION={ZIG_VERSION}")) && script.contains(&format!("GLIBC={GLIBC}")));
    }

    #[test]
    fn the_last_lines_that_matter_are_kept() {
        assert_eq!(last_lines("a\n\nb\nc\nd\n", 2), "c\nd");
        assert_eq!(last_lines("", 3), "");
    }
}
