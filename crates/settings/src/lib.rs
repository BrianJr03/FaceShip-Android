//! Settings shared by the launcher and the game runtime. Owned by the launcher work; see PLAN.md.
//!
//! The file is TOML at `%APPDATA%\sb4-recomp\settings.toml` ([`Settings::default_path`]).
//! Every table and field has a default, so a missing file, a missing table or a missing field
//! all load cleanly, and an old file keeps working when fields are added.
//!
//! ```no_run
//! let mut settings = sb4_settings::Settings::load_or_default();
//! settings.graphics.msaa = 4;
//! settings.save().unwrap();
//! ```

mod bindings;

pub use bindings::{
    Action, AxisDirection, Bindings, GamepadBind, InputBind, Key, MouseButton, PadAxis, PadButton,
    ParseBindError,
};

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};

/// Game ID the tools and the launcher accept.
pub const GAME_ID: &str = "SB4E01";

/// Folder name under the per-user configuration directory.
pub const APP_DIR_NAME: &str = "sb4-recomp";

/// File name of the settings file inside [`APP_DIR_NAME`].
pub const SETTINGS_FILE_NAME: &str = "settings.toml";

/// Current value of [`Settings::version`].
pub const SCHEMA_VERSION: u32 = 1;

/// Native output of the game: 16:9 anamorphic.
pub const NATIVE_ASPECT: f32 = 16.0 / 9.0;

// ---------------------------------------------------------------------------------------------
// Root
// ---------------------------------------------------------------------------------------------

/// Everything the launcher writes and the runtime reads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Schema version, [`SCHEMA_VERSION`] when written by this crate.
    pub version: u32,
    pub game: GameSettings,
    pub display: DisplaySettings,
    pub graphics: GraphicsSettings,
    pub audio: AudioSettings,
    pub input: InputSettings,
    /// Launcher-only preferences. The runtime ignores this table.
    pub launcher: LauncherSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SCHEMA_VERSION,
            game: GameSettings::default(),
            display: DisplaySettings::default(),
            graphics: GraphicsSettings::default(),
            audio: AudioSettings::default(),
            input: InputSettings::default(),
            launcher: LauncherSettings::default(),
        }
    }
}

/// Why settings could not be read or written.
#[derive(Debug)]
pub enum SettingsError {
    Io(std::io::Error),
    Parse(toml::de::Error),
    Serialize(toml::ser::Error),
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "settings file I/O failed: {e}"),
            Self::Parse(e) => write!(f, "settings file is not valid: {e}"),
            Self::Serialize(e) => write!(f, "settings could not be written as TOML: {e}"),
        }
    }
}

impl std::error::Error for SettingsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Parse(e) => Some(e),
            Self::Serialize(e) => Some(e),
        }
    }
}

impl From<std::io::Error> for SettingsError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl Settings {
    /// `%APPDATA%\sb4-recomp` (or `$XDG_CONFIG_HOME/sb4-recomp`, `~/.config/sb4-recomp` elsewhere).
    pub fn default_dir() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("XDG_CONFIG_HOME")
                    .filter(|v| !v.is_empty())
                    .map(PathBuf::from)
            })
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|h| PathBuf::from(h).join(".config"))
            })
            .unwrap_or_else(|| PathBuf::from("."));
        base.join(APP_DIR_NAME)
    }

    /// `%APPDATA%\sb4-recomp\settings.toml`.
    pub fn default_path() -> PathBuf {
        Self::default_dir().join(SETTINGS_FILE_NAME)
    }

    /// Reads the default path. A missing or unreadable file gives the defaults.
    pub fn load_or_default() -> Self {
        Self::load_or_default_from(&Self::default_path())
    }

    /// Reads `path`. A missing or unreadable file gives the defaults.
    pub fn load_or_default_from(path: &Path) -> Self {
        Self::load_from(path).unwrap_or_default()
    }

    /// Reads `path`, reporting why it could not be used.
    pub fn load_from(path: &Path) -> Result<Self, SettingsError> {
        let text = std::fs::read_to_string(path)?;
        Self::from_toml(&text)
    }

    /// Parses TOML text and clamps every value into its valid range.
    pub fn from_toml(text: &str) -> Result<Self, SettingsError> {
        let mut settings: Settings = toml::from_str(text).map_err(SettingsError::Parse)?;
        settings.sanitize();
        Ok(settings)
    }

    /// The TOML text [`Settings::save`] writes.
    pub fn to_toml(&self) -> Result<String, SettingsError> {
        toml::to_string_pretty(self).map_err(SettingsError::Serialize)
    }

    /// Writes the default path, creating the folder if needed.
    pub fn save(&self) -> Result<PathBuf, SettingsError> {
        let path = Self::default_path();
        self.save_to(&path)?;
        Ok(path)
    }

    /// Writes `path` through a temporary file, so a crash never leaves half a file behind.
    pub fn save_to(&self, path: &Path) -> Result<(), SettingsError> {
        let text = self.to_toml()?;
        if let Some(dir) = path.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir)?;
            }
        }
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        std::fs::write(&tmp, text)?;
        match std::fs::rename(&tmp, path) {
            Ok(()) => Ok(()),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                Err(e.into())
            }
        }
    }

    /// Clamps every value into its valid range. Called after loading.
    pub fn sanitize(&mut self) {
        self.version = SCHEMA_VERSION;
        self.display.sanitize();
        self.graphics.sanitize();
        self.audio.sanitize();
        self.input.sanitize();
    }
}

