//! The console behind the recompiled code: guest threads, interrupts, timers, hardware
//! registers, and the system-software services the game's SDK calls.

#[macro_use(eprintln)]
extern crate sb4_runtime;

pub mod boot;
mod bus;
pub mod diag;
mod dsp;
mod exi;
pub use sb4_gx as gx;
pub mod ios;
mod ipc;
mod irq;
mod nand;
pub mod report;
pub mod sched;
mod timers;

pub use bus::AudioSink;
use bus::Bus;
use irq::Irq;
use sb4_runtime::cpu::{TIMEBASE_HZ, install_idle_hook, install_poll_hook, install_spr_hook};
use sb4_runtime::{Cpu, Mem};
use sched::Sched;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use timers::{Event, Timers};

/// Addresses of the guest OS routines the runtime calls into.
#[derive(Clone, Copy, Debug)]
pub struct GuestOs {
    /// The external-interrupt dispatcher: `(exception number, context)`.
    pub dispatch_interrupt: u32,
    /// The decrementer (alarm) handler: `(exception number, context)`.
    pub decrementer_callback: u32,
}

#[derive(Clone, Debug)]
pub struct Paths {
    /// The extracted game partition (`sys/`, `files/`).
    pub disc: PathBuf,
    /// Host folder standing in for the console's internal storage.
    pub nand: PathBuf,
}

pub struct Machine {
    mem: Mem,
    os: GuestOs,
    irq: Irq,
    sched: Sched,
    timers: Timers,
    pub(crate) bus: Bus,
    /// Decrementer value and when it was written.
    decrementer: Mutex<(u32, Instant)>,
    on_attention: fn(),
}

static MACHINE: OnceLock<Machine> = OnceLock::new();

/// When the display's next field starts, in nanoseconds after [`CLOCK_START`] (0 before the
/// first is timed). Kept outside the locks, for the frame sink to read.
static NEXT_FIELD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static CLOCK_START: OnceLock<Instant> = OnceLock::new();

fn set_next_field(at: Instant) {
    let start = *CLOCK_START.get_or_init(Instant::now);
    let ns = at.saturating_duration_since(start).as_nanos() as u64;
    NEXT_FIELD.store(ns.max(1), std::sync::atomic::Ordering::Relaxed);
}

/// When the display starts its next field: when the console would first show a frame the
/// game finishes now. `None` before the display runs.
pub fn next_field() -> Option<Instant> {
    let ns = NEXT_FIELD.load(std::sync::atomic::Ordering::Relaxed);
    if ns == 0 {
        return None;
    }
    Some(*CLOCK_START.get()? + Duration::from_nanos(ns))
}

pub(crate) fn machine() -> &'static Machine {
    MACHINE.get().expect("machine is installed")
}

fn ticks_to_duration(ticks: u64) -> Duration {
    Duration::from_nanos((ticks as u128 * 1_000_000_000 / TIMEBASE_HZ as u128) as u64)
}

/// Special-purpose registers with behavior: the decrementer counts down in time-base ticks and
/// interrupts when it passes zero.
fn spr_hook(_cpu: &mut Cpu, spr: u32, write: Option<u32>) -> Option<u32> {
    const DEC: u32 = 22;
    if spr != DEC {
        return None;
    }
    let m = machine();
    let mut dec = m.decrementer.lock().unwrap();
    match write {
        Some(value) => {
            *dec = (value, Instant::now());
            if value < 0x8000_0000 {
                m.timers.schedule(Event::Decrementer, Instant::now() + ticks_to_duration(value as u64 + 1));
            } else {
                m.timers.cancel(Event::Decrementer);
            }
            Some(0)
        }
        None => {
            let elapsed = (dec.1.elapsed().as_nanos() * TIMEBASE_HZ as u128 / 1_000_000_000) as u32;
            Some(dec.0.wrapping_sub(elapsed))
        }
    }
}

