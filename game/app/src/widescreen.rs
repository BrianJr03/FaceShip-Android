//! Ultrawide: the game's own 16:9 support, widened to any aspect ratio.
//!
//! With the console set to 16:9 the game draws a 640×456 framebuffer that the video interface
//! stretches to 16:9. It then works in a "layout width" of 812 units by 456 (608 in 4:3): the
//! camera's aspect ratio is that width over the height, some full-screen 2D spans it, and so does
//! the pointer. The port asks for a layout width that matches the picture's aspect ratio instead,
//! so everything that follows that width widens with it, and the renderer draws the 640-pixel
//! framebuffer correspondingly wider. Culling keeps its own copy of the 16:9 shape and is changed
//! to match.
//!
//! Menus and the HUD are layouts made for a 608×456 (4:3) screen and drawn across the whole
//! picture. Their "location adjust" panes anchor parts of the screen: an anchor's position spreads
//! with the picture, so a counter placed near the 4:3 edge sits near the 16:9 edge, while what
//! hangs from it is narrowed by 608/812 to keep its shape. The port narrows by 608 over the wider
//! layout width instead, and then either leaves the anchors where they spread to (HUD at the
//! screen edges) or pulls them in to where they sit on a 16:9 screen (HUD in a centred 16:9
//! area). On top of that:
//!
//! - Backdrops: pictures made to cover a whole 16:9 screen (810 to 832 units wide under an
//!   anchor: menu backdrops, cinema bars) are stretched to cover the wider one, edge to edge.
//!   They are known by their own size, so text or a glow that grows through that width as it
//!   pops in is never taken for one.
//! - Banners: groups of panes with no anchor at all ("You got a Power Star!", "Time's up!") would
//!   stretch with the picture; they are narrowed back to their 16:9 shape about the group's
//!   position, which is left where it is. Panes wide enough to cover the picture are left to
//!   cover it.
//! - An anchor inside an anchor (the pointer's arrows) is narrowed by the console's 608/812, not
//!   the port's, so the two levels together keep the console's shape.
//! - In the centred HUD, a pane hanging from an anchor the layout docks to the screen is not drawn
//!   while it lies wholly outside the 16:9 area, where the console's screen edge hides it, so
//!   panels the game parks just past that edge (the low-battery notice, a menu's Exit label) do
//!   not sit beside it. Nothing is cut: a pane reaching into the 16:9 area, such as the title
//!   logo's glow or a panel sliding in, is drawn whole. Layouts that code moves around the
//!   picture (the pointer, speech balloons) are left alone.
//!
//! A few 3D models are framed to cover a 16:9 picture and no more: the sky on the prologue's
//! story-book page, the galaxy and space screen wipes (only a 16:9 hexagon of them is solid),
//! the scenario select's sky and the heat-shimmer board. They are widened in x to cover the
//! wider picture.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use sb4_runtime::{Cpu, Mem, ps::Ps};

/// The game's layout width on a 16:9 console.
const NATIVE_WIDTH: u32 = 812;

/// The aspect ratio the game's 16:9 mode stands for.
pub const NATIVE_ASPECT: f64 = 16.0 / 9.0;

/// The width of the space layouts are made in, and drawn across the whole picture.
const LAYOUT_SPACE_WIDTH: f32 = 608.0;

/// The narrowing anchored panes get on a 16:9 console (608/812), in the game's constant data.
/// Its only reader is the layout setup at 0x8047bb20, which hands it to each layout's draw info.
const HUD_SCALE: u32 = 0x807e_14f4;

/// nw4r layout draw info: the anchors' narrowing across (from [`HUD_SCALE`]), the flag byte,
/// and its "location adjust" bit.
const DRAW_INFO_ADJUST_X: u32 = 0x44;
const DRAW_INFO_FLAGS: u32 = 0x50;
const DRAW_INFO_LOCATION_ADJUST: u8 = 0x20;

