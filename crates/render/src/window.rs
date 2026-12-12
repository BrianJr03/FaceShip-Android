//! A plain Win32 window and message loop.
//!
//! The guest thread posts a message when it queues a frame; the window procedure draws every
//! queued frame. Handling that in the window procedure (not only the message loop) keeps frames
//! flowing while Windows runs its own modal loop, such as when the window is being resized.

use crate::renderer::Renderer;
use crate::{Options, QUEUE};
use sb4_gx::{Command, Frame, FrameSink};
use std::cell::RefCell;
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext};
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
    since: Instant,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// The window handle, for posting from the guest thread. Posting is thread-safe.
struct PostTarget(HWND);
unsafe impl Send for PostTarget {}
unsafe impl Sync for PostTarget {}

/// The window, and the thread that owns it, once it exists.
static WINDOW: OnceLock<(PostTarget, std::thread::ThreadId)> = OnceLock::new();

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
    let app = APP.with(|app| app.try_borrow_mut().ok().and_then(|mut a| a.take()));
    drop(app);
    std::process::exit(code);
}

pub struct Display {
    hwnd: HWND,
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

impl App {
    fn draw_pending(&mut self) {
        while let Ok(frame) = self.frames.try_recv() {
            if let Err(e) = self.renderer.render(&frame) {
                fail(format!("rendering: {e}"));
            }
            if frame.commands.iter().any(|c| matches!(c, Command::Present { .. })) {
                self.shown += 1;
            }
        }
        let elapsed = self.since.elapsed();
        if elapsed >= Duration::from_secs(1) {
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
fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|app| {
        if let Ok(mut app) = app.try_borrow_mut() {
            if let Some(app) = app.as_mut() {
                f(app);
            }
        }
    });
}

thread_local! {
    /// The cursor in picture coordinates while it is over the window.
    static CURSOR: std::cell::Cell<Option<[f32; 2]>> = const { std::cell::Cell::new(None) };
    /// Mouse buttons held (for capturing the mouse while any is down).
    static MOUSE_HELD: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    /// A leave notification has been requested for the cursor.
    static TRACKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Client-area pixel → picture coordinates (x right, y down, -1 to 1 across the 16:9 picture).
fn picture_point(hwnd: HWND, x: i32, y: i32) -> [f32; 2] {
    let (w, h) = client_size(hwnd);
    let (x0, y0, x1, y1) = crate::renderer::letterbox(w, h);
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
        WM_SIZE => {
            let (w, h) = ((lparam & 0xFFFF) as u32, ((lparam >> 16) & 0xFFFF) as u32);
            with_app(|app| app.renderer.resize(w, h));
            0
        }
        WM_ERASEBKGND => 1,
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
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1280,
            720,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return Err("create the window".into());
        }
        accent(hwnd);
        // 1280×720 of client area at the monitor's scale.
        let dpi = GetDpiForWindow(hwnd).max(96);
        let mut r = RECT { left: 0, top: 0, right: (1280 * dpi / 96) as i32, bottom: (720 * dpi / 96) as i32 };
        AdjustWindowRectEx(&mut r, WS_OVERLAPPEDWINDOW, 0, 0);
        SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, r.right - r.left, r.bottom - r.top, SWP_NOMOVE | SWP_NOZORDER);
        ShowWindow(hwnd, SW_SHOW);

        let renderer = Renderer::new(hwnd as isize, instance as isize, client_size(hwnd), options.validation, options.settings.clone())?;
        let (tx, rx) = sync_channel::<Frame>(QUEUE);
        APP.with(|app| {
            *app.borrow_mut() = Some(App { renderer, frames: rx, hwnd, title: options.title.clone(), shown: 0, since: Instant::now() })
        });

        let _ = WINDOW.set((PostTarget(hwnd), std::thread::current().id()));
        let target = PostTarget(hwnd);
        let sink: FrameSink = Box::new(move |frame| {
            let target = &target;
            if tx.send(frame).is_ok() {
                PostMessageW(target.0, WM_FRAMES, 0, 0);
            }
        });
        Ok((Display { hwnd }, sink))
    }
}

impl Display {
    /// Runs the window until it is closed, then exits the process.
    pub fn run(self) -> ! {
        let _ = self.hwnd;
        let mut msg: MSG = unsafe { std::mem::zeroed() };
        loop {
            let got = unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) };
            if got <= 0 {
                shutdown(0);
            }
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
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
