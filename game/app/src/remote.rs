//! A Wii Remote with a Nunchuk on channel 0, played with the keyboard, mouse or a gamepad.
//!
//! The game reads its controllers each frame through the Wii Remote library's `KPADReadEx`
//! and learns about connections from callbacks. Here `KPADReadEx` is native: channel 0 returns
//! records built from the player's input (`sb4_input::kpad`), the other channels report no
//! remote. On the first read the game's own connect and Nunchuk callbacks are called, as the
//! library would when a remote pairs. A few WPAD functions answer for the virtual remote; the
//! Bluetooth stack underneath keeps seeing no remote at all and stays idle.
//!
//! Addresses are for SB4E01 (see `game/sb4.cfg`).

use sb4_input::kpad::{self, Repeat, STATUS_SIZE, Synth};
use sb4_runtime::{Cpu, Mem};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

unsafe extern "Rust" {
    safe fn orig_fn_805eb410(c: &mut Cpu);
    safe fn orig_fn_805eb790(c: &mut Cpu);
    safe fn orig_fn_805eb9b0(c: &mut Cpu);
}

/// KPAD's block for channel 0.
const KPAD_CHANNEL0: u32 = 0x8075_0a00;
/// The game's connect callback, set with `KPADSetConnectCallback`.
const KPAD_CONNECT_CALLBACK: u32 = KPAD_CHANNEL0 + 0x63C;
/// Auto-repeat state, four u16 in samples: count, threshold, then the delay and pulse set
/// with `KPADSetBtnRepeat` (which also resets the first two). Each read advances it.
const KPAD_REPEAT: u32 = KPAD_CHANNEL0 + 0x5EC;
/// WPAD's block for channel 0, and the extension callback the game sets with
/// `WPADSetExtensionCallback`.
const WPAD_CHANNEL0: u32 = 0x8079_2c40;
const WPAD_EXTENSION_CALLBACK: u32 = WPAD_CHANNEL0 + 0x8E4;
/// The game's system object; its controller holder is at `[[this] + 0x20] + 0x24`.
const GAME_SYSTEM: u32 = 0x807d_0da4;
/// The console setting "Wii Remote rumble" as WPAD loaded it (a 32-bit BOOL).
const MOTOR_ENABLED: u32 = 0x807d_6b20;

const ERR_NONE: u32 = 0;
const ERR_NO_CONTROLLER: u32 = -2i32 as u32;
const WPAD_ERR_NO_CONTROLLER: u8 = -1i8 as u8;

/// The virtual remote has been announced to the game.
static CONNECTED: AtomicBool = AtomicBool::new(false);
/// HOME opens the HOME menu, which is run-time loaded code; off while that code is stubbed.
pub static HOME_BUTTON: AtomicBool = AtomicBool::new(true);

struct Reader {
    synth: Synth,
    last_read: Option<Instant>,
}

static READER: Mutex<Option<Reader>> = Mutex::new(None);

fn r32(mem: Mem, addr: u32) -> Option<u32> {
    Mem::is_ram(addr, 4).then(|| mem.r32(addr))
}

/// Calls a guest function with two arguments, leaving every register as it was.
fn call_guest(c: &mut Cpu, function: u32, a: u32, b: u32) {
    let saved = c.save_registers();
    c.r[3] = a;
    c.r[4] = b;
    c.lr = 0;
    c.call_indirect(function);
    c.restore_registers(&saved);
}

/// Tells the game a remote with a Nunchuk is on channel 0, through the callbacks it
/// registered. Waits until its controller objects exist.
fn announce(c: &mut Cpu) {
    let mem = c.mem;
    let holder = r32(mem, GAME_SYSTEM)
        .filter(|&p| p != 0)
        .and_then(|p| r32(mem, p + 0x20))
        .filter(|&p| p != 0)
        .and_then(|p| r32(mem, p + 0x24))
        .unwrap_or(0);
    let connect = r32(mem, KPAD_CONNECT_CALLBACK).unwrap_or(0);
    if holder == 0 || connect == 0 {
        return;
    }
    // Set first: the connect handler asks for battery information, answered below.
    CONNECTED.store(true, Ordering::Release);
    // Remote connected (reason 0): the game marks it connected, asks for battery level,
    // re-registers its extension callback and starts the remote's speaker.
    call_guest(c, connect, 0, 0);
    // Extension attached: device type 1 is the Nunchuk.
    if let Some(extension) = r32(mem, WPAD_EXTENSION_CALLBACK).filter(|&f| f != 0) {
        call_guest(c, extension, 0, kpad::DEV_NUNCHUK as u32);
    }
    eprintln!("[input] Wii Remote with Nunchuk connected on channel 0");
}