fn clamp_unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

fn is_none<T>(v: &Option<T>) -> bool {
    v.is_none()
}

// ---------------------------------------------------------------------------------------------
// Game
// ---------------------------------------------------------------------------------------------

/// Where the game's files come from. Set either `extracted_dir`, or `disc_image` with
/// `common_key`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameSettings {
    /// The user's disc image (`.wbfs` or `.iso`).
    #[serde(skip_serializing_if = "is_none")]
    pub disc_image: Option<PathBuf>,
    /// File holding the 16-byte Wii common key, needed to read `disc_image`.
    #[serde(skip_serializing_if = "is_none")]
    pub common_key: Option<PathBuf>,
    /// Folder holding an already extracted disc (`sys/main.dol` and `files/`).
    #[serde(skip_serializing_if = "is_none")]
    pub extracted_dir: Option<PathBuf>,
}

/// Which of the [`GameSettings`] paths the runtime should use.
#[derive(Clone, Debug, PartialEq)]
pub enum GameSource {
    /// Read files from this extracted folder.
    Extracted(PathBuf),
    /// Read the disc image with this key file.
    Disc { image: PathBuf, common_key: PathBuf },
}

impl GameSettings {
    /// The extracted folder wins when both are set; `None` when neither is complete.
    pub fn source(&self) -> Option<GameSource> {
        if let Some(dir) = &self.extracted_dir {
            return Some(GameSource::Extracted(dir.clone()));
        }
        match (&self.disc_image, &self.common_key) {
            (Some(image), Some(key)) => Some(GameSource::Disc {
                image: image.clone(),
                common_key: key.clone(),
            }),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Display
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowMode {
    Windowed,
    #[default]
    Borderless,
    Fullscreen,
}

impl WindowMode {
    pub const ALL: [Self; 3] = [Self::Windowed, Self::Borderless, Self::Fullscreen];

    pub fn label(self) -> &'static str {
        match self {
            Self::Windowed => "Windowed",
            Self::Borderless => "Borderless",
            Self::Fullscreen => "Fullscreen",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AspectRatio {
    /// Follow the window or screen shape.
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "16:9")]
    Wide16x9,
    #[serde(rename = "21:9")]
    Ultrawide21x9,
    #[serde(rename = "32:9")]
    SuperUltrawide32x9,
    /// `custom_aspect_width : custom_aspect_height`.
    #[serde(rename = "custom")]
    Custom,
}

impl AspectRatio {
    pub const ALL: [Self; 5] = [
        Self::Auto,
        Self::Wide16x9,
        Self::Ultrawide21x9,
        Self::SuperUltrawide32x9,
        Self::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Wide16x9 => "16:9",
            Self::Ultrawide21x9 => "21:9",
            Self::SuperUltrawide32x9 => "32:9",
            Self::Custom => "Custom",
        }
    }
}

/// Where the 2D HUD goes when the picture is wider than 16:9.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HudPlacement {
    /// Keep the HUD inside a centered 16:9 area.
    #[default]
    #[serde(rename = "centered_16_9")]
    Centered16x9,
    /// Anchor HUD elements to the screen edges.
    #[serde(rename = "edges")]
    Edges,
}

impl HudPlacement {
    pub const ALL: [Self; 2] = [Self::Centered16x9, Self::Edges];

