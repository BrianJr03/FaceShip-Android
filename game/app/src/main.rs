//! The game executable: loads the game's code and boot state into guest memory, installs the
//! console layer, and runs the recompiled entry point.

mod hooks;
mod remote;
mod removed;

use sb4_dol::Dol;
use sb4_hw::{GuestOs, Paths, boot};
use sb4_runtime::{Mem, install_functions};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Guest calls nest as host calls, so the guest's first thread gets a deep host stack.
const MAIN_THREAD_STACK: usize = 256 << 20;

/// Guest OS routines the runtime calls into, for SB4E01.
const GUEST_OS: GuestOs = GuestOs { dispatch_interrupt: 0x805b_9ea0, decrementer_callback: 0x805b_4670 };

struct Options {
    /// `--disc`: the folder holding the game's `sys` and `files` (found when not given).
    disc: Option<PathBuf>,
    /// `--nand`: the console's internal storage (found when not given).
    nand: Option<PathBuf>,
    /// Stop after this many seconds and print where the guest is (for development).
    timeout: Option<u64>,
    verbosity: u32,
    /// Run without a window: draws are parsed but not rendered.
    headless: bool,
    /// `--mute`: play no sound. Runs without a window or with scripted presses or pointing are silent too,
    /// unless `--sound` asks for sound in a scripted run.
    mute: bool,
    sound: bool,
    /// Development aid: write the game's sound to this WAV file (whether or not it plays).
    dump_audio: Option<PathBuf>,
    render: sb4_render::Settings,
    vk_validation: bool,
    /// The launcher's settings file; the default location when not given.
    settings: Option<PathBuf>,
    /// Development aid: Wii Remote buttons to press, and when.
    presses: Vec<(When, u32)>,
    /// Development aid: where the remote points (picture coordinates) from a frame on.
    points: Vec<(u64, [f32; 2])>,
    /// Development aid: print the graphics commands of these frames.
    trace_gx: Option<std::ops::RangeInclusive<u64>>,
}

/// When a scripted press happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum When {
    /// This long after start.
    After(Duration),
    /// When this frame is shown (numbered as frame dumps are). Unlike a time, this lands at the
    /// same point in the game from run to run, however fast the run goes.
    Frame(u64),
}

fn parse_options() -> Result<Options, String> {
    let mut options = Options {
        disc: None,
        nand: None,
        timeout: None,
        verbosity: 1,
        headless: false,
        mute: false,
        sound: false,
        dump_audio: None,
        render: sb4_render::Settings { scale: 3, vsync: false, dump: None },
        vk_validation: false,
        settings: None,
        presses: Vec::new(),
        points: Vec::new(),
        trace_gx: None,
    };
    let (mut dump_every, mut dump_from) = (60, 0);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--disc" => options.disc = Some(PathBuf::from(value()?)),
            "--nand" => options.nand = Some(PathBuf::from(value()?)),
            "--timeout" => options.timeout = Some(value()?.parse().map_err(|_| "--timeout takes seconds".to_string())?),
            "--settings" => options.settings = Some(PathBuf::from(value()?)),
            "--press" => options.presses.push(parse_press(&value()?)?),
            "--point" => options.points.push(parse_point(&value()?)?),
            "--headless" => options.headless = true,
            "--mute" => options.mute = true,
            "--sound" => options.sound = true,
            "--dump-audio" => options.dump_audio = Some(PathBuf::from(value()?)),
            "--scale" => {
                options.render.scale = value()?.parse().map_err(|_| "--scale takes a whole number from 1 to 8".to_string())?
            }
            "--vsync" => options.render.vsync = true,
            "--dump-frames" => {
                options.render.dump = Some(sb4_render::Dump { dir: PathBuf::from(value()?), every: 0, from: 0 })
            }
            "--dump-every" => dump_every = value()?.parse().map_err(|_| "--dump-every takes a frame count".to_string())?,
            "--dump-from" => dump_from = value()?.parse().map_err(|_| "--dump-from takes a frame number".to_string())?,
            "--vk-validation" => options.vk_validation = true,
            "--trace-gx" => options.trace_gx = Some(parse_frames(&value()?)?),
            "-v" => options.verbosity = 2,
            "-vv" => options.verbosity = 3,
            "-q" => options.verbosity = 0,
            other => return Err(format!("unknown option {other}")),
        }
    }
    if let Some(dump) = options.render.dump.as_mut() {
        dump.every = dump_every.max(1);
        dump.from = dump_from;
    }
    // Without a window no frame is shown, so these would silently do nothing.
    if options.headless {
        if options.trace_gx.is_some() || options.render.dump.is_some() {
            return Err("--trace-gx and --dump-frames need the window: leave out --headless".into());
        }
        if options.presses.iter().any(|(when, _)| matches!(when, When::Frame(_))) {
            return Err("presses at a frame (<button>@f<frame>) need the window: leave out --headless".into());
        }
        if !options.points.is_empty() {
            return Err("--point needs the window: leave out --headless".into());
        }
    }
    Ok(options)
}

