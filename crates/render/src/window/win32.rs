//! The game's window on Windows: a plain Win32 window and its message loop.
//!
//! The guest thread posts a message when it queues a frame; the window procedure draws every
//! queued frame. Handling that in the window procedure (not only the message loop) keeps frames
//! flowing while Windows runs its own modal loop, such as when the window is being resized.

use super::*;
use crate::{placement, titlebar};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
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
/// Posted by [`focus_changed`] when the app was in use: settle what the game is held for.
const WM_SETTLE: u32 = WM_APP + 3;
/// Posted by the settings menu: put the window where the settings now say (see
/// [`App::place`]).
const WM_PLACE: u32 = WM_APP + 4;

/// The window: its handle.
pub(super) struct Window(HWND);

impl Window {
    /// Minimised: nothing is drawn in between.
    pub(super) fn minimised(&self) -> bool {
        unsafe { IsIconic(self.0) != 0 }
    }

    pub(super) fn set_title(&self, title: &str) {
        let title = wide(title);
        unsafe { SetWindowTextW(self.0, title.as_ptr()) };
    }

    /// The system's name for the monitor the window is on (for its HDR state).
    pub(super) fn monitor_device(&self) -> String {
        placement::monitor_of(self.0).as_ref().map(placement::device_name).unwrap_or_default()
    }

    /// The refresh rate of the monitor the window is on now.
    pub(super) fn refresh_rate(&self) -> Option<u32> {
        placement::monitor_of(self.0).as_ref().and_then(placement::refresh_rate)
    }
}

/// The window handle, for posting from the guest thread. Posting is thread-safe.
#[derive(Clone, Copy)]
pub(super) struct Target(HWND);
unsafe impl Send for Target {}
unsafe impl Sync for Target {}

/// Wakes the window's thread for `what`, as a message posted to the window.
pub(super) fn post(target: &Target, what: Wake) {
    let (message, wparam) = match what {
        Wake::Frames => (WM_FRAMES, 0),
        Wake::Exit(code) => (WM_EXIT, code as u32 as usize),
        Wake::Settle => (WM_SETTLE, 0),
        Wake::Place => (WM_PLACE, 0),
        Wake::Close => (WM_CLOSE, 0),
    };
    unsafe { PostMessageW(target.0, message, wparam, 0) };
}

