//! The game's window on Linux: SDL 3's, on Wayland or X11, whichever the desktop runs and SDL
//! takes (`SDL_VIDEO_DRIVER` chooses). The surface Vulkan draws on is made from the window's
//! own Wayland surface or X11 window; SDL draws nothing.
//!
//! Other threads wake the window's thread with an event of the game's own (pushing an event is
//! the one thing SDL lets any thread do): the guest thread when it queues a frame, `exit` and
//! the settings menu's changes. Everything else is SDL's events, taken on this thread only.
//!
//! A framed window has the desktop's own frame and title bar (Windows has the game's own
//! title bar). Borderless covers the chosen monitor as SDL's desktop fullscreen; fullscreen
//! switches the monitor to the settings' mode, where the desktop allows it (Wayland's
//! compositors scale a mode they do not switch to).

use super::*;
use sb4_sdl::{DisplayMode, Rect};
use std::cell::Cell;
use std::ffi::{CString, c_char, c_int, c_void};
use std::sync::atomic::AtomicPtr;

/// SDL's `SDL_Window`, only ever held by pointer.
type SdlWindow = *mut c_void;

/// `SDL_WindowFlags` used.
const FULLSCREEN: u64 = 0x1;
const HIDDEN: u64 = 0x8;
const RESIZABLE: u64 = 0x20;
const MINIMIZED: u64 = 0x40;
const MAXIMIZED: u64 = 0x80;
const INPUT_FOCUS: u64 = 0x200;
const HIGH_PIXEL_DENSITY: u64 = 0x2000;
const VULKAN: u64 = 0x1000_0000;

/// `SDL_WINDOWPOS_CENTERED_DISPLAY(display)`.
fn centred_on(display: u32) -> c_int {
    (0x2FFF_0000 | display) as c_int
}

/// `SDL_EventType`s handled.
mod event {
    pub const QUIT: u32 = 0x100;
    pub const DISPLAY_FIRST: u32 = 0x151;
    pub const DISPLAY_LAST: u32 = 0x157;
    pub const WINDOW_SHOWN: u32 = 0x202;
    pub const WINDOW_HIDDEN: u32 = 0x203;
    pub const WINDOW_EXPOSED: u32 = 0x204;
    pub const WINDOW_PIXEL_SIZE_CHANGED: u32 = 0x207;
    pub const WINDOW_MINIMIZED: u32 = 0x209;
    pub const WINDOW_MAXIMIZED: u32 = 0x20A;
    pub const WINDOW_RESTORED: u32 = 0x20B;
    pub const WINDOW_MOUSE_LEAVE: u32 = 0x20D;
    pub const WINDOW_FOCUS_GAINED: u32 = 0x20E;
    pub const WINDOW_FOCUS_LOST: u32 = 0x20F;
    pub const WINDOW_CLOSE_REQUESTED: u32 = 0x210;
    pub const WINDOW_DISPLAY_CHANGED: u32 = 0x213;
    pub const WINDOW_OCCLUDED: u32 = 0x216;
    pub const KEY_DOWN: u32 = 0x300;
    pub const KEY_UP: u32 = 0x301;
    pub const MOUSE_MOTION: u32 = 0x400;
    pub const MOUSE_BUTTON_DOWN: u32 = 0x401;
    pub const MOUSE_BUTTON_UP: u32 = 0x402;
    pub const MOUSE_WHEEL: u32 = 0x403;
}

/// SDL's `SDL_Event`: a union of 128 bytes, read here at the offsets its members lay their
/// fields out at (SDL 3.2's headers).
#[repr(C, align(8))]
struct Event([u8; 128]);

impl Event {
    fn new() -> Event {
        Event([0; 128])
    }

    fn bytes<const N: usize>(&self, at: usize) -> [u8; N] {
        self.0[at..at + N].try_into().unwrap_or([0; N])
    }

    fn kind(&self) -> u32 {
        u32::from_ne_bytes(self.bytes(0))
    }

    fn u32(&self, at: usize) -> u32 {
        u32::from_ne_bytes(self.bytes(at))
    }

    fn i32(&self, at: usize) -> i32 {
        i32::from_ne_bytes(self.bytes(at))
    }

    fn f32(&self, at: usize) -> f32 {
        f32::from_ne_bytes(self.bytes(at))
    }