/// `<frame>` or `<first>-<last>`, frames counting from 1.
fn parse_frames(text: &str) -> Result<std::ops::RangeInclusive<u64>, String> {
    let bad = || format!("--trace-gx takes a frame or a range of frames like 600-602, not {text}");
    let (first, last) = text.split_once('-').unwrap_or((text, text));
    let (first, last): (u64, u64) = (first.parse().map_err(|_| bad())?, last.parse().map_err(|_| bad())?);
    if first == 0 || last < first {
        return Err(bad());
    }
    Ok(first..=last)
}

/// `<button>@<seconds>` or `<button>@f<frame>`, e.g. `A@3.5` or `A@f3600`.
fn parse_press(text: &str) -> Result<(When, u32), String> {
    use sb4_input::button;
    let bad = || {
        format!(
            "--press takes <button>@<seconds> or <button>@f<frame> with a button of A B 1 2 + - UP DOWN LEFT RIGHT Z C, not {text}"
        )
    };
    let (name, at) = text.split_once('@').ok_or_else(bad)?;
    let bit = match name.to_ascii_uppercase().as_str() {
        "A" => button::A,
        "B" => button::B,
        "1" => button::ONE,
        "2" => button::TWO,
        "+" | "PLUS" => button::PLUS,
        "-" | "MINUS" => button::MINUS,
        "UP" => button::UP,
        "DOWN" => button::DOWN,
        "LEFT" => button::LEFT,
        "RIGHT" => button::RIGHT,
        "Z" => button::Z,
        "C" => button::C,
        _ => return Err(bad()),
    };
    let when = match at.strip_prefix(['f', 'F']) {
        Some(frame) => When::Frame(frame.parse().map_err(|_| bad())?),
        // A time from now: not negative, not NaN, and one a Duration can hold.
        None => When::After(at.parse().ok().and_then(|s: f64| Duration::try_from_secs_f64(s).ok()).ok_or_else(bad)?),
    };
    Ok((when, bit))
}

/// `<x>,<y>@f<frame>`: from that frame on, the remote points at (x, y), each from -1 to 1 across
/// the picture (x to the right, y down).
fn parse_point(text: &str) -> Result<(u64, [f32; 2]), String> {
    let bad = || format!("--point takes <x>,<y>@f<frame> with x and y from -1 to 1 (x right, y down), not {text}");
    let (at, frame) = text.split_once('@').ok_or_else(bad)?;
    let frame = frame.strip_prefix(['f', 'F']).and_then(|f| f.parse().ok()).ok_or_else(bad)?;
    let (x, y) = at.split_once(',').ok_or_else(bad)?;
    let coord = |v: &str| v.trim().parse::<f32>().ok().filter(|v| (-1.0..=1.0).contains(v)).ok_or_else(bad);
    Ok((frame, [coord(x)?, coord(y)?]))
}

