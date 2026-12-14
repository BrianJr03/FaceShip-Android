//! The settings menu inside the game: the launcher's own settings screen, drawn with the
//! launcher's look (the game's fonts, logo, window frames and pictures, through `sb4_look`)
//! over the darkened game, and worked while playing with the keyboard, the mouse, a gamepad or
//! the headset's controllers. F2 opens and closes it, as does holding both sticks pressed for
//! a moment. While it is open the game hears nothing.
//!
//! In a normal game it has the launcher's Display, Graphics, Audio and Controls pages. The VR
//! page is offered only while the game is played in a headset, where the menu opens on it.
//! Its menu begins with Resume, which closes it, and ends in Quit Game, which asks before it
//! ends the game.
//!
//! This runs the screen with egui and says what changed (see [`Effect`]); the window applies
//! and saves it, and the renderer paints the screen's triangles (see [`crate::painter`]).

use crate::painter::{MenuFrame, Page};
use egui::{Color32, Id, Pos2, Rect, pos2, vec2};
use sb4_input::Nav;
use sb4_look::assets::{ThemeOverrides, load_menu};
use sb4_look::gamefiles::GameDir;
use sb4_look::monitors::Monitor;
use sb4_look::page::{self, Popup};
use sb4_look::settings::{self, Capture, Focus, Host, Leave, Pages, Tab, VrHost};
use sb4_look::ui::theme::Theme;
use sb4_look::ui::{Cx, NavInput, Sfx, Sounds, fade, interface_scale, play_sfx};
use sb4_settings::{FramerateCap, GamepadBind, InputBind, Settings};
use std::cell::Cell;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// Both stick presses held this long open or close the menu.
const CHORD_HOLD: Duration = Duration::from_millis(800);
/// A direction held moves again after this, then this often.
const REPEAT_DELAY: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(110);
/// While nothing is pressed the screen is still drawn this often: it has its animations.
const REDRAW: Duration = Duration::from_millis(8);
/// The screen's height in points: the launcher's window at its usual size, so the screen is
/// laid out as the launcher lays it out there.
pub const PAGE_HEIGHT: f32 = 720.0;
/// How much the game behind is darkened: as the launcher darkens its window behind a message.
const DIM: f32 = 0.6;
/// What stands in for the logo if the game's could not be read, as in the launcher.
const NAME: &str = "Starship";
/// A stick or trigger pushed this far from within [`AXIS_REST`] is taken as a binding: the
/// launcher's own thresholds.
const AXIS_BIND: f32 = 0.6;
const AXIS_REST: f32 = 0.25;

/// The least time between two frames shown, for these settings on a monitor refreshing
/// `refresh_rate` times a second: the frame-rate cap, and with vsync no more frames than the
/// screen shows, even where the driver presents faster (a driver setting can override vsync):
/// `vsync_margin` times the refresh rate, a little over it, so that where vsync holds, it sets
/// the pace. `None`: as fast as frames can be drawn.
pub fn frame_interval(cap: FramerateCap, custom: u32, vsync: bool, refresh_rate: Option<u32>, vsync_margin: f64) -> Option<Duration> {
    let limit = match cap {
        FramerateCap::Uncapped => None,
        FramerateCap::Monitor => refresh_rate.map(|hz| hz as f64),
        FramerateCap::Custom => Some(f64::from(custom.max(1))),
    };
    let limit = match (vsync, refresh_rate) {
        (true, Some(hz)) => {
            let screen = f64::from(hz) * vsync_margin;
            Some(limit.map_or(screen, |cap| cap.min(screen)))
        }
        _ => limit,
    };
    limit.map(|fps| Duration::from_secs_f64(1.0 / fps))
}

/// How long a scripted press (`SB4_MENU_KEYS`) is held.
const SCRIPT_PRESS: Duration = Duration::from_millis(60);

/// Development aid, `SB4_MENU_KEYS=<seconds>:<press>,...`: presses for the settings menu
/// (`up down left right accept back`), each made once the menu has been open so many seconds,
/// in the order given, for frame dumps of it being worked.
#[derive(Default)]
pub struct Script {
    presses: Vec<(Duration, Nav)>,
    /// The next press to make, and the one held now with when it went down.
    next: usize,
    held: Option<(Nav, Instant)>,
}

impl Script {
    /// What cannot be read of `text` is left out, with a word in the log.
    pub fn new(text: &str) -> Script {
        Script { presses: menu_script(text), ..Script::default() }
    }

    /// What the script holds at `now`, the menu having been open for `since`: each press is
    /// read as held at least once and as let go at least once, however seldom this is asked
    /// (a frame being dumped holds the window up).
    pub fn nav(&mut self, since: Duration, now: Instant) -> Nav {
        if let Some((nav, from)) = self.held {
            if now.duration_since(from) < SCRIPT_PRESS {
                return nav;
            }
            self.held = None;
            return Nav::default();
        }
        match self.presses.get(self.next) {
            Some(&(at, nav)) if since >= at => {
                self.next += 1;
                self.held = Some((nav, now));
                nav
            }
            _ => Nav::default(),
        }
    }
}

/// The presses `text` asks for, as [`Script`] takes them.
fn menu_script(text: &str) -> Vec<(Duration, Nav)> {
    let mut script = Vec::new();
    for entry in text.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        let parsed = entry.split_once(':').and_then(|(at, press)| {
            let at = at.trim().parse::<f64>().ok().filter(|t| t.is_finite() && (0.0..=86_400.0).contains(t))?;
            let nav = match press.trim().to_ascii_lowercase().as_str() {
                "up" => Nav { up: true, ..Nav::default() },
                "down" => Nav { down: true, ..Nav::default() },
                "left" => Nav { left: true, ..Nav::default() },
                "right" => Nav { right: true, ..Nav::default() },
                "accept" | "a" => Nav { accept: true, ..Nav::default() },
                "back" | "b" => Nav { back: true, ..Nav::default() },
                _ => return None,
            };
            Some((Duration::from_secs_f64(at), nav))
        });
        match parsed {
            Some(press) => script.push(press),
            None => eprintln!("[menu] SB4_MENU_KEYS: `{entry}` is not <seconds>:<up|down|left|right|accept|back>"),
        }
    }
    script
}

/// What the menu asks of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// The settings were changed from `before` to `after`: apply what can be applied now, and
    /// save the change.
    Changed { before: Box<Settings>, after: Box<Settings> },
    /// Put the screen in front of where the player is looking.
    Recenter,
    /// End the game: the player chose Quit Game, and said yes.
    Quit,
}

/// Where the menu's look is read from: the game's `files` folder, the finished HD pack (whose
/// sharper copies are shown when there is one), and the launcher's look overrides.
pub struct LookFiles {
    pub files: PathBuf,
    pub hd_pack: Option<PathBuf>,
    pub overrides: ThemeOverrides,
}

/// What the menu is of: the game as it is running.
pub struct Running {
    /// The settings the game started with. An option that only changes at the next start says
    /// so while it differs from these.
    pub settings: Settings,
    /// The VR page is offered, and the menu opens on it: the game is played in a headset.
    pub vr_page: bool,
    /// The game is running in a headset now (VR mode turns on and off at the next start).
    pub in_headset: bool,
    /// The HD texture pack has been built.
    pub hd_pack: bool,
    /// How many textures the player's own texture pack has pictures for, when the game started
    /// with it.
    pub texture_pack_files: Option<usize>,
    /// The folder dumped textures are written to.
    pub texture_dump: PathBuf,
}

/// The screen's shape: the picture's width for its height, and the most pixels a point covers
/// where the screen is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub aspect: f32,
    pub pixels_per_point: f32,
}

impl Shape {
    /// The screen's size, in points.
    pub fn size(&self) -> [f32; 2] {
        [PAGE_HEIGHT * self.aspect.max(0.5), PAGE_HEIGHT]
    }
}

/// What the menu is told of the world outside it each time it is worked.
pub struct World<'a> {
    /// The settings in effect, which it opens on.
    pub current: &'a Settings,
    pub shape: Shape,
    /// Keys and mouse buttons held now, and the gamepad, for the Controls page.
    pub held: &'a [InputBind],
    pub pad: Option<sb4_input::Pad>,
    /// The sound output devices by name, and the output's state: open or not, in words.
    pub audio_devices: &'a [String],
    pub audio_status: (bool, &'a str),
    /// Where the screen's interface sounds go.
    pub sounds: &'a dyn Sounds,
}

/// The mouse, from the window, in the screen's points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pointer {
    Moved([f32; 2]),
    Button { at: [f32; 2], button: egui::PointerButton, down: bool },
    /// Lines turned on the wheel, down positive.
    Wheel(f32),
    Gone,
    /// The window lost the mouse (another window came to the front): every button is let go.
    Lost,
}