    fn u8(&self, at: usize) -> u8 {
        self.0[at]
    }

    fn u64(&self, at: usize) -> u64 {
        u64::from_ne_bytes(self.bytes(at))
    }
}

/// The functions of SDL the window calls, as its headers declare them.
struct Api {
    create_window: unsafe extern "C" fn(*const c_char, c_int, c_int, u64) -> SdlWindow,
    set_window_title: unsafe extern "C" fn(SdlWindow, *const c_char) -> bool,
    set_window_position: unsafe extern "C" fn(SdlWindow, c_int, c_int) -> bool,
    set_window_size: unsafe extern "C" fn(SdlWindow, c_int, c_int) -> bool,
    set_window_fullscreen_mode: unsafe extern "C" fn(SdlWindow, *const DisplayMode) -> bool,
    set_window_fullscreen: unsafe extern "C" fn(SdlWindow, bool) -> bool,
    get_window_flags: unsafe extern "C" fn(SdlWindow) -> u64,
    get_window_size_in_pixels: unsafe extern "C" fn(SdlWindow, *mut c_int, *mut c_int) -> bool,
    get_window_pixel_density: unsafe extern "C" fn(SdlWindow) -> f32,
    get_window_properties: unsafe extern "C" fn(SdlWindow) -> u32,
    get_pointer_property: unsafe extern "C" fn(u32, *const c_char, *mut c_void) -> *mut c_void,
    get_number_property: unsafe extern "C" fn(u32, *const c_char, i64) -> i64,
    show_window: unsafe extern "C" fn(SdlWindow) -> bool,
    restore_window: unsafe extern "C" fn(SdlWindow) -> bool,
    sync_window: unsafe extern "C" fn(SdlWindow) -> bool,
    set_window_icon: unsafe extern "C" fn(SdlWindow, *mut c_void) -> bool,
    create_surface_from: unsafe extern "C" fn(c_int, c_int, u32, *mut c_void, c_int) -> *mut c_void,
    destroy_surface: unsafe extern "C" fn(*mut c_void),
    get_display_for_window: unsafe extern "C" fn(SdlWindow) -> u32,
    get_display_name: unsafe extern "C" fn(u32) -> *const c_char,
    get_display_usable_bounds: unsafe extern "C" fn(u32, *mut Rect) -> bool,
    get_current_display_mode: unsafe extern "C" fn(u32) -> *const DisplayMode,
    get_closest_fullscreen_display_mode: unsafe extern "C" fn(u32, c_int, c_int, f32, bool, *mut DisplayMode) -> bool,
    poll_event: unsafe extern "C" fn(*mut Event) -> bool,
    wait_event_timeout: unsafe extern "C" fn(*mut Event, i32) -> bool,
    push_event: unsafe extern "C" fn(*mut Event) -> bool,
    register_events: unsafe extern "C" fn(c_int) -> u32,
    disable_screen_saver: unsafe extern "C" fn() -> bool,
    enable_screen_saver: unsafe extern "C" fn() -> bool,
    show_cursor: unsafe extern "C" fn() -> bool,
    hide_cursor: unsafe extern "C" fn() -> bool,
}

