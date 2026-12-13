//! The player's keyboard, mouse and gamepads, mapped through their bindings (the launcher's
//! input settings) to one Wii Remote with a Nunchuk.
//!
//! The window reports keys, mouse buttons, the cursor and focus as they happen; the game asks
//! for a [`Remote`] whenever it reads its controller. Gamepads are read at that moment.

pub mod kpad;
pub mod scancode;
#[cfg(windows)]
mod xinput;

use sb4_settings::{
    Action, GamepadBind, InputBind, InputSettings, Key, MouseButton, PadAxis, PadButton,
    PointerSource,
};
use std::sync::Mutex;
use std::time::Instant;

/// Wii Remote and Nunchuk buttons in [`Remote::buttons`]. (The game's own bit layout is
/// applied where the game reads them.)
pub mod button {
    pub const A: u32 = 1 << 0;
    pub const B: u32 = 1 << 1;
    pub const ONE: u32 = 1 << 2;
    pub const TWO: u32 = 1 << 3;
    pub const PLUS: u32 = 1 << 4;
    pub const MINUS: u32 = 1 << 5;
    /// The D-pad, as seen holding the remote pointed at the screen.
    pub const UP: u32 = 1 << 7;
    pub const DOWN: u32 = 1 << 8;
    pub const LEFT: u32 = 1 << 9;
    pub const RIGHT: u32 = 1 << 10;
    /// Nunchuk buttons.
    pub const Z: u32 = 1 << 11;
    pub const C: u32 = 1 << 12;
}

/// What the player is doing with the Wii Remote and Nunchuk right now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Remote {
    /// Held buttons ([`button`]).
    pub buttons: u32,
    /// Nunchuk stick: x right, y up, within the unit circle.
    pub stick: [f32; 2],
    /// Where the remote points: x right, y down, -1 to 1 across the picture the game draws.
    /// `None` when it points off screen.
    pub pointer: Option<[f32; 2]>,
    /// The shake binding is held.
    pub shake: bool,
}

/// A menu of the PC port's own being worked, as held now: the four directions, choosing and
/// going back, and both stick presses together (what opens the settings menu).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Nav {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub accept: bool,
    pub back: bool,
    pub both_sticks: bool,
}

impl Nav {
    /// Held on either.
    pub fn or(self, other: Nav) -> Nav {
        Nav {
            up: self.up || other.up,
            down: self.down || other.down,
            left: self.left || other.left,
            right: self.right || other.right,
            accept: self.accept || other.accept,
            back: self.back || other.back,
            both_sticks: self.both_sticks || other.both_sticks,
        }
    }

    /// The directions of a stick pushed past halfway (x right, y up).
    pub fn from_stick(v: [f32; 2]) -> Nav {
        const PAST: f32 = 0.5;
        Nav { up: v[1] > PAST, down: v[1] < -PAST, left: v[0] < -PAST, right: v[0] > PAST, ..Nav::default() }
    }
}

/// One gamepad's state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pad {
    /// Held buttons, one bit per [`PadButton`] in declaration order.
    buttons: u32,
    /// [`PadAxis`] values in declaration order: sticks -1 to 1 (y up), triggers 0 to 1.
    axes: [f32; 6],
}

impl Pad {
    fn button_index(b: PadButton) -> usize {
        PadButton::ALL.iter().position(|&x| x == b).unwrap()
    }

    fn axis_index(a: PadAxis) -> usize {
        PadAxis::ALL.iter().position(|&x| x == a).unwrap()
    }

    pub fn set_button(&mut self, b: PadButton, held: bool) {
        let bit = 1 << Self::button_index(b);
        if held {
            self.buttons |= bit;
        } else {
            self.buttons &= !bit;
        }
    }

    pub fn button(&self, b: PadButton) -> bool {
        self.buttons & (1 << Self::button_index(b)) != 0
    }

    pub fn set_axis(&mut self, a: PadAxis, v: f32) {
        self.axes[Self::axis_index(a)] = v;
    }

    pub fn axis(&self, a: PadAxis) -> f32 {
        self.axes[Self::axis_index(a)]
    }

