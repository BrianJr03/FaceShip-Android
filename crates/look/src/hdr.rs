//! What Windows says of a screen's HDR: whether it can, whether it is on, and how bright it
//! shows ordinary (SDR) windows while it is. The launcher's and the game's HDR settings read
//! it: HDR output needs it on, and "automatic" paper white is that brightness, so the game's
//! interface is as bright as the desktop's.

/// A screen's HDR state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    /// The screen can show HDR.
    pub capable: bool,
    /// HDR is on for it in Windows' display settings.
    pub on: bool,
    /// How bright Windows shows SDR white on it while HDR is on, in nits ("SDR content
    /// brightness" in the display settings).
    pub sdr_white: Option<f32>,
}

/// The state of the screen whose device name is `device` (`\\.\DISPLAY1`; empty: the first
/// screen there is). `None` where the system does not say.
pub fn screen(device: &str) -> Option<Screen> {
    platform::screen(device)
}

/// [`screen`], asked at most once a second: for pages that are drawn every frame.
pub fn cached(device: &str) -> Option<Screen> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static LAST: Mutex<Option<(String, Instant, Option<Screen>)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    match &*last {
        Some((asked, at, state)) if asked == device && at.elapsed() < Duration::from_secs(1) => *state,
        _ => {
            let state = screen(device);
            *last = Some((device.to_string(), Instant::now(), state));
            state
        }
    }
}

/// Words for under the HDR switch: why the picture is not in HDR, if it would not be.
pub fn why_not(screen: Option<Screen>) -> Option<&'static str> {
    match screen {
        None => Some("Windows does not say whether this screen can show HDR."),
        Some(Screen { capable: false, .. }) => Some("This screen cannot show HDR."),
        Some(Screen { on: false, .. }) => Some("HDR is off for this screen: turn it on in Windows' display settings."),
        Some(_) => None,
    }
}

#[cfg(windows)]
mod platform {
    use super::Screen;

