//! The VR theater's room: one of the game's world maps, or Starship Mario, round the screen,
//! drawn from the game's own models, textures and animations.
//!
//! The models are read from the player's copy of the game (its `files` folder) and placed as
//! the game places them: a world map's backdrop and skies, its routes, and its galaxies'
//! miniatures on the map's points, from the map's own tables, every galaxy shown open; or the
//! Starship with its parts, seen from its deck. Each model is lit with the game's own light set
//! for its kind, from the stage's light data. Each eye's picture is written as GX commands into
//! a graphics command stream of the room's own, with guest memory of its own holding the model
//! files, so the room is drawn exactly as the game draws (and with the HD texture pack's copies
//! where the game's would be).

use sb4_formats::archive::Archive;
use sb4_formats::bcsv::{Table, Value};
use sb4_gx::{Command, CommandStream, Frame};
use sb4_j3d::anim::{ColorAnim, ColorReg, JointAnim, ShapeVisibility, TexAnim, TexSrt};
use sb4_j3d::feed::{self, Light, Lighting, Picture};
use sb4_j3d::math::{self, Mtx};
use sb4_j3d::Model;
use sb4_runtime::Mem;
use sb4_settings::VrTheme;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Instant;

/// Set in every id the room's frames carry (textures, kept geometry, frame numbers), so they
/// never meet the game's own in the renderer.
pub const ROOM_IDS: u64 = 1 << 62;

/// The nearest and farthest anything is drawn, in metres and game units.
const NEAR_METRES: f32 = 0.05;
const FAR_UNITS: f32 = 1.5e6;

/// Where the room's model files go in its guest memory: two halves of MEM2, taken in turn, so
/// that a new room is written where the one before was not.
const HALVES: [u32; 2] = [0x1000_0000, 0x1200_0000];
const HALF_SIZE: u32 = 0x0200_0000;

/// The picture's own light, for what the game's light sets do not cover: from above, a little
/// from the side and behind the seat.
const LIGHT: [f32; 3] = [0.3, -1.0, -0.6];

/// The game's animations run at 60 frames a second.
const ANIMATION_FPS: f64 = 60.0;

/// A model and its animations, read from an archive.
struct Loaded {
    model: Model,
    joints: Option<JointAnim>,
    textures: Option<(TexAnim, Vec<Option<u16>>)>,
    colors: Option<(ColorAnim, Vec<Option<u16>>)>,
    visibility: Option<ShapeVisibility>,
}

/// Which of the game's light sets a model is lit with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LightKind {
    /// The picture's own light: the skies, which the game does not light.
    Own,
    /// Planets, and the world maps' backdrops and galaxies.
    Planet,
    /// Objects and characters.
    Strong,
    /// The player, and the player's marker on a world map.
    Player,
}

/// A stage's light sets, from the game's light data.
#[derive(Default)]
struct Lights {
    planet: Option<Lighting>,
    strong: Option<Lighting>,
    player: Option<Lighting>,
}

impl Lights {
    fn get(&self, kind: LightKind) -> Option<&Lighting> {
        match kind {
            LightKind::Own => None,
            LightKind::Planet => self.planet.as_ref(),
            LightKind::Strong => self.strong.as_ref(),
            LightKind::Player => self.player.as_ref(),
        }
    }
}

/// A model placed in the room.
struct Piece {
    loaded: usize,
    /// Model space to room space; for a sky, to the eye's position in the room.
    world: Mtx,
    sky: bool,
    light: LightKind,
    /// Shapes never drawn here, whatever the model's animations say.
    hidden: Vec<u16>,
}

/// What a room is made of, read from the game's files.
struct Scene {
    theme: VrTheme,
    loaded: Vec<Loaded>,
    pieces: Vec<Piece>,
    lights: Lights,
    /// Where the seat is in the room, in game units, and which way it faces (radians about Y;
    /// 0 is down -Z).
    seat: [f32; 3],
    yaw: f32,
    /// Game units to the metre: how big the place seems.
    scale: f32,
}

/// A scene in the room's memory: where each model's file is.
struct Placed {
    scene: Scene,
    bases: Vec<u32>,
}

/// The room.
pub struct Room {
    files: PathBuf,
    stream: CommandStream,
    mem: Mem,
    frames: Receiver<Frame>,
    placed: Option<Placed>,
    /// The theme wanted, and the scene being read on a thread of its own (one at a time: the
    /// wanted one is read next if it changed meanwhile).
    wanted: VrTheme,
    loading: Option<(VrTheme, Receiver<Result<Scene, String>>)>,
    half: usize,
    started: Instant,
    commands: Vec<u8>,
}

impl Room {
    /// A room showing `theme`, read from the game's `files` folder; with `hd_keys`, the HD
    /// pack's textures where it has them. It is empty (black) until the theme has been read.
    pub fn new(files: PathBuf, theme: VrTheme, hd_keys: Option<Arc<HashSet<u64>>>) -> Room {
        let mut stream = CommandStream::new();
        let (tx, frames) = channel();
        stream.set_sink(Box::new(move |frame| {
            let _ = tx.send(frame);
        }));
        stream.set_hd_pack(hd_keys);
        // Development aid, `SB4_VR_TRACE=<first>-<last>`: the room's own frames in that range
        // are traced as the game's are with `--trace-gx`.
        if let Some((first, last)) = std::env::var("SB4_VR_TRACE").ok().and_then(|v| {
            let (a, b) = v.split_once('-').unwrap_or((&v, &v));
            Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
        }) {
            stream.set_trace(first..=last);
        }
        let mut room = Room {
            files,
            stream,
            mem: Mem::new(),
            frames,
            placed: None,
            wanted: theme,
            loading: None,
            half: 0,
            started: Instant::now(),
            commands: Vec::new(),
        };
        room.load(theme);
        room
    }

