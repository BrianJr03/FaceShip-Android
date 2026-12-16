//! The monitors attached to this computer and the display modes each one supports, so the
//! resolution list offers what the hardware can really show.

/// One display mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub refresh: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    /// The system's device name (`\\.\DISPLAY1`) now.
    pub device: String,
    /// What the system knows this very monitor by, stored in settings to find it again.
    pub id: String,
    /// A name for menus.
    pub label: String,
    pub primary: bool,
    /// The mode the desktop is using now.
    pub current: Mode,
    /// Every mode the monitor reports, without duplicates.
    pub modes: Vec<Mode>,
}

impl Monitor {
    /// Distinct resolutions, largest first.
    pub fn resolutions(&self) -> Vec<(u32, u32)> {
        let mut out: Vec<(u32, u32)> = Vec::new();
        for mode in &self.modes {
            if !out.contains(&(mode.width, mode.height)) {
                out.push((mode.width, mode.height));
            }
        }
        out.sort_by_key(|(w, h)| std::cmp::Reverse((*w as u64 * *h as u64, *w)));
        out
    }

    /// Refresh rates available at a resolution, highest first.
    pub fn refresh_rates(&self, width: u32, height: u32) -> Vec<u32> {
        let mut out: Vec<u32> = self
            .modes
            .iter()
            .filter(|m| m.width == width && m.height == height)
            .map(|m| m.refresh)
            .collect();
        out.sort_unstable_by(|a, b| b.cmp(a));
        out.dedup();
        out
    }
}

/// Resolutions offered when the system reports nothing useful.
const FALLBACK_RESOLUTIONS: [(u32, u32); 8] = [
    (5120, 1440),
    (3840, 2160),
    (3440, 1440),
    (2560, 1440),
    (2560, 1080),
    (1920, 1080),
    (1600, 900),
    (1280, 720),
];

fn fallback() -> Vec<Monitor> {
    vec![Monitor {
        device: String::new(),
        id: String::new(),
        label: "Primary monitor".into(),
        primary: true,
        current: Mode {
            width: 1920,
            height: 1080,
            refresh: 60,
        },
        modes: FALLBACK_RESOLUTIONS
            .iter()
            .map(|&(width, height)| Mode {
                width,
                height,
                refresh: 60,
            })
            .collect(),
    }]
}

/// Lists the attached monitors, primary first. Never empty.
pub fn enumerate() -> Vec<Monitor> {
    let mut monitors = platform::enumerate();
    monitors.retain(|m| !m.modes.is_empty());
    if monitors.is_empty() {
        return fallback();
    }
    monitors.sort_by_key(|m| !m.primary);
    for (i, monitor) in monitors.iter_mut().enumerate() {
        monitor.label = format!(
            "{}: {} ({}x{}{})",
            i + 1,
            monitor.label,
            monitor.current.width,
            monitor.current.height,
            if monitor.primary { ", primary" } else { "" }
        );
    }
    monitors
}

#[cfg(windows)]
mod platform {
    use super::{Mode, Monitor};
    use windows_sys::Win32::Graphics::Gdi::{
        DEVMODEW, DISPLAY_DEVICEW, EnumDisplayDevicesW, EnumDisplaySettingsW,
    };

    const ATTACHED_TO_DESKTOP: u32 = 0x1;
    const PRIMARY_DEVICE: u32 = 0x4;
    const MIRRORING_DRIVER: u32 = 0x8;
    const CURRENT_SETTINGS: u32 = 0xFFFF_FFFF;
    /// Asks for the monitor's device path as its id, in place of its driver's.
    const EDD_GET_DEVICE_INTERFACE_NAME: u32 = 1;

    fn wide_to_string(wide: &[u16]) -> String {
        let end = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
        String::from_utf16_lossy(&wide[..end])
    }

    fn mode_at(device: &[u16; 32], index: u32) -> Option<Mode> {
        // SAFETY: DEVMODEW is plain data; zeroed is a valid starting value, and `dmSize` tells
        // the system how much it may write.
        let mut dm: DEVMODEW = unsafe { std::mem::zeroed() };
        dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        // SAFETY: `device` is NUL-terminated (it comes from the system) and `dm` is a valid,
        // correctly sized out-parameter.
        let ok = unsafe { EnumDisplaySettingsW(device.as_ptr(), index, &mut dm) };
        (ok != 0).then(|| Mode {
            width: dm.dmPelsWidth,
            height: dm.dmPelsHeight,
            refresh: dm.dmDisplayFrequency,
        })
    }