/// nw4r layout pane (as `Pane::CalculateMtx` at 0x805a7390 and `Pane::Draw` at 0x805a7690 read
/// it). Children are a linked list: the list's node is at `PANE_CHILDREN`, each child's at
/// `PANE_LINK` into the child, and each node starts with the next one.
const PANE_LINK: u32 = 0x04;
const PANE_PARENT: u32 = 0x0c;
const PANE_CHILDREN: u32 = 0x14;
const PANE_TRANSLATE_X: u32 = 0x2c;
const PANE_WIDTH: u32 = 0x4c;
/// The pane's matrix into the layout's view, 3×4 row-major; row 0 gives x.
const PANE_GLOBAL_MATRIX: u32 = 0x84;
const PANE_BASE_POSITION: u32 = 0xba;
const PANE_FLAGS: u32 = 0xbb;
const PANE_NAME: u32 = 0xbc;
const PANE_VISIBLE: u8 = 0x01;
const PANE_LOCATION_ADJUST: u8 = 0x04;
/// The class of a plain pane, which draws nothing itself, and of a picture (the others are text
/// and windows).
const NULL_PANE_VTABLE: u32 = 0x8070_c3a0;
const PICTURE_VTABLE: u32 = 0x8070_c468;

/// How wide, as a share of a 16:9 screen, a pane must be on a 16:9 console to count as made to
/// cover it. The game's backdrops are 810 to 832 units wide, against 812 for the screen.
const COVERS_16_9: std::ops::RangeInclusive<f32> = 0.97..=1.1;

/// A pane not under any anchor this wide (in 608 units) covers the picture whatever its width.
const COVERS_PICTURE: f32 = 0.97 * LAYOUT_SPACE_WIDTH;

/// Backdrops are stretched this little bit past the picture's edges, so rounding never leaves a
/// hairline.
const OVERSCAN: f32 = 1.002;



/// The layout width in use.
static LAYOUT_WIDTH: AtomicU32 = AtomicU32::new(NATIVE_WIDTH);

/// The HUD's anchors stay where they spread to, at the edges of a wider picture.
static HUD_AT_EDGES: AtomicBool = AtomicBool::new(false);

/// Development aid: print every layout pane's placement while set.
static TRACE: AtomicBool = AtomicBool::new(false);

/// Set while the story-book page's camera works out its projection: it keeps the 16:9 shape.
static STORY_PAGE_CAMERA: AtomicBool = AtomicBool::new(false);

/// Where the scene draw's call to set the story-book page's 15° field of view returns to.
const STORY_PAGE_FOVY_RETURN: u32 = 0x8045_251c;

/// Development aid: print every layout pane's placement while `on` (`--trace-panes`).
pub fn trace(on: bool) {
    TRACE.store(on, Ordering::Relaxed);
}

unsafe extern "Rust" {
    /// The render mode's framebuffer height (456).
    safe fn fn_8001c5f0(c: &mut Cpu);
    /// nw4r `Pane::CalculateMtx(this, drawInfo)`: the pane's matrices, then its children's.
    safe fn orig_fn_805a7390(c: &mut Cpu);
    /// Sets the camera's vertical field of view (f1) and rebuilds its projection.
    safe fn orig_fn_8001cf00(c: &mut Cpu);
    /// The prologue actor's `init(this, placement)`: makes its models and layouts.
    safe fn orig_fn_80141060(c: &mut Cpu);
    /// nw4r `Pane::Draw(this, drawInfo)`: if the pane is visible, the pane itself (`DrawSelf`,
    /// from its class), then its children.
    safe fn orig_fn_805a7690(c: &mut Cpu);
    /// The screen wipes' `init(this)`: makes their camera and their three models.
    safe fn orig_fn_80454010(c: &mut Cpu);
    /// The scenario select layout's appearance: places its sky model and starts its animations.
    safe fn orig_fn_8048d650(c: &mut Cpu);
    /// The heat-shimmer board's placement in front of the camera, every frame.
    safe fn orig_fn_80474780(c: &mut Cpu);
}

