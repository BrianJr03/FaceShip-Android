//! A plain Win32 window and message loop.
//!
//! The guest thread posts a message when it queues a frame; the window procedure draws every
//! queued frame. Handling that in the window procedure (not only the message loop) keeps frames
//! flowing while Windows runs its own modal loop, such as when the window is being resized.
//!
//! Between game frames the message loop draws frames of its own (see [`crate::interpolate`]):
//! the latest game frame, its transforms blended from the frame before by how far the time has
//! come towards the next one. A game frame is shown in full one game frame after it starts to
//! be drawn, so the picture runs that much behind the game. It starts at a steady time before
//! the console would show it, not when it comes: the game finishes some frames sooner than
//! others, and the console's display, not the game, sets the pace it is seen at. They are drawn
//! as fast as the screen takes them (vsync: also capped just above the refresh rate, as some
//! drivers present faster), or up to the frame-rate cap, or as fast as they can be.

use crate::interpolate::Pairing;
use crate::overlay::Overlay;
use crate::renderer::Renderer;
use crate::{Options, QUEUE, placement};
use sb4_gx::frame::Blocks;
use sb4_gx::{Command, Frame, FrameSink};
use sb4_settings::{FramerateCap, WindowMode};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// The cursor left the client area (requested with `TrackMouseEvent`).
const WM_MOUSELEAVE: u32 = 0x02A3;

/// Posted by the guest thread: frames are waiting.
const WM_FRAMES: u32 = WM_APP + 1;
/// Posted by [`exit`]: shut down with exit code `wparam`.
const WM_EXIT: u32 = WM_APP + 2;

struct App {
    renderer: Renderer,
    frames: Receiver<Frame>,
    hwnd: HWND,
    title: String,
    /// Frames shown since `since`, for the title's frame rate.
    shown: u32,
    /// Development aid (`SB4_GX_TIMING`): when a frame was last shown, and the times between
    /// frames, in milliseconds, since they were last reported.
    intervals: Option<(Instant, Vec<f32>)>,
    since: Instant,
    pace: Pace,
}

/// The game frames being drawn between, and when.
struct Pace {
    /// Draw frames between the game's own.
    interpolate: bool,
    /// The least time between two frames drawn between the game's own (the frame-rate cap).
    min_interval: Option<Duration>,
    /// The game frame before the one being shown, the one being shown, and how their draws pair.
    before: Option<Frame>,
    current: Option<Frame>,
    pairing: Option<Pairing>,
    /// When drawing towards `current` started, and the time between it and the frame before
    /// (the console's, or a running average), in seconds.
    arrived: Instant,
    period: f64,
    /// When the console would show `current`.
    current_due: Option<Instant>,
    /// A game frame that came before its time to start (see [`Pace::start_time`]): the frame,
    /// that time and when it came.
    held: Option<(Frame, Instant, Instant)>,
    /// How long before the console would show them the latest game frames came, in seconds
    /// (negative: after).
    leads: VecDeque<f64>,
    /// `current` has been shown in full: nothing to draw until the next game frame.
    settled: bool,
    /// `current` was last drawn as the game made it (shown or not), not blended: its
    /// framebuffer copies are then the game's own, for the next game frame to read.
    exact: bool,
    /// `current` has been drawn at all, blended or not.
    drawn: bool,
    /// Development aid: draw each game frame once, this share of the way from the one before.
    fixed: Option<f32>,
    /// The last frame received was not shown: a game frame cut in two. Its second part cannot
    /// be drawn again on its own.
    split: bool,
    /// When the frame-rate cap next lets a frame be shown.
    next_show: Instant,
    extra: Vec<u32>,
    blocks: Vec<Blocks>,
}

impl Pace {
    /// When to start drawing towards `frame`, which came at `received`: as long before the
    /// console would show it as nearly all the latest frames came, so that the game finishing
    /// some frames sooner than others does not make the picture move unevenly; at once if it
    /// came later than that.
    fn start_time(&mut self, frame: &Frame, received: Instant) -> Instant {
        let (Some(due), None) = (frame.due, self.fixed) else { return received };
        let lead = match due.checked_duration_since(received) {
            Some(early) => early.as_secs_f64(),
            None => -received.duration_since(due).as_secs_f64(),
        };
        if self.leads.len() >= LEAD_SAMPLES {
            self.leads.pop_front();
        }
        self.leads.push_back(lead);
        let mut sorted: Vec<f64> = self.leads.iter().copied().collect();
        sorted.sort_by(f64::total_cmp);
        let usual = sorted[((sorted.len() - 1) as f64 * LEAD_SHARE) as usize].clamp(-MAX_PERIOD, MAX_PERIOD);
        let start = if usual >= 0.0 { due.checked_sub(Duration::from_secs_f64(usual)) } else { Some(due + Duration::from_secs_f64(-usual)) };
        start.map_or(received, |s| s.max(received))
    }

