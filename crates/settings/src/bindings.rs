//! Input bindings: one keyboard/mouse binding and one gamepad binding per Wii Remote + Nunchuk
//! action.
//!
//! In TOML each binding is a string, and an empty string means "not bound":
//!
//! ```toml
//! [input.keyboard]
//! stick_up = "KeyW"        # a key, spelled like winit's `KeyCode`
//! b = "Mouse:Left"         # a mouse button
//! shake = ""               # not bound
//!
//! [input.gamepad]
//! a = "Button:South"       # a gamepad button
//! stick_up = "Axis:LeftStickY+"   # an axis pushed in one direction
//! ```

use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::marker::PhantomData;
use std::str::FromStr;

/// A binding string that could not be understood.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseBindError(pub String);

impl fmt::Display for ParseBindError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown binding `{}`", self.0)
    }
}

impl std::error::Error for ParseBindError {}

/// Declares a plain enum with a stable name (used in the settings file) and a short label (shown
/// to the player) for every variant.
macro_rules! named_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident { $( $variant:ident => $label:expr ),+ $(,)? }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum $name { $( $variant ),+ }

        impl $name {
            /// Every variant, in declaration order.
            pub const ALL: &'static [$name] = &[ $( $name::$variant ),+ ];

            /// The spelling used in the settings file.
            pub fn name(self) -> &'static str {
                match self { $( $name::$variant => stringify!($variant) ),+ }
            }

            /// A short label for menus.
            pub fn label(self) -> &'static str {
                match self { $( $name::$variant => $label ),+ }
            }

            /// The inverse of [`Self::name`].
            pub fn from_name(name: &str) -> Option<Self> {
                match name { $( stringify!($variant) => Some($name::$variant), )+ _ => None }
            }
        }
    };
}

named_enum! {
    /// A keyboard key by physical position. The names match the variants of winit's `KeyCode`.
    pub enum Key {
        KeyA => "A", KeyB => "B", KeyC => "C", KeyD => "D", KeyE => "E", KeyF => "F", KeyG => "G",
        KeyH => "H", KeyI => "I", KeyJ => "J", KeyK => "K", KeyL => "L", KeyM => "M", KeyN => "N",
        KeyO => "O", KeyP => "P", KeyQ => "Q", KeyR => "R", KeyS => "S", KeyT => "T", KeyU => "U",
        KeyV => "V", KeyW => "W", KeyX => "X", KeyY => "Y", KeyZ => "Z",
        Digit0 => "0", Digit1 => "1", Digit2 => "2", Digit3 => "3", Digit4 => "4",
        Digit5 => "5", Digit6 => "6", Digit7 => "7", Digit8 => "8", Digit9 => "9",
        F1 => "F1", F2 => "F2", F3 => "F3", F4 => "F4", F5 => "F5", F6 => "F6",
        F7 => "F7", F8 => "F8", F9 => "F9", F10 => "F10", F11 => "F11", F12 => "F12",
        ArrowUp => "Up", ArrowDown => "Down", ArrowLeft => "Left", ArrowRight => "Right",
        Space => "Space", Enter => "Enter", Escape => "Esc", Tab => "Tab",
        Backspace => "Backspace", CapsLock => "Caps Lock",
        ShiftLeft => "L Shift", ShiftRight => "R Shift",
        ControlLeft => "L Ctrl", ControlRight => "R Ctrl",
        AltLeft => "L Alt", AltRight => "R Alt",
        Insert => "Insert", Delete => "Delete", Home => "Home", End => "End",
        PageUp => "Page Up", PageDown => "Page Down",
        Minus => "-", Equal => "=", BracketLeft => "[", BracketRight => "]", Backslash => "\\",
        Semicolon => ";", Quote => "'", Comma => ",", Period => ".", Slash => "/",
        Backquote => "`",
        Numpad0 => "Num 0", Numpad1 => "Num 1", Numpad2 => "Num 2", Numpad3 => "Num 3",
        Numpad4 => "Num 4", Numpad5 => "Num 5", Numpad6 => "Num 6", Numpad7 => "Num 7",
        Numpad8 => "Num 8", Numpad9 => "Num 9",
        NumpadAdd => "Num +", NumpadSubtract => "Num -", NumpadMultiply => "Num *",
        NumpadDivide => "Num /", NumpadDecimal => "Num .", NumpadEnter => "Num Enter",
    }
}