/// The prologue actor's sky model (`PeachPrologueSky`), as a field of the actor.
const PROLOGUE_SKY: u32 = 0x94;
/// How much wider than the picture the prologue's sky is made.
const PROLOGUE_SKY_MARGIN: f32 = 1.1;
/// An actor's scale (x, y, z), after its translation and rotation.
const ACTOR_SCALE_X: u32 = 0x2c;
/// The screen wipes' models (clouds, galaxy, space), as fields of the wipes. Each is a model
/// placed at the origin before the wipes' own camera.
const WIPE_MODELS: [u32; 3] = [0x2c, 0x30, 0x34];
/// The scenario select layout's sky model (`ScenarioSelectSky`), as a field of the layout.
const SCENARIO_SKY: u32 = 0x6c;
/// The framebuffer height the camera's aspect ratio is over.
const FRAME_HEIGHT: f32 = 456.0;

/// How much to widen in x a model that covers a picture `covers` wide (an aspect ratio) before
/// the camera, so it covers the picture with `margin` to spare; 1 if it already does.
fn model_stretch(width: u32, covers: f32, margin: f32) -> f32 {
    if width <= NATIVE_WIDTH {
        return 1.0;
    }
    (width as f32 / FRAME_HEIGHT / covers * margin).max(1.0)
}

/// Widens a model in x by [`model_stretch`].
fn widen_model(mem: Mem, model: u32, covers: f32, margin: f32) {
    let stretch = model_stretch(LAYOUT_WIDTH.load(Ordering::Relaxed), covers, margin);
    if model != 0 && stretch != 1.0 {
        mem.wf32(model + ACTOR_SCALE_X, mem.rf32(model + ACTOR_SCALE_X) * stretch);
    }
}

/// The screen wipes between areas. The galaxy and space wipes are a tunnel of see-through
/// clouds around a solid hexagon exactly as wide as a 16:9 picture, so a wider picture would
/// show the scene through its sides; the cloud wipe's sky falls just short of 32:9 in the
/// corners. All three are widened, with a little to spare.
#[unsafe(no_mangle)]
pub fn hle_wipe_init(c: &mut Cpu) {
    let (wipes, mem) = (c.r[3], c.mem);
    orig_fn_80454010(c);
    for field in WIPE_MODELS {
        widen_model(mem, mem.r32(wipes + field), NATIVE_ASPECT as f32, 1.02);
    }
}

/// The scenario select's appearance. Its backdrop is a flat sky model before a camera of its
/// own, covering a picture 1.83 wide: widened to cover the whole picture.
#[unsafe(no_mangle)]
pub fn hle_scenario_sky(c: &mut Cpu) {
    let (layout, mem) = (c.r[3], c.mem);
    orig_fn_8048d650(c);
    widen_model(mem, mem.r32(layout + SCENARIO_SKY), 1.83, 1.03);
}

/// The heat-shimmer board, a flat model placed in front of the camera every frame that
/// distorts what is behind it (lava, the desert). It covers a picture 1.93 wide at the usual
/// field of view, so a wider one would shimmer only in its middle; it is widened, with a
/// tenth to spare for cameras that see wider.
#[unsafe(no_mangle)]
pub fn hle_shimmer_board(c: &mut Cpu) {
    let (board, mem) = (c.r[3], c.mem);
    orig_fn_80474780(c);
    widen_model(mem, board, 1.93, 1.1);
}

/// The layout width for a picture of the given aspect ratio: the 16:9 width scaled by how much
/// wider the picture is, so the camera and the full-screen 2D keep the vertical extent and shape
/// they have on a 16:9 console, rounded to an even number so its centre is a whole unit.
pub fn layout_width(aspect: f64) -> u32 {
    let aspect = if aspect.is_finite() && aspect > 0.0 { aspect } else { NATIVE_ASPECT };
    // At least the 16:9 width: a narrower picture keeps the game's 16:9 view and gets bars.
    let width = (f64::from(NATIVE_WIDTH) * aspect / NATIVE_ASPECT).max(f64::from(NATIVE_WIDTH));
    2 * (width / 2.0).round() as u32
}