    /// A frame was shown: the next may be one interval of the cap after this one was due, so
    /// waking a little late does not lower the frame rate; after a stall it starts afresh.
    fn shown_now(&mut self) {
        let Some(min) = self.min_interval else { return };
        let now = Instant::now();
        let next = self.next_show + min;
        self.next_show = if next + min < now { now + min } else { next };
    }
}

/// The time between game frames is taken to be within these, in seconds.
const MIN_PERIOD: f64 = 1.0 / 120.0;
const MAX_PERIOD: f64 = 1.0 / 20.0;

/// With vsync, frames are capped this much above the refresh rate.
const VSYNC_MARGIN: f64 = 1.02;

/// The time between game frames to start from: the console's 60 a second.
const GAME_PERIOD: f64 = 1.0 / 60.0;

/// Game frames start this share of the latest ones later than they came (see
/// [`Pace::start_time`]), counting this many.
const LEAD_SHARE: f64 = 0.05;
const LEAD_SAMPLES: usize = 120;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// The window handle, for posting from the guest thread. Posting is thread-safe.
struct PostTarget(HWND);
unsafe impl Send for PostTarget {}
unsafe impl Sync for PostTarget {}

/// The window, and the thread that owns it, once it exists.
static WINDOW: OnceLock<(PostTarget, std::thread::ThreadId)> = OnceLock::new();

/// The picture's aspect ratio, once the window exists.
static PICTURE_ASPECT: OnceLock<f64> = OnceLock::new();

/// Ends the process with `code` after the renderer has finished with the GPU and released
/// it. Exiting while another thread is inside the Vulkan driver can leave the process unable
/// to terminate, so other threads hand the exit to the window thread.
pub fn exit(code: i32) -> ! {
    match WINDOW.get() {
        Some((target, thread)) if *thread != std::thread::current().id() => {
            unsafe { PostMessageW(target.0, WM_EXIT, code as u32 as usize, 0) };
            loop {
                std::thread::park();
            }
        }
        Some(_) => shutdown(code),
        None => std::process::exit(code),
    }
}

/// On the window thread: release the renderer, then exit.
fn shutdown(code: i32) -> ! {
    sb4_input::rumble(false);
    placement::leave_fullscreen();
    let app = APP.with(|app| app.try_borrow_mut().ok().and_then(|mut a| a.take()));
    drop(app);
    std::process::exit(code);
}

