//! The VR options inside the game: the launcher's own VR page, drawn with the launcher's look
//! (the game's fonts, window frames and pictures, through `sb4_look`) and worked while playing
//! with the keyboard, the mouse, a gamepad or the headset's controllers. F2 opens and closes it,
//! as does holding both sticks pressed for a moment. While it is open the game hears nothing.
//!
//! This runs the page with egui and says what changed (see [`Effect`]); the window applies and
//! saves it, and the renderer paints the page's triangles (see [`crate::painter`]).

use crate::painter::{MenuFrame, Page};
use egui::{Color32, Id, Pos2, Rect, pos2, vec2};
use sb4_input::Nav;
use sb4_look::assets::{ThemeOverrides, load_panel};
use sb4_look::gamefiles::GameDir;
use sb4_look::page::{self, Popup, VrPage};
use sb4_look::ui::theme::Theme;
use sb4_look::ui::{Cx, NavInput, Silent, fade, interface_scale, widgets};
use sb4_settings::VrSettings;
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
/// While nothing is pressed the page is still drawn this often: it has its animations.
const REDRAW: Duration = Duration::from_millis(8);
/// The page's height in points: the launcher's window at its usual size, so the page is laid
/// out as the launcher lays it out there.
pub const PAGE_HEIGHT: f32 = 720.0;
/// The launcher's settings window at that size, in points.
const PANEL: egui::Vec2 = egui::vec2(726.0, 606.0);
/// How much the game behind is darkened: as the launcher darkens its window behind a message.
const DIM: f32 = 0.6;

/// What the menu asks of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// The settings changed to these: apply and save them.
    Changed(VrSettings),
    /// Put the screen in front of where the player is looking.
    Recenter,
}

/// Where the page's look is read from: the game's `files` folder, the finished HD pack (whose
/// sharper copies are shown when there is one), and the launcher's look overrides.
pub struct LookFiles {
    pub files: PathBuf,
    pub hd_pack: Option<PathBuf>,
    pub overrides: ThemeOverrides,
}

/// The page's shape: the picture's width for its height, and the most pixels a point covers
/// where the page is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub aspect: f32,
    pub pixels_per_point: f32,
}

impl Shape {
    /// The page's size, in points.
    pub fn size(&self) -> [f32; 2] {
        [PAGE_HEIGHT * self.aspect.max(0.5), PAGE_HEIGHT]
    }
}

/// The mouse, from the window, in the page's points.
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

/// What [`VrMenu::update`] did.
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

enum Look {
    Loading(Receiver<Option<Theme>>),
    Ready(Box<Theme>),
    Failed,
}

/// The page's own state, as the launcher keeps it for a settings page.
#[derive(Default)]
struct PageState {
    /// The row the keys are on, how many rows there are, and whether the row just moved (to
    /// bring it into view).
    row: usize,
    row_count: usize,
    row_moved: bool,
    popup: Option<Popup>,
    picked: Option<(Id, usize)>,
    toast: Option<(String, f64)>,
    saved_at: Option<f64>,
    last_hovered: Option<Id>,
}

pub struct VrMenu {
    open: bool,
    /// Asked to open before its look was read: opens as soon as it is.
    pending_open: bool,
    /// Where the mouse is over the page, kept while it is closed too.
    pointer_at: Option<[f32; 2]>,
    /// The settings being worked on: in effect as soon as changed.
    settings: VrSettings,
    /// The game is running in a headset now (VR mode turns on and off at the next start).
    running: bool,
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
    page: PageState,
    /// Presses since the page was last drawn, and the mouse's events.
    keys: NavInput,
    events: Vec<egui::Event>,
    drawn: Option<Instant>,
    /// Pictures egui made or let go of, not yet handed to the renderer.
    textures: egui::TexturesDelta,
    /// The renderer is showing the page.
    showing: bool,
}