/// Sets the picture's aspect ratio, and whether the HUD goes to the edges of a wider picture
/// (or stays in a centred 16:9 area). Call it once the game's code is in memory and before it
/// starts: the game reads the width while it sets up its cameras and layouts.
pub fn configure(mem: &Mem, aspect: f64, hud_at_edges: bool) {
    let width = layout_width(aspect);
    LAYOUT_WIDTH.store(width, Ordering::Relaxed);
    HUD_AT_EDGES.store(hud_at_edges, Ordering::Relaxed);
    mem.wf32(HUD_SCALE, LAYOUT_SPACE_WIDTH / width as f32);
}

/// The game's layout width (`r3`): 608 or 812 by the console's aspect setting; here the width
/// for the picture's aspect ratio.
#[unsafe(no_mangle)]
pub fn hle_layout_width(c: &mut Cpu) {
    let story_page = STORY_PAGE_CAMERA.load(Ordering::Relaxed);
    c.r[3] = if story_page { NATIVE_WIDTH } else { LAYOUT_WIDTH.load(Ordering::Relaxed) };
}

/// The prologue actor's setup. The picture on the story-book page is its sky model, three flat
/// planes of stars and clouds that the opening's camera frames to exactly 16:9, so a wider
/// picture would show past their sides. The model is widened to match: x scale × W/812, and a
/// tenth more, since the camera is not quite centred on the model and the widening is about
/// the model's own origin.
#[unsafe(no_mangle)]
pub fn hle_prologue_init(c: &mut Cpu) {
    let (actor, mem) = (c.r[3], c.mem);
    orig_fn_80141060(c);
    let width = LAYOUT_WIDTH.load(Ordering::Relaxed);
    let sky = mem.r32(actor + PROLOGUE_SKY);
    if width != NATIVE_WIDTH && sky != 0 {
        let scale = mem.rf32(sky + ACTOR_SCALE_X);
        mem.wf32(sky + ACTOR_SCALE_X, scale * width as f32 / NATIVE_WIDTH as f32 * PROLOGUE_SKY_MARGIN);
    }
}

/// The camera's field-of-view setter. The prologue's story-book page (also the Tico and Koopa
/// story pages and the ending's) is drawn in a pass of its own: the scene draw narrows the
/// field of view to 15°, which rebuilds the projection, draws the page, then puts it back.
/// The page is framed to cover a 16:9 picture and no more, so a wider picture would show the
/// scene behind it at the sides. For that one projection the camera keeps the 16:9 shape, so
/// the page is drawn stretched across the whole picture; the page shows a copy of the
/// framebuffer, which stretches with it. Culling stays wide.
#[unsafe(no_mangle)]
pub fn hle_set_fovy(c: &mut Cpu) {
    let story_page = c.lr == STORY_PAGE_FOVY_RETURN && LAYOUT_WIDTH.load(Ordering::Relaxed) != NATIVE_WIDTH;
    STORY_PAGE_CAMERA.store(story_page, Ordering::Relaxed);
    orig_fn_8001cf00(c);
    STORY_PAGE_CAMERA.store(false, Ordering::Relaxed);
}

/// The aspect ratio the culling frustum is built with (`f1`): 812 over the framebuffer height
/// on the console, whatever the aspect setting; here the layout width over that height, the same
/// ratio the camera's projection uses.
#[unsafe(no_mangle)]
pub fn hle_cull_aspect(c: &mut Cpu) {
    fn_8001c5f0(c);
    let height = f64::from(c.r[3]);
    c.f[1] = Ps::s(f64::from(LAYOUT_WIDTH.load(Ordering::Relaxed)) / height);
}