#[cfg(windows)]
fn raise_timer_resolution() {
    #[link(name = "winmm")]
    unsafe extern "system" {
        fn timeBeginPeriod(period_ms: u32) -> u32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetProcessInformation(process: isize, class: i32, information: *const PowerThrottling, size: u32) -> i32;
    }
    /// `PROCESS_POWER_THROTTLING_STATE`: which policies the process decides itself, and what it wants of them.
    #[repr(C)]
    struct PowerThrottling {
        version: u32,
        control: u32,
        state: u32,
    }
    const PROCESS_POWER_THROTTLING: i32 = 4;
    const IGNORE_TIMER_RESOLUTION: u32 = 4;
    // Windows 11 goes back to coarse sleeps while a program's window is covered or silent, unless
    // it says otherwise. (Older ones know no such policy and refuse, which is as well.)
    let honoured = PowerThrottling { version: 1, control: IGNORE_TIMER_RESOLUTION, state: 0 };
    // Sleeps default to ~15 ms granularity, far too coarse for 60 Hz video timing.
    unsafe {
        timeBeginPeriod(1);
        SetProcessInformation(GetCurrentProcess(), PROCESS_POWER_THROTTLING, &honoured, size_of::<PowerThrottling>() as u32);
    }
}

#[cfg(not(windows))]
fn raise_timer_resolution() {}

/// Reads the running title's identity from the extracted disc and prepares internal storage.
fn title_environment(paths: &Paths) -> std::io::Result<ios::Environment> {
    let tmd = boot::read_file(&paths.disc.join("tmd.bin"), 0x194)?;
    let ticket = boot::read_file(&paths.disc.join("ticket.bin"), 0)?;
    let boot = boot::read_file(&paths.disc.join("sys").join("boot.bin"), 0x20)?;
    let id = u64::from_be_bytes(tmd[0x18C..0x194].try_into().unwrap());
    let maker = &boot[4..6];
    let missing = ios::di::missing_files(&paths.disc)?;
    if let Some(first) = missing.first() {
        let more = if missing.len() > 1 { format!(" and {} more of the game's files are", missing.len() - 1) } else { " is".into() };
        let why = format!("{}{more} missing: extract the whole disc again", first.display());
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, why));
    }
    let saves = std::fs::create_dir_all(&paths.nand).and_then(|()| nand::take(&paths.nand)).and_then(|()| nand::prepare(&paths.nand, ios::es::Title::dir(id).trim_start_matches('/')));
    saves.map_err(|e| std::io::Error::new(e.kind(), format!("{e} (the folder of the saves, {})", paths.nand.display())))?;
    Ok(ios::Environment {
        nand: paths.nand.clone(),
        disc: paths.disc.clone(),
        title: std::sync::Arc::new(ios::es::Title { id, tmd, ticket }),
        group_id: u16::from_be_bytes([maker[0], maker[1]]),
    })
}

/// How the program is ended with an exit code, when not simply by the thread that wants to.
pub static EXIT: OnceLock<fn(i32) -> !> = OnceLock::new();

/// Sets up the machine around `mem`. Call once, before running guest code.
pub fn install(mem: Mem, os: GuestOs, paths: Paths, on_attention: fn()) -> std::io::Result<()> {
    let environment = title_environment(&paths)?;
    let machine = Machine {
        mem,
        os,
        irq: Irq::default(),
        sched: Sched::default(),
        timers: Timers::default(),
        bus: Bus::default(),
        decrementer: Mutex::new((0xFFFF_FFFF, Instant::now())),
        on_attention,
    };
    if MACHINE.set(machine).is_err() {
        panic!("machine installed twice");
    }
    let m = self::machine();
    m.bus.hollywood.lock().unwrap().ipc.ios.configure(environment);
    sb4_runtime::mem::install_hardware(m);
    install_poll_hook(sched::poll);
    install_idle_hook(sched::idle);
    install_spr_hook(spr_hook);

    // A host panic on a guest thread would otherwise strand every other guest thread.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default_hook(info);
        sched::with_current_cpu(|cpu| {
            eprintln!("guest state at the failure:");
            diag::dump_cpu(cpu);
        });
        // On the window's thread where there is one: ended from another while that is in the
        // graphics driver, the process may never be gone. Not waited for longer than a little.
        if let Some(exit) = EXIT.get() {
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_secs(5));
                std::process::exit(101);
            });
            exit(101);
        }
        std::process::exit(101);
    }));

    set_clock();
    raise_timer_resolution();
    let first = Instant::now() + bus::FIELD_PERIOD;
    set_next_field(first);
    m.timers.schedule(Event::VideoField, first);
    std::thread::Builder::new()
        .name("timers".into())
        .spawn(move || {
            m.timers.run(|event, due| match event {
                Event::Decrementer => m.irq.fire_decrementer(),
                Event::VideoField => {
                    // Keep a steady cadence, but do not try to catch up after a long stall.
                    let next = due + bus::FIELD_PERIOD;
                    let now = Instant::now();
                    let next = if next > now { next } else { now + bus::FIELD_PERIOD };
                    set_next_field(next);
                    m.video_field();
                    m.timers.schedule(Event::VideoField, next);
                }
                Event::AudioFrame => m.audio_frame(due),
            })
        })
        .expect("spawn timer thread");
    Ok(())
}