impl VrMenu {
    /// `look` is where the page's look is read from (on a thread of its own, starting now);
    /// without it the page cannot be drawn. `max_texture_side` is the GPU's biggest picture.
    pub fn new(running: bool, look: Option<LookFiles>, max_texture_side: usize) -> VrMenu {
        let ctx = egui::Context::default();
        let mut menu = VrMenu {
            open: false,
            pending_open: false,
            pointer_at: None,
            settings: VrSettings::default(),
            running,
            last: Nav::default(),
            repeat: None,
            chord: None,
            ctx: ctx.clone(),
            look: Look::Failed,
            start: Instant::now(),
            max_texture_side,
            page: PageState::default(),
            keys: NavInput::default(),
            events: Vec::new(),
            drawn: None,
            textures: egui::TexturesDelta::default(),
            showing: false,
        };
        // A first frame tells egui how big a picture may be, which the look checks its pictures
        // against.
        menu.run(Shape { aspect: 16.0 / 9.0, pixels_per_point: 1.0 }, |_| {});
        if let Some(look) = look {
            sb4_look::ui::theme::show_hd(look.hd_pack.is_some());
            let (tx, rx) = channel();
            let spawned = std::thread::Builder::new().name("vr-options-look".into()).spawn(move || {
                let _ = tx.send(read_look(&ctx, &look));
            });
            menu.look = match spawned {
                Ok(_) => Look::Loading(rx),
                Err(e) => {
                    eprintln!("[vr] the VR options cannot be drawn: could not start reading their look: {e}");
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

    /// Opens it on `current` (the settings in effect), or closes it. While its look is still
    /// being read it opens once it is (the game hears everything until then); it does not open
    /// when its look could not be read: it could not be seen, and the game would hear nothing.
    pub fn toggle(&mut self, current: &VrSettings) {
        if self.open {
            self.open = false;
        } else if self.pending_open {
            // Asked again before it could open: no longer wanted.
            self.pending_open = false;
        } else {
            match self.look {
                Look::Ready(_) => self.open_on(current),
                Look::Loading(_) => self.pending_open = true,
                Look::Failed => {
                    eprintln!("[vr] the VR options cannot be opened: their look could not be read (see above); the launcher has them")
                }
            }
        }
    }

    fn open_on(&mut self, current: &VrSettings) {
        self.open = true;
        self.settings = current.clone();
        // On the place: VR mode itself only changes at the next start.
        self.page.row = 1;
        self.page.row_moved = true;
        self.page.popup = None;
        self.page.picked = None;
        self.repeat = None;
        self.keys = NavInput::default();
        // egui heard nothing while it was closed: no button it saw pressed is still down.
        self.events = self.let_go();
    }

    /// Every mouse button let go, as egui events, without clicking anything: let go away from
    /// the page (egui takes a press let go after moving away for no click), then back where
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

    /// The mouse (heard by the page only while it is open).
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

    /// Takes what is held now (`current` being the settings in effect, for opening on), draws
    /// the page when it is due, and returns what the presses asked for and what to show.
    pub fn update(&mut self, nav: Nav, now: Instant, current: &VrSettings, shape: Shape) -> Update {
        let mut update = Update::default();
        self.poll_look(shape);
        if self.pending_open {
            match self.look {
                Look::Ready(_) => {
                    self.pending_open = false;
                    self.open_on(current);
                }
                Look::Failed => self.pending_open = false,
                Look::Loading(_) => {}
            }
        }
        // Both sticks held: open or close, once per hold.
        if nav.both_sticks {
            let (since, done) = *self.chord.get_or_insert((now, false));
            if !done && now.duration_since(since) >= CHORD_HOLD {
                self.toggle(current);
                self.chord = Some((since, true));
            }
        } else {
            self.chord = None;
        }
        let last = std::mem::replace(&mut self.last, nav);
        if self.open && self.chord.is_none() {
            self.read_keys(nav, last, now);
        } else {
            self.repeat = None;
        }
        if self.open && matches!(self.look, Look::Ready(_)) {
            let due = self.keys.any() || !self.events.is_empty() || self.drawn.is_none_or(|t| now.duration_since(t) >= REDRAW);
            if due {
                update.frame = Some(self.draw(now, shape, &mut update.effects));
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
    /// straight away, so that the page opens at once.
    fn poll_look(&mut self, shape: Shape) {
        let Look::Loading(rx) = &self.look else { return };
        self.look = match rx.try_recv() {
            Ok(Some(theme)) => Look::Ready(Box::new(theme)),
            Ok(None) => {
                eprintln!("[vr] the VR options cannot be drawn: the launcher's look could not be read from the game's files");
                Look::Failed
            }
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                eprintln!("[vr] the VR options cannot be drawn: reading their look stopped early");
                Look::Failed
            }
        };
        if matches!(self.look, Look::Ready(_)) {
            self.run(shape, |_| {});
        }
    }

    /// Runs one egui frame of `ui` at `shape`, keeping what it changed of its pictures.
    fn run(&mut self, shape: Shape, ui: impl FnMut(&egui::Context)) -> egui::FullOutput {
        let size = shape.size();
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(size[0], size[1]))),
            max_texture_side: Some(self.max_texture_side),
            time: Some(self.start.elapsed().as_secs_f64()),
            focused: true,
            events: std::mem::take(&mut self.events),
            ..Default::default()
        };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(shape.pixels_per_point.max(0.25));
        let mut output = self.ctx.run(input, ui);
        self.textures.append(std::mem::take(&mut output.textures_delta));
        output
    }

    /// Draws the page with the presses noted since it was last drawn.
    fn draw(&mut self, now: Instant, shape: Shape, effects: &mut Vec<Effect>) -> MenuFrame {
        let keys = std::mem::take(&mut self.keys);
        let before = self.settings.clone();
        let list_was_open = self.page.popup.is_some();
        let time = self.start.elapsed().as_secs_f64();
        let recenter = Cell::new(false);
        let look = std::mem::replace(&mut self.look, Look::Failed);
        let Look::Ready(theme) = &look else { unreachable!("drawn only with the look read") };
        let (mut settings, mut page) = (self.settings.clone(), std::mem::take(&mut self.page));
        let running = self.running;
        let output = self.run(shape, |ctx| draw_page(ctx, theme, &mut settings, &mut page, keys, running, time, &recenter));
        self.look = look;
        self.settings = settings;
        self.page = page;
        self.drawn = Some(now);
        if self.settings != before {
            self.page.saved_at = Some(time);
            effects.push(Effect::Changed(self.settings.clone()));
        }
        if recenter.get() {
            effects.push(Effect::Recenter);
        }
        // Back closes the page, unless it closed a list.
        if keys.back && !list_was_open {
            self.open = false;
        }
        let primitives = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let textures = std::mem::take(&mut self.textures);
        self.showing = self.open;
        let page = self.open.then(|| Page { primitives: Arc::new(primitives), size: shape.size() });
        MenuFrame { page, textures }
    }
}

/// Reads the launcher's look from the game's files (with the HD pack's copies, for this thread
/// only) and makes it ready to draw with in `ctx`.
fn read_look(ctx: &egui::Context, look: &LookFiles) -> Option<Theme> {
    let game = GameDir { files: look.files.clone(), sys: look.files.parent().map(|p| p.join("sys")) };
    let assets = sb4_formats::hd::with_pack(look.hd_pack.as_deref(), || load_panel(&game, &look.overrides));
    Theme::from_assets(ctx, assets)
}

/// One frame of the page: the launcher's VR page in its settings window, in the middle of the
/// darkened game, with the button hints at the foot as the launcher shows them.
#[allow(clippy::too_many_arguments)]
fn draw_page(
    ctx: &egui::Context,
    theme: &Theme,
    settings: &mut VrSettings,
    page: &mut PageState,
    keys: NavInput,
    running: bool,
    time: f64,
    recenter: &Cell<bool>,
) {
    let screen = ctx.screen_rect();
    let s = interface_scale(screen);
    let cx = Cx { theme, sounds: &Silent, s, time, nav: keys, last_hovered: page.last_hovered, hovered: Cell::new(None) };
    // Up and Down move between the rows, unless a list is open: it has them.
    let row_keys = if page.popup.is_some() { NavInput::default() } else { keys };
    if row_keys.up && page.row > 0 {
        page.row -= 1;
        page.row_moved = true;
    }
    if row_keys.down && page.row + 1 < page.row_count {
        page.row += 1;
        page.row_moved = true;
    }
    let mode_note = match (settings.enabled, running) {
        (true, false) => Some("VR mode comes on the next time the game starts."),
        (false, true) => Some("VR mode goes off the next time the game starts."),
        _ => None,
    };
    egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
        theme.fill(ui.painter(), screen, fade(Color32::from_rgb(2, 4, 18), DIM));
        let footer = Rect::from_min_max(
            pos2(screen.left() + 34.0 * s, screen.bottom() - 46.0 * s),
            pos2(screen.right() - 34.0 * s, screen.bottom() - 8.0 * s),
        );
        let size = PANEL * s;
        // In the middle above the hints, on whole pixels as the launcher's window is.
        let ppp = ctx.pixels_per_point();
        let corner = pos2(screen.center().x - size.x / 2.0, (screen.top() + (footer.top() - screen.top() - size.y) / 2.0).max(screen.top()));
        let panel = Rect::from_min_size(pos2((corner.x * ppp).round() / ppp, (corner.y * ppp).round() / ppp), size);
        widgets::panel(ui, &cx, panel);
        widgets::panel_title(ui, &cx, panel, "VR");
        page::saved_mark(ui, &cx, panel, page.saved_at);
        let content = page::panel_content(panel, s);
        let scroll_to = std::mem::take(&mut page.row_moved);
        let mut asked = || {
            recenter.set(true);
            if running {
                "The screen is now in front of where you are looking."
            } else {
                "Recentering works while the game is running in VR."
            }
        };
        let (popup, picked, toast) = (&mut page.popup, &mut page.picked, &mut page.toast);
        let count = page::scrolled_rows(ui, &cx, content, "vr_options", row_keys, Some(page.row), scroll_to, |ui, rows| {
            page::vr_page(ui, &cx, rows, VrPage { vr: settings, popup, picked, toast, recenter: &mut asked, mode_note });
            if page::reset_row(ui, &cx, rows) {
                // Everything but whether VR is on.
                *settings = settings.reset();
            }
        });
        if let Some(count) = count {
            page.row_count = count;
            page.row = page.row.min(count.saturating_sub(1));
        }
        page::button_hints(ui.painter(), &cx, footer, &[('0', "Change"), ('1', "Close")], true);
    });
    page::draw_popup(&mut page.popup, &mut page.picked, ctx, &cx, screen);
    page::draw_toast(ctx, &cx, &mut page.toast);
    page.last_hovered = cx.hovered.get();
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb4_settings::{ScreenCurve, VR_SCREEN_WIDTH, VrTheme};

    const SHAPE: Shape = Shape { aspect: 16.0 / 9.0, pixels_per_point: 1.5 };

    /// A menu with the look of the test game the launcher's tests use.
    fn menu(running: bool, name: &str) -> VrMenu {
        let root = sb4_look::assets::tests::build_test_game(&format!("render-vr-menu-{name}"));
        let look = LookFiles { files: root.join("files"), hd_pack: None, overrides: ThemeOverrides::default() };
        let mut menu = VrMenu::new(running, Some(look), 8192);
        let waited = Instant::now();
        while matches!(menu.look, Look::Loading(_)) && waited.elapsed() < Duration::from_secs(20) {
            menu.poll_look(SHAPE);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(menu.look, Look::Ready(_)), "the test game's look is read");
        menu
    }

    /// A press and its release, each drawn.
    fn press(menu: &mut VrMenu, nav: Nav, at: &mut Instant, current: &VrSettings) -> Update {
        let mut first = menu.update(nav, *at, current, SHAPE);
        *at += Duration::from_millis(20);
        let second = menu.update(Nav::default(), *at, current, SHAPE);
        *at += Duration::from_millis(20);
        first.effects.extend(second.effects);
        if second.frame.is_some() {
            first.frame = second.frame;
        }
        first
    }

    fn open(menu: &mut VrMenu, at: &mut Instant, current: &VrSettings) {
        menu.toggle(current);
        // Drawn twice: the first frame lays the rows out.
        press(menu, Nav::default(), at, current);
    }

    #[test]
    fn opens_on_the_place_and_changes_it_at_once() {
        let mut menu = menu(true, "place");
        let current = VrSettings::default();
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        assert!(menu.is_open());
        assert_eq!(menu.page.row, 1);
        let update = press(&mut menu, Nav { right: true, ..Default::default() }, &mut at, &current);
        let changed: Vec<_> = update.effects.iter().filter_map(|e| if let Effect::Changed(s) = e { Some(s.clone()) } else { None }).collect();
        assert_eq!(changed.len(), 1, "{:?}", update.effects);
        assert_eq!(changed[0].theme, VrTheme::ALL[(VrTheme::ALL.iter().position(|t| *t == current.theme).unwrap() + 1) % VrTheme::ALL.len()]);
        assert!(menu.page.saved_at.is_some(), "saved, and the window says so");
    }

    #[test]
    fn down_and_right_move_the_screen_width_in_the_launchers_steps() {
        let mut menu = menu(true, "width");
        let current = VrSettings { screen_width: 4.0, ..Default::default() };
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        press(&mut menu, Nav { down: true, ..Default::default() }, &mut at, &current);
        assert_eq!(menu.page.row, 2);
        press(&mut menu, Nav { right: true, ..Default::default() }, &mut at, &current);
        assert!((menu.settings.screen_width - 4.25).abs() < 1e-4, "{}", menu.settings.screen_width);
        for _ in 0..60 {
            press(&mut menu, Nav { right: true, ..Default::default() }, &mut at, &current);
        }
        assert_eq!(menu.settings.screen_width, VR_SCREEN_WIDTH.1);
    }

    #[test]
    fn a_held_direction_repeats_after_a_pause() {
        let mut menu = menu(true, "repeat");
        let current = VrSettings::default();
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        let down = Nav { down: true, ..Default::default() };
        menu.update(down, at, &current, SHAPE);
        assert_eq!(menu.page.row, 2);
        at += Duration::from_millis(200);
        menu.update(down, at, &current, SHAPE);
        assert_eq!(menu.page.row, 2, "not yet");
        at += Duration::from_millis(250);
        menu.update(down, at, &current, SHAPE);
        assert_eq!(menu.page.row, 3);
        at += Duration::from_millis(120);
        menu.update(down, at, &current, SHAPE);
        assert_eq!(menu.page.row, 4);
    }

    #[test]
    fn both_sticks_held_open_and_close_it_and_back_closes_it() {
        let mut menu = menu(true, "chord");
        let current = VrSettings::default();
        let mut at = Instant::now();
        let sticks = Nav { both_sticks: true, ..Default::default() };
        menu.update(sticks, at, &current, SHAPE);
        at += Duration::from_millis(500);
        menu.update(sticks, at, &current, SHAPE);
        assert!(!menu.is_open(), "not held long enough");
        at += Duration::from_millis(400);
        menu.update(sticks, at, &current, SHAPE);
        assert!(menu.is_open());
        at += Duration::from_millis(2000);
        menu.update(sticks, at, &current, SHAPE);
        assert!(menu.is_open(), "once per hold");
        // Let go, then held again: closed.
        menu.update(Nav::default(), at, &current, SHAPE);
        at += Duration::from_millis(20);
        menu.update(sticks, at, &current, SHAPE);
        at += Duration::from_millis(900);
        let update = menu.update(sticks, at, &current, SHAPE);
        assert!(!menu.is_open(), "held again, it closes");
        assert!(update.frame.is_some_and(|f| f.page.is_none()), "the renderer is told to hide it");
        menu.update(Nav::default(), at, &current, SHAPE);
        // Back closes it too.
        menu.toggle(&current);
        assert!(menu.is_open());
        let update = press(&mut menu, Nav { back: true, ..Default::default() }, &mut at, &current);
        assert!(!menu.is_open());
        assert!(update.frame.is_some_and(|f| f.page.is_none()), "the renderer is told to hide it");
    }

    #[test]
    fn asked_to_open_while_its_look_is_read_it_opens_once_read_without_the_presses_made_before() {
        let root = sb4_look::assets::tests::build_test_game("render-vr-menu-early");
        let files = LookFiles { files: root.join("files"), hd_pack: None, overrides: ThemeOverrides::default() };
        let mut menu = VrMenu::new(true, None, 8192);
        let (tx, rx) = channel();
        menu.look = Look::Loading(rx);
        let current = VrSettings::default();
        let mut at = Instant::now();
        menu.toggle(&current);
        assert!(!menu.is_open(), "not open before it can be seen: the game still hears everything");
        assert!(menu.is_pending());
        // Back pressed meanwhile is not kept for later (it would close the page as it opens).
        press(&mut menu, Nav { back: true, ..Default::default() }, &mut at, &current);
        assert!(!menu.is_open());
        tx.send(read_look(&menu.ctx, &files)).unwrap();
        let update = menu.update(Nav::default(), at, &current, SHAPE);
        assert!(menu.is_open(), "opened once its look was read");
        assert!(!menu.is_pending());
        assert!(update.frame.is_some_and(|f| f.page.is_some()));
        // Asked twice while it is read: not wanted any more.
        let mut menu = VrMenu::new(true, None, 8192);
        let (_tx, rx) = channel::<Option<Theme>>();
        menu.look = Look::Loading(rx);
        menu.toggle(&current);
        menu.toggle(&current);
        assert!(!menu.pending_open);
    }

    #[test]
    fn a_button_let_go_while_it_was_closed_is_not_held_when_it_opens_again() {
        let mut menu = menu(true, "held");
        let current = VrSettings::default();
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        menu.pointer(Pointer::Moved([400.0, 300.0]));
        menu.pointer(Pointer::Button { at: [400.0, 300.0], button: egui::PointerButton::Primary, down: true });
        at += Duration::from_millis(20);
        menu.update(Nav::default(), at, &current, SHAPE);
        assert!(menu.ctx.input(|i| i.pointer.primary_down()));
        // Closed with the button down; let go while closed.
        menu.toggle(&current);
        menu.pointer(Pointer::Button { at: [420.0, 300.0], button: egui::PointerButton::Primary, down: false });
        at += Duration::from_millis(20);
        menu.update(Nav::default(), at, &current, SHAPE);
        menu.toggle(&current);
        at += Duration::from_millis(20);
        menu.update(Nav::default(), at, &current, SHAPE);
        assert!(!menu.ctx.input(|i| i.pointer.any_down()), "egui hears it let go");
        // The window losing the mouse lets go too.
        menu.pointer(Pointer::Button { at: [420.0, 300.0], button: egui::PointerButton::Primary, down: true });
        at += Duration::from_millis(20);
        menu.update(Nav::default(), at, &current, SHAPE);
        assert!(menu.ctx.input(|i| i.pointer.primary_down()));
        menu.pointer(Pointer::Lost);
        at += Duration::from_millis(20);
        menu.update(Nav::default(), at, &current, SHAPE);
        assert!(!menu.ctx.input(|i| i.pointer.any_down()));
        // Pressed a moment ago and let go that way: not a click on what was pressed.
        assert!(!menu.ctx.input(|i| i.pointer.any_click()), "losing the mouse clicks nothing");
        assert_eq!(menu.ctx.input(|i| i.pointer.latest_pos()), Some(pos2(420.0, 300.0)), "back where the mouse is");
    }

    #[test]
    fn a_list_takes_the_keys_and_back_closes_only_the_list() {
        let mut menu = menu(true, "list");
        let current = VrSettings::default();
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        press(&mut menu, Nav { accept: true, ..Default::default() }, &mut at, &current);
        assert!(menu.page.popup.is_some(), "A opens the place's list");
        press(&mut menu, Nav { down: true, ..Default::default() }, &mut at, &current);
        assert_eq!(menu.page.row, 1, "Down moves in the list, not the page");
        press(&mut menu, Nav { back: true, ..Default::default() }, &mut at, &current);
        assert!(menu.page.popup.is_none());
        assert!(menu.is_open(), "B closed the list only");
    }

    #[test]
    fn reset_keeps_the_mode_and_recenter_is_asked_for() {
        let mut menu = menu(true, "reset");
        let current = VrSettings { enabled: true, screen_width: 7.0, curve: ScreenCurve::ALL[0], ..Default::default() };
        let mut at = Instant::now();
        open(&mut menu, &mut at, &current);
        // Position (row 5): A recenters.
        for _ in 0..4 {
            press(&mut menu, Nav { down: true, ..Default::default() }, &mut at, &current);
        }
        let update = press(&mut menu, Nav { accept: true, ..Default::default() }, &mut at, &current);
        assert!(update.effects.contains(&Effect::Recenter), "{:?}", update.effects);
        // The last row: Reset This Page.
        for _ in 0..10 {
            press(&mut menu, Nav { down: true, ..Default::default() }, &mut at, &current);
        }
        press(&mut menu, Nav { accept: true, ..Default::default() }, &mut at, &current);
        assert_eq!(menu.settings, current.reset());
        assert!(menu.settings.enabled);
    }

    #[test]
    fn the_page_is_drawn_with_the_launchers_pictures() {
        let mut menu = menu(false, "drawn");
        let current = VrSettings::default();
        let mut at = Instant::now();
        menu.toggle(&current);
        let update = menu.update(Nav::default(), at, &current, SHAPE);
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
        // frame, beside the font, and the page draws with them.
        let font = egui::TextureId::default();
        let pictures: Vec<_> = frame.textures.set.iter().map(|(id, _)| *id).filter(|id| *id != font).collect();
        assert!(pictures.len() > 5, "{} pictures", pictures.len());
        let drawn = meshes.iter().filter(|m| m.texture_id != font && pictures.contains(&m.texture_id)).count();
        assert!(drawn > 3, "{drawn} meshes draw the look's pictures");
        at += Duration::from_millis(1);
        assert!(menu.update(Nav::default(), at, &current, SHAPE).frame.is_none(), "not drawn again before it is due");
    }
}