    /// Whether a theme has been read and is shown.
    pub fn ready(&self) -> bool {
        self.placed.is_some()
    }

    /// Shows `theme` from now on (once it has been read; the room before stays until then).
    pub fn set_theme(&mut self, theme: VrTheme) {
        if theme != self.wanted {
            self.wanted = theme;
            // Flicking through the themes reads only the one stopped at, after the one being read.
            if self.loading.is_none() {
                self.load(theme);
            }
        }
    }

    fn load(&mut self, theme: VrTheme) {
        let (tx, rx) = channel();
        let files = self.files.clone();
        let spawned = std::thread::Builder::new().name("vr-room".into()).spawn(move || {
            let _ = tx.send(read_scene(&files, theme));
        });
        self.loading = spawned.is_ok().then_some((theme, rx));
    }

    /// Takes a scene that has finished being read, and puts its models in memory.
    fn take_loaded(&mut self) {
        let Some((theme, rx)) = &self.loading else { return };
        let read = match rx.try_recv() {
            Ok(read) => Some(read),
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
        };
        let theme = *theme;
        self.loading = None;
        if theme != self.wanted {
            // Another theme was chosen meanwhile.
            self.load(self.wanted);
            return;
        }
        let scene = match read {
            Some(Ok(scene)) => scene,
            Some(Err(e)) => {
                eprintln!("[vr] the room could not be read: {e}");
                return;
            }
            None => return,
        };
        debug_assert_eq!(scene.theme, theme);
        self.half = (self.half + 1) % HALVES.len();
        let start = HALVES[self.half];
        let mut next = start;
        let mut bases = Vec::with_capacity(scene.loaded.len());
        for loaded in &scene.loaded {
            let len = loaded.model.bytes.len() as u32;
            if next + len > start + HALF_SIZE {
                eprintln!("[vr] the room's models do not fit in its memory");
                return;
            }
            self.mem.write_bytes(next, &loaded.model.bytes);
            bases.push(next);
            next = (next + len).next_multiple_of(32);
        }
        self.placed = Some(Placed { scene, bases });
    }

    /// The room as one eye sees it at `at`: its GX frame, made by the room's command stream.
    /// `units` is the picture's size in GX units ([`crate::renderer::Renderer::eye_units`]).
    pub fn frame(&mut self, view: &sb4_xr::View, units: (u32, u32), at: Instant) -> Option<Frame> {
        self.take_loaded();
        let frame_no = at.saturating_duration_since(self.started).as_secs_f64() * ANIMATION_FPS;
        let (eye_in_room, scale) = match &self.placed {
            Some(p) => (eye_in_room(&p.scene, view), p.scene.scale),
            None => (eye_in_room_default(view), 100.0),
        };
        let fov = view.fov;
        let eye = feed::Eye {
            view: math::inverse(&eye_in_room).unwrap_or(math::IDENTITY),
            projection: feed::perspective(fov.angle_left, fov.angle_right, fov.angle_up, fov.angle_down, NEAR_METRES * scale, FAR_UNITS),
            width: units.0,
            height: units.1,
        };
        let mut picture = Picture::begin(eye, LIGHT);
        if let Some(placed) = &self.placed {
            let scene = &placed.scene;
            let eye_at = [eye_in_room[0][3], eye_in_room[1][3], eye_in_room[2][3]];
            let mut hidden = Vec::new();
            for piece in &scene.pieces {
                let loaded = &scene.loaded[piece.loaded];
                let pose = match &loaded.joints {
                    Some(anim) => anim.pose(&loaded.model, frame_no),
                    None => loaded.model.rest_pose(),
                };
                let tex: Vec<(u16, u8, TexSrt)> = match &loaded.textures {
                    Some((anim, materials)) => {
                        anim.at(frame_no).zip(materials).filter_map(|((_, slot, srt), m)| m.map(|m| (m, slot, srt))).collect()
                    }
                    None => Vec::new(),
                };
                let colors: Vec<(u16, ColorReg, [i16; 4])> = match &loaded.colors {
                    Some((anim, materials)) => {
                        anim.at(frame_no).zip(materials).filter_map(|((_, reg, rgba), m)| m.map(|m| (m, reg, rgba))).collect()
                    }
                    None => Vec::new(),
                };
                hidden.clear();
                hidden.extend_from_slice(&piece.hidden);
                if let Some(visibility) = &loaded.visibility {
                    hidden.extend(visibility.hidden(frame_no));
                }
                let world = if piece.sky { math::mul(&math::translation(eye_at), &piece.world) } else { piece.world };
                picture.draw(&feed::Instance {
                    model: &loaded.model,
                    base: placed.bases[piece.loaded],
                    world,
                    pose: &pose,
                    tex: &tex,
                    colors: &colors,
                    lighting: scene.lights.get(piece.light),
                    hidden: &hidden,
                });
            }
        }
        self.commands.clear();
        self.commands.extend_from_slice(&picture.finish().bytes);
        let mut markers = Vec::new();
        self.stream.write(&self.commands, self.mem, &mut markers);
        let mut frame = None;
        while let Ok(f) = self.frames.try_recv() {
            frame = Some(f);
        }
        let mut frame = frame?;
        namespace(&mut frame);
        Some(frame)
    }
}

