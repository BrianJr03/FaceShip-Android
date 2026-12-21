//! A virtual gamepad the app drives (touch controls), attached to the SDL the game already runs
//! in the `:game` process. SDL is never linked: `libSDL3.so` is found already loaded
//! (`RTLD_NOLOAD`), so loading this library in the app's main process never brings SDL in. The
//! game reads the pad as it reads any SDL gamepad (`sb4_input`'s SDL reader), through the
//! player's gamepad bindings, so nothing in the game library changes.
//!
//! The pad is SDL's standard virtual gamepad: 15 buttons and 6 axes with SDL's default masks,
//! so joystick button `i` is `SDL_GamepadButton` `i` and axis `i` is `SDL_GamepadAxis` `i`.
//!
//! Threads: every SDL call here takes SDL's joystick lock itself (as SDL's own Android key and
//! motion handlers do from the UI thread), so any thread may call. The state below has its own
//! lock so that attaching and detaching never race each other.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::io::Write;
use std::sync::Mutex;

const LIBRARY: &CStr = c"libSDL3.so";
/// The pad's name, as the game's log and its gamepad list show it. Nothing in it that
/// `PadKind::detect` takes for a PlayStation or Switch pad, so it lays out as an Xbox pad.
const NAME: &CStr = c"FaceShip Touch";
/// `SDL_INIT_GAMEPAD`. The game starts it on its gamepad thread; joysticks are up once its count is.
const INIT_GAMEPAD: u32 = 0x0000_2000;
/// `SDL_JOYSTICK_TYPE_GAMEPAD`.
const JOYSTICK_TYPE_GAMEPAD: u16 = 1;
/// `SDL_GAMEPAD_BUTTON_DPAD_RIGHT + 1`: south, east, west, north, back, guide, start, both
/// stick clicks, both shoulders and the D-pad.
pub const BUTTONS: u16 = 15;
/// `SDL_GAMEPAD_AXIS_COUNT`: both sticks and both triggers.
pub const AXES: u16 = 6;
const LEFT_TRIGGER: i32 = 4;
const RIGHT_TRIGGER: i32 = 5;

/// `SDL_VirtualJoystickDesc` as SDL 3.2 to 3.4 declare it (136 bytes on 64-bit).
#[repr(C)]
pub struct Desc {
    version: u32,
    kind: u16,
    padding: u16,
    vendor_id: u16,
    product_id: u16,
    naxes: u16,
    nbuttons: u16,
    nballs: u16,
    nhats: u16,
    ntouchpads: u16,
    nsensors: u16,
    padding2: [u16; 2],
    button_mask: u32,
    axis_mask: u32,
    name: *const c_char,
    touchpads: *const c_void,
    sensors: *const c_void,
    userdata: *mut c_void,
    callbacks: [Option<unsafe extern "C" fn()>; 8],
}

/// The standard gamepad: SDL fills in the masks (all 15 buttons, all 6 axes) when they are 0.
pub fn desc() -> Desc {
    Desc {
        version: size_of::<Desc>() as u32,
        kind: JOYSTICK_TYPE_GAMEPAD,
        padding: 0,
        vendor_id: 0,
        product_id: 0,
        naxes: AXES,
        nbuttons: BUTTONS,
        nballs: 0,
        nhats: 0,
        ntouchpads: 0,
        nsensors: 0,
        padding2: [0; 2],
        button_mask: 0,
        axis_mask: 0,
        name: NAME.as_ptr(),
        touchpads: std::ptr::null(),
        sensors: std::ptr::null(),
        userdata: std::ptr::null_mut(),
        callbacks: [None; 8],
    }
}

/// `value` for SDL's raw joystick axis `axis`: a stick from -1 to 1 with y up (SDL's y runs
/// down), a trigger from 0 (at rest, SDL's minimum) to 1.
pub fn raw_axis(axis: i32, value: f32) -> i16 {
    let value = if value.is_nan() { 0.0 } else { value };
    match axis {
        LEFT_TRIGGER | RIGHT_TRIGGER => (value.clamp(0.0, 1.0) * 65535.0 - 32768.0).round() as i16,
        1 | 3 => (-value.clamp(-1.0, 1.0) * 32767.0).round() as i16,
        _ => (value.clamp(-1.0, 1.0) * 32767.0).round() as i16,
    }
}

