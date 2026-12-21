//! Steam's desktop controls, kept out of the game: while Steam runs, a Steam Controller is also
//! a mouse and keyboard in Steam's desktop layout (its right trackpad moves the cursor, its
//! triggers click, its buttons press keys, X brings up Steam's keyboard). The game reads the
//! controller itself (`crate::sdl`), so those would count twice: the left trigger crouching and
//! spinning (the mouse's right button), the right one jumping and shooting, the pointer jumping
//! to the cursor.
//!
//! Two things keep them out:
//!
//! - While a Steam Controller is open, Steam is told to use a game's layout for its controllers
//!   instead of its desktop one, with its link `steam://forceinputappid/<app>`, and told to go
//!   back (its desktop layout's number, 413080, then `0`) when the game ends. For an app Steam
//!   does not start, a game layout makes nothing of the controller at all: no mouse, no keys, no
//!   keyboard on the screen, and no virtual Xbox pad either (tried with Spacewar, Steam's own
//!   test app 480, Dec 2026). Only while Steam runs: the link would start it otherwise. Not
//!   undone while the game is behind another window: following a link takes the foreground from
//!   the game for a moment, so doing so sent Steam back and forth (tried, Dec 2026).
//! - While the game's window is in front, injected mouse and keyboard input is swallowed before
//!   any window sees it, by low-level hooks
//!   on a thread of their own, in case the layout cannot be changed or until it has been: Windows
//!   marks every input a program injects (`LLMHF_INJECTED`, `LLKHF_INJECTED`), and a real mouse or
//!   keyboard's never is (Steam's desktop layout watched with such a hook, Dec 2026: the
//!   controller's every move and click injected, a mouse's none).
//!
//! With no Steam Controller, or once the game has ended, Steam's controls work as ever.

use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, LPARAM, LRESULT, STILL_ACTIVE, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, SW_SHOWNOACTIVATE,
    SetWindowsHookExW, WH_KEYBOARD_LL, WH_MOUSE_LL,
};

/// The game's window is in front.
static FOCUSED: AtomicBool = AtomicBool::new(false);
/// A Steam Controller is open.
static STEAM_PAD: AtomicBool = AtomicBool::new(false);
/// A window of the game has been shown (it tells its focus): the launcher, which reads the pads
/// too but tells none, leaves Steam's layout alone, as nothing at its end would give it back.
static GAME: AtomicBool = AtomicBool::new(false);
/// Steam was told to use the game layout, and not yet told to go back.
static FORCED: AtomicBool = AtomicBool::new(false);
static STARTED: Once = Once::new();

/// The app whose layout Steam is told to use: Spacewar, Steam's own test app, which every Steam
/// knows and which has no layout of its own.
const LAYOUT_APP: u32 = 480;
/// Steam's own number for its desktop layout.
const DESKTOP_APP: u32 = 413080;
/// How long the wish must hold before Steam is told (so that a window flickering in front for a
/// moment does not send it back and forth), and how often the thread looks.
const SETTLE: Duration = Duration::from_millis(300);
const LOOK: Duration = Duration::from_millis(100);

/// The game's window came to the front or went behind another.
pub(crate) fn set_focused(focused: bool) {
    FOCUSED.store(focused, Ordering::Relaxed);
    GAME.store(true, Ordering::Relaxed);
    start_if_needed();
}

/// A Steam Controller is open, or none is.
pub(crate) fn set_steam_pad(open: bool) {
    STEAM_PAD.store(open, Ordering::Relaxed);
    start_if_needed();
}

/// The game is ending: Steam goes back to its desktop layout.
pub(crate) fn leaving() {
    if FORCED.swap(false, Ordering::Relaxed) {
        back_to_desktop();
    }
}

fn holding_back() -> bool {
    FOCUSED.load(Ordering::Relaxed) && STEAM_PAD.load(Ordering::Relaxed)
}