/// Marks every id in a room frame with [`ROOM_IDS`].
fn namespace(frame: &mut Frame) {
    frame.number |= ROOM_IDS;
    for u in &mut frame.uploads {
        u.id |= ROOM_IDS;
    }
    for id in frame.evictions.iter_mut().chain(frame.geometry_evictions.iter_mut()) {
        *id |= ROOM_IDS;
    }
    for g in &mut frame.geometry_uploads {
        g.id |= ROOM_IDS;
    }
    for c in &mut frame.commands {
        match c {
            Command::Draw(d) => {
                for t in d.textures.iter_mut().filter(|t| t.id != 0) {
                    t.id |= ROOM_IDS;
                }
                if d.geometry != 0 {
                    d.geometry |= ROOM_IDS;
                }
            }
            Command::CopyToTexture(t) => t.id |= ROOM_IDS,
            _ => {}
        }
    }
}

/// Where the eye is in the room, in game units, looking down its -Z: the seat's place and
/// turn, then the eye's place in the seat's space (metres, scaled) and its turn.
fn eye_in_room(scene: &Scene, view: &sb4_xr::View) -> Mtx {
    let seat = math::mul(&math::translation(scene.seat), &math::rotation_y(scene.yaw));
    math::mul(&seat, &eye_in_seat(view, scene.scale))
}

fn eye_in_room_default(view: &sb4_xr::View) -> Mtx {
    eye_in_seat(view, 100.0)
}

fn eye_in_seat(view: &sb4_xr::View, scale: f32) -> Mtx {
    let (q, p) = (view.pose.orientation, view.pose.position);
    math::from_pose([q.x, q.y, q.z, q.w], [p.x * scale, p.y * scale, p.z * scale])
}

// ---------------------------------------------------------------------------------------------
// The themes
// ---------------------------------------------------------------------------------------------

/// How big the world maps seem (game units to the metre), and where the seat is: down among
/// the map, above its route (which lies at the height of the points) and below the miniature
/// galaxies standing over them, a little in front of the nearest points, so the galaxies are
/// close and large, beyond the screen and round to both sides.
const WORLD_SCALE: f32 = 250.0;
const WORLD_SEAT_HEIGHT: f32 = 1_500.0;
const WORLD_SEAT_BACK: f32 = 4_000.0;

/// A world map's miniature galaxies stand this far above their points unless the map says;
/// the player's marker floats as high.
const MINIATURE_LIFT: f32 = 2_500.0;

/// The world maps' backdrop shapes the game shows only while a world is being entered.
const WORLD_HIDDEN_MATERIALS: [&str; 1] = ["XEnterLightMat_v"];

/// Backdrop bands that go only half way round, in front of the map (all the game's camera ever
/// sees), whose cut ends a seat that looks every way would see: a second copy of them, turned
/// round, closes the ring. World 3's star bands are half cylinders ending at the map's middle.
const WORLD_HALF_BANDS: [(u8, &[&str]); 1] = [(3, &["StarMat01_v", "StarMat02_v"])];

/// The route models are a strip 1000 units long down +X.
const ROUTE_LINE_LENGTH: f32 = 1000.0;

/// Starship Mario at about a person's size, and the seat on its deck: at the helm, in front of
/// the wheel, looking back over the deck (down -Z) with the ship all round. The seat is where
/// the eyes are, a seated person's height above the helm's floor.
const SHIP_SCALE: f32 = 100.0;
const SHIP_SEAT: [f32; 3] = [0.0, 2_150.0 + 120.0, 1_330.0];
const SHIP_YAW: f32 = 0.0;

/// Reads a theme's models and where they go.
fn read_scene(files: &Path, theme: VrTheme) -> Result<Scene, String> {
    let mut reader = Reader { objects: files.join("ObjectData"), loaded: Vec::new(), keys: Vec::new() };
    let mut pieces = Vec::new();
    let (stage, seat, yaw, scale) = match theme.world() {
        Some(world) => {
            let seat = read_world(&mut reader, &mut pieces, world)?;
            (format!("WorldMap{world:02}Galaxy"), seat, 0.0, WORLD_SCALE)
        }
        None => {
            read_ship(&mut reader, &mut pieces)?;
            ("MarioFaceShipGalaxy".to_string(), SHIP_SEAT, SHIP_YAW, SHIP_SCALE)
        }
    };
    let lights = read_lights(files, &stage);
    Ok(Scene { theme, loaded: reader.loaded, pieces, lights, seat, yaw, scale })
}

fn piece(loaded: usize, world: Mtx, light: LightKind) -> Piece {
    Piece { loaded, world, sky: false, light, hidden: Vec::new() }
}

/// Places a model, unturned, at `at`.
fn place(reader: &mut Reader, pieces: &mut Vec<Piece>, name: &str, anims: Anims, at: [f32; 3], light: LightKind) {
    match reader.load_with(name, anims) {
        Ok(loaded) => pieces.push(piece(loaded, math::translation(at), light)),
        Err(e) => eprintln!("[vr] {e}"),
    }
}