pub struct Display {
    hwnd: HWND,
    aspect: f64,
    refresh_rate: Option<u32>,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn fail(message: String) -> ! {
    eprintln!("error: {message}");
    exit(1);
}

fn client_size(hwnd: HWND) -> (u32, u32) {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { GetClientRect(hwnd, &mut r) };
    ((r.right - r.left).max(0) as u32, (r.bottom - r.top).max(0) as u32)
}

fn shows(frame: &Frame) -> bool {
    frame.commands.iter().any(|c| matches!(c, Command::Present { .. }))
}

impl App {
    /// Draws every frame the game has queued whose turn has come, at least once each, in order, and shows it if
    /// the frame-rate cap lets it be shown now (or, between game frames, at the next tick).
    fn draw_pending(&mut self) {
        loop {
            let (frame, start, received) = match self.pace.held.take() {
                Some(held) => held,
                None => match self.frames.try_recv() {
                    Ok(frame) => {
                        let received = Instant::now();
                        let start = self.pace.start_time(&frame, received);
                        (frame, start, received)
                    }
                    Err(_) => break,
                },
            };
            // Until it is time to start towards the next frame, the one shown now goes on; not in
            // a modal loop (moving, sizing, a menu), where nothing would take it when its time
            // came, nor minimised, where nothing is drawn in between.
            let pace = &self.pace;
            let modal = MODAL.with(|m| m.get());
            let minimised = unsafe { IsIconic(self.hwnd) } != 0;
            if pace.interpolate && pace.current.is_some() && !pace.split && !modal && !minimised && shows(&frame) && start > Instant::now() {
                self.pace.held = Some((frame, start, received));
                break;
            }
            // The frame before is drawn as the game made it before the next, shown or not: the
            // next may read its framebuffer copies, unless it cannot (see `exact::needed`).
            let needed = || !self.pace.drawn || self.pace.current.as_ref().is_some_and(|current| crate::exact::needed(current, &frame));
            if !self.pace.exact && needed() {
                self.draw_current(false);
            }
            let pace = &mut self.pace;
            if !pace.interpolate || !shows(&frame) || pace.split {
                self.renderer.log_arrival(&frame, received, Duration::ZERO);
                let pace = &mut self.pace;
                pace.split = !shows(&frame) && !frame.commands.is_empty();
                (pace.before, pace.current, pace.pairing) = (None, None, None);
                pace.current_due = None;
                let show = self.due().is_none();
                self.draw(&frame, show);
                continue;
            }
            pace.before = pace.current.take();
            if pace.before.is_some() {
                let shown_apart = match (frame.due, pace.current_due) {
                    (Some(due), Some(before)) => due.checked_duration_since(before).map(|d| d.as_secs_f64()),
                    _ => None,
                };
                match shown_apart {
                    // The console shows them this far apart: the frames between go at its pace.
                    Some(gap) if gap > 0.0 && gap < MAX_PERIOD => pace.period = gap.max(MIN_PERIOD),
                    // A stall (loading) says nothing about the game's pace, and frames that come
                    // together after one say little.
                    _ => {
                        let gap = start.saturating_duration_since(pace.arrived).as_secs_f64();
                        if gap < MAX_PERIOD {
                            pace.period = 0.9 * pace.period + 0.1 * gap.clamp(MIN_PERIOD, MAX_PERIOD);
                        }
                    }
                }
            }
            pace.current_due = frame.due;
            // The camera's movement carries over from the pairing before, for things with no partner.
            let camera = pace.pairing.take().filter(|p| !p.cut).and_then(|p| p.camera);
            let pairing = Instant::now();
            pace.pairing = pace.before.as_ref().map(|before| Pairing::new(before, &frame, camera.as_ref()));
            self.renderer.log_arrival(&frame, received, pairing.elapsed());
            let pace = &mut self.pace;
            pace.current = Some(frame);
            pace.arrived = start;
            pace.settled = false;
            pace.exact = false;
            pace.drawn = false;
            if self.due().is_none() {
                self.draw_current(true);
            }
        }
        self.update_title();
    }

    /// How long until the frame-rate cap lets the next frame be shown, if it does not yet.
    fn due(&self) -> Option<Duration> {
        self.pace.min_interval?;
        self.pace.next_show.checked_duration_since(Instant::now()).filter(|wait| !wait.is_zero())
    }

    /// Draws the game frame being shown, as far towards it from the one before as the time
    /// says, and shows it if `show`; if not, it is drawn as it is (only so that it is drawn).
    fn draw_current(&mut self, show: bool) {
        if self.pace.current.is_none() {
            return;
        }
        if show {
            self.pace.shown_now();
        }
        let pace = &mut self.pace;
        let Some(current) = pace.current.as_ref() else { return };
        pace.drawn = true;
        if !show {
            pace.exact = true;
            if let Err(e) = self.renderer.render_blended(current, None, false) {
                fail(format!("rendering: {e}"));
            }
            return;
        }
        let t = match (&pace.before, &pace.pairing, pace.fixed) {
            (Some(_), Some(p), Some(t)) if !p.cut => t.min(0.999),
            (_, _, Some(_)) => 1.0,
            (Some(_), Some(p), None) if !p.cut => (pace.arrived.elapsed().as_secs_f64() / pace.period).min(1.0) as f32,
            _ => 1.0,
        };
        // A fixed share draws the frame once.
        pace.settled = pace.fixed.is_some();
        pace.exact = t >= 1.0;
        let result = if t < 1.0 {
            let (Some(before), Some(pairing)) = (&pace.before, &pace.pairing) else { return };
            let blending = Instant::now();
            pairing.blend(before, current, t, &mut pace.extra, &mut pace.blocks);
            self.renderer.log_blend(blending.elapsed(), t);
            self.renderer.render_blended(current, Some((&pace.extra, &pace.blocks)), true)
        } else {
            pace.settled = true;
            self.renderer.render(current)
        };
        if let Err(e) = result {
            fail(format!("rendering: {e}"));
        }
        self.count_shown();
    }

