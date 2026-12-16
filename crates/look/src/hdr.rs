//! What Windows says of a screen's HDR: whether it can, whether it is on, how bright it shows
//! ordinary (SDR) windows while it is, and how bright the screen itself says it gets. The
//! launcher's and the game's HDR settings read it: HDR output needs it on, "automatic" paper
//! white is the SDR brightness, so the game's interface is as bright as the desktop's, and
//! "automatic" max brightness is the screen's own peak (from its EDID, or from Windows' HDR
//! Calibration app where it was run).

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
    /// The brightest the screen says it shows a small part of the picture, and the whole of it,
    /// in nits, where it says.
    pub peak: Option<f32>,
    pub full_frame: Option<f32>,
}

/// The state of the screen whose device name is `device` (`\\.\DISPLAY1`; empty: the primary
/// screen). `None` where the system does not say.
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
        None if cfg!(windows) => Some("Windows does not say whether this screen can show HDR."),
        None if cfg!(target_os = "macos") => Some("HDR is not available on macOS yet."),
        None => Some("Linux does not say whether this screen can show HDR: the picture is HDR where the desktop offers it (KDE Plasma 6 on Wayland, gamescope), else SDR."),
        Some(Screen { capable: false, .. }) => Some("This screen cannot show HDR."),
        Some(Screen { on: false, .. }) if cfg!(target_os = "macos") => Some("HDR is off for this screen: turn it on in System Settings, under Displays."),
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

    /// Windows 11 24H2 and later: what the screen shows now. (The older question's "enabled"
    /// is also true of an SDR screen with automatic colour management there.)
    #[repr(C)]
    #[derive(Default)]
    struct AdvancedColor2 {
        header: Header,
        /// Bit 4: the screen can show HDR; bit 5: the user turned it on.
        value: u32,
        encoding: u32,
        bits: u32,
        /// 0: SDR; 1: wide colour; 2: HDR.
        mode: u32,
    }

    const ONLY_ACTIVE_PATHS: u32 = 2;
    const GET_SOURCE_NAME: u32 = 1;
    const GET_ADVANCED_COLOR_INFO: u32 = 9;
    const GET_SDR_WHITE_LEVEL: u32 = 11;
    const GET_ADVANCED_COLOR_INFO_2: u32 = 15;
    const ERROR_INSUFFICIENT_BUFFER: i32 = 122;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDisplayConfigBufferSizes(flags: u32, paths: *mut u32, modes: *mut u32) -> i32;
        fn QueryDisplayConfig(flags: u32, paths: *mut u32, path_array: *mut Path, modes: *mut u32, mode_array: *mut [u64; 8], topology: *mut u32) -> i32;
        fn DisplayConfigGetDeviceInfo(header: *mut Header) -> i32;
        fn MonitorFromPoint(x: i64, flags: u32) -> isize;
        fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
    }

    #[repr(C)]
    struct MonitorInfo {
        size: u32,
        monitor: [i32; 4],
        work: [i32; 4],
        flags: u32,
        device: [u16; 32],
    }

    /// The primary screen's device name.
    fn primary() -> Option<String> {
        const PRIMARY: u32 = 1;
        // SAFETY: a point packed as the call takes it; the structure says its own size.
        let monitor = unsafe { MonitorFromPoint(0, PRIMARY) };
        let mut info = MonitorInfo { size: std::mem::size_of::<MonitorInfo>() as u32, monitor: [0; 4], work: [0; 4], flags: 0, device: [0; 32] };
        if monitor == 0 || unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
            return None;
        }
        let end = info.device.iter().position(|&c| c == 0).unwrap_or(info.device.len());
        Some(String::from_utf16_lossy(&info.device[..end]))
    }

    /// DXGI, asked by hand (its COM interfaces' methods by their places in their tables): the
    /// brightness a screen's output says, by the screen's device name.
    mod dxgi {
        use std::ffi::c_void;

        #[repr(C)]
        struct Guid(u32, u16, u16, [u8; 8]);
        const FACTORY1: Guid = Guid(0x770a_ae78, 0xf26f, 0x4dba, [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87]);
        const OUTPUT6: Guid = Guid(0x0683_46e8, 0xaaec, 0x4b84, [0xad, 0xd7, 0x13, 0x7f, 0x51, 0x3f, 0x77, 0xa1]);

        #[link(name = "dxgi", kind = "raw-dylib")]
        unsafe extern "system" {
            fn CreateDXGIFactory1(id: *const Guid, factory: *mut *mut c_void) -> i32;
        }

        /// `DXGI_OUTPUT_DESC1`.
        #[repr(C)]
        struct OutputDesc1 {
            device_name: [u16; 32],
            desktop: [i32; 4],
            attached: i32,
            rotation: u32,
            monitor: isize,
            bits: u32,
            color_space: u32,
            primaries: [f32; 8],
            min_luminance: f32,
            max_luminance: f32,
            max_full_frame_luminance: f32,
        }

        /// A COM object, released when dropped.
        struct Com(*mut c_void);

        impl Com {
            /// Method `index` of the object's table.
            unsafe fn method<F: Copy>(&self, index: usize) -> F {
                // SAFETY: the caller names a method by its place and gives its type.
                unsafe {
                    let table = *(self.0 as *const *const *const c_void);
                    std::mem::transmute_copy(&*table.add(index))
                }
            }

            /// `child` with the result of a method that hands one out.
            unsafe fn child(&self, index: usize, n: u32) -> Option<Com> {
                let f: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 = unsafe { self.method(index) };
                let mut out = std::ptr::null_mut();
                (unsafe { f(self.0, n, &mut out) } >= 0 && !out.is_null()).then(|| Com(out))
            }
        }

        impl Drop for Com {
            fn drop(&mut self) {
                // SAFETY: IUnknown::Release, the third method of every COM object.
                unsafe {
                    let release: unsafe extern "system" fn(*mut c_void) -> u32 = self.method(2);
                    release(self.0);
                }
            }
        }

        /// The peak and full-screen brightness, in nits, of the output named `device`.
        pub fn brightness(device: &str) -> Option<(f32, f32)> {
            let mut factory = std::ptr::null_mut();
            // SAFETY: a valid interface id and out-parameter.
            if unsafe { CreateDXGIFactory1(&FACTORY1, &mut factory) } < 0 || factory.is_null() {
                return None;
            }
            let factory = Com(factory);
            for a in 0..16 {
                // IDXGIFactory1::EnumAdapters1, IDXGIAdapter::EnumOutputs.
                let Some(adapter) = (unsafe { factory.child(12, a) }) else { break };
                for o in 0..16 {
                    let Some(output) = (unsafe { adapter.child(7, o) }) else { break };
                    // IUnknown::QueryInterface for IDXGIOutput6, then its GetDesc1.
                    let query: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 = unsafe { output.method(0) };
                    let mut six = std::ptr::null_mut();
                    if unsafe { query(output.0, &OUTPUT6, &mut six) } < 0 || six.is_null() {
                        continue;
                    }
                    let six = Com(six);
                    let get: unsafe extern "system" fn(*mut c_void, *mut OutputDesc1) -> i32 = unsafe { six.method(27) };
                    // SAFETY: plain data the call fills in.
                    let mut desc: OutputDesc1 = unsafe { std::mem::zeroed() };
                    if unsafe { get(six.0, &mut desc) } < 0 {
                        continue;
                    }
                    let end = desc.device_name.iter().position(|&c| c == 0).unwrap_or(32);
                    if String::from_utf16_lossy(&desc.device_name[..end]).eq_ignore_ascii_case(device) {
                        return Some((desc.max_luminance, desc.max_full_frame_luminance));
                    }
                }
            }
            None
        }
    }

    /// A screen's own brightness, as it says it, in nits: `None` where it says nothing that
    /// can be so (no number, or less than 100 or more than 10,000 nits).
    fn said(nits: f32) -> Option<f32> {
        (nits.is_finite() && (100.0..=10_000.0).contains(&nits)).then_some(nits)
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
        let device = if device.is_empty() { primary()? } else { device.to_string() };
        let paths = paths()?;
        let path = paths.iter().find(|p| source_name(p).is_some_and(|name| name.eq_ignore_ascii_case(&device)))?;
        let header = |kind: u32, size: usize| Header { kind, size: size as u32, adapter: path.target.adapter, id: path.target.id };
        // What the screen shows now, asked the newer way first.
        let mut color2 = AdvancedColor2 { header: header(GET_ADVANCED_COLOR_INFO_2, std::mem::size_of::<AdvancedColor2>()), ..Default::default() };
        let (capable, on) = if ask(&mut color2) {
            (color2.value >> 4 & 1 != 0, color2.mode == 2)
        } else {
            let mut color = AdvancedColor { header: header(GET_ADVANCED_COLOR_INFO, std::mem::size_of::<AdvancedColor>()), ..Default::default() };
            if !ask(&mut color) {
                return None;
            }
            (color.value & 1 != 0, color.value & 2 != 0 && color.value & 8 == 0)
        };
        let mut white = SdrWhite { header: header(GET_SDR_WHITE_LEVEL, std::mem::size_of::<SdrWhite>()), ..Default::default() };
        let sdr_white = (on && ask(&mut white) && white.level > 0).then(|| white.level as f32 / 1000.0 * 80.0);
        let (peak, full_frame) = dxgi::brightness(&device).map_or((None, None), |(peak, full)| (said(peak), said(full)));
        Some(Screen { capable, on, sdr_white, peak, full_frame })
    }
}

#[cfg(not(windows))]
mod platform {
    // HDR is off on macOS for now: with no answer the game draws in SDR.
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
        let screen = |capable, on| Screen { capable, on, sdr_white: None, peak: None, full_frame: None };
        assert!(why_not(Some(screen(false, false))).unwrap().contains("cannot"));
        assert!(why_not(Some(screen(true, false))).unwrap().contains(if cfg!(target_os = "macos") { "System Settings" } else { "Windows" }));
        assert_eq!(why_not(Some(Screen { sdr_white: Some(240.0), ..screen(true, true) })), None);
    }

    /// Whatever the machine has, asking must not fail, and a screen that is on says how bright.
    #[test]
    fn asking_the_system_is_safe() {
        if let Some(screen) = screen("") {
            assert!(!screen.on || screen.capable);
            if let Some(nits) = screen.sdr_white {
                assert!((40.0..=1000.0).contains(&nits), "{nits}");
            }
            for nits in [screen.peak, screen.full_frame].into_iter().flatten() {
                assert!((100.0..=10_000.0).contains(&nits), "{nits}");
            }
        }
        assert_eq!(screen(r"\\.\NO-SUCH-DISPLAY"), None);
    }
}