/// A world map: its skies round everything, its backdrop, its routes and points, the parts on
/// them, the galaxies' miniatures (every one shown, and open) and the player's marker at the
/// start. Gives the seat.
fn read_world(reader: &mut Reader, pieces: &mut Vec<Piece>, world: u8) -> Result<[f32; 3], String> {
    for name in ["VR_GrandGalaxy", &*format!("WorldMap{world:02}Sky")] {
        if let Ok(loaded) = reader.load(name) {
            pieces.push(Piece { sky: true, ..piece(loaded, math::IDENTITY, LightKind::Own) });
        }
    }
    let backdrop = reader.load(&format!("WorldMap{world:02}Model"))?;
    let model = &reader.loaded[backdrop].model;
    let hidden = shapes_of(model, &WORLD_HIDDEN_MATERIALS);
    pieces.push(Piece { hidden, ..piece(backdrop, math::IDENTITY, LightKind::Planet) });
    if let Some((_, bands)) = WORLD_HALF_BANDS.iter().find(|(w, _)| *w == world) {
        let bands = shapes_of(model, bands);
        let hidden = (0..model.shapes.len() as u16).filter(|s| !bands.contains(s)).collect();
        // Turned round the bands' own upright axis: the middle of their joint's space, wherever
        // that joint puts it in the map.
        let joint = bands
            .first()
            .and_then(|&s| model.shapes[s as usize].packets.first())
            .and_then(|p| p.slots.first().copied().flatten())
            .and_then(|d| model.draw_matrix_values(&model.world_matrices(&model.rest_pose())).get(d as usize).copied())
            .unwrap_or(math::IDENTITY);
        let turned = math::mul(&math::mul(&joint, &math::rotation_y(std::f32::consts::PI)), &math::inverse(&joint).unwrap_or(math::IDENTITY));
        pieces.push(Piece { hidden, ..piece(backdrop, turned, LightKind::Planet) });
    }

    let map = reader.archive(&format!("WorldMap{world:02}"))?;
    let points = map_points(&map);

    // Every point and route open; the routes a hungry Luma made in its colour.
    for point in points.values() {
        let colors = if point.color_change { "TicoBuild" } else { "Normal" };
        place(reader, pieces, "MiniRoutePoint", Anims { visibility: Some("Open"), colors: Some(colors), ..Anims::DEFAULT }, point.at, LightKind::Planet);
    }
    for link in map_links(&map) {
        let (Some(a), Some(b)) = (points.get(&link.a), points.get(&link.b)) else { continue };
        let (dx, dz) = (b.at[0] - a.at[0], b.at[2] - a.at[2]);
        let length = (dx * dx + dz * dz).sqrt();
        if length < 1.0 {
            continue;
        }
        let colors = if link.color_change { "TicoBuild" } else { "Normal" };
        match reader.load_with("MiniRouteLine", Anims { visibility: Some("Open"), colors: Some(colors), ..Anims::DEFAULT }) {
            Ok(loaded) => {
                let world = math::from_srt([length / ROUTE_LINE_LENGTH, 1.0, 1.0], [0.0, (-dz).atan2(dx), 0.0], a.at);
                pieces.push(piece(loaded, world, LightKind::Planet));
            }
            Err(e) => eprintln!("[vr] {e}"),
        }
    }

    // What stands on the points.
    for (kind, index) in map_parts(&map) {
        let Some(point) = points.get(&index) else { continue };
        let lifted = [point.at[0], point.at[1] + MINIATURE_LIFT, point.at[2]];
        match kind.as_str() {
            "WorldWarpPoint" => place(reader, pieces, "MiniWorldWarpPoint", Anims { joints: Some("Open"), textures: Some("Open"), ..Anims::DEFAULT }, point.at, LightKind::Planet),
            "StarCheckPoint" => place(reader, pieces, "MiniStarCheckPoint", Anims { joints: Some("Standby"), ..Anims::DEFAULT }, point.at, LightKind::Planet),
            "StarPieceMine" => place(reader, pieces, "MiniStarPieceMine", Anims::DEFAULT, point.at, LightKind::Planet),
            "TicoRouteCreator" => place(reader, pieces, "MiniTicoMaster", Anims::DEFAULT, lifted, LightKind::Planet),
            "EarthenPipe" => place(reader, pieces, "MiniEarthenPipe", Anims::DEFAULT, point.at, LightKind::Planet),
            _ => {}
        }
    }

    // The galaxies, at their smaller size (the game grows the one being pointed at).
    for (name, at, scale) in miniatures(&map, &points) {
        match reader.load(&name) {
            Ok(loaded) => pieces.push(piece(loaded, math::mul(&math::translation(at), &math::scale(scale)), LightKind::Planet)),
            Err(e) => eprintln!("[vr] {e}"),
        }
    }

    // The Starship's marker where the world's route starts.
    if let Some(start) = points.get(&0) {
        let at = [start.at[0], start.at[1] + MINIATURE_LIFT, start.at[2]];
        place(reader, pieces, "MiniPlayerRocket", Anims { joints: Some("Wait"), colors: Some(""), ..Anims::DEFAULT }, at, LightKind::Player);
    }

    let mut extent = [f32::MAX, f32::MIN, f32::MIN];
    for p in points.values() {
        extent = [extent[0].min(p.at[0]), extent[1].max(p.at[0]), extent[2].max(p.at[2])];
    }
    Ok(if extent[0] <= extent[1] {
        [(extent[0] + extent[1]) / 2.0, WORLD_SEAT_HEIGHT, extent[2] + WORLD_SEAT_BACK]
    } else {
        [0.0, WORLD_SEAT_HEIGHT, WORLD_SEAT_BACK]
    })
}