/// `KPADReadEx(chan, KPADStatus* records, u32 length, s32* result) -> count`: fills
/// `records` newest first.
#[unsafe(no_mangle)]
pub fn hle_kpad_read_ex(c: &mut Cpu) {
    let (chan, records, length, result) = (c.r[3], c.r[4], c.r[5], c.r[6]);
    let mem = c.mem;
    if chan != 0 {
        // No remote: what KPAD writes when the probe finds nothing.
        if length > 0 {
            mem.w8(records + 0x5C, kpad::DEV_NONE);
            mem.w8(records + 0x5D, WPAD_ERR_NO_CONTROLLER);
            mem.w8(records + 0x5F, 0);
        }
        if result != 0 {
            mem.w32(result, ERR_NO_CONTROLLER);
        }
        c.r[3] = 0;
        return;
    }
    if !CONNECTED.load(Ordering::Acquire) {
        announce(c);
    }

    let mut remote = sb4_input::sample();
    if !HOME_BUTTON.load(Ordering::Relaxed) && remote.buttons & sb4_input::button::HOME != 0 {
        remote.buttons &= !sb4_input::button::HOME;
        static NOTED: AtomicBool = AtomicBool::new(false);
        if !NOTED.swap(true, Ordering::Relaxed) {
            eprintln!("[input] HOME does nothing yet: the HOME menu is run-time loaded code, which is not recompiled yet");
        }
    }
    let mut repeat = Repeat {
        count: mem.r16(KPAD_REPEAT),
        threshold: mem.r16(KPAD_REPEAT + 2),
        delay: mem.r16(KPAD_REPEAT + 4),
        pulse: mem.r16(KPAD_REPEAT + 6),
    };
    let samples = {
        let mut reader = READER.lock().unwrap_or_else(|e| e.into_inner());
        let reader = reader.get_or_insert_with(|| Reader { synth: Synth::new(), last_read: None });
        let now = Instant::now();
        let elapsed = reader.last_read.map_or(0.0, |t| (now - t).as_secs_f64());
        reader.last_read = Some(now);
        reader.synth.read(&remote, elapsed, length as usize, &mut repeat)
    };
    mem.w16(KPAD_REPEAT, repeat.count);
    mem.w16(KPAD_REPEAT + 2, repeat.threshold);
    for (i, record) in samples.iter().enumerate() {
        mem.write_bytes(records + (i * STATUS_SIZE) as u32, &record.to_bytes());
    }
    if result != 0 {
        mem.w32(result, ERR_NONE);
    }
    c.r[3] = samples.len() as u32;
}

/// `WPADProbe(chan, u32* type) -> s32`: channel 0 has a remote with a Nunchuk.
#[unsafe(no_mangle)]
pub fn hle_wpad_probe(c: &mut Cpu) {
    if c.r[3] == 0 && CONNECTED.load(Ordering::Acquire) {
        if c.r[4] != 0 {
            c.mem.w32(c.r[4], kpad::DEV_NUNCHUK as u32);
        }
        c.r[3] = ERR_NONE;
    } else {
        orig_fn_805eb410(c);
    }
}

/// `WPADGetInfoAsync(chan, WPADInfo* info, callback) -> s32`: channel 0 answers at once with
/// a full battery, pointer on, Nunchuk attached.
#[unsafe(no_mangle)]
pub fn hle_wpad_get_info_async(c: &mut Cpu) {
    let (chan, info, callback) = (c.r[3], c.r[4], c.r[5]);
    if chan != 0 || !CONNECTED.load(Ordering::Acquire) {
        orig_fn_805eb790(c);
        return;
    }
    if info != 0 {
        let mem = c.mem;
        // dpd, speaker, attach, lowBat, nearempty (BOOL); battery 0-4, led, protocol, firmware.
        for (offset, value) in [(0x00, 1), (0x04, 0), (0x08, 1), (0x0C, 0), (0x10, 0)] {
            mem.w32(info + offset, value);
        }
        mem.write_bytes(info + 0x14, &[4, 0x1, 0, 0]);
    }
    if callback != 0 {
        call_guest(c, callback, chan, ERR_NONE);
    }
    c.r[3] = ERR_NONE;
}

/// `WPADControlMotor(chan, cmd)`: channel 0's motor is the gamepad's rumble.
#[unsafe(no_mangle)]
pub fn hle_wpad_control_motor(c: &mut Cpu) {
    if c.r[3] != 0 || !CONNECTED.load(Ordering::Acquire) {
        orig_fn_805eb9b0(c);
        return;
    }
    let enabled = c.mem.r32(MOTOR_ENABLED) != 0;
    sb4_input::rumble(c.r[4] == 1 && enabled);
}
