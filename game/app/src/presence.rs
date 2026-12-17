//! The Discord status: while the game runs, the player's Discord shows that they play, in which level, and how many stars and
//! lives they have (see `sb4_presence` for the connection, which has a thread of its own and can never slow the game).
//!
//! Where the player is comes from the game's own scene controller, which keeps the current stage's name and scenario number
//! (the same place `MR::isEqualStageName` looks at); the stars and the lives come from the game's own two functions the HUD's
//! counters are filled by (`GameDataFunction`'s total of Power Stars, and the player's lives). They are asked once in about
//! half a second, between two frames of the main loop, as `warp.rs` does for its options, so the game itself is not touched.
//! Addresses are for SB4E01 (see `game/sb4.cfg`).

use sb4_look::gamefiles::GameDir;
use sb4_look::status::{Place, StageNames, counts_line};
use sb4_presence::{Activity, Presence};
use sb4_runtime::{Cpu, Mem};
use sb4_settings::Language;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

unsafe extern "Rust" {
    /// `MR::isStageMarioFaceShip()`: the current stage is Starship Mario.
    safe fn fn_80056a20(c: &mut Cpu);
    /// The player's lives, as the HUD's counter shows them: `()` -> r3.
    safe fn fn_80023880(c: &mut Cpu);
    /// The Power Stars the player has in all, as the HUD's counter shows them: `()` -> r3.
    safe fn fn_80024d50(c: &mut Cpu);
}

/// Where the game keeps the current stage: `r13 - 0x657c` holds the game's system object, whose field `0x24` is the scene
/// controller's record: the scene's name at 0, the stage's name at `0x40` and its scenario at `0x80`.
const SYSTEM: u32 = 0x657c;
const CONTROLLER: u32 = 0x24;
const STAGE_NAME: u32 = 0x40;
const SCENARIO: u32 = 0x80;

/// The stage the title screen and the file select are in.
const FILE_SELECT: &str = "FileSelect";

/// Main loop frames between two looks at the game (half a second at 60 a second).
const EVERY: u64 = 30;

struct State {
    /// Made the first time the status is wanted: with it switched off, the game does not so much as
    /// greet Discord.
    presence: OnceLock<Option<Presence>>,
    names: Arc<OnceLock<StageNames>>,
    language: Language,
    enabled: AtomicBool,
    /// When the game started, for the time played.
    started: u64,
}

static STATE: OnceLock<State> = OnceLock::new();
static FRAMES: AtomicU64 = AtomicU64::new(0);

/// Starts the status if there is a Discord application to show it under. The names are read on a thread of their own.
pub fn start(files: PathBuf, language: Language, enabled: bool) {
    if !Presence::available() {
        eprintln!("[discord] no Discord application id: the status stays off");
        return;
    }
    let names = Arc::new(OnceLock::new());
    let read = names.clone();
    let reading = std::thread::Builder::new().name("discord-names".into()).spawn(move || {
        let names = GameDir::locate(&files).map(|game| StageNames::read(&game, language)).unwrap_or_default();
        let _ = read.set(names);
    });
    if reading.is_err() {
        eprintln!("[discord] could not start the thread that reads the names; the status stays off");
        return;
    }
    let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let _ = STATE.set(State { presence: OnceLock::new(), names, language, enabled: AtomicBool::new(enabled), started });
}

/// The settings' switch, at once.
pub fn set_enabled(enabled: bool) {
    if let Some(state) = STATE.get() {
        state.enabled.store(enabled, Ordering::Relaxed);
    }
}

/// Clears the status and ends its thread, as the game ends.
pub fn stop() {
    if let Some(presence) = STATE.get().and_then(|state| state.presence.get()).and_then(Option::as_ref) {
        presence.stop();
    }
}

fn ram(p: u32) -> bool {
    p >= 0x8000_0000 && Mem::is_ram(p, 4)
}

/// Calls a game function with no arguments and returns its r3. The call puts its frame under the caller's.
fn call(c: &mut Cpu, f: fn(&mut Cpu)) -> u32 {
    let saved = (c.r[1], c.r[3], c.r[4]);
    c.r[1] -= 128;
    f(c);
    let result = c.r[3];
    (c.r[1], c.r[3], c.r[4]) = saved;
    result
}

/// The main loop's frame (between two of the game's): looks at the game now and then.
pub fn sample(c: &mut Cpu) {
    let Some(state) = STATE.get() else { return };
    if FRAMES.fetch_add(1, Ordering::Relaxed) % EVERY != 0 {
        return;
    }
    if !state.enabled.load(Ordering::Relaxed) {
        if let Some(presence) = state.presence.get().and_then(Option::as_ref) {
            presence.set(None);
        }
        return;
    }
    let Some(presence) = state.presence.get_or_init(Presence::start_from_environment).as_ref() else { return };
    let Some(names) = state.names.get() else { return };
    let system = c.mem.r32(c.r[13].wrapping_sub(SYSTEM));
    if !ram(system) {
        return;
    }
    let controller = c.mem.r32(system + CONTROLLER);
    if !ram(controller) {
        return;
    }
    let stage = c.mem.read_cstr(controller + STAGE_NAME, 48);
    let mission = c.mem.r32(controller + SCENARIO);
    // Before the first scene the name is empty: nothing to say yet.
    if stage.is_empty() || !stage.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return;
    }
    let (place, counted) = if stage == FILE_SELECT {
        (Place::Menu, false)
    } else if stage.starts_with("WorldMap") {
        (Place::Map(&stage), true)
    } else if call(c, fn_80056a20) != 0 {
        (Place::Ship, true)
    } else {
        (Place::Level { stage: &stage, mission }, true)
    };
    let state_line = if counted {
        let (stars, lives) = (call(c, fn_80024d50), call(c, fn_80023880));
        counts_line(state.language, stars, lives)
    } else {
        String::new()
    };
    presence.set(Some(Activity { details: names.details(place), state: state_line, started: state.started }));
}