named_enum! {
    /// A mouse button.
    pub enum MouseButton {
        Left => "Left Click",
        Right => "Right Click",
        Middle => "Middle Click",
        Extra1 => "Mouse 4",
        Extra2 => "Mouse 5",
    }
}

named_enum! {
    /// A gamepad button, named by position like gilrs does (South is A on an Xbox pad and Cross
    /// on a PlayStation pad).
    pub enum PadButton {
        South => "A / Cross",
        East => "B / Circle",
        North => "Y / Triangle",
        West => "X / Square",
        LeftTrigger => "LB / L1",
        LeftTrigger2 => "LT / L2",
        RightTrigger => "RB / R1",
        RightTrigger2 => "RT / R2",
        Select => "Back / Share",
        Start => "Start / Options",
        Mode => "Guide",
        LeftThumb => "L Stick Click",
        RightThumb => "R Stick Click",
        DPadUp => "D-Pad Up",
        DPadDown => "D-Pad Down",
        DPadLeft => "D-Pad Left",
        DPadRight => "D-Pad Right",
    }
}

named_enum! {
    /// A gamepad axis. Positive X is right and positive Y is up; triggers rest at 0 and go to 1.
    pub enum PadAxis {
        LeftStickX => "L Stick X",
        LeftStickY => "L Stick Y",
        RightStickX => "R Stick X",
        RightStickY => "R Stick Y",
        LeftZ => "LT / L2",
        RightZ => "RT / R2",
    }
}

/// Which half of an axis a binding listens to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AxisDirection {
    Positive,
    Negative,
}

impl AxisDirection {
    pub fn sign(self) -> f32 {
        match self {
            Self::Positive => 1.0,
            Self::Negative => -1.0,
        }
    }

    fn symbol(self) -> char {
        match self {
            Self::Positive => '+',
            Self::Negative => '-',
        }
    }
}

/// A keyboard key or a mouse button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputBind {
    Key(Key),
    Mouse(MouseButton),
}

impl InputBind {
    /// A short label for menus.
    pub fn label(&self) -> String {
        match self {
            Self::Key(k) => k.label().to_string(),
            Self::Mouse(b) => b.label().to_string(),
        }
    }
}

impl fmt::Display for InputBind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Key(k) => f.write_str(k.name()),
            Self::Mouse(b) => write!(f, "Mouse:{}", b.name()),
        }
    }
}

impl FromStr for InputBind {
    type Err = ParseBindError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim();
        let bad = || ParseBindError(s.to_string());
        if let Some(rest) = s.strip_prefix("Mouse:") {
            return MouseButton::from_name(rest.trim())
                .map(Self::Mouse)
                .ok_or_else(bad);
        }
        let key = s.strip_prefix("Key:").map(str::trim).unwrap_or(s);
        Key::from_name(key).map(Self::Key).ok_or_else(bad)
    }
}

/// A gamepad button, or an axis pushed in one direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GamepadBind {
    Button(PadButton),
    Axis(PadAxis, AxisDirection),
}

impl GamepadBind {
    /// A short label for menus.
    pub fn label(&self) -> String {
        match self {
            Self::Button(b) => b.label().to_string(),
            Self::Axis(axis @ (PadAxis::LeftZ | PadAxis::RightZ), _) => axis.label().to_string(),
            Self::Axis(axis, dir) => {
                let (stick, horizontal) = match axis {
                    PadAxis::LeftStickX => ("L Stick", true),
                    PadAxis::LeftStickY => ("L Stick", false),
                    PadAxis::RightStickX => ("R Stick", true),
                    _ => ("R Stick", false),
                };
                let way = match (horizontal, dir) {
                    (true, AxisDirection::Positive) => "Right",
                    (true, AxisDirection::Negative) => "Left",
                    (false, AxisDirection::Positive) => "Up",
                    (false, AxisDirection::Negative) => "Down",
                };
                format!("{stick} {way}")
            }
        }
    }
}

impl fmt::Display for GamepadBind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Button(b) => write!(f, "Button:{}", b.name()),
            Self::Axis(axis, dir) => write!(f, "Axis:{}{}", axis.name(), dir.symbol()),
        }
    }
}

