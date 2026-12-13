//! The launcher's screens: Home, Game Files, Settings and Music. Each is laid out the same way:
//! the game's logo at the top left with the launcher's name under it, a big menu down the left,
//! a framed panel on the right, and the version and button hints along the bottom.
//!
//! The arrow keys (or the gamepad) move the menu cursor, Enter (A) chooses, Escape (B) goes
//! back. On the Settings and Music screens, Right (or choosing a page) moves into the panel,
//! where Up and Down move between rows and Left and Right change the row's value.

use crate::capture;
use crate::gamefiles::Check;
use crate::state::{CaptureKind, Focus, PathTarget, Popup, Screen, State, Tab};
use crate::ui::theme::{Face, Ink, Pic};
use crate::ui::widgets::{self, BindState, Kind, MENU_TEXT, MenuItem, ROW, Rows, SMALL, TEXT};
use crate::ui::{Cx, NavInput, Sfx, color, fade};
use eframe::egui::scroll_area::ScrollBarVisibility;
use eframe::egui::{self, Align2, Color32, Id, Rect, Sense, Ui, pos2, vec2};
use sb4_settings::{
    ANISOTROPY_LEVELS, Action, AspectRatio, FramerateCap, HudPlacement, MSAA_LEVELS,
    NATIVE_ASPECT, PerformanceOverlay, PointerSource, Settings, TextureFilter, WindowMode,
};

/// The recompilation's name.
pub const APP_NAME: &str = "Starship";
pub const LAUNCHER_NAME: &str = "Starship Launcher";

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

/// The region a game id is for, from its fourth letter.
fn region(game_id: &str) -> &'static str {
    match game_id.as_bytes().get(3) {
        Some(b'E') => "North America",
        Some(b'P') => "Europe",
        Some(b'J') => "Japan",
        Some(b'K') => "Korea",
        _ => "Unknown region",
    }
}

/// Left and Right step through `count` choices; select moves to the next one, wrapping.
fn key_choice(keys: Option<NavInput>, current: Option<usize>, count: usize) -> Option<usize> {
    let keys = keys?;
    if count == 0 {
        return None;
    }
    let at = current.unwrap_or(0);
    let next = if keys.left {
        at.checked_sub(1)?
    } else if keys.right {
        if at + 1 >= count {
            return None;
        }
        at + 1
    } else if keys.select {
        (at + 1) % count
    } else {
        return None;
    };
    (Some(next) != current).then_some(next)
}

/// Left and Right move a slider by `step`.
fn key_slide(keys: Option<NavInput>, value: &mut f32, min: f32, max: f32, step: f32) -> bool {
    let Some(keys) = keys else { return false };
    let delta = if keys.left {
        -step
    } else if keys.right {
        step
    } else {
        return false;
    };
    let next = (((*value + delta - min) / step).round() * step + min).clamp(min, max);
    let changed = (next - *value).abs() > 1e-6;
    *value = next;
    changed
}

/// Left and Right as a stepper's -1 and +1.
fn key_step(keys: Option<NavInput>) -> i32 {
    match keys {
        Some(k) if k.left => -1,
        Some(k) if k.right => 1,
        _ => 0,
    }
}

impl State {
    /// The menu moves this frame, unless a list, prompt or message has them.
    fn nav(&self, cx: &Cx) -> NavInput {
        if self.popup.is_some()
            || self.modal.is_some()
            || self.capture.is_some()
            || self.dialog.is_some()
        {
            NavInput::default()
        } else {
            cx.nav
        }
    }

    /// Draws the screen that is up in `ui`'s area.
    pub fn draw_screen(&mut self, ui: &mut Ui, cx: &Cx) {
        let area = ui.max_rect();
        let l = layout(area, cx.s, cx.theme.logo_aspect());
        self.draw_header(ui, cx, &l);
        let nav = self.nav(cx);
        match self.screen {
            Screen::Home => self.draw_home(ui, cx, &l, nav),
            Screen::Files => self.draw_files(ui, cx, &l, nav),
            Screen::Settings => self.draw_settings(ui, cx, &l, nav),
            Screen::Music => self.draw_music(ui, cx, &l, nav),
        }
        self.draw_footer(ui, cx, &l);
    }

    // -----------------------------------------------------------------------------------------
    // What every screen has
    // -----------------------------------------------------------------------------------------

    fn draw_header(&self, ui: &Ui, cx: &Cx, l: &Layout) {
        let painter = ui.painter();
        if !cx.theme.paint_logo(painter, l.logo, cx.time) {
            cx.theme.text_ink(
                painter,
                Face::Title,
                l.logo.left_center(),
                Align2::LEFT_CENTER,
                APP_NAME,
                l.logo.height() * 0.6,
                cx.gold_ink(),
            );
        }
    }

    fn draw_footer(&self, ui: &Ui, cx: &Cx, l: &Layout) {
        let s = cx.s;
        let painter = ui.painter();
        let f = l.footer;
        cx.theme.text_ink(
            painter,
            Face::Body,
            f.left_center(),
            Align2::LEFT_CENTER,
            &format!("{LAUNCHER_NAME} v{}", env!("CARGO_PKG_VERSION")),
            SMALL * s,
            Ink::plain(color::FAINT),
        );
        // The game's own A and B button pictures, with what they do here.
        let hints: &[(char, &str)] = match (self.screen, self.focus) {
            (Screen::Home, _) => &[('0', "Select"), ('1', "Quit")],
            (_, Focus::Panel) => &[('0', "Change"), ('1', "Menu")],
            _ => &[('0', "Select"), ('1', "Back")],
        };
        let mut x = f.right();
        let icon = 26.0 * s;
        for (glyph, label) in hints.iter().rev() {
            let text = cx.theme.text_ink(
                painter,
                Face::Body,
                pos2(x, f.center().y),
                Align2::RIGHT_CENTER,
                label,
                TEXT * s,
                cx.white_ink(),
            );
            let rect = Rect::from_center_size(
                pos2(text.left() - 6.0 * s - icon * 0.5, f.center().y),
                vec2(icon, icon),
            );
            let drawn = cx.theme.icon(painter, *glyph, rect, Color32::WHITE);
            x = drawn.map_or(text.left(), |r| r.left()) - 26.0 * s;
        }
        // Arrows move the cursor: the game's arrow, up and down.
        if cx.theme.has(Pic::Arrow) {
            let label = cx.theme.text_ink(
                painter,
                Face::Body,
                pos2(x, f.center().y),
                Align2::RIGHT_CENTER,
                "Move",
                TEXT * s,
                cx.white_ink(),
            );
            let mid = pos2(label.left() - 18.0 * s, f.center().y);
            cx.theme.text(
                painter,
                Face::Body,
                mid,
                Align2::CENTER_CENTER,
                &format!("{}{}", cx.theme.arrow_up, cx.theme.arrow_down),
                TEXT * s,
                Color32::from_rgb(255, 216, 72),
            );
        }
    }