impl Api {
    fn load() -> Result<Api, String> {
        // Each is a plain function pointer of the type its field declares.
        macro_rules! function {
            ($name:literal) => {
                unsafe { sb4_sdl::function(concat!($name, "\0").as_bytes())? }
            };
        }
        Ok(Api {
            create_window: function!("SDL_CreateWindow"),
            set_window_title: function!("SDL_SetWindowTitle"),
            set_window_position: function!("SDL_SetWindowPosition"),
            set_window_size: function!("SDL_SetWindowSize"),
            set_window_fullscreen_mode: function!("SDL_SetWindowFullscreenMode"),
            set_window_fullscreen: function!("SDL_SetWindowFullscreen"),
            get_window_flags: function!("SDL_GetWindowFlags"),
            get_window_size_in_pixels: function!("SDL_GetWindowSizeInPixels"),
            get_window_pixel_density: function!("SDL_GetWindowPixelDensity"),
            get_window_properties: function!("SDL_GetWindowProperties"),
            get_pointer_property: function!("SDL_GetPointerProperty"),
            get_number_property: function!("SDL_GetNumberProperty"),
            show_window: function!("SDL_ShowWindow"),
            restore_window: function!("SDL_RestoreWindow"),
            sync_window: function!("SDL_SyncWindow"),
            set_window_icon: function!("SDL_SetWindowIcon"),
            create_surface_from: function!("SDL_CreateSurfaceFrom"),
            destroy_surface: function!("SDL_DestroySurface"),
            get_display_for_window: function!("SDL_GetDisplayForWindow"),
            get_display_name: function!("SDL_GetDisplayName"),
            get_display_usable_bounds: function!("SDL_GetDisplayUsableBounds"),
            get_current_display_mode: function!("SDL_GetCurrentDisplayMode"),
            get_closest_fullscreen_display_mode: function!("SDL_GetClosestFullscreenDisplayMode"),
            poll_event: function!("SDL_PollEvent"),
            wait_event_timeout: function!("SDL_WaitEventTimeout"),
            push_event: function!("SDL_PushEvent"),
            register_events: function!("SDL_RegisterEvents"),
            disable_screen_saver: function!("SDL_DisableScreenSaver"),
            enable_screen_saver: function!("SDL_EnableScreenSaver"),
            show_cursor: function!("SDL_ShowCursor"),
            hide_cursor: function!("SDL_HideCursor"),
        })
    }
}

/// SDL's functions, once the window has loaded them.
static API: OnceLock<Api> = OnceLock::new();

fn api() -> &'static Api {
    API.get().expect("SDL is loaded before the window opens")
}

/// The window, for [`leave_fullscreen`], which may be called before the app exists.
static OPEN: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

thread_local! {
    /// The window shows nothing (minimised, hidden, or covered whole where the desktop says
    /// so): nothing is drawn, as on Windows while it is minimised.
    static UNSEEN: Cell<bool> = const { Cell::new(false) };
    /// The system's cursor is hidden over the window (see [`hides_cursor`]).
    static CURSOR_HIDDEN: Cell<bool> = const { Cell::new(false) };
}

/// The window.
pub(super) struct Window(SdlWindow);

impl Window {
    /// Shows nothing: nothing is drawn in between.
    pub(super) fn minimised(&self) -> bool {
        UNSEEN.with(|u| u.get()) || unsafe { (api().get_window_flags)(self.0) } & MINIMIZED != 0
    }

    pub(super) fn set_title(&self, title: &str) {
        if let Ok(title) = CString::new(title) {
            unsafe { (api().set_window_title)(self.0, title.as_ptr()) };
        }
    }

    /// The name of the monitor the window is on.
    pub(super) fn monitor_device(&self) -> String {
        let display = unsafe { (api().get_display_for_window)(self.0) };
        sb4_sdl::text_of(unsafe { (api().get_display_name)(display) })
    }

    /// The refresh rate of the monitor the window is on now.
    pub(super) fn refresh_rate(&self) -> Option<u32> {
        refresh_rate(unsafe { (api().get_display_for_window)(self.0) })
    }

    /// Its size in pixels.
    fn pixels(&self) -> (u32, u32) {
        pixels(self.0)
    }
}

fn pixels(window: SdlWindow) -> (u32, u32) {
    let (mut w, mut h) = (0, 0);
    unsafe { (api().get_window_size_in_pixels)(window, &mut w, &mut h) };
    (w.max(0) as u32, h.max(0) as u32)
}

/// The refresh rate `display` shows at now.
fn refresh_rate(display: u32) -> Option<u32> {
    let mode = unsafe { (api().get_current_display_mode)(display) };
    (!mode.is_null()).then(|| unsafe { *mode }).and_then(|m| m.hertz()).filter(|&hz| hz > 1)
}

/// How the window's thread is woken from others: the type of the game's own event.
#[derive(Clone, Copy)]
pub(super) struct Target(u32);

/// The event's `code` for each kind of wake.
const FRAMES: i32 = 0;
const EXIT: i32 = 1;
const SETTLE: i32 = 2;
const PLACE: i32 = 3;
const CLOSE: i32 = 4;