impl FromStr for GamepadBind {
    type Err = ParseBindError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim();
        let bad = || ParseBindError(s.to_string());
        if let Some(rest) = s.strip_prefix("Button:") {
            return PadButton::from_name(rest.trim())
                .map(Self::Button)
                .ok_or_else(bad);
        }
        if let Some(rest) = s.strip_prefix("Axis:") {
            let rest = rest.trim();
            let (name, dir) = if let Some(name) = rest.strip_suffix('+') {
                (name, AxisDirection::Positive)
            } else if let Some(name) = rest.strip_suffix('-') {
                (name, AxisDirection::Negative)
            } else {
                return Err(bad());
            };
            return PadAxis::from_name(name.trim())
                .map(|axis| Self::Axis(axis, dir))
                .ok_or_else(bad);
        }
        Err(bad())
    }
}

/// A Wii Remote + Nunchuk input the game reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Action {
    StickUp,
    StickDown,
    StickLeft,
    StickRight,
    A,
    B,
    Z,
    C,
    One,
    Two,
    Plus,
    Minus,
    Home,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    Shake,
}

impl Action {
    pub const COUNT: usize = 18;

    /// Every action, in the order the settings file lists them.
    pub const ALL: [Action; Action::COUNT] = [
        Action::StickUp,
        Action::StickDown,
        Action::StickLeft,
        Action::StickRight,
        Action::A,
        Action::B,
        Action::Z,
        Action::C,
        Action::One,
        Action::Two,
        Action::Plus,
        Action::Minus,
        Action::Home,
        Action::DpadUp,
        Action::DpadDown,
        Action::DpadLeft,
        Action::DpadRight,
        Action::Shake,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// The key used in the settings file.
    pub fn name(self) -> &'static str {
        match self {
            Action::StickUp => "stick_up",
            Action::StickDown => "stick_down",
            Action::StickLeft => "stick_left",
            Action::StickRight => "stick_right",
            Action::A => "a",
            Action::B => "b",
            Action::Z => "z",
            Action::C => "c",
            Action::One => "one",
            Action::Two => "two",
            Action::Plus => "plus",
            Action::Minus => "minus",
            Action::Home => "home",
            Action::DpadUp => "dpad_up",
            Action::DpadDown => "dpad_down",
            Action::DpadLeft => "dpad_left",
            Action::DpadRight => "dpad_right",
            Action::Shake => "shake",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Action::ALL.into_iter().find(|a| a.name() == name)
    }

    /// A label for menus.
    pub fn label(self) -> &'static str {
        match self {
            Action::StickUp => "Stick Up",
            Action::StickDown => "Stick Down",
            Action::StickLeft => "Stick Left",
            Action::StickRight => "Stick Right",
            Action::A => "A Button",
            Action::B => "B Button",
            Action::Z => "Z Button",
            Action::C => "C Button",
            Action::One => "1 Button",
            Action::Two => "2 Button",
            Action::Plus => "+ Button",
            Action::Minus => "- Button",
            Action::Home => "Home Button",
            Action::DpadUp => "D-Pad Up",
            Action::DpadDown => "D-Pad Down",
            Action::DpadLeft => "D-Pad Left",
            Action::DpadRight => "D-Pad Right",
            Action::Shake => "Shake",
        }
    }
}

/// One optional binding of type `T` for every [`Action`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bindings<T> {
    slots: [Option<T>; Action::COUNT],
}

impl<T: Copy> Bindings<T> {
    /// No action bound.
    pub fn unbound() -> Self {
        Self {
            slots: [None; Action::COUNT],
        }
    }

    pub fn get(&self, action: Action) -> Option<T> {
        self.slots[action.index()]
    }

    pub fn set(&mut self, action: Action, bind: Option<T>) {
        self.slots[action.index()] = bind;
    }

    /// Every action with its binding, in [`Action::ALL`] order.
    pub fn iter(&self) -> impl Iterator<Item = (Action, Option<T>)> + '_ {
        Action::ALL.into_iter().map(|a| (a, self.slots[a.index()]))
    }
}

impl<T: Copy + PartialEq> Bindings<T> {
    /// Binds `action` to `bind` and unbinds any other action that used the same input, so one
    /// input never drives two actions. Returns the actions that lost their binding.
    pub fn assign(&mut self, action: Action, bind: T) -> Vec<Action> {
        let mut cleared = Vec::new();
        for other in Action::ALL {
            if other != action && self.slots[other.index()] == Some(bind) {
                self.slots[other.index()] = None;
                cleared.push(other);
            }
        }
        self.slots[action.index()] = Some(bind);
        cleared
    }
}