    /// Draws a game frame as it is, and shows it if `show`.
    fn draw(&mut self, frame: &Frame, show: bool) {
        if let Err(e) = self.renderer.render_blended(frame, None, show) {
            fail(format!("rendering: {e}"));
        }
        if show && shows(frame) {
            self.count_shown();
            self.pace.shown_now();
        }
    }

    /// Draws the next frame between game frames if one is due. Returns how long to wait for
    /// the one after, or `None` if there is nothing to draw until the next game frame.
    fn tick(&mut self) -> Option<Duration> {
        if unsafe { IsIconic(self.hwnd) } != 0 {
            return None;
        }
        // The game frame waiting for its turn, if there is one, ends the wait for anything else.
        let turn = self.pace.held.as_ref().map(|(_, start, _)| start.saturating_duration_since(Instant::now()));
        if turn.is_some_and(|wait| wait.is_zero()) {
            self.draw_pending();
            return Some(Duration::ZERO);
        }
        if self.pace.current.is_none() || self.pace.settled {
            return turn;
        }
        if let Some(wait) = self.due() {
            return Some(turn.map_or(wait, |turn| wait.min(turn)));
        }
        self.draw_current(true);
        self.update_title();
        Some(Duration::ZERO)
    }

    fn count_shown(&mut self) {
        self.shown += 1;
        if let Some((last, times)) = &mut self.intervals {
            times.push(last.elapsed().as_secs_f32() * 1000.0);
            *last = Instant::now();
        }
    }

    fn update_title(&mut self) {
        let elapsed = self.since.elapsed();
        if elapsed >= Duration::from_secs(1) {
            if let Some((_, times)) = &mut self.intervals
                && !times.is_empty()
            {
                times.sort_by(f32::total_cmp);
                eprintln!(
                    "[frame-timing] {} frames shown in {:.2} s, 1% low {:.0} fps, slowest {:.1} ms",
                    times.len(),
                    elapsed.as_secs_f64(),
                    sb4_perf::stats::low_fps(times, 0.01),
                    times[times.len() - 1]
                );
                times.clear();
            }
            let fps = self.shown as f64 / elapsed.as_secs_f64();
            let title = wide(&format!("{} - {fps:.0} fps - Vulkan on {}", self.title, self.renderer.device_name()));
            unsafe { SetWindowTextW(self.hwnd, title.as_ptr()) };
            self.shown = 0;
            self.since = Instant::now();
        }
    }
}

/// Runs `f` on the app unless it is already in use further up the stack (a message sent
/// while the renderer is busy).
fn with_app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|app| app.try_borrow_mut().ok().and_then(|mut app| app.as_mut().map(f)))
}