/// What [`SettingsMenu::update`] did.
#[derive(Default)]
pub struct Update {
    pub effects: Vec<Effect>,
    /// What the renderer should show now, when it changed.
    pub frame: Option<MenuFrame>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// The look, and the monitors the Display page lists: both read once, on a thread of their own.
struct Read {
    theme: Theme,
    monitors: Vec<Monitor>,
}

enum Look {
    Loading(Receiver<Option<Read>>),
    Ready(Box<Theme>),
    Failed,
}

/// The screen's own state, as the launcher keeps it for its settings screen.
struct ScreenState {
    tab: Tab,
    /// The menu's cursor: 0 is Resume, then the pages, and last Quit Game.
    cursor: usize,
    focus: Focus,
    /// The row the keys are on, how many rows there are, and whether the row just moved (to
    /// bring it into view).
    row: usize,
    row_count: usize,
    row_moved: bool,
    popup: Option<Popup>,
    picked: Option<(Id, usize)>,
    toast: Option<(String, f64)>,
    capture: Option<Capture>,
    /// "Quit the game?" is asked, and the button the keys are on: 0 quits, 1 does not.
    quit: Option<usize>,
    bind_column: usize,
    saved_at: Option<f64>,
    last_hovered: Option<Id>,
}

impl Default for ScreenState {
    fn default() -> Self {
        ScreenState {
            tab: Tab::Display,
            cursor: 0,
            focus: Focus::Menu,
            row: 0,
            row_count: 0,
            row_moved: false,
            popup: None,
            picked: None,
            toast: None,
            capture: None,
            quit: None,
            bind_column: 0,
            saved_at: None,
            last_hovered: None,
        }
    }
}

/// The gamepad as the Controls page shows it.
struct PadView(Option<sb4_input::Pad>);

impl settings::Pad for PadView {
    fn name(&self) -> Option<String> {
        // The pad in use, by the name it gives; XInput's give none, and are numbered.
        self.0.map(|_| sb4_input::pad_name().unwrap_or_else(|| "Gamepad connected".to_string()))
    }

    fn kind(&self) -> sb4_settings::PadKind {
        sb4_input::pad_kind()
    }

    fn stick(&self, left: bool) -> (f32, f32) {
        self.0.map_or((0.0, 0.0), |pad| {
            let [x, y] = pad.stick(left);
            (x, y)
        })
    }

    fn is_held(&self, bind: GamepadBind, threshold: f32) -> bool {
        self.0.is_some_and(|pad| pad.is_held(bind, threshold.max(0.05)))
    }
}

/// What was last pressed on the gamepad, for the prompt that takes a binding.
#[derive(Default)]
struct Presses {
    pressed: Option<GamepadBind>,
    before: sb4_input::Pad,
    /// Sticks and triggers that have been at rest since a binding last came from them.
    rested: [bool; 6],
}

impl Presses {
    fn watch(&mut self, pad: Option<sb4_input::Pad>) {
        let pad = pad.unwrap_or_default();
        if let Some(bind) = pad.newly_pressed(&self.before, &mut self.rested, AXIS_REST, AXIS_BIND) {
            self.pressed = Some(bind);
        }
        self.before = pad;
    }
}

impl settings::PadPresses for Presses {
    fn clear_pressed(&mut self) {
        self.pressed = None;
    }

    fn take_pressed(&mut self) -> Option<GamepadBind> {
        self.pressed.take()
    }
}

pub struct SettingsMenu {
    open: bool,
    /// It was open when last looked at: its popping up has been heard (see
    /// [`SettingsMenu::update`]).
    heard_open: bool,
    /// Asked to open before its look was read: opens as soon as it is.
    pending_open: bool,
    /// Where the mouse is over the screen, kept while it is closed too.
    pointer_at: Option<[f32; 2]>,
    /// The settings being worked on: in effect as soon as changed (where they can be).
    settings: Settings,
    running: Running,
    monitors: Vec<Monitor>,
    last: Nav,
    /// The direction held, and when it next moves again.
    repeat: Option<(Dir, Instant)>,
    /// Since when both sticks have been held, and whether that hold has opened or closed the
    /// menu already.
    chord: Option<(Instant, bool)>,
    ctx: egui::Context,
    look: Look,
    start: Instant,
    max_texture_side: usize,
    screen: ScreenState,
    presses: Presses,
    /// Presses since the screen was last drawn, and the mouse's events.
    keys: NavInput,
    events: Vec<egui::Event>,
    drawn: Option<Instant>,
    /// The last try to write the settings file failed (see [`SettingsMenu::set_unsaved`]).
    unsaved: bool,
    /// Pictures egui made or let go of, not yet handed to the renderer.
    textures: egui::TexturesDelta,
    /// The renderer is showing the screen.
    showing: bool,
}

impl SettingsMenu {
    /// `look` is where the menu's look is read from (on a thread of its own, starting now);
    /// without it the menu cannot be drawn. `max_texture_side` is the GPU's biggest picture.
    pub fn new(running: Running, look: Option<LookFiles>, max_texture_side: usize) -> SettingsMenu {
        let ctx = egui::Context::default();
        let mut menu = SettingsMenu {
            open: false,
            heard_open: false,
            pending_open: false,
            pointer_at: None,
            settings: running.settings.clone(),
            running,
            monitors: Vec::new(),
            last: Nav::default(),
            repeat: None,
            chord: None,
            ctx: ctx.clone(),
            look: Look::Failed,
            start: Instant::now(),
            max_texture_side,
            screen: ScreenState::default(),
            presses: Presses { rested: [true; 6], ..Presses::default() },
            keys: NavInput::default(),
            events: Vec::new(),
            drawn: None,
            unsaved: false,
            textures: egui::TexturesDelta::default(),
            showing: false,
        };
        // A first frame tells egui how big a picture may be, which the look checks its pictures
        // against.
        menu.run(Shape { aspect: 16.0 / 9.0, pixels_per_point: 1.0 }, |_| {});
        if let Some(look) = look {
            sb4_look::ui::theme::show_hd(look.hd_pack.is_some());
            let (tx, rx) = channel();
            let spawned = std::thread::Builder::new().name("settings-menu-look".into()).spawn(move || {
                let theme = read_look(&ctx, &look);
                let _ = tx.send(theme.map(|theme| Read { theme, monitors: sb4_look::monitors::enumerate() }));
            });
            menu.look = match spawned {
                Ok(_) => Look::Loading(rx),
                Err(e) => {
                    eprintln!("[menu] the settings menu cannot be drawn: could not start reading its look: {e}");
                    Look::Failed
                }
            };
        }
        menu
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Asked to open, and opening once its look is read.
    pub fn is_pending(&self) -> bool {
        self.pending_open
    }

    /// The pages it has: the launcher's, with the VR page only in a headset.
    pub fn tabs(&self) -> &'static [Tab] {
        const NORMAL: [Tab; 4] = [Tab::Display, Tab::Graphics, Tab::Audio, Tab::Controls];
        if self.running.vr_page { &Tab::ALL } else { &NORMAL }
    }

    /// Opens it on `current` (the settings in effect), or closes it. While its look is still
    /// being read it opens once it is (the game hears everything until then); it does not open
    /// when its look could not be read: it could not be seen, and the game would hear nothing.
    pub fn toggle(&mut self, current: &Settings) {
        if self.open {
            self.close();
        } else if self.pending_open {
            // Asked again before it could open: no longer wanted.
            self.pending_open = false;
        } else {
            match self.look {
                Look::Ready(_) => self.open_on(current),
                Look::Loading(_) => self.pending_open = true,
                Look::Failed => {
                    eprintln!("[menu] the settings menu cannot be opened: its look could not be read (see above); the launcher has the settings")
                }
            }
        }
    }

    /// The settings in effect, for a menu that has just opened by itself (see
    /// [`SettingsMenu::update`]) to work on in place of the ones it was given then.
    pub fn set_current(&mut self, current: &Settings) {
        self.settings = current.clone();
    }

    /// Development aid: the page it opens on next, whatever it would open on.
    pub fn start_on(&mut self, tab: Tab) {
        if let Some(at) = settings::menu_place(self.tabs(), tab, true) {
            self.screen.tab = tab;
            self.screen.cursor = at;
        }
    }

    fn close(&mut self) {
        self.open = false;
        self.screen.popup = None;
        self.screen.picked = None;
        self.screen.capture = None;
        self.screen.quit = None;
    }

    fn open_on(&mut self, current: &Settings) {
        self.open = true;
        sb4_look::ui::widgets::menu_opens(&self.ctx, settings::menu_id());
        self.settings = current.clone();
        let tabs = self.tabs();
        let screen = &mut self.screen;
        if self.running.vr_page {
            // In a headset: on the VR page's place (VR mode itself only changes at the next
            // start).
            screen.tab = Tab::Vr;
            screen.focus = Focus::Panel;
            screen.row = 1;
        } else {
            // On the menu of pages, at the page last open.
            if !tabs.contains(&screen.tab) {
                screen.tab = tabs[0];
            }
            screen.focus = Focus::Menu;
            screen.row = 0;
        }
        screen.cursor = settings::menu_place(tabs, screen.tab, true).unwrap_or(0);
        screen.row_moved = true;
        screen.popup = None;
        screen.picked = None;
        screen.capture = None;
        screen.quit = None;
        self.repeat = None;
        self.keys = NavInput::default();
        // egui heard nothing while it was closed: no button it saw pressed is still down.
        self.events = self.let_go();
    }

