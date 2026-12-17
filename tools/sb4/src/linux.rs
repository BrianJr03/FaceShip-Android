//! What setup finds on a Linux, and what it does about it.
//!
//! A Steam Deck is the system this was written for: SteamOS is Arch-based but read-only, has no
//! password set by default, ships no C compiler, no system headers and no development files of
//! the C library, and an update wipes whatever pacman put in. So nothing that building needs is
//! asked of the system's packages: the C toolchain (`toolchain.rs`) and SDL 3 (`libs.rs`) are
//! downloaded into Faceship's own folder, with no administrator rights. The system's packages
//! are used only for what cannot be had otherwise (the Vulkan loader), and only on a system
//! where they can be installed and are kept: not on SteamOS, and only with a password that can
//! be given (root, sudo at a terminal, or the desktop's own password window, pkexec).
//!
//! The decision is a plain function of the facts ([`plan`]), tested here with a Steam Deck, an
//! Ubuntu 24.04 and an Arch with no `base-devel`; [`gather`] finds the facts on the real system.

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use crate::toolchain::sh_quote;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manager {
    Apt,
    Dnf,
    Pacman,
}

/// How the password can be given: not at all (root needs none), at a terminal, or in the
/// desktop's own window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elevate {
    Root,
    Sudo,
    Pkexec,
}

/// A library the system's packages can give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Vulkan,
    Sdl,
}

impl Want {
    pub fn name(self) -> &'static str {
        match self {
            Want::Vulkan => "the Vulkan loader",
            Want::Sdl => "SDL 3",
        }
    }
}

/// What was found.
#[derive(Clone, Debug)]
pub struct Facts {
    pub steamos: bool,
    /// A system whose files cannot be written (SteamOS, an image-based Fedora): packages put in
    /// are lost, or cannot be put in.
    pub immutable: bool,
    /// Whether a C compiler compiles and links a program (the reason it does not, if not).
    pub compiler: Result<(), String>,
    pub vulkan: bool,
    pub sdl: bool,
    pub manager: Option<Manager>,
    pub elevate: Option<Elevate>,
    /// Faceship has a toolchain and an SDL download for this processor.
    pub supported_processor: bool,
}

/// What is to be done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The C toolchain is downloaded.
    pub toolchain: bool,
    /// SDL 3 is downloaded, unless a package gives it first.
    pub sdl: bool,
    /// The system's packages, each library with its own command (a package one system lacks does
    /// not stop the other), run with the password.
    pub packages: Vec<(Want, Vec<String>)>,
    pub elevate: Option<Elevate>,
    /// What the player is told before pressing Install.
    pub notes: Vec<String>,
}

/// `ID=steamos` and its kin, from `/etc/os-release`.
pub fn os_release_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix('=')?;
        Some(value.trim().trim_matches(['"', '\'']).to_string())
    })
}

pub fn is_steamos(os_release: &str) -> bool {
    os_release_value(os_release, "ID").is_some_and(|id| id == "steamos" || id == "holo")
}

/// Systems whose system files are read-only: SteamOS, and those that boot an image (Fedora's
/// Silverblue and Kinoite, Bazzite, ChimeraOS).
pub fn is_immutable(os_release: &str, booted_from_image: bool) -> bool {
    let id = os_release_value(os_release, "ID").unwrap_or_default();
    let variant = os_release_value(os_release, "VARIANT_ID").unwrap_or_default();
    is_steamos(os_release) || booted_from_image || ["bazzite", "chimeraos"].contains(&id.as_str()) || ["silverblue", "kinoite", "sericea", "onyx", "coreos", "iot"].contains(&variant.as_str())
}

