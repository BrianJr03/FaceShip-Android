//! Keyboard scan codes (set 1, as Windows reports them in key messages) to the physical keys the
//! settings file names.

use sb4_settings::Key;

/// The key at scan code `code`; `extended` is the E0 prefix (bit 24 of a key message's lParam).
pub fn key(code: u8, extended: bool) -> Option<Key> {
    use Key::*;
    Some(match (code, extended) {
        (0x01, false) => Escape,
        (0x02, false) => Digit1,
        (0x03, false) => Digit2,
        (0x04, false) => Digit3,
        (0x05, false) => Digit4,
        (0x06, false) => Digit5,
        (0x07, false) => Digit6,
        (0x08, false) => Digit7,
        (0x09, false) => Digit8,
        (0x0A, false) => Digit9,
        (0x0B, false) => Digit0,
        (0x0C, false) => Minus,
        (0x0D, false) => Equal,
        (0x0E, false) => Backspace,
        (0x0F, false) => Tab,
        (0x10, false) => KeyQ,
        (0x11, false) => KeyW,
        (0x12, false) => KeyE,
        (0x13, false) => KeyR,
        (0x14, false) => KeyT,
        (0x15, false) => KeyY,
        (0x16, false) => KeyU,
        (0x17, false) => KeyI,
        (0x18, false) => KeyO,
        (0x19, false) => KeyP,
        (0x1A, false) => BracketLeft,
        (0x1B, false) => BracketRight,
        (0x1C, false) => Enter,
        (0x1C, true) => NumpadEnter,
        (0x1D, false) => ControlLeft,
        (0x1D, true) => ControlRight,
        (0x1E, false) => KeyA,
        (0x1F, false) => KeyS,
        (0x20, false) => KeyD,
        (0x21, false) => KeyF,
        (0x22, false) => KeyG,
        (0x23, false) => KeyH,
        (0x24, false) => KeyJ,
        (0x25, false) => KeyK,
        (0x26, false) => KeyL,
        (0x27, false) => Semicolon,
        (0x28, false) => Quote,
        (0x29, false) => Backquote,
        (0x2A, false) => ShiftLeft,
        (0x2B, false) => Backslash,
        (0x2C, false) => KeyZ,
        (0x2D, false) => KeyX,
        (0x2E, false) => KeyC,
        (0x2F, false) => KeyV,
        (0x30, false) => KeyB,
        (0x31, false) => KeyN,
        (0x32, false) => KeyM,
        (0x33, false) => Comma,
        (0x34, false) => Period,
        (0x35, false) => Slash,
        (0x35, true) => NumpadDivide,
        (0x36, _) => ShiftRight,
        (0x37, false) => NumpadMultiply,
        (0x38, false) => AltLeft,
        (0x38, true) => AltRight,
        (0x39, false) => Space,
        (0x3A, false) => CapsLock,
        (0x3B, false) => F1,
        (0x3C, false) => F2,
        (0x3D, false) => F3,
        (0x3E, false) => F4,
        (0x3F, false) => F5,
        (0x40, false) => F6,
        (0x41, false) => F7,
        (0x42, false) => F8,
        (0x43, false) => F9,
        (0x44, false) => F10,
        (0x47, false) => Numpad7,
        (0x47, true) => Home,
        (0x48, false) => Numpad8,
        (0x48, true) => ArrowUp,
        (0x49, false) => Numpad9,
        (0x49, true) => PageUp,
        (0x4A, false) => NumpadSubtract,
        (0x4B, false) => Numpad4,
        (0x4B, true) => ArrowLeft,
        (0x4C, false) => Numpad5,
        (0x4D, false) => Numpad6,
        (0x4D, true) => ArrowRight,
        (0x4E, false) => NumpadAdd,
        (0x4F, false) => Numpad1,
        (0x4F, true) => End,
        (0x50, false) => Numpad2,
        (0x50, true) => ArrowDown,
        (0x51, false) => Numpad3,
        (0x51, true) => PageDown,
        (0x52, false) => Numpad0,
        (0x52, true) => Insert,
        (0x53, false) => NumpadDecimal,
        (0x53, true) => Delete,
        (0x57, false) => F11,
        (0x58, false) => F12,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_one_scan_code() {
        let mut seen = std::collections::HashMap::new();
        for code in 0..=0xFFu8 {
            for extended in [false, true] {
                if let Some(k) = key(code, extended) {
                    seen.entry(k).or_insert_with(Vec::new).push((code, extended));
                }
            }
        }
        for &k in Key::ALL {
            let codes = seen.get(&k).unwrap_or_else(|| panic!("{k:?} has no scan code"));
            // Right Shift is reported with and without the extended bit.
            assert!(codes.len() == 1 || k == Key::ShiftRight, "{k:?}: {codes:?}");
        }
    }

    #[test]
    fn movement_keys() {
        assert_eq!(key(0x11, false), Some(Key::KeyW));
        assert_eq!(key(0x1E, false), Some(Key::KeyA));
        assert_eq!(key(0x48, true), Some(Key::ArrowUp));
        assert_eq!(key(0x48, false), Some(Key::Numpad8));
    }
}