    /// Every mouse button let go, as egui events, without clicking anything: let go away from
    /// the screen (egui takes a press let go after moving away for no click), then back where
    /// the mouse is, where a slider being dragged stays.
    fn let_go(&self) -> Vec<egui::Event> {
        let away = pos2(-10_000.0, -10_000.0);
        let mut events = vec![egui::Event::PointerMoved(away)];
        events.extend(
            [egui::PointerButton::Primary, egui::PointerButton::Secondary, egui::PointerButton::Middle]
                .map(|button| egui::Event::PointerButton { pos: away, button, pressed: false, modifiers: egui::Modifiers::default() }),
        );
        events.push(match self.pointer_at {
            Some(p) => egui::Event::PointerMoved(pos2(p[0], p[1])),
            None => egui::Event::PointerGone,
        });
        events
    }

    /// The mouse (heard by the screen only while it is open).
    pub fn pointer(&mut self, pointer: Pointer) {
        match pointer {
            Pointer::Moved(p) | Pointer::Button { at: p, .. } => self.pointer_at = Some(p),
            Pointer::Gone => self.pointer_at = None,
            Pointer::Wheel(_) | Pointer::Lost => {}
        }
        if !self.open {
            return;
        }
        let at = |p: [f32; 2]| pos2(p[0], p[1]);
        match pointer {
            Pointer::Moved(p) => self.events.push(egui::Event::PointerMoved(at(p))),
            Pointer::Button { at: p, button, down } => {
                self.events.push(egui::Event::PointerButton { pos: at(p), button, pressed: down, modifiers: egui::Modifiers::default() })
            }
            Pointer::Wheel(lines) => self.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: vec2(0.0, -lines),
                modifiers: egui::Modifiers::default(),
            }),
            Pointer::Gone => self.events.push(egui::Event::PointerGone),
            Pointer::Lost => {
                let released = self.let_go();
                self.events.extend(released);
            }
        }
    }

    /// Takes what is held now and what the world outside is like (`world.current` being the
    /// settings in effect, for opening on), draws the screen when it is due, and returns what
    /// the presses asked for and what to show.
    pub fn update(&mut self, nav: Nav, now: Instant, world: &World) -> Update {
        let mut update = Update::default();
        self.poll_look(world.shape);
        if self.pending_open {
            match self.look {
                Look::Ready(_) => {
                    self.pending_open = false;
                    self.open_on(world.current);
                }
                Look::Failed => self.pending_open = false,
                Look::Loading(_) => {}
            }
        }
        // Both sticks held: open or close, once per hold.
        if nav.both_sticks {
            let (since, done) = *self.chord.get_or_insert((now, false));
            if !done && now.duration_since(since) >= CHORD_HOLD {
                self.toggle(world.current);
                self.chord = Some((since, true));
            }
        } else {
            self.chord = None;
        }
        // Popped up since the last look, however it was opened (the F2 key, both sticks held
        // on a gamepad or a headset's controllers, or asked for while its look was still
        // being read): the game's own sound for its pause menu appearing.
        if self.open && !self.heard_open {
            if let Look::Ready(theme) = &self.look {
                play_sfx(theme, world.sounds, Sfx::Open, self.start.elapsed().as_secs_f64());
            }
        }
        self.heard_open = self.open;
        let last = std::mem::replace(&mut self.last, nav);
        // While a prompt waits for a key or button, what is pressed is for it, not the screen;
        // nor does a direction held for it start moving the rows afterwards.
        if self.open && self.chord.is_none() && self.screen.capture.is_none() {
            self.read_keys(nav, last, now);
        } else {
            self.repeat = None;
        }
        self.presses.watch(world.pad);
        if self.open && matches!(self.look, Look::Ready(_)) {
            let due = self.keys.any() || !self.events.is_empty() || self.drawn.is_none_or(|t| now.duration_since(t) >= REDRAW);
            if due {
                update.frame = Some(self.draw(now, world, &mut update.effects));
            }
        }
        if !self.open && (self.showing || !self.textures.is_empty()) {
            // Hidden; what egui changed of its pictures still goes to the renderer.
            self.showing = false;
            update.frame = Some(MenuFrame { page: None, textures: std::mem::take(&mut self.textures) });
        }
        update
    }

    /// Notes the presses made since the last call: each press once, a held direction again
    /// after a pause and then steadily.
    fn read_keys(&mut self, nav: Nav, last: Nav, now: Instant) {
        if nav.back && !last.back {
            self.keys.back = true;
        }
        if nav.accept && !last.accept {
            self.keys.select = true;
        }
        let held = [(nav.up, Dir::Up), (nav.down, Dir::Down), (nav.left, Dir::Left), (nav.right, Dir::Right)];
        let was = [last.up, last.down, last.left, last.right];
        for (k, &(on, dir)) in held.iter().enumerate() {
            if !on {
                if self.repeat.is_some_and(|(d, _)| d == dir) {
                    self.repeat = None;
                }
                continue;
            }
            let moved = if !was[k] {
                self.repeat = Some((dir, now + REPEAT_DELAY));
                true
            } else if let Some((d, at)) = self.repeat
                && d == dir
                && now >= at
            {
                self.repeat = Some((dir, now + REPEAT_EVERY));
                true
            } else {
                false
            };
            if moved {
                match dir {
                    Dir::Up => self.keys.up = true,
                    Dir::Down => self.keys.down = true,
                    Dir::Left => self.keys.left = true,
                    Dir::Right => self.keys.right = true,
                }
            }
        }
    }

    /// Takes the look once its thread has read it, and hands its pictures to the renderer
    /// straight away, so that the menu opens at once.
    fn poll_look(&mut self, shape: Shape) {
        let Look::Loading(rx) = &self.look else { return };
        self.look = match rx.try_recv() {
            Ok(Some(read)) => {
                self.monitors = read.monitors;
                Look::Ready(Box::new(read.theme))
            }
            Ok(None) => {
                eprintln!("[menu] the settings menu cannot be drawn: the launcher's look could not be read from the game's files");
                Look::Failed
            }
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                eprintln!("[menu] the settings menu cannot be drawn: reading its look stopped early");
                Look::Failed
            }
        };
        if matches!(self.look, Look::Ready(_)) {
            self.run(shape, |_| {});
        }
    }

    /// Runs one egui frame of `ui` at `shape`, keeping what it changed of its pictures.
    fn run(&mut self, shape: Shape, ui: impl FnMut(&egui::Context)) -> egui::FullOutput {
        let events = std::mem::take(&mut self.events);
        run_egui(&self.ctx, events, &mut self.textures, self.start.elapsed().as_secs_f64(), self.max_texture_side, shape, ui)
    }

    /// Whether what was changed could not be written to the settings file (it is tried again
    /// every second): the screen says so in place of "Saved", for as long as it is so.
    pub fn set_unsaved(&mut self, unsaved: bool) {
        self.unsaved = unsaved;
        if unsaved {
            self.screen.saved_at = None;
            let time = self.start.elapsed().as_secs_f64();
            sb4_look::page::show_toast(&mut self.screen.toast, "Couldn't save your settings. Trying again...", time);
            // Drawn at the next step, whatever is or is not pressed.
            self.drawn = None;
        }
    }

    /// Draws the screen with the presses noted since it was last drawn.
    fn draw(&mut self, now: Instant, world: &World, effects: &mut Vec<Effect>) -> MenuFrame {
        let keys = std::mem::take(&mut self.keys);
        let before = self.settings.clone();
        let time = self.start.elapsed().as_secs_f64();
        // A binding prompt takes what is pressed first; the press it took is not also a move.
        let prompted = self.screen.capture.is_some();
        settings::update_capture(&mut self.screen.capture, &mut self.settings.input, &mut self.screen.toast, time, world.held, &mut self.presses);
        let keys = if prompted { NavInput::default() } else { keys };

        let recenter = Cell::new(false);
        let tabs = self.tabs();
        let mut left = None;
        let output = {
            let SettingsMenu { ctx, events, textures, look, settings, screen, monitors, running, max_texture_side, .. } = self;
            let Look::Ready(theme) = &*look else { unreachable!("drawn only with the look read") };
            let pad = PadView(world.pad);
            let scene = Scene {
                theme,
                keys,
                time,
                tabs,
                host: Host {
                    monitors,
                    audio_devices: world.audio_devices,
                    audio_status: world.audio_status,
                    hd_pack: running.hd_pack,
                    textures: sb4_look::settings::Textures {
                        pack_files: running.texture_pack_files,
                        dump_folder: &running.texture_dump,
                        choose_pack: None,
                    },
                    world: 0,
                    pad: &pad,
                    held: world.held,
                    running: Some(&running.settings),
                },
                in_headset: running.in_headset,
                recenter: &recenter,
                sounds: world.sounds,
            };
            let events = std::mem::take(events);
            run_egui(ctx, events, textures, time, *max_texture_side, world.shape, |ctx| left = draw_screen(ctx, &scene, settings, screen))
        };
        self.drawn = Some(now);
        if self.settings != before {
            self.screen.saved_at = (!self.unsaved).then_some(time);
            effects.push(Effect::Changed { before: Box::new(before), after: Box::new(self.settings.clone()) });
        }
        if recenter.get() {
            effects.push(Effect::Recenter);
        }
        if left == Some(Leave::Quit) {
            effects.push(Effect::Quit);
        }
        // Back on the menu of pages (or Resume) closes the menu; so does quitting.
        if left.is_some() {
            self.close();
        }
        let primitives = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let textures = std::mem::take(&mut self.textures);
        self.showing = self.open;
        let page = self.open.then(|| Page { primitives: Arc::new(primitives), size: world.shape.size() });
        MenuFrame { page, textures }
    }
}