/// Sets the console's clock to the player's own, as the console's menu does before it starts a
/// game. Call before guest code runs.
pub fn set_clock() {
    sb4_runtime::cpu::set_time_base(u64::from(exi::console_seconds()) * TIMEBASE_HZ);
}

/// Asks the running guest thread to print its state at its next poll point, then calls the
/// `on_attention` callback given to [`install`].
pub fn request_state_dump() {
    machine().irq.request_attention();
}

/// Waits until the game has finished a save it is in the middle of, a few seconds at most: ended
/// there, it would leave half a save behind.
pub fn finish_saving() {
    let since = Instant::now();
    while ios::fs::saving() && since.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Sends every frame the game finishes to `sink` (a renderer). Without a sink, draws are
/// parsed and counted but nothing is built for display.
pub fn set_frame_sink(sink: gx::FrameSink) {
    machine().bus.graphics.lock().unwrap().stream.set_sink(sink);
}

/// Shows the HD texture pack's copies of the textures whose keys are given (see
/// `sb4_hd::texture_key`) in their place, or, with `None`, the game's own textures.
pub fn set_hd_pack(keys: Option<std::sync::Arc<std::collections::HashSet<u64>>>) {
    machine().bus.graphics.lock().unwrap().stream.set_hd_pack(keys);
}

/// Shows the files of the player's own texture pack (in Dolphin's format) in place of the
/// textures they are named after, before the HD pack's copies, or, with `None`, no such pack.
pub fn set_community_pack(pack: Option<std::sync::Arc<sb4_hd::community::Pack>>) {
    machine().bus.graphics.lock().unwrap().stream.set_community_pack(pack);
}

/// Writes every texture the game shows from now on to `dump`, once each, or stops doing so.
pub fn set_texture_dump(dump: Option<std::sync::Arc<sb4_hd::dump::Dumper>>) {
    machine().bus.graphics.lock().unwrap().stream.set_texture_dump(dump);
}

/// Repaints the game's textures that `replacements` names as they are uploaded (the button
/// prompts of the controller in use), or, with `None`, leaves every texture as the game has it.
pub fn set_texture_replacements(replacements: Option<std::sync::Arc<dyn gx::texture::Replacements>>) {
    machine().bus.graphics.lock().unwrap().stream.set_replacements(replacements);
}

/// Sends the sound the game plays to `sink`, a buffer at a time. Without a sink the audio
/// hardware still runs at its pace, silently.
pub fn set_audio_sink(sink: AudioSink) {
    *machine().bus.audio_sink.lock().unwrap() = Some(sink);
}

/// Development aid: prints the graphics commands of `frames` (counting from 1).
pub fn trace_frames(frames: std::ops::RangeInclusive<u64>) {
    machine().bus.graphics.lock().unwrap().stream.set_trace(frames);
}

/// Development aid: draws a frame recorded with `SB4_RECORD` (see [`gx::record`]), as if the game
/// had just sent it.
pub fn play_recording(recording: &gx::record::Recording) {
    let m = machine();
    let mem = m.mem;
    m.bus.graphics.lock().unwrap().stream.play(recording, mem);
}

/// Runs the guest from `entry` on the calling host thread, which becomes the guest's first
/// thread. Returns if the entry point returns.
pub fn run_main_thread(entry: u32) {
    diag::install_crash_report(machine().mem);
    let mut cpu = Cpu::new(machine().mem);
    sched::adopt_main_thread(&cpu);
    cpu.call_indirect(entry);
}
