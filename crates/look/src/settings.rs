//! The launcher's settings screen, which the game's own settings menu (F2) is too: the big menu
//! of pages down the left, the page that is open in its window on the right, and the pages
//! themselves (Display, Graphics, Audio, Controls; the VR page is [`crate::page::vr_page`]),
//! with the prompt that takes a key or button for a binding. The launcher draws it over its
//! sky and the game over its own picture, with the same code, so both look and behave alike.
//!
//! What differs between the two programs comes in through [`Host`]: the monitors and sound
//! devices there are, the gamepad, and, in the game, the settings it started with (for the
//! options that only change at the next start).

use crate::gamefiles::Check;
use crate::monitors::Monitor;
use crate::page::{self, Popup, VrPage, key_step};
use crate::ui::theme::{Face, Pic};
use crate::ui::widgets::{self, BindState, Kind, MENU_TEXT, MenuItem, ROW, Rows, SMALL, TEXT};
use crate::ui::{Cx, NavInput, Sfx, color, fade};
use egui::{self, Align2, Color32, Id, Rect, Ui, pos2, vec2};
use crate::prompts::Wii;
use sb4_settings::{
    ANISOTROPY_LEVELS, Action, AspectRatio, CoStar, DisplaySettings, FramerateCap, GamepadBind, HudPlacement, InputBind,
    InputSettings, MSAA_LEVELS, NATIVE_ASPECT, PadKind, PerformanceOverlay, PointerSource, PromptStyle, Settings, Slot,
    TextureFilter, WindowMode,
};

/// Height of the launcher window's title strip at scale 1. The game's settings menu leaves
/// the same room at the top, so its pages are laid out as the launcher's are.
pub const TITLE_STRIP: f32 = 38.0;
/// Height of the player's ship in the title strip, as a share of the strip's.
pub const SHIP_SHARE: f32 = 0.66;

/// The pages of the settings screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    Display,
    Graphics,
    Audio,
    Controls,
    Vr,
}

impl Tab {
    pub const ALL: [Tab; 5] = [Tab::Display, Tab::Graphics, Tab::Audio, Tab::Controls, Tab::Vr];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Display => "Display",
            Tab::Graphics => "Graphics",
            Tab::Audio => "Audio",
            Tab::Controls => "Controls",
            Tab::Vr => "VR",
        }
    }

    /// Looks a page up by the name used on the command line.
    pub fn from_name(name: &str) -> Option<Tab> {
        Some(match name.to_ascii_lowercase().as_str() {
            "display" => Tab::Display,
            "graphics" => Tab::Graphics,
            "audio" => Tab::Audio,
            "controls" | "input" => Tab::Controls,
            "vr" => Tab::Vr,
            _ => return None,
        })
    }
}

/// Which side of a screen the arrow keys and the gamepad move through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// The big menu on the left.
    Menu,
    /// The rows of the panel on the right.
    Panel,
}

/// Where things go on every screen.
pub struct Layout {
    pub logo: Rect,
    /// The line under the logo the menu starts below.
    pub brand: Rect,
    /// The big menu's column.
    pub menu: Rect,
    pub panel: Rect,
    pub footer: Rect,
}

/// Lays a screen out in `area` (the window below its title strip).
pub fn layout(area: Rect, s: f32, logo_aspect: Option<f32>) -> Layout {
    let margin = 34.0 * s;
    let footer = Rect::from_min_max(
        pos2(area.left() + margin, area.bottom() - 46.0 * s),
        pos2(area.right() - margin, area.bottom() - 8.0 * s),
    );
    let menu_width = (area.width() * 0.3).clamp(290.0 * s, 430.0 * s);
    let aspect = logo_aspect.unwrap_or(2.2).max(0.5);
    let logo_height = (area.height() * 0.21).clamp(84.0 * s, 170.0 * s);
    let logo_width = (logo_height * aspect).min(menu_width + 40.0 * s);
    let logo = Rect::from_min_size(
        pos2(area.left() + margin, area.top() + 10.0 * s),
        vec2(logo_width, logo_width / aspect),
    );
    let brand = Rect::from_min_size(
        pos2(area.left() + margin, logo.bottom() + 2.0 * s),
        vec2(menu_width + 40.0 * s, 0.0),
    );
    let menu_left = area.left() + margin + 46.0 * s;
    let menu = Rect::from_min_max(
        pos2(menu_left, brand.bottom() + 30.0 * s),
        pos2(menu_left + menu_width, footer.top() - 10.0 * s),
    );
    let panel = Rect::from_min_max(
        pos2(menu.right() + 56.0 * s, area.top() + 22.0 * s),
        pos2(area.right() - margin, footer.top() - 8.0 * s),
    );
    Layout {
        logo,
        brand,
        menu,
        panel,
        footer,
    }
}

/// The game's logo at the top left of a screen; where it could not be read, `name` in the
/// logo's gold.
pub fn header(painter: &egui::Painter, cx: &Cx, l: &Layout, name: &str) {
    if !cx.theme.paint_logo(painter, l.logo, cx.time) {
        cx.theme.text_ink(
            painter,
            Face::Title,
            l.logo.left_center(),
            Align2::LEFT_CENTER,
            name,
            l.logo.height() * 0.6,
            cx.gold_ink(),
        );
    }
}

/// A dark fade behind the menu column, so its white lettering reads over whatever is behind.
pub fn column_shade(painter: &egui::Painter, cx: &Cx, screen: Rect) {
    let column = Rect::from_min_max(
        screen.min,
        pos2(screen.left() + screen.width() * 0.46, screen.bottom()),
    );
    cx.theme.fill_h(
        painter,
        column,
        fade(color::SHADE, 0.62),
        egui::Color32::TRANSPARENT,
    );
}

/// What the A and B buttons do on a screen with a menu and a panel, for
/// [`page::button_hints`].
pub fn hints(focus: Focus) -> &'static [(char, &'static str)] {
    match focus {
        Focus::Panel => &[('0', "Change"), ('1', "Menu")],
        Focus::Menu => &[('0', "Select"), ('1', "Back")],
    }
}

// ---------------------------------------------------------------------------------------------
// What the program showing the pages tells them
// ---------------------------------------------------------------------------------------------

/// The gamepad, as the Controls page shows it.
pub trait Pad {
    /// Name of the gamepad in use, if one is connected.
    fn name(&self) -> Option<String>;
    /// What kind of gamepad it is, which decides what its buttons are called.
    fn kind(&self) -> PadKind {
        PadKind::default()
    }
    /// Position of the left (`true`) or right stick, each axis in -1.0..1.0, up positive.
    fn stick(&self, left: bool) -> (f32, f32);
    /// True while the input of `bind` is held past `threshold`.
    fn is_held(&self, bind: GamepadBind, threshold: f32) -> bool;
}

/// No gamepad at all.
pub struct NoPad;

impl Pad for NoPad {
    fn name(&self) -> Option<String> {
        None
    }

    fn stick(&self, _left: bool) -> (f32, f32) {
        (0.0, 0.0)
    }

    fn is_held(&self, _bind: GamepadBind, _threshold: f32) -> bool {
        false
    }
}

/// The gamepad's presses, as a binding prompt takes them.
pub trait PadPresses {
    /// Forgets any press that happened before a prompt opened.
    fn clear_pressed(&mut self);
    /// Takes the most recent button press or stick push, if there was one since the last call.
    fn take_pressed(&mut self) -> Option<GamepadBind>;
}

/// What the pages need to know from the program showing them.
pub struct Host<'a> {
    pub monitors: &'a [Monitor],
    /// The sound output devices, by name.
    pub audio_devices: &'a [String],
    /// The sound output: whether it is open, and what to say about it.
    pub audio_status: (bool, &'a str),
    /// The HD texture pack has been built.
    pub hd_pack: bool,
    /// The player's own texture pack and the texture dump.
    pub textures: Textures<'a>,
    /// The world whose sky the Display page's preview shows.
    pub world: usize,
    pub pad: &'a dyn Pad,
    /// Keys and mouse buttons held this frame.
    pub held: &'a [InputBind],
    /// In the game: the settings it started with. An option that only changes at the next
    /// start says so under itself while it differs from them. `None` in the launcher, where
    /// every option is for the next start anyway.
    pub running: Option<&'a Settings>,
}

/// What the Graphics page says about the player's own texture pack and the texture dump.
#[derive(Clone, Copy)]
pub struct Textures<'a> {
    /// How many textures the chosen pack folder has pictures for: in the launcher, as counted
    /// (`None` while that is being done or with no folder chosen); in the game, what it
    /// started with (`None` when it started without the pack).
    pub pack_files: Option<usize>,
    /// The folder dumped textures are written to.
    pub dump_folder: &'a std::path::Path,
    /// Set by the page when the player asks to choose the pack's folder: the launcher then
    /// opens the system's folder dialog. `None` in the game, which has none to open.
    pub choose_pack: Option<&'a std::cell::Cell<bool>>,
}

impl Textures<'_> {
    /// No pack and nothing to ask: for pages drawn without a program around them.
    pub fn none() -> Textures<'static> {
        Textures { pack_files: None, dump_folder: std::path::Path::new(""), choose_pack: None }
    }
}