/// Whether a pane `width` units wide in the layout's view, under an anchor, was made to cover a
/// 16:9 screen; `widen` is the layout width over the 16:9 one.
fn covers_16_9(width: f32, widen: f32) -> bool {
    COVERS_16_9.contains(&(width * widen / LAYOUT_SPACE_WIDTH))
}

/// How much to stretch a backdrop `width` units wide in the layout's view so it covers the
/// picture edge to edge: by the widening, and by a little more for one that falls a unit or two
/// short of the 16:9 screen on the console (810 wide against 812).
fn backdrop_stretch(width: f32, widen: f32) -> f32 {
    let share = width * widen / LAYOUT_SPACE_WIDTH;
    widen * (1.0 / share).max(1.0) * OVERSCAN
}

/// Whether any of `pane`'s ancestors is an anchor.
fn anchored_above(mem: Mem, pane: u32) -> bool {
    let mut p = mem.r32(pane + PANE_PARENT);
    // Layouts are shallow; the bound only guards against a damaged tree.
    for _ in 0..64 {
        if p == 0 {
            return false;
        }
        if mem.r8(p + PANE_FLAGS) & PANE_LOCATION_ADJUST != 0 {
            return true;
        }
        p = mem.r32(p + PANE_PARENT);
    }
    false
}

/// Whether an anchored pane is a picture of a 16:9 screen's width at its own size: a backdrop,
/// if it is drawn that wide too.
fn backdrop_sized(mem: Mem, pane: u32) -> bool {
    mem.r32(pane) == PICTURE_VTABLE && COVERS_16_9.contains(&(mem.rf32(pane + PANE_WIDTH) / NATIVE_WIDTH as f32))
}

/// Whether `pane` or anything under it is an anchor.
fn holds_anchor(mem: Mem, pane: u32) -> bool {
    let mut stack = vec![pane];
    let mut visited = 0;
    while let Some(p) = stack.pop() {
        visited += 1;
        // A damaged tree is left alone, as if anchored.
        if visited > 4096 || p == 0 {
            return true;
        }
        if mem.r8(p + PANE_FLAGS) & PANE_LOCATION_ADJUST != 0 {
            return true;
        }
        let list = p + PANE_CHILDREN;
        let mut node = mem.r32(list);
        for _ in 0..1024 {
            if node == list || node == 0 {
                break;
            }
            stack.push(node - PANE_LINK);
            node = mem.r32(node);
        }
    }
    false
}

/// For a pane under no anchor: the top-level group it belongs to (the root pane's child it hangs
/// from, or itself), if that group holds no anchor at all. `None` for the root pane.
fn free_group(mem: Mem, pane: u32) -> Option<u32> {
    let mut group = pane;
    for _ in 0..64 {
        let parent = mem.r32(group + PANE_PARENT);
        if parent == 0 {
            return None;
        }
        if mem.r32(parent + PANE_PARENT) == 0 {
            return (!holds_anchor(mem, group)).then_some(group);
        }
        group = parent;
    }
    None
}

/// Scales what a global matrix maps to across by `factor`, about `origin` (in the layout's view).
fn narrow(mem: Mem, matrix: u32, origin: f32, factor: f32) {
    for i in 0..3 {
        mem.wf32(matrix + 4 * i, mem.rf32(matrix + 4 * i) * factor);
    }
    let x = mem.rf32(matrix + 12);
    mem.wf32(matrix + 12, origin + (x - origin) * factor);
}