/// Wakes the window's thread for `what`, as an event of the game's own (from any thread).
pub(super) fn post(target: &Target, what: Wake) {
    let (code, value) = match what {
        Wake::Frames => (FRAMES, 0),
        Wake::Exit(code) => (EXIT, code),
        Wake::Settle => (SETTLE, 0),
        Wake::Place => (PLACE, 0),
        Wake::Close => (CLOSE, 0),
    };
    // SDL_UserEvent: type, then (after the time) the window @16, code @20, data1 @24.
    let mut event = Event::new();
    event.0[0..4].copy_from_slice(&target.0.to_ne_bytes());
    event.0[20..24].copy_from_slice(&code.to_ne_bytes());
    event.0[24..32].copy_from_slice(&i64::from(value).to_ne_bytes());
    let Some(api) = API.get() else { return };
    unsafe { (api.push_event)(&mut event) };
}

/// Puts the desktop's display mode back if fullscreen changed it (SDL does when the window
/// leaves fullscreen; a program that just ends would leave the monitor in the game's mode).
pub(super) fn leave_fullscreen() {
    let window = OPEN.load(Ordering::Relaxed);
    let Some(api) = API.get() else { return };
    if !window.is_null() && unsafe { (api.get_window_flags)(window) } & FULLSCREEN != 0 {
        unsafe {
            (api.set_window_fullscreen)(window, false);
            (api.sync_window)(window);
        }
    }
}

/// Keeps the screen on while the game is played (its window has the focus): the desktop
/// counts the keyboard and the mouse as someone being there, but not a gamepad.
pub(super) fn keep_awake(playing: bool) {
    let Some(api) = API.get() else { return };
    unsafe {
        if playing {
            (api.disable_screen_saver)();
        } else {
            (api.enable_screen_saver)();
        }
    }
}

/// SDL's id for the monitor the settings mean (see [`DisplaySettings::choose_monitor`]), else
/// the primary one's.
fn chosen_display(display: &DisplaySettings) -> Option<u32> {
    let monitors = sb4_look::monitors::enumerate();
    let known: Vec<(&str, &str)> = monitors.iter().map(|m| (m.id.as_str(), m.device.as_str())).collect();
    let chosen = monitors.get(display.choose_monitor(&known)).and_then(|m| sb4_look::monitors::sdl_display(&m.device));
    chosen.or_else(|| monitors.first().and_then(|m| sb4_look::monitors::sdl_display(&m.device)))
}

/// The display mode nearest the settings' resolution and refresh rate on `display`, in pixels.
fn closest_mode(display: u32, settings: &DisplaySettings) -> Option<DisplayMode> {
    let mut mode: DisplayMode = unsafe { std::mem::zeroed() };
    let refresh = settings.refresh_rate as f32;
    // (Asked in pixels: modes of a higher density are taken too.)
    let found = unsafe { (api().get_closest_fullscreen_display_mode)(display, settings.width as c_int, settings.height as c_int, refresh, true, &mut mode) };
    found.then_some(mode)
}

/// The part of `display` windows are put in, in the desktop's units.
fn usable(display: u32) -> Option<Rect> {
    let mut r = Rect::default();
    unsafe { (api().get_display_usable_bounds)(display, &mut r) }.then_some(r).filter(|r| r.w > 0 && r.h > 0)
}

/// Gives a framed window the settings' size in pixels (the desktop's frame goes round it), as
/// far as the monitor's usable part takes, in the middle of `display`.
fn size_framed(window: SdlWindow, display: Option<u32>, settings: &DisplaySettings) {
    let api = api();
    let density = unsafe { (api.get_window_pixel_density)(window) };
    let density = if density > 0.0 { density } else { 1.0 };
    let (mut w, mut h) = ((settings.width as f32 / density).round() as c_int, (settings.height as f32 / density).round() as c_int);
    if let Some(area) = display.and_then(usable) {
        (w, h) = (w.min(area.w), h.min(area.h));
    }
    unsafe {
        (api.set_window_size)(window, w.max(1), h.max(1));
        if let Some(display) = display {
            (api.set_window_position)(window, centred_on(display), centred_on(display));
        }
        (api.sync_window)(window);
    }
}