impl Host<'_> {
    /// Under an option the running game cannot change: `note`, while the option differs from
    /// what the game started with.
    fn next_start(&self, ui: &Ui, cx: &Cx, rows: &mut Rows, differs: impl FnOnce(&Settings) -> bool, note: &str) {
        if self.running.is_some_and(differs) {
            rows.note(ui, cx, note, color::WARN);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Bindings: the "press a key or button" prompt
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureKind {
    Keyboard,
    Gamepad,
}

/// A "press a key or button" prompt in progress.
pub struct Capture {
    pub kind: CaptureKind,
    pub action: Action,
    /// The action's main binding or its alternate.
    pub slot: Slot,
    pub started: f64,
    /// Keyboard only: every key and button has been released since the prompt opened, so the
    /// click that opened it is not taken as the binding.
    pub armed: bool,
    /// The prompt has just opened and stale gamepad presses must still be thrown away.
    pub fresh: bool,
}

/// Keys the port keeps for itself, which a binding prompt does not take: F2 opens the settings
/// menu in the game, F3 switches the FPS counter, and F4 is Alt+F4's.
pub fn reserved(bind: &InputBind) -> bool {
    use sb4_settings::Key;
    matches!(bind, InputBind::Key(Key::F2 | Key::F3 | Key::F4))
}

/// Seconds a capture prompt waits before giving up.
pub const CAPTURE_SECONDS: f64 = 6.0;

/// Advances a "press a key or button" prompt. `held` is what the keyboard and mouse are
/// holding this frame. A binding taken goes into `input`; if another action had it, `toast`
/// says so.
pub fn update_capture(
    capture: &mut Option<Capture>,
    input: &mut InputSettings,
    toast: &mut Option<(String, f64)>,
    now: f64,
    held: &[InputBind],
    pads: &mut dyn PadPresses,
) {
    let Some(prompt) = capture else {
        // Presses made while no prompt is open must not be waiting when one opens.
        pads.clear_pressed();
        return;
    };
    if prompt.fresh {
        pads.clear_pressed();
        prompt.fresh = false;
    }
    if now - prompt.started > CAPTURE_SECONDS {
        *capture = None;
        return;
    }
    let (action, slot) = (prompt.action, prompt.slot);
    // An input does one thing: taken for this action, it leaves the action that had it.
    let (stolen, left) = match prompt.kind {
        CaptureKind::Keyboard => {
            if !prompt.armed {
                prompt.armed = held.is_empty();
                return;
            }
            let Some(&bind) = held.iter().find(|b| !reserved(b)) else {
                if !held.is_empty() {
                    page::show_toast(toast, "F2, F3 and F4 are the game's own keys: choose another", now);
                }
                return;
            };
            let stolen = input.keyboard.assign_slot(action, slot, bind);
            let left = |other: Action| input.keyboard.shown(other).is_some();
            (stolen.first().copied(), stolen.first().is_some_and(|o| left(*o)))
        }
        CaptureKind::Gamepad => {
            let Some(bind) = pads.take_pressed() else {
                return;
            };
            let stolen = input.gamepad.assign_slot(action, slot, bind);
            let left = |other: Action| input.gamepad.shown(other).is_some();
            (stolen.first().copied(), stolen.first().is_some_and(|o| left(*o)))
        }
    };
    *capture = None;
    if let Some(other) = stolen {
        let text = if left {
            format!("That was one of {}'s inputs: it keeps its other one", other.does())
        } else {
            format!("That was {}'s input: {} is now unbound", other.does(), other.does())
        };
        page::show_toast(toast, text, now);
    }
}

/// A centred box in the game's window frame, with a heading, some lines of text, and
/// optionally an OK button. Returns true when OK was pressed.
pub fn message_box(ui: &egui::Ui, cx: &Cx, title: &str, lines: &[String], ok: bool) -> bool {
    let s = cx.s;
    let screen = ui.ctx().screen_rect();
    let width = (screen.width() * 0.62).clamp(420.0 * s, 820.0 * s);
    let lines = message_lines(cx, screen, lines);
    let line = 26.0 * s;
    let height = 84.0 * s + line * lines.len() as f32 + if ok { 84.0 * s } else { 30.0 * s };
    let rect = Rect::from_center_size(screen.center(), vec2(width, height));
    // The game's own system window: all teal inside its white ring, lettered white.
    cx.theme.game_box(ui.painter(), rect, cx.panel_style());
    cx.theme.text(
        ui.painter(),
        Face::Title,
        pos2(rect.center().x, rect.top() + 44.0 * s),
        Align2::CENTER_CENTER,
        title,
        32.0 * s,
        Color32::WHITE,
    );
    for (i, text) in lines.iter().enumerate() {
        let strip = Rect::from_min_size(
            pos2(
                rect.left() + 30.0 * s,
                rect.top() + 78.0 * s + line * i as f32,
            ),
            vec2(rect.width() - 60.0 * s, line),
        );
        widgets::centered_text(ui, cx, strip, text, TEXT * s, Color32::WHITE);
    }
    if !ok {
        return false;
    }
    let button = Rect::from_center_size(
        pos2(rect.center().x, rect.bottom() - 48.0 * s),
        vec2(180.0 * s, 48.0 * s),
    );
    widgets::button(
        ui,
        cx,
        button,
        Id::new("message_ok"),
        "OK",
        Kind::Primary,
        true,
    )
}

/// The lines of a [`message_box`], those too long for it (an error with a path in it) broken
/// into several; at most four each, so that the box stays in the window.
fn message_lines(cx: &Cx, screen: Rect, lines: &[String]) -> Vec<String> {
    let (s, size) = (cx.s, TEXT * cx.s);
    let room = (screen.width() * 0.62).clamp(420.0 * s, 820.0 * s) - 60.0 * s - size * 0.6;
    let mut broken = Vec::new();
    for line in lines {
        let mut parts = cx.theme.wrap(Face::Body, line, size, room);
        if parts.len() < 2 {
            broken.push(line.clone());
            continue;
        }
        if parts.len() > 4 {
            // The last line shows how it goes on and how it ends. (Taken from the text itself: a
            // long word was broken where there is no space.)
            parts.truncate(3);
            let mut shown = parts.iter().flat_map(|part| part.chars()).filter(|c| !c.is_whitespace()).count();
            let rest = line.trim_start_matches(|c: char| {
                let before = c.is_whitespace() || shown > 0;
                shown -= usize::from(shown > 0 && !c.is_whitespace());
                before
            });
            parts.push(cx.theme.fit(Face::Body, rest, size, room));
        }
        broken.extend(parts);
    }
    broken
}

/// A question in the same box, over everything inside `below`, with a button to do it and one
/// not to (`buttons`, in that order). `focus` is the one the keys are on: the arrows change it,
/// Select takes it, Back is no. Returns the answer once there is one.
#[allow(clippy::too_many_arguments)]
pub fn question(
    ctx: &egui::Context,
    cx: &Cx,
    below: Rect,
    name: &str,
    title: &str,
    lines: &[String],
    buttons: [&str; 2],
    focus: &mut usize,
) -> Option<bool> {
    let nav = cx.nav;
    if nav.left || nav.right || nav.up || nav.down {
        *focus = 1 - *focus;
        cx.sfx(Sfx::Hover);
    }
    let mut answer = if nav.back { Some(false) } else { None };
    if nav.select {
        answer = Some(*focus == 0);
    }
    if let Some(yes) = answer {
        cx.sfx(if yes { Sfx::Select } else { Sfx::Back });
    }
    let s = cx.s;
    // Two blank lines make room for the buttons inside the box.
    let mut lines = message_lines(cx, ctx.screen_rect(), lines);
    lines.extend([String::new(), String::new()]);
    page::overlay(ctx, cx, name, below, 0.65, |ui| {
        message_box(ui, cx, title, &lines, false);
        let screen = ui.ctx().screen_rect();
        let width = (screen.width() * 0.62).clamp(420.0 * s, 820.0 * s);
        let height = 84.0 * s + 26.0 * s * lines.len() as f32 + 30.0 * s;
        let rect = Rect::from_center_size(screen.center(), vec2(width, height));
        for (i, label) in buttons.into_iter().enumerate() {
            let side = if i == 0 { -1.0 } else { 1.0 };
            let button = Rect::from_center_size(pos2(rect.center().x + side * 110.0 * s, rect.bottom() - 52.0 * s), vec2(190.0 * s, 48.0 * s));
            let kind = if *focus == i { Kind::Primary } else { Kind::Normal };
            if widgets::button(ui, cx, button, Id::new((format!("{name}_button"), i)), label, kind, true) {
                answer = Some(i == 0);
            }
        }
    });
    answer
}

/// The "press a key or button" prompt, over everything inside `below`; a click beside it
/// cancels a gamepad prompt.
pub fn draw_capture(capture: &mut Option<Capture>, ctx: &egui::Context, cx: &Cx, below: Rect) {
    let Some(prompt) = capture else { return };
    let left = (CAPTURE_SECONDS - (cx.time - prompt.started))
        .ceil()
        .max(0.0) as u32;
    let (what, cancel) = match prompt.kind {
        CaptureKind::Keyboard => (
            "Press a key or a mouse button",
            format!("Cancels by itself in {left} s"),
        ),
        CaptureKind::Gamepad => (
            "Press a button, or push a stick or trigger",
            format!("Click anywhere to cancel ({left} s)"),
        ),
    };
    let title = format!("Binding: {} ({})", prompt.action.does(), prompt.action.label());
    let lines = [what.to_string(), cancel];
    let kind = prompt.kind;
    let missed = page::overlay(ctx, cx, "capture", below, 0.6, |ui| {
        message_box(ui, cx, &title, &lines, false);
    });
    if missed && kind == CaptureKind::Gamepad {
        *capture = None;
    }
}

// ---------------------------------------------------------------------------------------------
// The pages
// ---------------------------------------------------------------------------------------------

/// The widest and highest picture today's graphics cards draw: a larger internal resolution is
/// drawn at this.
const LARGEST_PICTURE: f32 = 16384.0;

/// Points `display` at the primary monitor and its desktop resolution.
pub fn use_desktop_resolution(display: &mut DisplaySettings, monitors: &[Monitor]) {
    let Some(monitor) = monitors.first() else {
        return;
    };
    display.monitor = 0;
    display.monitor_name = monitor.device.clone();
    display.monitor_id = monitor.id.clone();
    display.width = monitor.current.width;
    display.height = monitor.current.height;
    display.refresh_rate = 0;
}

/// Gives settings from before the monitor's own id was kept the id of the monitor they mean, so
/// that it is found again whatever its name is then. Not while it is not there: what the
/// settings say of it is all there is to know it by when it is back.
pub fn adopt_monitor(display: &mut DisplaySettings, monitors: &[Monitor]) {
    let Some(monitor) = monitors.get(monitor_index(display, monitors)) else { return };
    if display.monitor_id.is_empty() && (display.monitor == 0 || monitor.device == display.monitor_name) {
        display.monitor_id = monitor.id.clone();
        display.monitor_name = monitor.device.clone();
    }
}

/// Index of the monitor the settings point at (see [`DisplaySettings::choose_monitor`]).
pub fn monitor_index(display: &DisplaySettings, monitors: &[Monitor]) -> usize {
    let known: Vec<(&str, &str)> = monitors.iter().map(|m| (m.id.as_str(), m.device.as_str())).collect();
    display.choose_monitor(&known)
}

/// The settings being edited, and what the pages keep between frames: the open drop-down
/// list and its pick (see [`page::dropdown`]), the short message at the bottom, the binding
/// prompt, and the Controls page's column.
pub struct Pages<'a> {
    pub settings: &'a mut Settings,
    pub popup: &'a mut Option<Popup>,
    pub picked: &'a mut Option<(Id, usize)>,
    pub toast: &'a mut Option<(String, f64)>,
    pub capture: &'a mut Option<Capture>,
    /// On the Controls page: the column the keys are in, of the keyboard's two (0 and 1: the
    /// binding and its alternate) and the gamepad's two (2 and 3).
    pub bind_column: &'a mut usize,
}

impl Pages<'_> {
    /// A drop-down list: draws the closed field, opens the list on click (or A), steps through
    /// it with Left and Right, and returns the index picked.
    #[allow(clippy::too_many_arguments)]
    fn dropdown(
        &mut self,
        ui: &Ui,
        cx: &Cx,
        rect: Rect,
        id: Id,
        current: &str,
        items: Vec<String>,
        selected: Option<usize>,
        keys: Option<NavInput>,
    ) -> Option<usize> {
        page::dropdown(self.popup, self.picked, ui, cx, rect, id, current, items, selected, keys)
    }

    /// Opens the prompt that takes a key or button for `action`'s binding or alternate.
    pub fn start_capture(&mut self, kind: CaptureKind, action: Action, slot: Slot, now: f64) {
        *self.popup = None;
        *self.capture = Some(Capture {
            kind,
            action,
            slot,
            started: now,
            armed: false,
            fresh: true,
        });
    }

    /// Puts `tab`'s settings back to their defaults.
    pub fn reset(&mut self, tab: Tab, host: &Host) {
        let defaults = Settings::default();
        match tab {
            Tab::Display => {
                self.settings.display = defaults.display;
                use_desktop_resolution(&mut self.settings.display, host.monitors);
            }
            // Everything but where the player's texture pack is: a folder chosen is not a
            // preference, and the game's own menu could not choose it again.
            Tab::Graphics => {
                let texture_pack_folder = self.settings.graphics.texture_pack_folder.take();
                self.settings.graphics = sb4_settings::GraphicsSettings { texture_pack_folder, ..defaults.graphics };
            }
            Tab::Audio => self.settings.audio = defaults.audio,
            Tab::Controls => self.settings.input = defaults.input,
            // Everything but whether VR is on.
            Tab::Vr => self.settings.vr = self.settings.vr.reset(),
        }
    }

    // -----------------------------------------------------------------------------------------
    // Display
    // -----------------------------------------------------------------------------------------

    pub fn display(&mut self, ui: &Ui, cx: &Cx, rows: &mut Rows, host: &Host) {
        let s = cx.s;
        // The preview sits to the right of the controls when there is room.
        let full_right = rows.right;
        let wide = rows.width() > 900.0 * s;
        let preview_width = (rows.width() * 0.34).min(400.0 * s);
        if wide {
            rows.right = full_right - preview_width - 26.0 * s;
        }
        rows.label_share = 0.34;
        let top = rows.y;

        rows.heading(ui, cx, "Window");
        let modes = WindowMode::ALL;
        let labels: Vec<&str> = modes.iter().map(|m| m.label()).collect();
        let current = modes
            .iter()
            .position(|m| *m == self.settings.display.window_mode);
        if let Some(i) =
            page::choice_row(ui, cx, rows, "Window mode", "window_mode", &labels, current, true)
        {
            self.settings.display.window_mode = modes[i];
        }
        let now = &self.settings.display;
        host.next_start(
            ui,
            cx,
            rows,
            |r| r.display.window_mode != now.window_mode,
            "The window mode changes the next time the game starts.",
        );

        if !host.monitors.is_empty() {
            let monitor_index = monitor_index(&self.settings.display, host.monitors);
            let control = rows.labeled(ui, cx, "Monitor", true);
            let keys = rows.keys();
            let items: Vec<String> = host.monitors.iter().map(|m| m.label.clone()).collect();
            let label = items.get(monitor_index).cloned().unwrap_or_default();
            if let Some(i) = self.dropdown(
                ui,
                cx,
                control,
                Id::new("monitor"),
                &label,
                items,
                Some(monitor_index),
                keys,
            ) {
                let monitor = host.monitors[i].clone();
                let display = &mut self.settings.display;
                display.monitor = i as u32;
                display.monitor_name = monitor.device.clone();
                display.monitor_id = monitor.id.clone();
                // Keep the resolution if the new monitor has it; otherwise use its desktop mode.
                if !monitor
                    .resolutions()
                    .contains(&(display.width, display.height))
                {
                    display.width = monitor.current.width;
                    display.height = monitor.current.height;
                }
                if !monitor.refresh_rates(display.width, display.height).contains(&display.refresh_rate) {
                    display.refresh_rate = 0;
                }
            }
            let chosen = self::monitor_index(&self.settings.display, host.monitors);
            host.next_start(
                ui,
                cx,
                rows,
                |r| self::monitor_index(&r.display, host.monitors) != chosen,
                "The monitor changes the next time the game starts.",
            );

            let monitor = host.monitors[chosen].clone();
            let resolutions = monitor.resolutions();
            let (width, height) = (self.settings.display.width, self.settings.display.height);
            let control = rows.labeled(ui, cx, "Resolution", true);
            let keys = rows.keys();
            let name = |w: u32, h: u32| -> String {
                let desktop = if (w, h) == (monitor.current.width, monitor.current.height) {
                    "  (desktop)"
                } else {
                    ""
                };
                format!("{w} x {h}{desktop}")
            };
            let items: Vec<String> = resolutions.iter().map(|&(w, h)| name(w, h)).collect();
            let selected = resolutions.iter().position(|r| *r == (width, height));
            if let Some(i) = self.dropdown(
                ui,
                cx,
                control,
                Id::new("resolution"),
                &name(width, height),
                items,
                selected,
                keys,
            ) {
                let (w, h) = resolutions[i];
                let display = &mut self.settings.display;
                display.width = w;
                display.height = h;
                if !monitor.refresh_rates(w, h).contains(&display.refresh_rate) {
                    display.refresh_rate = 0;
                }
            }
            let now = &self.settings.display;
            host.next_start(
                ui,
                cx,
                rows,
                |r| (r.display.width, r.display.height) != (now.width, now.height),
                "The resolution changes the next time the game starts.",
            );

            let rates =
                monitor.refresh_rates(self.settings.display.width, self.settings.display.height);
            let control = rows.labeled(ui, cx, "Refresh rate", true);
            let keys = rows.keys();
            let rate = self.settings.display.refresh_rate;
            let rate_name = |hz: u32| {
                if hz == 0 {
                    "Automatic".to_string()
                } else {
                    format!("{hz} Hz")
                }
            };
            let mut items = vec![rate_name(0)];
            items.extend(rates.iter().map(|hz| rate_name(*hz)));
            let selected = if rate == 0 {
                Some(0)
            } else {
                rates.iter().position(|hz| *hz == rate).map(|i| i + 1)
            };
            if let Some(i) = self.dropdown(
                ui,
                cx,
                control,
                Id::new("refresh"),
                &rate_name(rate),
                items,
                selected,
                keys,
            ) {
                self.settings.display.refresh_rate = if i == 0 { 0 } else { rates[i - 1] };
            }
            let now = &self.settings.display;
            host.next_start(
                ui,
                cx,
                rows,
                |r| r.display.refresh_rate != now.refresh_rate,
                "The refresh rate changes the next time the game starts.",
            );
        }

        rows.space(4.0);
        rows.heading(ui, cx, "Picture");
        let ratios = AspectRatio::ALL;
        let labels: Vec<&str> = ratios.iter().map(|r| r.label()).collect();
        let current = ratios
            .iter()
            .position(|r| *r == self.settings.display.aspect_ratio);
        if let Some(i) =
            page::choice_row(ui, cx, rows, "Aspect ratio", "aspect", &labels, current, true)
        {
            self.settings.display.aspect_ratio = ratios[i];
        }

        let custom = self.settings.display.aspect_ratio == AspectRatio::Custom;
        let control = rows.labeled(ui, cx, "Custom ratio", custom);
        let keys = rows.keys();
        let half = (control.width() - 30.0 * s) * 0.5;
        let left = Rect::from_min_size(control.min, vec2(half, control.height()));
        let right = Rect::from_min_size(
            pos2(control.right() - half, control.top()),
            vec2(half, control.height()),
        );
        // For the keys: Left and Right change one of the two numbers, and Select goes to the other.
        let side_id = Id::new("aspect_side");
        let mut on_height = ui.data(|d| d.get_temp::<bool>(side_id)).unwrap_or(false);
        if custom && let Some(k) = keys {
            if k.select {
                on_height = !on_height;
                ui.data_mut(|d| d.insert_temp(side_id, on_height));
                cx.sfx(Sfx::Select);
            }
            let rect = if on_height { right } else { left };
            cx.theme.outline(ui.painter(), rect, (2.0 * s).max(1.5), color::ACCENT);
        }
        let keyed = if custom { key_step(keys) } else { 0 };
        let display = &mut self.settings.display;
        let step = widgets::stepper(
            ui,
            cx,
            left,
            Id::new("aspect_w"),
            &format!("{:.0}", display.custom_aspect_width),
            custom,
        ) + if on_height { 0 } else { keyed };
        display.custom_aspect_width = (display.custom_aspect_width + step as f32).clamp(1.0, 100.0);
        widgets::centered_text(
            ui,
            cx,
            Rect::from_min_max(
                pos2(left.right(), control.top()),
                pos2(right.left(), control.bottom()),
            ),
            ":",
            TEXT * s,
            if custom {
                color::TEXT
            } else {
                fade(color::TEXT, 0.38)
            },
        );
        let step = widgets::stepper(
            ui,
            cx,
            right,
            Id::new("aspect_h"),
            &format!("{:.0}", display.custom_aspect_height),
            custom,
        ) + if on_height { keyed } else { 0 };
        display.custom_aspect_height =
            (display.custom_aspect_height + step as f32).clamp(1.0, 100.0);
        let now = &self.settings.display;
        host.next_start(
            ui,
            cx,
            rows,
            |r| {
                // A custom ratio only counts while it is the one chosen.
                let shape = |d: &DisplaySettings| (d.aspect_ratio, (d.aspect_ratio == AspectRatio::Custom).then_some((d.custom_aspect_width, d.custom_aspect_height)));
                shape(&r.display) != shape(now)
            },
            "The aspect ratio changes the next time the game starts.",
        );

        let places = HudPlacement::ALL;
        let labels: Vec<&str> = places.iter().map(|p| p.label()).collect();
        let current = places.iter().position(|p| *p == self.settings.display.hud);
        if let Some(i) =
            page::choice_row(ui, cx, rows, "HUD placement", "hud", &labels, current, true)
        {
            self.settings.display.hud = places[i];
        }

        if wide {
            let preview = Rect::from_min_size(
                pos2(full_right - preview_width, top),
                vec2(preview_width, 330.0 * s),
            );
            self.aspect_preview(ui, cx, preview, host);
            rows.right = full_right;
            rows.y = rows.y.max(preview.bottom() + 8.0 * s);
        } else {
            rows.space(8.0);
            let preview = rows.strip(300.0);
            let preview = Rect::from_min_size(
                preview.min,
                vec2(preview.width().min(420.0 * s), preview.height()),
            );
            self.aspect_preview(ui, cx, preview, host);
        }
    }

    /// A small picture of the screen: where the game's picture lands on it and where the HUD
    /// goes inside the picture.
    fn aspect_preview(&self, ui: &Ui, cx: &Cx, rect: Rect, host: &Host) {
        let s = cx.s;
        let display = &self.settings.display;
        let painter = ui.painter();
        let title = Rect::from_min_size(rect.min, vec2(rect.width(), 34.0 * s));
        widgets::heading(ui, cx, title, "Preview");

        let screen_aspect = display.width as f32 / display.height.max(1) as f32;
        let picture_aspect = display.aspect(display.width, display.height);
        let area = Rect::from_min_max(
            pos2(rect.left(), title.bottom() + 14.0 * s),
            pos2(rect.right(), rect.bottom() - 58.0 * s),
        );

        // The screen, as large as fits.
        let screen_size = if area.width() / area.height() > screen_aspect {
            vec2(area.height() * screen_aspect, area.height())
        } else {
            vec2(area.width(), area.width() / screen_aspect)
        };
        let screen = Rect::from_center_size(area.center(), screen_size);
        cx.theme.fill(painter, screen.expand(2.0 * s), color::CHOSEN);
        cx.theme.fill(painter, screen, Color32::BLACK);

        // The picture inside the screen, showing a world's sky: bars appear when the shapes
        // differ.
        let picture_size = if picture_aspect >= screen_aspect {
            vec2(screen.width(), screen.width() / picture_aspect)
        } else {
            vec2(screen.height() * picture_aspect, screen.height())
        };
        let picture = Rect::from_center_size(screen.center(), picture_size).shrink(1.5 * s);
        if !cx
            .theme
            .paint_world_thumb(painter, picture, host.world, Color32::WHITE)
        {
            cx.theme
                .fill(painter, picture, Color32::from_rgb(52, 62, 96));
        }

        // The 16:9 area the game was made for, centred in the picture.
        let safe_width = (picture.height() * NATIVE_ASPECT).min(picture.width());
        let safe = Rect::from_center_size(picture.center(), vec2(safe_width, picture.height()));
        if picture_aspect > NATIVE_ASPECT + 0.01 {
            cx.theme
                .outline(painter, safe, (1.5 * s).max(1.0), fade(color::ACCENT, 0.8));
            cx.theme.text(
                painter,
                Face::Body,
                safe.center_top() + vec2(0.0, 4.0 * s),
                Align2::CENTER_TOP,
                "16:9",
                12.0 * s,
                color::ACCENT,
            );
        }

        // Where the HUD goes: the game's own star counter picture in each corner.
        let hud = if display.hud == HudPlacement::Centered16x9 {
            safe
        } else {
            picture
        };
        let mark = (hud.height() * 0.16).min(28.0 * s);
        let pad = hud.height() * 0.05;
        for corner in [
            hud.left_top() + vec2(pad, pad),
            hud.right_top() + vec2(-pad - mark, pad),
            hud.left_bottom() + vec2(pad, -pad - mark),
            hud.right_bottom() + vec2(-pad - mark, -pad - mark),
        ] {
            let rect = Rect::from_min_size(corner, vec2(mark, mark));
            if cx
                .theme
                .pic(painter, Pic::PowerStar, rect, Color32::WHITE, false)
                .is_none()
            {
                cx.theme.pic(painter, Pic::Sparkle, rect, color::ACCENT, false);
            }
        }

        let shape = if (picture_aspect - screen_aspect).abs() < 0.01 {
            "fills the screen".to_string()
        } else if picture_aspect > screen_aspect {
            "with bars above and below".to_string()
        } else {
            "with bars at the sides".to_string()
        };
        let lines = [
            format!(
                "{} x {} screen, {:.2}:1 picture {shape}",
                display.width, display.height, picture_aspect
            ),
            match display.hud {
                HudPlacement::Centered16x9 => "HUD stays inside the centre 16:9 area".to_string(),
                HudPlacement::Edges => "HUD is anchored to the picture's edges".to_string(),
            },
        ];
        for (i, line) in lines.iter().enumerate() {
            let strip = Rect::from_min_size(
                pos2(rect.left(), rect.bottom() - 48.0 * s + i as f32 * 22.0 * s),
                vec2(rect.width(), 20.0 * s),
            );
            widgets::left_text(ui, cx, strip, line, SMALL * s, color::DIM);
        }
    }

    // -----------------------------------------------------------------------------------------
    // Graphics
    // -----------------------------------------------------------------------------------------

    pub fn graphics(&mut self, ui: &Ui, cx: &Cx, rows: &mut Rows, host: &Host) {
        let s = cx.s;
        let (width, height) = (self.settings.display.width, self.settings.display.height);
        let graphics = &mut self.settings.graphics;

        rows.heading(ui, cx, "Frame rate");
        let caps = FramerateCap::ALL;
        let labels: Vec<&str> = caps.iter().map(|c| c.label()).collect();
        let current = caps.iter().position(|c| *c == graphics.framerate_cap);
        if let Some(i) =
            page::choice_row(ui, cx, rows, "Frame rate cap", "fps_cap", &labels, current, true)
        {
            graphics.framerate_cap = caps[i];
        }

        let custom = graphics.framerate_cap == FramerateCap::Custom;
        let control = rows.labeled(ui, cx, "Custom cap", custom);
        let keys = rows.keys();
        let field = Rect::from_min_size(
            control.min,
            vec2(control.width().min(260.0 * s), control.height()),
        );
        let step = widgets::stepper(
            ui,
            cx,
            field,
            Id::new("fps_custom"),
            &format!("{} fps", graphics.framerate_custom),
            custom,
        ) + if custom { key_step(keys) } else { 0 };
        graphics.framerate_custom =
            (graphics.framerate_custom as i32 + step * 5).clamp(20, 1000) as u32;

        page::switch_row(ui, cx, rows, "VSync", "vsync", &mut graphics.vsync);
        page::switch_row(
            ui,
            cx,
            rows,
            "Frame interpolation",
            "interpolation",
            &mut graphics.frame_interpolation,
        );
        rows.note(
            ui,
            cx,
            "The game ticks 60 times a second; interpolation draws the frames in between.",
            color::FAINT,
        );

        let overlays = PerformanceOverlay::ALL;
        let labels: Vec<&str> = overlays.iter().map(|o| o.label()).collect();
        let current = overlays.iter().position(|o| *o == graphics.performance_overlay);
        if let Some(i) = page::choice_row(
            ui,
            cx,
            rows,
            "FPS counter",
            "performance_overlay",
            &labels,
            current,
            true,
        ) {
            graphics.performance_overlay = overlays[i];
        }
        rows.note(
            ui,
            cx,
            "Dev adds frame times, 1% lows, a graph, and CPU, GPU and memory use. F3 switches in game.",
            color::FAINT,
        );

        rows.space(8.0);
        rows.heading(ui, cx, "Quality");
        page::slider_row(
            ui,
            cx,
            rows,
            "Internal resolution",
            "internal_scale",
            &mut graphics.internal_scale,
            (0.5, sb4_settings::MAX_INTERNAL_SCALE, 0.25, 0.25),
            |v| {
                format!(
                    "{v:.2}x  ({} x {})",
                    (width as f32 * v).min(LARGEST_PICTURE).round() as u32,
                    (height as f32 * v).min(LARGEST_PICTURE).round() as u32
                )
            },
            true,
        );

        let level_names = |levels: &[u8]| -> Vec<String> {
            levels
                .iter()
                .map(|l| {
                    if *l <= 1 {
                        "Off".to_string()
                    } else {
                        format!("{l}x")
                    }
                })
                .collect()
        };
        let names = level_names(&MSAA_LEVELS);
        let labels: Vec<&str> = names.iter().map(String::as_str).collect();
        let current = MSAA_LEVELS.iter().position(|l| *l == graphics.msaa);
        if let Some(i) =
            page::choice_row(ui, cx, rows, "Anti-aliasing (MSAA)", "msaa", &labels, current, true)
        {
            graphics.msaa = MSAA_LEVELS[i];
        }
        let msaa = graphics.msaa;
        host.next_start(
            ui,
            cx,
            rows,
            |r| r.graphics.msaa != msaa,
            "Anti-aliasing changes the next time the game starts.",
        );

        let names = level_names(&ANISOTROPY_LEVELS);
        let labels: Vec<&str> = names.iter().map(String::as_str).collect();
        let current = ANISOTROPY_LEVELS
            .iter()
            .position(|l| *l == graphics.anisotropy);
        if let Some(i) = page::choice_row(
            ui,
            cx,
            rows,
            "Anisotropic filtering",
            "anisotropy",
            &labels,
            current,
            true,
        ) {
            graphics.anisotropy = ANISOTROPY_LEVELS[i];
        }

        let filters = TextureFilter::ALL;
        let labels: Vec<&str> = filters.iter().map(|f| f.label()).collect();
        let current = filters.iter().position(|f| *f == graphics.texture_filter);
        if let Some(i) = page::choice_row(
            ui,
            cx,
            rows,
            "Texture filtering",
            "texture_filter",
            &labels,
            current,
            true,
        ) {
            graphics.texture_filter = filters[i];
        }
        page::switch_row(ui, cx, rows, "HD textures", "hd_textures", &mut graphics.hd_textures);
        let hd_note = match (host.hd_pack, graphics.hd_textures) {
            (false, _) => "The HD texture pack is not built yet: `sb4 build` makes it.",
            (true, true) => "The game's textures, upscaled 4x per side from your own game files.",
            (true, false) => "The game's own textures, as the console shows them.",
        };
        rows.note(ui, cx, hd_note, color::FAINT);
        let hd = graphics.hd_textures;
        host.next_start(
            ui,
            cx,
            rows,
            |r| r.graphics.hd_textures != hd,
            "HD textures change the next time the game starts.",
        );
        self.texture_pack_rows(ui, cx, rows, host);
        rows.note(
            ui,
            cx,
            "The game draws with Vulkan on PC.",
            color::FAINT,
        );
    }

    /// The Graphics page's rows for the player's own texture pack and for dumping textures.
    fn texture_pack_rows(&mut self, ui: &Ui, cx: &Cx, rows: &mut Rows, host: &Host) {
        let s = cx.s;
        let graphics = &mut self.settings.graphics;
        page::switch_row(ui, cx, rows, "Texture pack", "texture_pack", &mut graphics.texture_pack);
        let folder = graphics.texture_pack_folder.as_ref().map(|f| f.display().to_string());
        let (pack_note, pack_color) = match (&folder, host.textures.pack_files) {
            (None, _) if host.textures.choose_pack.is_some() => ("No folder chosen: a pack made for the Dolphin emulator, as PNG or DDS pictures.".to_string(), color::FAINT),
            (None, _) => ("No folder chosen: the launcher's Graphics settings choose the pack's folder.".to_string(), color::FAINT),
            (Some(folder), Some(0)) => (format!("No tex1_ pictures found in {folder}"), color::WARN),
            (Some(folder), Some(count)) => (format!("{count} textures in {folder}"), color::FAINT),
            (Some(folder), None) => (folder.clone(), color::FAINT),
        };
        rows.note(ui, cx, &pack_note, pack_color);
        // The launcher's alone: the game has no folder dialog to open.
        if let Some(choose) = host.textures.choose_pack {
            let control = rows.labeled(ui, cx, "Pack folder", true);
            let pressed = rows.keys().is_some_and(|k| k.select);
            let pick = Rect::from_min_size(control.min, vec2(190.0 * s, control.height()));
            let clear = Rect::from_min_size(pos2(pick.right() + 10.0 * s, control.top()), vec2(110.0 * s, control.height()));
            if widgets::button(ui, cx, pick, Id::new("texture_pack_folder"), "Choose Folder", Kind::Normal, true) || pressed {
                choose.set(true);
            }
            if widgets::button(ui, cx, clear, Id::new("texture_pack_clear"), "Clear", Kind::Quiet, folder.is_some()) {
                graphics.texture_pack_folder = None;
            }
        }
        let (pack, folder) = (graphics.texture_pack, graphics.texture_pack_folder.clone());
        host.next_start(
            ui,
            cx,
            rows,
            |r| r.graphics.texture_pack != pack || (pack && r.graphics.texture_pack_folder != folder),
            "The texture pack changes the next time the game starts.",
        );
        page::switch_row(ui, cx, rows, "Dump textures", "dump_textures", &mut graphics.dump_textures);
        let dump_note = if graphics.dump_textures {
            format!("Each texture the game shows is written once, as a PNG, to {}", host.textures.dump_folder.display())
        } else {
            "Writes the game's textures to files, for making a texture pack.".to_string()
        };
        rows.note(ui, cx, &dump_note, color::FAINT);
        let dump = graphics.dump_textures;
        host.next_start(
            ui,
            cx,
            rows,
            |r| r.graphics.dump_textures != dump,
            "Dumping textures starts or stops the next time the game starts.",
        );
    }

    // -----------------------------------------------------------------------------------------
    // Audio
    // -----------------------------------------------------------------------------------------

    pub fn audio(&mut self, ui: &Ui, cx: &Cx, rows: &mut Rows, host: &Host) {
        let s = cx.s;
        let percent = |v: f32| format!("{:.0}%", v * 100.0);
        let volume = (0.0, 1.0, 0.01, 0.05);

        rows.heading(ui, cx, "Volume");
        let audio = &mut self.settings.audio;
        page::slider_row(
            ui,
            cx,
            rows,
            "Master volume",
            "vol_master",
            &mut audio.master_volume,
            volume,
            percent,
            true,
        );
        page::slider_row(
            ui,
            cx,
            rows,
            "Music volume",
            "vol_music",
            &mut audio.music_volume,
            volume,
            percent,
            true,
        );
        page::slider_row(
            ui,
            cx,
            rows,
            "Effects volume",
            "vol_effects",
            &mut audio.effects_volume,
            volume,
            percent,
            true,
        );
        // The launcher's alone: in the game its own sound is the test, every volume acting
        // on it at once.
        if host.running.is_none() {
            let control = rows.labeled(ui, cx, "Test effects", true);
            let pressed = rows.keys().is_some_and(|k| k.select);
            let test = Rect::from_min_size(control.min, vec2(190.0 * s, control.height()));
            let has_sounds = cx.theme.sounds.count() > 0;
            if widgets::button(
                ui,
                cx,
                test,
                Id::new("test_sfx"),
                "Play a Sound",
                Kind::Normal,
                has_sounds,
            ) || (pressed && has_sounds)
            {
                cx.sfx(Sfx::Play);
            }
        }

        rows.space(8.0);
        rows.heading(ui, cx, "Output");
        let control = rows.labeled(ui, cx, "Output device", true);
        let keys = rows.keys();
        let chosen = self.settings.audio.output_device.clone();
        let mut items = vec!["System default".to_string()];
        items.extend(host.audio_devices.iter().cloned());
        let selected = if chosen.is_empty() {
            Some(0)
        } else {
            host.audio_devices
                .iter()
                .position(|d| *d == chosen)
                .map(|i| i + 1)
        };
        let label = if chosen.is_empty() {
            items[0].clone()
        } else {
            chosen
        };
        if let Some(i) = self.dropdown(
            ui,
            cx,
            control,
            Id::new("audio_device"),
            &label,
            items,
            selected,
            keys,
        ) {
            self.settings.audio.output_device = if i == 0 {
                String::new()
            } else {
                host.audio_devices[i - 1].clone()
            };
        }
        let strip = rows.strip(22.0);
        let (open, words) = host.audio_status;
        let status = if open {
            Check::Good(words.to_string())
        } else {
            Check::Warn(words.to_string())
        };
        widgets::status_line(
            ui,
            cx,
            Rect::from_min_max(pos2(control.left(), strip.top()), strip.max),
            &status,
        );

        rows.space(8.0);
        rows.heading(ui, cx, "Launcher");
        let mut on = !self.settings.launcher.mute_music;
        page::switch_row(ui, cx, rows, "Launcher music", "launcher_music", &mut on);
        self.settings.launcher.mute_music = !on;
        rows.note(
            ui,
            cx,
            "Pick the track on the Music screen.",
            color::FAINT,
        );
    }

    // -----------------------------------------------------------------------------------------
    // Controls
    // -----------------------------------------------------------------------------------------

    pub fn controls(&mut self, ui: &Ui, cx: &Cx, rows: &mut Rows, host: &Host) {
        let s = cx.s;
        let full_right = rows.right;
        let wide = rows.width() > 820.0 * s;
        let test_width = (rows.width() * 0.3).min(320.0 * s);
        if wide {
            rows.right = full_right - test_width - 26.0 * s;
        }
        let top = rows.y;

        rows.heading(ui, cx, "Button prompts");
        let styles = PromptStyle::ALL;
        let control = rows.labeled(ui, cx, "Show buttons of", true);
        let keys = rows.keys();
        let items: Vec<String> = styles.iter().map(|p| p.label().to_string()).collect();
        let current = styles.iter().position(|p| *p == self.settings.input.prompts);
        let label = self.settings.input.prompts.label().to_string();
        if let Some(i) = self.dropdown(ui, cx, control, Id::new("prompts"), &label, items, current, keys) {
            self.settings.input.prompts = styles[i];
        }
        let note = match self.settings.input.prompts {
            PromptStyle::Auto => format!("Follows what you play on. Now: {}.", cx.theme.prompts().label()),
            PromptStyle::Wii => "The game's own Wii Remote and Nunchuk pictures.".to_string(),
            PromptStyle::Vr => "A VR headset's hand controllers: the kind in use, else Touch controllers.".to_string(),
            _ => "Always these, whatever you play on.".to_string(),
        };
        rows.note(ui, cx, &note, color::DIM);
        rows.space(8.0);

        rows.heading(ui, cx, "Vibration");
        page::switch_row(ui, cx, rows, "Vibration", "rumble", &mut self.settings.input.rumble);
        let rumble = self.settings.input.rumble;
        page::slider_row(
            ui,
            cx,
            rows,
            "Strength",
            "rumble_strength",
            &mut self.settings.input.rumble_strength,
            (0.1, 1.0, 0.05, 0.1),
            |v| format!("{:.0}%", v * 100.0),
            rumble,
        );
        rows.space(8.0);

        rows.heading(ui, cx, "Second player");
        let players = CoStar::ALL;
        let labels: Vec<&str> = players.iter().map(|p| p.label()).collect();
        let current = players.iter().position(|p| *p == self.settings.input.co_star);
        if let Some(i) = page::choice_row(ui, cx, rows, "Co-Star Luma", "co_star", &labels, current, true) {
            self.settings.input.co_star = players[i];
        }
        let note = match self.settings.input.co_star {
            CoStar::Off => "A second player points at the screen and helps Mario: holds enemies still, grabs coins, shoots Star Bits.",
            CoStar::Mouse => "The mouse points. Left click holds and grabs, right click shoots, middle click spins. Player 1 points with the right stick.",
            CoStar::Gamepad => "The second gamepad: a stick points, A or the right trigger holds and grabs, B or the left trigger shoots, X or Y spins.",
        };
        rows.note(ui, cx, note, color::DIM);
        rows.space(8.0);

        rows.heading(ui, cx, "Pointer and sticks");
        let sources = PointerSource::ALL;
        let labels: Vec<&str> = sources.iter().map(|p| p.label()).collect();
        let current = sources
            .iter()
            .position(|p| *p == self.settings.input.pointer_source);
        if let Some(i) =
            page::choice_row(ui, cx, rows, "Pointer", "pointer_source", &labels, current, true)
        {
            self.settings.input.pointer_source = sources[i];
        }
        let input = &mut self.settings.input;
        page::slider_row(
            ui,
            cx,
            rows,
            "Stick pointer speed",
            "pointer_speed",
            &mut input.pointer_sensitivity,
            (0.1, 5.0, 0.05, 0.1),
            |v| format!("{v:.2}x"),
            input.pointer_source != PointerSource::Mouse,
        );
        let percent = |v: f32| format!("{:.0}%", v * 100.0);
        page::slider_row(
            ui,
            cx,
            rows,
            "Stick deadzone",
            "stick_deadzone",
            &mut input.stick_deadzone,
            (0.0, 0.9, 0.01, 0.05),
            percent,
            true,
        );
        let right_stick = input.pointer_source != PointerSource::Mouse;
        page::slider_row(
            ui,
            cx,
            rows,
            "Pointer stick deadzone",
            "pointer_deadzone",
            &mut input.pointer_deadzone,
            (0.0, 0.9, 0.01, 0.05),
            percent,
            right_stick,
        );
        page::switch_row(ui, cx, rows, "Invert stick pointer", "invert_pointer", &mut input.invert_pointer);
        page::slider_row(
            ui,
            cx,
            rows,
            "Trigger threshold",
            "trigger_threshold",
            &mut input.trigger_threshold,
            (0.05, 0.95, 0.01, 0.05),
            percent,
            true,
        );

        if wide {
            // Live stick test, to the right of the sliders.
            let test = Rect::from_min_size(
                pos2(full_right - test_width, top),
                vec2(test_width, rows.y - top - 8.0 * s),
            );
            self.stick_test(ui, cx, test, host);
            rows.right = full_right;
        }

        rows.space(8.0);
        rows.heading(ui, cx, "Bindings");
        rows.note(ui, cx, "Each action takes two inputs on each device: either one does it.", color::DIM);
        rows.note(ui, cx, "Choose one, then press the key or button to use. Right-click one to clear it.", color::DIM);
        rows.space(4.0);

        // Column headings: the keyboard's two columns, then the gamepad's two.
        let strip = rows.strip(24.0);
        let gap = 8.0 * s;
        let label_width = strip.width() * 0.25;
        let column = (strip.width() - label_width - gap * 5.0) * 0.25;
        let column_x = |i: usize| strip.left() + label_width + gap + i as f32 * (column + gap) + if i >= 2 { gap } else { 0.0 };
        // The gamepad's inputs are named as the prompts name them: by the kind the prompt
        // setting fixes, else by the pad that is connected.
        let kind = match cx.theme.prompts() {
            sb4_settings::Prompts::Gamepad(kind) => kind,
            _ => host.pad.kind(),
        };
        let pad_heading = format!("Gamepad ({})", kind.label());
        for (x, text) in [(strip.left(), "Action"), (column_x(0), "Keyboard and mouse"), (column_x(2), pad_heading.as_str())] {
            cx.theme.text(
                ui.painter(),
                Face::Body,
                pos2(x, strip.center().y),
                Align2::LEFT_CENTER,
                text,
                SMALL * s,
                color::FAINT,
            );
        }

        let threshold = self.settings.input.trigger_threshold;
        for action in Action::ALL {
            let strip = rows.row(ui, cx, 40.0);
            rows.y -= 2.0 * s;
            let keys = rows.keys();
            if let Some(k) = keys {
                let column = (*self.bind_column as i32 + i32::from(k.right) - i32::from(k.left)).clamp(0, 3) as usize;
                if column != *self.bind_column {
                    *self.bind_column = column;
                    cx.sfx(Sfx::Hover);
                }
            }
            // What it does, and at the end the Wii control it is, as the game pictures it.
            let icon = strip.height() * 0.62;
            let drawn = cx.theme.icon(
                ui.painter(),
                Wii::of(action).glyph(),
                Rect::from_center_size(pos2(strip.left() + label_width - icon * 0.5, strip.center().y), vec2(icon, icon)),
                Color32::WHITE,
            );
            let label_room = drawn.map_or(label_width, |r| r.left() - strip.left()) - 6.0 * s;
            widgets::left_text(
                ui,
                cx,
                Rect::from_min_size(strip.min, vec2(label_room.max(10.0), strip.height())),
                action.does(),
                TEXT * s,
                color::TEXT,
            );
            let listening = match &*self.capture {
                Some(c) if c.action == action => Some((c.kind, c.slot)),
                _ => None,
            };
            let pressed = keys.is_some_and(|k| k.select);
            for (i, (device, slot)) in [
                (CaptureKind::Keyboard, Slot::Main),
                (CaptureKind::Keyboard, Slot::Alt),
                (CaptureKind::Gamepad, Slot::Main),
                (CaptureKind::Gamepad, Slot::Alt),
            ]
            .into_iter()
            .enumerate()
            {
                let rect = Rect::from_min_size(pos2(column_x(i), strip.top()), vec2(column, strip.height()));
                // With the keys on this row, the chosen column is marked by the game's arrow.
                let chosen = keys.is_some() && *self.bind_column == i;
                let (label, held) = match device {
                    CaptureKind::Keyboard => {
                        let bind = self.settings.input.keyboard.slot(action, slot);
                        (bind.map(|b| b.label()).unwrap_or_default(), bind.is_some_and(|b| host.held.contains(&b)))
                    }
                    CaptureKind::Gamepad => {
                        let bind = self.settings.input.gamepad.slot(action, slot);
                        (bind.map(|b| b.label_for(kind)).unwrap_or_default(), bind.is_some_and(|b| host.pad.is_held(b, threshold)))
                    }
                };
                let state = if listening == Some((device, slot)) {
                    BindState::Listening
                } else if held {
                    BindState::Held
                } else {
                    BindState::Idle
                };
                let id = Id::new(("bind", action, i));
                // An empty alternate is an empty field: only a main binding says "Not bound".
                let empty = if slot == Slot::Main { "Not bound" } else { "" };
                let (clicked, cleared) = widgets::bind_button(ui, cx, rect, id, &label, empty, state);
                if chosen {
                    cx.theme.pic(
                        ui.painter(),
                        Pic::Arrow,
                        Rect::from_center_size(
                            pos2(rect.right() - 10.0 * s, strip.center().y),
                            vec2(strip.height() * 0.3, strip.height() * 0.46),
                        ),
                        color::ACCENT,
                        false,
                    );
                }
                if clicked || (pressed && chosen) {
                    if pressed {
                        cx.sfx(Sfx::Select);
                    }
                    self.start_capture(device, action, slot, cx.time);
                } else if cleared {
                    match device {
                        CaptureKind::Keyboard => self.settings.input.keyboard.set_slot(action, slot, None),
                        CaptureKind::Gamepad => self.settings.input.gamepad.set_slot(action, slot, None),
                    }
                }
            }
        }

        // An action nothing does is said so, not left to be found out in the game. (The 1 and
        // 2 buttons do nothing with one player, and may stay unbound.)
        let input = &self.settings.input;
        let needed = |a: &Action| !matches!(a, Action::One | Action::Two);
        let missing = |unbound: &dyn Fn(Action) -> bool| -> Vec<&'static str> {
            Action::ALL.iter().filter(|a| needed(a) && unbound(**a)).map(|a| a.does()).collect()
        };
        for (device, names) in [
            ("keyboard and mouse", missing(&|a| input.keyboard.shown(a).is_none())),
            ("gamepad", missing(&|a| input.gamepad.shown(a).is_none())),
        ] {
            if !names.is_empty() {
                rows.note(ui, cx, &format!("Nothing on the {device} does: {}", names.join(", ")), color::WARN);
            }
        }

        rows.space(8.0);
        let strip = rows.row(ui, cx, ROW);
        let keys = rows.keys();
        if let Some(k) = keys {
            if k.left || k.right {
                *self.bind_column = if k.right { 2 } else { 0 };
            }
        }
        let pressed = keys.is_some_and(|k| k.select);
        let reset_keys =
            Rect::from_min_size(pos2(column_x(0), strip.top()), vec2(column * 2.0 + gap, strip.height()));
        if widgets::button(
            ui,
            cx,
            reset_keys,
            Id::new("reset_keys"),
            "Reset Keyboard and Mouse",
            Kind::Quiet,
            true,
        ) || (pressed && *self.bind_column < 2)
        {
            self.settings.input.keyboard = sb4_settings::Bindings::default();
        }
        let reset_pad =
            Rect::from_min_size(pos2(column_x(2), strip.top()), vec2(column * 2.0 + gap, strip.height()));
        if widgets::button(
            ui,
            cx,
            reset_pad,
            Id::new("reset_pad"),
            "Reset Gamepad",
            Kind::Quiet,
            true,
        ) || (pressed && *self.bind_column >= 2)
        {
            self.settings.input.gamepad = sb4_settings::Bindings::default();
        }

        if !wide {
            rows.space(8.0);
            let test = rows.strip(260.0);
            self.stick_test(ui, cx, test, host);
        }
    }

    /// Shows the connected gamepad's sticks moving over their deadzones.
    fn stick_test(&self, ui: &Ui, cx: &Cx, rect: Rect, host: &Host) {
        let s = cx.s;
        let painter = ui.painter();
        let title = Rect::from_min_size(rect.min, vec2(rect.width(), 34.0 * s));
        widgets::heading(ui, cx, title, "Gamepad");
        let name = host.pad.name();
        let line = Rect::from_min_size(
            pos2(rect.left(), title.bottom() + 8.0 * s),
            vec2(rect.width(), 22.0 * s),
        );
        match &name {
            Some(name) => widgets::status_line(ui, cx, line, &Check::Good(name.clone())),
            None => widgets::status_line(ui, cx, line, &Check::Note("No gamepad connected".into())),
        }

        let input = &self.settings.input;
        let area = Rect::from_min_max(pos2(rect.left(), line.bottom() + 12.0 * s), rect.max);
        let radius = (area.width() * 0.22).min(area.height() * 0.36).max(10.0);
        for (i, (label, deadzone)) in [
            ("Left stick", input.stick_deadzone),
            ("Right stick", input.pointer_deadzone),
        ]
        .into_iter()
        .enumerate()
        {
            let centre = pos2(
                area.left() + area.width() * (0.26 + 0.48 * i as f32),
                area.top() + radius + 4.0 * s,
            );
            // The stick's reach is the game's system window drawn round, its deadzone a round
            // name plate; the stick itself is the game's power star.
            let reach = Rect::from_center_size(centre, egui::Vec2::splat(radius * 2.0));
            let mut ring = cx.panel_style();
            ring.corner = radius;
            ring.shadow_offset = vec2(3.0, 3.0) * s;
            cx.theme.game_box(painter, reach, ring);
            let dead = (radius * deadzone).max(2.0 * s);
            cx.theme.game_box(
                painter,
                Rect::from_center_size(centre, egui::Vec2::splat(dead * 2.0)),
                cx.plate_style(fade(color::ACCENT, 0.3), dead),
            );
            let (x, y) = host.pad.stick(i == 0);
            let live = (x * x + y * y).sqrt() > deadzone;
            let star = Rect::from_center_size(
                centre + vec2(x, -y) * radius,
                egui::Vec2::splat(26.0 * s),
            );
            let tint = if name.is_none() {
                fade(Color32::WHITE, 0.4)
            } else if live {
                Color32::WHITE
            } else {
                Color32::from_gray(200)
            };
            if cx
                .theme
                .pic(painter, Pic::PowerStar, star, tint, false)
                .is_none()
            {
                cx.theme.pic(painter, Pic::Sparkle, star, tint, false);
            }
            cx.theme.text(
                painter,
                Face::Body,
                pos2(centre.x, centre.y + radius + 8.0 * s),
                Align2::CENTER_TOP,
                label,
                SMALL * s,
                color::DIM,
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The screen: the menu of pages, and the page that is open
// ---------------------------------------------------------------------------------------------

/// Where the keys are on the settings screen, kept by the program showing it.
pub struct Screen<'a> {
    /// The pages offered, in the menu's order.
    pub tabs: &'a [Tab],
    /// Over the game: the menu begins with Resume and ends in Quit Game, in place of Back after
    /// the pages.
    pub in_game: bool,
    /// The page that is open.
    pub tab: &'a mut Tab,
    /// The menu's cursor, over its items in order (see [`menu_place`]).
    pub cursor: &'a mut usize,
    pub focus: &'a mut Focus,
    /// The panel row the keyboard or gamepad is on, how many rows the panel had last frame,
    /// and whether the row must be scrolled into view.
    pub row: &'a mut usize,
    pub row_count: &'a mut usize,
    pub row_moved: &'a mut bool,
    /// When the settings were last written, for the "Saved" tick.
    pub saved_at: Option<f64>,
}

impl Screen<'_> {
    /// Moves the keyboard and gamepad into the panel's rows, starting at the top.
    fn enter_panel(&mut self) {
        *self.focus = Focus::Panel;
        *self.row = 0;
        *self.row_moved = true;
    }

    /// Moves the panel row by `delta`, staying within the rows the panel has.
    fn move_row(&mut self, delta: i32) {
        let last = self.row_count.saturating_sub(1) as i32;
        *self.row = (*self.row as i32 + delta).clamp(0, last) as usize;
        *self.row_moved = true;
    }

    /// Up, Down and Back while the keys are in the panel. Returns the moves left for the menu.
    fn panel_keys(&mut self, nav: NavInput) -> NavInput {
        if *self.focus != Focus::Panel {
            return nav;
        }
        if nav.up {
            self.move_row(-1);
        }
        if nav.down {
            self.move_row(1);
        }
        if nav.back {
            *self.focus = Focus::Menu;
        }
        NavInput::default()
    }
}

/// What the VR page needs beside the settings (see [`VrPage`]).
pub struct VrHost<'a> {
    /// Puts the screen in front of where the player is looking; returns what to tell them.
    pub recenter: &'a mut dyn FnMut() -> &'static str,
    /// A line under VR mode saying when a change to it takes effect, if not at once.
    pub mode_note: Option<&'a str>,
}