/// Starship Mario as the hub's stage places it once it has changed into the ship: the hull and
/// its core, the dressing room, the helm with its wheel and panel, the chimney, the tree, the
/// jets, the star list board, Lubba by the wheel and a Luma; under the first world map's sky.
fn read_ship(reader: &mut Reader, pieces: &mut Vec<Piece>) -> Result<(), String> {
    if let Ok(loaded) = reader.load("WorldMap01Sky") {
        pieces.push(Piece { sky: true, ..piece(loaded, math::scale(1.5), LightKind::Own) });
    }
    let deg = |d: f32| d.to_radians();
    let none = Some("");
    let parts: [(&str, Anims, [f32; 3], [f32; 3], LightKind); 14] = [
        ("MarioFaceShipPlanet", Anims::DEFAULT, [0.0, 0.0, 200.0], [0.0; 3], LightKind::Planet),
        ("MarioFaceShipPlanetCore", Anims::DEFAULT, [0.0, 0.0, 200.0], [0.0; 3], LightKind::Planet),
        ("ChangeRoom", Anims { joints: Some("Wait"), colors: Some("ChangeRoom"), textures: Some("ChangeRoom"), ..Anims::DEFAULT }, [0.0, 0.0, 200.0], [0.0; 3], LightKind::Strong),
        ("ItemRoomDoor", Anims::DEFAULT, [0.0, 0.0, 200.0], [0.0; 3], LightKind::Strong),
        ("WorldMapAccessPanel", Anims { joints: none, colors: Some("Yellow"), ..Anims::DEFAULT }, [-3.0, 2116.0, 1595.0], [0.0; 3], LightKind::Strong),
        ("MarioFaceShipRudder", Anims::DEFAULT, [0.0, 2293.0, 1595.0], [0.0; 3], LightKind::Strong),
        ("MarioFaceShipChimney", Anims::DEFAULT, [-780.0, 1440.0, -910.0], [0.0; 3], LightKind::Strong),
        ("PoleTreeB", Anims::DEFAULT, [900.0, 1565.0, -700.0], [0.0; 3], LightKind::Strong),
        ("MarioFaceShipJet", Anims::DEFAULT, [1414.64, 547.74, -589.55], [-39.69, 0.01, 263.79], LightKind::Strong),
        ("MarioFaceShipJet", Anims::DEFAULT, [5.78, 787.28, -1385.69], [78.27, -178.61, 1.55], LightKind::Strong),
        ("MarioFaceShipJet", Anims::DEFAULT, [-1396.05, 539.52, -557.99], [-28.17, -11.94, 89.23], LightKind::Strong),
        ("StarListBoard", Anims::DEFAULT, [469.8, 2100.0, 1031.3], [180.0, -30.0, 180.0], LightKind::Strong),
        ("Meister", Anims { joints: Some("MeisterAnim/Wait"), visibility: Some("MeisterAnim/Open"), ..Anims::DEFAULT }, [-401.2, 2130.0, 1201.7], [0.0, 157.5, 0.0], LightKind::Strong),
        ("Tico", Anims { joints: Some("Wait"), colors: none, ..Anims::DEFAULT }, [-547.0, 2130.0, -51.0], [0.0, 124.0, 0.0], LightKind::Strong),
    ];
    for (name, anims, at, rotation, light) in parts {
        match reader.load_with(name, anims) {
            Ok(loaded) => pieces.push(piece(loaded, math::from_srt([1.0; 3], rotation.map(deg), at), light)),
            Err(e) if name == "MarioFaceShipPlanet" => return Err(e),
            Err(e) => eprintln!("[vr] {e}"),
        }
    }
    Ok(())
}

/// The shapes drawn with any of the named materials.
fn shapes_of(model: &Model, materials: &[&str]) -> Vec<u16> {
    let wanted: Vec<u16> = materials.iter().filter_map(|m| model.material(m)).map(|m| m as u16).collect();
    let mut shapes: Vec<u16> = model.draws.iter().filter(|(_, m)| wanted.contains(m)).map(|&(s, _)| s).collect();
    shapes.sort_unstable();
    shapes.dedup();
    shapes
}

/// The animations a model is shown with. Each names a file in the model's archive without its
/// extension, or `"Archive/Name"` for one in another archive, or `""` for none; left out, the
/// one named like the model, or the archive's only one of its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Anims<'a> {
    joints: Option<&'a str>,
    textures: Option<&'a str>,
    colors: Option<&'a str>,
    visibility: Option<&'a str>,
}

impl Anims<'_> {
    const DEFAULT: Anims<'static> = Anims { joints: None, textures: None, colors: None, visibility: Some("") };
}

/// Reads models from `ObjectData`, each with its animations once.
struct Reader {
    objects: PathBuf,
    loaded: Vec<Loaded>,
    keys: Vec<String>,
}

impl Reader {
    fn archive(&self, name: &str) -> Result<Archive, String> {
        let path = self.objects.join(format!("{name}.arc"));
        let bytes = std::fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        Archive::open(bytes).ok_or_else(|| format!("{name}.arc is not an archive"))
    }