/// The package that gives `want`, as `manager` names it.
pub fn packages(manager: Manager, want: Want) -> &'static [&'static str] {
    match (manager, want) {
        (Manager::Apt, Want::Vulkan) => &["libvulkan1", "mesa-vulkan-drivers"],
        (Manager::Apt, Want::Sdl) => &["libsdl3-0"],
        (Manager::Dnf, Want::Vulkan) => &["vulkan-loader", "mesa-vulkan-drivers"],
        (Manager::Dnf, Want::Sdl) => &["SDL3"],
        (Manager::Pacman, Want::Vulkan) => &["vulkan-icd-loader"],
        (Manager::Pacman, Want::Sdl) => &["sdl3"],
    }
}

/// The command that installs `want`: the program, then its arguments.
pub fn command(manager: Manager, want: Want) -> Vec<String> {
    let (program, flags): (&str, &[&str]) = match manager {
        Manager::Apt => ("apt-get", &["install", "-y"]),
        Manager::Dnf => ("dnf", &["install", "-y"]),
        Manager::Pacman => ("pacman", &["-S", "--needed", "--noconfirm"]),
    };
    std::iter::once(program).chain(flags.iter().copied()).chain(packages(manager, want).iter().copied()).map(String::from).collect()
}

/// The command as one line of a shell, to say to the player or to give `pkexec` once for all.
pub fn shell_line(command: &[String]) -> String {
    command.iter().map(|word| if word.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.=+".contains(&b)) { word.clone() } else { sh_quote(word) }).collect::<Vec<_>>().join(" ")
}

/// The decision, from the facts.
pub fn plan(facts: &Facts) -> Plan {
    let mut notes = Vec::new();
    if facts.steamos {
        notes.push("This is SteamOS. Its system files are read-only and an update wipes what is put into them, so nothing is installed into the system: what building needs is downloaded into Faceship's own folder, and no password is asked.".to_string());
    } else if facts.immutable {
        notes.push("This system's files are read-only (it boots from an image), so nothing is installed into the system: what building needs is downloaded into Faceship's own folder, and no password is asked.".to_string());
    }
    let toolchain = facts.compiler.is_err();
    if let Err(why) = &facts.compiler {
        let why = why.lines().next().filter(|line| !line.is_empty()).unwrap_or("none was found");
        let size = format!("about {} MB, {:.1} GB on the drive", crate::toolchain::download_mb(), crate::toolchain::DISK_GB);
        if facts.supported_processor {
            notes.push(format!("No C compiler that works ({why}). Faceship downloads its own, Zig {} from ziglang.org ({size}), into its folder: no password is needed.", crate::toolchain::ZIG_VERSION));
        } else {
            notes.push(format!("No C compiler that works ({why}), and Faceship has no toolchain of its own for this processor: install one with your system's packages (README.md, \"Building on Linux\")."));
        }
    }
    let mut wanted = Vec::new();
    if !facts.vulkan {
        wanted.push(Want::Vulkan);
    }
    if !facts.sdl {
        wanted.push(Want::Sdl);
    }
    let may_install = !facts.immutable && facts.manager.is_some() && facts.elevate.is_some();
    let packages: Vec<(Want, Vec<String>)> = match facts.manager.filter(|_| may_install) {
        Some(manager) => wanted.iter().map(|want| (*want, command(manager, *want))).collect(),
        None => Vec::new(),
    };
    let sdl = !facts.sdl && facts.supported_processor;
    if sdl {
        notes.push("SDL 3 is not installed (3.2 or newer is needed). Faceship takes Debian's build of it (under 1 MB), unpacks it beside the programs, and needs no password.".to_string());
    }
    if !facts.vulkan {
        if packages.is_empty() {
            notes.push("The Vulkan loader (libvulkan.so.1) is not installed, and cannot be installed from here. Building does not need it, but the game does not start without it: install it with your system's packages (README.md, \"Building on Linux\").".to_string());
        } else {
            notes.push("The Vulkan loader (libvulkan.so.1) is not installed. It comes from your system's packages, with your password. If that is not given, the build goes on, and the game does not start until it is installed.".to_string());
        }
    }
    Plan { toolchain, sdl, packages, elevate: facts.elevate, notes }
}

/// Finds the facts on this system.
#[cfg(target_os = "linux")]
pub fn gather() -> Facts {
    use crate::build::{command, find_on_path, on_a_terminal};
    let os_release = std::fs::read_to_string("/etc/os-release").or_else(|_| std::fs::read_to_string("/usr/lib/os-release")).unwrap_or_default();
    let on = |name: &str| find_on_path(name, std::env::var_os("PATH").as_deref()).is_some();
    let manager = if on("apt-get") {
        Some(Manager::Apt)
    } else if on("dnf") {
        Some(Manager::Dnf)
    } else if on("pacman") {
        Some(Manager::Pacman)
    } else {
        None
    };
    let root = command("id").arg("-u").output().is_ok_and(|out| String::from_utf8_lossy(&out.stdout).trim() == "0");
    let sudo_without_a_password = on("sudo") && command("sudo").args(["-n", "true"]).output().is_ok_and(|out| out.status.success());
    let elevate = if root {
        Some(Elevate::Root)
    } else if on("sudo") && (on_a_terminal() || sudo_without_a_password) {
        Some(Elevate::Sudo)
    } else if on("pkexec") {
        Some(Elevate::Pkexec)
    } else {
        None
    };
    Facts {
        steamos: is_steamos(&os_release),
        immutable: is_immutable(&os_release, std::path::Path::new("/run/ostree-booted").exists()),
        compiler: crate::toolchain::system_cc_works(),
        vulkan: crate::libs::system_has("libvulkan.so.1"),
        sdl: crate::libs::system_sdl_version().is_some_and(|version| version >= crate::libs::SDL_OLDEST),
        manager,
        elevate,
        supported_processor: crate::toolchain::pin().is_some(),
    }
}

/// Runs the package commands of a plan; the names of what could not be installed (the password
/// was refused, there is no such package, no network).
#[cfg(target_os = "linux")]
pub fn run_packages(commands: &[(Want, Vec<String>)], elevate: Elevate) -> Vec<&'static str> {
    use crate::build::{command, on_a_terminal};
    let mut failed = Vec::new();
    if elevate == Elevate::Pkexec || (elevate == Elevate::Sudo && !on_a_terminal()) {
        // No terminal for a password to be typed in (setup's window): the desktop asks in a
        // window of its own, once for all of them.
        let script = commands.iter().map(|(_, args)| shell_line(args)).collect::<Vec<_>>().join("; ");
        println!("Asking for your password in the desktop's own window ...");
        let ok = command("pkexec").args(["sh", "-c", &script]).status().is_ok_and(|status| status.success());
        if !ok {
            println!("`{script}` did not succeed (a refused or cancelled password, or a package this system does not have).");
            failed.extend(commands.iter().map(|(want, _)| want.name()));
        }
        return failed;
    }
    for (want, args) in commands {
        let mut run = if elevate == Elevate::Root {
            command(&args[0])
        } else {
            let mut sudo = command("sudo");
            sudo.arg(&args[0]);
            sudo
        };
        let ok = run.args(&args[1..]).status().is_ok_and(|status| status.success());
        if !ok {
            println!("`{}` did not succeed.", shell_line(args));
            failed.push(want.name());
        }
    }
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEAMOS: &str = "NAME=\"SteamOS\"\nPRETTY_NAME=\"SteamOS\"\nID=steamos\nID_LIKE=arch\nVARIANT_ID=steamdeck\n";
    const UBUNTU: &str = "PRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\nNAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\nID=ubuntu\nID_LIKE=debian\n";
    const ARCH: &str = "NAME=\"Arch Linux\"\nID=arch\n";

    fn facts(os: &str) -> Facts {
        Facts {
            steamos: is_steamos(os),
            immutable: is_immutable(os, false),
            compiler: Ok(()),
            vulkan: true,
            sdl: true,
            manager: None,
            elevate: None,
            supported_processor: true,
        }
    }

    #[test]
    fn steamos_is_known_by_its_release_file_and_so_are_the_image_based_systems() {
        assert!(is_steamos(STEAMOS) && !is_steamos(ARCH) && !is_steamos(UBUNTU));
        assert!(is_immutable(STEAMOS, false) && !is_immutable(ARCH, false) && is_immutable(UBUNTU, true));
        assert!(is_immutable("ID=fedora\nVARIANT_ID=silverblue\n", false));
        assert_eq!(os_release_value(UBUNTU, "VERSION_ID").as_deref(), Some("24.04"));
    }

    #[test]
    fn a_steam_deck_downloads_everything_and_is_never_asked_for_a_password() {
        // The report: no compiler that works, SDL 3 and the Vulkan loader there, pacman refused.
        let deck = Facts { compiler: Err("cc: No such file or directory".into()), manager: Some(Manager::Pacman), elevate: Some(Elevate::Pkexec), ..facts(STEAMOS) };
        let got = plan(&deck);
        assert!(got.toolchain && !got.sdl && got.packages.is_empty());
        assert!(got.notes[0].starts_with("This is SteamOS") && got.notes[0].contains("no password"));
        assert!(got.notes.iter().any(|note| note.contains("downloads its own")));
        // Even with the Vulkan loader missing, SteamOS is not written to.
        let without = Facts { vulkan: false, ..deck };
        assert!(plan(&without).packages.is_empty());
        assert!(plan(&without).notes.iter().any(|note| note.contains("cannot be installed from here")));
    }


    #[test]
    fn an_ubuntu_24_04_downloads_the_toolchain_and_sdl_and_asks_for_the_loader_alone() {
        let ubuntu = Facts { compiler: Err("cc not found".into()), vulkan: false, sdl: false, manager: Some(Manager::Apt), elevate: Some(Elevate::Sudo), ..facts(UBUNTU) };
        let got = plan(&ubuntu);
        assert!(got.toolchain && got.sdl);
        // The system's SDL package is tried too (a newer Ubuntu has one), each with its own command.
        let wants: Vec<Want> = got.packages.iter().map(|(want, _)| *want).collect();
        assert_eq!(wants, [Want::Vulkan, Want::Sdl]);
        assert_eq!(got.packages[0].1, ["apt-get", "install", "-y", "libvulkan1", "mesa-vulkan-drivers"]);
    }

    #[test]
    fn an_arch_with_no_base_devel_gets_the_toolchain_and_keeps_what_it_has() {
        let arch = Facts { compiler: Err("cc: command not found".into()), manager: Some(Manager::Pacman), elevate: Some(Elevate::Sudo), ..facts(ARCH) };
        let got = plan(&arch);
        assert!(got.toolchain && !got.sdl && got.packages.is_empty());
        // Nothing missing, no system package asked for.
        assert_eq!(command(Manager::Pacman, Want::Sdl), ["pacman", "-S", "--needed", "--noconfirm", "sdl3"]);
    }

    #[test]
    fn a_system_with_a_working_compiler_and_libraries_needs_nothing() {
        let ready = Facts { manager: Some(Manager::Dnf), elevate: Some(Elevate::Sudo), ..facts(ARCH) };
        assert_eq!(plan(&ready), Plan { toolchain: false, sdl: false, packages: Vec::new(), elevate: Some(Elevate::Sudo), notes: Vec::new() });
    }

    #[test]
    fn no_way_to_give_a_password_means_no_package_is_offered() {
        let nobody = Facts { vulkan: false, manager: Some(Manager::Apt), elevate: None, ..facts(UBUNTU) };
        let got = plan(&nobody);
        assert!(got.packages.is_empty());
        assert!(got.notes.iter().any(|note| note.contains("cannot be installed from here")));
    }

    #[test]
    fn commands_are_said_as_a_shell_takes_them() {
        assert_eq!(shell_line(&command(Manager::Dnf, Want::Vulkan)), "dnf install -y vulkan-loader mesa-vulkan-drivers");
        assert_eq!(shell_line(&["a b".to_string(), "it's".to_string()]), "'a b' 'it'\\''s'");
    }
}