    pub fn label(self) -> &'static str {
        match self {
            Self::Centered16x9 => "Centered 16:9",
            Self::Edges => "Screen edges",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplaySettings {
    pub window_mode: WindowMode,
    /// Window or fullscreen resolution in pixels.
    pub width: u32,
    pub height: u32,
    /// Fullscreen refresh rate in Hz; 0 lets the monitor decide.
    pub refresh_rate: u32,
    /// Index into the system's monitor list; 0 is the primary monitor.
    pub monitor: u32,
    /// The monitor's system device name (`\\.\DISPLAY2` on Windows), which is what winit's
    /// `MonitorHandle::name` returns. When it matches a connected monitor it wins over `monitor`,
    /// because the index can change when monitors are plugged in. Empty means "use the index".
    pub monitor_name: String,
    pub aspect_ratio: AspectRatio,
    /// Used when `aspect_ratio` is `custom`.
    pub custom_aspect_width: f32,
    pub custom_aspect_height: f32,
    pub hud: HudPlacement,
}

impl Default for DisplaySettings {
    fn default() -> Self {
        Self {
            window_mode: WindowMode::Borderless,
            width: 1920,
            height: 1080,
            refresh_rate: 0,
            monitor: 0,
            monitor_name: String::new(),
            aspect_ratio: AspectRatio::Auto,
            custom_aspect_width: 21.0,
            custom_aspect_height: 9.0,
            hud: HudPlacement::Centered16x9,
        }
    }
}

impl DisplaySettings {
    /// Width divided by height of the picture, for an output surface of the given size.
    pub fn aspect(&self, surface_width: u32, surface_height: u32) -> f32 {
        let value = match self.aspect_ratio {
            AspectRatio::Auto => surface_width as f32 / surface_height.max(1) as f32,
            AspectRatio::Wide16x9 => 16.0 / 9.0,
            // The marketing names are rounded: the panels are 64:27 and 32:9.
            AspectRatio::Ultrawide21x9 => 64.0 / 27.0,
            AspectRatio::SuperUltrawide32x9 => 32.0 / 9.0,
            AspectRatio::Custom => self.custom_aspect_width / self.custom_aspect_height,
        };
        if value.is_finite() && value > 0.0 {
            value
        } else {
            NATIVE_ASPECT
        }
    }

    fn sanitize(&mut self) {
        self.width = self.width.clamp(320, 16384);
        self.height = self.height.clamp(240, 16384);
        self.refresh_rate = self.refresh_rate.min(1000);
        if !(self.custom_aspect_width.is_finite() && self.custom_aspect_width >= 1.0) {
            self.custom_aspect_width = 21.0;
        }
        if !(self.custom_aspect_height.is_finite() && self.custom_aspect_height >= 1.0) {
            self.custom_aspect_height = 9.0;
        }
        self.custom_aspect_width = self.custom_aspect_width.min(100.0);
        self.custom_aspect_height = self.custom_aspect_height.min(100.0);
    }
}

// ---------------------------------------------------------------------------------------------
// Graphics
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FramerateCap {
    #[default]
    Uncapped,
    /// Cap at the monitor's refresh rate.
    Monitor,
    /// Cap at `framerate_custom`.
    Custom,
}

impl FramerateCap {
    pub const ALL: [Self; 3] = [Self::Uncapped, Self::Monitor, Self::Custom];

    pub fn label(self) -> &'static str {
        match self {
            Self::Uncapped => "Uncapped",
            Self::Monitor => "Monitor refresh",
            Self::Custom => "Custom",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextureFilter {
    /// Whatever each of the game's materials asks for.
    #[default]
    Game,
    /// Force point sampling.
    Nearest,
    /// Force linear sampling with mipmaps.
    Linear,
}

impl TextureFilter {
    pub const ALL: [Self; 3] = [Self::Game, Self::Nearest, Self::Linear];

    pub fn label(self) -> &'static str {
        match self {
            Self::Game => "Game default",
            Self::Nearest => "Nearest",
            Self::Linear => "Linear",
        }
    }
}

/// What the game draws over the picture to show how it is running.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceOverlay {
    /// A small frame-rate counter in the style of the game's own counters.
    Fps,
    /// A panel with frame times, a graph of them, 1% lows, processor, graphics card and memory use.
    Dev,
    /// Last, as serde wants it so: also what any word the file has here that is not known reads as.
    #[default]
    #[serde(other)]
    Off,
}

impl PerformanceOverlay {
    pub const ALL: [Self; 3] = [Self::Off, Self::Fps, Self::Dev];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Fps => "On",
            Self::Dev => "Dev",
        }
    }