    /// The left (`true`) or right stick: x right, y up, each -1 to 1.
    pub fn stick(&self, left: bool) -> [f32; 2] {
        match left {
            true => [self.axis(PadAxis::LeftStickX), self.axis(PadAxis::LeftStickY)],
            false => [self.axis(PadAxis::RightStickX), self.axis(PadAxis::RightStickY)],
        }
    }

    /// True while the input of `bind` is held past `threshold`, as the game takes a binding for
    /// held (an analog trigger also counts as its button).
    pub fn is_held(&self, bind: GamepadBind, threshold: f32) -> bool {
        match bind {
            GamepadBind::Button(PadButton::LeftTrigger2) => self.button(PadButton::LeftTrigger2) || self.axis(PadAxis::LeftZ) >= threshold,
            GamepadBind::Button(PadButton::RightTrigger2) => self.button(PadButton::RightTrigger2) || self.axis(PadAxis::RightZ) >= threshold,
            GamepadBind::Button(b) => self.button(b),
            GamepadBind::Axis(a, dir) => self.axis(a) * dir.sign() >= threshold,
        }
    }

    /// What was just pressed or pushed, for binding it to an action: a button that went down
    /// since `before`, or a stick or trigger that came past `past` from within `rest`. A
    /// trigger is given as its button, which is how the game reads one.
    pub fn newly_pressed(&self, before: &Pad, rested: &mut [bool; 6], rest: f32, past: f32) -> Option<GamepadBind> {
        let mut found = None;
        for &b in PadButton::ALL {
            if self.button(b) && !before.button(b) {
                found = Some(GamepadBind::Button(b));
            }
        }
        for (slot, &a) in PadAxis::ALL.iter().enumerate() {
            let v = self.axis(a);
            if v.abs() < rest {
                rested[slot] = true;
            } else if v.abs() >= past && rested[slot] {
                rested[slot] = false;
                found = Some(match a {
                    PadAxis::LeftZ => GamepadBind::Button(PadButton::LeftTrigger2),
                    PadAxis::RightZ => GamepadBind::Button(PadButton::RightTrigger2),
                    _ => GamepadBind::Axis(a, if v > 0.0 { sb4_settings::AxisDirection::Positive } else { sb4_settings::AxisDirection::Negative }),
                });
            }
        }
        found
    }

    /// Buttons held on either; each axis from whichever is further from rest.
    pub fn merge(&self, other: &Pad) -> Pad {
        let mut out = Pad { buttons: self.buttons | other.buttons, axes: self.axes };
        for (a, b) in out.axes.iter_mut().zip(other.axes) {
            if b.abs() > a.abs() {
                *a = b;
            }
        }
        out
    }
}

/// Keyboard and mouse state reported by the window.
#[derive(Clone, Debug)]
struct Desk {
    keys: Vec<bool>,
    mouse: [bool; 5],
    /// Pressed since the last sample, even if already released: a tap shorter than a frame
    /// still counts once.
    tapped_keys: Vec<bool>,
    tapped_mouse: [bool; 5],
    /// Cursor in picture coordinates (x right, y down, -1 to 1 across the picture).
    cursor: Option<[f32; 2]>,
}

impl Default for Desk {
    fn default() -> Self {
        Self {
            keys: vec![false; Key::ALL.len()],
            mouse: [false; 5],
            tapped_keys: vec![false; Key::ALL.len()],
            tapped_mouse: [false; 5],
            cursor: None,
        }
    }
}

impl Desk {
    fn key(&self, k: Key) -> bool {
        self.keys[k as usize] || self.tapped_keys[k as usize]
    }

    fn mouse(&self, b: MouseButton) -> bool {
        self.mouse[mouse_index(b)] || self.tapped_mouse[mouse_index(b)]
    }

    fn clear_taps(&mut self) {
        self.tapped_keys.fill(false);
        self.tapped_mouse = [false; 5];
    }

    fn release_all(&mut self) {
        self.keys.fill(false);
        self.mouse = [false; 5];
        self.clear_taps();
    }
}