/// The hooks and the layout's thread start the first time they are needed, and stay (doing
/// nothing while they are not): only in the game, with a Steam Controller.
fn start_if_needed() {
    if !(GAME.load(Ordering::Relaxed) && STEAM_PAD.load(Ordering::Relaxed)) {
        return;
    }
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new().name("sb4-injected-input".into()).spawn(hooks);
        let _ = std::thread::Builder::new().name("sb4-steam-layout".into()).spawn(layout);
    });
}

fn hooks() {
    let module = unsafe { GetModuleHandleW(std::ptr::null()) };
    let mouse = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0) };
    let keyboard = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0) };
    if mouse.is_null() || keyboard.is_null() {
        eprintln!("[input] Steam's injected mouse and keys cannot be held back: the hooks were refused");
        return;
    }
    // The hooks are called through this thread's messages.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {}
}

/// Tells Steam which layout to use as the wish changes and has held for [`SETTLE`].
fn layout() {
    let mut since: Option<(bool, Instant)> = None;
    let mut steam: Option<(bool, Instant)> = None;
    loop {
        std::thread::sleep(LOOK);
        // (Whether Steam runs is looked at again every two seconds at most.)
        let running = match steam {
            Some((running, at)) if at.elapsed() < Duration::from_secs(2) => running,
            _ => {
                let running = steam_running();
                steam = Some((running, Instant::now()));
                running
            }
        };
        // (For as long as the game runs, not only while in front: following a link takes the
        // foreground from the game for a moment, which would send Steam back and forth.)
        let want = STEAM_PAD.load(Ordering::Relaxed) && running;
        if want == FORCED.load(Ordering::Relaxed) {
            since = None;
            continue;
        }
        match since {
            Some((wanted, at)) if wanted == want && at.elapsed() >= SETTLE => {
                // (Steam gone meanwhile, nothing is sent: the link would start it, and its forced
                // layout ended with it.)
                if running {
                    if want { open_link(LAYOUT_APP) } else { back_to_desktop() }
                    eprintln!("[input] Steam's {} layout for the Steam Controller", if want { "game" } else { "desktop" });
                }
                FORCED.store(want, Ordering::Relaxed);
                since = None;
            }
            Some((wanted, _)) if wanted == want => {}
            _ => since = Some((want, Instant::now())),
        }
    }
}

/// Puts Steam back on its desktop layout, then lets it choose again by itself. Clearing the
/// forced app alone (`0`) leaves the game layout on until another window comes to the front,
/// and the desktop layout alone would stay forced, over the layouts of the games Steam starts
/// next (both tried by hand, Dec 2026).
fn back_to_desktop() {
    open_link(DESKTOP_APP);
    // (Each link reaches Steam through a program of its own: the second must not overtake.)
    std::thread::sleep(Duration::from_millis(300));
    open_link(0);
}

/// Follows `steam://forceinputappid/<app>`, without bringing a window forward.
fn open_link(app: u32) {
    let link: Vec<u16> = format!("steam://forceinputappid/{app}").encode_utf16().chain([0]).collect();
    let verb: Vec<u16> = "open".encode_utf16().chain([0]).collect();
    unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), link.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNOACTIVATE) };
}

/// Steam is running: the process it writes into the registry while it runs is alive.
fn steam_running() -> bool {
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain([0]).collect() };
    let (key, name) = (wide("Software\\Valve\\Steam\\ActiveProcess"), wide("pid"));
    let (mut pid, mut size) = (0u32, 4u32);
    let read = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&raw mut pid).cast(), &mut size)
    };
    if read != 0 || pid == 0 {
        return false;
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return false;
    }
    let mut code = 0u32;
    let alive = unsafe { GetExitCodeProcess(process, &mut code) } != 0 && code == STILL_ACTIVE as u32;
    unsafe { CloseHandle(process) };
    alive
}

unsafe extern "system" fn mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && holding_back() {
        // (Windows gives the event's details with the call.)
        let event = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        if event.flags & LLMHF_INJECTED != 0 {
            return 1;
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn keyboard(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && holding_back() {
        let event = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        if event.flags & LLKHF_INJECTED != 0 {
            return 1;
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}