    /// The word used in the settings file and by the game's `--overlay` option.
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Fps => "fps",
            Self::Dev => "dev",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|o| o.name().eq_ignore_ascii_case(name.trim()))
    }

    /// The one after this, wrapping round: what the game's overlay key switches to.
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Fps,
            Self::Fps => Self::Dev,
            Self::Dev => Self::Off,
        }
    }
}

/// MSAA sample counts the runtime accepts.
pub const MSAA_LEVELS: [u8; 4] = [1, 2, 4, 8];
/// Anisotropic filtering levels the runtime accepts.
pub const ANISOTROPY_LEVELS: [u8; 5] = [1, 2, 4, 8, 16];
/// Largest internal resolution multiplier.
pub const MAX_INTERNAL_SCALE: f32 = 8.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphicsSettings {
    pub framerate_cap: FramerateCap,
    /// Frames per second, used when `framerate_cap` is `custom`.
    pub framerate_custom: u32,
    pub vsync: bool,
    /// Internal resolution as a multiple of the output resolution (0.5 to 8.0).
    pub internal_scale: f32,
    /// MSAA samples: 1 (off), 2, 4 or 8.
    pub msaa: u8,
    /// Anisotropic filtering: 1 (off), 2, 4, 8 or 16.
    pub anisotropy: u8,
    pub texture_filter: TextureFilter,
    /// Show the HD texture pack's upscaled copies of the game's textures, where it has them.
    pub hd_textures: bool,
    /// Draw frames between game ticks by interpolating transforms.
    pub frame_interpolation: bool,
    /// The frame-rate counter drawn over the picture: off, a small counter, or the developer panel.
    pub performance_overlay: PerformanceOverlay,
    // There is no graphics API choice: the PC build renders with Vulkan only. Settings files
    // written before that still say `api = ...`; the key is ignored when read.
}

impl Default for GraphicsSettings {
    fn default() -> Self {
        Self {
            framerate_cap: FramerateCap::Uncapped,
            framerate_custom: 144,
            vsync: false,
            internal_scale: 1.0,
            msaa: 4,
            anisotropy: 16,
            texture_filter: TextureFilter::Game,
            hd_textures: true,
            frame_interpolation: true,
            performance_overlay: PerformanceOverlay::Off,
        }
    }
}

impl GraphicsSettings {
    /// Frames per second to cap at, or `None` for no cap.
    pub fn framerate_limit(&self, monitor_refresh_hz: f32) -> Option<f32> {
        match self.framerate_cap {
            FramerateCap::Uncapped => None,
            FramerateCap::Monitor => Some(monitor_refresh_hz.max(1.0)),
            FramerateCap::Custom => Some(self.framerate_custom.max(1) as f32),
        }
    }

    fn sanitize(&mut self) {
        self.framerate_custom = self.framerate_custom.clamp(20, 1000);
        if !self.internal_scale.is_finite() {
            self.internal_scale = 1.0;
        }
        self.internal_scale = self.internal_scale.clamp(0.5, MAX_INTERNAL_SCALE);
        self.msaa = nearest_level(self.msaa, &MSAA_LEVELS);
        self.anisotropy = nearest_level(self.anisotropy, &ANISOTROPY_LEVELS);
    }
}