    fn load(&mut self, name: &str) -> Result<usize, String> {
        self.load_with(name, Anims::DEFAULT)
    }

    /// The model named like its archive, with the animations `anims` picks.
    fn load_with(&mut self, name: &str, anims: Anims) -> Result<usize, String> {
        let key = format!("{name} {anims:?}");
        if let Some(i) = self.keys.iter().position(|k| *k == key) {
            return Ok(i);
        }
        let archive = self.archive(name)?;
        let file = archive
            .find_suffix(&format!("/{name}.bdl"))
            .or_else(|| archive.find_suffix(&format!("{name}.bdl")))
            .or_else(|| archive.find_suffix(&format!("{name}.bmd")))
            .ok_or_else(|| format!("{name}.arc holds no model {name}"))?;
        let model = Model::parse(archive.bytes(file).to_vec()).ok_or_else(|| format!("{name}'s model could not be read"))?;
        let joints = self.animation(&archive, name, anims.joints, "bck").and_then(|d| JointAnim::parse(&d));
        let textures = self.animation(&archive, name, anims.textures, "btk").and_then(|d| TexAnim::parse(&d)).map(|anim| {
            let materials = materials_of(&model, anim.entries.iter().map(|e| e.material.as_str()));
            (anim, materials)
        });
        let colors = self.animation(&archive, name, anims.colors, "brk").and_then(|d| ColorAnim::parse(&d)).map(|anim| {
            let materials = materials_of(&model, anim.entries.iter().map(|e| e.material.as_str()));
            (anim, materials)
        });
        let visibility = self.animation(&archive, name, anims.visibility, "bva").and_then(|d| ShapeVisibility::parse(&d));
        self.loaded.push(Loaded { model, joints, textures, colors, visibility });
        self.keys.push(key);
        Ok(self.loaded.len() - 1)
    }

    /// One animation file's bytes, as [`Anims`] picks it.
    fn animation(&self, archive: &Archive, name: &str, pick: Option<&str>, ext: &str) -> Option<Vec<u8>> {
        let named = |archive: &Archive, file: &str| {
            archive.find_suffix(&format!("/{file}.{ext}")).or_else(|| archive.find_suffix(&format!("{file}.{ext}"))).map(|f| archive.bytes(f).to_vec())
        };
        match pick {
            Some("") => None,
            Some(pick) => match pick.split_once('/') {
                Some((other, file)) => named(&self.archive(other).ok()?, file),
                None => named(archive, pick),
            },
            None => named(archive, name).or_else(|| {
                let mut all = archive.with_extension(ext);
                let first = all.next();
                first.filter(|_| all.next().is_none()).map(|f| archive.bytes(f).to_vec())
            }),
        }
    }
}

/// The model's material named by each of `names`, if it has one.
fn materials_of<'a>(model: &Model, names: impl Iterator<Item = &'a str>) -> Vec<Option<u16>> {
    names.map(|n| model.material(n).map(|m| m as u16)).collect()
}

/// A world map's point.
struct Point {
    at: [f32; 3],
    /// Its route is drawn in the colour of one a hungry Luma made.
    color_change: bool,
}

/// A yes-or-no cell of the game's tables: "o" or "x".
fn yes(table: &Table, row: usize, column: &str) -> bool {
    table.text(row, column) == Some("o")
}

/// A world map's points that are in use: index to point.
fn map_points(map: &Archive) -> HashMap<u32, Point> {
    let Some(table) = map.find_suffix("pointpos.bcsv").and_then(|f| Table::decode(map.bytes(f))) else {
        return Default::default();
    };
    (0..table.len())
        .filter(|&row| table.text(row, "Valid") != Some("x"))
        .filter_map(|row| {
            let index = table.int(row, "Index")? as u32;
            let at = [number(&table, row, "PointPosX")?, number(&table, row, "PointPosY")?, number(&table, row, "PointPosZ")?];
            Some((index, Point { at, color_change: yes(&table, row, "ColorChange") }))
        })
        .collect()
}

/// A route between two of a world map's points.
struct Link {
    a: u32,
    b: u32,
    color_change: bool,
}

fn map_links(map: &Archive) -> Vec<Link> {
    let Some(table) = map.find_suffix("pointlink.bcsv").and_then(|f| Table::decode(map.bytes(f))) else {
        return Vec::new();
    };
    (0..table.len())
        .filter_map(|row| {
            Some(Link {
                a: table.int(row, "PointIndexA")? as u32,
                b: table.int(row, "PointIndexB")? as u32,
                color_change: yes(&table, row, "IsColorChange"),
            })
        })
        .collect()
}

/// What stands on a world map's points: (kind, point).
fn map_parts(map: &Archive) -> Vec<(String, u32)> {
    let Some(table) = map.find_suffix("pointparts.bcsv").and_then(|f| Table::decode(map.bytes(f))) else {
        return Vec::new();
    };
    (0..table.len()).filter_map(|row| Some((table.text(row, "PartsTypeName")?.to_string(), table.int(row, "PointIndex")? as u32))).collect()
}