/// Covers `display` with the window: in `mode`, or (none) as the desktop has it.
fn cover(window: SdlWindow, display: u32, mode: Option<&DisplayMode>) {
    let api = api();
    unsafe {
        // A window covering another monitor leaves it first, to be put on this one.
        if (api.get_window_flags)(window) & FULLSCREEN != 0 && (api.get_display_for_window)(window) != display {
            (api.set_window_fullscreen)(window, false);
            (api.sync_window)(window);
        }
        (api.set_window_position)(window, centred_on(display), centred_on(display));
        (api.set_window_fullscreen_mode)(window, mode.map_or(std::ptr::null(), |m| m as *const DisplayMode));
        (api.set_window_fullscreen)(window, true);
        (api.sync_window)(window);
    }
}

/// [`App::place`] on Linux.
pub(super) fn place(app: &mut App) {
    let display = app.menu.settings.display.clone();
    let Some(id) = chosen_display(&display) else { return };
    let window = app.win.0;
    match app.shape {
        WindowShape::Covering => {
            cover(window, id, None);
            app.covers = Some(display.clone());
        }
        WindowShape::Fullscreen => {
            let mode = closest_mode(id, &display);
            cover(window, id, mode.as_ref());
            app.covers = mode.is_none().then(|| display.clone());
        }
        WindowShape::Framed => {
            if unsafe { (api().get_window_flags)(window) } & MAXIMIZED != 0 {
                unsafe { (api().restore_window)(window) };
            }
            size_framed(window, Some(id), &display);
        }
    }
    eprintln!(
        "[window] put on {} at {}x{} ({:?}), as the settings menu now says",
        sb4_sdl::text_of(unsafe { (api().get_display_name)(id) }),
        display.width,
        display.height,
        app.shape
    );
}

/// The program's own icon, from beside the program (`sb4 build` makes it from the game's
/// files), for X11's task bars; Wayland's take the icon the desktop file names.
fn set_icon(window: SdlWindow) {
    let Some(path) = std::env::current_exe().ok().map(|exe| exe.with_extension("png")).filter(|p| p.is_file()) else { return };
    let Ok(file) = std::fs::File::open(&path) else { return };
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let Ok(mut reader) = decoder.read_info() else { return };
    let mut pixels = vec![0u8; reader.output_buffer_size()];
    let Ok(info) = reader.next_frame(&mut pixels) else { return };
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return;
    }
    // SDL_PIXELFORMAT_ABGR8888: the bytes R, G, B, A in turn, on a little-endian machine.
    const RGBA32: u32 = 0x1676_2004;
    let api = api();
    unsafe {
        let surface = (api.create_surface_from)(info.width as c_int, info.height as c_int, RGBA32, pixels.as_mut_ptr().cast(), info.line_size as c_int);
        if !surface.is_null() {
            (api.set_window_icon)(window, surface);
            (api.destroy_surface)(surface);
        }
    }
}

/// What Vulkan draws on: the window's Wayland surface, or its X11 window.
fn surface_of(window: SdlWindow) -> Result<crate::gpu::WindowHandle, String> {
    let api = api();
    let props = unsafe { (api.get_window_properties)(window) };
    let pointer = |name: &std::ffi::CStr| unsafe { (api.get_pointer_property)(props, name.as_ptr(), std::ptr::null_mut()) };
    let (display, surface) = (pointer(c"SDL.window.wayland.display"), pointer(c"SDL.window.wayland.surface"));
    if !display.is_null() && !surface.is_null() {
        return Ok(crate::gpu::WindowHandle::Wayland { display: display as usize, surface: surface as usize });
    }
    let display = pointer(c"SDL.window.x11.display");
    let window = unsafe { (api.get_number_property)(props, c"SDL.window.x11.window".as_ptr(), 0) };
    if !display.is_null() && window != 0 {
        return Ok(crate::gpu::WindowHandle::Xlib { display: display as usize, window: window as u64 });
    }
    Err("SDL's window is neither a Wayland nor an X11 one: Vulkan cannot draw on it".into())
}