/// The largest allowed level that does not exceed `value`.
fn nearest_level(value: u8, levels: &[u8]) -> u8 {
    levels
        .iter()
        .copied()
        .filter(|l| *l <= value)
        .max()
        .unwrap_or(levels[0])
}

// ---------------------------------------------------------------------------------------------
// Audio
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    /// 0.0 to 1.0.
    pub master_volume: f32,
    /// 0.0 to 1.0, multiplied by `master_volume`.
    pub music_volume: f32,
    /// 0.0 to 1.0, multiplied by `master_volume`.
    pub effects_volume: f32,
    /// Output device name; empty means the system default device.
    pub output_device: String,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            master_volume: 1.0,
            music_volume: 0.8,
            effects_volume: 1.0,
            output_device: String::new(),
        }
    }
}

impl AudioSettings {
    /// Linear gain for music.
    pub fn music_gain(&self) -> f32 {
        self.master_volume * self.music_volume
    }

    /// Linear gain for sound effects.
    pub fn effects_gain(&self) -> f32 {
        self.master_volume * self.effects_volume
    }

    fn sanitize(&mut self) {
        self.master_volume = clamp_unit(self.master_volume);
        self.music_volume = clamp_unit(self.music_volume);
        self.effects_volume = clamp_unit(self.effects_volume);
    }
}

// ---------------------------------------------------------------------------------------------
// Input
// ---------------------------------------------------------------------------------------------

/// What moves the Wii Remote pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointerSource {
    #[default]
    Mouse,
    RightStick,
}

impl PointerSource {
    pub const ALL: [Self; 2] = [Self::Mouse, Self::RightStick];

    pub fn label(self) -> &'static str {
        match self {
            Self::Mouse => "Mouse",
            Self::RightStick => "Right stick",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InputSettings {
    pub pointer_source: PointerSource,
    /// Pointer speed multiplier (0.1 to 5.0).
    pub pointer_sensitivity: f32,
    /// Left stick (Nunchuk stick) deadzone, 0.0 to 0.9.
    pub stick_deadzone: f32,
    /// Right stick deadzone when it drives the pointer, 0.0 to 0.9.
    pub pointer_deadzone: f32,
    /// How far an analog trigger or stick must travel to count as a button press, 0.05 to 0.95.
    pub trigger_threshold: f32,
    /// Keyboard and mouse binding for each action.
    pub keyboard: Bindings<InputBind>,
    /// Gamepad binding for each action.
    pub gamepad: Bindings<GamepadBind>,
}

impl Default for InputSettings {
    fn default() -> Self {
        Self {
            pointer_source: PointerSource::Mouse,
            pointer_sensitivity: 1.0,
            stick_deadzone: 0.15,
            pointer_deadzone: 0.15,
            trigger_threshold: 0.5,
            keyboard: bindings::default_keyboard(),
            gamepad: bindings::default_gamepad(),
        }
    }
}

impl InputSettings {
    fn sanitize(&mut self) {
        let fix = |v: f32, lo: f32, hi: f32, default: f32| {
            if v.is_finite() {
                v.clamp(lo, hi)
            } else {
                default
            }
        };
        self.pointer_sensitivity = fix(self.pointer_sensitivity, 0.1, 5.0, 1.0);
        self.stick_deadzone = fix(self.stick_deadzone, 0.0, 0.9, 0.15);
        self.pointer_deadzone = fix(self.pointer_deadzone, 0.0, 0.9, 0.15);
        self.trigger_threshold = fix(self.trigger_threshold, 0.05, 0.95, 0.5);
    }
}

// ---------------------------------------------------------------------------------------------
// Launcher
// ---------------------------------------------------------------------------------------------

/// Launcher-only preferences; the runtime ignores them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherSettings {
    /// Launcher background music muted.
    pub mute_music: bool,
    /// Close the launcher once the game has started.
    pub close_on_play: bool,
    /// The game's music stream the launcher plays, as its path under the game's `files`
    /// folder (for example `AudioRes/Stream/SMG2_worldmap06_multi.ast`). Empty: the title
    /// screen's music.
    pub music_track: String,
    /// Move on through the game's tracks in a random order instead of repeating one.
    pub music_shuffle: bool,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            mute_music: false,
            close_on_play: true,
            music_track: String::new(),
            music_shuffle: false,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sb4-settings-test-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("nested").join(SETTINGS_FILE_NAME)
    }