/// Points the scripted remote where `points` say when their frames are shown.
fn script_points(points: &[(u64, [f32; 2])], shown: Arc<AtomicU64>) {
    let mut points = points.to_vec();
    points.sort_by_key(|&(frame, _)| frame);
    std::thread::spawn(move || {
        for (frame, at) in points {
            while shown.load(Ordering::Relaxed) < frame {
                std::thread::sleep(Duration::from_millis(1));
            }
            sb4_input::point(Some(at));
            eprintln!("[input] scripted pointer at {},{} from frame {frame}", at[0], at[1]);
        }
    });
}

/// Presses the scripted buttons when their time or frame comes. `shown` is the number of the
/// last frame shown.
fn script_presses(presses: &[(When, u32)], shown: Arc<AtomicU64>) {
    let mut presses = presses.to_vec();
    presses.sort();
    // Buttons given the same time go in one tap, so the game sees them in the same frame.
    let mut taps: Vec<(When, u32)> = Vec::new();
    for (when, bit) in presses {
        match taps.last_mut() {
            Some((last, bits)) if *last == when => *bits |= bit,
            _ => taps.push((when, bit)),
        }
    }
    let (timed, framed): (Vec<_>, Vec<_>) = taps.into_iter().partition(|(when, _)| matches!(when, When::After(_)));
    if !timed.is_empty() {
        std::thread::spawn(move || {
            let start = std::time::Instant::now();
            for (when, bits) in timed {
                let When::After(at) = when else { continue };
                std::thread::sleep(at.saturating_sub(start.elapsed()));
                sb4_input::tap(bits);
                eprintln!("[input] scripted press at {} s", at.as_secs_f64());
            }
        });
    }
    if !framed.is_empty() {
        std::thread::spawn(move || {
            for (when, bits) in framed {
                let When::Frame(frame) = when else { continue };
                while shown.load(Ordering::Relaxed) < frame {
                    std::thread::sleep(Duration::from_millis(1));
                }
                sb4_input::tap(bits);
                eprintln!("[input] scripted press at frame {frame}");
            }
        });
    }
}

fn on_attention() {
    eprintln!("stopping after the requested time");
    sb4_render::exit(2);
}

/// The folder holding the game's `sys` and `files` within `dir`: `dir` itself, its `DATA` (a
/// Dolphin extraction), or, for a `files` folder, its parent. The launcher accepts the same.
fn game_files_in(dir: &Path) -> Option<PathBuf> {
    let mut bases = vec![dir.to_path_buf(), dir.join("DATA")];
    if dir.file_name().is_some_and(|name| name.eq_ignore_ascii_case("files")) {
        bases.extend(dir.parent().map(Path::to_path_buf));
    }
    bases.into_iter().find(|base| base.join("sys").join("main.dol").is_file())
}

/// The game workspace this program was built in (`<checkout>/game`, the program being
/// `game/target/<profile>/sb4-game.exe`), when it runs from there.
fn checkout_game_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let game = exe.parent()?.parent()?.parent()?;
    (game.join("app").is_dir() && game.join("Cargo.toml").is_file()).then(|| game.to_path_buf())
}

/// Where the game's files are: `--disc`, else the game folder chosen in the launcher, else
/// `extracted/` in this checkout, else `../extracted` from the working folder. The launcher
/// starts the game from the program's own folder, so the working folder alone is not enough.
fn find_disc(given: Option<&Path>, game: &sb4_settings::GameSettings) -> Result<PathBuf, String> {
    if let Some(dir) = given {
        return Ok(game_files_in(dir).unwrap_or_else(|| dir.to_path_buf()));
    }
    let mut places = Vec::new();
    let mut image_only = false;
    match game.source() {
        Some(sb4_settings::GameSource::Extracted(dir)) => places.push(dir),
        Some(sb4_settings::GameSource::Disc { .. }) => image_only = true,
        None => {}
    }
    if let Some(root) = checkout_game_dir().as_deref().and_then(Path::parent) {
        places.push(root.join("extracted"));
    }
    places.push(PathBuf::from("../extracted"));
    if let Some(found) = places.iter().find_map(|dir| game_files_in(dir)) {
        return Ok(found);
    }
    let looked = places.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ");
    let image = if image_only { " The game cannot read the disc image itself yet: it needs the extracted files." } else { "" };
    Err(format!(
        "no game files (sys/main.dol) found; looked in {looked}.{image} Choose the extracted game folder in the launcher, or pass --disc <folder with sys and files>."
    ))
}