/// Opens the window: framed, borderless or fullscreen, on the monitor the settings choose.
pub(super) fn open(options: &Options) -> Result<Opened, String> {
    let version = sb4_sdl::version()?;
    let api = match API.get() {
        Some(api) => api,
        None => {
            let loaded = Api::load()?;
            API.get_or_init(|| loaded)
        }
    };
    // Before SDL's video starts: the desktop knows the game by its desktop file's name; the
    // screen saver is the game's to hold off (see `keep_awake`), only while it is played; a
    // click that brings the window forward is a click too, as on Windows; and a window opened
    // behind the others stays there.
    sb4_sdl::hint(c"SDL_APP_ID", c"sb4-game");
    if let Ok(name) = CString::new(options.title.as_str()) {
        sb4_sdl::hint(c"SDL_APP_NAME", &name);
    }
    sb4_sdl::hint(c"SDL_VIDEO_ALLOW_SCREENSAVER", c"1");
    sb4_sdl::hint(c"SDL_MOUSE_FOCUS_CLICKTHROUGH", c"1");
    if options.background {
        sb4_sdl::hint(c"SDL_WINDOW_ACTIVATE_WHEN_SHOWN", c"0");
    }
    sb4_sdl::init(sb4_sdl::INIT_VIDEO)?;
    if let Err(e) = sb4_look::monitors::read_through_sdl() {
        eprintln!("[window] {e}");
    }
    let display = &options.display;
    let chosen = chosen_display(display);
    let mut mode = display.window_mode;
    let fullscreen = match (mode, chosen) {
        (WindowMode::Fullscreen, Some(id)) => closest_mode(id, display),
        _ => None,
    };
    if mode == WindowMode::Fullscreen && fullscreen.is_none() {
        mode = WindowMode::Borderless;
    }
    let framed = mode == WindowMode::Windowed || chosen.is_none();
    let title = CString::new(options.title.as_str()).unwrap_or_default();
    let flags = VULKAN | HIGH_PIXEL_DENSITY | HIDDEN | if framed { RESIZABLE } else { 0 };
    let window = unsafe { (api.create_window)(title.as_ptr(), 1280, 720, flags) };
    if window.is_null() {
        return Err(format!("the window could not be made: {}", sb4_sdl::error()));
    }
    OPEN.store(window, Ordering::Relaxed);
    set_icon(window);
    if framed {
        size_framed(window, chosen, display);
    } else if let Some(id) = chosen {
        cover(window, id, fullscreen.as_ref());
    }
    unsafe {
        (api.show_window)(window);
        (api.sync_window)(window);
    }
    // Shown, the window is on a monitor and has its density (Wayland's monitors say theirs only
    // then): a framed one is sized again, to the settings' pixels.
    if framed {
        size_framed(window, chosen, display);
    }
    let surface = surface_of(window)?;
    let target = Target(unsafe { (api.register_events)(1) });
    if target.0 == 0 || target.0 == u32::MAX {
        return Err(format!("SDL has no event left for the game's own: {}", sb4_sdl::error()));
    }
    let flags = unsafe { (api.get_window_flags)(window) };
    let on = unsafe { (api.get_display_for_window)(window) };
    let driver = if matches!(surface, crate::gpu::WindowHandle::Wayland { .. }) { "Wayland" } else { "X11" };
    eprintln!("[window] SDL {} on {driver}, on {}", sb4_sdl::words(version), sb4_sdl::text_of(unsafe { (api.get_display_name)(on) }));
    Ok(Opened {
        win: Window(window),
        target,
        surface,
        size: pixels(window),
        framed,
        shape: match (framed, display.window_mode) {
            (true, _) => WindowShape::Framed,
            (false, WindowMode::Fullscreen) => WindowShape::Fullscreen,
            (false, _) => WindowShape::Covering,
        },
        covers: (!framed && fullscreen.is_none()).then(|| options.display.clone()),
        refresh_rate: refresh_rate(on),
        screen: None,
        focused: flags & INPUT_FOCUS != 0,
    })
}