    fn customized() -> Settings {
        let mut s = Settings::default();
        s.game.disc_image = Some(PathBuf::from(r"D:\Games\My Disc\game.wbfs"));
        s.game.common_key = Some(PathBuf::from(r"D:\Games\keys\common-key.bin"));
        s.game.extracted_dir = Some(PathBuf::from(r"D:\Games\extracted"));
        s.display.window_mode = WindowMode::Fullscreen;
        s.display.width = 5120;
        s.display.height = 1440;
        s.display.refresh_rate = 240;
        s.display.monitor = 1;
        s.display.monitor_name = r"\\.\DISPLAY2".into();
        s.display.aspect_ratio = AspectRatio::Custom;
        s.display.custom_aspect_width = 48.0;
        s.display.custom_aspect_height = 9.0;
        s.display.hud = HudPlacement::Edges;
        s.graphics.framerate_cap = FramerateCap::Custom;
        s.graphics.framerate_custom = 240;
        s.graphics.vsync = true;
        s.graphics.internal_scale = 2.5;
        s.graphics.msaa = 8;
        s.graphics.anisotropy = 4;
        s.graphics.texture_filter = TextureFilter::Linear;
        s.graphics.hd_textures = false;
        s.graphics.frame_interpolation = false;
        s.graphics.performance_overlay = PerformanceOverlay::Dev;
        s.audio.master_volume = 0.5;
        s.audio.music_volume = 0.25;
        s.audio.effects_volume = 0.75;
        s.audio.output_device = "Speakers (USB Audio)".into();
        s.input.pointer_source = PointerSource::RightStick;
        s.input.pointer_sensitivity = 2.0;
        s.input.stick_deadzone = 0.3;
        s.input.pointer_deadzone = 0.05;
        s.input.trigger_threshold = 0.7;
        s.input
            .keyboard
            .set(Action::A, Some(InputBind::Key(Key::Enter)));
        s.input.keyboard.set(Action::Shake, None);
        s.input
            .keyboard
            .set(Action::Minus, Some(InputBind::Mouse(MouseButton::Extra2)));
        s.input.gamepad.set(
            Action::Shake,
            Some(GamepadBind::Axis(PadAxis::RightZ, AxisDirection::Positive)),
        );
        s.input.gamepad.set(Action::C, None);
        s.launcher.mute_music = true;
        s.launcher.close_on_play = false;
        s.launcher.music_track = "AudioRes/Stream/SMG2_galaxy07_strm.ast".into();
        s.launcher.music_shuffle = true;
        s
    }

    #[test]
    fn defaults_match_the_plan() {
        let s = Settings::default();
        assert_eq!(s.graphics.framerate_cap, FramerateCap::Uncapped);
        assert!(s.graphics.frame_interpolation);
        assert!(s.graphics.hd_textures, "the HD texture pack is on by default");
        assert_eq!(s.graphics.performance_overlay, PerformanceOverlay::Off);
        assert_eq!(s.display.aspect_ratio, AspectRatio::Auto);
        assert_eq!(s.display.hud, HudPlacement::Centered16x9);
        assert_eq!(s.input.pointer_source, PointerSource::Mouse);
        assert_eq!(s.game.source(), None);
        for action in Action::ALL {
            assert!(
                s.input.keyboard.get(action).is_some(),
                "no default keyboard binding for {action:?}"
            );
            assert!(
                s.input.gamepad.get(action).is_some(),
                "no default gamepad binding for {action:?}"
            );
        }
    }

    #[test]
    fn default_round_trips_through_toml() {
        let s = Settings::default();
        let text = s.to_toml().unwrap();
        assert_eq!(Settings::from_toml(&text).unwrap(), s);
    }

    #[test]
    fn customized_round_trips_through_toml() {
        let s = customized();
        let text = s.to_toml().unwrap();
        let back = Settings::from_toml(&text).unwrap();
        assert_eq!(back, s, "TOML was:\n{text}");
    }