    pub fn enumerate() -> Vec<Monitor> {
        let mut out = Vec::new();
        for adapter in 0..64u32 {
            // SAFETY: as for DEVMODEW above; `cb` carries the structure size.
            let mut dd: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
            dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            // SAFETY: a null device name asks for the adapter at `adapter`; `dd` is valid.
            if unsafe { EnumDisplayDevicesW(std::ptr::null(), adapter, &mut dd, 0) } == 0 {
                break;
            }
            if dd.StateFlags & ATTACHED_TO_DESKTOP == 0 || dd.StateFlags & MIRRORING_DRIVER != 0 {
                continue;
            }
            let Some(current) = mode_at(&dd.DeviceName, CURRENT_SETTINGS) else {
                continue;
            };

            let mut modes: Vec<Mode> = Vec::new();
            for index in 0..4096u32 {
                let Some(mode) = mode_at(&dd.DeviceName, index) else {
                    break;
                };
                if mode.width >= 640 && mode.height >= 480 && !modes.contains(&mode) {
                    modes.push(mode);
                }
            }
            if !modes.contains(&current) {
                modes.push(current);
            }

            // The monitor's own name, when the driver gives one.
            // SAFETY: as above; this time the adapter's device name selects its first monitor.
            let mut md: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
            md.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            // SAFETY: `dd.DeviceName` is a NUL-terminated string written by the system.
            let named = unsafe { EnumDisplayDevicesW(dd.DeviceName.as_ptr(), 0, &mut md, EDD_GET_DEVICE_INTERFACE_NAME) } != 0;
            let mut label = if named {
                wide_to_string(&md.DeviceString)
            } else {
                String::new()
            };
            if label.is_empty() {
                label = "Monitor".into();
            }

            out.push(Monitor {
                device: wide_to_string(&dd.DeviceName),
                id: if named { wide_to_string(&md.DeviceID) } else { String::new() },
                label,
                primary: dd.StateFlags & PRIMARY_DEVICE != 0,
                current,
                modes,
            });
        }
        out
    }
}

/// Linux: reads the monitors through SDL, for [`enumerate`] to give from now on (from any
/// thread). Only on the main thread, with SDL's video started (`sb4_sdl::init`): the game's
/// window reads them as it opens and as they change, the launcher as it starts.
#[cfg(not(windows))]
pub fn read_through_sdl() -> Result<(), String> {
    platform::read()
}

/// Linux: SDL's id, for this run, of the monitor whose device name is `device`.
#[cfg(not(windows))]
pub fn sdl_display(device: &str) -> Option<u32> {
    platform::sdl_display(device)
}

/// Linux: the monitors are SDL's, read on the main thread (see [`read_through_sdl`]). Each is
/// known by its name (the monitor's own where the system says it, else its connector's), made
/// different from the others' (a second of the same is "… (2)"); SDL keeps no id for a monitor
/// from one run to the next, so the settings find it again by that name.
#[cfg(not(windows))]
mod platform {
    use super::{Mode, Monitor};
    use std::sync::Mutex;

    /// The monitors last read, with SDL's id for each.
    static KNOWN: Mutex<Vec<(u32, Monitor)>> = Mutex::new(Vec::new());

    pub fn enumerate() -> Vec<Monitor> {
        KNOWN.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(_, m)| m.clone()).collect()
    }

    pub fn sdl_display(device: &str) -> Option<u32> {
        KNOWN.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(_, m)| m.device == device).map(|(id, _)| *id)
    }

    pub fn read() -> Result<(), String> {
        let screens = sb4_sdl::screens()?;
        let mut known: Vec<(u32, Monitor)> = Vec::new();
        for screen in screens {
            let mode = |m: &sb4_sdl::DisplayMode| {
                let (width, height) = m.pixels();
                Mode { width, height, refresh: m.hertz().unwrap_or(60) }
            };
            let Some(current) = screen.desktop.as_ref().or(screen.current.as_ref()).map(mode) else { continue };
            let mut modes: Vec<Mode> = Vec::new();
            for m in screen.modes.iter().map(mode) {
                if m.width >= 640 && m.height >= 480 && !modes.contains(&m) {
                    modes.push(m);
                }
            }
            if !modes.contains(&current) {
                modes.push(current);
            }
            let name = if screen.name.trim().is_empty() { "Monitor".to_string() } else { screen.name.trim().to_string() };
            let mut device = name.clone();
            let mut n = 1;
            while known.iter().any(|(_, m)| m.device == device) {
                n += 1;
                device = format!("{name} ({n})");
            }
            known.push((screen.id, Monitor { device, id: String::new(), label: name, primary: screen.primary, current, modes }));
        }
        *KNOWN.lock().unwrap_or_else(|e| e.into_inner()) = known;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Monitor {
        let m = |width, height, refresh| Mode {
            width,
            height,
            refresh,
        };
        Monitor {
            device: r"\\.\DISPLAY1".into(),
            id: "test".into(),
            label: "Test".into(),
            primary: true,
            current: m(2560, 1440, 144),
            modes: vec![
                m(1920, 1080, 60),
                m(2560, 1440, 60),
                m(2560, 1440, 144),
                m(1920, 1080, 144),
                m(3440, 1440, 100),
                m(2560, 1440, 120),
            ],
        }
    }

    #[test]
    fn resolutions_are_unique_and_largest_first() {
        assert_eq!(
            sample().resolutions(),
            vec![(3440, 1440), (2560, 1440), (1920, 1080)]
        );
    }

    #[test]
    fn refresh_rates_belong_to_the_resolution() {
        assert_eq!(sample().refresh_rates(2560, 1440), vec![144, 120, 60]);
        assert_eq!(sample().refresh_rates(3440, 1440), vec![100]);
        assert!(sample().refresh_rates(800, 600).is_empty());
    }

    #[test]
    fn there_is_always_a_monitor_with_modes() {
        let monitors = enumerate();
        assert!(!monitors.is_empty());
        assert!(monitors.iter().all(|m| !m.modes.is_empty()));
        assert!(monitors.iter().enumerate().all(|(i, m)| m.id.is_empty() || !monitors[..i].iter().any(|other| other.id == m.id)), "{monitors:?}");
        assert!(monitors[0].primary || monitors.iter().all(|m| !m.primary));
        assert!(!fallback()[0].resolutions().is_empty());
    }
}
