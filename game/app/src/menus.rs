//! Clicking in the game's menus. In play the mouse's left button is B (it shoots star bits)
//! and the right one spins, but on the Wii a menu is worked by pointing and pressing A, and B
//! goes back: so while the game waits in a menu, the left button is A there and the right one
//! B (`sb4_input::set_menu_pick`), and a click that misses does not go back.
//!
//! The game waits in a menu while, every frame, it asks whether A was pressed on what the
//! remote points at (the save files, a menu's buttons: `8002ab20`), whether B was pressed on
//! the first remote (a menu's "back": `8002a430` on channel 0), or, on the title screen,
//! whether B is held with A ("press A and B": `8002a050` from `804a520c`). In play it asks
//! none of these each frame, so a few frames running of any is a menu.

use sb4_runtime::Cpu;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

unsafe extern "Rust" {
    safe fn orig_fn_8002ab20(c: &mut Cpu);
    safe fn orig_fn_8002a430(c: &mut Cpu);
    safe fn orig_fn_8002a050(c: &mut Cpu);
}

/// The game asked one of the menus' questions since the first remote was last read.
static ASKED: AtomicBool = AtomicBool::new(false);
/// Reads of the first remote running, each after a frame that asked.
static ASKING_FRAMES: AtomicU32 = AtomicU32::new(0);
/// Frames running that make a menu: more than one, so that a question asked once in play
/// (when B is pressed) is not one.
const MENU_AFTER: u32 = 2;
/// Reads of the first remote running with no question, since the last menu.
static QUIET_FRAMES: AtomicU32 = AtomicU32::new(0);
/// How long the prompts show the menus' buttons after the game stops asking (a second and a
/// half): what a menu leaves on the screen fades out after the pick, as the title screen's
/// "press A and B" does once they are pressed, and is not to show the buttons of play meanwhile.
/// The buttons themselves are as bound in play at once, so that a click as play starts again
/// does what play binds it to.
const PROMPTS_LINGER: u32 = 90;

/// Called as the first remote is read, once a frame: whether the frame before asked, and so
/// whether the left button is A now.
pub fn before_read() {
    let asked = ASKED.swap(false, Ordering::Relaxed);
    let frames = if asked { ASKING_FRAMES.load(Ordering::Relaxed).saturating_add(1) } else { 0 };
    ASKING_FRAMES.store(frames, Ordering::Relaxed);
    let picking = frames >= MENU_AFTER;
    let quiet = if asked { 0 } else { QUIET_FRAMES.load(Ordering::Relaxed).saturating_add(1) };
    QUIET_FRAMES.store(quiet, Ordering::Relaxed);
    sb4_input::set_menu_prompts(prompts_shown(sb4_input::menu_prompts(), picking, quiet));
    if picking != sb4_input::menu_pick() {
        sb4_input::set_menu_pick(picking);
        eprintln!("{}", if picking { "[input] in a menu: the mouse's left button is A, its right one B" } else { "[input] in play: the mouse's buttons are as bound" });
    }
}

/// The menus' "was A pressed on what is pointed at" (`() -> bool`, the first remote).
#[unsafe(no_mangle)]
pub fn hle_menu_decide(c: &mut Cpu) {
    ASKED.store(true, Ordering::Relaxed);
    orig_fn_8002ab20(c);
}

/// "Was B pressed on remote `chan`" (`(chan) -> bool`): on the first remote, a menu's "back".
#[unsafe(no_mangle)]
pub fn hle_core_pad_trigger_b(c: &mut Cpu) {
    if c.r[3] == 0 {
        ASKED.store(true, Ordering::Relaxed);
    }
    orig_fn_8002a430(c);
}

/// Where the title screen's "press A and B" asks whether B is held returns to.
const TITLE_ASKS_B: u32 = 0x804a_5210;

/// "Is B held on remote `chan`" (`(chan) -> bool`): from the title screen, its "press A and B".
#[unsafe(no_mangle)]
pub fn hle_core_pad_button_b(c: &mut Cpu) {
    if c.lr == TITLE_ASKS_B {
        ASKED.store(true, Ordering::Relaxed);
    }
    orig_fn_8002a050(c);
}

/// Whether the prompts show the menus' buttons, from whether they did, whether the game waits in
/// a menu now and how many frames running it has not asked.
fn prompts_shown(were: bool, picking: bool, quiet: u32) -> bool {
    picking || were && quiet < PROMPTS_LINGER
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prompts_keep_the_menus_buttons_while_a_menu_fades_out() {
        // In a menu: shown.
        assert!(prompts_shown(false, true, 0));
        // A and B pressed on the title screen: the game stops asking, the prompt fades, and it
        // still shows the mouse's buttons.
        assert!(prompts_shown(true, false, 1));
        assert!(prompts_shown(true, false, PROMPTS_LINGER - 1));
        // Then the buttons of play.
        assert!(!prompts_shown(true, false, PROMPTS_LINGER));
        // In play, a question asked once (B pressed) makes no menu.
        assert!(!prompts_shown(false, false, 0));
    }
}