thread_local! {
    /// The cursor in picture coordinates while it is over the window.
    static CURSOR: std::cell::Cell<Option<[f32; 2]>> = const { std::cell::Cell::new(None) };
    /// Mouse buttons held (for capturing the mouse while any is down).
    static MOUSE_HELD: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    /// A leave notification has been requested for the cursor.
    static TRACKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Windows runs a modal loop of its own (moving or sizing the window, a menu): the message
    /// loop's ticks do not run.
    static MODAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Client-area pixel → picture coordinates (x right, y down, -1 to 1 across the picture).
fn picture_point(hwnd: HWND, x: i32, y: i32) -> [f32; 2] {
    let (w, h) = client_size(hwnd);
    let aspect = PICTURE_ASPECT.get().copied().unwrap_or(16.0 / 9.0);
    let (x0, y0, x1, y1) = crate::renderer::letterbox(w, h, aspect);
    let nx = ((x as f32 + 0.5) - x0 as f32) / (x1 - x0).max(1) as f32 * 2.0 - 1.0;
    let ny = ((y as f32 + 0.5) - y0 as f32) / (y1 - y0).max(1) as f32 * 2.0 - 1.0;
    [nx, ny]
}

fn inside(p: [f32; 2]) -> bool {
    p.iter().all(|v| (-1.0..=1.0).contains(v))
}

/// Keyboard, mouse and focus messages: passed to the input layer. `None` for other messages.
fn input_message(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    use sb4_settings::MouseButton;
    let mouse = |button: MouseButton, down: bool| {
        sb4_input::mouse_button(button, down);
        let bit = 1u8 << MouseButton::ALL.iter().position(|&b| b == button).unwrap_or(0);
        let held = MOUSE_HELD.with(|m| {
            let v = if down { m.get() | bit } else { m.get() & !bit };
            m.set(v);
            v
        });
        // Keep receiving the release when it happens outside the window.
        unsafe {
            if down {
                SetCapture(hwnd);
            } else if held == 0 {
                ReleaseCapture();
            }
        }
    };
    match msg {
        WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP => {
            let code = ((lparam >> 16) & 0xFF) as u8;
            let extended = (lparam >> 24) & 1 != 0;
            let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let key = sb4_input::scancode::key(code, extended);
            if let Some(key) = key {
                sb4_input::key(key, down);
            }
            // F3 steps the performance overlay through off, on and dev (not when it repeats).
            if msg == WM_KEYDOWN && key == Some(sb4_settings::Key::F3) && (lparam >> 30) & 1 == 0 {
                with_app(|app| {
                    let next = app.renderer.overlay_mode().next();
                    app.renderer.set_overlay(next);
                    eprintln!("[render] performance overlay: {}", next.name());
                });
            }
            // Alt+F4 still closes the window; other Alt combinations must not open the
            // window menu, which would pause input.
            if msg == WM_SYSKEYDOWN && key == Some(sb4_settings::Key::F4) {
                return None;
            }
            Some(0)
        }
        WM_SYSCHAR => Some(0),
        WM_LBUTTONDOWN | WM_LBUTTONUP => {
            mouse(MouseButton::Left, msg == WM_LBUTTONDOWN);
            Some(0)
        }
        WM_RBUTTONDOWN | WM_RBUTTONUP => {
            mouse(MouseButton::Right, msg == WM_RBUTTONDOWN);
            Some(0)
        }
        WM_MBUTTONDOWN | WM_MBUTTONUP => {
            mouse(MouseButton::Middle, msg == WM_MBUTTONDOWN);
            Some(0)
        }
        WM_XBUTTONDOWN | WM_XBUTTONUP => {
            let button = if (wparam >> 16) & 0xFFFF == 1 { MouseButton::Extra1 } else { MouseButton::Extra2 };
            mouse(button, msg == WM_XBUTTONDOWN);
            Some(1)
        }
        WM_MOUSEMOVE => {
            let (x, y) = ((lparam & 0xFFFF) as i16 as i32, ((lparam >> 16) & 0xFFFF) as i16 as i32);
            let p = picture_point(hwnd, x, y);
            CURSOR.with(|c| c.set(Some(p)));
            sb4_input::cursor(Some(p));
            if !TRACKING.with(|t| t.replace(true)) {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe { TrackMouseEvent(&mut track) };
            }
            Some(0)
        }
        WM_MOUSELEAVE => {
            TRACKING.with(|t| t.set(false));
            CURSOR.with(|c| c.set(None));
            sb4_input::cursor(None);
            Some(0)
        }
        // The game draws its own pointer over the picture.
        WM_SETCURSOR if (lparam & 0xFFFF) as u32 == HTCLIENT => {
            if sb4_input::mouse_points() && CURSOR.with(|c| c.get()).is_some_and(inside) {
                unsafe { SetCursor(std::ptr::null_mut()) };
                Some(1)
            } else {
                None
            }
        }
        WM_SETFOCUS => {
            sb4_input::focus(true);
            Some(0)
        }
        WM_KILLFOCUS => {
            sb4_input::focus(false);
            MOUSE_HELD.with(|m| m.set(0));
            Some(0)
        }
        _ => None,
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(result) = input_message(hwnd, msg, wparam, lparam) {
        return result;
    }
    match msg {
        WM_FRAMES => {
            with_app(App::draw_pending);
            0
        }
        // Drawing between game frames waits for messages; a resize's modal loop does not let
        // that loop run, so it shows the game's own frames only until it ends.
        WM_SIZE => {
            let (w, h) = ((lparam & 0xFFFF) as u32, ((lparam >> 16) & 0xFFFF) as u32);
            with_app(|app| app.renderer.resize(w, h));
            0
        }
        WM_ERASEBKGND => 1,
        WM_ENTERSIZEMOVE | WM_ENTERMENULOOP => {
            MODAL.with(|m| m.set(true));
            with_app(App::draw_pending);
            0
        }
        WM_EXITSIZEMOVE | WM_EXITMENULOOP => {
            MODAL.with(|m| m.set(false));
            0
        }
        // Fullscreen gives the desktop its display mode back while the game is in the
        // background, and takes its own again on return.
        WM_ACTIVATEAPP if placement::is_fullscreen() => {
            let active = wparam != 0;
            unsafe {
                if active {
                    if let Some(r) = placement::fullscreen_active(true) {
                        ShowWindow(hwnd, SW_RESTORE);
                        SetWindowPos(hwnd, HWND_TOP, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_SHOWWINDOW);
                    }
                } else {
                    ShowWindow(hwnd, SW_MINIMIZE);
                    placement::fullscreen_active(false);
                }
            }
            0
        }
        WM_EXIT => shutdown(wparam as u32 as i32),
        WM_CLOSE | WM_DESTROY => shutdown(0),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub fn create(options: Options) -> Result<(Display, FrameSink), String> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(std::ptr::null());
        let class_name = wide("SB4RecompWindow");
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: std::ptr::null_mut(),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        if RegisterClassExW(&class) == 0 {
            return Err("register the window class".into());
        }
        let title = wide(&options.title);
        // The monitor, then the window: framed at the settings' size in the middle of the
        // monitor's work area, or covering the whole monitor (borderless), or covering it with
        // its display mode switched to the settings' resolution (fullscreen).
        let display = &options.display;
        let monitor = placement::chosen_monitor(display);
        let mut mode = display.window_mode;
        let mut area = monitor.as_ref().map(|m| m.area);
        if mode == WindowMode::Fullscreen {
            match monitor.as_ref().and_then(|m| placement::enter_fullscreen(m, display)) {
                Some(changed) => area = Some(changed),
                None => mode = WindowMode::Borderless,
            }
        }
        let framed = mode == WindowMode::Windowed || area.is_none();
        let style = if framed { WS_OVERLAPPEDWINDOW } else { WS_POPUP };
        // A framed window opens on its monitor first, so it is sized at that monitor's scale.
        let start = match (framed, area, monitor.as_ref()) {
            (false, Some(a), _) => (a.left, a.top, a.right - a.left, a.bottom - a.top),
            (true, _, Some(m)) => (m.work.left, m.work.top, 640, 480),
            _ => (CW_USEDEFAULT, CW_USEDEFAULT, 1280, 720),
        };
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            style,
            start.0,
            start.1,
            start.2,
            start.3,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            placement::leave_fullscreen();
            return Err("create the window".into());
        }
        if framed {
            accent(hwnd);
            // The settings' size is the client area, in pixels; the frame goes round it.
            let dpi = GetDpiForWindow(hwnd).max(96);
            let mut r = RECT { left: 0, top: 0, right: display.width as i32, bottom: display.height as i32 };
            AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, 0, 0, dpi);
            let (mut w, mut h) = (r.right - r.left, r.bottom - r.top);
            match monitor.as_ref() {
                Some(m) => {
                    w = w.min(m.work.right - m.work.left);
                    h = h.min(m.work.bottom - m.work.top);
                    let (x, y) = placement::centred(&m.work, w, h);
                    SetWindowPos(hwnd, std::ptr::null_mut(), x, y, w, h, SWP_NOZORDER);
                }
                None => {
                    SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER);
                }
            }
        }
        if options.background {
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SetWindowPos(hwnd, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        } else {
            ShowWindow(hwnd, SW_SHOW);
        }
        let refresh_rate = monitor.as_ref().and_then(placement::refresh_rate);

        let size = client_size(hwnd);
        let mut settings = options.settings.clone();
        settings.covers_monitor = !framed;
        if options.aspect_from_window && size.0 > 0 && size.1 > 0 {
            settings.aspect = f64::from(size.0) / f64::from(size.1);
        }
        let aspect = settings.aspect;
        let _ = PICTURE_ASPECT.set(aspect);
        let limit = match settings.frame_cap {
            FramerateCap::Uncapped => None,
            FramerateCap::Monitor => refresh_rate.map(|hz| hz as f64),
            FramerateCap::Custom => Some(f64::from(settings.frame_cap_custom.max(1))),
        };
        // With vsync, no more frames than the screen shows, even where the driver presents
        // faster (a driver setting can override vsync): a little over the refresh rate, so
        // that where vsync holds, it sets the pace.
        let limit = match (settings.vsync, refresh_rate) {
            (true, Some(hz)) => {
                let screen = f64::from(hz) * VSYNC_MARGIN;
                Some(limit.map_or(screen, |cap| cap.min(screen)))
            }
            _ => limit,
        };
        let intervals = std::env::var_os("SB4_GX_TIMING").map(|_| (Instant::now(), Vec::new()));
        let pace = Pace {
            // Dumped frames are the game's own, unless asked to be blended.
            interpolate: settings.dump.as_ref().map_or(settings.interpolate, |d| d.blend.is_some()),
            min_interval: limit.map(|fps| Duration::from_secs_f64(1.0 / fps)),
            before: None,
            current: None,
            pairing: None,
            arrived: Instant::now(),
            period: GAME_PERIOD,
            current_due: None,
            held: None,
            leads: VecDeque::with_capacity(LEAD_SAMPLES),
            settled: true,
            exact: true,
            drawn: true,
            fixed: settings.dump.as_ref().and_then(|d| d.blend),
            split: false,
            next_show: Instant::now(),
            extra: Vec::new(),
            blocks: Vec::new(),
        };
        let overlay = Overlay::new(options.game_files.clone(), options.overlay, refresh_rate);
        let renderer = Renderer::new(hwnd as isize, instance as isize, size, options.validation, settings, overlay)?;
        let (tx, rx) = sync_channel::<Frame>(QUEUE);
        APP.with(|app| {
            *app.borrow_mut() =
                Some(App { renderer, frames: rx, hwnd, title: options.title.clone(), shown: 0, intervals, since: Instant::now(), pace })
        });

        let _ = WINDOW.set((PostTarget(hwnd), std::thread::current().id()));
        let target = PostTarget(hwnd);
        let mut handover = sb4_perf::Handover::default();
        let sink: FrameSink = Box::new(move |frame| {
            let target = &target;
            let shown = sb4_perf::enabled() && shows(&frame);
            handover.begin();
            if tx.send(frame).is_ok() {
                PostMessageW(target.0, WM_FRAMES, 0, 0);
            }
            handover.end(shown);
        });
        Ok((Display { hwnd, aspect, refresh_rate }, sink))
    }
}