    #[test]
    fn round_trips_through_a_file() {
        let path = temp_file("file");
        let s = customized();
        s.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path).unwrap(), s);
        assert_eq!(Settings::load_or_default_from(&path), s);
        // Saving again replaces the file rather than failing on the existing one.
        let mut changed = s.clone();
        changed.graphics.msaa = 2;
        changed.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path).unwrap().graphics.msaa, 2);
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn missing_file_gives_defaults() {
        let path = temp_file("missing");
        assert!(matches!(
            Settings::load_from(&path),
            Err(SettingsError::Io(_))
        ));
        assert_eq!(Settings::load_or_default_from(&path), Settings::default());
    }

    #[test]
    fn invalid_file_gives_defaults() {
        assert!(matches!(
            Settings::from_toml("this is = not [valid"),
            Err(SettingsError::Parse(_))
        ));
        let path = temp_file("invalid");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "display = 7").unwrap();
        assert_eq!(Settings::load_or_default_from(&path), Settings::default());
        let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
    }

    #[test]
    fn partial_file_fills_in_defaults() {
        let s = Settings::from_toml(
            r#"
            [display]
            aspect_ratio = "32:9"

            [graphics]
            msaa = 2
            # Written before the PC build went Vulkan-only: ignored.
            api = "dx12"

            [input.keyboard]
            a = "Space"
            # Written before the PC port dropped the HOME button: ignored.
            home = "Escape"

            [input.gamepad]
            home = "Guide"

            [launcher]
            music_track = "AudioRes/Stream/SMG2_worldmap06_multi.ast"
            "#,
        )
        .unwrap();
        assert_eq!(s.display.aspect_ratio, AspectRatio::SuperUltrawide32x9);
        assert_eq!(s.display.width, DisplaySettings::default().width);
        assert_eq!(s.graphics.msaa, 2);
        assert!(s.graphics.frame_interpolation);
        assert_eq!(
            s.launcher.music_track,
            "AudioRes/Stream/SMG2_worldmap06_multi.ast"
        );
        assert!(!s.launcher.music_shuffle);
        assert!(!s.to_toml().unwrap().contains("\napi ="));
        assert!(!s.to_toml().unwrap().contains("\nhome ="));
        assert_eq!(
            s.input.keyboard.get(Action::A),
            Some(InputBind::Key(Key::Space))
        );
        // Actions the file does not mention keep their default binding.
        assert_eq!(
            s.input.keyboard.get(Action::B),
            Settings::default().input.keyboard.get(Action::B)
        );
        // A gamepad table holding only the dropped HOME button is all defaults.
        assert_eq!(s.input.gamepad, Settings::default().input.gamepad);
    }

    #[test]
    fn enum_spellings_are_stable() {
        let text = customized().to_toml().unwrap();
        for needle in [
            "window_mode = \"fullscreen\"",
            "aspect_ratio = \"custom\"",
            "hud = \"edges\"",
            "framerate_cap = \"custom\"",
            "texture_filter = \"linear\"",
            "hd_textures = false",
            "performance_overlay = \"dev\"",
            "music_shuffle = true",
            "pointer_source = \"right_stick\"",
            "a = \"Enter\"",
            "shake = \"\"",
            "minus = \"Mouse:Extra2\"",
            "shake = \"Axis:RightZ+\"",
        ] {
            assert!(text.contains(needle), "missing `{needle}` in:\n{text}");
        }
        let defaults = Settings::default().to_toml().unwrap();
        for needle in [
            "aspect_ratio = \"auto\"",
            "hud = \"centered_16_9\"",
            "framerate_cap = \"uncapped\"",
            "performance_overlay = \"off\"",
            "window_mode = \"borderless\"",
        ] {
            assert!(
                defaults.contains(needle),
                "missing `{needle}` in:\n{defaults}"
            );
        }
    }

    #[test]
    fn performance_overlay_names_and_cycle() {
        for overlay in PerformanceOverlay::ALL {
            assert_eq!(PerformanceOverlay::from_name(overlay.name()), Some(overlay));
        }
        assert_eq!(PerformanceOverlay::from_name(" DEV "), Some(PerformanceOverlay::Dev));
        assert_eq!(PerformanceOverlay::from_name("on"), None);
        let mut seen = vec![PerformanceOverlay::Off];
        for _ in 0..3 {
            seen.push(seen.last().unwrap().next());
        }
        assert_eq!(seen, [PerformanceOverlay::Off, PerformanceOverlay::Fps, PerformanceOverlay::Dev, PerformanceOverlay::Off]);
        let s = Settings::from_toml("[graphics]\nperformance_overlay = \"fps\"").unwrap();
        assert_eq!(s.graphics.performance_overlay, PerformanceOverlay::Fps);
        let s = Settings::from_toml("[graphics]\nmsaa = 4\nperformance_overlay = \"loud\"").unwrap();
        assert_eq!(s.graphics.performance_overlay, PerformanceOverlay::Off);
    }

    #[test]
    fn the_overlay_key_cannot_collide_with_a_default_binding() {
        let s = Settings::default();
        for action in Action::ALL {
            assert_ne!(s.input.keyboard.get(action), Some(InputBind::Key(Key::F3)), "{action:?}");
        }
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let s = Settings::from_toml(
            r#"
            [display]
            width = 1
            custom_aspect_height = 0.0

            [graphics]
            msaa = 3
            anisotropy = 200
            internal_scale = 99.0
            framerate_custom = 5

            [audio]
            master_volume = 4.0
            music_volume = -1.0

            [input]
            stick_deadzone = 2.0
            "#,
        )
        .unwrap();
        assert_eq!(s.display.width, 320);
        assert_eq!(s.display.custom_aspect_height, 9.0);
        assert_eq!(s.graphics.msaa, 2);
        assert_eq!(s.graphics.anisotropy, 16);
        assert_eq!(s.graphics.internal_scale, MAX_INTERNAL_SCALE);
        assert_eq!(s.graphics.framerate_custom, 20);
        assert_eq!(s.audio.master_volume, 1.0);
        assert_eq!(s.audio.music_volume, 0.0);
        assert_eq!(s.input.stick_deadzone, 0.9);
    }

    #[test]
    fn game_source_prefers_the_extracted_folder() {
        let mut g = GameSettings::default();
        g.disc_image = Some("a.wbfs".into());
        assert_eq!(g.source(), None, "a disc image alone needs a key");
        g.common_key = Some("key.bin".into());
        assert_eq!(
            g.source(),
            Some(GameSource::Disc {
                image: "a.wbfs".into(),
                common_key: "key.bin".into()
            })
        );
        g.extracted_dir = Some("extracted".into());
        assert_eq!(g.source(), Some(GameSource::Extracted("extracted".into())));
    }

    #[test]
    fn helpers_compute_limits_and_aspect() {
        let mut s = Settings::default();
        assert_eq!(s.graphics.framerate_limit(144.0), None);
        s.graphics.framerate_cap = FramerateCap::Monitor;
        assert_eq!(s.graphics.framerate_limit(144.0), Some(144.0));
        s.graphics.framerate_cap = FramerateCap::Custom;
        s.graphics.framerate_custom = 90;
        assert_eq!(s.graphics.framerate_limit(144.0), Some(90.0));

        assert!((s.display.aspect(3440, 1440) - 3440.0 / 1440.0).abs() < 1e-6);
        s.display.aspect_ratio = AspectRatio::SuperUltrawide32x9;
        assert!((s.display.aspect(1920, 1080) - 32.0 / 9.0).abs() < 1e-6);
        s.display.aspect_ratio = AspectRatio::Custom;
        s.display.custom_aspect_width = 4.0;
        s.display.custom_aspect_height = 3.0;
        assert!((s.display.aspect(1920, 1080) - 4.0 / 3.0).abs() < 1e-6);

        assert!((s.audio.music_gain() - 0.8).abs() < 1e-6);
    }

    #[test]
    fn default_path_ends_with_the_documented_name() {
        let path = Settings::default_path();
        assert!(path.ends_with(Path::new(APP_DIR_NAME).join(SETTINGS_FILE_NAME)));
    }
}