/// Where `tab` is in the menu of `tabs`: over the game, Resume comes before the pages.
pub fn menu_place(tabs: &[Tab], tab: Tab, in_game: bool) -> Option<usize> {
    tabs.iter().position(|t| *t == tab).map(|at| at + usize::from(in_game))
}

/// The settings screen's menu, among egui's things.
pub fn menu_id() -> Id {
    Id::new("settings_menu")
}

/// How the player leaves the settings screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    /// Back (over the game, Resume) was chosen, or B pressed on the menu.
    Back,
    /// Quit Game was chosen.
    Quit,
}

/// The settings screen: the menu of `screen.tabs` and then Back (over the game, Resume, the
/// pages and Quit Game) in the layout's menu column, and the open page in its window. `nav` is this frame's moves (none
/// while a list, a prompt or a question has the keys). Returns how the player left the screen,
/// when they did.
#[allow(clippy::too_many_arguments)]
pub fn settings_screen(
    ui: &mut Ui,
    cx: &Cx,
    l: &Layout,
    nav: NavInput,
    mut screen: Screen,
    mut pages: Pages,
    host: &Host,
    vr: VrHost,
) -> Option<Leave> {
    let tabs = screen.tabs;
    // The first page's place in the menu.
    let first = usize::from(screen.in_game);
    let mut items: Vec<MenuItem> = Vec::with_capacity(tabs.len() + 2);
    if screen.in_game {
        items.push(MenuItem::new("Resume").back());
    }
    items.extend(tabs.iter().map(|t| MenuItem::new(t.label()).current(*t == *screen.tab)));
    items.push(if screen.in_game { MenuItem::new("Quit Game") } else { MenuItem::new("Back").back() });
    let page_at = |item: usize| item.checked_sub(first).and_then(|at| tabs.get(at)).copied();

    let in_panel = *screen.focus == Focus::Panel;
    let nav_menu = screen.panel_keys(nav);
    if !in_panel {
        if nav.back {
            cx.sfx(Sfx::Back);
            return Some(Leave::Back);
        }
        // Only Select steps into a page. If Right did too, Left would look like the way back
        // out, and in a page it changes the row the keys are on: on the Audio page the master
        // volume, down a step with each press.
    }
    // The page shown follows the menu cursor, which only the keys and clicks move: the
    // pointer passing over the menu lights items without turning pages. With the cursor on
    // an item that is no page, the last page stays up.
    let before = *screen.cursor;
    let picked = widgets::menu(
        ui,
        cx,
        menu_id(),
        l.menu.left(),
        l.menu.top(),
        l.menu.width(),
        MENU_TEXT * cx.s,
        &items,
        screen.cursor,
        nav_menu,
    );
    // The pointer moving the cursor takes the keys back to the menu.
    if *screen.cursor != before && *screen.focus == Focus::Panel {
        *screen.focus = Focus::Menu;
    }
    match picked {
        Some(i) => match page_at(i) {
            Some(tab) => {
                *screen.tab = tab;
                // Chosen with the keys: carry on into the page.
                if nav_menu.select {
                    screen.enter_panel();
                }
            }
            None => return Some(if screen.in_game && i > 0 { Leave::Quit } else { Leave::Back }),
        },
        None => {}
    }
    if let Some(tab) = page_at(*screen.cursor) {
        *screen.tab = tab;
    }

    let s = cx.s;
    let panel = l.panel;
    widgets::panel(ui, cx, panel);
    widgets::panel_title(ui, cx, panel, screen.tab.label());
    page::saved_mark(ui, cx, panel, screen.saved_at);

    let content = page::panel_content(panel, s);
    if let Some(at) = tabs.iter().position(|t| *t == *screen.tab) {
        widgets::panel_page(ui, cx, panel, &format!("{}/{}", at + 1, tabs.len()));
    }
    let tab = *screen.tab;
    // The press that brought the keys into the page stays with the menu: only presses made
    // once the page already had them reach its rows.
    let keys = if in_panel && *screen.focus == Focus::Panel {
        nav
    } else {
        NavInput::default()
    };
    let focus = (*screen.focus == Focus::Panel).then_some(*screen.row);
    let scroll_to = std::mem::take(screen.row_moved);
    let count = page::scrolled_rows(ui, cx, content, ("settings_page", tab), keys, focus, scroll_to, |ui, rows| {
        match tab {
            Tab::Display => pages.display(ui, cx, rows, host),
            Tab::Graphics => pages.graphics(ui, cx, rows, host),
            Tab::Audio => pages.audio(ui, cx, rows, host),
            Tab::Controls => pages.controls(ui, cx, rows, host),
            Tab::Vr => page::vr_page(
                ui,
                cx,
                rows,
                VrPage {
                    vr: &mut pages.settings.vr,
                    popup: pages.popup,
                    picked: pages.picked,
                    toast: pages.toast,
                    recenter: vr.recenter,
                    mode_note: vr.mode_note,
                },
            ),
        }
        if page::reset_row(ui, cx, rows) {
            pages.reset(tab, host);
        }
    });
    if let Some(count) = count {
        *screen.row_count = count;
    }
    if *screen.row_count > 0 && *screen.row >= *screen.row_count {
        *screen.row = *screen.row_count - 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_keeps_menu_left_of_panel_at_every_size() {
        for (w, h) in [(960.0, 562.0), (1280.0, 762.0), (3440.0, 1402.0)] {
            let area = Rect::from_min_size(pos2(0.0, 38.0), vec2(w, h));
            let s = (h / 720.0).min(w / 1180.0).clamp(0.7, 2.5);
            let l = layout(area, s, Some(1.9));
            assert!(l.menu.right() < l.panel.left(), "{w}x{h}");
            assert!(l.logo.bottom() < l.menu.top(), "{w}x{h}");
            assert!(l.panel.bottom() < l.footer.top(), "{w}x{h}");
            assert!(area.contains_rect(l.panel) && area.contains_rect(l.footer));
            // Resume, the five pages and Quit Game fit above the footer.
            assert!(l.menu.top() + 7.0 * MENU_TEXT * s * 1.55 < l.footer.top(), "{w}x{h}");
        }
    }

    #[test]
    fn an_older_files_monitor_is_known_by_its_id_once_it_is_seen() {
        let monitor = |device: &str, id: &str| {
            let current = crate::monitors::Mode { width: 1920, height: 1080, refresh: 60 };
            Monitor { device: device.into(), id: id.into(), label: id.into(), primary: id == "wide", current, modes: vec![current] }
        };
        let both = [monitor("D2", "wide"), monitor("D1", "upright")];
        let older = |place, name: &str| DisplaySettings { monitor: place, monitor_name: name.into(), ..Default::default() };
        let adopted = |mut display: DisplaySettings, monitors: &[Monitor]| {
            adopt_monitor(&mut display, monitors);
            (display.monitor_id, display.monitor_name)
        };
        // The primary one was chosen, by a name that is another's now.
        assert_eq!(adopted(older(0, "D1"), &both), ("wide".into(), "D2".into()));
        assert_eq!(adopted(older(1, "D1"), &both), ("upright".into(), "D1".into()));
        // The second one, which is not connected today: kept as it is for when it is back.
        assert_eq!(adopted(older(1, "D1"), &both[..1]), (String::new(), "D1".into()));
        // One already known is left alone.
        let known = DisplaySettings { monitor_id: "upright".into(), ..older(0, "old") };
        assert_eq!(adopted(known, &both), ("upright".into(), "old".into()));
    }

    #[test]
    fn pages_have_command_line_names() {
        for tab in Tab::ALL {
            assert!(!tab.label().is_empty());
        }
        assert_eq!(Tab::from_name("Display"), Some(Tab::Display));
        assert_eq!(Tab::from_name("input"), Some(Tab::Controls));
        assert_eq!(Tab::from_name("nope"), None);
    }

    struct Presses(Option<GamepadBind>);

    impl PadPresses for Presses {
        fn clear_pressed(&mut self) {
            self.0 = None;
        }

        fn take_pressed(&mut self) -> Option<GamepadBind> {
            self.0.take()
        }
    }

    fn prompt(kind: CaptureKind, action: Action, started: f64) -> Option<Capture> {
        prompt_for(kind, action, Slot::Main, started)
    }

    fn prompt_for(kind: CaptureKind, action: Action, slot: Slot, started: f64) -> Option<Capture> {
        Some(Capture { kind, action, slot, started, armed: false, fresh: true })
    }

    #[test]
    fn a_keyboard_prompt_waits_for_release_and_says_what_it_took_from() {
        use sb4_settings::{Key, MouseButton};
        let mut input = InputSettings::default();
        let mut toast = None;
        let mut pads = Presses(None);
        let click = InputBind::Mouse(MouseButton::Left);
        let space = InputBind::Key(Key::Space);
        assert_eq!(input.keyboard.get(Action::A), Some(space));
        let mut capture = prompt(CaptureKind::Keyboard, Action::Shake, 1.0);
        // The click that opened it is still held.
        update_capture(&mut capture, &mut input, &mut toast, 1.0, &[click], &mut pads);
        assert!(capture.as_ref().is_some_and(|c| !c.armed));
        update_capture(&mut capture, &mut input, &mut toast, 1.1, &[], &mut pads);
        assert!(capture.as_ref().is_some_and(|c| c.armed));
        update_capture(&mut capture, &mut input, &mut toast, 1.2, &[space], &mut pads);
        assert!(capture.is_none());
        assert_eq!(input.keyboard.get(Action::Shake), Some(space));
        assert_eq!(input.keyboard.get(Action::A), None);
        // Jump still has Enter, its alternate, and the message says so.
        assert_eq!(input.keyboard.shown(Action::A), Some(InputBind::Key(Key::Enter)));
        assert!(toast.as_ref().is_some_and(|t| t.0.contains("Jump") && t.0.contains("keeps")), "{toast:?}");
        // Its last input taken too, it is unbound, and the message says that.
        let mut capture = prompt_for(CaptureKind::Keyboard, Action::Shake, Slot::Alt, 2.0);
        update_capture(&mut capture, &mut input, &mut toast, 2.0, &[], &mut pads);
        update_capture(&mut capture, &mut input, &mut toast, 2.1, &[InputBind::Key(Key::Enter)], &mut pads);
        assert!(capture.is_none());
        assert_eq!(input.keyboard.both(Action::Shake), [Some(space), Some(InputBind::Key(Key::Enter))]);
        assert_eq!(input.keyboard.both(Action::A), [None, None]);
        assert!(toast.as_ref().is_some_and(|t| t.0.contains("Jump is now unbound")), "{toast:?}");
        // The port's own keys are not taken: the prompt stays open and says why.
        toast = None;
        let mut capture = prompt(CaptureKind::Keyboard, Action::C, 2.5);
        update_capture(&mut capture, &mut input, &mut toast, 2.5, &[], &mut pads);
        update_capture(&mut capture, &mut input, &mut toast, 2.6, &[InputBind::Key(Key::F2)], &mut pads);
        assert!(capture.is_some() && toast.as_ref().is_some_and(|t| t.0.contains("F2")), "{toast:?}");
        assert_eq!(input.keyboard.get(Action::C), InputSettings::default().keyboard.get(Action::C));
        // An action's own other input moved to this slot takes nothing from anyone.
        toast = None;
        let mut capture = prompt_for(CaptureKind::Keyboard, Action::Shake, Slot::Alt, 3.0);
        update_capture(&mut capture, &mut input, &mut toast, 3.0, &[], &mut pads);
        update_capture(&mut capture, &mut input, &mut toast, 3.1, &[space], &mut pads);
        assert_eq!(input.keyboard.both(Action::Shake), [None, Some(space)]);
        assert!(toast.is_none());
    }

    #[test]
    fn a_gamepad_prompt_ignores_what_was_pressed_before_it_and_gives_up_in_time() {
        use sb4_settings::PadButton;
        let mut input = InputSettings::default();
        let mut toast = None;
        let north = GamepadBind::Button(PadButton::North);
        let mut pads = Presses(Some(north));
        let mut capture = prompt(CaptureKind::Gamepad, Action::B, 5.0);
        let before = input.gamepad.get(Action::B);
        update_capture(&mut capture, &mut input, &mut toast, 5.0, &[], &mut pads);
        assert!(capture.is_some(), "the press made before the prompt is thrown away");
        assert_eq!(input.gamepad.get(Action::B), before);
        pads.0 = Some(north);
        update_capture(&mut capture, &mut input, &mut toast, 5.1, &[], &mut pads);
        assert!(capture.is_none());
        assert_eq!(input.gamepad.get(Action::B), Some(north));

        let mut capture = prompt(CaptureKind::Gamepad, Action::Z, 5.0);
        update_capture(&mut capture, &mut input, &mut toast, 5.0 + CAPTURE_SECONDS - 0.1, &[], &mut pads);
        assert!(capture.is_some());
        update_capture(&mut capture, &mut input, &mut toast, 5.0 + CAPTURE_SECONDS + 0.1, &[], &mut pads);
        assert!(capture.is_none());
    }

    #[test]
    fn reset_puts_one_page_back_and_keeps_vr_mode() {
        let mut settings = Settings::default();
        settings.graphics.msaa = 8;
        settings.graphics.texture_pack = true;
        settings.graphics.texture_pack_folder = Some("packs/mine".into());
        settings.graphics.dump_textures = true;
        settings.audio.master_volume = 0.2;
        settings.vr.enabled = true;
        settings.vr.screen_width = 7.0;
        let (mut popup, mut picked, mut toast, mut capture, mut column) = (None, None, None, None, 0);
        let host = Host {
            monitors: &[],
            audio_devices: &[],
            audio_status: (false, ""),
            hd_pack: false,
            textures: Textures::none(),
            world: 0,
            pad: &NoPad,
            held: &[],
            running: None,
        };
        let mut pages = Pages {
            settings: &mut settings,
            popup: &mut popup,
            picked: &mut picked,
            toast: &mut toast,
            capture: &mut capture,
            bind_column: &mut column,
        };
        pages.reset(Tab::Graphics, &host);
        pages.reset(Tab::Vr, &host);
        // The texture pack is switched off like everything else, but the folder chosen for it
        // stays: the game's own menu could not choose it again.
        assert_eq!(settings.graphics.texture_pack_folder.take(), Some("packs/mine".into()));
        assert_eq!(settings.graphics, Settings::default().graphics);
        assert_eq!(settings.audio.master_volume, 0.2, "the other pages are left alone");
        assert!(settings.vr.enabled);
        assert_eq!(settings.vr.screen_width, Settings::default().vr.screen_width);
    }
}