/// A layout pane's matrices, widened: see the module notes. The game calls this for every pane
/// of every layout it draws, each frame, parents before children.
#[unsafe(no_mangle)]
pub fn hle_pane_matrix(c: &mut Cpu) {
    let width = LAYOUT_WIDTH.load(Ordering::Relaxed);
    let (pane, info, mem) = (c.r[3], c.r[4], c.mem);
    if width == NATIVE_WIDTH || mem.r8(info + DRAW_INFO_FLAGS) & DRAW_INFO_LOCATION_ADJUST == 0 {
        orig_fn_805a7390(c);
        if TRACE.load(Ordering::Relaxed) {
            trace_pane(mem, pane, info, false);
        }
        return;
    }
    let widen = width as f32 / NATIVE_WIDTH as f32;
    let anchor = mem.r8(pane + PANE_FLAGS) & PANE_LOCATION_ADJUST != 0;
    let under_anchor = anchored_above(mem, pane);
    // A top-level anchor's position is in the whole picture's units: pull it in to where it sits
    // in a centred 16:9 area. Anchors further down are placed inside an anchor already.
    let pulled_in = (anchor && !under_anchor && !HUD_AT_EDGES.load(Ordering::Relaxed)).then(|| {
        let x = mem.rf32(pane + PANE_TRANSLATE_X);
        mem.wf32(pane + PANE_TRANSLATE_X, x / widen);
        x
    });
    // An anchor inside an anchor: its outer anchor has made up for the wider picture already.
    let nested = (anchor && under_anchor).then(|| {
        let adjust = mem.rf32(info + DRAW_INFO_ADJUST_X);
        mem.wf32(info + DRAW_INFO_ADJUST_X, LAYOUT_SPACE_WIDTH / NATIVE_WIDTH as f32);
        adjust
    });
    orig_fn_805a7390(c);
    if let Some(x) = pulled_in {
        mem.wf32(pane + PANE_TRANSLATE_X, x);
    }
    if let Some(adjust) = nested {
        mem.wf32(info + DRAW_INFO_ADJUST_X, adjust);
    }
    // The children have their matrices from this pane's by now, so changing this pane's own
    // matrix changes only what it draws itself.
    let m = pane + PANE_GLOBAL_MATRIX;
    if anchor || under_anchor {
        let drawn = mem.rf32(pane + PANE_WIDTH) * mem.rf32(m).hypot(mem.rf32(m + 16));
        if backdrop_sized(mem, pane) && covers_16_9(drawn, widen) {
            narrow(mem, m, 0.0, backdrop_stretch(drawn, widen));
        }
    } else if mem.r32(pane) != NULL_PANE_VTABLE && mem.rf32(pane + PANE_WIDTH) < COVERS_PICTURE {
        if let Some(group) = free_group(mem, pane) {
            // The group's matrix is as laid out still: it is narrowed once its children are.
            let origin = mem.rf32(group + PANE_GLOBAL_MATRIX + 12);
            narrow(mem, m, origin, 1.0 / widen);
        }
    }
    if TRACE.load(Ordering::Relaxed) {
        trace_pane(mem, pane, info, anchor || under_anchor);
    }
}

/// The left and right edges in the layout's view of a pane `size` units big, placed by `base`
/// (nw4r's base position: across + 3 × down) and drawn with matrix row 0 `[m00, m01, _, m03]`.
fn drawn_across(size: (f32, f32), base: u8, row0: [f32; 4]) -> (f32, f32) {
    let (w, h) = size;
    let left = match base % 3 {
        0 => 0.0,
        1 => -w / 2.0,
        _ => -w,
    };
    let top = match base / 3 {
        0 => 0.0,
        1 => h / 2.0,
        _ => h,
    };
    let xs = [(left, top), (left + w, top), (left, top - h), (left + w, top - h)].map(|(x, y)| row0[0] * x + row0[1] * y + row0[3]);
    (xs.iter().copied().fold(f32::INFINITY, f32::min), xs.iter().copied().fold(f32::NEG_INFINITY, f32::max))
}

/// Whether edges `(left, right)` in the layout's view lie wholly outside the centred 16:9 area of
/// a picture `width` layout units wide (the view is ±304 across the whole picture).
fn outside_16_9((left, right): (f32, f32), width: u32) -> bool {
    let half = LAYOUT_SPACE_WIDTH / 2.0 * NATIVE_WIDTH as f32 / width as f32;
    right <= -half || left >= half
}