    /// The big menu of the screen that is up, at the layout's menu column.
    fn screen_menu(
        &mut self,
        ui: &Ui,
        cx: &Cx,
        l: &Layout,
        name: &str,
        items: &[MenuItem],
        nav: NavInput,
    ) -> Option<usize> {
        let mut cursor = *self.cursor();
        let before = cursor;
        let picked = widgets::menu(
            ui,
            cx,
            Id::new(name),
            l.menu.left(),
            l.menu.top(),
            l.menu.width(),
            MENU_TEXT * cx.s,
            items,
            &mut cursor,
            nav,
        );
        *self.cursor() = cursor;
        // The pointer moving the cursor takes the keys back to the menu.
        if cursor != before && self.focus == Focus::Panel {
            self.focus = Focus::Menu;
        }
        picked
    }

    /// Up, Down and Back while the keys are in the panel. Returns the moves left for the menu.
    fn panel_keys(&mut self, nav: NavInput) -> NavInput {
        if self.focus != Focus::Panel {
            return nav;
        }
        if nav.up {
            self.move_row(-1);
        }
        if nav.down {
            self.move_row(1);
        }
        if nav.back {
            self.focus = Focus::Menu;
        }
        NavInput::default()
    }

    /// A scrolling area inside `rect` whose rows the keys can move through.
    fn scrolled_rows(
        &mut self,
        ui: &mut Ui,
        cx: &Cx,
        rect: Rect,
        salt: impl std::hash::Hash,
        nav: NavInput,
        draw: impl FnOnce(&mut State, &mut Ui, &mut Rows),
    ) {
        let s = cx.s;
        let focus = (self.focus == Focus::Panel).then_some(self.row);
        let scroll_to = std::mem::take(&mut self.row_moved);
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), |ui| {
            let out = egui::ScrollArea::vertical()
                .id_salt(salt)
                .auto_shrink([false, false])
                // Dragging is the scroll bar's job; dragging the page itself would pull it
                // the other way.
                .drag_to_scroll(false)
                // The scroll position is shown with the game's own pieces instead.
                .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    let top_left = ui.cursor().min;
                    // Room at the left for the row arrow, at the right for the scroll marker.
                    let area = Rect::from_min_size(
                        top_left + vec2(26.0 * s, 4.0 * s),
                        vec2(ui.available_width() - 44.0 * s, 0.0),
                    );
                    let mut rows = Rows::new(area, s).with_focus(focus, nav);
                    draw(self, ui, &mut rows);
                    let used = rows.y - top_left.y + 8.0 * s;
                    ui.allocate_rect(
                        Rect::from_min_size(top_left, vec2(area.width(), used)),
                        Sense::hover(),
                    );
                    if let (true, Some(row)) = (scroll_to, rows.focused_rect) {
                        ui.scroll_to_rect(row.expand(30.0 * s), None);
                    }
                    self.row_count = rows.count;
                });
            widgets::scroll_marker(ui, cx, &out);
        });
        if self.row_count > 0 && self.row >= self.row_count {
            self.row = self.row_count - 1;
        }
    }

    // -----------------------------------------------------------------------------------------
    // Home
    // -----------------------------------------------------------------------------------------

    fn draw_home(&mut self, ui: &mut Ui, cx: &Cx, l: &Layout, nav: NavInput) {
        const QUIT: usize = 4;
        let items = [
            MenuItem::new("Play").silent(),
            MenuItem::new("Game Files"),
            MenuItem::new("Settings"),
            MenuItem::new("Music"),
            MenuItem::new("Quit").back(),
        ];
        // Back moves to Quit; Back on Quit quits.
        if nav.back {
            if *self.cursor() == QUIT {
                self.want_quit = true;
            } else {
                *self.cursor() = QUIT;
                cx.sfx(Sfx::Back);
            }
        }
        match self.screen_menu(ui, cx, l, "home_menu", &items, nav) {
            Some(0) => self.want_play = true,
            Some(1) => self.go(Screen::Files, cx.time),
            Some(2) => self.go(Screen::Settings, cx.time),
            Some(3) => self.go(Screen::Music, cx.time),
            Some(QUIT) => self.want_quit = true,
            _ => {}
        }
        self.home_status(ui, cx, l);
    }

    /// The name of the music playing, from the game's own words.
    pub fn now_playing(&self, cx: &Cx) -> Option<String> {
        let source = cx.audio.music_source()?;
        Some(
            cx.theme
                .tracks
                .iter()
                .find(|t| t.stream.eq_ignore_ascii_case(&source))
                .map(|t| t.name.clone())
                .unwrap_or_else(|| {
                    source
                        .rsplit('/')
                        .next()
                        .unwrap_or(&source)
                        .trim_end_matches(".ast")
                        .to_string()
                }),
        )
    }

    /// Whether the game can start and what is playing, on a small glass plate at the bottom
    /// right of Home: the game's name plate in the translucent white of its information
    /// windows, lettered in their slate. The scene behind stays open.
    fn home_status(&mut self, ui: &Ui, cx: &Cx, l: &Layout) {
        let s = cx.s;
        let painter = ui.painter();
        let mut lines: Vec<(Color32, String)> = Vec::new();
        if self.checks.ready() {
            let id = sb4_settings::GAME_ID;
            lines.push((color::PLATE_TEXT, format!("Installed - {}", region(id))));
        } else {
            lines.push((color::ORANGE_DEEP, "Game files needed".to_string()));
        }
        if !self.game_built {
            let exe = crate::state::game_exe_name();
            lines.push((color::ORANGE_DEEP, format!("{exe} not found")));
        }
        if self.settings.graphics.hd_textures && self.hd_pack.is_none() {
            lines.push((color::ORANGE_DEEP, "HD textures not built".to_string()));
        }
        if self.look_loading {
            lines.push((color::PLATE_TEXT, "Reading your game files...".to_string()));
        }
        if !self.settings.launcher.mute_music
            && let Some(track) = self.now_playing(cx)
        {
            let note = cx.theme.note.map(|c| format!("{c} ")).unwrap_or_default();
            lines.push((color::PLATE_TEXT, format!("{note}{track}")));
        }

        let size = 17.0 * s;
        let line = 27.0 * s;
        let pad = vec2(26.0 * s, 13.0 * s);
        let widest = lines
            .iter()
            .map(|(_, text)| cx.theme.measure(Face::Body, text, size))
            .fold(0.0, f32::max);
        let width = (widest + pad.x * 2.0).min(l.panel.width());
        let height = line * lines.len() as f32 + pad.y * 2.0;
        let plate = Rect::from_min_size(
            pos2(l.footer.right() - width, l.footer.top() - 12.0 * s - height),
            vec2(width, height),
        );
        cx.theme.game_box(
            painter,
            plate,
            cx.plate_style(fade(Color32::WHITE, 0.86), 18.0 * s),
        );
        for (i, (colour, text)) in lines.iter().enumerate() {
            let fitted = cx.theme.fit(Face::Body, text, size, width - pad.x * 2.0);
            cx.theme.text(
                painter,
                Face::Body,
                pos2(plate.center().x, plate.top() + pad.y + line * (i as f32 + 0.5)),
                Align2::CENTER_CENTER,
                &fitted,
                size,
                *colour,
            );
        }
    }

    // -----------------------------------------------------------------------------------------
    // Game files
    // -----------------------------------------------------------------------------------------

    fn draw_files(&mut self, ui: &mut Ui, cx: &Cx, l: &Layout, nav: NavInput) {
        const BACK: usize = 4;
        let can_reload = self.checks.extracted_dir.is_usable() && !self.look_loading;
        let items = [
            MenuItem::new("Game Folder"),
            MenuItem::new("Disc Image"),
            MenuItem::new("Common Key"),
            MenuItem::new("Reload Look").enabled(can_reload),
            MenuItem::new("Back").back(),
        ];
        if nav.back {
            cx.sfx(Sfx::Back);
            self.go(Screen::Home, cx.time);
            return;
        }
        let targets = [
            PathTarget::ExtractedDir,
            PathTarget::DiscImage,
            PathTarget::CommonKey,
        ];
        match self.screen_menu(ui, cx, l, "files_menu", &items, nav) {
            Some(i) if i < 3 => self.browse(targets[i]),
            Some(3) => self.want_reload_look = true,
            Some(BACK) => self.go(Screen::Home, cx.time),
            _ => {}
        }
        let lit = targets.get(*self.cursor()).copied();

        let s = cx.s;
        widgets::panel(ui, cx, l.panel);
        widgets::panel_title(ui, cx, l.panel, "Game Files");
        // On the window's white sheet, with room at the right for the scroll marker.
        let inner = Rect::from_min_max(
            l.panel.min + vec2(12.0 * s, (widgets::BAND_TOP + 10.0) * s),
            l.panel.max - vec2(24.0 * s, (widgets::BAND_BOTTOM + 8.0) * s),
        );
        self.scrolled_rows(ui, cx, inner, "files_panel", NavInput::default(), |state, ui, rows| {
            rows.heading(ui, cx, "Your game");
            rows.note(
                ui,
                cx,
                "An extracted game folder, or a disc image together with its key file.",
                color::DIM,
            );
            rows.space(8.0);
            for (target, label, hint) in [
                (
                    PathTarget::ExtractedDir,
                    "Extracted game folder",
                    "The folder holding 'files' and 'sys'",
                ),
                (
                    PathTarget::DiscImage,
                    "Disc image",
                    "A .wbfs or .iso of your disc",
                ),
                (
                    PathTarget::CommonKey,
                    "Common key file",
                    "The 16-byte key for the disc image",
                ),
            ] {
                state.path_block(ui, cx, rows, label, hint, target, lit == Some(target));
            }

            rows.space(4.0);
            rows.heading(ui, cx, "Read from your game");
            if state.look_loading {
                rows.note(
                    ui,
                    cx,
                    "Reading fonts, pictures, sounds and music...",
                    color::ACCENT,
                );
            } else {
                rows.note(
                    ui,
                    cx,
                    "Everything you see and hear here comes from your game files:",
                    color::GOOD,
                );
            }
            for note in &cx.theme.notes {
                rows.note(ui, cx, &format!("  {note}"), color::FAINT);
            }

            rows.space(8.0);
            rows.heading(ui, cx, "Game program");
            let check = if state.game_built {
                Check::Good(format!("Ready: {}", state.game_exe.display()))
            } else {
                Check::Warn(format!(
                    "Not built yet. Expected next to the launcher: {}",
                    state.game_exe.display()
                ))
            };
            let strip = rows.strip(24.0);
            widgets::status_line(ui, cx, strip, &check);
            let strip = rows.strip(22.0);
            widgets::left_text(
                ui,
                cx,
                strip,
                &format!("Settings file: {}", state.settings_path.display()),
                SMALL * s,
                color::FAINT,
            );
        });
    }

    /// One game path: its name, the path in a field, Browse and Clear, and what was found there.
    #[allow(clippy::too_many_arguments)]
    fn path_block(
        &mut self,
        ui: &Ui,
        cx: &Cx,
        rows: &mut Rows,
        label: &str,
        hint: &str,
        target: PathTarget,
        lit: bool,
    ) {
        let s = cx.s;
        let top = rows.y;
        let title = rows.strip(28.0);
        let strip = rows.strip(ROW);
        let status = rows.strip(22.0);
        rows.space(10.0);
        let block = Rect::from_min_max(
            pos2(title.left() - 12.0 * s, top - 4.0 * s),
            pos2(title.right() + 8.0 * s, status.bottom() + 6.0 * s),
        );
        if lit {
            widgets::focus_band(ui, cx, block);
        }

        widgets::left_ink(ui, cx, title, label, TEXT * s, Ink::plain(color::CHOSEN));
        let clear = Rect::from_min_max(pos2(strip.right() - 92.0 * s, strip.top()), strip.max);
        let browse = Rect::from_min_max(
            pos2(clear.left() - 8.0 * s - 122.0 * s, strip.top()),
            pos2(clear.left() - 8.0 * s, strip.bottom()),
        );
        let field = Rect::from_min_max(strip.min, pos2(browse.left() - 8.0 * s, strip.bottom()));
        let text = self.path(target).map(|p| p.display().to_string());
        widgets::path_box(ui, cx, field, text.as_deref(), hint);
        if widgets::button(
            ui,
            cx,
            browse,
            Id::new(("browse", target)),
            "Browse",
            Kind::Normal,
            self.dialog.is_none(),
        ) {
            self.browse(target);
        }
        if widgets::button(
            ui,
            cx,
            clear,
            Id::new(("clear", target)),
            "Clear",
            Kind::Quiet,
            text.is_some(),
        ) {
            self.set_path(target, None);
        }
        let check = match target {
            PathTarget::ExtractedDir => &self.checks.extracted_dir,
            PathTarget::DiscImage => &self.checks.disc_image,
            PathTarget::CommonKey => &self.checks.common_key,
        };
        widgets::status_line(ui, cx, status, check);
    }

    // -----------------------------------------------------------------------------------------
    // Settings
    // -----------------------------------------------------------------------------------------

    fn draw_settings(&mut self, ui: &mut Ui, cx: &Cx, l: &Layout, nav: NavInput) {
        const BACK: usize = Tab::ALL.len();
        let mut items: Vec<MenuItem> = Tab::ALL
            .iter()
            .map(|t| MenuItem::new(t.label()).current(*t == self.tab))
            .collect();
        items.push(MenuItem::new("Back").back());

        let in_panel = self.focus == Focus::Panel;
        let nav_menu = self.panel_keys(nav);
        if !in_panel {
            if nav.back {
                cx.sfx(Sfx::Back);
                self.go(Screen::Home, cx.time);
                return;
            }
            if nav.right && *self.cursor() < BACK {
                cx.sfx(Sfx::Select);
                self.enter_panel();
            }
        }
        // The page shown follows the menu cursor, which only the keys and clicks move: the
        // pointer passing over the menu lights items without turning pages. With the cursor on
        // Back, the last page stays up.
        match self.screen_menu(ui, cx, l, "settings_menu", &items, nav_menu) {
            Some(BACK) => {
                self.go(Screen::Home, cx.time);
                return;
            }
            Some(i) => {
                self.tab = Tab::ALL[i];
                // Chosen with the keys: carry on into the page.
                if nav_menu.select {
                    self.enter_panel();
                }
            }
            None => {}
        }
        if let Some(tab) = Tab::ALL.get(*self.cursor()) {
            self.tab = *tab;
        }

        let s = cx.s;
        let panel = l.panel;
        widgets::panel(ui, cx, panel);
        // The window's top band.
        let head = Rect::from_min_size(
            panel.min + vec2(32.0 * s, 10.0 * s),
            vec2(panel.width() - 64.0 * s, (widgets::BAND_TOP - 12.0) * s),
        );
        widgets::panel_title(ui, cx, panel, self.tab.label());
        // Settings are written by themselves; say so for a moment after each write.
        if let Some(at) = self.saved_at {
            let alpha = (1.0 - ((cx.time - at) as f32 - 1.6) / 0.6).clamp(0.0, 1.0);
            if alpha > 0.0 {
                let text = cx.theme.text(
                    ui.painter(),
                    Face::Body,
                    head.right_center(),
                    Align2::RIGHT_CENTER,
                    "Saved",
                    TEXT * s,
                    fade(Color32::WHITE, alpha),
                );
                cx.theme.pic(
                    ui.painter(),
                    Pic::Check,
                    Rect::from_center_size(
                        pos2(text.left() - 16.0 * s, text.center().y),
                        vec2(20.0 * s, 20.0 * s),
                    ),
                    fade(Color32::WHITE, alpha),
                    false,
                );
            }
        }

        let content = Rect::from_min_max(
            pos2(panel.left() + 12.0 * s, panel.top() + (widgets::BAND_TOP + 10.0) * s),
            pos2(panel.right() - 24.0 * s, panel.bottom() - (widgets::BAND_BOTTOM + 8.0) * s),
        );
        if let Some(at) = Tab::ALL.iter().position(|t| *t == self.tab) {
            widgets::panel_page(ui, cx, panel, &format!("{}/{}", at + 1, Tab::ALL.len()));
        }
        let tab = self.tab;
        // The press that brought the keys into the page stays with the menu: only presses made
        // once the page already had them reach its rows.
        let keys = if in_panel && self.focus == Focus::Panel {
            nav
        } else {
            NavInput::default()
        };
        self.scrolled_rows(ui, cx, content, ("settings_page", tab), keys, |state, ui, rows| {
            match tab {
                Tab::Display => state.page_display(ui, cx, rows),
                Tab::Graphics => state.page_graphics(ui, cx, rows),
                Tab::Audio => state.page_audio(ui, cx, rows),
                Tab::Controls => state.page_controls(ui, cx, rows),
            }
            rows.space(10.0);
            let strip = rows.row(ui, cx, ROW);
            let reset = Rect::from_min_size(strip.min, vec2(230.0 * s, strip.height()));
            let pressed = rows.keys().is_some_and(|k| k.select);
            if widgets::button(
                ui,
                cx,
                reset,
                Id::new("settings_defaults"),
                "Reset This Page",
                Kind::Quiet,
                true,
            ) || pressed
            {
                if pressed {
                    cx.sfx(Sfx::Select);
                }
                state.reset_page();
            }
        });
    }

    /// Puts the current page's settings back to their defaults.
    fn reset_page(&mut self) {
        let defaults = Settings::default();
        match self.tab {
            Tab::Display => {
                self.settings.display = defaults.display;
                self.use_desktop_resolution();
            }
            Tab::Graphics => self.settings.graphics = defaults.graphics,
            Tab::Audio => self.settings.audio = defaults.audio,
            Tab::Controls => self.settings.input = defaults.input,
        }
    }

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
        let open = self.popup.as_ref().is_some_and(|p| p.id == id);
        let enabled = !items.is_empty();
        // A scripted run (for screenshots) can ask for one list to be opened by name.
        let scripted = ui.ctx().data_mut(|d| {
            let key = Id::new("scripted_open_list");
            let wanted = d
                .get_temp::<String>(key)
                .is_some_and(|name| Id::new(name.as_str()) == id);
            if wanted {
                d.remove::<String>(key);
            }
            wanted
        });
        let stepped = match keys {
            Some(k) if k.left || k.right => key_choice(Some(k), selected, items.len()),
            _ => None,
        };
        let pressed = keys.is_some_and(|k| k.select);
        if widgets::dropdown_button(ui, cx, rect, id, current, open, enabled) || scripted || pressed
        {
            if pressed {
                cx.sfx(Sfx::Select);
            }
            self.popup = if open {
                None
            } else {
                Some(Popup {
                    id,
                    anchor: rect,
                    cursor: selected.unwrap_or(0),
                    items,
                    selected,
                    opened_at: cx.time,
                })
            };
        }
        if stepped.is_some() {
            cx.sfx(Sfx::Hover);
            return stepped;
        }
        match self.popup_result {
            Some((from, index)) if from == id => {
                self.popup_result = None;
                Some(index)
            }
            _ => None,
        }
    }

    /// A row of choices, changed by clicking or by Left and Right.
    #[allow(clippy::too_many_arguments)]
    fn choice_row(
        ui: &Ui,
        cx: &Cx,
        rows: &mut Rows,
        label: &str,
        id: &str,
        labels: &[&str],
        current: Option<usize>,
        enabled: bool,
    ) -> Option<usize> {
        let control = rows.labeled(ui, cx, label, enabled);
        let keyed = if enabled {
            key_choice(rows.keys(), current, labels.len())
        } else {
            None
        };
        if keyed.is_some() {
            cx.sfx(Sfx::Hover);
        }
        widgets::segmented(ui, cx, control, Id::new(id), labels, current, enabled).or(keyed)
    }

    /// An Off / On row.
    fn switch_row(ui: &Ui, cx: &Cx, rows: &mut Rows, label: &str, id: &str, value: &mut bool) {
        let control = rows.labeled(ui, cx, label, true);
        if let Some(k) = rows.keys() {
            let next = if k.left {
                false
            } else if k.right {
                true
            } else if k.select {
                !*value
            } else {
                *value
            };
            if next != *value {
                *value = next;
                cx.sfx(Sfx::Hover);
            }
        }
        widgets::toggle(ui, cx, control, Id::new(id), value, true);
    }

    /// A slider row; Left and Right move it by `key_step`.
    #[allow(clippy::too_many_arguments)]
    fn slider_row(
        ui: &Ui,
        cx: &Cx,
        rows: &mut Rows,
        label: &str,
        id: &str,
        value: &mut f32,
        (min, max, step, key_step): (f32, f32, f32, f32),
        text: impl Fn(f32) -> String,
        enabled: bool,
    ) {
        let control = rows.labeled(ui, cx, label, enabled);
        if enabled && key_slide(rows.keys(), value, min, max, key_step) {
            cx.sfx(Sfx::Hover);
        }
        let shown = text(*value);
        widgets::slider(ui, cx, control, Id::new(id), value, min, max, step, &shown, enabled);
    }

    // -----------------------------------------------------------------------------------------
    // Display
    // -----------------------------------------------------------------------------------------

    /// Index of the monitor the settings point at: by device name first, then by index.
    fn monitor_index(&self) -> usize {
        let display = &self.settings.display;
        self.monitors
            .iter()
            .position(|m| !display.monitor_name.is_empty() && m.device == display.monitor_name)
            .unwrap_or_else(|| {
                (display.monitor as usize).min(self.monitors.len().saturating_sub(1))
            })
    }

    fn page_display(&mut self, ui: &Ui, cx: &Cx, rows: &mut Rows) {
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
            Self::choice_row(ui, cx, rows, "Window mode", "window_mode", &labels, current, true)
        {
            self.settings.display.window_mode = modes[i];
        }

        if !self.monitors.is_empty() {
            let monitor_index = self.monitor_index();
            let control = rows.labeled(ui, cx, "Monitor", true);
            let keys = rows.keys();
            let items: Vec<String> = self.monitors.iter().map(|m| m.label.clone()).collect();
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
                let monitor = self.monitors[i].clone();
                let display = &mut self.settings.display;
                display.monitor = i as u32;
                display.monitor_name = monitor.device.clone();
                // Keep the resolution if the new monitor has it; otherwise use its desktop mode.
                if !monitor
                    .resolutions()
                    .contains(&(display.width, display.height))
                {
                    display.width = monitor.current.width;
                    display.height = monitor.current.height;
                    display.refresh_rate = 0;
                }
            }

            let monitor = self.monitors[self.monitor_index()].clone();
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
        }

        rows.space(4.0);
        rows.heading(ui, cx, "Picture");
        let ratios = AspectRatio::ALL;
        let labels: Vec<&str> = ratios.iter().map(|r| r.label()).collect();
        let current = ratios
            .iter()
            .position(|r| *r == self.settings.display.aspect_ratio);
        if let Some(i) =
            Self::choice_row(ui, cx, rows, "Aspect ratio", "aspect", &labels, current, true)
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
        let display = &mut self.settings.display;
        let step = widgets::stepper(
            ui,
            cx,
            left,
            Id::new("aspect_w"),
            &format!("{:.0}", display.custom_aspect_width),
            custom,
        ) + if custom { key_step(keys) } else { 0 };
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
        );
        display.custom_aspect_height =
            (display.custom_aspect_height + step as f32).clamp(1.0, 100.0);

        let places = HudPlacement::ALL;
        let labels: Vec<&str> = places.iter().map(|p| p.label()).collect();
        let current = places.iter().position(|p| *p == self.settings.display.hud);
        if let Some(i) =
            Self::choice_row(ui, cx, rows, "HUD placement", "hud", &labels, current, true)
        {
            self.settings.display.hud = places[i];
        }

        if wide {
            let preview = Rect::from_min_size(
                pos2(full_right - preview_width, top),
                vec2(preview_width, 330.0 * s),
            );
            self.aspect_preview(ui, cx, preview);
            rows.right = full_right;
            rows.y = rows.y.max(preview.bottom() + 8.0 * s);
        } else {
            rows.space(8.0);
            let preview = rows.strip(300.0);
            let preview = Rect::from_min_size(
                preview.min,
                vec2(preview.width().min(420.0 * s), preview.height()),
            );
            self.aspect_preview(ui, cx, preview);
        }
    }

    /// A small picture of the screen: where the game's picture lands on it and where the HUD
    /// goes inside the picture.
    fn aspect_preview(&self, ui: &Ui, cx: &Cx, rect: Rect) {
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

        // The picture inside the screen, showing the sky behind the launcher: bars appear when
        // the shapes differ.
        let picture_size = if picture_aspect >= screen_aspect {
            vec2(screen.width(), screen.width() / picture_aspect)
        } else {
            vec2(screen.height() * picture_aspect, screen.height())
        };
        let picture = Rect::from_center_size(screen.center(), picture_size).shrink(1.5 * s);
        if !cx
            .theme
            .paint_world_thumb(painter, picture, self.sky.to, Color32::WHITE)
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

    fn page_graphics(&mut self, ui: &Ui, cx: &Cx, rows: &mut Rows) {
        let s = cx.s;
        let (width, height) = (self.settings.display.width, self.settings.display.height);
        let graphics = &mut self.settings.graphics;

        rows.heading(ui, cx, "Frame rate");
        let caps = FramerateCap::ALL;
        let labels: Vec<&str> = caps.iter().map(|c| c.label()).collect();
        let current = caps.iter().position(|c| *c == graphics.framerate_cap);
        if let Some(i) =
            Self::choice_row(ui, cx, rows, "Frame rate cap", "fps_cap", &labels, current, true)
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

        Self::switch_row(ui, cx, rows, "VSync", "vsync", &mut graphics.vsync);
        Self::switch_row(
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
        if let Some(i) = Self::choice_row(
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
        Self::slider_row(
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
                    (width as f32 * v).round() as u32,
                    (height as f32 * v).round() as u32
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
            Self::choice_row(ui, cx, rows, "Anti-aliasing (MSAA)", "msaa", &labels, current, true)
        {
            graphics.msaa = MSAA_LEVELS[i];
        }

        let names = level_names(&ANISOTROPY_LEVELS);
        let labels: Vec<&str> = names.iter().map(String::as_str).collect();
        let current = ANISOTROPY_LEVELS
            .iter()
            .position(|l| *l == graphics.anisotropy);
        if let Some(i) = Self::choice_row(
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
        if let Some(i) = Self::choice_row(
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
        Self::switch_row(ui, cx, rows, "HD textures", "hd_textures", &mut graphics.hd_textures);
        let hd_note = match (&self.hd_pack, graphics.hd_textures) {
            (None, _) => "The HD texture pack is not built yet: `sb4 build` makes it.",
            (Some(_), true) => "The game's textures, upscaled 4x per side from your own game files.",
            (Some(_), false) => "The game's own textures, as the console shows them.",
        };
        rows.note(ui, cx, hd_note, color::FAINT);
        rows.note(
            ui,
            cx,
            "The game draws with Vulkan on PC.",
            color::FAINT,
        );
    }

    // -----------------------------------------------------------------------------------------
    // Audio
    // -----------------------------------------------------------------------------------------

    fn page_audio(&mut self, ui: &Ui, cx: &Cx, rows: &mut Rows) {
        let s = cx.s;
        let percent = |v: f32| format!("{:.0}%", v * 100.0);
        let volume = (0.0, 1.0, 0.01, 0.05);

        rows.heading(ui, cx, "Volume");
        let audio = &mut self.settings.audio;
        Self::slider_row(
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
        Self::slider_row(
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
        Self::slider_row(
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

        rows.space(8.0);
        rows.heading(ui, cx, "Output");
        let control = rows.labeled(ui, cx, "Output device", true);
        let keys = rows.keys();
        let chosen = self.settings.audio.output_device.clone();
        let mut items = vec!["System default".to_string()];
        items.extend(self.audio_devices.iter().cloned());
        let selected = if chosen.is_empty() {
            Some(0)
        } else {
            self.audio_devices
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
                self.audio_devices[i - 1].clone()
            };
        }
        let strip = rows.strip(22.0);
        let status = if cx.audio.is_open() {
            Check::Good(cx.audio.status.clone())
        } else {
            Check::Warn(cx.audio.status.clone())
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
        Self::switch_row(ui, cx, rows, "Launcher music", "launcher_music", &mut on);
        self.settings.launcher.mute_music = !on;
        rows.note(
            ui,
            cx,
            "Pick the track on the Music screen.",
            color::FAINT,
        );
        Self::switch_row(
            ui,
            cx,
            rows,
            "Close launcher on play",
            "close_on_play",
            &mut self.settings.launcher.close_on_play,
        );
    }

    // -----------------------------------------------------------------------------------------
    // Controls
    // -----------------------------------------------------------------------------------------

    fn page_controls(&mut self, ui: &Ui, cx: &Cx, rows: &mut Rows) {
        let s = cx.s;
        let full_right = rows.right;
        let wide = rows.width() > 820.0 * s;
        let test_width = (rows.width() * 0.3).min(320.0 * s);
        if wide {
            rows.right = full_right - test_width - 26.0 * s;
        }
        let top = rows.y;

        rows.heading(ui, cx, "Pointer and sticks");
        let sources = PointerSource::ALL;
        let labels: Vec<&str> = sources.iter().map(|p| p.label()).collect();
        let current = sources
            .iter()
            .position(|p| *p == self.settings.input.pointer_source);
        if let Some(i) =
            Self::choice_row(ui, cx, rows, "Pointer", "pointer_source", &labels, current, true)
        {
            self.settings.input.pointer_source = sources[i];
        }
        let input = &mut self.settings.input;
        Self::slider_row(
            ui,
            cx,
            rows,
            "Pointer speed",
            "pointer_speed",
            &mut input.pointer_sensitivity,
            (0.1, 5.0, 0.05, 0.1),
            |v| format!("{v:.2}x"),
            true,
        );
        let percent = |v: f32| format!("{:.0}%", v * 100.0);
        Self::slider_row(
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
        let right_stick = input.pointer_source == PointerSource::RightStick;
        Self::slider_row(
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
        Self::slider_row(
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
            self.stick_test(ui, cx, test);
            rows.right = full_right;
        }

        rows.space(8.0);
        rows.heading(ui, cx, "Bindings");
        rows.note(
            ui,
            cx,
            "Choose a binding, then press the key or button to use. Right-click a binding to clear it.",
            color::DIM,
        );
        rows.space(4.0);

        // Column headings.
        let strip = rows.strip(24.0);
        let label_width = strip.width() * 0.26;
        let column = (strip.width() - label_width - 16.0 * s) * 0.5;
        let keyboard_x = strip.left() + label_width;
        let gamepad_x = keyboard_x + column + 16.0 * s;
        for (x, text) in [
            (strip.left(), "Wii Remote + Nunchuk"),
            (keyboard_x, "Keyboard and mouse"),
            (gamepad_x, "Gamepad"),
        ] {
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
                if k.left || k.right {
                    let column = usize::from(k.right);
                    if column != self.bind_column {
                        self.bind_column = column;
                        cx.sfx(Sfx::Hover);
                    }
                }
            }
            widgets::left_text(
                ui,
                cx,
                Rect::from_min_size(strip.min, vec2(label_width - 10.0 * s, strip.height())),
                action.label(),
                TEXT * s,
                color::TEXT,
            );
            let (keys_listening, pad_listening) = match &self.capture {
                Some(c) if c.action == action => (
                    c.kind == CaptureKind::Keyboard,
                    c.kind == CaptureKind::Gamepad,
                ),
                _ => (false, false),
            };
            // With the keys on this row, the chosen column is marked by the game's arrow.
            if keys.is_some() {
                let x = if self.bind_column == 0 {
                    keyboard_x
                } else {
                    gamepad_x
                };
                cx.theme.pic(
                    ui.painter(),
                    Pic::Arrow,
                    Rect::from_center_size(
                        pos2(x + column - 16.0 * s, strip.center().y),
                        vec2(strip.height() * 0.3, strip.height() * 0.46),
                    ),
                    color::ACCENT,
                    false,
                );
            }

            let key = self.settings.input.keyboard.get(action);
            let state = if keys_listening {
                BindState::Listening
            } else if key.is_some_and(|k| capture::is_held(cx.held, k)) {
                BindState::Held
            } else {
                BindState::Idle
            };
            let rect =
                Rect::from_min_size(pos2(keyboard_x, strip.top()), vec2(column, strip.height()));
            let label = key.map(|k| k.label()).unwrap_or_default();
            let (clicked, cleared) =
                widgets::bind_button(ui, cx, rect, Id::new(("bind_key", action)), &label, state);
            let pressed = keys.is_some_and(|k| k.select);
            if clicked || (pressed && self.bind_column == 0) {
                if pressed {
                    cx.sfx(Sfx::Select);
                }
                self.start_capture(CaptureKind::Keyboard, action, cx.time);
            } else if cleared {
                self.settings.input.keyboard.set(action, None);
            }

            let pad = self.settings.input.gamepad.get(action);
            let state = if pad_listening {
                BindState::Listening
            } else if pad.is_some_and(|b| cx.pads.is_held(b, threshold)) {
                BindState::Held
            } else {
                BindState::Idle
            };
            let rect =
                Rect::from_min_size(pos2(gamepad_x, strip.top()), vec2(column, strip.height()));
            let label = pad.map(|b| b.label()).unwrap_or_default();
            let (clicked, cleared) =
                widgets::bind_button(ui, cx, rect, Id::new(("bind_pad", action)), &label, state);
            if clicked || (pressed && self.bind_column == 1) {
                if pressed {
                    cx.sfx(Sfx::Select);
                }
                self.start_capture(CaptureKind::Gamepad, action, cx.time);
            } else if cleared {
                self.settings.input.gamepad.set(action, None);
            }
        }

        rows.space(8.0);
        let strip = rows.row(ui, cx, ROW);
        let keys = rows.keys();
        if let Some(k) = keys {
            if k.left || k.right {
                self.bind_column = usize::from(k.right);
            }
        }
        let pressed = keys.is_some_and(|k| k.select);
        let reset_keys =
            Rect::from_min_size(pos2(keyboard_x, strip.top()), vec2(column, strip.height()));
        if widgets::button(
            ui,
            cx,
            reset_keys,
            Id::new("reset_keys"),
            "Reset Keyboard and Mouse",
            Kind::Quiet,
            true,
        ) || (pressed && self.bind_column == 0)
        {
            self.settings.input.keyboard = sb4_settings::Bindings::default();
        }
        let reset_pad =
            Rect::from_min_size(pos2(gamepad_x, strip.top()), vec2(column, strip.height()));
        if widgets::button(
            ui,
            cx,
            reset_pad,
            Id::new("reset_pad"),
            "Reset Gamepad",
            Kind::Quiet,
            true,
        ) || (pressed && self.bind_column == 1)
        {
            self.settings.input.gamepad = sb4_settings::Bindings::default();
        }

        if !wide {
            rows.space(8.0);
            let test = rows.strip(260.0);
            self.stick_test(ui, cx, test);
        }
    }

    /// Shows the connected gamepad's sticks moving over their deadzones.
    fn stick_test(&self, ui: &Ui, cx: &Cx, rect: Rect) {
        let s = cx.s;
        let painter = ui.painter();
        let title = Rect::from_min_size(rect.min, vec2(rect.width(), 34.0 * s));
        widgets::heading(ui, cx, title, "Gamepad");
        let name = cx.pads.name();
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
            let (x, y) = cx.pads.stick(i == 0);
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

    // -----------------------------------------------------------------------------------------
    // Music
    // -----------------------------------------------------------------------------------------

    fn draw_music(&mut self, ui: &mut Ui, cx: &Cx, l: &Layout, nav: NavInput) {
        const BACK: usize = 2;
        let on_off = |on: bool| if on { "On" } else { "Off" };
        let items = [
            MenuItem::new("Shuffle").value(on_off(self.settings.launcher.music_shuffle)),
            MenuItem::new("Music").value(on_off(!self.settings.launcher.mute_music)),
            MenuItem::new("Back").back(),
        ];
        let tracks = &cx.theme.tracks;
        let playing = cx.audio.music_source();
        let playing_index = playing
            .as_deref()
            .and_then(|p| tracks.iter().position(|t| t.stream.eq_ignore_ascii_case(p)));
        // The row last picked here, to tell apart two titles that are one recording.
        let picked_id = Id::new("music_picked_row");
        let picked_row = ui.ctx().data(|d| d.get_temp::<usize>(picked_id));

        let in_panel = self.focus == Focus::Panel;
        let nav_menu = self.panel_keys(nav);
        if !in_panel {
            if nav.back {
                cx.sfx(Sfx::Back);
                self.go(Screen::Home, cx.time);
                return;
            }
            if nav.right && !tracks.is_empty() {
                cx.sfx(Sfx::Select);
                self.enter_panel();
                self.row = playing_index.unwrap_or(0);
            }
        }
        match self.screen_menu(ui, cx, l, "music_menu", &items, nav_menu) {
            Some(0) => {
                self.settings.launcher.music_shuffle = !self.settings.launcher.music_shuffle;
            }
            Some(1) => {
                self.settings.launcher.mute_music = !self.settings.launcher.mute_music;
            }
            Some(BACK) => {
                self.go(Screen::Home, cx.time);
                return;
            }
            _ => {}
        }

        let s = cx.s;
        let panel = l.panel;
        widgets::panel(ui, cx, panel);
        widgets::panel_title(ui, cx, panel, "Music");
        let now = if self.settings.launcher.mute_music {
            "Music is off".to_string()
        } else {
            match self.now_playing(cx) {
                Some(name) => format!("Now playing: {name}"),
                None => "Nothing playing".to_string(),
            }
        };
        widgets::panel_foot(ui, cx, panel, &now);
        let content = Rect::from_min_max(
            pos2(panel.left() + 12.0 * s, panel.top() + (widgets::BAND_TOP + 10.0) * s),
            pos2(panel.right() - 24.0 * s, panel.bottom() - (widgets::BAND_BOTTOM + 8.0) * s),
        );

        // The press that brought the keys into the page stays with the menu: only presses made
        // once the page already had them reach its rows.
        let keys = if in_panel && self.focus == Focus::Panel {
            nav
        } else {
            NavInput::default()
        };
        let mut chosen = None;
        self.scrolled_rows(ui, cx, content, "music_list", keys, |state, ui, rows| {
            if tracks.is_empty() {
                rows.note(
                    ui,
                    cx,
                    "No music was found in your game files.",
                    color::FAINT,
                );
                return;
            }
            for (i, track) in tracks.iter().enumerate() {
                let rect = rows.row(ui, cx, 36.0);
                let id = Id::new(("track", i));
                // A piece the game plays from notes has no recording to play here.
                let playable = !track.stream.is_empty();
                let response = ui.interact(
                    rect.expand2(vec2(12.0 * s, 3.0 * s)),
                    id,
                    if playable { Sense::click() } else { Sense::hover() },
                );
                if playable && response.hovered() {
                    cx.hover_tick(id);
                }
                // Two titles can be one recording; the row that was picked is the one marked.
                let same = playing_index
                    .is_some_and(|p| playable && tracks[p].stream.eq_ignore_ascii_case(&track.stream));
                let current = !state.settings.launcher.mute_music
                    && same
                    && match picked_row {
                        Some(row) if tracks.get(row).is_some_and(|t| t.stream.eq_ignore_ascii_case(&track.stream)) => row == i,
                        _ => playing_index == Some(i),
                    };
                // A note beside the track that is playing.
                if current {
                    if let Some(note) = cx.theme.note {
                        let bounce = (cx.time as f32 * 4.0).sin().abs() * 3.0 * s;
                        cx.theme.text(
                            ui.painter(),
                            Face::Body,
                            pos2(rect.left() + 16.0 * s, rect.center().y - bounce),
                            Align2::CENTER_CENTER,
                            &note.to_string(),
                            TEXT * 1.15 * s,
                            color::ACCENT,
                        );
                    }
                }
                // Its number on the soundtrack, then its title.
                cx.theme.text(
                    ui.painter(),
                    Face::Body,
                    pos2(rect.left() + 62.0 * s, rect.center().y),
                    Align2::RIGHT_CENTER,
                    &(i + 1).to_string(),
                    TEXT * s,
                    if playable { color::DIM } else { color::FAINT },
                );
                let text_rect = Rect::from_min_max(
                    pos2(rect.left() + 78.0 * s, rect.top()),
                    pos2(rect.right() - 8.0 * s, rect.bottom()),
                );
                let ink = if current {
                    Ink::plain(color::CHOSEN)
                } else if playable {
                    Ink::plain(color::TEXT)
                } else {
                    Ink::plain(color::FAINT)
                };
                widgets::left_ink(ui, cx, text_rect, &track.name, TEXT * 1.05 * s, ink);
                let pressed = rows.keys().is_some_and(|k| k.select);
                if playable && (response.clicked() || pressed) {
                    cx.sfx(Sfx::Select);
                    chosen = Some(i);
                }
            }
        });
        if let Some(i) = chosen {
            ui.ctx().data_mut(|d| d.insert_temp(picked_id, i));
            let stream = tracks[i].stream.clone();
            self.settings.launcher.music_track = stream.clone();
            self.settings.launcher.mute_music = false;
            self.want_track = Some(stream);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_step_through_choices() {
        let right = Some(NavInput {
            right: true,
            ..Default::default()
        });
        let left = Some(NavInput {
            left: true,
            ..Default::default()
        });
        let select = Some(NavInput {
            select: true,
            ..Default::default()
        });
        assert_eq!(key_choice(right, Some(0), 3), Some(1));
        assert_eq!(key_choice(right, Some(2), 3), None, "stops at the end");
        assert_eq!(key_choice(left, Some(0), 3), None);
        assert_eq!(key_choice(left, Some(2), 3), Some(1));
        assert_eq!(key_choice(select, Some(2), 3), Some(0), "A wraps round");
        assert_eq!(key_choice(None, Some(1), 3), None);

        let mut v = 0.5;
        assert!(key_slide(right, &mut v, 0.0, 1.0, 0.05));
        assert!((v - 0.55).abs() < 1e-6);
        let mut v = 0.98;
        assert!(key_slide(right, &mut v, 0.0, 1.0, 0.05));
        assert_eq!(v, 1.0);
        assert!(!key_slide(right, &mut v, 0.0, 1.0, 0.05));
        assert_eq!(key_step(left), -1);
        assert_eq!(key_step(select), 0);
        assert_eq!(region("SB4E01"), "North America");
        assert_eq!(region("SB4P01"), "Europe");
    }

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
            // Five menu items fit above the footer.
            assert!(l.menu.top() + 5.0 * MENU_TEXT * s * 1.55 < l.footer.top(), "{w}x{h}");
        }
    }
}