/// A world map's galaxies' miniatures: archive name, place and scale.
fn miniatures(map: &Archive, points: &HashMap<u32, Point>) -> Vec<(String, [f32; 3], f32)> {
    let Some(table) = map.find_suffix("galaxy.bcsv").and_then(|f| Table::decode(map.bytes(f))) else {
        return Vec::new();
    };
    (0..table.len())
        .filter_map(|row| {
            let name = table.text(row, "MiniatureName")?.to_string();
            let point = points.get(&(table.int(row, "PointPosIndex")? as u32))?.at;
            let offset = ["PosOffsetX", "PosOffsetY", "PosOffsetZ"].map(|c| number(&table, row, c));
            let offset = match offset {
                [Some(x), Some(y), Some(z)] => [x, y, z],
                _ => [0.0, MINIATURE_LIFT, 0.0],
            };
            let scale = number(&table, row, "ScaleMin").unwrap_or(1.0);
            Some((name, [point[0] + offset[0], point[1] + offset[1], point[2] + offset[2]], scale))
        })
        .collect()
}

fn number(table: &Table, row: usize, column: &str) -> Option<f32> {
    match table.value(row, column)? {
        Value::Float(v) => Some(*v),
        Value::Int(v) => Some(*v as f32),
        Value::Text(_) => None,
    }
}