fn mouse_index(b: MouseButton) -> usize {
    MouseButton::ALL.iter().position(|&x| x == b).unwrap()
}

/// How far an action's binding is pushed, 0 to 1.
fn keyboard_value(desk: &Desk, bind: Option<InputBind>) -> f32 {
    let held = match bind {
        Some(InputBind::Key(k)) => desk.key(k),
        Some(InputBind::Mouse(b)) => desk.mouse(b),
        None => false,
    };
    if held { 1.0 } else { 0.0 }
}

fn gamepad_value(pad: &Pad, bind: Option<GamepadBind>, settings: &InputSettings) -> f32 {
    match bind {
        // The analog triggers also work as buttons.
        Some(GamepadBind::Button(PadButton::LeftTrigger2)) => {
            press(pad.button(PadButton::LeftTrigger2) || pad.axis(PadAxis::LeftZ) >= settings.trigger_threshold)
        }
        Some(GamepadBind::Button(PadButton::RightTrigger2)) => {
            press(pad.button(PadButton::RightTrigger2) || pad.axis(PadAxis::RightZ) >= settings.trigger_threshold)
        }
        Some(GamepadBind::Button(b)) => press(pad.button(b)),
        Some(GamepadBind::Axis(a, dir)) => (pad.axis(a) * dir.sign()).max(0.0),
        None => 0.0,
    }
}

fn press(held: bool) -> f32 {
    if held { 1.0 } else { 0.0 }
}

/// Drops a stick vector inside the deadzone and rescales the rest to start from zero.
fn deadzone(v: [f32; 2], zone: f32) -> [f32; 2] {
    let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if len <= zone || len == 0.0 {
        return [0.0, 0.0];
    }
    let scaled = ((len - zone) / (1.0 - zone)).min(1.0);
    [v[0] / len * scaled, v[1] / len * scaled]
}

fn clamp_unit(v: [f32; 2]) -> [f32; 2] {
    let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if len > 1.0 { [v[0] / len, v[1] / len] } else { v }
}

const BUTTONS: [(Action, u32); 12] = [
    (Action::A, button::A),
    (Action::B, button::B),
    (Action::Z, button::Z),
    (Action::C, button::C),
    (Action::One, button::ONE),
    (Action::Two, button::TWO),
    (Action::Plus, button::PLUS),
    (Action::Minus, button::MINUS),
    (Action::DpadUp, button::UP),
    (Action::DpadDown, button::DOWN),
    (Action::DpadLeft, button::LEFT),
    (Action::DpadRight, button::RIGHT),
];

/// Buttons, stick and shake from the keyboard, mouse and gamepad through the bindings.
fn map(settings: &InputSettings, desk: &Desk, pad: Option<&Pad>) -> Remote {
    let key = |a: Action| keyboard_value(desk, settings.keyboard.get(a));
    let padv = |a: Action| pad.map_or(0.0, |p| gamepad_value(p, settings.gamepad.get(a), settings));

    let mut remote = Remote::default();
    for (action, bit) in BUTTONS {
        // A stick bound to a button counts once it is pushed past the trigger threshold.
        if key(action) > 0.5 || padv(action) >= settings.trigger_threshold {
            remote.buttons |= bit;
        }
    }
    remote.shake = key(Action::Shake) > 0.5 || padv(Action::Shake) >= settings.trigger_threshold;

    let keys = [key(Action::StickRight) - key(Action::StickLeft), key(Action::StickUp) - key(Action::StickDown)];
    let keys = clamp_unit(keys);
    let analog = [padv(Action::StickRight) - padv(Action::StickLeft), padv(Action::StickUp) - padv(Action::StickDown)];
    let analog = clamp_unit(deadzone(analog, settings.stick_deadzone));
    let len = |v: [f32; 2]| v[0] * v[0] + v[1] * v[1];
    remote.stick = if len(keys) >= len(analog) { keys } else { analog };
    remote
}

/// Pointer speed from the right stick at full tilt and sensitivity 1, in picture widths per
/// second (the picture is 2 units wide).
const STICK_POINTER_SPEED: f32 = 1.6;