    // The display configuration API's structures, as `wingdi.h` lays them out.
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Luid {
        low: u32,
        high: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Rational {
        numerator: u32,
        denominator: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct PathSource {
        adapter: Luid,
        id: u32,
        mode_index: u32,
        status: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct PathTarget {
        adapter: Luid,
        id: u32,
        mode_index: u32,
        technology: u32,
        rotation: u32,
        scaling: u32,
        refresh: Rational,
        scan_line_ordering: u32,
        available: i32,
        status: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Path {
        source: PathSource,
        target: PathTarget,
        flags: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Header {
        kind: u32,
        size: u32,
        adapter: Luid,
        id: u32,
    }

    #[repr(C)]
    struct SourceName {
        header: Header,
        gdi_name: [u16; 32],
    }

    /// Asks for what `info`'s header says; `info` is a structure that starts with its header.
    fn ask<T>(info: &mut T) -> bool {
        // SAFETY: the header at the start of `info` gives what is asked and the size of the
        // whole structure, which is what the system fills in.
        unsafe { DisplayConfigGetDeviceInfo((info as *mut T).cast::<Header>()) == 0 }
    }

    #[repr(C)]
    #[derive(Default)]
    struct AdvancedColor {
        header: Header,
        /// Bit 0: supported; bit 1: enabled; bit 3: forced off.
        value: u32,
        encoding: u32,
        bits: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct SdrWhite {
        header: Header,
        /// In thousandths of 80 nits.
        level: u32,
    }

    const ONLY_ACTIVE_PATHS: u32 = 2;
    const GET_SOURCE_NAME: u32 = 1;
    const GET_ADVANCED_COLOR_INFO: u32 = 9;
    const GET_SDR_WHITE_LEVEL: u32 = 11;
    const ERROR_INSUFFICIENT_BUFFER: i32 = 122;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDisplayConfigBufferSizes(flags: u32, paths: *mut u32, modes: *mut u32) -> i32;
        fn QueryDisplayConfig(flags: u32, paths: *mut u32, path_array: *mut Path, modes: *mut u32, mode_array: *mut [u64; 8], topology: *mut u32) -> i32;
        fn DisplayConfigGetDeviceInfo(header: *mut Header) -> i32;
    }

    /// A mode entry is 64 bytes, aligned as its 64-bit fields are; they are only made room
    /// for, not read.
    type Mode = [u64; 8];

    fn paths() -> Option<Vec<Path>> {
        for _ in 0..3 {
            let (mut path_count, mut mode_count) = (0u32, 0u32);
            // SAFETY: both are valid out-parameters.
            if unsafe { GetDisplayConfigBufferSizes(ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count) } != 0 {
                return None;
            }
            let mut paths = vec![Path::default(); path_count as usize];
            let mut modes: Vec<Mode> = vec![[0; 8]; mode_count as usize];
            // SAFETY: the arrays hold as many entries as the counts say.
            let result = unsafe {
                QueryDisplayConfig(ONLY_ACTIVE_PATHS, &mut path_count, paths.as_mut_ptr(), &mut mode_count, modes.as_mut_ptr(), std::ptr::null_mut())
            };
            match result {
                0 => {
                    paths.truncate(path_count as usize);
                    return Some(paths);
                }
                // A screen was plugged in between the two calls: ask again.
                ERROR_INSUFFICIENT_BUFFER => continue,
                _ => return None,
            }
        }
        None
    }

    fn source_name(path: &Path) -> Option<String> {
        let mut name = SourceName {
            header: Header { kind: GET_SOURCE_NAME, size: std::mem::size_of::<SourceName>() as u32, adapter: path.source.adapter, id: path.source.id },
            gdi_name: [0; 32],
        };
        if !ask(&mut name) {
            return None;
        }
        let end = name.gdi_name.iter().position(|&c| c == 0).unwrap_or(name.gdi_name.len());
        Some(String::from_utf16_lossy(&name.gdi_name[..end]))
    }

    pub fn screen(device: &str) -> Option<Screen> {
        let paths = paths()?;
        let path = paths.iter().find(|p| !device.is_empty() && source_name(p).is_some_and(|name| name.eq_ignore_ascii_case(device))).or(if device.is_empty() {
            paths.first()
        } else {
            None
        })?;
        let header = |kind: u32, size: usize| Header { kind, size: size as u32, adapter: path.target.adapter, id: path.target.id };
        let mut color = AdvancedColor { header: header(GET_ADVANCED_COLOR_INFO, std::mem::size_of::<AdvancedColor>()), ..Default::default() };
        if !ask(&mut color) {
            return None;
        }
        let capable = color.value & 1 != 0;
        let on = color.value & 2 != 0 && color.value & 8 == 0;
        let mut white = SdrWhite { header: header(GET_SDR_WHITE_LEVEL, std::mem::size_of::<SdrWhite>()), ..Default::default() };
        let sdr_white = (on && ask(&mut white) && white.level > 0).then(|| white.level as f32 / 1000.0 * 80.0);
        Some(Screen { capable, on, sdr_white })
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn screen(_device: &str) -> Option<super::Screen> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_names_what_is_missing() {
        assert!(why_not(None).is_some());
        assert!(why_not(Some(Screen { capable: false, on: false, sdr_white: None })).unwrap().contains("cannot"));
        assert!(why_not(Some(Screen { capable: true, on: false, sdr_white: None })).unwrap().contains("Windows"));
        assert_eq!(why_not(Some(Screen { capable: true, on: true, sdr_white: Some(240.0) })), None);
    }

    /// Whatever the machine has, asking must not fail, and a screen that is on says how bright.
    #[test]
    fn asking_the_system_is_safe() {
        if let Some(screen) = screen("") {
            assert!(!screen.on || screen.capable);
            if let Some(nits) = screen.sdr_white {
                assert!((40.0..=1000.0).contains(&nits), "{nits}");
            }
        }
        assert_eq!(screen(r"\\.\NO-SUCH-DISPLAY"), None);
    }
}