/// Runs one egui frame of `ui` at `shape` with `events`, at `time` seconds, adding what it
/// changed of its pictures to `textures`.
fn run_egui(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    textures: &mut egui::TexturesDelta,
    time: f64,
    max_texture_side: usize,
    shape: Shape,
    ui: impl FnMut(&egui::Context),
) -> egui::FullOutput {
    let size = shape.size();
    let mut input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))),
        max_texture_side: Some(max_texture_side),
        time: Some(time),
        focused: true,
        events,
        ..Default::default()
    };
    input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(shape.pixels_per_point.max(0.25));
    let mut output = ctx.run(input, ui);
    textures.append(std::mem::take(&mut output.textures_delta));
    output
}

/// Reads the launcher's look from the game's files (with the HD pack's copies, for this thread
/// only) and makes it ready to draw with in `ctx`.
fn read_look(ctx: &egui::Context, look: &LookFiles) -> Option<Theme> {
    let game = GameDir { files: look.files.clone(), sys: look.files.parent().map(|p| p.join("sys")) };
    let assets = sb4_formats::hd::with_pack(look.hd_pack.as_deref(), || load_menu(&game, &look.overrides));
    Theme::from_assets(ctx, assets)
}

/// What one frame of the screen is drawn from, beside the settings and the screen's own state.
struct Scene<'a> {
    theme: &'a Theme,
    keys: NavInput,
    time: f64,
    tabs: &'a [Tab],
    host: Host<'a>,
    in_headset: bool,
    recenter: &'a Cell<bool>,
    sounds: &'a dyn Sounds,
}