/// Puts the desktop's display mode back if fullscreen changed it.
pub(super) fn leave_fullscreen() {
    placement::leave_fullscreen();
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn client_size(hwnd: HWND) -> (u32, u32) {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { GetClientRect(hwnd, &mut r) };
    ((r.right - r.left).max(0) as u32, (r.bottom - r.top).max(0) as u32)
}

/// [`App::place`] on Windows.
pub(super) fn place(app: &mut App) {
    let display = app.menu.settings.display.clone();
    let Some(monitor) = placement::chosen_monitor(&display) else { return };
    let hwnd = app.win.0;
    let cover = |r: RECT| unsafe {
        SetWindowPos(hwnd, std::ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
    };
    match app.shape {
        WindowShape::Covering => {
            cover(monitor.area);
            app.covers = Some(display.clone());
        }
        WindowShape::Fullscreen => match placement::switch_fullscreen(&monitor, &display) {
            Some(area) => {
                cover(area);
                app.covers = (!placement::is_fullscreen()).then(|| display.clone());
            }
            None => {
                cover(monitor.area);
                app.covers = (!placement::is_fullscreen()).then(|| display.clone());
            }
        },
        WindowShape::Framed => unsafe {
            if IsZoomed(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            // On the monitor first, so it is sized at that monitor's scale.
            if placement::monitor_of(hwnd).map(|m| placement::device_name(&m)) != Some(placement::device_name(&monitor)) {
                SetWindowPos(hwnd, std::ptr::null_mut(), monitor.work.left, monitor.work.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            // The settings' size is the picture's; the frame (and the title bar) go round it.
            let dpi = GetDpiForWindow(hwnd).max(96);
            let (w, h) = if titlebar::has_bar() {
                titlebar::window_size(dpi, display.width, display.height)
            } else {
                let mut r = RECT { left: 0, top: 0, right: display.width as i32, bottom: display.height as i32 };
                AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, 0, 0, dpi);
                (r.right - r.left, r.bottom - r.top)
            };
            let (w, h) = (w.min(monitor.work.right - monitor.work.left), h.min(monitor.work.bottom - monitor.work.top));
            let (x, y) = placement::centred(&monitor.work, w, h);
            SetWindowPos(hwnd, std::ptr::null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        },
    }
    eprintln!(
        "[window] put on {} at {}x{} ({:?}), as the settings menu now says",
        placement::device_name(&monitor),
        display.width,
        display.height,
        app.shape
    );
}

/// Whether the message being handled, for the left Ctrl key, is one Windows makes up: on a
/// keyboard with an AltGr key, it sends that for each press and release of AltGr, right before
/// AltGr's own (the right Alt) and at the same time. Nobody has touched Ctrl.
fn alt_gr_follows(hwnd: HWND) -> bool {
    let mut next: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: only looks at the next key message, which stays in the queue.
    unsafe {
        // Before looking: that makes the next message's time the one given here.
        let time = GetMessageTime() as u32;
        PeekMessageW(&mut next, hwnd, WM_KEYFIRST, WM_KEYLAST, PM_NOREMOVE) != 0
            && matches!(next.message, WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP)
            && (next.lParam >> 16) & 0xFF == 0x38
            && (next.lParam >> 24) & 1 != 0
            && next.time == time
    }
}

/// Keeps the screen on and the PC awake while the game is played (its window has the focus):
/// Windows counts the keyboard and the mouse as someone being there, but not a gamepad.
pub(super) fn keep_awake(playing: bool) {
    let needs = if playing { ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { 0 };
    // SAFETY: no preconditions; it holds for this thread, the window's, until the next call.
    unsafe { SetThreadExecutionState(ES_CONTINUOUS | needs) };
}

/// Keyboard, mouse and focus messages: passed to the input layer. `None` for other messages.
fn input_message(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    use sb4_settings::MouseButton;
    let mouse = |button: MouseButton, down: bool| {
        let held = mouse_input(button, down);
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
            if code == 0x1D && !extended && alt_gr_follows(hwnd) {
                return Some(0);
            }
            let key = sb4_input::scancode::key(code, extended);
            if let Some(key) = key {
                sb4_input::key(key, down);
            }
            // F2 opens and closes the settings menu (not when it repeats).
            if msg == WM_KEYDOWN && key == Some(sb4_settings::Key::F2) && (lparam >> 30) & 1 == 0 {
                with_app(|app| app.menu.toggle(app.vr.as_mut(), &app.renderer));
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
            let (x, y) = ((lparam & 0xFFFF) as i16 as i32, ((lparam >> 16) & 0xFFFF) as i16 as i32);
            let at = page_point(client_size(hwnd), x, y);
            menu_pointer(Pointer::Button { at, button: egui::PointerButton::Primary, down: msg == WM_LBUTTONDOWN });
            Some(0)
        }
        WM_MOUSEWHEEL => {
            // Notches of 120; turned away from the player is up.
            let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16 as f32 / 120.0;
            menu_pointer(Pointer::Wheel(-delta));
            Some(0)
        }
        WM_RBUTTONDOWN | WM_RBUTTONUP => {
            mouse(MouseButton::Right, msg == WM_RBUTTONDOWN);
            // In the settings menu a right click clears a binding.
            let (x, y) = ((lparam & 0xFFFF) as i16 as i32, ((lparam >> 16) & 0xFFFF) as i16 as i32);
            let at = page_point(client_size(hwnd), x, y);
            menu_pointer(Pointer::Button { at, button: egui::PointerButton::Secondary, down: msg == WM_RBUTTONDOWN });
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
            let size = client_size(hwnd);
            let p = picture_point(size, x, y);
            CURSOR.with(|c| c.set(Some(p)));
            sb4_input::cursor(Some(p));
            menu_pointer(Pointer::Moved(page_point(size, x, y)));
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
            menu_pointer(Pointer::Gone);
            Some(0)
        }
        // The game draws its own pointer over the picture (but not over the settings menu).
        WM_SETCURSOR if (lparam & 0xFFFF) as u32 == HTCLIENT => {
            if hides_cursor() {
                unsafe { SetCursor(std::ptr::null_mut()) };
                Some(1)
            } else {
                None
            }
        }
        WM_SETFOCUS => {
            focus_input(true);
            Some(0)
        }
        WM_KILLFOCUS => {
            focus_input(false);
            Some(0)
        }
        _ => None,
    }
}
unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(result) = input_message(hwnd, msg, wparam, lparam) {
        return result;
    }
    // A framed window's own title bar (with it, the game is drawn in `view_proc`'s window).
    if let Some(result) = titlebar::message(hwnd, msg, wparam, lparam) {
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
        // The desktop has another shape, or a monitor came or went: a window that covers one
        // covers it as it is now (or the primary one, if it has gone).
        WM_DISPLAYCHANGE => {
            let covers = with_app(|app| app.covers.clone()).flatten();
            if let Some(monitor) = covers.as_ref().and_then(placement::chosen_monitor) {
                let r = monitor.area;
                unsafe { SetWindowPos(hwnd, std::ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE) };
            }
            0
        }
        // Windows is shutting down or the player signing out, and ends the program after this: a
        // save being written is finished first.
        WM_ENDSESSION if wparam != 0 => shutdown(0),
        WM_SETTLE => {
            settle_now();
            0
        }
        WM_PLACE => {
            // Busy further up the stack (a message sent while the renderer works): again later.
            if with_app(App::place).is_none() && APP.with(|app| app.try_borrow_mut().is_err()) {
                unsafe { PostMessageW(hwnd, WM_PLACE, 0, 0) };
            }
            0
        }
        WM_EXIT => shutdown(wparam as u32 as i32),
        WM_CLOSE | WM_DESTROY => shutdown(0),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// The window the game is drawn in under a framed window's title bar (see [`titlebar`]). The
/// mouse is read here; the keyboard and focus stay with the main window.
unsafe extern "system" fn view_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if let Some(result) = input_message(hwnd, msg, wparam, lparam) {
        return result;
    }
    match msg {
        WM_SIZE => {
            let (w, h) = ((lparam & 0xFFFF) as u32, ((lparam >> 16) & 0xFFFF) as u32);
            with_app(|app| app.renderer.resize(w, h));
            0
        }
        WM_ERASEBKGND => 1,
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Opens the window: framed, borderless or fullscreen, on the monitor the settings choose.
pub(super) fn open(options: &Options) -> Result<Opened, String> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(std::ptr::null());
        let class_name = wide("SB4RecompWindow");
        // The program's own icon (resource 1, put in by the game's build script) for the taskbar
        // and Alt+Tab; none when the program was built without one.
        let icon = |side: i32| LoadImageW(instance, std::ptr::without_provenance(1), IMAGE_ICON, side, side, LR_SHARED);
        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: icon(GetSystemMetrics(SM_CXICON)),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: icon(GetSystemMetrics(SM_CXSMICON)),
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
        // A framed window gets the game's own title bar, drawn from its files; where they
        // cannot be read, Windows' own.
        let bar = match framed {
            true => titlebar::Art::load(&options.game_files).map_err(|e| eprintln!("[title bar] {e}; keeping Windows' own")).ok(),
            false => None,
        };
        let style = match (framed, bar.is_some()) {
            (true, true) => WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            (true, false) => WS_OVERLAPPEDWINDOW,
            (false, _) => WS_POPUP,
        };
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
        // What the renderer draws on: the window, or with the title bar, the window under it.
        let mut surface = hwnd;
        if framed {
            accent(hwnd);
            // The HD pack's copies of the bar's pictures follow when a thread has read them.
            let sharper = options.settings.hd_pack.clone().map(|pack| (options.game_files.clone(), pack));
            if let Some(art) = bar
                && let Some(view) = titlebar::install(hwnd, instance, art, Some(view_proc), sharper)
            {
                surface = view;
            }
            // The settings' size is the picture's, in pixels; the frame (and the title bar) go
            // round it.
            let dpi = GetDpiForWindow(hwnd).max(96);
            let (mut w, mut h) = if surface != hwnd {
                titlebar::window_size(dpi, display.width, display.height)
            } else {
                let mut r = RECT { left: 0, top: 0, right: display.width as i32, bottom: display.height as i32 };
                AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, 0, 0, dpi);
                (r.right - r.left, r.bottom - r.top)
            };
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
            // Started from a shortcut that says "minimised", it opens so: but the picture takes its
            // shape from the window.
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
        }
        let focused = GetForegroundWindow() == hwnd;
        let refresh_rate = monitor.as_ref().and_then(placement::refresh_rate);
        // HDR needs it on for the window's screen in Windows; "automatic" paper white is how
        // bright Windows shows its own windows there.
        let device = monitor.as_ref().map(|m| placement::device_name(m)).unwrap_or_default();
        let screen = sb4_look::hdr::screen(&device);
        Ok(Opened {
            win: Window(hwnd),
            target: Target(hwnd),
            surface: crate::gpu::WindowHandle::Win32 { hwnd: surface as isize, hinstance: instance as isize },
            size: client_size(surface),
            framed,
            shape: match (framed, display.window_mode) {
                (true, _) => WindowShape::Framed,
                (false, WindowMode::Fullscreen) => WindowShape::Fullscreen,
                (false, _) => WindowShape::Covering,
            },
            covers: (!framed && !placement::is_fullscreen()).then(|| options.display.clone()),
            refresh_rate,
            screen,
            focused,
        })
    }
}

/// Runs the window until it is closed, then exits the process: handles messages, and between
/// them draws frames between game frames while there are any to draw.
pub(super) fn run(display: Display) -> ! {
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    if display.vr {
        run_vr(msg);
    }
    // Waits for a game frame's turn: the system timer, kept at 1 ms, woke the loop up to 2
    // or 3 ms late (frames drawn as they come were then shown that much late); a timer of
    // high resolution wakes it within a fraction of one. (Null where Windows has none,
    // before Windows 10 1803: the system timer then.)
    let timer = unsafe {
        windows_sys::Win32::System::Threading::CreateWaitableTimerExW(
            std::ptr::null(),
            std::ptr::null(),
            windows_sys::Win32::System::Threading::CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
            windows_sys::Win32::System::Threading::TIMER_ALL_ACCESS,
        )
    };
    loop {
        let pumping = sb4_perf::timing();
        let began = Instant::now();
        // Input first: the game's frames come as posted messages, which Windows hands out
        // before input; and the tick has its turn at least every `MESSAGES_EVERY`.
        let mut cut = false;
        while unsafe { next_message(&mut msg) } {
            if msg.message == WM_QUIT {
                shutdown(0);
            }
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if began.elapsed() >= MESSAGES_EVERY {
                cut = true;
                break;
            }
        }
        // With the frames drawn from messages (`WM_FRAMES`) in it: long means a frame with
        // much to load, or the window system holding the thread up.
        sb4_perf::slow_over("window messages handled", pumping, Duration::from_millis(50));
        let ticking = sb4_perf::timing();
        let wait = with_app(App::tick).flatten();
        sb4_perf::slow_over("window tick", ticking, Duration::from_millis(50));
        // Messages left waiting: not waited for (they are not new to `WaitMessage`).
        if cut {
            continue;
        }
        match wait {
            // Frames waiting with no message to draw them by (see `App::draw_pending`):
            // never waited for.
            None if waiting() > 0 => wake(Wake::Frames),
            // Nothing to draw until the game's next frame, which comes as a message.
            None => unsafe {
                WaitMessage();
            },
            // (In units of 100 ns, negative: from now.)
            Some(wait)
                if wait >= Duration::from_millis(1)
                    && !timer.is_null()
                    && unsafe {
                        windows_sys::Win32::System::Threading::SetWaitableTimer(timer, &-((wait.as_nanos() / 100) as i64), 0, None, std::ptr::null(), 0)
                    } != 0 =>
            unsafe {
                MsgWaitForMultipleObjects(1, &timer, 0, u32::MAX, QS_ALLINPUT);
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

/// Takes the window thread's next message, input before the rest; false where there is none.
unsafe fn next_message(msg: &mut MSG) -> bool {
    unsafe {
        PeekMessageW(msg, std::ptr::null_mut(), 0, 0, PM_REMOVE | PM_QS_INPUT) != 0 || PeekMessageW(msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0
    }
}

/// VR: handles messages, and draws a frame each time the headset wants one (waiting on
/// the runtime sets the pace); while it shows nothing, waits for messages a little.
fn run_vr(mut msg: MSG) -> ! {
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
        // Quitting and failing release the app, so they come after it is let go.
        match with_app(App::vr_frame) {
            Some(VrStep::Drew) => {}
            Some(VrStep::Exit) => shutdown(0),
            Some(VrStep::Failed(e)) => fail(e),
            Some(VrStep::Idle) | None => unsafe {
                MsgWaitForMultipleObjects(0, std::ptr::null(), 0, 10, QS_ALLINPUT);
            },
        }
    }
}

/// The launcher's look: rounded corners and a one-pixel edge in the blue of the title bar's sky.
/// Windows before 11 ignores both and keeps its own frame.
fn accent(hwnd: HWND) {
    let corner = DWMWCP_ROUND;
    // COLORREF: 0x00BBGGRR.
    let [r, g, b, _] = sb4_look::ui::color::WINDOW_EDGE.to_array();
    let border = u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16;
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