#[repr(C)]
struct Joystick {
    _opaque: [u8; 0],
}

struct Api {
    was_init: unsafe extern "C" fn(u32) -> u32,
    get_error: unsafe extern "C" fn() -> *const c_char,
    attach: unsafe extern "C" fn(*const Desc) -> u32,
    detach: unsafe extern "C" fn(u32) -> bool,
    open: unsafe extern "C" fn(u32) -> *mut Joystick,
    close: unsafe extern "C" fn(*mut Joystick),
    set_button: unsafe extern "C" fn(*mut Joystick, c_int, bool) -> bool,
    set_axis: unsafe extern "C" fn(*mut Joystick, c_int, i16) -> bool,
}

impl Api {
    /// SDL's functions, from the `libSDL3.so` SDLActivity loaded; an error when it is not loaded
    /// in this process.
    // Each function's type is its field's.
    #[allow(clippy::missing_transmute_annotations)]
    fn load() -> Result<Api, String> {
        // SAFETY: RTLD_NOLOAD only finds a library already loaded; it runs no constructors.
        let handle = unsafe { libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_NOW | libc::RTLD_NOLOAD) };
        if handle.is_null() {
            return Err("SDL is not loaded in this process".into());
        }
        macro_rules! function {
            ($name:literal) => {{
                // SAFETY: a symbol of the open handle, looked up by its NUL-ended name.
                let found = unsafe { libc::dlsym(handle, concat!($name, "\0").as_ptr().cast()) };
                if found.is_null() {
                    return Err(format!("SDL has no {}", $name));
                }
                // SAFETY: the field's type is the function's, as SDL's headers declare it.
                unsafe { std::mem::transmute::<*mut c_void, _>(found) }
            }};
        }
        // (The handle is never closed: SDL stays loaded for the life of the process anyway.)
        Ok(Api {
            was_init: function!("SDL_WasInit"),
            get_error: function!("SDL_GetError"),
            attach: function!("SDL_AttachVirtualJoystick"),
            detach: function!("SDL_DetachVirtualJoystick"),
            open: function!("SDL_OpenJoystick"),
            close: function!("SDL_CloseJoystick"),
            set_button: function!("SDL_SetJoystickVirtualButton"),
            set_axis: function!("SDL_SetJoystickVirtualAxis"),
        })
    }

    fn error(&self) -> String {
        // SAFETY: SDL's own string for this thread, or null.
        let text = unsafe { (self.get_error)() };
        if text.is_null() { String::new() } else { unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned() }
    }
}

struct Attached {
    id: u32,
    joystick: *mut Joystick,
}

struct State {
    api: Option<Api>,
    attached: Option<Attached>,
}

// SAFETY: the joystick pointer is only handed to SDL, which locks around every use of it.
unsafe impl Send for State {}

static STATE: Mutex<State> = Mutex::new(State { api: None, attached: None });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// What [`attach`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Attach {
    /// The pad is there (attached now or before), with SDL's id for it.
    Attached(u32),
    /// The game has not started SDL's gamepads yet: ask again in a moment.
    NotYet,
    Failed(String),
}

fn log(text: &str) {
    // In the :game process the game has made stderr its game.log.
    let _ = writeln!(std::io::stderr(), "[touchpad] {text}");
}