impl Display {
    /// The picture's aspect ratio, width over height.
    pub fn aspect(&self) -> f64 {
        self.aspect
    }

    /// The refresh rate of the monitor the window opened on, in Hz, if the system says.
    pub fn refresh_rate(&self) -> Option<u32> {
        self.refresh_rate
    }

    /// Runs the window until it is closed, then exits the process: handles messages, and
    /// between them draws frames between game frames while there are any to draw.
    pub fn run(self) -> ! {
        let _ = self.hwnd;
        let mut msg: MSG = unsafe { std::mem::zeroed() };
        loop {
            while unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
                if msg.message == WM_QUIT {
                    shutdown(0);
                }
                unsafe {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            match with_app(App::tick).flatten() {
                // Nothing to draw until the game's next frame, which comes as a message.
                None => unsafe {
                    WaitMessage();
                },
                Some(wait) if wait >= Duration::from_millis(1) => unsafe {
                    // The host keeps the system timer at 1 ms, so this wakes close to on time;
                    // the rest is waited out by the loop itself.
                    MsgWaitForMultipleObjects(0, std::ptr::null(), 0, wait.as_millis() as u32, QS_ALLINPUT);
                },
                Some(wait) if !wait.is_zero() => std::thread::yield_now(),
                Some(_) => {}
            }
        }
    }
}

/// The launcher's look: rounded corners and a one-pixel edge in its orange (the launcher's
/// `ui::color::ORANGE`, 255 140 26). Windows before 11 ignores both and keeps its own frame.
fn accent(hwnd: HWND) {
    let corner = DWMWCP_ROUND;
    // COLORREF: 0x00BBGGRR.
    let border: u32 = 255 | 140 << 8 | 26 << 16;
    // SAFETY: `hwnd` is this window's live handle; each attribute is passed with its own size.
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as _,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as _,
            &border as *const _ as *const _,
            std::mem::size_of_val(&border) as u32,
        );
    }
}