struct Host {
    settings: InputSettings,
    desk: Desk,
    /// Buttons pressed by [`tap`], for the next sample only.
    tapped: u32,
    /// A shake of the remote asked for by [`tap_shake`], for the next sample only.
    tapped_shake: bool,
    /// Buttons held by [`hold`] until it says otherwise.
    held: u32,
    focused: bool,
    /// Only scripted presses count (a scripted run that should not depend on the mouse).
    scripted_only: bool,
    /// Where a scripted run points the remote, set by [`point`].
    scripted_pointer: Option<[f32; 2]>,
    /// Where a scripted run holds the Nunchuk stick, set by [`stick`].
    scripted_stick: [f32; 2],
    /// Pointer driven by the right stick.
    stick_pointer: [f32; 2],
    /// What the VR headset's controllers are doing, set by [`vr`].
    vr: Option<Remote>,
    /// The game wants the remote's motor on.
    rumbling: bool,
    /// A menu of the PC port's is open: the game is told nothing is held.
    menu_open: bool,
    last_sample: Option<Instant>,
    #[cfg(windows)]
    pads: Option<xinput::Gamepads>,
}

impl Host {
    fn new() -> Self {
        Self {
            settings: InputSettings::default(),
            desk: Desk::default(),
            tapped: 0,
            tapped_shake: false,
            held: 0,
            focused: true,
            scripted_only: false,
            scripted_pointer: None,
            scripted_stick: [0.0, 0.0],
            stick_pointer: [0.0, 0.0],
            vr: None,
            rumbling: false,
            menu_open: false,
            last_sample: None,
            #[cfg(windows)]
            pads: None,
        }
    }