/// One frame of the menu: the launcher's settings screen over the darkened game, laid out as
/// in the launcher's window (below where its title strip is), with the button hints at the
/// foot. Returns how the player left it, when they did: to quit only once they said yes.
fn draw_screen(ctx: &egui::Context, scene: &Scene, settings: &mut Settings, screen: &mut ScreenState) -> Option<Leave> {
    let Scene { theme, time, tabs, host, in_headset, recenter, sounds, .. } = scene;
    let rect = ctx.screen_rect();
    let s = interface_scale(rect);
    // While a prompt waits for a key or button, nothing else hears the keys; while a list is
    // open, it has them.
    let nav = if screen.capture.is_some() { NavInput::default() } else { scene.keys };
    // The hints show the buttons of what is played on, as the game's own prompts do.
    theme.show_prompts(sb4_input::prompts());
    let cx = Cx { theme, sounds: *sounds, s, time: *time, nav, last_hovered: screen.last_hovered, hovered: Cell::new(None) };
    // Asked on an earlier frame: the press that chose Quit Game does not answer it as well.
    let asked_to_quit = screen.quit.is_some();
    let screen_nav = if screen.popup.is_some() || asked_to_quit { NavInput::default() } else { nav };
    let mode_note = match (settings.vr.enabled, *in_headset) {
        (true, false) => Some("VR mode comes on the next time the game starts."),
        (false, true) => Some("VR mode goes off the next time the game starts."),
        _ => None,
    };
    let mut left = None;
    egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
        theme.fill(ui.painter(), rect, fade(Color32::from_rgb(2, 4, 18), DIM));
        settings::column_shade(ui.painter(), &cx, rect);
        let area = Rect::from_min_max(pos2(rect.left(), rect.top() + settings::TITLE_STRIP * s), rect.max);
        let l = settings::layout(area, s, theme.logo_aspect());
        settings::header(ui.painter(), &cx, &l, NAME);
        let mut asked = || {
            recenter.set(true);
            if *in_headset {
                "The screen is now in front of where you are looking."
            } else {
                "Recentering works while the game is running in VR."
            }
        };
        left = settings::settings_screen(
            ui,
            &cx,
            &l,
            screen_nav,
            settings::Screen {
                tabs,
                in_game: true,
                tab: &mut screen.tab,
                cursor: &mut screen.cursor,
                focus: &mut screen.focus,
                row: &mut screen.row,
                row_count: &mut screen.row_count,
                row_moved: &mut screen.row_moved,
                saved_at: screen.saved_at,
            },
            Pages {
                settings,
                popup: &mut screen.popup,
                picked: &mut screen.picked,
                toast: &mut screen.toast,
                capture: &mut screen.capture,
                bind_column: &mut screen.bind_column,
            },
            host,
            VrHost { recenter: &mut asked, mode_note },
        );
        page::button_hints(ui.painter(), &cx, l.footer, settings::hints(screen.focus), true);
    });
    page::draw_popup(&mut screen.popup, &mut screen.picked, ctx, &cx, rect);
    settings::draw_capture(&mut screen.capture, ctx, &cx, rect);
    if left == Some(Leave::Quit) {
        screen.quit = Some(1);
        left = None;
    } else if asked_to_quit && let Some(focus) = &mut screen.quit {
        let lines = ["What you did since the game last saved is lost.".to_string()];
        match settings::question(ctx, &cx, rect, "quit", "Quit the game?", &lines, ["Quit Game", "Keep Playing"], focus) {
            Some(true) => left = Some(Leave::Quit),
            Some(false) => screen.quit = None,
            None => {}
        }
    }
    page::draw_toast(ctx, &cx, &mut screen.toast);
    screen.last_hovered = cx.hovered.get();
    left
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb4_look::monitors::Mode;
    use sb4_look::ui::Silent;
    use sb4_settings::{Action, Key, PadButton, ScreenCurve, VR_SCREEN_WIDTH, VrSettings, VrTheme};

    const SHAPE: Shape = Shape { aspect: 16.0 / 9.0, pixels_per_point: 1.5 };

    fn world(current: &Settings) -> World<'_> {
        World { current, shape: SHAPE, held: &[], pad: None, audio_devices: &[], audio_status: (false, "No sound in this test"), sounds: &Silent }
    }

    /// One monitor, whatever this machine has.
    fn monitor() -> Monitor {
        let m = |width, height, refresh| Mode { width, height, refresh };
        Monitor {
            device: r"\\.\DISPLAY1".into(),
            id: "test".into(),
            label: "1: Test (2560x1440, primary)".into(),
            primary: true,
            current: m(2560, 1440, 144),
            modes: vec![m(1920, 1080, 60), m(2560, 1440, 60), m(2560, 1440, 144)],
        }
    }

    /// A menu with the look of the test game the launcher's tests use: of a normal game, or
    /// (`headset`) of one played in a headset.
    fn menu(headset: bool, name: &str) -> SettingsMenu {
        let root = sb4_look::assets::tests::build_test_game(&format!("render-settings-menu-{name}"));
        let look = LookFiles { files: root.join("files"), hd_pack: None, overrides: ThemeOverrides::default() };
        let running = Running { settings: Settings::default(), vr_page: headset, in_headset: headset, hd_pack: true, texture_pack_files: None, texture_dump: PathBuf::new() };
        let mut menu = SettingsMenu::new(running, Some(look), 8192);
        let waited = Instant::now();
        while matches!(menu.look, Look::Loading(_)) && waited.elapsed() < Duration::from_secs(20) {
            menu.poll_look(SHAPE);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(menu.look, Look::Ready(_)), "the test game's look is read");
        menu.monitors = vec![monitor()];
        menu
    }

    /// A press and its release, each drawn.
    fn press(menu: &mut SettingsMenu, nav: Nav, at: &mut Instant, current: &Settings) -> Update {
        let mut first = menu.update(nav, *at, &world(current));
        *at += Duration::from_millis(20);
        let second = menu.update(Nav::default(), *at, &world(current));
        *at += Duration::from_millis(20);
        first.effects.extend(second.effects);
        if second.frame.is_some() {
            first.frame = second.frame;
        }
        first
    }

    fn open(menu: &mut SettingsMenu, at: &mut Instant, current: &Settings) {
        menu.toggle(current);
        // Drawn twice: the first frame lays the rows out.
        press(menu, Nav::default(), at, current);
    }

    const NONE: Nav = Nav { up: false, down: false, left: false, right: false, accept: false, back: false, both_sticks: false };
    const UP: Nav = Nav { up: true, ..NONE };
    const DOWN: Nav = Nav { down: true, ..NONE };
    const LEFT: Nav = Nav { left: true, ..NONE };
    const RIGHT: Nav = Nav { right: true, ..NONE };
    const ACCEPT: Nav = Nav { accept: true, ..NONE };
    const BACK: Nav = Nav { back: true, ..NONE };

    fn changes(update: &Update) -> Vec<(Settings, Settings)> {
        update
            .effects
            .iter()
            .filter_map(|e| if let Effect::Changed { before, after } = e { Some(((**before).clone(), (**after).clone())) } else { None })
            .collect()
    }

    #[test]
    fn a_normal_game_has_the_launchers_pages_without_vr() {
        let mut menu = menu(false, "pages");
        assert_eq!(menu.tabs(), [Tab::Display, Tab::Graphics, Tab::Audio, Tab::Controls]);
        let current = Settings::default();
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        assert!(menu.is_open());
        assert_eq!((menu.screen.tab, menu.screen.focus, menu.screen.cursor), (Tab::Display, Focus::Menu, 1));
        // Down the menu: every page in turn, then Quit Game, and round to Resume and the first; never VR.
        let mut seen = vec![menu.screen.tab];
        for _ in 0..3 {
            press(&mut menu, DOWN, &mut at, &current);
            seen.push(menu.screen.tab);
        }
        assert_eq!(seen, [Tab::Display, Tab::Graphics, Tab::Audio, Tab::Controls]);
        press(&mut menu, DOWN, &mut at, &current);
        assert_eq!((menu.screen.cursor, menu.screen.tab), (5, Tab::Controls), "on Quit Game, the last page stays up");
        press(&mut menu, DOWN, &mut at, &current);
        assert_eq!((menu.screen.cursor, menu.screen.tab), (0, Tab::Controls), "and on Resume");
        press(&mut menu, DOWN, &mut at, &current);
        assert_eq!((menu.screen.cursor, menu.screen.tab), (1, Tab::Display));
        // The headset's menu has the VR page as well.
        assert_eq!(self::menu(true, "pages-vr").tabs(), Tab::ALL);
    }

    #[test]
    fn graphics_options_change_at_once_and_say_what_changed() {
        let mut menu = menu(false, "graphics");
        let current = Settings::default();
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        press(&mut menu, DOWN, &mut at, &current);
        // A carries on into the page, at its first row: the frame rate cap.
        press(&mut menu, ACCEPT, &mut at, &current);
        assert_eq!((menu.screen.tab, menu.screen.focus, menu.screen.row), (Tab::Graphics, Focus::Panel, 0));
        let update = press(&mut menu, RIGHT, &mut at, &current);
        let changed = changes(&update);
        assert_eq!(changed.len(), 1, "{:?}", update.effects);
        assert_eq!(changed[0].0, current);
        assert_eq!(changed[0].1.graphics.framerate_cap, FramerateCap::Monitor);
        assert!(menu.screen.saved_at.is_some(), "saved, and the window says so");
        // Two rows down: VSync, switched on with Right and off again with A.
        press(&mut menu, DOWN, &mut at, &current);
        press(&mut menu, DOWN, &mut at, &current);
        assert_eq!(menu.screen.row, 2);
        let update = press(&mut menu, RIGHT, &mut at, &current);
        assert!(changes(&update)[0].1.graphics.vsync);
        assert!(!changes(&update)[0].0.graphics.vsync, "each change says what it was before");
        press(&mut menu, ACCEPT, &mut at, &current);
        assert!(!menu.settings.graphics.vsync);
        // Everything but graphics is as it was.
        assert_eq!(Settings { graphics: current.graphics.clone(), ..menu.settings.clone() }, current);
    }

    #[test]
    fn back_leaves_the_page_then_the_menu_and_resume_closes_it() {
        let mut menu = menu(false, "back");
        let current = Settings::default();
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        press(&mut menu, RIGHT, &mut at, &current);
        assert_eq!(menu.screen.focus, Focus::Menu, "Right stays on the menu");
        press(&mut menu, ACCEPT, &mut at, &current);
        assert_eq!(menu.screen.focus, Focus::Panel, "Select moves into the page");
        press(&mut menu, BACK, &mut at, &current);
        assert!(menu.is_open());
        assert_eq!(menu.screen.focus, Focus::Menu, "B goes back to the menu of pages");
        let update = press(&mut menu, BACK, &mut at, &current);
        assert!(!menu.is_open(), "B on the menu closes it");
        assert!(update.frame.is_some_and(|f| f.page.is_none()), "the renderer is told to hide it");
        // Resume, above the first page, closes it too; it opens again on the page it was on.
        open(&mut menu, &mut at, &current);
        press(&mut menu, DOWN, &mut at, &current);
        press(&mut menu, UP, &mut at, &current);
        press(&mut menu, UP, &mut at, &current);
        assert_eq!(menu.screen.cursor, 0, "Up from the first page is Resume");
        let update = press(&mut menu, ACCEPT, &mut at, &current);
        assert!(!menu.is_open() && !update.effects.contains(&Effect::Quit));
        menu.screen.tab = Tab::Audio;
        open(&mut menu, &mut at, &current);
        assert_eq!((menu.screen.tab, menu.screen.cursor, menu.screen.focus), (Tab::Audio, 3, Focus::Menu));
    }

    /// Quit Game is last, in the window and in a headset. It asks first, on "Keep Playing", and
    /// ends the game only on a yes.
    #[test]
    fn quit_game_asks_and_then_ends_the_game() {
        for headset in [false, true] {
            let mut menu = menu(headset, if headset { "quit-vr" } else { "quit" });
            let current = Settings::default();
            let mut at = Instant::now();
            open(&mut menu, &mut at, &current);
            if headset {
                press(&mut menu, BACK, &mut at, &current);
            }
            let last = menu.tabs().len() + 1;
            while menu.screen.cursor != last {
                press(&mut menu, DOWN, &mut at, &current);
            }
            let quits = |update: &Update| update.effects.contains(&Effect::Quit);
            let update = press(&mut menu, ACCEPT, &mut at, &current);
            assert!(!quits(&update) && menu.is_open());
            assert_eq!(menu.screen.quit, Some(1), "asked, on the button that does not quit");
            // No, both ways: the menu is still there, on Quit Game.
            for no in [ACCEPT, BACK] {
                menu.screen.quit = Some(1);
                assert!(!quits(&press(&mut menu, no, &mut at, &current)));
                assert!(menu.is_open() && menu.screen.quit.is_none());
                assert_eq!(menu.screen.cursor, last);
            }
            // Closed while it asks (F2), it does not ask when it opens again.
            press(&mut menu, ACCEPT, &mut at, &current);
            assert!(menu.screen.quit.is_some());
            menu.toggle(&current);
            assert!(menu.screen.quit.is_none());
            open(&mut menu, &mut at, &current);
            assert!(menu.screen.quit.is_none());
            if headset {
                press(&mut menu, BACK, &mut at, &current);
            }
            while menu.screen.cursor != last {
                press(&mut menu, DOWN, &mut at, &current);
            }
            press(&mut menu, ACCEPT, &mut at, &current);
            press(&mut menu, LEFT, &mut at, &current);
            assert_eq!(menu.screen.quit, Some(0));
            let update = press(&mut menu, ACCEPT, &mut at, &current);
            assert!(quits(&update), "{:?}", update.effects);
            assert!(!menu.is_open());
        }
    }

    #[test]
    fn the_audio_page_changes_the_master_volume_in_the_launchers_steps() {
        let mut menu = menu(false, "audio");
        let current = Settings::default();
        let mut at = Instant::now();
        menu.start_on(Tab::Audio);
        open(&mut menu, &mut at, &current);
        press(&mut menu, ACCEPT, &mut at, &current);
        assert_eq!((menu.screen.tab, menu.screen.focus, menu.screen.row), (Tab::Audio, Focus::Panel, 0));
        let update = press(&mut menu, LEFT, &mut at, &current);
        assert!((changes(&update)[0].1.audio.master_volume - 0.95).abs() < 1e-4);
        for _ in 0..30 {
            press(&mut menu, LEFT, &mut at, &current);
        }
        assert_eq!(menu.settings.audio.master_volume, 0.0);
    }

    /// Interface sounds as they would be played: which, and how loud.
    #[derive(Default)]
    struct Heard(std::cell::RefCell<Vec<(String, f32)>>);

    impl Sounds for Heard {
        fn play(&self, sound: &sb4_look::assets::Sound, level: f32) {
            self.0.borrow_mut().push((sound.source.clone(), level));
        }
    }

    #[test]
    fn moving_selecting_and_going_back_make_the_launchers_sounds_at_its_levels() {
        let mut menu = menu(false, "sounds");
        let current = Settings::default();
        let heard = Heard::default();
        let mut at = Instant::now();
        let mut press = |menu: &mut SettingsMenu, nav: Nav| {
            for nav in [nav, NONE] {
                menu.update(nav, at, &World { sounds: &heard, ..world(&current) });
                at += Duration::from_millis(20);
            }
        };
        menu.toggle(&current);
        press(&mut menu, NONE);
        assert!(heard.0.borrow().is_empty(), "opening it and drawing it make no sound");
        // Down the menu of pages, into a page, back out of it, and out of the menu.
        press(&mut menu, DOWN);
        press(&mut menu, ACCEPT);
        press(&mut menu, BACK);
        press(&mut menu, BACK);
        assert!(!menu.is_open());
        let Look::Ready(theme) = &menu.look else { unreachable!() };
        let source = |s: &Option<sb4_look::assets::Sound>| s.as_ref().expect("the test game has the four sounds").source.clone();
        assert_eq!(
            *heard.0.borrow(),
            [(source(&theme.sounds.hover), 0.16), (source(&theme.sounds.select), 0.32), (source(&theme.sounds.back), 0.32)],
            "the launcher's sound for each, at the launcher's level"
        );
    }

    #[test]
    fn popping_up_makes_the_games_pause_sound_however_it_is_opened() {
        let mut menu = menu(false, "open-sound");
        let current = Settings::default();
        let heard = Heard::default();
        // The test game has no sound bank, so no pause sound of its own: one stands in.
        let Look::Ready(theme) = &mut menu.look else { unreachable!() };
        let mut pop = theme.sounds.play.clone().expect("the test game has the four sounds");
        pop.source = "pop".into();
        theme.sounds.open = Some(pop);
        let mut at = Instant::now();
        let mut look = |menu: &mut SettingsMenu, nav: Nav, after: u64| {
            at += Duration::from_millis(after);
            menu.update(nav, at, &World { sounds: &heard, ..world(&current) });
        };
        let pops = || heard.0.borrow().iter().filter(|(source, level)| source == "pop" && *level == 0.42).count();
        // Toggled from outside (the F2 key): heard at the next look, once, and closing is silent.
        look(&mut menu, NONE, 20);
        assert!(heard.0.borrow().is_empty());
        menu.toggle(&current);
        look(&mut menu, NONE, 20);
        look(&mut menu, NONE, 20);
        assert_eq!((pops(), heard.0.borrow().len()), (1, 1));
        // Still open once the sound's own gap is over: it does not play again.
        std::thread::sleep(Duration::from_millis(450));
        look(&mut menu, NONE, 20);
        assert_eq!((pops(), heard.0.borrow().len()), (1, 1));
        menu.toggle(&current);
        look(&mut menu, NONE, 20);
        assert_eq!((menu.is_open(), heard.0.borrow().len()), (false, 1));
        // Both sticks held (a gamepad, or a headset's controllers): heard when it opens. The
        // same sound does not play twice within its gap, which runs on the real clock.
        std::thread::sleep(Duration::from_millis(450));
        let both = Nav { both_sticks: true, ..NONE };
        look(&mut menu, both, 20);
        assert_eq!(pops(), 1);
        look(&mut menu, both, CHORD_HOLD.as_millis() as u64 + 20);
        assert!(menu.is_open());
        assert_eq!(pops(), 2);
        std::thread::sleep(Duration::from_millis(450));
        look(&mut menu, NONE, 20);
        assert_eq!(pops(), 2);
    }

    #[test]
    fn the_audio_page_has_no_sound_test_in_the_game() {
        let mut menu = menu(false, "audio-rows");
        let current = Settings::default();
        let mut at = Instant::now();
        menu.start_on(Tab::Audio);
        open(&mut menu, &mut at, &current);
        press(&mut menu, ACCEPT, &mut at, &current);
        // Master, music and effects volume, the output device, the launcher's music and the
        // page's reset: the launcher's fourth row, "Test effects" with its "Play a Sound"
        // button, is the launcher's alone.
        assert_eq!((menu.screen.tab, menu.screen.focus, menu.screen.row_count), (Tab::Audio, Focus::Panel, 6));
        // Three rows down from the master volume is the output device, where the launcher has
        // the test: selecting it opens the list of devices.
        for _ in 0..3 {
            press(&mut menu, DOWN, &mut at, &current);
        }
        press(&mut menu, ACCEPT, &mut at, &current);
        assert!(menu.screen.popup.is_some(), "the fourth row is the output device");
    }

    /// The Controls page's row of the first binding: after the prompt style, vibration and its
    /// strength, the second player, the pointer's source, and the pointer speed, two dead zones,
    /// the inverted pointer and the trigger threshold.
    const FIRST_BINDING: usize = 10;

    #[test]
    fn a_binding_is_taken_from_the_keyboard_and_from_the_gamepad() {
        let mut menu = menu(false, "bind");
        let current = Settings::default();
        let mut at = Instant::now();
        menu.start_on(Tab::Controls);
        open(&mut menu, &mut at, &current);
        press(&mut menu, ACCEPT, &mut at, &current);
        // Past the prompt, second player, pointer and stick rows to the first binding: its
        // keyboard column.
        for _ in 0..FIRST_BINDING {
            press(&mut menu, DOWN, &mut at, &current);
        }
        assert_eq!(menu.screen.row, FIRST_BINDING);
        let action = Action::ALL[0];
        press(&mut menu, ACCEPT, &mut at, &current);
        assert!(menu.screen.capture.as_ref().is_some_and(|c| c.action == action), "A asks for a key");
        // The keys are the prompt's now: Down, held as a key, becomes the binding and moves nothing.
        let held = [InputBind::Key(Key::ArrowDown)];
        let update = menu.update(DOWN, at, &World { held: &held, ..world(&current) });
        at += Duration::from_millis(20);
        assert!(menu.screen.capture.is_none());
        assert_eq!(menu.settings.input.keyboard.get(action), Some(held[0]));
        assert_eq!(changes(&update).len(), 1, "saved as a change");
        assert_eq!(menu.screen.row, FIRST_BINDING, "the press the prompt took is not also a move");
        // Still held when the prompt has gone: not a fresh press, so nothing moves.
        menu.update(DOWN, at, &World { held: &held, ..world(&current) });
        at += Duration::from_millis(600);
        menu.update(DOWN, at, &World { held: &held, ..world(&current) });
        assert_eq!(menu.screen.row, FIRST_BINDING);
        press(&mut menu, Nav::default(), &mut at, &current);

        // The gamepad's first column, past the keyboard's alternate: Right twice, then A, then
        // a button on the pad.
        press(&mut menu, RIGHT, &mut at, &current);
        press(&mut menu, RIGHT, &mut at, &current);
        assert_eq!(menu.screen.bind_column, 2);
        press(&mut menu, ACCEPT, &mut at, &current);
        assert!(menu.screen.capture.is_some());
        let mut pad = sb4_input::Pad::default();
        pad.set_button(PadButton::North, true);
        menu.update(Nav::default(), at, &World { pad: Some(pad), ..world(&current) });
        assert!(menu.screen.capture.is_none());
        assert_eq!(menu.settings.input.gamepad.get(action), Some(GamepadBind::Button(PadButton::North)));
        // Closing the menu ends a prompt.
        at += Duration::from_millis(20);
        press(&mut menu, Nav::default(), &mut at, &current);
        press(&mut menu, ACCEPT, &mut at, &current);
        assert!(menu.screen.capture.is_some());
        menu.toggle(&current);
        assert!(menu.screen.capture.is_none() && !menu.is_open());
    }

    #[test]
    fn a_display_list_takes_the_keys_and_back_closes_only_the_list() {
        let mut menu = menu(false, "list");
        let current = Settings::default();
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        press(&mut menu, ACCEPT, &mut at, &current);
        // Window mode, then the monitor's list.
        press(&mut menu, DOWN, &mut at, &current);
        assert_eq!(menu.screen.row, 1);
        press(&mut menu, ACCEPT, &mut at, &current);
        assert!(menu.screen.popup.is_some(), "A opens the monitor's list");
        press(&mut menu, DOWN, &mut at, &current);
        assert_eq!(menu.screen.row, 1, "Down moves in the list, not the page");
        press(&mut menu, BACK, &mut at, &current);
        assert!(menu.screen.popup.is_none());
        assert!(menu.is_open(), "B closed the list only");
        assert_eq!(menu.screen.focus, Focus::Panel);
        // The resolution's list, a row further down: picking from it changes the settings.
        press(&mut menu, DOWN, &mut at, &current);
        press(&mut menu, ACCEPT, &mut at, &current);
        assert!(menu.screen.popup.is_some());
        press(&mut menu, UP, &mut at, &current);
        press(&mut menu, UP, &mut at, &current);
        let update = press(&mut menu, ACCEPT, &mut at, &current);
        let update2 = press(&mut menu, Nav::default(), &mut at, &current);
        let changed: Vec<_> = changes(&update).into_iter().chain(changes(&update2)).collect();
        assert_eq!(changed.len(), 1);
        assert_eq!((changed[0].1.display.width, changed[0].1.display.height), (2560, 1440), "the list's first line: the largest");
    }

    #[test]
    fn in_a_headset_it_opens_on_the_vr_pages_place_and_changes_it_at_once() {
        let mut menu = menu(true, "place");
        let current = Settings::default();
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        assert!(menu.is_open());
        assert_eq!((menu.screen.tab, menu.screen.focus, menu.screen.row, menu.screen.cursor), (Tab::Vr, Focus::Panel, 1, 5));
        // The room a new settings file starts with is the list's last: left is the one before.
        assert_eq!(VrTheme::ALL.last(), Some(&current.vr.theme));
        let update = press(&mut menu, LEFT, &mut at, &current);
        let changed = changes(&update);
        assert_eq!(changed.len(), 1, "{:?}", update.effects);
        let themes = VrTheme::ALL;
        assert_eq!(changed[0].1.vr.theme, themes[themes.len() - 2]);
        assert!(menu.screen.saved_at.is_some(), "saved, and the window says so");
    }

    #[test]
    fn down_and_right_move_the_screen_width_in_the_launchers_steps() {
        let mut menu = menu(true, "width");
        let current = Settings { vr: VrSettings { screen_width: 4.0, ..Default::default() }, ..Default::default() };
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        press(&mut menu, DOWN, &mut at, &current);
        assert_eq!(menu.screen.row, 2);
        press(&mut menu, RIGHT, &mut at, &current);
        assert!((menu.settings.vr.screen_width - 4.25).abs() < 1e-4, "{}", menu.settings.vr.screen_width);
        for _ in 0..60 {
            press(&mut menu, RIGHT, &mut at, &current);
        }
        assert_eq!(menu.settings.vr.screen_width, VR_SCREEN_WIDTH.1);
    }

    #[test]
    fn a_held_direction_repeats_after_a_pause() {
        let mut menu = menu(true, "repeat");
        let current = Settings::default();
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        menu.update(DOWN, at, &world(&current));
        assert_eq!(menu.screen.row, 2);
        at += Duration::from_millis(200);
        menu.update(DOWN, at, &world(&current));
        assert_eq!(menu.screen.row, 2, "not yet");
        at += Duration::from_millis(250);
        menu.update(DOWN, at, &world(&current));
        assert_eq!(menu.screen.row, 3);
        at += Duration::from_millis(120);
        menu.update(DOWN, at, &world(&current));
        assert_eq!(menu.screen.row, 4);
    }

    #[test]
    fn both_sticks_held_open_and_close_it() {
        let mut menu = menu(false, "chord");
        let current = Settings::default();
        let mut at = Instant::now();
        let sticks = Nav { both_sticks: true, ..Default::default() };
        menu.update(sticks, at, &world(&current));
        at += Duration::from_millis(500);
        menu.update(sticks, at, &world(&current));
        assert!(!menu.is_open(), "not held long enough");
        at += Duration::from_millis(400);
        menu.update(sticks, at, &world(&current));
        assert!(menu.is_open());
        at += Duration::from_millis(2000);
        menu.update(sticks, at, &world(&current));
        assert!(menu.is_open(), "once per hold");
        // Let go, then held again: closed.
        menu.update(Nav::default(), at, &world(&current));
        at += Duration::from_millis(20);
        menu.update(sticks, at, &world(&current));
        at += Duration::from_millis(900);
        let update = menu.update(sticks, at, &world(&current));
        assert!(!menu.is_open(), "held again, it closes");
        assert!(update.frame.is_some_and(|f| f.page.is_none()), "the renderer is told to hide it");
    }

    #[test]
    fn asked_to_open_while_its_look_is_read_it_opens_once_read_without_the_presses_made_before() {
        let root = sb4_look::assets::tests::build_test_game("render-settings-menu-early");
        let files = LookFiles { files: root.join("files"), hd_pack: None, overrides: ThemeOverrides::default() };
        let running = || Running { settings: Settings::default(), vr_page: false, in_headset: false, hd_pack: false, texture_pack_files: None, texture_dump: PathBuf::new() };
        let mut menu = SettingsMenu::new(running(), None, 8192);
        let (tx, rx) = channel();
        menu.look = Look::Loading(rx);
        let current = Settings::default();
        let mut at = Instant::now();
        menu.toggle(&current);
        assert!(!menu.is_open(), "not open before it can be seen: the game still hears everything");
        assert!(menu.is_pending());
        // Back pressed meanwhile is not kept for later (it would close the menu as it opens).
        press(&mut menu, BACK, &mut at, &current);
        assert!(!menu.is_open());
        tx.send(read_look(&menu.ctx, &files).map(|theme| Read { theme, monitors: vec![monitor()] })).unwrap();
        let update = menu.update(Nav::default(), at, &world(&current));
        assert!(menu.is_open(), "opened once its look was read");
        assert!(!menu.is_pending());
        assert_eq!(menu.monitors, vec![monitor()]);
        assert!(update.frame.is_some_and(|f| f.page.is_some()));
        // Asked twice while it is read: not wanted any more.
        let mut menu = SettingsMenu::new(running(), None, 8192);
        let (_tx, rx) = channel::<Option<Read>>();
        menu.look = Look::Loading(rx);
        menu.toggle(&current);
        menu.toggle(&current);
        assert!(!menu.pending_open);
    }

    #[test]
    fn a_button_let_go_while_it_was_closed_is_not_held_when_it_opens_again() {
        let mut menu = menu(false, "held");
        let current = Settings::default();
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        // Over the game's picture, clear of every control.
        let free = [640.0, 700.0];
        menu.pointer(Pointer::Moved(free));
        menu.pointer(Pointer::Button { at: free, button: egui::PointerButton::Primary, down: true });
        at += Duration::from_millis(20);
        menu.update(Nav::default(), at, &world(&current));
        assert!(menu.ctx.input(|i| i.pointer.primary_down()));
        // Closed with the button down; let go while closed.
        menu.toggle(&current);
        menu.pointer(Pointer::Button { at: [660.0, 700.0], button: egui::PointerButton::Primary, down: false });
        at += Duration::from_millis(20);
        menu.update(Nav::default(), at, &world(&current));
        menu.toggle(&current);
        at += Duration::from_millis(20);
        menu.update(Nav::default(), at, &world(&current));
        assert!(!menu.ctx.input(|i| i.pointer.any_down()), "egui hears it let go");
        // The window losing the mouse lets go too.
        menu.pointer(Pointer::Button { at: [660.0, 700.0], button: egui::PointerButton::Primary, down: true });
        at += Duration::from_millis(20);
        menu.update(Nav::default(), at, &world(&current));
        assert!(menu.ctx.input(|i| i.pointer.primary_down()));
        menu.pointer(Pointer::Lost);
        at += Duration::from_millis(20);
        menu.update(Nav::default(), at, &world(&current));
        assert!(!menu.ctx.input(|i| i.pointer.any_down()));
        // Pressed a moment ago and let go that way: not a click on what was pressed.
        assert!(!menu.ctx.input(|i| i.pointer.any_click()), "losing the mouse clicks nothing");
        assert_eq!(menu.ctx.input(|i| i.pointer.latest_pos()), Some(pos2(660.0, 700.0)), "back where the mouse is");
    }

    #[test]
    fn the_mouse_turns_pages_and_switches_an_option() {
        let mut menu = menu(false, "mouse");
        let current = Settings::default();
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        let mut click = |menu: &mut SettingsMenu, p: [f32; 2]| {
            let mut effects = Vec::new();
            for event in [Pointer::Moved(p), Pointer::Button { at: p, button: egui::PointerButton::Primary, down: true }, Pointer::Button { at: p, button: egui::PointerButton::Primary, down: false }] {
                menu.pointer(event);
                at += Duration::from_millis(20);
                effects.extend(menu.update(Nav::default(), at, &world(&current)).effects);
            }
            at += Duration::from_millis(20);
            effects.extend(menu.update(Nav::default(), at, &world(&current)).effects);
            effects
        };
        // The menu's third item, after Resume and Display, as the launcher lays it out at
        // 1280 x 720: Graphics.
        let l = settings::layout(Rect::from_min_max(pos2(0.0, settings::TITLE_STRIP), pos2(1280.0, 720.0)), 1.0, menu_logo_aspect(&menu));
        let row = sb4_look::ui::widgets::menu_row(sb4_look::ui::widgets::MENU_TEXT);
        click(&mut menu, [l.menu.left() + 60.0, l.menu.top() + row * 2.5]);
        assert_eq!(menu.screen.tab, Tab::Graphics);
        // Its VSync switch: the third row of the page (rows are 48 points apart under the
        // heading), and the On half of its Off / On control, which starts where the labels end.
        let content = page::panel_content(l.panel, 1.0);
        let (left, width) = (content.left() + 26.0, content.width() - 44.0);
        let on = [left + width * 0.36 + 180.0, content.top() + 4.0 + 48.0 * 3.0 + 20.0];
        assert!(!menu.settings.graphics.vsync);
        let effects = click(&mut menu, on);
        assert!(
            effects.iter().any(|e| matches!(e, Effect::Changed { before, after } if !before.graphics.vsync && after.graphics.vsync)),
            "a click on On switches VSync on: {effects:?}"
        );
        assert!(menu.settings.graphics.vsync);
    }

    /// The bar stays on the item the pointer was last over when it goes to the page or off the
    /// menu, the page stays open, and a click on Resume closes the menu.
    #[test]
    fn the_bar_stays_where_the_pointer_left_it_and_resume_is_first() {
        let mut menu = menu(false, "bar");
        let current = Settings::default();
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        let l = settings::layout(Rect::from_min_max(pos2(0.0, settings::TITLE_STRIP), pos2(1280.0, 720.0)), 1.0, menu_logo_aspect(&menu));
        let row = sb4_look::ui::widgets::menu_row(sb4_look::ui::widgets::MENU_TEXT);
        let item = |i: usize| [l.menu.left() + 60.0, l.menu.top() + row * (i as f32 + 0.5)];
        let mut point = |menu: &mut SettingsMenu, event: Pointer| {
            menu.pointer(event);
            at += Duration::from_millis(20);
            menu.update(Nav::default(), at, &world(&current));
        };
        point(&mut menu, Pointer::Moved(item(1)));
        for audio in [item(3), [item(3)[0] + 4.0, item(3)[1]], [l.panel.center().x, l.panel.top() + 8.0], [l.panel.center().x, 715.0]] {
            point(&mut menu, Pointer::Moved(audio));
        }
        let bar = |menu: &SettingsMenu| sb4_look::ui::widgets::menu_bar(&menu.ctx, settings::menu_id());
        assert_eq!(bar(&menu), Some(3), "still on Audio");
        assert_eq!(menu.screen.tab, Tab::Display);
        // Closed and opened again, it is on the open page, and Select takes that.
        menu.toggle(&current);
        point(&mut menu, Pointer::Moved([1270.0, 715.0]));
        menu.toggle(&current);
        point(&mut menu, Pointer::Moved([1270.0, 716.0]));
        assert_eq!((bar(&menu), menu.screen.cursor, menu.screen.tab), (None, 1, Tab::Display));
        for down in [true, false] {
            point(&mut menu, Pointer::Button { at: item(0), button: egui::PointerButton::Primary, down });
        }
        assert!(!menu.is_open(), "Resume");
    }

    #[test]
    fn the_frame_rate_cap_follows_the_settings_and_vsync() {
        let hz = |interval: Option<Duration>| interval.map(|d| (1.0 / d.as_secs_f64()).round() as u32);
        let margin = 1.02;
        assert_eq!(frame_interval(FramerateCap::Uncapped, 144, false, Some(165), margin), None);
        assert_eq!(hz(frame_interval(FramerateCap::Monitor, 144, false, Some(165), margin)), Some(165));
        assert_eq!(frame_interval(FramerateCap::Monitor, 144, false, None, margin), None, "no refresh rate known: no cap");
        assert_eq!(hz(frame_interval(FramerateCap::Custom, 90, false, Some(165), margin)), Some(90));
        // With vsync: never more than a little over the screen's rate.
        assert_eq!(hz(frame_interval(FramerateCap::Uncapped, 144, true, Some(60), margin)), Some(61));
        assert_eq!(hz(frame_interval(FramerateCap::Custom, 30, true, Some(60), margin)), Some(30));
        assert_eq!(hz(frame_interval(FramerateCap::Custom, 0, false, None, margin)), Some(1));
    }

    #[test]
    fn scripted_presses_are_read_and_held_briefly() {
        let script = menu_script("0.5:down, 1:ACCEPT,2.25:b,nonsense,3:jump,-1:up");
        assert_eq!(script.len(), 3);
        assert_eq!(script[0], (Duration::from_millis(500), DOWN));
        assert_eq!(script[1], (Duration::from_secs(1), ACCEPT));
        assert_eq!(script[2], (Duration::from_millis(2250), BACK));
        assert!(menu_script("").is_empty());
        // Asked for often: each press held for a moment at its time.
        let mut script = Script::new("0.5:down,1:accept");
        let start = Instant::now();
        let at = |ms: u64| (Duration::from_millis(ms), start + Duration::from_millis(ms));
        let mut ask = |ms: u64| script.nav(at(ms).0, at(ms).1);
        assert_eq!(ask(499), NONE);
        assert_eq!(ask(520), DOWN);
        assert_eq!(ask(550), DOWN);
        assert_eq!(ask(590), NONE, "let go again");
        assert_eq!(ask(1010), ACCEPT);
        // Asked for seldom (the window was held up): still each press once, and let go between.
        let mut script = Script::new("0.5:down,0.6:down,0.7:accept");
        let mut ask = |ms: u64| script.nav(at(ms).0, at(ms).1);
        assert_eq!([ask(2000), ask(2300), ask(2600), ask(2900), ask(3200), ask(3500), ask(3800)], [DOWN, NONE, DOWN, NONE, ACCEPT, NONE, NONE]);
    }

    #[test]
    fn a_right_click_clears_a_binding() {
        let mut menu = menu(false, "clear");
        let current = Settings::default();
        let mut at = Instant::now();
        menu.start_on(Tab::Controls);
        open(&mut menu, &mut at, &current);
        let action = Action::ALL[0];
        assert!(menu.settings.input.keyboard.get(action).is_some());
        // The first binding's keyboard button is below the page's option rows, out of sight at
        // 1280 x 720: the keys go down to its row, which scrolls it into view, and it is
        // clicked where the page then draws it.
        press(&mut menu, ACCEPT, &mut at, &current);
        for _ in 0..FIRST_BINDING {
            press(&mut menu, DOWN, &mut at, &current);
        }
        let l = settings::layout(Rect::from_min_max(pos2(0.0, settings::TITLE_STRIP), pos2(1280.0, 720.0)), 1.0, menu_logo_aspect(&menu));
        let content = page::panel_content(l.panel, 1.0);
        let place = |menu: &SettingsMenu| menu.ctx.read_response(egui::Id::new(("bind", action, 0usize))).expect("the first binding is drawn").rect;
        // The page eases the row into place by the clock, so this waits for it, up to three
        // seconds: until it is in view and has come to rest.
        let (mut button, waiting) = (place(&menu), Instant::now());
        loop {
            press(&mut menu, Nav::default(), &mut at, &current);
            std::thread::sleep(Duration::from_millis(5));
            let now = place(&menu);
            let rests = now == button;
            button = now;
            if (rests && content.contains(button.center())) || waiting.elapsed() > Duration::from_secs(3) {
                break;
            }
        }
        assert!(content.contains(button.center()), "{button:?} in {content:?}");
        let p = [button.center().x, button.center().y];
        let mut effects = Vec::new();
        for event in [Pointer::Moved(p), Pointer::Button { at: p, button: egui::PointerButton::Secondary, down: true }, Pointer::Button { at: p, button: egui::PointerButton::Secondary, down: false }] {
            menu.pointer(event);
            at += Duration::from_millis(20);
            effects.extend(menu.update(Nav::default(), at, &world(&current)).effects);
        }
        assert_eq!(menu.settings.input.keyboard.get(action), None, "{effects:?}");
        assert!(effects.iter().any(|e| matches!(e, Effect::Changed { after, .. } if after.input.keyboard.get(action).is_none())));
        assert!(menu.screen.capture.is_none(), "cleared, not asked for anew");
    }

    fn menu_logo_aspect(menu: &SettingsMenu) -> Option<f32> {
        match &menu.look {
            Look::Ready(theme) => theme.logo_aspect(),
            _ => None,
        }
    }

    #[test]
    fn reset_keeps_the_mode_and_recenter_is_asked_for() {
        let mut menu = menu(true, "reset");
        let vr = VrSettings { enabled: true, screen_width: 7.0, curve: ScreenCurve::ALL[0], ..Default::default() };
        let current = Settings { vr: vr.clone(), ..Default::default() };
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        // Position (row 5): A recenters.
        for _ in 0..4 {
            press(&mut menu, DOWN, &mut at, &current);
        }
        let update = press(&mut menu, ACCEPT, &mut at, &current);
        assert!(update.effects.contains(&Effect::Recenter), "{:?}", update.effects);
        // The last row: Reset This Page.
        for _ in 0..10 {
            press(&mut menu, DOWN, &mut at, &current);
        }
        press(&mut menu, ACCEPT, &mut at, &current);
        assert_eq!(menu.settings.vr, vr.reset());
        assert!(menu.settings.vr.enabled);
        assert_eq!(Settings { vr: vr.clone(), ..menu.settings.clone() }, current, "only the VR page's settings");
    }

    #[test]
    fn the_screen_is_drawn_with_the_launchers_pictures() {
        let mut menu = menu(false, "drawn");
        let current = Settings::default();
        let mut at = Instant::now();
        menu.toggle(&current);
        let update = menu.update(Nav::default(), at, &world(&current));
        let frame = update.frame.expect("drawn when opened");
        let page = frame.page.expect("shown");
        assert_eq!(page.size, [1280.0, 720.0]);
        let meshes: Vec<_> = page
            .primitives
            .iter()
            .filter_map(|p| match &p.primitive {
                egui::epaint::Primitive::Mesh(m) if !m.indices.is_empty() => Some(m),
                _ => None,
            })
            .collect();
        assert!(meshes.len() > 20, "{} meshes", meshes.len());
        // The launcher's pictures (the game's window pieces and icons) come with the first
        // frame, beside the font, and the screen draws with them.
        let font = egui::TextureId::default();
        let pictures: Vec<_> = frame.textures.set.iter().map(|(id, _)| *id).filter(|id| *id != font).collect();
        assert!(pictures.len() > 5, "{} pictures", pictures.len());
        let drawn = meshes.iter().filter(|m| m.texture_id != font && pictures.contains(&m.texture_id)).count();
        assert!(drawn > 3, "{drawn} meshes draw the look's pictures");
        at += Duration::from_millis(1);
        assert!(menu.update(Nav::default(), at, &world(&current)).frame.is_none(), "not drawn again before it is due");
    }
}