/// The console's internal storage (saves): `--nand`, else `game/nand` in this checkout (where
/// runs from `game/` have always kept it), else `nand` beside this program.
fn find_nand(given: Option<PathBuf>) -> PathBuf {
    given
        .or_else(|| checkout_game_dir().map(|game| game.join("nand")))
        .or_else(|| Some(std::env::current_exe().ok()?.parent()?.join("nand")))
        .unwrap_or_else(|| PathBuf::from("nand"))
}

/// Plays the game's sound on the output device chosen in the launcher, at its master volume,
/// unless the run is muted, windowless or scripted (without `--sound`); and writes it to
/// `--dump-audio`'s file.
/// The game mixes music and effects together, so their separate volumes cannot apply.
fn start_sound(options: &Options, audio: &sb4_settings::AudioSettings) -> Result<(), String> {
    let scripted = (!options.presses.is_empty() || !options.points.is_empty()) && !options.sound;
    let silent = options.mute || options.headless || scripted;
    let output = if silent {
        None
    } else {
        let settings = sb4_audio::output::Settings { volume: audio.master_volume, device: audio.output_device.clone() };
        match sb4_audio::output::Output::open(&settings) {
            Ok(output) => {
                if !audio.output_device.is_empty() && output.device() != audio.output_device {
                    eprintln!("sound device {:?} not found; using {}", audio.output_device, output.device());
                } else {
                    eprintln!("sound on {}", output.device());
                }
                Some(output)
            }
            Err(e) => {
                eprintln!("no sound: {e}");
                None
            }
        }
    };
    let mut wav = match &options.dump_audio {
        Some(path) => Some(sb4_audio::wav::WavFile::create(path).map_err(|e| format!("{}: {e}", path.display()))?),
        None => None,
    };
    if output.is_none() && wav.is_none() {
        return Ok(());
    }
    let path = options.dump_audio.clone();
    sb4_hw::set_audio_sink(Box::new(move |samples, rate| {
        if let Some(output) = &output {
            output.push(samples, rate);
        }
        if let Some(Err(e)) = wav.as_mut().map(|w| w.push(samples, rate)) {
            eprintln!("error: writing {}: {e}; no more sound goes to it", path.as_deref().unwrap_or(Path::new("")).display());
            wav = None;
        }
    }));
    Ok(())
}