/// Binding types that know their own default layout.
pub trait DefaultLayout: Sized {
    fn default_layout() -> Bindings<Self>;
}

impl DefaultLayout for InputBind {
    fn default_layout() -> Bindings<Self> {
        default_keyboard()
    }
}

impl DefaultLayout for GamepadBind {
    fn default_layout() -> Bindings<Self> {
        default_gamepad()
    }
}

impl<T: DefaultLayout> Default for Bindings<T> {
    fn default() -> Self {
        T::default_layout()
    }
}

/// WASD to move, mouse to point: Space is A (jump), left click is B, right click shakes (spin).
pub fn default_keyboard() -> Bindings<InputBind> {
    use Action as Act;
    use InputBind::{Key as K, Mouse as M};
    let mut b = Bindings::unbound();
    for (action, bind) in [
        (Act::StickUp, K(Key::KeyW)),
        (Act::StickDown, K(Key::KeyS)),
        (Act::StickLeft, K(Key::KeyA)),
        (Act::StickRight, K(Key::KeyD)),
        (Act::A, K(Key::Space)),
        (Act::B, M(MouseButton::Left)),
        (Act::Z, K(Key::ShiftLeft)),
        (Act::C, K(Key::KeyC)),
        (Act::One, K(Key::Digit1)),
        (Act::Two, K(Key::Digit2)),
        (Act::Plus, K(Key::Enter)),
        (Act::Minus, K(Key::Backspace)),
        (Act::Home, K(Key::Escape)),
        (Act::DpadUp, K(Key::ArrowUp)),
        (Act::DpadDown, K(Key::ArrowDown)),
        (Act::DpadLeft, K(Key::ArrowLeft)),
        (Act::DpadRight, K(Key::ArrowRight)),
        (Act::Shake, M(MouseButton::Right)),
    ] {
        b.set(action, Some(bind));
    }
    b
}

/// Left stick to move; South is A (jump), West shakes (spin), the triggers are Z and B.
pub fn default_gamepad() -> Bindings<GamepadBind> {
    use Action as Act;
    use AxisDirection::{Negative, Positive};
    use GamepadBind::{Axis, Button};
    let mut b = Bindings::unbound();
    for (action, bind) in [
        (Act::StickUp, Axis(PadAxis::LeftStickY, Positive)),
        (Act::StickDown, Axis(PadAxis::LeftStickY, Negative)),
        (Act::StickLeft, Axis(PadAxis::LeftStickX, Negative)),
        (Act::StickRight, Axis(PadAxis::LeftStickX, Positive)),
        (Act::A, Button(PadButton::South)),
        (Act::B, Button(PadButton::RightTrigger2)),
        (Act::Z, Button(PadButton::LeftTrigger2)),
        (Act::C, Button(PadButton::LeftTrigger)),
        (Act::One, Button(PadButton::North)),
        (Act::Two, Button(PadButton::East)),
        (Act::Plus, Button(PadButton::Start)),
        (Act::Minus, Button(PadButton::Select)),
        (Act::Home, Button(PadButton::Mode)),
        (Act::DpadUp, Button(PadButton::DPadUp)),
        (Act::DpadDown, Button(PadButton::DPadDown)),
        (Act::DpadLeft, Button(PadButton::DPadLeft)),
        (Act::DpadRight, Button(PadButton::DPadRight)),
        (Act::Shake, Button(PadButton::West)),
    ] {
        b.set(action, Some(bind));
    }
    b
}

impl<T: Copy + fmt::Display> Serialize for Bindings<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(Action::COUNT))?;
        for (action, bind) in self.iter() {
            let text = bind.map(|b| b.to_string()).unwrap_or_default();
            map.serialize_entry(action.name(), &text)?;
        }
        map.end()
    }
}