/// Attaches the pad once the game has started SDL's gamepads.
pub fn attach() -> Attach {
    let mut state = state();
    if let Some(attached) = &state.attached {
        return Attach::Attached(attached.id);
    }
    if state.api.is_none() {
        match Api::load() {
            Ok(api) => state.api = Some(api),
            Err(why) => return Attach::Failed(why),
        }
    }
    let api = state.api.as_ref().expect("loaded above");
    // SAFETY: SDL_WasInit only reads SDL's counts.
    if unsafe { (api.was_init)(INIT_GAMEPAD) } & INIT_GAMEPAD == 0 {
        return Attach::NotYet;
    }
    let desc = desc();
    // SAFETY: a whole desc whose pointers (the name) outlive the call; SDL copies it.
    let id = unsafe { (api.attach)(&desc) };
    if id == 0 {
        let why = format!("SDL would not attach the virtual gamepad: {}", api.error());
        log(&why);
        return Attach::Failed(why);
    }
    // SAFETY: the id SDL just gave.
    let joystick = unsafe { (api.open)(id) };
    if joystick.is_null() {
        let why = format!("SDL would not open the virtual gamepad: {}", api.error());
        // SAFETY: as above.
        unsafe { (api.detach)(id) };
        log(&why);
        return Attach::Failed(why);
    }
    state.attached = Some(Attached { id, joystick });
    log(&format!("virtual gamepad attached as SDL joystick {id}"));
    Attach::Attached(id)
}

/// Lets go of every button and axis, then detaches the pad. Nothing when it is not attached.
pub fn detach() {
    let mut state = state();
    let Some(attached) = state.attached.take() else { return };
    let Some(api) = state.api.as_ref() else { return };
    // SAFETY: the pad opened in `attach`, closed once here before it is detached.
    unsafe {
        (api.close)(attached.joystick);
        (api.detach)(attached.id);
    }
    log("virtual gamepad detached");
}

/// Holds or lets go of `SDL_GamepadButton` `button`. False when the pad is not attached or SDL refuses.
pub fn set_button(button: i32, down: bool) -> bool {
    let state = state();
    let (Some(api), Some(attached)) = (state.api.as_ref(), state.attached.as_ref()) else { return false };
    if !(0..i32::from(BUTTONS)).contains(&button) {
        return false;
    }
    // SAFETY: the open pad, a button it has.
    unsafe { (api.set_button)(attached.joystick, button, down) }
}

/// Puts `SDL_GamepadAxis` `axis` at `value` ([`raw_axis`]). False when the pad is not attached or SDL refuses.
pub fn set_axis(axis: i32, value: f32) -> bool {
    let state = state();
    let (Some(api), Some(attached)) = (state.api.as_ref(), state.attached.as_ref()) else { return false };
    if !(0..i32::from(AXES)).contains(&axis) {
        return false;
    }
    // SAFETY: the open pad, an axis it has.
    unsafe { (api.set_axis)(attached.joystick, axis, raw_axis(axis, value)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desc_is_sdls_size_and_layout() {
        assert_eq!(size_of::<Desc>(), 136);
        let d = desc();
        assert_eq!(d.version, 136);
        assert_eq!((d.kind, d.naxes, d.nbuttons), (JOYSTICK_TYPE_GAMEPAD, 6, 15));
        assert_eq!(std::mem::offset_of!(Desc, button_mask), 28);
        assert_eq!(std::mem::offset_of!(Desc, name), 40);
        assert_eq!(std::mem::offset_of!(Desc, userdata), 64);
    }

    #[test]
    fn sticks_turn_y_round_and_triggers_rest_at_sdls_minimum() {
        assert_eq!(raw_axis(0, 1.0), 32767);
        assert_eq!(raw_axis(0, -1.0), -32767);
        assert_eq!(raw_axis(1, 1.0), -32767, "stick up is SDL's negative y");
        assert_eq!(raw_axis(3, -1.0), 32767);
        assert_eq!(raw_axis(2, 0.0), 0);
        assert_eq!(raw_axis(LEFT_TRIGGER, 0.0), -32768);
        assert_eq!(raw_axis(RIGHT_TRIGGER, 1.0), 32767);
        assert_eq!(raw_axis(0, 3.0), 32767);
        assert_eq!(raw_axis(RIGHT_TRIGGER, -1.0), -32768);
        assert_eq!(raw_axis(0, f32::NAN), 0);
    }

    #[test]
    fn nothing_is_sent_before_attaching() {
        assert!(!set_button(0, true));
        assert!(!set_axis(0, 1.0));
        detach();
    }

    #[test]
    fn attaching_without_sdl_loaded_fails_plainly() {
        assert!(matches!(attach(), Attach::Failed(_)));
    }
}