fn main() -> ExitCode {
    let options = match parse_options() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("error: {e}\nusage: sb4-game [--settings <file>] [--press <button>@<s>|<button>@f<frame>]... [--point <x>,<y>@f<frame>]... [--disc <folder with sys and files>] [--nand <dir>] [--timeout <s>] [--headless] [--mute] [--sound] [--dump-audio <file.wav>] [--scale <1-8>] [--vsync] [--dump-frames <dir> [--dump-every <n>] [--dump-from <frame>]] [--vk-validation] [--trace-gx <frame>[-<last>]] [-v|-vv|-q]");
            return ExitCode::FAILURE;
        }
    };
    sb4_hw::diag::VERBOSITY.store(options.verbosity, std::sync::atomic::Ordering::Relaxed);

    // Controls and the game folder come from the launcher's settings (its default file unless
    // one is named).
    let settings = match &options.settings {
        Some(path) => match sb4_settings::Settings::load_from(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: {}: {e}", path.display());
                return ExitCode::FAILURE;
            }
        },
        None => sb4_settings::Settings::load_or_default(),
    };
    sb4_input::configure(settings.input.clone());
    let shown = Arc::new(AtomicU64::new(0));
    if !options.presses.is_empty() || !options.points.is_empty() {
        sb4_input::scripted_only();
        script_presses(&options.presses, shown.clone());
        script_points(&options.points, shown.clone());
    }

    let disc = match find_disc(options.disc.as_deref(), &settings.game) {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let nand = find_nand(options.nand.clone());
    eprintln!("game files from {}, saves in {}", disc.display(), nand.display());
    let dol_path = disc.join("sys").join("main.dol");
    let dol = match std::fs::read(&dol_path).map_err(|e| e.to_string()).and_then(|b| Dol::parse(b).map_err(|e| e.to_string())) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error: {}: {e}", dol_path.display());
            return ExitCode::FAILURE;
        }
    };
    if dol.entry != sb4_code::ENTRY_POINT {
        eprintln!(
            "error: this executable's entry point {:#010x} does not match the recompiled code ({:#010x}); run `sb4 recompile` again",
            dol.entry,
            sb4_code::ENTRY_POINT
        );
        return ExitCode::FAILURE;
    }
    let (boot_bin, bi2_bin, fst_bin, ios) = match boot::read_boot_files(&disc) {
        Ok(files) => files,
        Err(e) => {
            eprintln!("error: reading boot files under {}: {e}", disc.display());
            return ExitCode::FAILURE;
        }
    };

    let mem = Mem::new();
    for section in &dol.sections {
        mem.write_bytes(section.address, dol.section_bytes(section));
    }
    let image = boot::BootImage { boot_bin: &boot_bin, bi2_bin: &bi2_bin, fst_bin: &fst_bin, ios_version: ios.unwrap_or(56) };
    boot::setup(mem, &image);

    install_functions(&sb4_code::FUNCTIONS);
    let paths = Paths { disc: disc.clone(), nand: nand.clone() };
    if let Err(e) = sb4_hw::install(mem, GUEST_OS, paths, on_attention) {
        eprintln!("error: setting up the console (disc {}, storage {}): {e}", disc.display(), nand.display());
        return ExitCode::FAILURE;
    }
    eprintln!(
        "{} functions, system software version {}, entering guest code at {:#010x}",
        sb4_code::FUNCTIONS.len(),
        image.ios_version,
        dol.entry
    );

    if let Err(e) = start_sound(&options, &settings.audio) {
        eprintln!("error: {e}");
        return ExitCode::FAILURE;
    }

    if let Some(seconds) = options.timeout {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(seconds));
            sb4_hw::request_state_dump();
            // If no guest thread reaches a poll point, give up anyway.
            std::thread::sleep(Duration::from_secs(3));
            eprintln!("no guest thread responded to the stop request");
            sb4_render::exit(3);
        });
    }

    // The window belongs to this (the process's main) thread; the guest runs on its own.
    let display = if options.headless {
        None
    } else {
        let render_options = sb4_render::Options {
            title: "Starship".into(),
            settings: options.render.clone(),
            validation: options.vk_validation,
        };
        match sb4_render::create(render_options) {
            Ok((display, mut sink)) => {
                sb4_hw::set_frame_sink(Box::new(move |frame| {
                    shown.store(frame.number, Ordering::Relaxed);
                    sink(frame)
                }));
                if let Some(frames) = options.trace_gx.clone() {
                    sb4_hw::trace_frames(frames);
                }
                Some(display)
            }
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        }
    };

    let entry = dol.entry;
    let guest = std::thread::Builder::new()
        .name("guest-main".into())
        .stack_size(MAIN_THREAD_STACK)
        .spawn(move || {
            sb4_hw::run_main_thread(entry);
            eprintln!("the guest entry point returned");
            sb4_render::exit(0);
        })
        .expect("spawn guest thread");
    if let Some(display) = display {
        display.run();
    }
    match guest.join() {
        Ok(()) => {
            eprintln!("the guest entry point returned");
            ExitCode::SUCCESS
        }
        Err(_) => ExitCode::FAILURE,
    }
}
