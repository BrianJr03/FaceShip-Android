//! The game's window and its Vulkan renderer.
//!
//! The guest thread hands finished frames to a [`FrameSink`]; the window's message loop, on the
//! process's main thread, draws them. Vulkan is the only graphics API: there is no fallback.

mod gpu;
mod renderer;
#[cfg(windows)]
mod window;

pub use renderer::{Dump, Settings};
use sb4_gx::FrameSink;

#[derive(Clone, Debug)]
pub struct Options {
    pub title: String,
    pub settings: Settings,
    /// Load the Khronos validation layer (development aid).
    pub validation: bool,
}

/// Frames the game may run ahead of the screen before it waits.
const QUEUE: usize = 2;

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