/// Handles one of SDL's events, or one of the game's own (`user`).
fn handle(event: &Event, user: u32) {
    let kind = event.kind();
    match kind {
        event::QUIT | event::WINDOW_CLOSE_REQUESTED => shutdown(0),
        k if k == user => match event.i32(20) {
            FRAMES => {
                with_app(App::draw_pending);
            }
            EXIT => shutdown(event.u64(24) as i64 as i32),
            SETTLE => {
                settle_now();
            }
            PLACE => {
                // Busy further up the stack: again later.
                if with_app(App::place).is_none() && APP.with(|app| app.try_borrow_mut().is_err()) {
                    wake(Wake::Place);
                }
            }
            _ => shutdown(0),
        },
        event::WINDOW_PIXEL_SIZE_CHANGED => {
            let (w, h) = (event.i32(20).max(0) as u32, event.i32(24).max(0) as u32);
            if !UNSEEN.with(|u| u.get()) {
                with_app(|app| app.renderer.resize(w, h));
            }
        }
        // Nothing is drawn while nothing shows (as on Windows, where a minimised window has no
        // size): a Wayland compositor holds a window's pictures back meanwhile.
        event::WINDOW_MINIMIZED | event::WINDOW_HIDDEN | event::WINDOW_OCCLUDED => {
            UNSEEN.with(|u| u.set(true));
            with_app(|app| app.renderer.resize(0, 0));
        }
        event::WINDOW_RESTORED | event::WINDOW_SHOWN | event::WINDOW_EXPOSED | event::WINDOW_MAXIMIZED => {
            if UNSEEN.with(|u| u.replace(false)) {
                with_app(|app| {
                    let (w, h) = app.win.pixels();
                    app.renderer.resize(w, h);
                });
            }
        }
        event::WINDOW_FOCUS_GAINED => focus_input(true),
        event::WINDOW_FOCUS_LOST => focus_input(false),
        event::WINDOW_MOUSE_LEAVE => {
            CURSOR.with(|c| c.set(None));
            sb4_input::cursor(None);
            menu_pointer(Pointer::Gone);
            show_cursor(true);
        }
        // The monitors changed, or the window is on another: they are read again; a window that
        // covers one covers it as it is now (or the primary one, if it has gone); and the
        // refresh rate is taken up.
        event::DISPLAY_FIRST..=event::DISPLAY_LAST | event::WINDOW_DISPLAY_CHANGED => {
            if let Err(e) = sb4_look::monitors::read_through_sdl() {
                eprintln!("[window] {e}");
            }
            with_app(|app| {
                if kind != event::WINDOW_DISPLAY_CHANGED
                    && let Some(covers) = app.covers.clone()
                    && let Some(id) = chosen_display(&covers)
                    && unsafe { (api().get_display_for_window)(app.win.0) } != id
                {
                    cover(app.win.0, id, None);
                }
                app.follow_monitor();
            });
        }
        event::KEY_DOWN | event::KEY_UP => {
            // SDL_KeyboardEvent: scancode @24 (a USB usage), down @36, repeat @37.
            let key = sb4_input::scancode::usb(event.u32(24));
            key_input(key, event.u8(36) != 0, event.u8(37) != 0);
        }
        event::MOUSE_MOTION => {
            // SDL_MouseMotionEvent: x @28, y @32, in the window's units.
            let (size, x, y) = pixel_point(event.f32(28), event.f32(32));
            let p = picture_point(size, x, y);
            CURSOR.with(|c| c.set(Some(p)));
            sb4_input::cursor(Some(p));
            menu_pointer(Pointer::Moved(page_point(size, x, y)));
            show_cursor(!hides_cursor());
        }
        event::MOUSE_BUTTON_DOWN | event::MOUSE_BUTTON_UP => {
            use sb4_settings::MouseButton;
            // SDL_MouseButtonEvent: button @24 (1 left, 2 middle, 3 right, 4 and 5 the side
            // buttons), down @25, x @28, y @32.
            let down = kind == event::MOUSE_BUTTON_DOWN;
            let (button, menu) = match event.u8(24) {
                1 => (MouseButton::Left, Some(egui::PointerButton::Primary)),
                2 => (MouseButton::Middle, None),
                3 => (MouseButton::Right, Some(egui::PointerButton::Secondary)),
                4 => (MouseButton::Extra1, None),
                5 => (MouseButton::Extra2, None),
                _ => return,
            };
            // (SDL holds on to the mouse while a button is held, so the release outside the
            // window comes too.)
            mouse_input(button, down);
            if let Some(button) = menu {
                let (size, x, y) = pixel_point(event.f32(28), event.f32(32));
                menu_pointer(Pointer::Button { at: page_point(size, x, y), button, down });
            }
        }
        event::MOUSE_WHEEL => {
            // SDL_MouseWheelEvent: y @28 (turned away from the player is up), direction @32
            // (1: the desktop turns it round).
            let turned = if event.u32(32) == 1 { -event.f32(28) } else { event.f32(28) };
            menu_pointer(Pointer::Wheel(-turned));
        }
        _ => {}
    }
}

