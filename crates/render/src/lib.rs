//! The game's window and its Vulkan renderer.
//!
//! The guest thread hands finished frames to a [`FrameSink`]; the window's message loop, on the
//! process's main thread, draws them. Vulkan is the only graphics API: there is no fallback.

#[macro_use(eprintln)]
extern crate sb4_runtime;

mod exact;
mod gpu;
mod hd;
mod interpolate;
mod overlay;
mod painter;
#[cfg(windows)]
mod placement;
pub mod prompts;
mod renderer;
mod room;
mod settings_menu;
mod specialize;
mod stats;
#[cfg(windows)]
mod titlebar;
#[cfg(windows)]
mod vr;
mod watch;
#[cfg(windows)]
mod window;

pub use renderer::{Dump, Settings};
use sb4_gx::FrameSink;

#[derive(Clone, Debug)]
pub struct Options {
    pub title: String,
    pub settings: Settings,
    /// Give the picture the window's shape when it opens, in place of `settings.aspect`.
    pub aspect_from_window: bool,
    /// Window mode, size and monitor.
    pub display: sb4_settings::DisplaySettings,
    /// Load the Khronos validation layer (development aid).
    pub validation: bool,
    /// Open the window behind the others and without the focus (development aid).
    pub background: bool,
    /// What the performance overlay shows to start with.
    pub overlay: sb4_settings::PerformanceOverlay,
    /// The game's `files` folder, which the overlay's lettering and boxes, and VR's room, are
    /// read from.
    pub game_files: std::path::PathBuf,
    /// Play in a VR headset with these settings (the picture should then be 16:9).
    pub vr: Option<sb4_settings::VrSettings>,
    /// The settings file, which VR follows while the game runs.
    pub settings_file: Option<std::path::PathBuf>,
    /// The HD texture pack's keys, for VR's room to show its copies too.
    pub hd_keys: Option<std::sync::Arc<std::collections::HashSet<u64>>>,
    /// The HD texture pack has been built, whether or not this run shows it (the settings menu
    /// says so beside its switch).
    pub hd_pack_built: bool,
    /// How many pictures the player's own texture pack has, when the settings want one and name
    /// its folder.
    pub texture_pack_files: Option<usize>,
    /// What the settings menu asks of the program around the window.
    pub menu_host: Option<MenuHostRef>,
}

/// What the game's settings menu (F2) asks of the program the window is part of: the window
/// and the renderer apply what is theirs (frame pacing, the FPS counter, internal resolution,
/// filtering, the controls), the program the rest.
pub trait MenuHost: Send + Sync {
    /// The settings were changed in the menu from `before` to `after`: put in effect what of
    /// that change can take effect while the game runs (the HUD's placement, the sound's
    /// volumes and device), and nothing that was not changed.
    fn apply(&self, before: &sb4_settings::Settings, after: &sb4_settings::Settings);
    /// Plays one of the menu's interface sounds once, over the game's own sound: mono
    /// `samples` from -1 to 1, `rate` of them a second, at `level` (0 to 1) of the effects
    /// volume.
    fn play_sound(&self, samples: &std::sync::Arc<[f32]>, rate: f32, level: f32);
    /// The sound output devices there are now, by name.
    fn audio_devices(&self) -> Vec<String>;
    /// The sound output: whether it is open, and what to say about it.
    fn audio_status(&self) -> (bool, String);
    /// The game is about to be ended: waits for what must not be cut off (a save being written).
    fn before_exit(&self);
}

/// A [`MenuHost`] to hand over with the [`Options`].
#[derive(Clone)]
pub struct MenuHostRef(pub std::sync::Arc<dyn MenuHost>);

impl std::fmt::Debug for MenuHostRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MenuHost")
    }
}

/// Frames the game may run ahead of the screen before it waits.
const QUEUE: usize = 2;

/// The game's own picture shape, which it keeps in a VR headset.
pub const NATIVE_ASPECT: f64 = 16.0 / 9.0;

#[cfg(windows)]
pub use window::{Display, exit};

/// Opens the window, starts Vulkan on it, and returns it with the sink the game's frames go
/// into. Call on the thread that will run [`Display::run`].
#[cfg(windows)]
pub fn create(options: Options) -> Result<(Display, FrameSink), String> {
    window::create(options)
}

#[cfg(not(windows))]
pub struct Display;

#[cfg(not(windows))]
impl Display {
    pub fn run(self) -> ! {
        unreachable!()
    }

    pub fn aspect(&self) -> f64 {
        unreachable!()
    }

    pub fn refresh_rate(&self) -> Option<u32> {
        unreachable!()
    }
}

/// Ends the process with `code`.
#[cfg(not(windows))]
pub fn exit(code: i32) -> ! {
    std::process::exit(code)
}

#[cfg(not(windows))]
pub fn create(_options: Options) -> Result<(Display, FrameSink), String> {
    Err("this build has a window and Vulkan renderer for Windows only; run with --headless".into())
}