    fn read_pad(&mut self) -> Option<Pad> {
        #[cfg(windows)]
        {
            self.pads.get_or_insert_with(xinput::Gamepads::new).read()
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    fn sample(&mut self) -> Remote {
        let now = Instant::now();
        let dt = self.last_sample.map_or(0.0, |t| (now - t).as_secs_f32().min(0.1));
        self.last_sample = Some(now);
        // The headset's controllers count whatever window has the focus: the player is in the
        // headset, not at the desk.
        let vr = self.vr.filter(|_| !self.scripted_only);
        if self.menu_open && !self.scripted_only {
            // What is pressed works the menu, not the game; taps made for the menu stay there.
            self.tapped = 0;
            self.tapped_shake = false;
            self.desk.clear_taps();
            return Remote::default();
        }
        if !self.focused || self.scripted_only {
            // Scripted presses and pointing still count; the player's input goes to another window.
            let scripted = Remote {
                buttons: std::mem::take(&mut self.tapped) | self.held,
                pointer: self.scripted_pointer,
                stick: self.scripted_stick,
                shake: std::mem::take(&mut self.tapped_shake),
                ..Remote::default()
            };
            return vr.map_or(scripted, |vr| join(scripted, vr));
        }
        let pad = self.read_pad();
        let mut remote = map(&self.settings, &self.desk, pad.as_ref());
        remote.buttons |= std::mem::take(&mut self.tapped) | self.held;
        remote.shake |= std::mem::take(&mut self.tapped_shake);
        self.desk.clear_taps();
        remote.pointer = match self.settings.pointer_source {
            PointerSource::Mouse => self.desk.cursor.filter(|c| c.iter().all(|v| (-1.0..=1.0).contains(v))),
            PointerSource::RightStick => {
                let s = self.settings.pointer_sensitivity * STICK_POINTER_SPEED * dt;
                if let Some(pad) = &pad {
                    let v = [pad.axis(PadAxis::RightStickX), pad.axis(PadAxis::RightStickY)];
                    let v = deadzone(v, self.settings.pointer_deadzone);
                    self.stick_pointer[0] = (self.stick_pointer[0] + v[0] * s).clamp(-1.0, 1.0);
                    // Stick up moves the pointer up the screen.
                    self.stick_pointer[1] = (self.stick_pointer[1] - v[1] * s).clamp(-1.0, 1.0);
                    if pad.button(PadButton::RightThumb) && !self.bound(GamepadBind::Button(PadButton::RightThumb)) {
                        self.stick_pointer = [0.0, 0.0];
                    }
                }
                Some(self.stick_pointer)
            }
        };
        vr.map_or(remote, |vr| join(remote, vr))
    }

    fn set_rumble(&mut self, on: bool) {
        #[cfg(windows)]
        if let Some(pads) = self.pads.as_mut() {
            pads.rumble(on);
        }
        #[cfg(not(windows))]
        let _ = on;
    }

    fn nav(&mut self) -> Nav {
        if !self.focused || self.scripted_only {
            return Nav::default();
        }
        let key = |k: Key| self.desk.key(k);
        let mut nav = Nav {
            up: key(Key::ArrowUp),
            down: key(Key::ArrowDown),
            left: key(Key::ArrowLeft),
            right: key(Key::ArrowRight),
            accept: key(Key::Enter) || key(Key::NumpadEnter) || key(Key::Space),
            back: key(Key::Escape) || key(Key::Backspace),
            both_sticks: false,
        };
        if let Some(pad) = self.read_pad() {
            let stick = deadzone([pad.axis(PadAxis::LeftStickX), pad.axis(PadAxis::LeftStickY)], self.settings.stick_deadzone);
            nav = nav.or(Nav::from_stick(stick)).or(Nav {
                up: pad.button(PadButton::DPadUp),
                down: pad.button(PadButton::DPadDown),
                left: pad.button(PadButton::DPadLeft),
                right: pad.button(PadButton::DPadRight),
                accept: pad.button(PadButton::South),
                back: pad.button(PadButton::East),
                both_sticks: pad.button(PadButton::LeftThumb) && pad.button(PadButton::RightThumb),
            });
        }
        nav
    }

    fn bound(&self, bind: GamepadBind) -> bool {
        self.settings.gamepad.iter().any(|(_, b)| b == Some(bind))
    }

    /// Every key and mouse button held now (or tapped since the game last read them).
    fn held(&self) -> Vec<InputBind> {
        if !self.focused || self.scripted_only {
            return Vec::new();
        }
        let keys = Key::ALL.iter().filter(|&&k| self.desk.key(k)).map(|&k| InputBind::Key(k));
        let mouse = MouseButton::ALL.iter().filter(|&&b| self.desk.mouse(b)).map(|&b| InputBind::Mouse(b));
        keys.chain(mouse).collect()
    }
}

/// Two ways of playing at once: buttons and shakes from either, the stick pushed further, and
/// the headset's controller pointing when it points at the screen (it switches by itself).
fn join(desk: Remote, vr: Remote) -> Remote {
    let further = |a: [f32; 2], b: [f32; 2]| if a[0] * a[0] + a[1] * a[1] >= b[0] * b[0] + b[1] * b[1] { a } else { b };
    Remote {
        buttons: desk.buttons | vr.buttons,
        stick: further(desk.stick, vr.stick),
        pointer: vr.pointer.or(desk.pointer),
        shake: desk.shake || vr.shake,
    }
}

static HOST: Mutex<Option<Host>> = Mutex::new(None);

fn with_host<R>(f: impl FnOnce(&mut Host) -> R) -> R {
    let mut host = HOST.lock().unwrap_or_else(|e| e.into_inner());
    f(host.get_or_insert_with(Host::new))
}

/// Uses these bindings and options from now on.
pub fn configure(settings: InputSettings) {
    with_host(|h| h.settings = settings);
}

/// A key went down or up.
pub fn key(key: Key, down: bool) {
    with_host(|h| {
        h.desk.keys[key as usize] = down;
        if down {
            h.desk.tapped_keys[key as usize] = true;
        }
    });
}

/// A mouse button went down or up.
pub fn mouse_button(button: MouseButton, down: bool) {
    with_host(|h| {
        let i = mouse_index(button);
        h.desk.mouse[i] = down;
        if down {
            h.desk.tapped_mouse[i] = true;
        }
    });
}

/// The cursor moved: picture coordinates (x right, y down, -1 to 1 across the picture), or
/// `None` when it left the window.
pub fn cursor(position: Option<[f32; 2]>) {
    with_host(|h| h.desk.cursor = position);
}

/// The window gained or lost the keyboard focus. Losing it releases every key and button.
pub fn focus(focused: bool) {
    with_host(|h| {
        h.focused = focused;
        if !focused {
            h.desk.release_all();
            h.set_rumble(false);
        }
    });
}

/// Presses `buttons` ([`button`]) for the next sample, whatever the player holds (for
/// scripted test runs).
pub fn tap(buttons: u32) {
    with_host(|h| h.tapped |= buttons);
}

/// Shakes the remote once (the spin) at the next sample, whatever the player does (for scripted test runs).
pub fn tap_shake() {
    with_host(|h| h.tapped_shake = true);
}

/// Holds exactly `buttons` ([`button`]) from now on, on top of taps, until the next call (`0` lets go).
pub fn hold(buttons: u32) {
    with_host(|h| h.held = buttons);
}

/// From now on the remote only does what [`tap`] and [`point`] say: keys, mouse, gamepads and
/// the player's pointer are ignored, so a scripted run plays out the same wherever the mouse is.
pub fn scripted_only() {
    with_host(|h| h.scripted_only = true);
}

/// Points the remote at `position` (picture coordinates, as for [`cursor`]) in a scripted run,
/// or away from the screen with `None`.
pub fn point(position: Option<[f32; 2]>) {
    with_host(|h| h.scripted_pointer = position);
}

/// Holds the Nunchuk stick at `position` (x right, y up, kept within the unit circle) in a
/// scripted run; `[0, 0]` lets go.
pub fn stick(position: [f32; 2]) {
    with_host(|h| h.scripted_stick = clamp_unit(position));
}

/// Turns the gamepads' rumble on or off (the Wii Remote's motor).
pub fn rumble(on: bool) {
    with_host(|h| {
        h.rumbling = on;
        h.set_rumble(on && h.focused);
    });
}

/// The game wants the remote's motor on (for the VR controller to rumble).
pub fn rumbling() -> bool {
    with_host(|h| h.rumbling)
}

/// What the VR headset's controllers are doing now, as a remote and Nunchuk, played along
/// with everything else; `None` when none is in use.
pub fn vr(remote: Option<Remote>) {
    with_host(|h| h.vr = remote);
}

/// True when the mouse drives the pointer, so the window should hide its own cursor over the
/// picture (the game draws one).
pub fn mouse_points() -> bool {
    with_host(|h| h.settings.pointer_source == PointerSource::Mouse)
}

/// The remote and Nunchuk as the player is holding them now.
pub fn sample() -> Remote {
    with_host(Host::sample)
}

/// The keyboard and gamepads as a menu of the PC port's reads them: the arrow keys, Enter or
/// Space to choose and Esc or Backspace to go back; the gamepad's D-pad or left stick, A (or
/// Cross) and B (or Circle). Leaves what the game reads as it is. Nothing while the window is not
/// in front.
pub fn nav() -> Nav {
    with_host(Host::nav)
}

/// The keys and mouse buttons held now, for a menu of the PC port's that shows or takes
/// bindings. None while the window is not in front.
pub fn held() -> Vec<InputBind> {
    with_host(|h| h.held())
}

/// The gamepads as they are now (all of them combined), for such a menu: `None` with none
/// connected, or while the window is not in front.
pub fn pad() -> Option<Pad> {
    with_host(|h| if h.focused && !h.scripted_only { h.read_pad() } else { None })
}

/// The bindings and options in use (see [`configure`]).
pub fn settings() -> InputSettings {
    with_host(|h| h.settings.clone())
}

/// Opens or closes the game's ears: while a menu of the PC port's is open the game reads nothing
/// held, so working the menu never moves Mario.
pub fn menu_open(open: bool) {
    with_host(|h| h.menu_open = open);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desk(keys: &[Key], mouse: &[MouseButton]) -> Desk {
        let mut d = Desk::default();
        for &k in keys {
            d.keys[k as usize] = true;
        }
        for &b in mouse {
            d.mouse[mouse_index(b)] = true;
        }
        d
    }

    #[test]
    fn default_keyboard_layout() {
        let s = InputSettings::default();
        let r = map(&s, &desk(&[Key::KeyW, Key::KeyD, Key::Space], &[MouseButton::Left, MouseButton::Right]), None);
        assert_eq!(r.buttons, button::A | button::B);
        assert!(r.shake);
        let d = std::f32::consts::FRAC_1_SQRT_2;
        assert!((r.stick[0] - d).abs() < 1e-6 && (r.stick[1] - d).abs() < 1e-6, "{:?}", r.stick);
        let r = map(&s, &desk(&[Key::KeyS, Key::ShiftLeft, Key::KeyC, Key::Escape], &[]), None);
        assert_eq!(r.stick, [0.0, -1.0]);
        // Escape was the HOME button's key; the PC port has no HOME button.
        assert_eq!(r.buttons, button::Z | button::C);
        assert!(!r.shake);
    }

    #[test]
    fn default_gamepad_layout() {
        let s = InputSettings::default();
        let mut pad = Pad::default();
        pad.set_button(PadButton::South, true);
        pad.set_button(PadButton::West, true);
        pad.set_axis(PadAxis::LeftStickX, 0.1); // inside the deadzone
        pad.set_axis(PadAxis::LeftZ, 0.2); // below the trigger threshold
        pad.set_axis(PadAxis::RightZ, 0.9); // past it
        let r = map(&s, &Desk::default(), Some(&pad));
        assert_eq!(r.buttons, button::A | button::B);
        assert!(r.shake);
        assert_eq!(r.stick, [0.0, 0.0]);

        pad.set_axis(PadAxis::LeftStickY, -1.0);
        pad.set_axis(PadAxis::LeftStickX, 0.0);
        let r = map(&s, &Desk::default(), Some(&pad));
        assert!((r.stick[1] + 1.0).abs() < 1e-6, "{:?}", r.stick);
    }

    #[test]
    fn deadzone_rescales() {
        assert_eq!(deadzone([0.1, 0.0], 0.15), [0.0, 0.0]);
        let v = deadzone([0.575, 0.0], 0.15);
        assert!((v[0] - 0.5).abs() < 1e-6);
        assert!((deadzone([1.0, 0.0], 0.15)[0] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn pads_merge() {
        let mut a = Pad::default();
        a.set_button(PadButton::South, true);
        a.set_axis(PadAxis::LeftStickX, 0.3);
        let mut b = Pad::default();
        b.set_button(PadButton::East, true);
        b.set_axis(PadAxis::LeftStickX, -0.8);
        let m = a.merge(&b);
        assert!(m.button(PadButton::South) && m.button(PadButton::East));
        assert_eq!(m.axis(PadAxis::LeftStickX), -0.8);
    }

    #[test]
    fn pointer_from_mouse_and_focus() {
        let mut h = Host::new();
        h.desk.cursor = Some([0.5, -0.25]);
        assert_eq!(h.sample().pointer, Some([0.5, -0.25]));
        h.desk.cursor = Some([1.2, 0.0]); // over the black bars
        assert_eq!(h.sample().pointer, None);
        h.desk.keys[Key::Space as usize] = true;
        h.focused = false;
        assert_eq!(h.sample(), Remote::default());
    }

    #[test]
    fn a_scripted_run_points_only_where_told() {
        let mut h = Host::new();
        h.scripted_only = true;
        h.desk.cursor = Some([0.5, -0.25]);
        assert_eq!(h.sample().pointer, None);
        h.scripted_pointer = Some([-0.5, 0.25]);
        assert_eq!(h.sample().pointer, Some([-0.5, 0.25]));
    }

    #[test]
    fn a_scripted_hold_lasts_and_a_scripted_shake_counts_once() {
        let mut h = Host::new();
        h.scripted_only = true;
        h.held = button::A | button::Z;
        h.tapped_shake = true;
        let first = h.sample();
        assert_eq!((first.buttons, first.shake), (button::A | button::Z, true));
        let second = h.sample();
        assert_eq!((second.buttons, second.shake), (button::A | button::Z, false));
        h.held = 0;
        assert_eq!(h.sample().buttons, 0);
    }

    #[test]
    fn an_open_menu_keeps_the_game_from_hearing_anything() {
        let mut h = Host::new();
        h.desk.keys[Key::Space as usize] = true;
        h.desk.tapped_keys[Key::KeyW as usize] = true;
        h.vr = Some(Remote { buttons: button::A, ..Remote::default() });
        h.menu_open = true;
        assert_eq!(h.sample(), Remote::default());
        // The keys still work the menu.
        let nav = h.nav();
        assert!(nav.accept && !nav.back && !nav.up);
        h.menu_open = false;
        // A tap made while the menu was open is not replayed to the game afterwards.
        assert_eq!(h.sample().buttons, button::A);
        assert_eq!(h.sample().stick, [0.0, 0.0]);
    }

    #[test]
    fn menus_read_the_arrows_and_sticks() {
        let mut h = Host::new();
        h.desk.keys[Key::ArrowLeft as usize] = true;
        h.desk.keys[Key::Escape as usize] = true;
        let nav = h.nav();
        assert!(nav.left && nav.back && !nav.right && !nav.accept);
        h.focused = false;
        assert_eq!(h.nav(), Nav::default());
        assert_eq!(Nav::from_stick([0.0, 0.9]), Nav { up: true, ..Nav::default() });
        assert_eq!(Nav::from_stick([0.3, -0.2]), Nav::default());
        let both = Nav { left: true, ..Nav::default() }.or(Nav { accept: true, ..Nav::default() });
        assert!(both.left && both.accept);
    }

    #[test]
    fn a_menu_sees_what_is_held_and_what_was_just_pressed() {
        let mut h = Host::new();
        h.desk.keys[Key::KeyQ as usize] = true;
        h.desk.mouse[mouse_index(MouseButton::Right)] = true;
        assert_eq!(h.held(), vec![InputBind::Key(Key::KeyQ), InputBind::Mouse(MouseButton::Right)]);
        h.focused = false;
        assert!(h.held().is_empty());

        // A button going down, then a stick and a trigger coming from rest.
        let (rest, past) = (0.25, 0.6);
        let mut rested = [true; 6];
        let before = Pad::default();
        let mut pad = Pad::default();
        pad.set_button(PadButton::North, true);
        assert_eq!(pad.newly_pressed(&before, &mut rested, rest, past), Some(GamepadBind::Button(PadButton::North)));
        assert_eq!(pad.newly_pressed(&pad, &mut rested, rest, past), None, "held, not pressed again");
        let before = pad;
        pad.set_axis(PadAxis::LeftStickY, -0.9);
        let down = GamepadBind::Axis(PadAxis::LeftStickY, sb4_settings::AxisDirection::Negative);
        assert_eq!(pad.newly_pressed(&before, &mut rested, rest, past), Some(down));
        assert_eq!(pad.newly_pressed(&pad, &mut rested, rest, past), None, "not until it has been back at rest");
        assert!(pad.is_held(down, 0.5));
        pad.set_axis(PadAxis::LeftStickY, 0.0);
        pad.set_axis(PadAxis::RightZ, 1.0);
        let trigger = GamepadBind::Button(PadButton::RightTrigger2);
        assert_eq!(pad.newly_pressed(&pad, &mut rested, rest, past), Some(trigger), "a trigger is its button");
        assert!(pad.is_held(trigger, 0.5) && !pad.is_held(down, 0.5));
        assert_eq!(pad.stick(true), [0.0, 0.0]);
    }

    #[test]
    fn a_tap_between_samples_counts_once() {
        let mut h = Host::new();
        h.desk.tapped_keys[Key::Space as usize] = true; // pressed and released before the read
        assert_eq!(h.sample().buttons, button::A);
        assert_eq!(h.sample().buttons, 0);
    }
}