/// A point in the window's units → the window's size in pixels, and the pixel.
fn pixel_point(x: f32, y: f32) -> ((u32, u32), i32, i32) {
    let window = OPEN.load(Ordering::Relaxed);
    let density = unsafe { (api().get_window_pixel_density)(window) };
    let density = if density > 0.0 { density } else { 1.0 };
    (pixels(window), (x * density).floor() as i32, (y * density).floor() as i32)
}

/// Shows or hides the system's cursor, where that changes.
fn show_cursor(shown: bool) {
    if CURSOR_HIDDEN.with(|h| h.replace(!shown)) == !shown {
        return;
    }
    unsafe {
        if shown {
            (api().show_cursor)();
        } else {
            (api().hide_cursor)();
        }
    }
}

/// The game's own event's type.
fn user_event() -> u32 {
    WINDOW.get().map_or(0, |(target, _)| target.0)
}

/// Runs the window until it is closed, then exits the process: handles events, and between
/// them draws frames between game frames while there are any to draw.
pub(super) fn run(display: Display) -> ! {
    let api = api();
    let user = user_event();
    let mut event = Event::new();
    if display.vr {
        run_vr(user);
    }
    loop {
        let pumping = sb4_perf::timing();
        let began = Instant::now();
        // The tick has its turn at least every `MESSAGES_EVERY`.
        let mut cut = false;
        while unsafe { (api.poll_event)(&mut event) } {
            handle(&event, user);
            if began.elapsed() >= MESSAGES_EVERY {
                cut = true;
                break;
            }
        }
        // With the frames drawn from events in it: long means a frame with much to load, or
        // the desktop holding the thread up.
        sb4_perf::slow_over("window messages handled", pumping, Duration::from_millis(50));
        let ticking = sb4_perf::timing();
        let wait = with_app(App::tick).flatten();
        sb4_perf::slow_over("window tick", ticking, Duration::from_millis(50));
        // Events left waiting: not waited for.
        if cut {
            continue;
        }
        let waited = match wait {
            // Frames waiting with no event to draw them by (see `App::draw_pending`): never
            // waited for.
            None if waiting() > 0 => {
                wake(Wake::Frames);
                false
            }
            // Nothing to draw until the game's next frame, which comes as an event. (Woken at
            // least every second all the same, should an event be missed.)
            None => unsafe { (api.wait_event_timeout)(&mut event, 1000) },
            // Whole milliseconds are waited for SDL's events; the rest by the loop itself.
            Some(wait) if wait >= Duration::from_millis(1) => unsafe { (api.wait_event_timeout)(&mut event, wait.as_millis().min(1000) as i32) },
            Some(wait) if !wait.is_zero() => {
                std::thread::yield_now();
                false
            }
            Some(_) => false,
        };
        if waited {
            handle(&event, user);
        }
    }
}

/// VR: handles events, and draws a frame each time the headset wants one (waiting on the
/// runtime sets the pace); while it shows nothing, waits for events a little.
fn run_vr(user: u32) -> ! {
    let api = api();
    let mut event = Event::new();
    loop {
        while unsafe { (api.poll_event)(&mut event) } {
            handle(&event, user);
        }
        // Quitting and failing release the app, so they come after it is let go.
        match with_app(App::vr_frame) {
            Some(VrStep::Drew) => {}
            Some(VrStep::Exit) => shutdown(0),
            Some(VrStep::Failed(e)) => fail(e),
            Some(VrStep::Idle) | None => {
                if unsafe { (api.wait_event_timeout)(&mut event, 10) } {
                    handle(&event, user);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_own_event_carries_its_kind_and_exit_code() {
        let mut event = Event::new();
        event.0[0..4].copy_from_slice(&0x8000u32.to_ne_bytes());
        event.0[20..24].copy_from_slice(&EXIT.to_ne_bytes());
        event.0[24..32].copy_from_slice(&i64::from(-3).to_ne_bytes());
        assert_eq!((event.kind(), event.i32(20), event.u64(24) as i64 as i32), (0x8000, EXIT, -3));
    }

    #[test]
    fn a_window_centred_on_a_display_names_it() {
        assert_eq!(centred_on(2) as u32, 0x2FFF_0002);
    }
}