/// Whether a pane hangs from (or is) an anchor that its layout docks to the screen: one whose
/// parent sits at the layout's origin, unscaled. The pointer's anchor hangs from a root pane the
/// game moves to where the remote points, so it is not docked.
fn docked(mem: Mem, pane: u32) -> bool {
    let mut top_anchor = None;
    let mut p = pane;
    for _ in 0..64 {
        if p == 0 {
            break;
        }
        if mem.r8(p + PANE_FLAGS) & PANE_LOCATION_ADJUST != 0 {
            top_anchor = Some(p);
        }
        p = mem.r32(p + PANE_PARENT);
    }
    let Some(anchor) = top_anchor else { return false };
    let parent = mem.r32(anchor + PANE_PARENT);
    if parent == 0 {
        return true;
    }
    let m = parent + PANE_GLOBAL_MATRIX;
    (mem.rf32(m) - 1.0).abs() < 1e-3 && mem.rf32(m + 12).abs() < 0.5
}

/// A layout pane drawn, with its children. In the centred HUD, a docked pane wholly outside the
/// 16:9 area is not drawn itself: see the module notes. For the call it takes the class of a
/// plain pane, which draws nothing itself; its children are drawn as usual.
#[unsafe(no_mangle)]
pub fn hle_pane_draw(c: &mut Cpu) {
    let width = LAYOUT_WIDTH.load(Ordering::Relaxed);
    let (pane, info, mem) = (c.r[3], c.r[4], c.mem);
    let class = mem.r32(pane);
    let hidden = width != NATIVE_WIDTH
        && !HUD_AT_EDGES.load(Ordering::Relaxed)
        && class != NULL_PANE_VTABLE
        && mem.r8(info + DRAW_INFO_FLAGS) & DRAW_INFO_LOCATION_ADJUST != 0
        && mem.r8(pane + PANE_FLAGS) & PANE_VISIBLE != 0
        && !backdrop_sized(mem, pane)
        && docked(mem, pane)
        && outside_16_9(pane_across(mem, pane), width);
    if !hidden {
        orig_fn_805a7690(c);
        return;
    }
    if TRACE.load(Ordering::Relaxed) {
        eprintln!("[panes] {info:08x} {:<16} not drawn: past the 16:9 edge", pane_name(mem, pane));
    }
    mem.w32(pane, NULL_PANE_VTABLE);
    orig_fn_805a7690(c);
    mem.w32(pane, class);
}

/// A pane's name, for tracing.
fn pane_name(mem: Mem, pane: u32) -> String {
    (0..16).map(|i| mem.r8(pane + PANE_NAME + i)).take_while(|&b| b != 0).map(char::from).collect()
}

/// A pane's left and right edges in the layout's view, as last laid out.
fn pane_across(mem: Mem, pane: u32) -> (f32, f32) {
    let m = pane + PANE_GLOBAL_MATRIX;
    let size = (mem.rf32(pane + PANE_WIDTH), mem.rf32(pane + PANE_WIDTH + 4));
    drawn_across(size, mem.r8(pane + PANE_BASE_POSITION), [mem.rf32(m), mem.rf32(m + 4), 0.0, mem.rf32(m + 12)])
}