impl<'de, T> Deserialize<'de> for Bindings<T>
where
    T: Copy + FromStr + DefaultLayout,
{
    /// Starts from the default layout, then applies each entry. An empty string unbinds the
    /// action; an unknown action name or an unreadable binding leaves the default in place, so a
    /// typo never throws away the whole settings file.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct BindingsVisitor<T>(PhantomData<T>);

        impl<'de, T: Copy + FromStr + DefaultLayout> Visitor<'de> for BindingsVisitor<T> {
            type Value = Bindings<T>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a table of action = \"binding\" entries")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut out = T::default_layout();
                while let Some((key, value)) = map.next_entry::<String, String>()? {
                    let Some(action) = Action::from_name(&key) else {
                        continue;
                    };
                    let value = value.trim();
                    if value.is_empty() {
                        out.set(action, None);
                    } else if let Ok(bind) = value.parse::<T>() {
                        out.set(action, Some(bind));
                    }
                }
                Ok(out)
            }
        }

        deserializer.deserialize_map(BindingsVisitor(PhantomData))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_table_is_consistent() {
        assert_eq!(Action::ALL.len(), Action::COUNT);
        for (i, action) in Action::ALL.into_iter().enumerate() {
            assert_eq!(action.index(), i);
            assert_eq!(Action::from_name(action.name()), Some(action));
        }
    }

    #[test]
    fn every_key_and_button_round_trips_as_text() {
        for &key in Key::ALL {
            let bind = InputBind::Key(key);
            assert_eq!(bind.to_string().parse::<InputBind>(), Ok(bind));
        }
        for &button in MouseButton::ALL {
            let bind = InputBind::Mouse(button);
            assert_eq!(bind.to_string().parse::<InputBind>(), Ok(bind));
        }
        for &button in PadButton::ALL {
            let bind = GamepadBind::Button(button);
            assert_eq!(bind.to_string().parse::<GamepadBind>(), Ok(bind));
        }
        for &axis in PadAxis::ALL {
            for dir in [AxisDirection::Positive, AxisDirection::Negative] {
                let bind = GamepadBind::Axis(axis, dir);
                assert_eq!(bind.to_string().parse::<GamepadBind>(), Ok(bind));
                assert!(!bind.label().is_empty());
            }
        }
    }

    #[test]
    fn text_forms_are_the_documented_ones() {
        assert_eq!(InputBind::Key(Key::KeyW).to_string(), "KeyW");
        assert_eq!(
            InputBind::Mouse(MouseButton::Left).to_string(),
            "Mouse:Left"
        );
        assert_eq!(
            GamepadBind::Button(PadButton::South).to_string(),
            "Button:South"
        );
        assert_eq!(
            GamepadBind::Axis(PadAxis::LeftStickY, AxisDirection::Negative).to_string(),
            "Axis:LeftStickY-"
        );
        assert_eq!(
            "Key:Space".parse::<InputBind>(),
            Ok(InputBind::Key(Key::Space))
        );
        assert!("Mouse:Sideways".parse::<InputBind>().is_err());
        assert!("Axis:LeftStickY".parse::<GamepadBind>().is_err());
        assert!("South".parse::<GamepadBind>().is_err());
    }

    #[test]
    fn assign_steals_a_binding_that_is_already_used() {
        let mut b = default_keyboard();
        let cleared = b.assign(Action::Shake, InputBind::Key(Key::Space));
        assert_eq!(cleared, vec![Action::A]);
        assert_eq!(b.get(Action::A), None);
        assert_eq!(b.get(Action::Shake), Some(InputBind::Key(Key::Space)));
        // Re-assigning the same input to the same action clears nothing.
        assert!(
            b.assign(Action::Shake, InputBind::Key(Key::Space))
                .is_empty()
        );
    }

    #[test]
    fn default_layouts_use_each_input_once() {
        let kb = default_keyboard();
        let pad = default_gamepad();
        for a in Action::ALL {
            for b in Action::ALL {
                if a != b {
                    assert_ne!(kb.get(a), kb.get(b), "{a:?} and {b:?} share a key");
                    assert_ne!(pad.get(a), pad.get(b), "{a:?} and {b:?} share a button");
                }
            }
        }
    }

    #[test]
    fn bad_entries_keep_the_default() {
        #[derive(Deserialize)]
        struct Wrapper {
            keyboard: Bindings<InputBind>,
        }
        let w: Wrapper = toml::from_str(
            r#"
            [keyboard]
            a = "NotAKey"
            b = ""
            warp_drive = "KeyQ"
            z = "  KeyQ  "
            "#,
        )
        .unwrap();
        let defaults = default_keyboard();
        assert_eq!(w.keyboard.get(Action::A), defaults.get(Action::A));
        assert_eq!(w.keyboard.get(Action::B), None);
        assert_eq!(w.keyboard.get(Action::Z), Some(InputBind::Key(Key::KeyQ)));
        assert_eq!(w.keyboard.get(Action::C), defaults.get(Action::C));
    }
}