/// A stage's light sets: the light data's row for the area light the stage names.
fn read_lights(files: &Path, stage: &str) -> Lights {
    let open = |path: PathBuf| std::fs::read(path).ok().and_then(Archive::open);
    let Some(name) = open(files.join(format!("StageData/{stage}/{stage}Light.arc"))).and_then(|arc| {
        let table = Table::decode(arc.bytes(arc.find_suffix("light.bcsv")?))?;
        Some(table.text_bytes(0, "AreaLightName")?.to_vec())
    }) else {
        eprintln!("[vr] {stage} names no light");
        return Lights::default();
    };
    let Some(data) = open(files.join("LightData/LightData.arc")).and_then(|arc| Table::decode(arc.bytes(arc.find_suffix("lightdata.bcsv")?))) else {
        eprintln!("[vr] the light data could not be read");
        return Lights::default();
    };
    let Some(row) = (0..data.len()).find(|&row| data.text_bytes(row, "AreaLightName") == Some(&name[..])) else {
        eprintln!("[vr] {stage}'s light is not in the light data");
        return Lights::default();
    };
    let byte = |column: String| data.int(row, &column).map(|v| v.clamp(0, 255) as u8);
    let set = |kind: &str| -> Option<Lighting> {
        let light = |i: u32| -> Option<Light> {
            let color = ["R", "G", "B", "A"].map(|c| byte(format!("{kind}Light{i}Color{c}")));
            let position = ["X", "Y", "Z"].map(|c| number(&data, row, &format!("{kind}Light{i}Pos{c}")));
            Some(Light {
                color: [color[0]?, color[1]?, color[2]?, color[3]?],
                position: [position[0]?, position[1]?, position[2]?],
                follows_eye: data.int(row, &format!("{kind}Light{i}FollowCamera")).unwrap_or(0) != 0,
            })
        };
        let ambient = ["R", "G", "B", "A"].map(|c| byte(format!("{kind}Ambient{c}")));
        Some(Lighting {
            lights: [light(0)?, light(1)?],
            alpha2: byte(format!("{kind}Alpha2"))?,
            ambient: [ambient[0]?, ambient[1]?, ambient[2]?, ambient[3]?],
        })
    };
    Lights { planet: set("Planet"), strong: set("Strong"), player: set("Player") }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The game's files, where `sb4` extracts them in a checkout; the tests that need them
    /// pass without looking when they are not there.
    fn game_files() -> Option<PathBuf> {
        let files = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extracted/DATA/files");
        files.join("ObjectData/WorldMap01Model.arc").exists().then_some(files)
    }

    fn straight_ahead() -> sb4_xr::View {
        let half = 50f32.to_radians();
        sb4_xr::View {
            pose: sb4_xr::Posef::IDENTITY,
            fov: sb4_xr::Fovf { angle_left: -half, angle_right: half, angle_up: half, angle_down: -half },
        }
    }

    #[test]
    fn every_theme_is_read_and_drawn_from_the_games_files() {
        let Some(files) = game_files() else { return };
        for theme in VrTheme::ALL {
            let scene = read_scene(&files, theme).unwrap_or_else(|e| panic!("{}: {e}", theme.label()));
            let skies = scene.pieces.iter().filter(|p| p.sky).count();
            assert!(skies >= 1, "{}: no sky", theme.label());
            assert!(scene.pieces.len() > skies, "{}: nothing but sky", theme.label());
            // Every theme is lit with its stage's own light sets.
            for (kind, set) in [("planet", &scene.lights.planet), ("strong", &scene.lights.strong), ("player", &scene.lights.player)] {
                assert!(set.is_some(), "{}: no {kind} light", theme.label());
            }
            if theme.world().is_some() {
                // The backdrop, the seven galaxies' miniatures (some share one), and routes.
                assert!(scene.pieces.len() - skies >= 8, "{}: {} pieces", theme.label(), scene.pieces.len());
                let routes = scene.pieces.iter().filter(|p| scene.loaded[p.loaded].model.material("OpenMat_v").is_some()).count();
                assert!(routes > 4, "{}: {routes} route pieces", theme.label());
            }

            let mut room = Room::new(files.clone(), theme, None);
            let started = Instant::now();
            while room.placed.is_none() {
                assert!(started.elapsed().as_secs() < 30, "{}: not read in time", theme.label());
                room.take_loaded();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            for _ in 0..2 {
                let frame = room.frame(&straight_ahead(), (1024, 1024), Instant::now()).expect("a frame");
                assert!(frame.number & ROOM_IDS != 0);
                let draws: Vec<_> = frame
                    .commands
                    .iter()
                    .filter_map(|c| match c {
                        Command::Draw(d) => Some(d),
                        _ => None,
                    })
                    .collect();
                assert!(draws.len() > 10, "{}: {} draws", theme.label(), draws.len());
                assert!(frame.commands.iter().any(|c| matches!(c, Command::Present { .. })), "{}: never shown", theme.label());
                assert!(draws.iter().flat_map(|d| d.textures.iter()).all(|t| t.id == 0 || t.id & ROOM_IDS != 0));
                assert!(frame.uploads.iter().all(|u| u.id & ROOM_IDS != 0));
            }
        }
    }

    #[test]
    fn world_threes_half_star_bands_are_closed_by_a_turned_copy() {
        let Some(files) = game_files() else { return };
        let mut reader = Reader { objects: files.join("ObjectData"), loaded: Vec::new(), keys: Vec::new() };
        let mut pieces = Vec::new();
        read_world(&mut reader, &mut pieces, 3).unwrap();
        let backdrop = reader.keys.iter().position(|k| k.starts_with("WorldMap03Model")).expect("the backdrop");
        let copies: Vec<&Piece> = pieces.iter().filter(|p| p.loaded == backdrop).collect();
        assert_eq!(copies.len(), 2);
        let model = &reader.loaded[backdrop].model;
        let bands = shapes_of(model, &["StarMat01_v", "StarMat02_v"]);
        assert_eq!(bands.len(), 2);
        // The copy shows the bands alone, turned half round.
        let shown: Vec<u16> = (0..model.shapes.len() as u16).filter(|s| !copies[1].hidden.contains(s)).collect();
        assert_eq!(shown, bands);
        // Each end of the turned copy lands on the other end of the bands as the map has them.
        let joint = model.draw_matrix_values(&model.world_matrices(&model.rest_pose()))
            [model.shapes[bands[0] as usize].packets[0].slots[0].unwrap() as usize];
        for x in [211_475.0f32, -211_475.0] {
            let end = math::transform(&math::mul(&copies[1].world, &joint), [x, 0.0, 0.0]);
            let other = math::transform(&joint, [-x, 0.0, 0.0]);
            assert!((0..3).all(|k| (end[k] - other[k]).abs() < 2.0), "{end:?} {other:?}");
        }
        // Other worlds have no copy.
        let mut pieces = Vec::new();
        read_world(&mut reader, &mut pieces, 1).unwrap();
        let backdrop = reader.keys.iter().position(|k| k.starts_with("WorldMap01Model")).unwrap();
        assert_eq!(pieces.iter().filter(|p| p.loaded == backdrop).count(), 1);
    }

    #[test]
    fn flicking_through_the_themes_reads_one_at_a_time_and_ends_on_the_last() {
        let Some(files) = game_files() else { return };
        let mut room = Room::new(files, VrTheme::World1, None);
        let mut reads = 1;
        for theme in [VrTheme::World2, VrTheme::World3, VrTheme::Starship, VrTheme::World5] {
            room.set_theme(theme);
            // Still reading the first: nothing new is started.
            assert_eq!(room.loading.as_ref().map(|(t, _)| *t), Some(VrTheme::World1));
        }
        let started = Instant::now();
        let mut last = Some(VrTheme::World1);
        while room.placed.as_ref().is_none_or(|p| p.scene.theme != VrTheme::World5) {
            assert!(started.elapsed().as_secs() < 60, "not read in time");
            room.take_loaded();
            let now = room.loading.as_ref().map(|(t, _)| *t);
            if now.is_some() && now != last {
                reads += 1;
            }
            last = now;
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // The first, then straight to the last one wanted.
        assert_eq!(reads, 2);
        assert!(room.loading.is_none());
    }

    #[test]
    fn the_world_maps_routes_point_from_one_point_to_the_next() {
        let Some(files) = game_files() else { return };
        let mut reader = Reader { objects: files.join("ObjectData"), loaded: Vec::new(), keys: Vec::new() };
        let mut pieces = Vec::new();
        read_world(&mut reader, &mut pieces, 1).unwrap();
        let map = reader.archive("WorldMap01").unwrap();
        let points = map_points(&map);
        let lines: Vec<&Piece> = pieces.iter().filter(|p| reader.keys[p.loaded].starts_with("MiniRouteLine ")).collect();
        assert!(!lines.is_empty());
        for line in &lines {
            // The strip's far end lands on a point.
            let end = math::transform(&line.world, [ROUTE_LINE_LENGTH, 0.0, 0.0]);
            let near = points.values().any(|p| (p.at[0] - end[0]).abs() < 1.0 && (p.at[2] - end[2]).abs() < 1.0);
            assert!(near, "a route ends at {end:?}, on no point");
        }
        // Every route shows its open look, not its closed one.
        let line = &reader.loaded[lines[0].loaded];
        let hidden: Vec<u16> = line.visibility.as_ref().expect("Open.bva").hidden(0.0).collect();
        let closed = line.model.material("CloseMat_v").unwrap() as u16;
        assert!(line.model.draws.iter().filter(|(_, m)| *m == closed).all(|(s, _)| hidden.contains(s)));
    }
}