/// Prints where a pane landed: its name, class (vtable), flags, size, and its left and right
/// edges in the layout's view (±304 is the picture's edge).
fn trace_pane(mem: Mem, pane: u32, info: u32, anchored: bool) {
    let name = pane_name(mem, pane);
    let (w, h) = (mem.rf32(pane + PANE_WIDTH), mem.rf32(pane + PANE_WIDTH + 4));
    let (left, right) = pane_across(mem, pane);
    let flags = mem.r8(pane + PANE_FLAGS);
    eprintln!(
        "[panes] {info:08x} {name:<16} vt {:08x} flags {flags:02x}{} size {w:.0}x{h:.0} x {left:.1}..{right:.1}",
        mem.r32(pane),
        if anchored { " anchored" } else { "" },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_are_widened_to_cover_the_picture() {
        let width = |aspect: f32| (aspect * FRAME_HEIGHT) as u32;
        // 16:9 and narrower are left as they are.
        assert_eq!(model_stretch(NATIVE_WIDTH, 1.0, 1.02), 1.0);
        assert_eq!(model_stretch(width(4.0 / 3.0), 1.0, 1.02), 1.0);
        // A model framed to 16:9 at 32:9: twice as wide, and a little more.
        assert!((model_stretch(width(32.0 / 9.0), 16.0 / 9.0, 1.02) - 2.04).abs() < 0.01);
        // Wide enough already: as it is.
        assert_eq!(model_stretch(width(21.0 / 9.0), 3.0, 1.0), 1.0);
        // The scenario select's sky covers 21:9 and 32:9 once widened.
        for aspect in [21.0 / 9.0, 64.0 / 27.0, 32.0 / 9.0] {
            assert!(1.83 * model_stretch(width(aspect), 1.83, 1.03) >= aspect);
        }
    }

    #[test]
    fn widths_follow_the_aspect_ratio() {
        assert_eq!(layout_width(16.0 / 9.0), 812);
        assert_eq!(layout_width(64.0 / 27.0), 1082);
        assert_eq!(layout_width(32.0 / 9.0), 1624);
        // Narrower than 16:9 keeps the 16:9 view.
        assert_eq!(layout_width(4.0 / 3.0), 812);
        assert_eq!(layout_width(f64::NAN), 812);
    }

    #[test]
    fn backdrops_reach_the_edges() {
        // At 32:9 an anchored pane is narrowed by 608/1624; stretched, an 812-wide one spans
        // the 608-unit picture and a little more, and so does an 810-wide one.
        for units in [810.0f32, 812.0, 832.0] {
            let drawn = units * 608.0 / 1624.0;
            let spans = drawn * backdrop_stretch(drawn, 2.0);
            assert!(spans >= 608.0, "{units} wide spans {spans}");
            assert!(spans <= 608.0 * 1.03 * OVERSCAN, "{units} wide spans {spans}");
        }
    }

    #[test]
    fn panes_are_placed_by_their_base_position() {
        let at = |base, row0| drawn_across((100.0, 40.0), base, row0);
        let plain = [1.0, 0.0, 0.0, 10.0];
        assert_eq!(at(0, plain), (10.0, 110.0));
        assert_eq!(at(4, plain), (-40.0, 60.0));
        assert_eq!(at(8, plain), (-90.0, 10.0));
        // Turned a quarter: across comes from the height.
        assert_eq!(at(4, [0.0, -1.0, 0.0, 0.0]), (-20.0, 20.0));
    }

    #[test]
    fn only_panes_wholly_past_the_16_9_edge_are_outside() {
        // At 32:9 the 16:9 area is ±152 of the view's ±304.
        assert!(outside_16_9((153.0, 200.0), 1624));
        assert!(outside_16_9((-250.0, -152.0), 1624));
        assert!(!outside_16_9((140.0, 200.0), 1624));
        // A glow across the whole area.
        assert!(!outside_16_9((-215.0, 215.0), 1624));
        assert!(!outside_16_9((153.0, 200.0), 812));
    }

    #[test]
    fn only_16_9_wide_panes_are_stretched() {
        // At 32:9 an anchored pane is narrowed by 608/1624.
        let narrowed = |units: f32| units * 608.0 / 1624.0;
        assert!(covers_16_9(narrowed(812.0), 2.0));
        assert!(covers_16_9(narrowed(832.0), 2.0));
        // A dialog, and a wipe made far bigger than the screen.
        assert!(!covers_16_9(narrowed(700.0), 2.0));
        assert!(!covers_16_9(narrowed(2359.0), 2.0));
    }
}
