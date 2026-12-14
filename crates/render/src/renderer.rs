//! Draws [`Frame`]s: the game's embedded framebuffer becomes a Vulkan render target, and each
//! display copy is scaled onto the window.
//!
//! The game draws a 640×456 picture (in a 640×528 framebuffer) that the console shows at 16:9;
//! the port shows it at any aspect ratio, the game having widened what it draws to match (see
//! the game's `widescreen` module). So the render target is scaled separately across and down:
//! its picture has the size, and so the shape, the picture has on screen, times the internal
//! resolution setting.

use crate::gpu::{Allocator, Arena, Gpu, HostBuffer, Image, Result, StagingAhead, Swapchain, barrier};
use crate::overlay::{self, Canvas, Facts, Overlay};
use crate::specialize::{self, Job, Pool, Words};
use crate::watch::{self, Stage};
use ash::vk;
use sb4_gx::frame::{Blocks, CONSTANT_ALPHA, Command, CopyDetail, CopyFilter, CopyRead, Draw, Frame, Rect, RenderState, TextureBinding, TextureCopy, Topology, sampler};
use sb4_gx::hash::{FastMap, FastSet};
use sb4_gx::texture::PaintedMips;
use sb4_settings::TextureFilter;
use sb4_gx::vertex::VERTEX_SIZE;
use crate::hd::{HdLoader, Loaded};
use crate::stats::{self, FrameLog};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

pub(crate) const FRAMES_IN_FLIGHT: usize = 2;
pub const EFB_WIDTH: u32 = 640;
pub const EFB_HEIGHT: u32 = 528;
/// The framebuffer lines the picture shows.
const PICTURE_LINES: u32 = 456;
/// Limits on the internal resolution, as a multiple of the picture's size on screen.
const MIN_SCALE: f32 = 0.25;
const MAX_SCALE: f32 = 8.0;
const COLOR_FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;
const DEPTH_FORMAT: vk::Format = vk::Format::D32_SFLOAT;

/// Timestamp queries a frame writes (see `PerFrame::queries`).
const QUERIES: u32 = 4;


/// Compiled from `shaders/uber.wgsl` by `cargo run -p sb4-shaders`.
static SHADER: &[u8] = include_bytes!("../shaders/uber.spv");
/// Compiled from `shaders/copy.wgsl` the same way.
static COPY_SHADER: &[u8] = include_bytes!("../shaders/copy.spv");

/// Push constants of the copy shader.
#[repr(C)]
struct CopyParams {
    /// Source region in normalized framebuffer coordinates: left, top, right, bottom.
    source: [f32; 4],
    format: u32,
    /// Bit 0: intensity; bit 1: the framebuffer has no alpha; bits 2 and 3: the filter stays
    /// within the copy at its top and bottom; bits 4 and 5: a display copy's gamma; bit 6: a
    /// display copy's lines are not mixed; bits 8 to 11 and 12 to 15: where not 0, each texel
    /// is the average of this many places across and down.
    flags: u32,
    /// The copy filter's three weights, a byte each.
    weights: u32,
    /// One framebuffer line, in `source`'s units.
    line: f32,
    /// The middles of the copy's first and last line.
    rows: [f32; 2],
    /// How much of the source one texel covers (read when places are averaged).
    texel: [f32; 2],
}

impl CopyParams {
    /// For a copy of the framebuffer region `r` through `filter`, where a framebuffer line is
    /// `line` high in the units of `source`'s y.
    fn new(r: Rect, source: [f32; 4], line: f32, format: u32, flags: u32, filter: &CopyFilter) -> CopyParams {
        let [above, at, below] = filter.weights.map(u32::from);
        CopyParams {
            source,
            format,
            flags: flags | (filter.clamp_top as u32) << 2 | (filter.clamp_bottom as u32) << 3,
            weights: above | at << 8 | below << 16,
            line,
            rows: [(r.y as f32 + 0.5) * line, ((r.y + r.height) as f32 - 0.5) * line],
            texel: [0.0; 2],
        }
    }

    fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts((self as *const CopyParams).cast(), std::mem::size_of::<CopyParams>()) }
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    /// The picture's aspect ratio, width over height.
    pub aspect: f64,
    /// Internal resolution as a multiple of the picture's size on screen.
    pub scale: f32,
    /// Anisotropic filtering: 1 (off) to 16.
    pub anisotropy: u8,
    /// Texture filtering: the game's own, or forced.
    pub texture_filter: sb4_settings::TextureFilter,
    /// Multisample anti-aliasing: samples a pixel, 1 (off) to 8; the most the GPU offers if
    /// fewer.
    pub msaa: u8,
    pub vsync: bool,
    /// Draw frames between the game's own by blending its transforms (see [`crate::interpolate`]).
    pub interpolate: bool,
    /// What caps the frames drawn between the game's own: nothing, the monitor's refresh rate,
    /// or `frame_cap_custom` frames a second.
    pub frame_cap: sb4_settings::FramerateCap,
    pub frame_cap_custom: u32,
    /// Write shown frames as PNGs (development aid). Frames are drawn as the game made them.
    pub dump: Option<Dump>,
    /// The HD texture pack folder whose copies replace the game's textures, if they do.
    pub hd_pack: Option<PathBuf>,
    /// The player's own texture pack, whose files replace the textures they are named after,
    /// if one is used.
    pub texture_pack: Option<Arc<sb4_hd::community::Pack>>,
    /// The window covers its whole monitor (borderless or fullscreen); set by the window.
    pub covers_monitor: bool,
    /// Development aid: write a timing log of every frame here when the game ends (see
    /// [`crate::stats`]).
    pub frame_log: Option<PathBuf>,
    /// Where the pipeline cache is kept between runs (none: not at all).
    pub cache_dir: Option<PathBuf>,
}

/// Whether a texture shows a larger copy (the HD pack's or the player's own pack's), and how the
/// copy's levels are laid out. The number is how far above the texture's own the copy's largest
/// level is, in eighths of a mip level (see [`crate::hd::lod_shift`]): 16 for a copy four times
/// the size, as the HD pack's are, 8 for twice, 24 for eight times.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum HdShown {
    No,
    /// More levels than the game's at the top: the game's level n is its level n + the shift.
    Plain(i8),
    /// A copy of each of the game's painted levels, each as much larger as the shift says.
    Painted(i8),
}

/// The levels a sampler for the game's sampler word `word` may pick and how: the least and
/// the most level of detail, the bias, and whether it blends between levels. `mip_linear` and
/// `min_linear` are the filtering in force; `painted_colour` is for a texture whose colour mip
/// levels are painted; `hd` says whether the texture shows its HD copy, and which kind.
fn levels_of_detail(word: u32, mip_linear: bool, min_linear: bool, painted_colour: bool, hd: HdShown) -> (f32, f32, f32, bool) {
    let one_level = sampler::mip_mode(word) == 0;
    let (mut min_lod, mut max_lod) = if one_level { (0.0, 0.0) } else { (sampler::min_lod(word), sampler::max_lod(word).max(sampler::min_lod(word))) };
    let (mut bias, mut mip_linear) = (sampler::lod_bias(word), mip_linear);
    match hd {
        HdShown::No => {}
        HdShown::Plain(shift) => {
            // A larger copy has more levels at the top: the game's level n is its level
            // n + extra. A copy four times the size adds two, one twice the size one, one three
            // times the size a level and a half and a bit.
            let extra = f32::from(shift) / 8.0;
            if one_level {
                // The game samples its one level: blend from the new levels down to that one.
                max_lod = extra.max(0.0);
                mip_linear = min_linear;
            } else {
                if min_lod > 0.0 {
                    min_lod = (min_lod + extra).max(0.0);
                }
                max_lod = (max_lod + extra).max(min_lod);
            }
        }
        // A copy of each painted level, each larger by the shift (four times, for the HD
        // pack's): the game's level n is its level n. Where the colour is painted the shader
        // asks for the level a console pixel would get of the game's texture, which so large a
        // texture answers that much further down: the bias takes that back. Where only the
        // alpha is, the shader names its level itself, and the colour's own level, that much
        // further down, is the copy of the level it had.
        HdShown::Painted(shift) if painted_colour => bias -= f32::from(shift) / 8.0,
        HdShown::Painted(_) => {}
    }
    (min_lod, max_lod, bias, mip_linear)
}

/// A texture with painted mip levels takes its HD copy when the picture is at least this many
/// times the console's across and down (see where the copies are asked for).
const PAINTED_HD_SCALE: f32 = 1.75;

/// Bytes of new textures, kept geometry and HD texture copies put in place in a frame, as far as
/// the HD copies go: they wait for a frame with room, so a level's worth arriving at once is
/// spread over some frames instead of stalling one (an HD copy takes about 0.4 ms a megabyte).
/// A frame takes one copy at least, and no more than `HD_UPLOADS_PER_FRAME`.
const HD_UPLOAD_BUDGET: usize = 6 << 20;
const HD_UPLOADS_PER_FRAME: usize = 16;

/// Which shown frames to write as PNGs, and where.
#[derive(Clone, Debug)]
pub struct Dump {
    pub dir: PathBuf,
    /// Every n-th frame…
    pub every: u64,
    /// …from this frame on.
    pub from: u64,
    /// …up to and including this frame (none: to the end).
    pub to: Option<u64>,
    /// Development aid: draw each frame this share of the way from the frame before, as
    /// frames between game frames are, rather than as the game made it.
    pub blend: Option<f32>,
}

struct PerFrame {
    cmd: vk::CommandBuffer,
    fence: vk::Fence,
    acquired: vk::Semaphore,
    vertices: HostBuffer,
    indices: HostBuffer,
    consts: HostBuffer,
    staging: HostBuffer,
    /// Images to destroy once this frame's commands have finished.
    garbage: Vec<Image>,
    /// Geometry to let go of once this frame's commands have finished.
    geometry_garbage: Vec<Placement>,
    /// The game frame whose vertices, indices and register words the buffers hold (0: none).
    holds: u64,
    /// Timestamps of the work recorded for this frame, for the overlay's GPU time: when it
    /// starts, just before and just after the picture is put on the swapchain image, and when
    /// it ends. Null when the device cannot write timestamps.
    queries: vk::QueryPool,
    /// Set when the queries hold a frame that was shown: when it was shown, in `sb4_perf::now_us` time.
    timed_at: Option<u64>,
}

/// Where a piece of kept geometry is: which buffers, and from which vertex and index.
#[derive(Clone, Copy)]
struct Placement {
    vertex_arena: usize,
    first_vertex: u32,
    vertices: u32,
    index_arena: usize,
    first_index: u32,
    indices: u32,
}

/// Kept geometry (see [`sb4_gx::frame::GeometryUpload`]) in large device-local buffers.
#[derive(Default)]
struct Heap {
    vertex: Vec<Arena>,
    index: Vec<Arena>,
    placed: FastMap<u64, Placement>,
}

/// Vertices and indices one buffer of the heap holds, unless a piece of geometry is bigger.
const HEAP_VERTICES: u64 = 1 << 20;
const HEAP_INDICES: u64 = 1 << 22;

impl Heap {
    /// Room for `units` in one of `arenas` (making another buffer if none has), as (buffer, first unit).
    fn place(gpu: &Gpu, arenas: &mut Vec<Arena>, units: u64, make: u64, unit_size: u64, usage: vk::BufferUsageFlags) -> Result<(usize, u64)> {
        for (i, arena) in arenas.iter_mut().enumerate() {
            if let Some(first) = arena.alloc(units) {
                return Ok((i, first));
            }
        }
        let mut arena = gpu.create_arena(make.max(units), unit_size, usage)?;
        let first = arena.alloc(units).ok_or("no room in a new buffer")?;
        arenas.push(arena);
        Ok((arenas.len() - 1, first))
    }

    fn release(&mut self, p: Placement) {
        self.vertex[p.vertex_arena].free(p.first_vertex as u64, p.vertices as u64);
        self.index[p.index_arena].free(p.first_index as u64, p.indices as u64);
    }
}

/// What the commands recorded so far have set, so that a draw sets only what differs.
#[derive(Default)]
struct Bound {
    pipeline: Option<(PipelineKey, vk::Pipeline)>,
    textures: Option<[TextureBinding; 8]>,
    /// Bits of the texture units the draw bound for read as data (see [`data_units`]): their
    /// samplers differ from a picture's under a forced texture filter.
    data: u8,
    /// Bits of the texture units whose mip levels are painted.
    native_lod: u32,
    /// The state set, and whether for triangles (lines and points are never culled).
    state: Option<(RenderState, bool)>,
    blocks: Option<Blocks>,
    /// Vertex and index buffers, and whether the vertex buffer is bound a second time, a vertex
    /// on, for lines (see `Builder::build`).
    buffers: (vk::Buffer, vk::Buffer, bool),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct PipelineKey {
    /// Blend-mode bits that matter for the pipeline.
    blend: u32,
    has_alpha: bool,
    topology: Topology,
    /// The pixel shader writes depth (Z textures).
    depth_from_texture: bool,
    /// The pixel shader picks the samples a cut-out shape covers.
    cutout: bool,
    /// The material the shaders are specialised to (see [`crate::specialize`]), or 0 for none.
    material: u32,
}

/// How specialised pipelines are made: in the background while draws use the generic one (as
/// played), waited for (`SB4_PIPELINES=wait`, so that dumped frames use them), or not at all
/// (`SB4_PIPELINES=generic`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum SpecMode {
    Background,
    Wait,
    Generic,
}

/// What making a pipeline takes: handles that stay valid as long as the renderer, so that it
/// can be done on any thread.
struct Builder {
    device: ash::Device,
    layout: vk::PipelineLayout,
    shader: vk::ShaderModule,
    samples: vk::SampleCountFlags,
}

impl Builder {
    /// The pipeline for `key`, with the shader specialised to `words` or, without them, generic,
    /// compiled with the help of `cache` and kept in it.
    fn build(&self, key: &PipelineKey, words: Option<&Words>, cache: vk::PipelineCache) -> Result<vk::Pipeline> {
        // The shader's constants: 0 is its generic switch, which a specialised pipeline leaves off, and the
        // words follow. A generic pipeline has the defaults.
        let mut constants = [0u32; specialize::WORDS + 1];
        if let Some(words) = words {
            constants[1..].copy_from_slice(words);
        }
        let entries: Vec<vk::SpecializationMapEntry> =
            (0..constants.len() as u32).map(|id| vk::SpecializationMapEntry { constant_id: id, offset: 4 * id, size: 4 }).collect();
        let bytes: &[u8] = unsafe { std::slice::from_raw_parts(constants.as_ptr().cast(), constants.len() * 4) };
        let specialization = vk::SpecializationInfo::default().map_entries(&entries).data(bytes);
        let mut vertex = vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(self.shader).name(match key.topology {
            Topology::Triangles => c"vs_main",
            Topology::Lines => c"vs_line",
            Topology::Points => c"vs_point",
        });
        let mut fragment = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(self.shader)
            .name(match key {
                PipelineKey { depth_from_texture: true, .. } => c"fs_ztex",
                PipelineKey { cutout: true, .. } => c"fs_cutout",
                _ => c"fs_main",
            });
        if words.is_some() {
            vertex = vertex.specialization_info(&specialization);
            fragment = fragment.specialization_info(&specialization);
        }
        let stages = [vertex, fragment];
        // A line's shader also reads the vertex after its own, the segment's other end: the same
        // buffer bound again, a vertex on.
        let binding = |n: u32| vk::VertexInputBindingDescription::default().binding(n).stride(VERTEX_SIZE as u32).input_rate(vk::VertexInputRate::VERTEX);
        let bindings = [binding(0), binding(1)];
        let bindings = &bindings[..if key.topology == Topology::Lines { 2 } else { 1 }];
        let attr = |location: u32, format: vk::Format, offset: u32| {
            vk::VertexInputAttributeDescription::default().location(location).binding(0).format(format).offset(offset)
        };
        let f3 = vk::Format::R32G32B32_SFLOAT;
        let f4 = vk::Format::R32G32B32A32_SFLOAT;
        let attributes = [
            attr(0, f3, 0),
            attr(1, f3, 12),
            attr(2, f3, 24),
            attr(3, f3, 36),
            attr(4, vk::Format::R8G8B8A8_UNORM, 48),
            attr(5, vk::Format::R8G8B8A8_UNORM, 52),
            attr(6, f4, 56),
            attr(7, f4, 72),
            attr(8, f4, 88),
            attr(9, f4, 104),
            attr(10, vk::Format::R8G8B8A8_UINT, 120),
            attr(11, vk::Format::R8G8B8A8_UINT, 124),
            attr(12, vk::Format::R8G8B8A8_UINT, 128),
            // The other end's position and position matrix.
            attr(13, f3, 0).binding(1),
            attr(14, vk::Format::R8G8B8A8_UINT, 120).binding(1),
        ];
        let attributes = &attributes[..if key.topology == Topology::Lines { 15 } else { 13 }];
        let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(bindings)
            .vertex_attribute_descriptions(attributes);
        // Lines and points come as the triangles of their rectangles (see `vertex::primitive`).
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
        let raster = vk::PipelineRasterizationStateCreateInfo::default().polygon_mode(vk::PolygonMode::FILL).line_width(1.0);
        let multisample = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(self.samples);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default();

        let b = key.blend;
        let blend_on = b & 1 != 0;
        let logic_on = b >> 1 & 1 != 0;
        let mut mask = vk::ColorComponentFlags::empty();
        if b >> 3 & 1 != 0 {
            mask |= vk::ColorComponentFlags::R | vk::ColorComponentFlags::G | vk::ColorComponentFlags::B;
        }
        if b >> 4 & 1 != 0 {
            mask |= vk::ColorComponentFlags::A;
        }
        let mut attachment = vk::PipelineColorBlendAttachmentState::default().color_write_mask(mask);
        if blend_on {
            let (src, dst, op) = if b >> 11 & 1 != 0 {
                (vk::BlendFactor::ONE, vk::BlendFactor::ONE, vk::BlendOp::REVERSE_SUBTRACT)
            } else {
                (blend_factor(b >> 8 & 7, true, key.has_alpha), blend_factor(b >> 5 & 7, false, key.has_alpha), vk::BlendOp::ADD)
            };
            let alpha = if b & CONSTANT_ALPHA != 0 { (vk::BlendFactor::ONE, vk::BlendFactor::ZERO, vk::BlendOp::ADD) } else { (src, dst, op) };
            attachment = attachment
                .blend_enable(true)
                .src_color_blend_factor(src)
                .dst_color_blend_factor(dst)
                .color_blend_op(op)
                .src_alpha_blend_factor(alpha.0)
                .dst_alpha_blend_factor(alpha.1)
                .alpha_blend_op(alpha.2);
        }
        let attachments = [attachment];
        let logic = b >> 12 & 0xF;
        let mut blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&attachments);
        if !blend_on && logic_on && logic != 3 {
            blend = blend.logic_op_enable(true).logic_op(vk::LogicOp::from_raw(logic as i32));
        }
        let dynamic_states = [
            vk::DynamicState::VIEWPORT,
            vk::DynamicState::SCISSOR,
            vk::DynamicState::CULL_MODE,
            vk::DynamicState::FRONT_FACE,
            vk::DynamicState::DEPTH_TEST_ENABLE,
            vk::DynamicState::DEPTH_WRITE_ENABLE,
            vk::DynamicState::DEPTH_COMPARE_OP,
        ];
        let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
        let color_formats = [COLOR_FORMAT];
        let mut rendering =
            vk::PipelineRenderingCreateInfo::default().color_attachment_formats(&color_formats).depth_attachment_format(DEPTH_FORMAT);
        let info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&vertex_input)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport)
            .rasterization_state(&raster)
            .multisample_state(&multisample)
            .depth_stencil_state(&depth)
            .color_blend_state(&blend)
            .dynamic_state(&dynamic)
            .layout(self.layout)
            .push_next(&mut rendering);
        let pipeline = unsafe { self.device.create_graphics_pipelines(cache, &[info], None) }
            .map_err(|(_, e)| format!("create pipeline: {e}"))?[0];
        Ok(pipeline)
    }
}

/// What a frame is drawn for.
#[derive(Clone, Copy)]
enum Pass {
    /// The game: shown in the window, and in VR on the headset's screen too.
    Game,
    /// VR: the theater room for one eye, its picture copied into the headset image `image`;
    /// and the last game picture into `screen`, the headset's image of the screen, if given.
    Eye { image: vk::Image, screen: Option<vk::Image> },
    /// Development aid: the theater room for one eye without a headset, written out as a
    /// picture beside the frame dumps.
    Preview,
}

/// A render target: colour and depth, their resolved copies when multisampled, and its pixels
/// per framebuffer pixel, across and down.
struct Target {
    color: Image,
    depth: Image,
    resolved: Option<[Image; 2]>,
    scale: [f32; 2],
}

impl Target {
    fn images(&self) -> impl Iterator<Item = &Image> {
        [&self.color, &self.depth].into_iter().chain(self.resolved.iter().flatten())
    }
}

/// The size of an eye's picture in framebuffer pixels: its shape, with the longer side 1024,
/// the most one display copy takes.
fn eye_units(width: u32, height: u32) -> (u32, u32) {
    let k = 1024.0 / f64::from(width.max(height).max(1));
    ((f64::from(width) * k).round().max(1.0) as u32, (f64::from(height) * k).round().max(1.0) as u32)
}

pub struct Renderer {
    gpu: Gpu,
    alloc: Allocator,
    swapchain: Option<Swapchain>,
    /// The window's surface is to be made again with the next swapchain.
    surface_lost: bool,
    /// Since when the window cannot be drawn to, and when it was last tried.
    no_display: Option<(Instant, Instant)>,
    /// The size of the render target last asked for: the one there is may be smaller, where the
    /// card has no room for it. And whether there is none any more (the game is about to end).
    efb_asked: vk::Extent2D,
    efb_gone: bool,
    /// Whether there is room for more HD textures, and when that was looked at.
    hd_room: (bool, Instant),
    window: (u32, u32),
    recreate: bool,
    settings: Settings,
    pool: vk::CommandPool,
    frames: Vec<PerFrame>,
    current: usize,
    /// The render target drawn into: multisampled with `samples` above 1.
    efb_color: Image,
    efb_depth: Image,
    /// When the render target is multisampled: its colour and depth resolved to one sample a
    /// pixel, which copies, the screen and dumps read.
    efb_resolved: Option<[Image; 2]>,
    samples: vk::SampleCountFlags,
    /// Render-target pixels per framebuffer pixel, across and down.
    efb_scale: [f32; 2],
    /// For one-off work outside frames (setting up new render targets).
    setup_cmd: vk::CommandBuffer,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    shader: vk::ShaderModule,
    cache: vk::PipelineCache,
    /// The compiling threads' own caches.
    compiler_caches: Vec<vk::PipelineCache>,
    cache_path: Option<PathBuf>,
    builder: Arc<Builder>,
    pipelines: FastMap<PipelineKey, vk::Pipeline>,
    /// The threads making specialised pipelines.
    compiler: Option<Pool>,
    spec: SpecMode,
    /// The words of each material, the first being material 1, and their numbers.
    materials: Vec<Arc<Words>>,
    material_ids: FastMap<Arc<Words>, u32>,
    /// The material of the draws whose register blocks start at these places in the frame being drawn.
    material_cache: FastMap<(u32, u32), u32>,
    /// The specialised pipelines asked for, and how many draws did without so far.
    wanted: FastMap<PipelineKey, Arc<AtomicU32>>,
    /// The specialised pipelines that could not be made.
    failed: FastSet<PipelineKey>,
    /// Framebuffer copies to textures: colour and depth.
    copy: CopyPass,
    /// By sampler word, whether for a texture with painted mip levels, and whether for one
    /// showing its HD copy.
    samplers: FastMap<(u32, bool, HdShown, bool), vk::Sampler>,
    /// The textures that are framebuffer copies (until a texture of the game's takes the id).
    copies: FastSet<u64>,
    textures: FastMap<u64, Image>,
    /// Textures with mip levels painted to change with distance, and in which channels.
    painted_mips: FastMap<u64, PaintedMips>,
    /// How many levels each of those textures has: its HD copy must have a copy of each.
    painted_levels: FastMap<u64, u32>,
    /// Geometry kept on the GPU.
    heap: Heap,
    /// Reads the HD texture pack's copies, when the pack is used…
    hd: Option<HdLoader>,
    /// …the copies loaded and not yet put in place…
    hd_ready: VecDeque<Loaded>,
    /// …the textures whose copies are asked for and not yet in place…
    hd_pending: FastSet<u64>,
    /// …and the textures showing their copy, with how many levels further up the copy's largest
    /// level is than the texture's own, in eighths of a level (see [`crate::hd::lod_shift`]).
    hd_shown: FastMap<u64, i8>,
    /// For each framebuffer copy: a second image, so that a game frame drawn again reads what
    /// it read the first time. The game frame's first copy into a texture goes into the spare,
    /// and the texture as it was becomes the spare.
    spares: FastMap<u64, Image>,
    /// The textures the game frame being drawn copies into (known from its first drawing)…
    copied_this_frame: FastSet<u64>,
    /// …and those this drawing of it has copied into so far: until it has, it reads the spare.
    copied_in_pass: FastSet<u64>,
    white: Image,
    readback: HostBuffer,
    /// Copies on their way back to the game's memory (see `Command::ReadCopy`): images of the
    /// console's size they are brought down to, by size, and the buffer they are read from.
    read_targets: FastMap<(u32, u32), Image>,
    copy_back: HostBuffer,
    /// The last game frame whose new textures were made and old ones let go.
    prepared: u64,
    /// The same for the theater room's frames (VR), which are numbered on their own.
    room_prepared: u64,
    /// VR: the eyes' render targets, each but while it stands in for the game's (`render_eye`).
    eyes: [Option<Target>; 2],
    /// VR: the size of the eyes' pictures in framebuffer pixels.
    eye_units: (u32, u32),
    /// VR: the game's pictures shown are copied into `screen` as well…
    vr_screen: bool,
    /// …which the eyes' passes copy into the headset's image of the screen.
    screen: Option<Image>,
    /// VR: while the VR options are open, the kept picture with them drawn over it, on its way
    /// to the headset (the kept picture itself stays as the game left it).
    menu_screen: Option<Image>,
    /// The picture of a display copy that has a copy filter or a gamma, made when one does.
    filtered: Option<Image>,
    /// Display copies mix each line with those above and below it as their copy filter says,
    /// as the console does (`SB4_COPY_FILTER=console`). The game's own filter for the pictures
    /// it shows is half the line above and half the line itself, which softens the whole
    /// picture, by a console line however fine the picture is drawn; so by default the lines
    /// are left unmixed, and only how bright the filter makes the picture is kept.
    mix_shown_lines: bool,
    /// VR: the size of picture the game's render target is made for, instead of the window's.
    picture_size: Option<(u32, u32)>,
    /// `--frame-log`: the log, and the row each frame slot's timestamps are for.
    log: Option<FrameLog>,
    query_rows: [Option<usize>; FRAMES_IN_FLIGHT],
    /// Development aid: what to add to the name of a frame dumped once more (see `SB4_DUMP_STEPS`).
    pub dump_as: Option<String>,
    /// Staging buffers made before the frames that need them are drawn.
    ahead: Arc<StagingAhead>,
    /// Development aid: time spent recording frames, and how many, since the last report.
    timing: Option<(std::time::Duration, u32)>,
    overlay: Overlay,
}

/// Bytes of staging buffer a frame's new textures and kept geometry take (see [`Renderer::upload_textures`]).
pub(crate) fn staging_bytes(frame: &Frame) -> u64 {
    let textures: usize = frame.uploads.iter().map(|u| u.rgba.len().div_ceil(16) * 16).sum();
    let geometry: usize = frame.geometry_uploads.iter().map(|u| u.vertices.len() + 4 * u.indices.len()).sum();
    (textures + geometry) as u64
}

/// What copying framebuffer regions into textures takes.
struct CopyPass {
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    shader: vk::ShaderModule,
    color: vk::Pipeline,
    depth: vk::Pipeline,
    /// A display copy through the copy filter and gamma.
    show: vk::Pipeline,
    /// A copy brought down to the console's size, on its way back to the game's memory.
    read: vk::Pipeline,
    sampler: vk::Sampler,
}

impl CopyPass {
    fn new(d: &ash::Device) -> Result<CopyPass> {
        let binding = |n: u32, kind: vk::DescriptorType| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(n)
                .descriptor_type(kind)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT)
        };
        let bindings = [
            binding(0, vk::DescriptorType::SAMPLED_IMAGE),
            binding(1, vk::DescriptorType::SAMPLED_IMAGE),
            binding(2, vk::DescriptorType::SAMPLER),
        ];
        let set_layout = unsafe {
            d.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default()
                    .flags(vk::DescriptorSetLayoutCreateFlags::PUSH_DESCRIPTOR_KHR)
                    .bindings(&bindings),
                None,
            )
        }
        .map_err(vk_err("create copy descriptor set layout"))?;
        let ranges = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
            .size(std::mem::size_of::<CopyParams>() as u32)];
        let set_layouts = [set_layout];
        let layout = unsafe {
            d.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&set_layouts).push_constant_ranges(&ranges), None)
        }
        .map_err(vk_err("create copy pipeline layout"))?;
        let code = ash::util::read_spv(&mut std::io::Cursor::new(COPY_SHADER)).map_err(|e| format!("read copy shader: {e}"))?;
        let shader = unsafe { d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None) }
            .map_err(vk_err("create copy shader module"))?;
        let sampler = unsafe {
            d.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                None,
            )
        }
        .map_err(vk_err("create copy sampler"))?;
        let pipeline = |entry: &std::ffi::CStr| -> Result<vk::Pipeline> {
            let stages = [
                vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(shader).name(c"vs_copy"),
                vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::FRAGMENT).module(shader).name(entry),
            ];
            let vertex_input = vk::PipelineVertexInputStateCreateInfo::default();
            let assembly = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
            let viewport = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
            let raster = vk::PipelineRasterizationStateCreateInfo::default().polygon_mode(vk::PolygonMode::FILL).line_width(1.0);
            let multisample = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
            let attachments = [vk::PipelineColorBlendAttachmentState::default().color_write_mask(vk::ColorComponentFlags::RGBA)];
            let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&attachments);
            let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
            let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
            let color_formats = [COLOR_FORMAT];
            let mut rendering = vk::PipelineRenderingCreateInfo::default().color_attachment_formats(&color_formats);
            let info = vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&vertex_input)
                .input_assembly_state(&assembly)
                .viewport_state(&viewport)
                .rasterization_state(&raster)
                .multisample_state(&multisample)
                .color_blend_state(&blend)
                .dynamic_state(&dynamic)
                .layout(layout)
                .push_next(&mut rendering);
            Ok(unsafe { d.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None) }
                .map_err(|(_, e)| format!("create copy pipeline: {e}"))?[0])
        };
        let color = pipeline(c"fs_copy_color")?;
        let depth = pipeline(c"fs_copy_depth")?;
        let show = pipeline(c"fs_show")?;
        let read = pipeline(c"fs_read")?;
        Ok(CopyPass { set_layout, layout, shader, color, depth, show, read, sampler })
    }

    fn destroy(&self, d: &ash::Device) {
        unsafe {
            d.destroy_pipeline(self.color, None);
            d.destroy_pipeline(self.depth, None);
            d.destroy_pipeline(self.show, None);
            d.destroy_pipeline(self.read, None);
            d.destroy_sampler(self.sampler, None);
            d.destroy_shader_module(self.shader, None);
            d.destroy_pipeline_layout(self.layout, None);
            d.destroy_descriptor_set_layout(self.set_layout, None);
        }
    }
}

/// Writes the pipeline cache out, if there is a place for it.
fn save_pipeline_cache(device: &ash::Device, cache: vk::PipelineCache, path: Option<&std::path::Path>) {
    let Some(path) = path else { return };
    if let Ok(data) = unsafe { device.get_pipeline_cache_data(cache) }
        && let Err(e) = specialize::save_cache(path, SHADER, &data)
    {
        eprintln!("[render] could not write {}: {e}", path.display());
    }
}

fn vk_err(what: &'static str) -> impl Fn(vk::Result) -> String {
    move |e| format!("{what}: {e}")
}

/// `r` scaled to the internal resolution and clipped to the framebuffer.
fn scaled_rect(r: Rect, scale: [f32; 2], extent: vk::Extent2D) -> Option<vk::Rect2D> {
    let edge = |v: i32, s: f32, max: u32| ((v as f32 * s).round() as i32).clamp(0, max as i32);
    let x0 = edge(r.x, scale[0], extent.width);
    let y0 = edge(r.y, scale[1], extent.height);
    let x1 = edge(r.x + r.width, scale[0], extent.width);
    let y1 = edge(r.y + r.height, scale[1], extent.height);
    (x1 > x0 && y1 > y0).then(|| vk::Rect2D {
        offset: vk::Offset2D { x: x0, y: y0 },
        extent: vk::Extent2D { width: (x1 - x0) as u32, height: (y1 - y0) as u32 },
    })
}

/// The largest rectangle of the given aspect ratio centred in a `width`×`height` surface: where
/// the picture goes. Left, top, right, bottom.
pub(crate) fn letterbox(width: u32, height: u32, aspect: f64) -> (i32, i32, i32, i32) {
    let (w, h) = (f64::from(width), f64::from(height));
    let (bw, bh) = if w / h.max(1.0) > aspect { (h * aspect, h) } else { (w, w / aspect) };
    let x = ((w - bw) / 2.0).round() as i32;
    let y = ((h - bh) / 2.0).round() as i32;
    (x, y, x + bw.round() as i32, y + bh.round() as i32)
}

/// Render-target pixels per framebuffer pixel, across and down, for a picture `width`×`height`
/// on screen, at `scale` times that size, within the device's largest image.
fn efb_scale(width: u32, height: u32, scale: f32, max_image: u32) -> [f32; 2] {
    let scale = if scale.is_finite() { scale.clamp(MIN_SCALE, MAX_SCALE) } else { 1.0 };
    let across = (width.max(1) as f32 * scale / EFB_WIDTH as f32).min(max_image as f32 / EFB_WIDTH as f32);
    let down = (height.max(1) as f32 * scale / PICTURE_LINES as f32).min(max_image as f32 / EFB_HEIGHT as f32);
    [across.max(MIN_SCALE), down.max(MIN_SCALE)]
}

/// The render target's size at `scale` (from [`efb_scale`]).
fn efb_extent(scale: [f32; 2]) -> vk::Extent2D {
    vk::Extent2D { width: (EFB_WIDTH as f32 * scale[0]).ceil() as u32, height: (EFB_HEIGHT as f32 * scale[1]).ceil() as u32 }
}

/// The texture units a draw reads as data, not as pictures: every unit when its depth comes
/// from a texture, else the units its indirect stages take their offsets from (`consts` holds
/// the frame's register blocks, `blocks` the ones the draw is drawn with; none if they cannot
/// be read).
fn data_units(draw: &Draw, blocks: &Blocks, consts: &[u32]) -> u8 {
    if draw.state.depth_from_texture {
        return 0xFF;
    }
    let at = blocks.bp as usize;
    let Some(bp) = consts.get(at..at + 256) else { return 0 };
    let indirect_stages = ((bp[0] >> 16) & 7).min(4);
    (0..indirect_stages).fold(0, |units, i| units | 1 << (bp[0x27] >> (6 * i) & 7))
}

/// How often the window is tried again while it cannot be drawn to, and for how long before the
/// game gives up.
const DISPLAY_RETRY: Duration = Duration::from_millis(250);
const DISPLAY_GONE: Duration = Duration::from_secs(30);

/// Whether what showing a picture failed with only means that the swapchain is to be made again,
/// and then whether the window's surface is too (`Some(true)`); `None` for a real failure.
fn display_changed(e: vk::Result) -> Option<bool> {
    match e {
        vk::Result::ERROR_OUT_OF_DATE_KHR | vk::Result::ERROR_FULL_SCREEN_EXCLUSIVE_MODE_LOST_EXT => Some(false),
        vk::Result::ERROR_SURFACE_LOST_KHR => Some(true),
        _ => None,
    }
}

/// The share of the card's memory budget in use above which no more HD textures are put there:
/// they are optional, and the game's own need the room.
const HD_MEMORY_SHARE: f64 = 0.9;

/// The render target's colour and depth images, `extent` in size, with `samples` samples a
/// pixel, and if that is more than one, single-sample images to resolve them into. Ready them
/// with [`Renderer::record_ready_efb`] before drawing.
fn create_efb(gpu: &Gpu, alloc: &mut Allocator, extent: vk::Extent2D, samples: vk::SampleCountFlags) -> Result<Efb> {
    use vk::ImageUsageFlags as U;
    let single = vk::SampleCountFlags::TYPE_1;
    let read = if samples == single { U::TRANSFER_SRC | U::SAMPLED } else { U::empty() };
    let (color, depth) = (vk::ImageAspectFlags::COLOR, vk::ImageAspectFlags::DEPTH);
    let mut wanted = vec![
        (COLOR_FORMAT, samples, U::COLOR_ATTACHMENT | U::TRANSFER_DST | read, color),
        (DEPTH_FORMAT, samples, U::DEPTH_STENCIL_ATTACHMENT | U::TRANSFER_DST | (read & U::SAMPLED), depth),
    ];
    if samples != single {
        wanted.push((COLOR_FORMAT, single, U::COLOR_ATTACHMENT | U::TRANSFER_SRC | U::SAMPLED, color));
        wanted.push((DEPTH_FORMAT, single, U::DEPTH_STENCIL_ATTACHMENT | U::SAMPLED, depth));
    }
    let mut made: Vec<Image> = Vec::new();
    for (format, samples, usage, aspect) in wanted {
        match gpu.create_multisampled_image(alloc, format, extent, 1, samples, usage, aspect) {
            Ok(image) => made.push(image),
            // Callers may carry on with a smaller one: what there was room for is given back.
            Err(e) => {
                made.iter().for_each(|image| gpu.destroy_image(alloc, image));
                return Err(e);
            }
        }
    }
    let mut made = made.into_iter();
    let mut next = || made.next().expect("every image was made");
    let (color, depth) = (next(), next());
    Ok((color, depth, if samples == single { None } else { Some([next(), next()]) }))
}

/// The render target's colour and depth, and what they are resolved into with more than one
/// sample a pixel.
type Efb = (Image, Image, Option<[Image; 2]>);

/// The shares of the internal resolution asked for that are tried in turn.
const SHARES: [f32; 6] = [1.0, 0.8, 0.6, 0.45, 0.3, 0.2];

/// The render target for a picture `width`×`height` on screen at `scale` times that size, with
/// its scale (see [`efb_scale`]); where the card has no room for it, the largest of some smaller
/// ones that fits, for the game to go on with.
fn create_efb_that_fits(gpu: &Gpu, alloc: &mut Allocator, (width, height): (u32, u32), scale: f32, samples: vk::SampleCountFlags) -> Result<([f32; 2], Efb)> {
    let mut why = "no room for the picture on the graphics card".to_string();
    for share in SHARES {
        let scale = efb_scale(width, height, scale * share, gpu.limits.max_image_dimension2_d);
        let extent = efb_extent(scale);
        match create_efb(gpu, alloc, extent, samples) {
            Ok(efb) => return Ok((scale, efb)),
            Err(e) => {
                eprintln!("[render] the card has no room for an internal resolution of {}x{} with {} samples ({e}); trying a lower one", extent.width, extent.height, samples.as_raw());
                why = e.to_string();
            }
        }
    }
    Err(why.into())
}

/// The most samples a pixel, up to `wanted`, that the GPU can draw colour and depth with.
fn sample_count(wanted: u8, limits: &vk::PhysicalDeviceLimits) -> vk::SampleCountFlags {
    let offered = limits.framebuffer_color_sample_counts & limits.framebuffer_depth_sample_counts;
    [(8, vk::SampleCountFlags::TYPE_8), (4, vk::SampleCountFlags::TYPE_4), (2, vk::SampleCountFlags::TYPE_2)]
        .into_iter()
        .find(|&(n, flag)| n <= wanted && offered.contains(flag))
        .map_or(vk::SampleCountFlags::TYPE_1, |(_, flag)| flag)
}

/// The kinds of draw the game makes: the parts of a [`PipelineKey`] but the material, as [`blend_kind`]
/// leaves them. Seen in the story and 41 galaxies, the commonest first; a kind that is not here
/// works too, but holds the picture up for a moment (a third of a second) the first time.
#[rustfmt::skip]
const KINDS: &[(u32, bool, Topology, bool, bool)] = &[
    (0x000, false, Topology::Triangles, true, false),
    (0x008, false, Topology::Triangles, false, false),
    (0x008, false, Topology::Triangles, false, true),
    (0x008, false, Topology::Triangles, true, false),
    (0x010, false, Topology::Triangles, false, false),
    (0x018, false, Topology::Triangles, false, false),
    (0x018, false, Topology::Triangles, false, true),
    (0x018, false, Topology::Triangles, true, false),
    (0x129, false, Topology::Triangles, false, false),
    (0x131, false, Topology::Triangles, false, false),
    (0x429, false, Topology::Triangles, false, false),
    (0x439, false, Topology::Triangles, false, false),
    (0x4a9, false, Topology::Triangles, false, false),
    (0x4b9, false, Topology::Triangles, false, false),
    (CONSTANT_ALPHA | 0x4b9, false, Topology::Triangles, false, false),
    (CONSTANT_ALPHA | 0x139, false, Topology::Triangles, false, false),
    (CONSTANT_ALPHA | 0x439, false, Topology::Triangles, false, false),
    (CONSTANT_ALPHA | 0x6f9, true, Topology::Triangles, false, false),
    (0x611, true, Topology::Triangles, false, false),
    (0x6f1, true, Topology::Triangles, false, false),
    (0x6f9, true, Topology::Triangles, false, false),
    (0x731, true, Topology::Triangles, false, false),
    (0x7d9, true, Topology::Triangles, false, false),
    (0x809, false, Topology::Triangles, false, false),
    (0x811, false, Topology::Triangles, false, false),
    (0x139, false, Topology::Triangles, false, false),
    (0x429, false, Topology::Lines, false, false),
    (0x449, false, Topology::Triangles, false, false),
    (0x111, false, Topology::Triangles, false, false),
    (0x179, false, Topology::Triangles, false, false),
    (0x411, false, Topology::Triangles, false, false),
    (0x639, true, Topology::Triangles, false, false),
    (0x000, false, Topology::Triangles, false, false),
    (0x209, false, Topology::Triangles, false, false),
    (0x229, false, Topology::Triangles, false, false),
    (0x819, false, Topology::Triangles, false, false),
];

/// What of a blend-mode register and the framebuffer having alpha makes a difference to a pipeline
/// (see `Builder::build`): draws that differ in nothing else share theirs.
fn blend_kind(b: u32, has_alpha: bool) -> (u32, bool) {
    const BLEND: u32 = 1 << 0;
    const LOGIC: u32 = 1 << 1;
    const WRITES: u32 = 3 << 3;
    const WRITES_ALPHA: u32 = 1 << 4;
    const SUBTRACT: u32 = 1 << 11;
    const FACTORS: u32 = 0x3F << 5;
    const LOGIC_OP: u32 = 0xF << 12;
    // The logic operation that writes the source as it is.
    const COPY: u32 = 3 << 12;
    let writes = b & WRITES;
    // A constant alpha is told from a blended one where alpha is written at all.
    let constant = if b & WRITES_ALPHA != 0 { b & CONSTANT_ALPHA } else { 0 };
    if b & (BLEND | SUBTRACT) == BLEND | SUBTRACT {
        (BLEND | SUBTRACT | writes | constant, false)
    } else if b & BLEND != 0 {
        // Factors 6 and 7 are the framebuffer's alpha and its complement.
        let reads_alpha = [b >> 5 & 7, b >> 8 & 7].iter().any(|&f| f >= 6);
        (BLEND | b & FACTORS | writes | constant, has_alpha && reads_alpha)
    } else if b & LOGIC != 0 && b & LOGIC_OP != COPY {
        (LOGIC | b & LOGIC_OP | writes, false)
    } else {
        (writes, false)
    }
}

fn blend_factor(f: u32, is_src: bool, has_alpha: bool) -> vk::BlendFactor {
    match f {
        0 => vk::BlendFactor::ZERO,
        1 => vk::BlendFactor::ONE,
        2 if is_src => vk::BlendFactor::DST_COLOR,
        2 => vk::BlendFactor::SRC_COLOR,
        3 if is_src => vk::BlendFactor::ONE_MINUS_DST_COLOR,
        3 => vk::BlendFactor::ONE_MINUS_SRC_COLOR,
        4 => vk::BlendFactor::SRC1_ALPHA,
        5 => vk::BlendFactor::ONE_MINUS_SRC1_ALPHA,
        6 if has_alpha => vk::BlendFactor::DST_ALPHA,
        6 => vk::BlendFactor::ONE,
        _ if has_alpha => vk::BlendFactor::ONE_MINUS_DST_ALPHA,
        _ => vk::BlendFactor::ZERO,
    }
}

/// How a draw's colour is blended by its own alpha: 1 where it is added to what is there, 2 where
/// it is mixed with it, 0 for every other way (see `rounded_down` in `uber.wgsl`).
fn blended_by_alpha(state: &RenderState, six_bits: bool) -> u32 {
    let b = state.blend;
    let (on, subtract) = (b & 1 != 0, b >> 11 & 1 != 0);
    match (b >> 8 & 7, b >> 5 & 7) {
        _ if !on || subtract || six_bits => 0,
        (4, 1) => 1,
        (4, 5) => 2,
        _ => 0,
    }
}

/// Development aid, `SB4_DUMP_ONLY=<from>-<to>,...`: of the frames a run dumps, only these.
fn dump_only(number: u64) -> bool {
    static RANGES: std::sync::OnceLock<Option<Vec<(u64, u64)>>> = std::sync::OnceLock::new();
    let ranges = RANGES.get_or_init(|| {
        let text = std::env::var("SB4_DUMP_ONLY").ok()?;
        let range = |r: &str| r.split_once('-').and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?)));
        Some(text.split(',').filter_map(range).collect())
    });
    ranges.as_ref().is_none_or(|ranges| ranges.iter().any(|&(from, to)| (from..=to).contains(&number)))
}

impl Renderer {
    pub fn new(
        hwnd: isize,
        hinstance: isize,
        size: (u32, u32),
        validation: bool,
        settings: Settings,
        overlay: Overlay,
        host: Option<&dyn crate::gpu::VulkanHost>,
    ) -> Result<Renderer> {
        let gpu = Gpu::new(hwnd, hinstance, validation, host)?;
        let d = gpu.device.clone();
        let mut alloc = Allocator::new();
        let swapchain = gpu.create_swapchain(size.0, size.1, settings.vsync, settings.covers_monitor, vk::SwapchainKHR::null())?;

        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(gpu.queue_family)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        let pool = unsafe { d.create_command_pool(&pool_info, None) }.map_err(vk_err("create command pool"))?;
        let cmds = unsafe {
            d.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(FRAMES_IN_FLIGHT as u32 + 1),
            )
        }
        .map_err(vk_err("allocate command buffers"))?;
        let mut frames = Vec::new();
        for &cmd in &cmds[..FRAMES_IN_FLIGHT] {
            let fence = unsafe { d.create_fence(&vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED), None) }
                .map_err(vk_err("create fence"))?;
            let acquired = unsafe { d.create_semaphore(&vk::SemaphoreCreateInfo::default(), None) }.map_err(vk_err("create semaphore"))?;
            frames.push(PerFrame {
                cmd,
                fence,
                acquired,
                vertices: HostBuffer::null(),
                indices: HostBuffer::null(),
                consts: HostBuffer::null(),
                staging: HostBuffer::null(),
                garbage: Vec::new(),
                geometry_garbage: Vec::new(),
                holds: 0,
                queries: if gpu.timestamp_bits > 0 {
                    let info = vk::QueryPoolCreateInfo::default().query_type(vk::QueryType::TIMESTAMP).query_count(QUERIES);
                    unsafe { d.create_query_pool(&info, None) }.map_err(vk_err("create query pool"))?
                } else {
                    vk::QueryPool::null()
                },
                timed_at: None,
            });
        }

        let (x0, y0, x1, y1) = letterbox(size.0, size.1, settings.aspect);
        let samples = sample_count(settings.msaa, &gpu.limits);
        let picture = ((x1 - x0) as u32, (y1 - y0) as u32);
        let (efb_scale, (efb_color, efb_depth, efb_resolved)) = create_efb_that_fits(&gpu, &mut alloc, picture, settings.scale, samples)?;
        let efb_asked = efb_extent(crate::renderer::efb_scale(picture.0, picture.1, settings.scale, gpu.limits.max_image_dimension2_d));
        let white = gpu.create_image(
            &mut alloc,
            COLOR_FORMAT,
            vk::Extent2D { width: 1, height: 1 },
            1,
            vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
            vk::ImageAspectFlags::COLOR,
        )?;

        // Descriptors: register words, eight textures, eight samplers, pushed per draw.
        let mut bindings = vec![
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
        ];
        for i in 0..8 {
            bindings.push(
                vk::DescriptorSetLayoutBinding::default()
                    .binding(1 + i)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            );
            bindings.push(
                vk::DescriptorSetLayoutBinding::default()
                    .binding(9 + i)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            );
        }
        let set_layout = unsafe {
            d.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default()
                    .flags(vk::DescriptorSetLayoutCreateFlags::PUSH_DESCRIPTOR_KHR)
                    .bindings(&bindings),
                None,
            )
        }
        .map_err(vk_err("create descriptor set layout"))?;
        let ranges = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
            .size(std::mem::size_of::<sb4_gx::frame::Blocks>() as u32)];
        let set_layouts = [set_layout];
        let layout = unsafe {
            d.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&set_layouts).push_constant_ranges(&ranges), None)
        }
        .map_err(vk_err("create pipeline layout"))?;
        let code = ash::util::read_spv(&mut std::io::Cursor::new(SHADER)).map_err(|e| format!("read shader: {e}"))?;
        let shader = unsafe { d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None) }
            .map_err(vk_err("create shader module"))?;
        let cache_path = settings.cache_dir.as_ref().map(|dir| dir.join("pipelines.bin"));
        let saved = cache_path.as_ref().map(|path| specialize::load_cache(path, &gpu.cache_id, SHADER)).unwrap_or_default();
        // The driver may turn down data its checks pass (another driver version): then none.
        let new_cache = || {
            unsafe { d.create_pipeline_cache(&vk::PipelineCacheCreateInfo::default().initial_data(&saved), None) }
                .or_else(|_| unsafe { d.create_pipeline_cache(&vk::PipelineCacheCreateInfo::default(), None) })
                .map_err(vk_err("create pipeline cache"))
        };
        let cache = new_cache()?;
        let spec = match std::env::var("SB4_PIPELINES").as_deref() {
            Ok("wait") => SpecMode::Wait,
            Ok("generic") => SpecMode::Generic,
            _ => SpecMode::Background,
        };
        let builder = Arc::new(Builder { device: d.clone(), layout, shader, samples });
        let compilers = match spec {
            SpecMode::Generic => 0,
            SpecMode::Background | SpecMode::Wait => Pool::threads(),
        };
        // One for each compiling thread (see `specialize`).
        let compiler_caches = (0..compilers).map(|_| new_cache()).collect::<Result<Vec<_>>>()?;
        let compiler = (spec != SpecMode::Generic).then(|| {
            let build = builder.clone();
            Pool::new(&compiler_caches, move |job: &Job, cache| build.build(&job.key, job.words.as_deref(), cache))
        });
        let copy = CopyPass::new(&d)?;

        // One-time setup: framebuffer cleared to black and far depth, the 1×1 white texture.
        let setup_cmd = cmds[FRAMES_IN_FLIGHT];
        Self::one_off(&gpu, setup_cmd, |cmd| unsafe {
            let none = (vk::ImageLayout::UNDEFINED, vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE);
            let dst = (vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::PipelineStageFlags2::CLEAR, vk::AccessFlags2::TRANSFER_WRITE);
            let color_range = [vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1)];
            barrier(&d, cmd, white.image, vk::ImageAspectFlags::COLOR, none, dst);
            d.cmd_clear_color_image(cmd, white.image, dst.0, &vk::ClearColorValue { float32: [1.0; 4] }, &color_range);
            barrier(&d, cmd, white.image, vk::ImageAspectFlags::COLOR, dst, Self::shader_read());
            Self::record_ready_efb(&d, cmd, &efb_color, &efb_depth);
        })?;

        eprintln!(
            "[render] Vulkan on {}, picture {:.3}:1, internal resolution {}x{}, {}x MSAA, presenting {:?}",
            gpu.device_name,
            settings.aspect,
            (EFB_WIDTH as f32 * efb_scale[0]).round(),
            (PICTURE_LINES as f32 * efb_scale[1]).round(),
            samples.as_raw(),
            swapchain.as_ref().map(|sc| sc.mode),
        );
        let decoded = if gpu.bc7 { "" } else { " (decoded: this GPU does not sample compressed textures)" };
        if let Some(pack) = &settings.hd_pack {
            eprintln!("[render] HD textures from {}{decoded}", pack.display());
        }
        if let Some(pack) = &settings.texture_pack {
            eprintln!("[render] texture pack: {} textures from {}{decoded}", pack.len(), pack.folder().display());
        }
        let hd = (settings.hd_pack.is_some() || settings.texture_pack.is_some())
            .then(|| HdLoader::new(settings.hd_pack.clone(), settings.texture_pack.clone(), gpu.bc7));
        let log = settings.frame_log.clone().map(FrameLog::new);
        let ahead = Arc::new(StagingAhead::new(gpu.host_buffer_maker(), if hd.is_some() { HD_UPLOAD_BUDGET as u64 } else { 0 }));
        let mut renderer = Renderer {
            gpu,
            alloc,
            surface_lost: false,
            no_display: None,
            efb_asked,
            efb_gone: false,
            hd_room: (true, Instant::now()),
            swapchain,
            window: size,
            recreate: false,
            settings,
            pool,
            frames,
            current: 0,
            efb_color,
            efb_depth,
            efb_resolved,
            samples,
            efb_scale,
            setup_cmd,
            set_layout,
            layout,
            shader,
            cache,
            compiler_caches,
            cache_path,
            builder,
            pipelines: FastMap::default(),
            compiler,
            spec,
            materials: Vec::new(),
            material_ids: FastMap::default(),
            material_cache: FastMap::default(),
            wanted: FastMap::default(),
            failed: FastSet::default(),
            copy,
            samplers: FastMap::default(),
            copies: FastSet::default(),
            textures: FastMap::default(),
            painted_mips: FastMap::default(),
            painted_levels: FastMap::default(),
            heap: Heap::default(),
            hd,
            hd_ready: VecDeque::new(),
            hd_pending: FastSet::default(),
            hd_shown: FastMap::default(),
            spares: FastMap::default(),
            copied_this_frame: FastSet::default(),
            copied_in_pass: FastSet::default(),
            white,
            readback: HostBuffer::null(),
            read_targets: FastMap::default(),
            copy_back: HostBuffer::null(),
            prepared: 0,
            room_prepared: 0,
            eyes: [None, None],
            eye_units: (1, 1),
            vr_screen: false,
            screen: None,
            menu_screen: None,
            filtered: None,
            mix_shown_lines: std::env::var("SB4_COPY_FILTER").as_deref() == Ok("console"),
            picture_size: None,
            timing: std::env::var_os("SB4_GX_TIMING").map(|_| (std::time::Duration::ZERO, 0)),
            overlay,
            log,
            query_rows: [None; FRAMES_IN_FLIGHT],
            ahead,
            dump_as: None,
        };
        renderer.make_ahead();
        Ok(renderer)
    }

    /// `--frame-log`: a game frame that came at `received` is drawn from now; pairing it with
    /// the frame before took `pair`.
    pub fn log_arrival(&mut self, frame: &Frame, received: Instant, pair: Duration) {
        if let Some(log) = self.log.as_mut() {
            let draws = frame.commands.iter().filter(|c| matches!(c, Command::Draw(_))).count() as u32;
            let bytes = frame.uploads.iter().map(|u| u.rgba.len() as u64).sum();
            log.arrival(frame.number, received, frame.due, pair, frame.uploads.len() as u32, bytes, draws);
        }
    }

    /// `--frame-log`: blending the next frame drawn, `t` of the way from the frame before, took
    /// `blend`.
    pub fn log_blend(&mut self, blend: Duration, t: f32) {
        if let Some(log) = self.log.as_mut() {
            log.blend_us = stats::us(blend);
            log.t = Some(t);
        }
    }

    /// GPU memory and host buffers, for the log.
    fn memory(&self) -> stats::Memory {
        let (vram_usage, vram_budget) = self.gpu.vram_usage().unwrap_or_default();
        let (textures_reserved, vram_used) = self.alloc.totals();
        // Kept geometry has memory of its own, outside the blocks.
        let geometry: u64 = self.heap.vertex.iter().chain(&self.heap.index).map(|a| a.bytes).sum();
        let vram_reserved = textures_reserved + geometry;
        let host_buffers = self
            .frames
            .iter()
            .flat_map(|f| [&f.vertices, &f.indices, &f.consts, &f.staging])
            .chain([&self.readback])
            .map(|b| b.size)
            .sum();
        stats::Memory { vram_usage, vram_budget, vram_reserved, vram_used, host_buffers }
    }

    fn efb_attachment() -> (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2) {
        (
            vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
            vk::AccessFlags2::COLOR_ATTACHMENT_WRITE | vk::AccessFlags2::COLOR_ATTACHMENT_READ,
        )
    }

    fn depth_attachment() -> (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2) {
        (
            vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL,
            vk::PipelineStageFlags2::EARLY_FRAGMENT_TESTS | vk::PipelineStageFlags2::LATE_FRAGMENT_TESTS,
            vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_WRITE | vk::AccessFlags2::DEPTH_STENCIL_ATTACHMENT_READ,
        )
    }

    fn shader_read() -> (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2) {
        (vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, vk::PipelineStageFlags2::FRAGMENT_SHADER, vk::AccessFlags2::SHADER_SAMPLED_READ)
    }

    /// Records `record` into `cmd`, submits it and waits for it to finish.
    pub(crate) fn one_off(gpu: &Gpu, cmd: vk::CommandBuffer, record: impl FnOnce(vk::CommandBuffer)) -> Result<()> {
        let d = &gpu.device;
        unsafe {
            d.reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty()).map_err(vk_err("reset command buffer"))?;
            d.begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))
                .map_err(vk_err("begin command buffer"))?;
            record(cmd);
            d.end_command_buffer(cmd).map_err(vk_err("end command buffer"))?;
            let cmd_infos = [vk::CommandBufferSubmitInfo::default().command_buffer(cmd)];
            d.queue_submit2(gpu.queue, &[vk::SubmitInfo2::default().command_buffer_infos(&cmd_infos)], vk::Fence::null())
                .map_err(vk_err("submit setup"))?;
            d.queue_wait_idle(gpu.queue).map_err(vk_err("wait for setup"))?;
        }
        Ok(())
    }

    /// Records clearing new render-target images to black and far depth, ready to draw into.
    fn record_ready_efb(d: &ash::Device, cmd: vk::CommandBuffer, color: &Image, depth: &Image) {
        let none = (vk::ImageLayout::UNDEFINED, vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE);
        let dst = (vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::PipelineStageFlags2::CLEAR, vk::AccessFlags2::TRANSFER_WRITE);
        let color_range = [vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1)];
        let depth_range = [vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::DEPTH).level_count(1).layer_count(1)];
        barrier(d, cmd, color.image, vk::ImageAspectFlags::COLOR, none, dst);
        barrier(d, cmd, depth.image, vk::ImageAspectFlags::DEPTH, none, dst);
        unsafe {
            d.cmd_clear_color_image(cmd, color.image, dst.0, &vk::ClearColorValue { float32: [0.0, 0.0, 0.0, 1.0] }, &color_range);
            d.cmd_clear_depth_stencil_image(cmd, depth.image, dst.0, &vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 }, &depth_range);
        }
        barrier(d, cmd, color.image, vk::ImageAspectFlags::COLOR, dst, Self::efb_attachment());
        barrier(d, cmd, depth.image, vk::ImageAspectFlags::DEPTH, dst, Self::depth_attachment());
    }

    /// Resizes the render target to suit a picture `width`×`height` on screen. Call with the
    /// GPU idle. Textures copied from the old one are made again at the new size by their next
    /// copy.
    fn fit_efb(&mut self, width: u32, height: u32) -> Result<()> {
        // In VR the picture's size is set for the headset already: the internal scale is for the
        // window's.
        let internal = if self.picture_size.is_some() { 1.0 } else { self.settings.scale };
        let scale = efb_scale(width, height, internal, self.gpu.limits.max_image_dimension2_d);
        let extent = efb_extent(scale);
        if extent == self.efb_asked {
            // The one there is was made for this, at its size or, for want of room, a smaller one.
            if extent == self.efb_extent() {
                self.efb_scale = scale;
            }
            return Ok(());
        }
        let d = self.gpu.device.clone();
        let (scale, (color, depth, resolved)) = match create_efb(&self.gpu, &mut self.alloc, extent, self.samples) {
            Ok(made) => {
                self.destroy_efb();
                (scale, made)
            }
            // There may be room for it once the old one is gone, if not for both.
            Err(_) => {
                self.destroy_efb();
                create_efb_that_fits(&self.gpu, &mut self.alloc, (width, height), internal, self.samples)?
            }
        };
        (self.efb_color, self.efb_depth, self.efb_resolved) = (color, depth, resolved);
        self.efb_gone = false;
        let (color, depth) = (&self.efb_color, &self.efb_depth);
        Self::one_off(&self.gpu, self.setup_cmd, |cmd| Self::record_ready_efb(&d, cmd, color, depth))?;
        (self.efb_scale, self.efb_asked) = (scale, extent);
        Ok(())
    }

    /// Lets go of the render target. With the GPU idle.
    fn destroy_efb(&mut self) {
        if std::mem::replace(&mut self.efb_gone, true) {
            return;
        }
        for image in [&self.efb_color, &self.efb_depth].into_iter().chain(self.efb_resolved.iter().flatten()) {
            self.gpu.destroy_image(&mut self.alloc, image);
        }
    }

    /// Whether the card has room for more HD textures (see [`HD_MEMORY_SHARE`]), looked at once
    /// a second.
    fn room_for_hd(&mut self) -> bool {
        if self.hd_room.1.elapsed() >= Duration::from_secs(1) {
            let room = self.gpu.vram_usage().is_none_or(|(used, budget)| budget == 0 || used as f64 <= budget as f64 * HD_MEMORY_SHARE);
            if !room && self.hd_room.0 {
                eprintln!("[render] the graphics card's memory is nearly full; more HD textures wait");
            }
            self.hd_room = (room, Instant::now());
        }
        self.hd_room.0
    }

    /// What the game's side tells how much staging the frames it sends will need.
    pub fn staging_ahead(&self) -> Arc<StagingAhead> {
        self.ahead.clone()
    }

    pub fn device_name(&self) -> &str {
        &self.gpu.device_name
    }

    pub fn overlay_mode(&self) -> sb4_settings::PerformanceOverlay {
        self.overlay.mode()
    }

    /// The window is on a monitor with this refresh rate now (for the performance overlay).
    pub fn set_refresh_rate(&mut self, hz: Option<u32>) {
        self.overlay.set_refresh_rate(hz);
    }

    /// Shows or hides the performance overlay.
    pub fn set_overlay(&mut self, mode: sb4_settings::PerformanceOverlay) {
        self.overlay.set_mode(mode);
    }

    /// Takes the VR options' latest egui frame: the page to show (on the window, and on the
    /// headset's screen) or none, and the pictures egui changed.
    pub fn set_menu(&mut self, frame: crate::painter::MenuFrame) {
        self.overlay.set_menu(frame);
    }

    /// The most pixels per point the VR options were last drawn at (`None` before they are).
    pub fn menu_pixels_per_point(&self) -> Option<f32> {
        self.overlay.menu_pixels_per_point()
    }

    /// The biggest picture side the GPU takes.
    pub fn max_texture_side(&self) -> usize {
        self.gpu.limits.max_image_dimension2_d as usize
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.window = (width, height);
        self.recreate = true;
    }

    fn efb_extent(&self) -> vk::Extent2D {
        self.efb_color.extent
    }

    fn recreate_swapchain(&mut self) -> Result<()> {
        self.turn_to(Stage::Swapchain);
        let started = Instant::now();
        let result = self.recreate_swapchain_now();
        if let Some(log) = self.log.as_mut() {
            log.now.recreate_us += stats::us(started.elapsed());
        }
        result
    }

    fn recreate_swapchain_now(&mut self) -> Result<()> {
        self.recreate = false;
        unsafe { self.gpu.device.device_wait_idle() }.map_err(vk_err("wait for GPU"))?;
        let mut old = self.swapchain.take();
        if self.surface_lost {
            if let Some(old) = old.take() {
                self.gpu.destroy_swapchain(&old);
            }
            self.gpu.remake_surface()?;
            self.surface_lost = false;
        }
        let new = if self.window.0 == 0 || self.window.1 == 0 {
            Ok(None)
        } else {
            self.gpu.create_swapchain(
                self.window.0,
                self.window.1,
                self.settings.vsync,
                self.settings.covers_monitor,
                old.as_ref().map_or(vk::SwapchainKHR::null(), |s| s.handle),
            )
        };
        if let Some(old) = old {
            self.gpu.destroy_swapchain(&old);
        }
        let Some(new) = new? else {
            // Minimised: keep rendering, show nothing (in VR, on the headset).
            return match self.picture_size {
                Some((w, h)) => self.fit_efb(w, h),
                None => Ok(()),
            };
        };
        let (x0, y0, x1, y1) = letterbox(new.extent.width, new.extent.height, self.settings.aspect);
        self.swapchain = Some(new);
        let (w, h) = self.picture_size.unwrap_or(((x1 - x0) as u32, (y1 - y0) as u32));
        self.fit_efb(w, h)
    }

    /// The pipeline for `key`: its own when its material's has been made, otherwise the generic
    /// one for the same state (made now, once), asking for the material's to be made.
    fn pipeline(&mut self, key: PipelineKey) -> Result<vk::Pipeline> {
        if let Some(&p) = self.pipelines.get(&key) {
            return Ok(p);
        }
        if key.material != 0 && self.spec != SpecMode::Generic {
            self.want(key);
            if self.spec == SpecMode::Wait
                && let Some(p) = self.wait_for(key)
            {
                return Ok(p);
            }
        }
        let generic = PipelineKey { material: 0, ..key };
        if let Some(&p) = self.pipelines.get(&generic) {
            return Ok(p);
        }
        // To be made ahead of time: waited for if a thread is at it, made here if it still waits
        // its turn behind others.
        if self.wanted.contains_key(&generic)
            && !self.compiler.as_ref().is_some_and(|c| c.take_back(generic))
            && let Some(p) = self.wait_for(generic)
        {
            return Ok(p);
        }
        let started = Instant::now();
        self.turn_to(Stage::Pipeline);
        let pipeline = self.builder.build(&generic, None, self.cache)?;
        self.turn_to(Stage::Recording);
        if let Some(log) = self.log.as_mut() {
            log.now.pipelines_made += 1;
            log.now.pipeline_us += stats::us(started.elapsed());
        }
        self.pipelines.insert(generic, pipeline);
        Ok(pipeline)
    }

    /// Waits for a pipeline the background threads are to make. `None` if they cannot.
    fn wait_for(&mut self, key: PipelineKey) -> Option<vk::Pipeline> {
        self.turn_to(Stage::PipelineWait);
        while !self.pipelines.contains_key(&key) && !self.failed.contains(&key) {
            let done = self.compiler.as_ref().and_then(|c| c.done.recv().ok())?;
            self.finish(done);
        }
        self.turn_to(Stage::Recording);
        self.pipelines.get(&key).copied()
    }

    /// The drawing thread turns to `stage`: should it take long, the log says so (see [`watch`]).
    fn turn_to(&self, stage: Stage) {
        watch::at(stage, || self.wanted.keys().filter(|key| !self.pipelines.contains_key(key) && !self.failed.contains(key)).count());
    }

    /// Has the generic pipelines for the kinds of draw the game makes made in the background.
    fn make_ahead(&mut self) {
        let Some(compiler) = &self.compiler else { return };
        for &(blend, has_alpha, topology, depth_from_texture, cutout) in KINDS {
            if cutout && self.samples == vk::SampleCountFlags::TYPE_1 {
                continue;
            }
            let key = PipelineKey { blend, has_alpha, topology, depth_from_texture, cutout, material: 0 };
            // Before any specialised one.
            let need = Arc::new(AtomicU32::new(1 << 24));
            self.wanted.insert(key, need.clone());
            compiler.push(Job { key, words: None, need });
        }
    }

    /// Has the pipeline for a material's draws made in the background, and counts the draw.
    fn want(&mut self, key: PipelineKey) {
        if let Some(need) = self.wanted.get(&key) {
            need.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let Some(compiler) = &self.compiler else { return };
        let need = Arc::new(AtomicU32::new(1));
        self.wanted.insert(key, need.clone());
        compiler.push(Job { key, words: Some(self.materials[key.material as usize - 1].clone()), need });
    }

    /// Takes in a pipeline a background thread made.
    fn finish(&mut self, done: specialize::Done) {
        match done.pipeline {
            Ok(pipeline) => {
                self.pipelines.insert(done.key, pipeline);
            }
            Err(e) => {
                eprintln!("[render] a specialised pipeline failed, its draws stay generic: {e}");
                self.failed.insert(done.key);
            }
        }
    }

    /// Whether game frame `number` is one to write out.
    fn dumps(&self, number: u64) -> bool {
        self.settings.dump.as_ref().is_some_and(|d| number >= d.from && d.to.is_none_or(|to| number <= to) && number % d.every.max(1) == 0)
            && dump_only(number)
    }

    /// Takes in the pipelines the background threads have made.
    fn collect_pipelines(&mut self) {
        while let Some(done) = self.compiler.as_ref().and_then(|c| c.done.try_recv().ok()) {
            self.finish(done);
        }
    }

    /// The material of a draw whose registers start at `blocks` (1 and up; 0 is no material:
    /// the generic pipeline).
    fn material(&mut self, blocks: &Blocks, consts: &[u32], extra: &[u32]) -> u32 {
        if self.spec == SpecMode::Generic {
            return 0;
        }
        if let Some(&m) = self.material_cache.get(&(blocks.bp, blocks.xf_regs)) {
            return m;
        }
        let part = |at: u32, len: usize| -> Option<&[u32]> {
            let at = at as usize;
            if at + len <= consts.len() {
                Some(&consts[at..at + len])
            } else {
                at.checked_sub(consts.len()).and_then(|at| extra.get(at..at + len))
            }
        };
        let id = match (part(blocks.bp, 256), part(blocks.xf_regs, 0x58)) {
            (Some(bp), Some(xf)) => {
                let words = Arc::new(specialize::words(bp, xf));
                match self.material_ids.get(&words) {
                    Some(&id) => id,
                    None => {
                        self.materials.push(words.clone());
                        let id = self.materials.len() as u32;
                        self.material_ids.insert(words, id);
                        id
                    }
                }
            }
            _ => 0,
        };
        self.material_cache.insert((blocks.bp, blocks.xf_regs), id);
        id
    }

    /// The player's own texture pack, when one is used.
    pub(crate) fn texture_pack(&self) -> Option<Arc<sb4_hd::community::Pack>> {
        self.settings.texture_pack.clone()
    }

    /// The sampler for a sampler word; with `painted_mips`, for a texture whose colour mip
    /// levels are painted; `hd` says whether the texture shows a larger copy, of which kind and
    /// how much larger; with `picture`, for a
    /// texture of the game's that a draw shows as a picture, which the texture filtering setting
    /// applies to. Framebuffer copies and textures read as data keep the game's own filtering
    /// whatever the setting: the game blurs, glows and warps by the filtering it chose for
    /// them, and forced blending smears offsets and depths that are meant to be read exactly.
    fn sampler(&mut self, word: u32, painted_mips: bool, hd: HdShown, picture: bool) -> Result<vk::Sampler> {
        let texture_filter = if picture { self.settings.texture_filter } else { TextureFilter::Game };
        let forced = texture_filter != TextureFilter::Game;
        if let Some(&s) = self.samplers.get(&(word, painted_mips, hd, forced)) {
            return Ok(s);
        }
        let address = |w: u32| match w {
            0 => vk::SamplerAddressMode::CLAMP_TO_EDGE,
            2 => vk::SamplerAddressMode::MIRRORED_REPEAT,
            _ => vk::SamplerAddressMode::REPEAT,
        };
        let filter = |linear: bool| if linear { vk::Filter::LINEAR } else { vk::Filter::NEAREST };
        let mip = sampler::mip_mode(word);
        // The settings may force the filtering: linear, with smooth blending between mip levels
        // (where the texture has them).
        let (mag, min, mip_linear) = match texture_filter {
            TextureFilter::Game => (sampler::mag_linear(word), sampler::min_linear(word), mip == 2),
            TextureFilter::Linear => (true, true, true),
        };
        let max_bias = self.gpu.limits.max_sampler_lod_bias;
        let (min_lod, max_lod, bias, mip_linear) = levels_of_detail(word, mip_linear, min, painted_mips, hd);
        // Anisotropic filtering sharpens textures seen at a slant; it only means something when
        // the texture is filtered. Painted mip levels fade with the slant: it would undo that.
        let anisotropy = f32::from(self.settings.anisotropy).min(self.gpu.limits.max_sampler_anisotropy);
        let anisotropic = anisotropy > 1.0 && min && !painted_mips;
        let info = vk::SamplerCreateInfo::default()
            .address_mode_u(address(sampler::wrap_s(word)))
            .address_mode_v(address(sampler::wrap_t(word)))
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .mag_filter(filter(mag))
            .min_filter(filter(min))
            .mipmap_mode(if mip_linear { vk::SamplerMipmapMode::LINEAR } else { vk::SamplerMipmapMode::NEAREST })
            .mip_lod_bias(bias.clamp(-max_bias, max_bias))
            .min_lod(min_lod)
            .max_lod(max_lod)
            .anisotropy_enable(anisotropic)
            .max_anisotropy(if anisotropic { anisotropy } else { 1.0 });
        let s = unsafe { self.gpu.device.create_sampler(&info, None) }.map_err(vk_err("create sampler"))?;
        self.samplers.insert((word, painted_mips, hd, forced), s);
        if let Some(log) = self.log.as_mut() {
            log.now.samplers_made += 1;
        }
        Ok(s)
    }

    /// Records texture creation and upload for the frame's new textures, and puts HD copies
    /// that finished loading in place of the textures they stand for.
    /// Sizes the staging buffer for them and `geometry` bytes after them, and returns the bytes
    /// they take.
    fn upload_textures(&mut self, frame: &Frame, f: usize, geometry: usize) -> Result<usize> {
        if let Some(hd) = &self.hd {
            self.hd_ready.extend(hd.finished());
        }
        let mut hd_now = Vec::new();
        let mut hd_bytes = 0usize;
        // What the frame puts in place besides: the HD copies share what is left of the budget.
        let own = frame.uploads.iter().map(|u| u.rgba.len().div_ceil(16) * 16).sum::<usize>() + geometry;
        // (With no room for more on the card they stay where they are, for when there is.)
        while !self.hd_ready.is_empty()
            && self.room_for_hd()
            && let Some(loaded) = self.hd_ready.pop_front()
        {
            // A texture let go of meanwhile, or a copy that could not be read (the original stays).
            if !self.hd_pending.contains(&loaded.id) {
                continue;
            }
            let Some(texture) = loaded.picture else {
                self.hd_pending.remove(&loaded.id);
                continue;
            };
            let size: usize = texture.levels.iter().map(|l| l.len().div_ceil(16) * 16).sum();
            if !hd_now.is_empty() && (hd_bytes + own + size > HD_UPLOAD_BUDGET || hd_now.len() >= HD_UPLOADS_PER_FRAME) {
                self.hd_ready.push_front(Loaded { id: loaded.id, picture: Some(texture), original: loaded.original });
                break;
            }
            self.hd_pending.remove(&loaded.id);
            hd_bytes += size;
            hd_now.push((loaded.id, texture, loaded.original));
        }
        let textures = frame.uploads.iter().map(|u| u.rgba.len().div_ceil(16) * 16).sum::<usize>() + hd_bytes;
        if textures + geometry > 0 {
            self.ensure_staging(f, (textures + geometry) as u64)?;
        }
        if frame.uploads.is_empty() && hd_now.is_empty() {
            return Ok(0);
        }
        if let Some(log) = self.log.as_mut() {
            log.now.uploads += frame.uploads.len() as u32;
            log.now.upload_bytes += frame.uploads.iter().map(|u| u.rgba.len() as u64).sum::<u64>();
            log.now.hd_uploads += hd_now.len() as u32;
            log.now.hd_bytes += hd_bytes as u64;
        }
        let d = self.gpu.device.clone();
        let cmd = self.frames[f].cmd;
        let mut offset = 0usize;
        // What goes into the staging buffer, copied all together once the commands are recorded.
        let mut copies: Vec<(usize, &[u8])> = Vec::new();
        for up in &frame.uploads {
            copies.push((offset, &up.rgba));
            let extent = vk::Extent2D { width: up.width.max(1), height: up.height.max(1) };
            let image = self.gpu.create_image(
                &mut self.alloc,
                COLOR_FORMAT,
                extent,
                up.levels.max(1),
                vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
                vk::ImageAspectFlags::COLOR,
            )?;
            let dst = (vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::PipelineStageFlags2::COPY, vk::AccessFlags2::TRANSFER_WRITE);
            barrier(
                &d,
                cmd,
                image.image,
                vk::ImageAspectFlags::COLOR,
                (vk::ImageLayout::UNDEFINED, vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE),
                dst,
            );
            let mut regions = Vec::new();
            let mut level_offset = offset;
            for level in 0..up.levels.max(1) {
                let (w, h) = ((extent.width >> level).max(1), (extent.height >> level).max(1));
                regions.push(
                    vk::BufferImageCopy::default()
                        .buffer_offset(level_offset as u64)
                        .image_subresource(
                            vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).mip_level(level).layer_count(1),
                        )
                        .image_extent(vk::Extent3D { width: w, height: h, depth: 1 }),
                );
                level_offset += (w * h * 4) as usize;
            }
            unsafe { d.cmd_copy_buffer_to_image(cmd, self.frames[f].staging.buffer, image.image, dst.0, &regions) };
            barrier(&d, cmd, image.image, vk::ImageAspectFlags::COLOR, dst, Self::shader_read());
            if let Some(old) = self.textures.insert(up.id, image) {
                self.frames[f].garbage.push(old);
            }
            // The id now holds the original again, to be sampled as one until a copy replaces it.
            self.hd_shown.remove(&up.id);
            self.copies.remove(&up.id);
            if up.painted_mips != PaintedMips::default() {
                self.painted_mips.insert(up.id, up.painted_mips);
                self.painted_levels.insert(up.id, up.levels.max(1));
            } else {
                self.painted_mips.remove(&up.id);
                self.painted_levels.remove(&up.id);
            }
            offset += up.rgba.len().div_ceil(16) * 16;
            // A painted level is shown where the console shows it, however large the picture:
            // its copy, four times as fine, is finer than the screen's pixels in a small picture
            // and would shimmer there, so a small picture keeps the game's own.
            let too_fine = up.painted_mips.any() && self.efb_scale.iter().any(|scale| *scale < PAINTED_HD_SCALE);
            if let (Some(copy), Some(hd), false) = (up.hd, &self.hd, too_fine) {
                hd.request(up.id, copy, (up.width, up.height));
                self.hd_pending.insert(up.id);
            }
        }
        for (id, texture, original) in &hd_now {
            let id = *id;
            use sb4_hd::community::Format;
            let format = match texture.format {
                Format::Bc1 => vk::Format::BC1_RGBA_UNORM_BLOCK,
                Format::Bc2 => vk::Format::BC2_UNORM_BLOCK,
                Format::Bc3 => vk::Format::BC3_UNORM_BLOCK,
                Format::Bc7 => vk::Format::BC7_UNORM_BLOCK,
                Format::Rgba8 => COLOR_FORMAT,
            };
            // An HD copy is optional: one this GPU cannot hold leaves the original in place.
            let largest = self.gpu.limits.max_image_dimension2_d;
            if texture.width > largest || texture.height > largest || texture.levels.is_empty() {
                eprintln!("[render] an HD texture of {}x{} is too large for this GPU; keeping the original", texture.width, texture.height);
                continue;
            }
            // The copy of a texture with painted levels has a copy of each level the game uses
            // (see `sb4_hd::painted_key`); one with fewer is not that copy.
            if self.painted_levels.get(&id).is_some_and(|levels| (texture.levels.len() as u32) < *levels) {
                continue;
            }
            if self.painted_levels.contains_key(&id) && std::env::var_os("SB4_TEX_LOG").is_some() {
                eprintln!("[hd] a copy of painted levels is shown: {}x{}, {} levels", texture.width, texture.height, texture.levels.len());
            }
            let extent = vk::Extent2D { width: texture.width, height: texture.height };
            let image = match self.gpu.create_image(
                &mut self.alloc,
                format,
                extent,
                texture.levels.len() as u32,
                vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
                vk::ImageAspectFlags::COLOR,
            ) {
                Ok(image) => image,
                Err(e) => {
                    eprintln!("[render] an HD texture could not be created ({e}); keeping the original");
                    continue;
                }
            };
            let dst = (vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::PipelineStageFlags2::COPY, vk::AccessFlags2::TRANSFER_WRITE);
            barrier(
                &d,
                cmd,
                image.image,
                vk::ImageAspectFlags::COLOR,
                (vk::ImageLayout::UNDEFINED, vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE),
                dst,
            );
            let mut regions = Vec::new();
            for (level, bytes) in texture.levels.iter().enumerate() {
                let (w, h) = texture.level_dims(level);
                copies.push((offset, bytes));
                regions.push(
                    vk::BufferImageCopy::default()
                        .buffer_offset(offset as u64)
                        .image_subresource(
                            vk::ImageSubresourceLayers::default()
                                .aspect_mask(vk::ImageAspectFlags::COLOR)
                                .mip_level(level as u32)
                                .layer_count(1),
                        )
                        .image_extent(vk::Extent3D { width: w, height: h, depth: 1 }),
                );
                offset += bytes.len().div_ceil(16) * 16;
            }
            unsafe { d.cmd_copy_buffer_to_image(cmd, self.frames[f].staging.buffer, image.image, dst.0, &regions) };
            barrier(&d, cmd, image.image, vk::ImageAspectFlags::COLOR, dst, Self::shader_read());
            if let Some(old) = self.textures.insert(id, image) {
                self.frames[f].garbage.push(old);
            }
            self.hd_shown.insert(id, crate::hd::lod_shift(*original, (texture.width, texture.height)));
        }
        self.frames[f].staging.write_many(&copies);
        Ok(textures)
    }

    /// Makes frame slot `f`'s staging buffer hold `bytes`, with the one made ahead if there is one.
    fn ensure_staging(&mut self, f: usize, bytes: u64) -> Result<()> {
        if self.frames[f].staging.size >= bytes {
            return Ok(());
        }
        match self.ahead.take(bytes) {
            Some(made) => {
                self.gpu.destroy_host_buffer(&mut self.frames[f].staging);
                self.frames[f].staging = made;
            }
            None => {
                self.gpu.ensure_host_buffer(&mut self.frames[f].staging, bytes, vk::BufferUsageFlags::TRANSFER_SRC)?;
            }
        }
        self.ahead.set_capacity(self.frames.iter().map(|p| p.staging.size).min().unwrap_or(0));
        Ok(())
    }

    /// Records making the frame's new kept geometry: copies into the heap's buffers from the
    /// staging buffer, after `offset` bytes of it (taken by the textures).
    fn upload_geometry(&mut self, frame: &Frame, f: usize, mut offset: usize) -> Result<()> {
        if frame.geometry_uploads.is_empty() {
            return Ok(());
        }
        let d = self.gpu.device.clone();
        let cmd = self.frames[f].cmd;
        let mut copies: Vec<(vk::Buffer, vk::BufferCopy)> = Vec::new();
        for up in &frame.geometry_uploads {
            let vertices = (up.vertices.len() / VERTEX_SIZE) as u64;
            let indices = up.indices.len() as u64;
            let (vertex_arena, first_vertex) =
                Heap::place(&self.gpu, &mut self.heap.vertex, vertices, HEAP_VERTICES, VERTEX_SIZE as u64, vk::BufferUsageFlags::VERTEX_BUFFER)?;
            let (index_arena, first_index) =
                Heap::place(&self.gpu, &mut self.heap.index, indices, HEAP_INDICES, 4, vk::BufferUsageFlags::INDEX_BUFFER)?;
            let index_bytes: &[u8] = unsafe { std::slice::from_raw_parts(up.indices.as_ptr().cast(), up.indices.len() * 4) };
            let staging = &mut self.frames[f].staging;
            staging.write(offset, &up.vertices);
            copies.push((
                self.heap.vertex[vertex_arena].buffer,
                vk::BufferCopy { src_offset: offset as u64, dst_offset: first_vertex * VERTEX_SIZE as u64, size: up.vertices.len() as u64 },
            ));
            offset += up.vertices.len();
            staging.write(offset, index_bytes);
            copies.push((
                self.heap.index[index_arena].buffer,
                vk::BufferCopy { src_offset: offset as u64, dst_offset: first_index * 4, size: index_bytes.len() as u64 },
            ));
            offset += index_bytes.len();
            let placement = Placement {
                vertex_arena,
                first_vertex: first_vertex as u32,
                vertices: vertices as u32,
                index_arena,
                first_index: first_index as u32,
                indices: indices as u32,
            };
            if let Some(old) = self.heap.placed.insert(up.id, placement) {
                self.frames[f].geometry_garbage.push(old);
            }
        }
        for (buffer, region) in copies {
            unsafe { d.cmd_copy_buffer(cmd, self.frames[f].staging.buffer, buffer, &[region]) };
        }
        let written = [vk::MemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::COPY)
            .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
            .dst_stage_mask(vk::PipelineStageFlags2::VERTEX_ATTRIBUTE_INPUT | vk::PipelineStageFlags2::INDEX_INPUT)
            .dst_access_mask(vk::AccessFlags2::VERTEX_ATTRIBUTE_READ | vk::AccessFlags2::INDEX_READ)];
        unsafe { d.cmd_pipeline_barrier2(cmd, &vk::DependencyInfo::default().memory_barriers(&written)) };
        Ok(())
    }

    fn begin_efb(&self, cmd: vk::CommandBuffer) {
        let color = [vk::RenderingAttachmentInfo::default()
            .image_view(self.efb_color.view)
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::LOAD)
            .store_op(vk::AttachmentStoreOp::STORE)];
        let depth = vk::RenderingAttachmentInfo::default()
            .image_view(self.efb_depth.view)
            .image_layout(vk::ImageLayout::DEPTH_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::LOAD)
            .store_op(vk::AttachmentStoreOp::STORE);
        let info = vk::RenderingInfo::default()
            .render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent: self.efb_extent() })
            .layer_count(1)
            .color_attachments(&color)
            .depth_attachment(&depth);
        let d = &self.gpu.device;
        unsafe {
            d.cmd_begin_rendering(cmd, &info);
            d.cmd_set_front_face(cmd, vk::FrontFace::CLOCKWISE);
        }
    }

    /// Renders one frame and shows its display copy, if it has one.
    pub fn render(&mut self, frame: &Frame) -> Result<()> {
        self.render_blended(frame, None, true)
    }

    /// Renders a frame, or the same frame again (with `blended`, its draws' register blocks
    /// put part of the way from the frame before: extra register words to follow the frame's
    /// own, and each command's blocks), and if `show`, shows its display copy, if it has one.
    /// A frame's new textures are made the first time it is drawn; it must be drawn once, shown
    /// or not, before the next frame, whose draws may use its copies.
    pub fn render_blended(&mut self, frame: &Frame, blended: Option<(&[u32], &[Blocks])>, show: bool) -> Result<()> {
        self.render_pass(frame, blended, show, Pass::Game)
    }

    fn render_pass(&mut self, frame: &Frame, blended: Option<(&[u32], &[Blocks])>, show: bool, pass: Pass) -> Result<()> {
        let result = self.render_pass_now(frame, blended, show, pass);
        self.turn_to(Stage::Waiting);
        result
    }

    fn render_pass_now(&mut self, frame: &Frame, blended: Option<(&[u32], &[Blocks])>, show: bool, pass: Pass) -> Result<()> {
        let entered = Instant::now();
        let game = matches!(pass, Pass::Game);
        // Not while an eye's render target stands in for the game's.
        if self.recreate && game && self.no_display.is_none_or(|(_, tried)| tried.elapsed() >= DISPLAY_RETRY) {
            match self.recreate_swapchain() {
                Ok(()) => {
                    if self.no_display.take().is_some() {
                        eprintln!("[render] the window can be drawn to again");
                    }
                }
                // The display is going through a change (a monitor switched off, a driver being
                // replaced): the game goes on unseen meanwhile, and the surface is made anew.
                Err(e) => {
                    let now = Instant::now();
                    let since = self.no_display.map_or(now, |(since, _)| since);
                    if self.no_display.is_none() {
                        eprintln!("[render] the window cannot be drawn to just now ({e}); trying again");
                    } else if since.elapsed() >= DISPLAY_GONE && self.picture_size.is_none() {
                        // (In a headset the game is played without the window.)
                        return Err(e);
                    }
                    self.no_display = Some((since, now));
                    (self.recreate, self.surface_lost) = (true, true);
                }
            }
        }
        let d = self.gpu.device.clone();
        let f = self.current;
        self.current = (self.current + 1) % FRAMES_IN_FLIGHT;
        self.overlay.poll(&self.gpu, &mut self.alloc, self.setup_cmd);
        self.collect_pipelines();
        self.material_cache.clear();
        // What the overlay measures: this call's time, less what it spends waiting.
        let measuring = self.overlay.measuring();
        let started = measuring.then(Instant::now);
        let mut waited = Duration::ZERO;
        let waiting = Instant::now();
        self.turn_to(Stage::Card);
        unsafe {
            d.wait_for_fences(&[self.frames[f].fence], true, u64::MAX).map_err(vk_err("wait for frame"))?;
            d.reset_fences(&[self.frames[f].fence]).map_err(vk_err("reset fence"))?;
        }
        self.turn_to(Stage::Recording);
        let fence_wait = waiting.elapsed();
        if measuring {
            waited += fence_wait;
        }
        self.read_gpu_time(f);
        for image in std::mem::take(&mut self.frames[f].garbage) {
            self.gpu.destroy_image(&mut self.alloc, &image);
        }
        for placement in std::mem::take(&mut self.frames[f].geometry_garbage) {
            self.heap.release(placement);
        }
        self.overlay.slot_ready(&self.gpu, &mut self.alloc, f)?;
        let recording = std::time::Instant::now();
        let prepared = if game { self.prepared } else { self.room_prepared };
        let first_time = frame.number != prepared || frame.number == 0;
        if first_time {
            for id in &frame.evictions {
                for image in [self.textures.remove(id), self.spares.remove(id)].into_iter().flatten() {
                    self.frames[f].garbage.push(image);
                }
                self.hd_pending.remove(id);
                self.hd_shown.remove(id);
                self.copies.remove(id);
                self.painted_mips.remove(id);
                self.painted_levels.remove(id);
            }
            for id in &frame.geometry_evictions {
                if let Some(placement) = self.heap.placed.remove(id) {
                    self.frames[f].geometry_garbage.push(placement);
                }
            }
            // The room makes no framebuffer copies, and the game's are for its own frames.
            if game {
                self.copied_this_frame.clear();
            }
        }
        self.copied_in_pass.clear();

        // Frame data into this frame's buffers, unless they hold it already.
        let index_bytes: &[u8] = unsafe { std::slice::from_raw_parts(frame.indices.as_ptr().cast(), frame.indices.len() * 4) };
        let const_bytes: &[u8] = unsafe { std::slice::from_raw_parts(frame.consts.as_ptr().cast(), frame.consts.len() * 4) };
        let (extra, blocks) = blended.unzip();
        let extra = extra.unwrap_or_default();
        let extra_bytes: &[u8] = unsafe { std::slice::from_raw_parts(extra.as_ptr().cast(), extra.len() * 4) };
        {
            let pf = &mut self.frames[f];
            let consts_size = (const_bytes.len() + extra_bytes.len()) as u64;
            let replaced = [
                self.gpu.ensure_host_buffer(&mut pf.vertices, frame.vertices.len() as u64, vk::BufferUsageFlags::VERTEX_BUFFER)?,
                self.gpu.ensure_host_buffer(&mut pf.indices, index_bytes.len() as u64, vk::BufferUsageFlags::INDEX_BUFFER)?,
                self.gpu.ensure_host_buffer(&mut pf.consts, consts_size, vk::BufferUsageFlags::STORAGE_BUFFER)?,
            ];
            if pf.holds != frame.number || frame.number == 0 || replaced.contains(&true) {
                pf.vertices.write(0, &frame.vertices);
                pf.indices.write(0, index_bytes);
                pf.consts.write(0, const_bytes);
                pf.holds = frame.number;
            }
            pf.consts.write(const_bytes.len(), extra_bytes);
        }

        let cmd = self.frames[f].cmd;
        unsafe {
            d.reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty()).map_err(vk_err("reset command buffer"))?;
            d.begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT))
                .map_err(vk_err("begin command buffer"))?;
        }
        let queries = if game && (measuring || self.log.is_some()) { self.frames[f].queries } else { vk::QueryPool::null() };
        if queries != vk::QueryPool::null() {
            unsafe { d.cmd_reset_query_pool(cmd, queries, 0, QUERIES) };
            Self::timestamp(&d, cmd, queries, 0);
        }
        let (mut draws, mut triangles) = (0u32, 0u64);
        let mut written = false;
        if first_time {
            let geometry: usize = frame.geometry_uploads.iter().map(|u| u.vertices.len() + 4 * u.indices.len()).sum();
            self.turn_to(Stage::Textures);
            let textures = self.upload_textures(frame, f, geometry)?;
            self.upload_geometry(frame, f, textures)?;
            self.turn_to(Stage::Recording);
            if game {
                self.prepared = frame.number;
            } else {
                self.room_prepared = frame.number;
            }
        }

        // A swapchain image to show the display copy on.
        let mut target = None;
        if game && show && frame.commands.iter().any(|c| matches!(c, Command::Present { .. })) {
            if let Some(sc) = &self.swapchain {
                let waiting = measuring.then(Instant::now);
                self.turn_to(Stage::Image);
                let acquired = unsafe { self.gpu.swapchain_fn.acquire_next_image(sc.handle, u64::MAX, self.frames[f].acquired, vk::Fence::null()) };
                self.turn_to(Stage::Recording);
                if let Some(waiting) = waiting {
                    waited += waiting.elapsed();
                }
                match acquired {
                    Ok((index, suboptimal)) => {
                        target = Some(index);
                        if suboptimal {
                            self.recreate = true;
                        }
                    }
                    Err(e) => match display_changed(e) {
                        Some(surface_lost) => {
                            self.recreate = true;
                            self.surface_lost |= surface_lost;
                        }
                        None => return Err(format!("acquire swapchain image: {e}")),
                    },
                }
            }
        }

        let dump_this = (first_time || self.dump_as.is_some())
            && match pass {
                Pass::Game => self.dumps(frame.picture),
                Pass::Preview => self.settings.dump.is_some(),
                Pass::Eye { .. } => false,
            };
        let mut dumped: Option<(u32, u32)> = None;
        let mut dumped_bgra = false;

        // VR: the screen the room is drawn round, with the game's last picture (and the VR
        // options over it while they are open).
        if let (Pass::Eye { screen: Some(out), .. }, Some((kept, extent))) = (pass, self.screen.as_ref().map(|s| (s.image, s.extent))) {
            let origin = vk::Offset2D::default();
            if self.overlay.menu_ready() {
                let (menu, view) = self.menu_screen_for(f, extent)?;
                self.copy_out(cmd, kept, origin, menu, extent, overlay::attachment());
                let canvas = Canvas { image: menu, view, extent, format: COLOR_FORMAT, before: None };
                self.overlay.record_menu(&self.gpu, cmd, f, &canvas)?;
                let to_src = (vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::TRANSFER_READ);
                barrier(&d, cmd, menu, vk::ImageAspectFlags::COLOR, overlay::attachment(), to_src);
                self.copy_out(cmd, menu, origin, out, extent, Self::headset_ready());
            } else {
                self.copy_out(cmd, kept, origin, out, extent, Self::headset_ready());
            }
        }
        // The copies the game waits to have back, and where in the buffer each goes: answered
        // by the frame's first drawing.
        let mut reads: Vec<(usize, &CopyRead)> = Vec::new();
        if first_time && game {
            let mut end = 0;
            for command in &frame.commands {
                if let Command::ReadCopy(read) = command {
                    reads.push((end, read));
                    end += read.width as usize * read.height as usize * 4;
                }
            }
            if end > 0 {
                self.gpu.ensure_host_buffer(&mut self.copy_back, end as u64, vk::BufferUsageFlags::TRANSFER_DST)?;
            }
        }
        let mut read_back: Vec<(usize, &CopyRead)> = Vec::new();
        // The drawing before ended by clearing the framebuffer: its clear is done before the sky,
        // the first thing this one draws, not over it.
        barrier(&d, cmd, self.efb_color.image, vk::ImageAspectFlags::COLOR, Self::efb_attachment(), Self::efb_attachment());
        barrier(&d, cmd, self.efb_depth.image, vk::ImageAspectFlags::DEPTH, Self::depth_attachment(), Self::depth_attachment());
        self.begin_efb(cmd);
        let mut bound = Bound::default();
        let mut presented = false;
        let mut copied_out = false;
        for (i, command) in frame.commands.iter().enumerate() {
            match command {
                Command::Draw(draw) => {
                    draws += 1;
                    if draw.topology == Topology::Triangles {
                        triangles += u64::from(draw.index_count / 3);
                    }
                    let draw_blocks = blocks.and_then(|b| b.get(i)).copied().unwrap_or(draw.blocks);
                    self.draw(cmd, f, draw, draw_blocks, (&frame.consts, extra), &mut bound)?
                }
                Command::Clear(clear) => {
                    let Some(rect) = scaled_rect(clear.rect, self.efb_scale, self.efb_extent()) else { continue };
                    let mut attachments = Vec::new();
                    if clear.clear_color || clear.clear_alpha {
                        let c = clear.color.map(|v| v as f32 / 255.0);
                        attachments.push(vk::ClearAttachment {
                            aspect_mask: vk::ImageAspectFlags::COLOR,
                            color_attachment: 0,
                            clear_value: vk::ClearValue { color: vk::ClearColorValue { float32: c } },
                        });
                    }
                    if let Some(depth) = clear.depth {
                        attachments.push(vk::ClearAttachment {
                            aspect_mask: vk::ImageAspectFlags::DEPTH,
                            color_attachment: 0,
                            clear_value: vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth, stencil: 0 } },
                        });
                    }
                    if !attachments.is_empty() {
                        let rects = [vk::ClearRect { rect, base_array_layer: 0, layer_count: 1 }];
                        unsafe { d.cmd_clear_attachments(cmd, &attachments, &rects) };
                    }
                }
                Command::Present { source, filter, gamma } => {
                    let Some(src) = scaled_rect(*source, self.efb_scale, self.efb_extent()) else { continue };
                    // In VR: an eye's picture goes to the headset, and the game's pictures shown
                    // go to the headset's screen as well as the window.
                    let out = match pass {
                        Pass::Eye { image, .. } => Some((image, src.extent, Self::headset_ready())),
                        Pass::Game if show && self.vr_screen => self.screen_for(f, src.extent)?.map(|s| (s, src.extent, Self::screen_ready())),
                        Pass::Game | Pass::Preview => None,
                    }
                    .filter(|_| !copied_out);
                    // Not shown nor dumped (drawn again only for its copies): nothing reads the
                    // display copy, and the framebuffer stays as it is.
                    let shown_here = target.is_some() && self.swapchain.is_some() && !presented;
                    if !shown_here && out.is_none() && !(dump_this && dumped.is_none()) {
                        continue;
                    }
                    unsafe { d.cmd_end_rendering(cmd) };
                    let to_src = (vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::TRANSFER_READ);
                    let mixed = self.mix_shown_lines && filter.mixes();
                    let plain = !mixed && filter.keeps_brightness() && *gamma == 1.0;
                    let read = if mixed { self.with_filter_lines(src) } else { src };
                    let picture = match self.resolve(cmd, vk::ImageAspectFlags::COLOR, read, to_src) {
                        Some(resolved) => resolved,
                        None => {
                            barrier(&d, cmd, self.efb_color.image, vk::ImageAspectFlags::COLOR, Self::efb_attachment(), to_src);
                            self.efb_color.image
                        }
                    };
                    // What is shown, kept for the headset and written out is the picture as the
                    // copy makes it; the framebuffer itself stays as it is.
                    let picture = if plain { picture } else { self.filter_picture(cmd, f, *source, src, filter, mixed, *gamma)? };
                    if let Some((image, extent, ready)) = out {
                        self.copy_out(cmd, picture, src.offset, image, extent, ready);
                        copied_out = true;
                    }
                    if let (Some(index), Some(sc), false) = (target, &self.swapchain, presented) {
                        if queries != vk::QueryPool::null() {
                            Self::timestamp(&d, cmd, queries, 1);
                        }
                        self.blit_to_swapchain(cmd, sc, index, picture, src, queries);
                        written = queries != vk::QueryPool::null();
                        presented = true;
                        let (x0, y0, x1, y1) = letterbox(sc.extent.width, sc.extent.height, self.settings.aspect);
                        let facts = Facts {
                            picture: [x0 as f32, y0 as f32, x1 as f32, y1 as f32],
                            internal: ((EFB_WIDTH as f32 * self.efb_scale[0]).round() as u32, (PICTURE_LINES as f32 * self.efb_scale[1]).round() as u32),
                            msaa: self.samples.as_raw(),
                            present: match sc.mode {
                                vk::PresentModeKHR::MAILBOX => "Mailbox",
                                vk::PresentModeKHR::IMMEDIATE => "Immediate",
                                vk::PresentModeKHR::FIFO => "FIFO",
                                _ => "Other",
                            },
                        };
                        let drawn = self.overlay.record(&self.gpu, cmd, f, sc, index, &facts)?;
                        // What is on screen, with the overlay: written out instead of the game's own picture.
                        let screen = dump_this && dumped.is_none() && drawn && sc.readable;
                        let shown = if drawn { Self::swapchain_drawn() } else { Self::swapchain_written() };
                        let image = sc.images[index as usize];
                        let present = (vk::ImageLayout::PRESENT_SRC_KHR, vk::PipelineStageFlags2::NONE, vk::AccessFlags2::NONE);
                        if screen {
                            let read = (vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::TRANSFER_READ);
                            barrier(&d, cmd, image, vk::ImageAspectFlags::COLOR, shown, read);
                            let size = sc.extent.width as u64 * sc.extent.height as u64 * 4;
                            self.gpu.ensure_host_buffer(&mut self.readback, size, vk::BufferUsageFlags::TRANSFER_DST)?;
                            let region = vk::BufferImageCopy::default()
                                .image_subresource(vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1))
                                .image_extent(vk::Extent3D { width: sc.extent.width, height: sc.extent.height, depth: 1 });
                            unsafe { d.cmd_copy_image_to_buffer(cmd, image, read.0, self.readback.buffer, &[region]) };
                            dumped = Some((sc.extent.width, sc.extent.height));
                            dumped_bgra = sc.format == vk::Format::B8G8R8A8_UNORM;
                            barrier(&d, cmd, image, vk::ImageAspectFlags::COLOR, read, present);
                        } else {
                            barrier(&d, cmd, image, vk::ImageAspectFlags::COLOR, shown, present);
                        }
                    }
                    if dump_this && dumped.is_none() {
                        let size = src.extent.width as u64 * src.extent.height as u64 * 4;
                        self.gpu.ensure_host_buffer(&mut self.readback, size, vk::BufferUsageFlags::TRANSFER_DST)?;
                        let region = vk::BufferImageCopy::default()
                            .image_subresource(vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1))
                            .image_offset(vk::Offset3D { x: src.offset.x, y: src.offset.y, z: 0 })
                            .image_extent(vk::Extent3D { width: src.extent.width, height: src.extent.height, depth: 1 });
                        unsafe {
                            d.cmd_copy_image_to_buffer(cmd, picture, to_src.0, self.readback.buffer, &[region]);
                        }
                        dumped = Some((src.extent.width, src.extent.height));
                    }
                    if self.efb_resolved.is_none() {
                        barrier(&d, cmd, self.efb_color.image, vk::ImageAspectFlags::COLOR, to_src, Self::efb_attachment());
                    }
                    self.begin_efb(cmd);
                    bound = Bound::default();
                }
                Command::CopyToTexture(copy) => {
                    unsafe { d.cmd_end_rendering(cmd) };
                    self.copy_to_texture(cmd, f, copy)?;
                    self.begin_efb(cmd);
                    // The copy pass has its own pipeline layout and descriptors.
                    bound = Bound::default();
                }
                Command::ReadCopy(read) => {
                    let Some(&(offset, _)) = reads.iter().find(|(_, r)| std::ptr::eq(*r, read)) else { continue };
                    unsafe { d.cmd_end_rendering(cmd) };
                    if self.read_copy(cmd, read, offset)? {
                        read_back.push((offset, read));
                    }
                    self.begin_efb(cmd);
                    bound = Bound::default();
                }
            }
        }
        unsafe { d.cmd_end_rendering(cmd) };
        if queries != vk::QueryPool::null() {
            // A frame that put nothing on the screen has all its work between the first and last.
            if !written {
                Self::timestamp(&d, cmd, queries, 1);
                Self::timestamp(&d, cmd, queries, 2);
            }
            Self::timestamp(&d, cmd, queries, 3);
        }
        unsafe { d.end_command_buffer(cmd).map_err(vk_err("end command buffer"))? };
        if let Some((total, count)) = &mut self.timing {
            *total += recording.elapsed();
            *count += 1;
            if *count == 600 {
                eprintln!(
                    "[render-timing] {:.3} ms to record a frame of {} commands ({} vertices, {} consts streamed)",
                    total.as_secs_f64() * 1000.0 / 600.0,
                    frame.commands.len(),
                    frame.vertices.len() / VERTEX_SIZE,
                    frame.consts.len()
                );
                (*total, *count) = (std::time::Duration::ZERO, 0);
            }
        }

        // Submit; if an image was acquired, wait for it and present it.
        let cmd_infos = [vk::CommandBufferSubmitInfo::default().command_buffer(cmd)];
        let mut waits = Vec::new();
        let mut signals = Vec::new();
        if let (Some(index), Some(sc)) = (target, &self.swapchain) {
            waits.push(vk::SemaphoreSubmitInfo::default().semaphore(self.frames[f].acquired).stage_mask(vk::PipelineStageFlags2::ALL_TRANSFER));
            signals.push(vk::SemaphoreSubmitInfo::default().semaphore(sc.rendered[index as usize]).stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS));
        }
        let submit = vk::SubmitInfo2::default().command_buffer_infos(&cmd_infos).wait_semaphore_infos(&waits).signal_semaphore_infos(&signals);
        self.turn_to(Stage::Submitting);
        unsafe { d.queue_submit2(self.gpu.queue, &[submit], self.frames[f].fence) }.map_err(vk_err("submit frame"))?;
        self.turn_to(Stage::Presenting);
        let presenting = Instant::now();
        if let (Some(index), Some(sc)) = (target, &mut self.swapchain) {
            let swapchains = [sc.handle];
            let indices = [index];
            let wait = [sc.rendered[index as usize]];
            sc.presented += 1;
            let ids = [sc.presented];
            let mut present_ids = vk::PresentIdKHR::default().present_ids(&ids);
            let mut info = vk::PresentInfoKHR::default().wait_semaphores(&wait).swapchains(&swapchains).image_indices(&indices);
            if self.gpu.present_wait.is_some() {
                info = info.push_next(&mut present_ids);
            }
            let waiting = measuring.then(Instant::now);
            let queued = unsafe { self.gpu.swapchain_fn.queue_present(self.gpu.queue, &info) };
            if let Some(waiting) = waiting {
                waited += waiting.elapsed();
            }
            match queued {
                Ok(suboptimal) => self.recreate |= suboptimal,
                Err(e) => match display_changed(e) {
                    Some(surface_lost) => {
                        self.recreate = true;
                        self.surface_lost |= surface_lost;
                    }
                    None => return Err(format!("present: {e}")),
                },
            }
            // With vsync, the next frame waits until the one before this is on screen, so no
            // more are drawn than are shown; only so long, in case it never shows (a hidden
            // window).
            if let (true, Some(waiter), 2..) = (self.settings.vsync, &self.gpu.present_wait, sc.presented) {
                let waiting = measuring.then(Instant::now);
                let _ = unsafe { waiter.wait_for_present(sc.handle, sc.presented - 1, 100_000_000) };
                if let Some(waiting) = waiting {
                    waited += waiting.elapsed();
                }
            }
            if let Some(started) = started {
                let total = started.elapsed();
                self.overlay.presented(total.saturating_sub(waited).as_secs_f32() * 1000.0, waited.as_secs_f32() * 1000.0, draws, triangles);
                self.frames[f].timed_at = (queries != vk::QueryPool::null()).then(sb4_perf::now_us);
            }
        }
        let presented_in = if target.is_some() { presenting.elapsed() } else { Duration::ZERO };
        if self.log.is_some() {
            let memory = self.log.as_ref().is_some_and(FrameLog::sample_due).then(|| self.memory());
            let log = self.log.as_mut().unwrap();
            let row = log.drawn(entered, fence_wait, presented_in, frame.number, blocks.is_some(), target.is_some());
            if queries != vk::QueryPool::null() {
                self.query_rows[f] = Some(row);
            }
            if let Some(memory) = memory {
                log.sample(memory);
            }
        }

        if !read_back.is_empty() {
            unsafe { d.wait_for_fences(&[self.frames[f].fence], true, u64::MAX) }.map_err(vk_err("wait for copies"))?;
            for (offset, read) in read_back {
                let end = offset + read.width as usize * read.height as usize * 4;
                // The game may have given up waiting.
                let _ = read.reply.try_send(self.copy_back.read(end)[offset..].to_vec());
            }
        }
        if let (Some((w, h)), Some(dump)) = (dumped, &self.settings.dump) {
            unsafe { d.wait_for_fences(&[self.frames[f].fence], true, u64::MAX) }.map_err(vk_err("wait for dump"))?;
            let name = match pass {
                Pass::Game => format!("frame-{:06}{}.png", frame.picture, self.dump_as.as_deref().unwrap_or("")),
                _ => format!("room-{:06}.png", frame.number & !crate::room::ROOM_IDS),
            };
            let path = dump.dir.join(name);
            if let Err(e) = write_png(&path, w, h, self.readback.read((w * h * 4) as usize), dumped_bgra) {
                eprintln!("[render] could not write {}: {e}", path.display());
            }
        }
        Ok(())
    }

    /// VR: draws a frame of the theater room for eye `eye` (0 left, 1 right) and copies its
    /// picture into `out`, a headset image the size given to [`Self::set_eyes`].
    /// With `screen`, the headset's image of the screen, the last game picture is copied into
    /// that too (its size is [`Self::screen_size`]).
    pub fn render_eye(&mut self, frame: &Frame, eye: usize, out: vk::Image, screen: Option<vk::Image>) -> Result<()> {
        let Some(mut target) = self.eyes.get_mut(eye).and_then(Option::take) else {
            return Err(format!("no render target for eye {eye}"));
        };
        // The game's render target and frame log are set aside while the room is drawn.
        let log = self.log.take();
        self.swap_target(&mut target);
        let result = self.render_pass(frame, None, true, Pass::Eye { image: out, screen });
        self.swap_target(&mut target);
        self.eyes[eye] = Some(target);
        self.log = log;
        result
    }

    /// Development aid: draws a frame of the theater room as the left eye would see it, and
    /// writes it out beside the frame dumps (with `--dump-frames`).
    pub fn render_preview(&mut self, frame: &Frame) -> Result<()> {
        let Some(mut target) = self.eyes[0].take() else {
            return Err("no render target for the preview".into());
        };
        let log = self.log.take();
        self.swap_target(&mut target);
        let result = self.render_pass(frame, None, true, Pass::Preview);
        self.swap_target(&mut target);
        self.eyes[0] = Some(target);
        self.log = log;
        result
    }

    fn swap_target(&mut self, t: &mut Target) {
        std::mem::swap(&mut self.efb_color, &mut t.color);
        std::mem::swap(&mut self.efb_depth, &mut t.depth);
        std::mem::swap(&mut self.efb_resolved, &mut t.resolved);
        std::mem::swap(&mut self.efb_scale, &mut t.scale);
    }

    /// VR: makes the eyes' render targets `width`×`height` pixels, or with `None` lets them go.
    /// Waits for the GPU.
    /// If the new ones cannot be made, the old ones stay.
    pub fn set_eyes(&mut self, size: Option<(u32, u32)>) -> Result<()> {
        self.wait_idle()?;
        let mut made: Vec<Target> = Vec::with_capacity(2);
        if let Some((width, height)) = size {
            let units = eye_units(width, height);
            let extent = vk::Extent2D { width, height };
            let scale = [width as f32 / units.0 as f32, height as f32 / units.1 as f32];
            for _ in 0..2 {
                match self.make_target(extent, scale) {
                    Ok(target) => made.push(target),
                    Err(e) => {
                        for target in made {
                            self.destroy_target(target);
                        }
                        return Err(e);
                    }
                }
            }
            self.eye_units = units;
        }
        let mut made = made.into_iter();
        for eye in 0..2 {
            if let Some(old) = std::mem::replace(&mut self.eyes[eye], made.next()) {
                self.destroy_target(old);
            }
        }
        Ok(())
    }

    fn make_target(&mut self, extent: vk::Extent2D, scale: [f32; 2]) -> Result<Target> {
        let (color, depth, resolved) = create_efb(&self.gpu, &mut self.alloc, extent, self.samples)?;
        let d = self.gpu.device.clone();
        let target = Target { color, depth, resolved, scale };
        match Self::one_off(&self.gpu, self.setup_cmd, |cmd| Self::record_ready_efb(&d, cmd, &target.color, &target.depth)) {
            Ok(()) => Ok(target),
            Err(e) => {
                self.destroy_target(target);
                Err(e)
            }
        }
    }

    fn destroy_target(&mut self, target: Target) {
        for image in target.images() {
            self.gpu.destroy_image(&mut self.alloc, image);
        }
    }

    /// Waits until the GPU has done everything sent to it.
    pub fn wait_idle(&self) -> Result<()> {
        unsafe { self.gpu.device.device_wait_idle() }.map_err(vk_err("wait for GPU"))
    }

    /// VR: the picture's shape and whether the window waits for the monitor, from the next
    /// frame (the headset is shown 16:9, and the window must not hold it up).
    pub fn set_shape(&mut self, aspect: f64, vsync: bool) {
        self.settings.aspect = aspect;
        self.settings.vsync = vsync;
        self.recreate = true;
    }

    /// VR: the size of the eyes' pictures in framebuffer pixels, the units the room is drawn in.
    pub fn eye_units(&self) -> (u32, u32) {
        self.eye_units
    }

    /// VR: keeps the game's pictures shown for the headset's screen too, or stops.
    pub fn set_vr_screen(&mut self, on: bool) {
        self.vr_screen = on;
    }

    /// VR: the size of the game picture kept for the headset's screen, once there is one.
    pub fn screen_size(&self) -> Option<(u32, u32)> {
        self.screen.as_ref().map(|s| (s.extent.width, s.extent.height))
    }

    /// The image the game's picture is kept in for the headset's screen, made `extent` in size
    /// (the old one let go when frame slot `f` is next used, when nothing reads it any more).
    fn screen_for(&mut self, f: usize, extent: vk::Extent2D) -> Result<Option<vk::Image>> {
        if self.screen.as_ref().is_none_or(|s| s.extent != extent) {
            use vk::ImageUsageFlags as U;
            let image = self.gpu.create_image(&mut self.alloc, COLOR_FORMAT, extent, 1, U::TRANSFER_DST | U::TRANSFER_SRC, vk::ImageAspectFlags::COLOR)?;
            if let Some(old) = self.screen.replace(image) {
                self.frames[f].garbage.push(old);
            }
        }
        Ok(self.screen.as_ref().map(|s| s.image))
    }

    /// The image the VR options are drawn on over the kept picture, made `extent` in size.
    fn menu_screen_for(&mut self, f: usize, extent: vk::Extent2D) -> Result<(vk::Image, vk::ImageView)> {
        if self.menu_screen.as_ref().is_none_or(|s| s.extent != extent) {
            use vk::ImageUsageFlags as U;
            let usage = U::COLOR_ATTACHMENT | U::TRANSFER_DST | U::TRANSFER_SRC;
            let image = self.gpu.create_image(&mut self.alloc, COLOR_FORMAT, extent, 1, usage, vk::ImageAspectFlags::COLOR)?;
            if let Some(old) = self.menu_screen.replace(image) {
                self.frames[f].garbage.push(old);
            }
        }
        Ok(self.menu_screen.as_ref().map(|s| (s.image, s.view)).expect("just made"))
    }

    /// How a headset image is handed back: ready to draw into, as the runtime gave it.
    fn headset_ready() -> (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2) {
        (vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL, vk::PipelineStageFlags2::ALL_COMMANDS, vk::AccessFlags2::NONE)
    }

    /// How the kept screen picture waits: to be copied from.
    fn screen_ready() -> (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2) {
        (vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::TRANSFER_READ)
    }

    /// VR: makes the game's render target for a picture `width`×`height` pixels instead of the
    /// window's, or with `None` for the window's again. Takes effect at the next frame.
    pub fn set_picture_size(&mut self, size: Option<(u32, u32)>) {
        if self.picture_size != size {
            self.picture_size = size;
            self.recreate = true;
        }
    }

    /// The settings menu: the internal resolution, anisotropic filtering and texture filtering,
    /// from the next frame. New filtering waits for the GPU: every sampler is made afresh.
    pub fn set_quality(&mut self, scale: f32, anisotropy: u8, texture_filter: TextureFilter) -> Result<()> {
        if self.settings.scale != scale {
            self.settings.scale = scale;
            self.recreate = true;
        }
        if (self.settings.anisotropy, self.settings.texture_filter) != (anisotropy, texture_filter) {
            self.wait_idle()?;
            self.settings.anisotropy = anisotropy;
            self.settings.texture_filter = texture_filter;
            for (_, sampler) in self.samplers.drain() {
                unsafe { self.gpu.device.destroy_sampler(sampler, None) };
            }
        }
        Ok(())
    }

    /// What an OpenXR session is made with: the Vulkan instance, GPU, device and queue family.
    pub fn vulkan_handles(&self) -> (vk::Instance, vk::PhysicalDevice, vk::Device, u32) {
        (self.gpu.instance.handle(), self.gpu.physical, self.gpu.device.handle(), self.gpu.queue_family)
    }

    /// Copies an `extent` region of `picture` (ready to be copied from) at `from` to the top
    /// left of `image`, which is left as `ready` says. What `image` held is dropped, once what
    /// read it before is done. The bytes are copied as they are: the headset's images are sRGB,
    /// as the game's colours are.
    fn copy_out(
        &self,
        cmd: vk::CommandBuffer,
        picture: vk::Image,
        from: vk::Offset2D,
        image: vk::Image,
        extent: vk::Extent2D,
        ready: (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2),
    ) {
        let d = &self.gpu.device;
        let before = (vk::ImageLayout::UNDEFINED, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::NONE);
        let dst = (vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::TRANSFER_WRITE);
        barrier(d, cmd, image, vk::ImageAspectFlags::COLOR, before, dst);
        let layers = vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1);
        let region = vk::ImageCopy::default()
            .src_subresource(layers)
            .src_offset(vk::Offset3D { x: from.x, y: from.y, z: 0 })
            .dst_subresource(layers)
            .extent(vk::Extent3D { width: extent.width, height: extent.height, depth: 1 });
        unsafe { d.cmd_copy_image(cmd, picture, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, image, dst.0, &[region]) };
        barrier(d, cmd, image, vk::ImageAspectFlags::COLOR, dst, ready);
    }

    /// Copies a framebuffer region into the texture `copy.id`, at the internal resolution or the
    /// console's (`copy.detail`). Called outside a render pass.
    fn copy_to_texture(&mut self, cmd: vk::CommandBuffer, f: usize, copy: &TextureCopy) -> Result<()> {
        let d = self.gpu.device.clone();
        let [across, down] = self.efb_scale;
        let extent = match copy.detail {
            CopyDetail::Internal => vk::Extent2D {
                width: ((copy.width as f32 * across).round() as u32).max(1),
                height: ((copy.height as f32 * down).round() as u32).max(1),
            },
            CopyDetail::Console { .. } => vk::Extent2D { width: copy.width.max(1), height: copy.height.max(1) },
        };
        // The game frame's first copy into this texture: the texture as it was becomes the
        // spare, for drawings of the frame again to read until they copy, and the copy goes into
        // the old spare.
        self.copies.insert(copy.id);
        if self.copied_this_frame.insert(copy.id)
            && let Some(current) = self.textures.remove(&copy.id)
            && let Some(spare) = self.spares.insert(copy.id, current)
        {
            self.textures.insert(copy.id, spare);
        }
        self.copied_in_pass.insert(copy.id);
        // What the game copied there is no longer the texture an HD copy was made of.
        self.hd_shown.remove(&copy.id);
        self.hd_pending.remove(&copy.id);
        // A copy the game repeats draws into the texture it made last time.
        if self.textures.get(&copy.id).is_none_or(|image| image.extent != extent) {
            let image = self.gpu.create_image(
                &mut self.alloc,
                COLOR_FORMAT,
                extent,
                1,
                vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
                vk::ImageAspectFlags::COLOR,
            )?;
            if let Some(old) = self.textures.insert(copy.id, image) {
                self.frames[f].garbage.push(old);
            }
        }
        let (target, target_view) = {
            let image = &self.textures[&copy.id];
            (image.image, image.view)
        };

        let (aspect, attached) = if copy.depth {
            (vk::ImageAspectFlags::DEPTH, Self::depth_attachment())
        } else {
            (vk::ImageAspectFlags::COLOR, Self::efb_attachment())
        };
        let read = Self::shader_read();
        let efb = self.efb_extent();
        let whole = vk::Rect2D { offset: vk::Offset2D::default(), extent: efb };
        let area = scaled_rect(copy.source, self.efb_scale, efb).unwrap_or(whole);
        let area = if copy.filter.is_none() { area } else { self.with_filter_lines(area) };
        let multisampled = self.resolve(cmd, aspect, area, read).is_some();
        let source = match (&self.efb_resolved, copy.depth) {
            (Some([_, depth]), true) => depth,
            (Some([color, _]), false) => color,
            (None, true) => &self.efb_depth,
            (None, false) => &self.efb_color,
        };
        if !multisampled {
            barrier(&d, cmd, source.image, aspect, attached, read);
        }
        // The old contents go, once earlier draws have finished sampling them and an earlier
        // copy into the same texture has finished writing it.
        barrier(
            &d,
            cmd,
            target,
            vk::ImageAspectFlags::COLOR,
            (
                vk::ImageLayout::UNDEFINED,
                vk::PipelineStageFlags2::FRAGMENT_SHADER | vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
                vk::AccessFlags2::COLOR_ATTACHMENT_WRITE,
            ),
            Self::efb_attachment(),
        );

        let color = [vk::RenderingAttachmentInfo::default()
            .image_view(target_view)
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::DONT_CARE)
            .store_op(vk::AttachmentStoreOp::STORE)];
        let area = vk::Rect2D { offset: vk::Offset2D::default(), extent };
        let info = vk::RenderingInfo::default().render_area(area).layer_count(1).color_attachments(&color);
        let r = copy.source;
        let (u, v) = (across / efb.width as f32, down / efb.height as f32);
        let region = [r.x as f32 * u, r.y as f32 * v, (r.x + r.width) as f32 * u, (r.y + r.height) as f32 * v];
        let mut params = CopyParams::new(r, region, v, copy.format, copy.intensity as u32 | (!copy.alpha as u32) << 1, &copy.filter);
        if let CopyDetail::Console { averaged } = copy.detail {
            // A half-size copy takes four console pixels into a texel.
            let pixels = if copy.half { 2 } else { 1 };
            // (The sampler averages two pixels each way on its own.)
            let places = |scale: f32| if averaged { (pixels as f32 * scale / 2.0).ceil().clamp(pixels as f32, 15.0) as u32 } else { pixels };
            params.flags |= places(across) << 8 | places(down) << 12;
            params.texel = [(region[2] - region[0]) / extent.width as f32, (region[3] - region[1]) / extent.height as f32];
        }
        let params = params.bytes();
        let image_info = [vk::DescriptorImageInfo {
            sampler: vk::Sampler::null(),
            image_view: source.view,
            image_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        }];
        let sampler_info =
            [vk::DescriptorImageInfo { sampler: self.copy.sampler, image_view: vk::ImageView::null(), image_layout: vk::ImageLayout::UNDEFINED }];
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_binding(if copy.depth { 1 } else { 0 })
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&image_info),
            vk::WriteDescriptorSet::default().dst_binding(2).descriptor_type(vk::DescriptorType::SAMPLER).image_info(&sampler_info),
        ];
        unsafe {
            d.cmd_begin_rendering(cmd, &info);
            d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, if copy.depth { self.copy.depth } else { self.copy.color });
            d.cmd_set_viewport(
                cmd,
                0,
                &[vk::Viewport { x: 0.0, y: 0.0, width: extent.width as f32, height: extent.height as f32, min_depth: 0.0, max_depth: 1.0 }],
            );
            d.cmd_set_scissor(cmd, 0, &[area]);
            self.gpu.push_fn.cmd_push_descriptor_set(cmd, vk::PipelineBindPoint::GRAPHICS, self.copy.layout, 0, &writes);
            d.cmd_push_constants(cmd, self.copy.layout, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, 0, params);
            d.cmd_draw(cmd, 3, 1, 0, 0);
            d.cmd_end_rendering(cmd);
        }
        barrier(&d, cmd, target, vk::ImageAspectFlags::COLOR, Self::efb_attachment(), read);
        if !multisampled {
            barrier(&d, cmd, source.image, aspect, read, attached);
        }
        Ok(())
    }

    /// Records bringing the texture a framebuffer copy made (`read.id`, as the commands so far
    /// leave it) down to the console's size and into the copy-back buffer at `offset`, as
    /// RGBA8 row by row. `false` if there is no such texture. Called outside a render pass.
    fn read_copy(&mut self, cmd: vk::CommandBuffer, read: &CopyRead, offset: usize) -> Result<bool> {
        let Some(source) = self.textures.get(&read.id).map(|image| image.view) else { return Ok(false) };
        let extent = vk::Extent2D { width: read.width.max(1), height: read.height.max(1) };
        let d = self.gpu.device.clone();
        if !self.read_targets.contains_key(&(extent.width, extent.height)) {
            use vk::ImageUsageFlags as U;
            let image = self.gpu.create_image(&mut self.alloc, COLOR_FORMAT, extent, 1, U::COLOR_ATTACHMENT | U::TRANSFER_SRC, vk::ImageAspectFlags::COLOR)?;
            self.read_targets.insert((extent.width, extent.height), image);
        }
        let (target, target_view) = self.read_targets.get(&(extent.width, extent.height)).map(|image| (image.image, image.view)).expect("just made");
        // What it held was copied out by an earlier frame.
        let before = (vk::ImageLayout::UNDEFINED, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::NONE);
        let to_src = (vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::TRANSFER_READ);
        barrier(&d, cmd, target, vk::ImageAspectFlags::COLOR, before, Self::efb_attachment());
        let color = [vk::RenderingAttachmentInfo::default()
            .image_view(target_view)
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::DONT_CARE)
            .store_op(vk::AttachmentStoreOp::STORE)];
        let area = vk::Rect2D { offset: vk::Offset2D::default(), extent };
        let info = vk::RenderingInfo::default().render_area(area).layer_count(1).color_attachments(&color);
        let params = CopyParams::new(Rect::default(), [0.0, 0.0, extent.width as f32, extent.height as f32], 0.0, 0, 0, &CopyFilter::NONE);
        // A copy is left ready to be sampled.
        let image_info = [vk::DescriptorImageInfo { sampler: vk::Sampler::null(), image_view: source, image_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL }];
        let writes = [vk::WriteDescriptorSet::default().dst_binding(0).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&image_info)];
        let region = vk::BufferImageCopy::default()
            .buffer_offset(offset as u64)
            .image_subresource(vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1))
            .image_extent(vk::Extent3D { width: extent.width, height: extent.height, depth: 1 });
        unsafe {
            d.cmd_begin_rendering(cmd, &info);
            d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.copy.read);
            d.cmd_set_viewport(
                cmd,
                0,
                &[vk::Viewport { x: 0.0, y: 0.0, width: extent.width as f32, height: extent.height as f32, min_depth: 0.0, max_depth: 1.0 }],
            );
            d.cmd_set_scissor(cmd, 0, &[area]);
            self.gpu.push_fn.cmd_push_descriptor_set(cmd, vk::PipelineBindPoint::GRAPHICS, self.copy.layout, 0, &writes);
            d.cmd_push_constants(cmd, self.copy.layout, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, 0, params.bytes());
            d.cmd_draw(cmd, 3, 1, 0, 0);
            d.cmd_end_rendering(cmd);
        }
        barrier(&d, cmd, target, vk::ImageAspectFlags::COLOR, Self::efb_attachment(), to_src);
        unsafe { d.cmd_copy_image_to_buffer(cmd, target, to_src.0, self.copy_back.buffer, &[region]) };
        Ok(true)
    }

    /// `area` of the render target with the framebuffer line above it and the one below, which
    /// a copy filter reads, as far as the render target goes.
    fn with_filter_lines(&self, area: vk::Rect2D) -> vk::Rect2D {
        let extent = self.efb_extent();
        let line = self.efb_scale[1].ceil() as i32 + 1;
        let top = (area.offset.y - line).max(0);
        let bottom = (area.offset.y + area.extent.height as i32 + line).min(extent.height as i32);
        vk::Rect2D { offset: vk::Offset2D { x: area.offset.x, y: top }, extent: vk::Extent2D { width: area.extent.width, height: (bottom - top).max(1) as u32 } }
    }

    /// The picture a display copy of the framebuffer region `source` (`src` in the render
    /// target) shows when it has a copy filter or a gamma: the region through both, in an image
    /// of its own that is left ready to be copied from, at the place it has in the render
    /// target. The render target's colour (resolved, if multisampled) is ready to be copied
    /// from, and is left so. Without `mixed`, the filter's weights all go to the line itself
    /// (see `mix_shown_lines`). Called outside a render pass.
    #[allow(clippy::too_many_arguments)]
    fn filter_picture(&mut self, cmd: vk::CommandBuffer, f: usize, source: Rect, src: vk::Rect2D, filter: &CopyFilter, mixed: bool, gamma: f32) -> Result<vk::Image> {
        let d = self.gpu.device.clone();
        let extent = self.efb_extent();
        if self.filtered.as_ref().is_none_or(|image| image.extent != extent) {
            use vk::ImageUsageFlags as U;
            let image = self.gpu.create_image(&mut self.alloc, COLOR_FORMAT, extent, 1, U::COLOR_ATTACHMENT | U::TRANSFER_SRC, vk::ImageAspectFlags::COLOR)?;
            if let Some(old) = self.filtered.replace(image) {
                self.frames[f].garbage.push(old);
            }
        }
        let (target, target_view) = self.filtered.as_ref().map(|image| (image.image, image.view)).expect("just made");
        let picture = match &self.efb_resolved {
            Some([color, _]) => color,
            None => &self.efb_color,
        };
        let to_src = (vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::TRANSFER_READ);
        let read = Self::shader_read();
        barrier(&d, cmd, picture.image, vk::ImageAspectFlags::COLOR, to_src, read);
        // What it held was copied from by an earlier frame.
        let before = (vk::ImageLayout::UNDEFINED, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::NONE);
        barrier(&d, cmd, target, vk::ImageAspectFlags::COLOR, before, Self::efb_attachment());

        let color = [vk::RenderingAttachmentInfo::default()
            .image_view(target_view)
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::DONT_CARE)
            .store_op(vk::AttachmentStoreOp::STORE)];
        let info = vk::RenderingInfo::default().render_area(src).layer_count(1).color_attachments(&color);
        // The image is the render target's size, so a place in one is the same place in the other.
        let v = self.efb_scale[1] / extent.height as f32;
        let index = if gamma == 1.0 { 0 } else if gamma < 2.0 { 1 } else { 2 };
        let params = CopyParams::new(source, [0.0, 0.0, 1.0, 1.0], v, 0, index << 4 | u32::from(!mixed) << 6, filter);
        let image_info = [vk::DescriptorImageInfo { sampler: vk::Sampler::null(), image_view: picture.view, image_layout: read.0 }];
        let sampler_info =
            [vk::DescriptorImageInfo { sampler: self.copy.sampler, image_view: vk::ImageView::null(), image_layout: vk::ImageLayout::UNDEFINED }];
        let writes = [
            vk::WriteDescriptorSet::default().dst_binding(0).descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&image_info),
            vk::WriteDescriptorSet::default().dst_binding(2).descriptor_type(vk::DescriptorType::SAMPLER).image_info(&sampler_info),
        ];
        unsafe {
            d.cmd_begin_rendering(cmd, &info);
            d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.copy.show);
            d.cmd_set_viewport(
                cmd,
                0,
                &[vk::Viewport { x: 0.0, y: 0.0, width: extent.width as f32, height: extent.height as f32, min_depth: 0.0, max_depth: 1.0 }],
            );
            d.cmd_set_scissor(cmd, 0, &[src]);
            self.gpu.push_fn.cmd_push_descriptor_set(cmd, vk::PipelineBindPoint::GRAPHICS, self.copy.layout, 0, &writes);
            d.cmd_push_constants(cmd, self.copy.layout, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, 0, params.bytes());
            d.cmd_draw(cmd, 3, 1, 0, 0);
            d.cmd_end_rendering(cmd);
        }
        barrier(&d, cmd, target, vk::ImageAspectFlags::COLOR, Self::efb_attachment(), to_src);
        barrier(&d, cmd, picture.image, vk::ImageAspectFlags::COLOR, read, to_src);
        Ok(target)
    }

    /// If the render target is multisampled, resolves its colour or depth (`aspect`) within
    /// `area`, and a pixel around it for filtering, into the single-sample image, leaves that
    /// as `to` and returns it. The rest of that image is left undefined. Called outside a
    /// render pass.
    fn resolve(
        &self,
        cmd: vk::CommandBuffer,
        aspect: vk::ImageAspectFlags,
        area: vk::Rect2D,
        to: (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2),
    ) -> Option<vk::Image> {
        let [color, depth] = self.efb_resolved.as_ref()?;
        let d = &self.gpu.device;
        let is_depth = aspect == vk::ImageAspectFlags::DEPTH;
        let (source, target, attached) =
            if is_depth { (&self.efb_depth, depth, Self::depth_attachment()) } else { (&self.efb_color, color, Self::efb_attachment()) };
        // Resolving reads (and, storing, writes) the multisampled image at the colour output
        // stage, depth included, and writes the resolved one there.
        let resolving = (
            attached.0,
            attached.1 | vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
            attached.2 | vk::AccessFlags2::COLOR_ATTACHMENT_READ,
        );
        let written = (attached.0, vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT, vk::AccessFlags2::COLOR_ATTACHMENT_WRITE);
        let earlier_reads = (
            vk::ImageLayout::UNDEFINED,
            vk::PipelineStageFlags2::FRAGMENT_SHADER | vk::PipelineStageFlags2::ALL_TRANSFER,
            vk::AccessFlags2::NONE,
        );
        barrier(d, cmd, source.image, aspect, attached, resolving);
        barrier(d, cmd, target.image, aspect, earlier_reads, written);

        let extent = self.efb_extent();
        let (x0, y0) = ((area.offset.x - 1).max(0), (area.offset.y - 1).max(0));
        let x1 = (area.offset.x + area.extent.width as i32 + 1).min(extent.width as i32);
        let y1 = (area.offset.y + area.extent.height as i32 + 1).min(extent.height as i32);
        let render_area = vk::Rect2D {
            offset: vk::Offset2D { x: x0, y: y0 },
            extent: vk::Extent2D { width: (x1 - x0).max(1) as u32, height: (y1 - y0).max(1) as u32 },
        };
        let attachment = vk::RenderingAttachmentInfo::default()
            .image_view(source.view)
            .image_layout(attached.0)
            .resolve_mode(if is_depth { vk::ResolveModeFlags::SAMPLE_ZERO } else { vk::ResolveModeFlags::AVERAGE })
            .resolve_image_view(target.view)
            .resolve_image_layout(attached.0)
            .load_op(vk::AttachmentLoadOp::LOAD)
            .store_op(vk::AttachmentStoreOp::STORE);
        let colors = [attachment];
        let info = vk::RenderingInfo::default().render_area(render_area).layer_count(1);
        let info = if is_depth { info.depth_attachment(&attachment) } else { info.color_attachments(&colors) };
        unsafe {
            d.cmd_begin_rendering(cmd, &info);
            d.cmd_end_rendering(cmd);
        }

        barrier(d, cmd, target.image, aspect, written, to);
        barrier(d, cmd, source.image, aspect, resolving, attached);
        Some(target.image)
    }

    /// Shows the `src` region of `picture` (the render target, or its resolved copy, ready to
    /// be copied from) on the swapchain image `index`.
    fn blit_to_swapchain(&self, cmd: vk::CommandBuffer, sc: &Swapchain, index: u32, picture: vk::Image, src: vk::Rect2D, queries: vk::QueryPool) {
        let d = &self.gpu.device;
        let image = sc.images[index as usize];
        let dst = (vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::TRANSFER_WRITE);
        barrier(
            d,
            cmd,
            image,
            vk::ImageAspectFlags::COLOR,
            (vk::ImageLayout::UNDEFINED, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::NONE),
            dst,
        );
        let range = [vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1)];
        unsafe { d.cmd_clear_color_image(cmd, image, dst.0, &vk::ClearColorValue { float32: [0.0, 0.0, 0.0, 1.0] }, &range) };
        barrier(d, cmd, image, vk::ImageAspectFlags::COLOR, dst, dst);
        if queries != vk::QueryPool::null() {
            // Past the wait for the image: the clear is the first work that needs it.
            Self::timestamp(d, cmd, queries, 2);
        }
        let (x0, y0, x1, y1) = letterbox(sc.extent.width, sc.extent.height, self.settings.aspect);
        let layers = vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1);
        let blit = vk::ImageBlit::default()
            .src_subresource(layers)
            .src_offsets([
                vk::Offset3D { x: src.offset.x, y: src.offset.y, z: 0 },
                vk::Offset3D { x: src.offset.x + src.extent.width as i32, y: src.offset.y + src.extent.height as i32, z: 1 },
            ])
            .dst_subresource(layers)
            .dst_offsets([vk::Offset3D { x: x0, y: y0, z: 0 }, vk::Offset3D { x: x1, y: y1, z: 1 }]);
        unsafe {
            d.cmd_blit_image(
                cmd,
                picture,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                image,
                dst.0,
                &[blit],
                vk::Filter::LINEAR,
            )
        };
    }

    /// The swapchain image's state after the picture is blitted onto it…
    fn swapchain_written() -> (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2) {
        (vk::ImageLayout::TRANSFER_DST_OPTIMAL, vk::PipelineStageFlags2::ALL_TRANSFER, vk::AccessFlags2::TRANSFER_WRITE)
    }

    /// …and after the overlay is drawn over it.
    fn swapchain_drawn() -> (vk::ImageLayout, vk::PipelineStageFlags2, vk::AccessFlags2) {
        (
            vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
            vk::AccessFlags2::COLOR_ATTACHMENT_WRITE | vk::AccessFlags2::COLOR_ATTACHMENT_READ,
        )
    }

    fn timestamp(d: &ash::Device, cmd: vk::CommandBuffer, pool: vk::QueryPool, query: u32) {
        unsafe { d.cmd_write_timestamp2(cmd, vk::PipelineStageFlags2::ALL_COMMANDS, pool, query) };
    }

    /// Takes the graphics card's time on the frame last recorded in slot `f`, now that it has
    /// finished, to the overlay and the frame log: the time from the start of its work to just
    /// before the picture is put on the swapchain image, plus the time from after the wait for
    /// that image to the end.
    fn read_gpu_time(&mut self, f: usize) {
        let at = self.frames[f].timed_at.take();
        let row = self.query_rows[f].take();
        if at.is_none() && row.is_none() {
            return;
        }
        let mut data = [0u64; QUERIES as usize];
        let read = unsafe { self.gpu.device.get_query_pool_results(self.frames[f].queries, 0, &mut data, vk::QueryResultFlags::TYPE_64) };
        if read.is_err() {
            return;
        }
        let bits = self.gpu.timestamp_bits;
        let mask = if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 };
        let span = |a: u64, b: u64| (b & mask).wrapping_sub(a & mask) & mask;
        let ticks = span(data[0], data[1]) + span(data[2], data[3]);
        let ms = ticks as f64 * f64::from(self.gpu.limits.timestamp_period) / 1e6;
        if let Some(at) = at {
            self.overlay.gpu_time(at, ms as f32);
        }
        if let (Some(row), Some(log)) = (row, self.log.as_mut()) {
            log.gpu_time(row, (ms * 1000.0) as u32);
        }
    }

    fn draw(&mut self, cmd: vk::CommandBuffer, f: usize, draw: &Draw, blocks: Blocks, words: (&[u32], &[u32]), bound: &mut Bound) -> Result<()> {
        let s = &draw.state;
        if let Some(log) = self.log.as_mut() {
            log.now.draws += 1;
        }
        let [across, down] = self.efb_scale;
        let [vx, vy, vw, vh] = s.viewport.map(f32::from_bits);
        if !(vw > 0.0) || vh == 0.0 || !vx.is_finite() || !vy.is_finite() || !vh.is_finite() {
            return Ok(());
        }
        let Some(scissor) = scaled_rect(s.scissor, self.efb_scale, self.efb_extent()) else {
            return Ok(());
        };
        // Where the draw's vertices and indices are: this frame's own, or kept ones.
        let (vertex_buffer, index_buffer, first_index, vertex_offset) = if draw.geometry == 0 {
            (self.frames[f].vertices.buffer, self.frames[f].indices.buffer, draw.first_index, 0)
        } else {
            let Some(p) = self.heap.placed.get(&draw.geometry) else {
                return Ok(());
            };
            (self.heap.vertex[p.vertex_arena].buffer, self.heap.index[p.index_arena].buffer, p.first_index + draw.first_index, p.first_vertex as i32)
        };
        let (blend, has_alpha) = blend_kind(s.blend, s.has_alpha);
        let key = PipelineKey {
            blend,
            has_alpha,
            topology: draw.topology,
            depth_from_texture: s.depth_from_texture,
            cutout: s.cutout && self.samples != vk::SampleCountFlags::TYPE_1,
            material: self.material(&blocks, words.0, words.1),
        };
        let rebind = bound.pipeline.map(|(k, _)| k) != Some(key);
        let pipeline = if rebind { self.pipeline(key)? } else { vk::Pipeline::null() };
        // Textures and samplers, when the draw's differ from the last one's.
        let mut views = [self.white.view; 8];
        let mut samplers = [vk::Sampler::null(); 8];
        // The same textures read another way (as offsets now, as pictures before) take other
        // samplers while the settings force a filter.
        let data = if self.settings.texture_filter == TextureFilter::Game { 0 } else { data_units(draw, &blocks, words.0) };
        let new_textures = bound.textures != Some(draw.textures) || bound.data != data;
        if new_textures {
            for (i, t) in draw.textures.iter().enumerate() {
                let before_copy = self.copied_this_frame.contains(&t.id) && !self.copied_in_pass.contains(&t.id);
                if let Some(image) = if before_copy { self.spares.get(&t.id) } else { self.textures.get(&t.id) } {
                    views[i] = image.view;
                }
                let painted = self.painted_mips.get(&t.id);
                samplers[i] = self.sampler(
                    t.sampler,
                    painted.is_some_and(|p| p.color),
                    match (self.hd_shown.get(&t.id).copied(), painted) {
                        (None, _) => HdShown::No,
                        (Some(shift), None) => HdShown::Plain(shift),
                        (Some(shift), Some(_)) => HdShown::Painted(shift),
                    },
                    data & (1 << i) == 0 && !self.copies.contains(&t.id),
                )?;
            }
            bound.native_lod = draw.textures.iter().enumerate().fold(0, |bits, (i, t)| match self.painted_mips.get(&t.id) {
                Some(p) if p.color => bits | 1 << i,
                Some(_) => bits | 1 << (8 + i),
                None => bits,
            });
        }
        let d = &self.gpu.device;
        unsafe {
            if rebind {
                d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipeline);
                bound.pipeline = Some((key, pipeline));
            }
            let triangles = draw.topology == Topology::Triangles;
            if bound.state != Some((*s, triangles)) {
                d.cmd_set_viewport(
                    cmd,
                    0,
                    &[vk::Viewport { x: vx * across, y: vy * down, width: vw * across, height: vh * down, min_depth: 0.0, max_depth: 1.0 }],
                );
                d.cmd_set_scissor(cmd, 0, &[scissor]);
                // The hardware culls triangles only: a line or a point has no facing, and is
                // drawn even when both faces are culled.
                d.cmd_set_cull_mode(
                    cmd,
                    match s.cull {
                        _ if !triangles => vk::CullModeFlags::NONE,
                        0 => vk::CullModeFlags::NONE,
                        1 => vk::CullModeFlags::BACK,
                        2 => vk::CullModeFlags::FRONT,
                        _ => vk::CullModeFlags::FRONT_AND_BACK,
                    },
                );
                let test = s.depth & 1 != 0;
                d.cmd_set_depth_test_enable(cmd, test);
                d.cmd_set_depth_write_enable(cmd, test && s.depth >> 4 & 1 != 0);
                d.cmd_set_depth_compare_op(cmd, vk::CompareOp::from_raw((s.depth >> 1 & 7) as i32));
                bound.state = Some((*s, triangles));
            }
            let lines = draw.topology == Topology::Lines;
            if bound.buffers != (vertex_buffer, index_buffer, lines) {
                let buffers = [vertex_buffer, vertex_buffer];
                d.cmd_bind_vertex_buffers(cmd, 0, &buffers[..1 + usize::from(lines)], &[0, VERTEX_SIZE as u64][..1 + usize::from(lines)]);
                d.cmd_bind_index_buffer(cmd, index_buffer, 0, vk::IndexType::UINT32);
                bound.buffers = (vertex_buffer, index_buffer, lines);
            }
        }

        if new_textures {
            let buffer_info = [vk::DescriptorBufferInfo { buffer: self.frames[f].consts.buffer, offset: 0, range: vk::WHOLE_SIZE }];
            let image_infos: [[vk::DescriptorImageInfo; 1]; 8] = std::array::from_fn(|i| {
                [vk::DescriptorImageInfo { sampler: vk::Sampler::null(), image_view: views[i], image_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL }]
            });
            let sampler_infos: [[vk::DescriptorImageInfo; 1]; 8] = std::array::from_fn(|i| {
                [vk::DescriptorImageInfo { sampler: samplers[i], image_view: vk::ImageView::null(), image_layout: vk::ImageLayout::UNDEFINED }]
            });
            let mut writes = [vk::WriteDescriptorSet::default(); 17];
            writes[0] = vk::WriteDescriptorSet::default().dst_binding(0).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&buffer_info);
            for i in 0..8 {
                writes[1 + 2 * i] = vk::WriteDescriptorSet::default()
                    .dst_binding(1 + i as u32)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&image_infos[i]);
                writes[2 + 2 * i] = vk::WriteDescriptorSet::default()
                    .dst_binding(9 + i as u32)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&sampler_infos[i]);
            }
            unsafe { self.gpu.push_fn.cmd_push_descriptor_set(cmd, vk::PipelineBindPoint::GRAPHICS, self.layout, 0, &writes) };
            bound.textures = Some(draw.textures);
            bound.data = data;
        }

        // A console pixel is 1/640 of a 16:9 picture's width, also where the picture is wider; in
        // a narrower one the game's 16:9 view is squeezed, and the console's pixels with it.
        let native_x = across * (16.0 / 9.0) / (self.settings.aspect as f32).max(16.0 / 9.0);
        let blocks = Blocks {
            x_scale: across.to_bits(),
            native_lod: bound.native_lod | u32::from(draw.six_bits) << 16 | blended_by_alpha(&draw.state, draw.six_bits) << 17,
            native_x: native_x.max(1.0).to_bits(),
            native_y: down.max(1.0).to_bits(),
            samples: self.samples.as_raw(),
            pixel_x: (native_x / across).to_bits(),
            ..blocks
        };
        let d = &self.gpu.device;
        unsafe {
            if bound.blocks != Some(blocks) {
                let words: &[u8] = std::slice::from_raw_parts((&blocks as *const Blocks).cast(), std::mem::size_of::<Blocks>());
                d.cmd_push_constants(cmd, self.layout, vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT, 0, words);
                bound.blocks = Some(blocks);
            }
            d.cmd_draw_indexed(cmd, draw.index_count, 1, first_index, vertex_offset, 0);
        }
        Ok(())
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        let d = self.gpu.device.clone();
        if let Some(mut compiler) = self.compiler.take() {
            compiler.stop();
            while let Ok(done) = compiler.done.try_recv() {
                self.finish(done);
            }
        }
        if !self.compiler_caches.is_empty()
            && let Err(e) = unsafe { d.merge_pipeline_caches(self.cache, &self.compiler_caches) }
        {
            eprintln!("[render] could not put the pipeline caches together: {e}");
        }
        save_pipeline_cache(&d, self.cache, self.cache_path.as_deref());
        unsafe {
            let _ = d.device_wait_idle();
        }
        for f in 0..FRAMES_IN_FLIGHT {
            self.read_gpu_time(f);
        }
        if let Some(log) = &self.log {
            match log.write() {
                Ok(()) => eprintln!("[render] frame log written to {}", self.settings.frame_log.as_ref().map(|p| p.display().to_string()).unwrap_or_default()),
                Err(e) => eprintln!("[render] could not write the frame log: {e}"),
            }
        }
        unsafe {
            for (_, p) in self.pipelines.drain() {
                d.destroy_pipeline(p, None);
            }
            for (_, s) in self.samplers.drain() {
                d.destroy_sampler(s, None);
            }
        }
        self.copy.destroy(&d);
        self.overlay.destroy(&self.gpu, &mut self.alloc);
        let textures: Vec<Image> = self.textures.drain().chain(self.spares.drain()).map(|(_, i)| i).collect();
        for image in textures {
            self.gpu.destroy_image(&mut self.alloc, &image);
        }
        for arena in self.heap.vertex.iter().chain(&self.heap.index) {
            self.gpu.destroy_arena(arena);
        }
        for pf in &mut self.frames {
            for image in std::mem::take(&mut pf.garbage) {
                self.gpu.destroy_image(&mut self.alloc, &image);
            }
            for b in [&mut pf.vertices, &mut pf.indices, &mut pf.consts, &mut pf.staging] {
                self.gpu.destroy_host_buffer(b);
            }
            unsafe {
                d.destroy_fence(pf.fence, None);
                d.destroy_semaphore(pf.acquired, None);
                d.destroy_query_pool(pf.queries, None);
            }
        }
        self.destroy_efb();
        self.gpu.destroy_image(&mut self.alloc, &self.white);
        for target in self.eyes.iter_mut().filter_map(Option::take) {
            for image in target.images() {
                self.gpu.destroy_image(&mut self.alloc, image);
            }
        }
        for image in [self.screen.take(), self.menu_screen.take(), self.filtered.take()].into_iter().flatten() {
            self.gpu.destroy_image(&mut self.alloc, &image);
        }
        self.gpu.destroy_host_buffer(&mut self.readback);
        self.ahead.close();
        self.gpu.destroy_host_buffer(&mut self.copy_back);
        for (_, image) in self.read_targets.drain() {
            self.gpu.destroy_image(&mut self.alloc, &image);
        }
        if let Some(sc) = self.swapchain.take() {
            self.gpu.destroy_swapchain(&sc);
        }
        unsafe {
            for &cache in self.compiler_caches.iter().chain([&self.cache]) {
                d.destroy_pipeline_cache(cache, None);
            }
            d.destroy_shader_module(self.shader, None);
            d.destroy_pipeline_layout(self.layout, None);
            d.destroy_descriptor_set_layout(self.set_layout, None);
            d.destroy_command_pool(self.pool, None);
        }
        self.alloc.destroy(&d);
    }
}

/// Writes a picture as a PNG; `bgra` says its pixels are stored blue first.
fn write_png(path: &std::path::Path, width: u32, height: u32, rgba: &[u8], bgra: bool) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(std::io::Error::other)?;
    // The display ignores framebuffer alpha.
    let opaque: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| if bgra { [p[2], p[1], p[0], 255] } else { [p[0], p[1], p[2], 255] }).collect();
    writer.write_image_data(&opaque).map_err(std::io::Error::other)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_blended_by_their_own_alpha_are_told_by_how_they_meet_what_is_there() {
        let of = |blend: u32, six_bits: bool| blended_by_alpha(&RenderState { blend, ..Default::default() }, six_bits);
        // A glow added by its alpha, and glass mixed in by it.
        assert_eq!((of(0x42D, false), of(0x4AD, false)), (1, 2));
        // Nothing blended, subtracted, by another factor, or cut to six bits already.
        assert_eq!((of(0x42C, false), of(0xC2D, false), of(0x12D, false), of(0x42D, true)), (0, 0, 0, 0));
    }

    #[test]
    fn a_painted_copy_keeps_the_games_levels_and_a_plain_one_adds_two() {
        // Blending between levels (bits 5-7 of mode 0 = 6), up to level 5 (max LOD 5 * 16).
        let word = sampler::pack(6 << 5, 5 * 16 << 8);
        assert_eq!(levels_of_detail(word, true, true, false, HdShown::No), (0.0, 5.0, 0.0, true));
        assert_eq!(levels_of_detail(word, true, true, false, HdShown::Plain(16)), (0.0, 7.0, 0.0, true));
        // A copy of another size adds as many levels as it is larger: twice, eight times, three
        // times the size; one no larger adds none, and a smaller one takes some away.
        assert_eq!(levels_of_detail(word, true, true, false, HdShown::Plain(8)), (0.0, 6.0, 0.0, true));
        assert_eq!(levels_of_detail(word, true, true, false, HdShown::Plain(24)), (0.0, 8.0, 0.0, true));
        assert_eq!(levels_of_detail(word, true, true, false, HdShown::Plain(13)), (0.0, 6.625, 0.0, true));
        assert_eq!(levels_of_detail(word, true, true, false, HdShown::Plain(0)), (0.0, 5.0, 0.0, true));
        assert_eq!(levels_of_detail(word, true, true, false, HdShown::Plain(-8)), (0.0, 4.0, 0.0, true));
        // A least level above the largest moves with the copy too, and never below the top.
        let from_one = sampler::pack(6 << 5, 16 | 5 * 16 << 8);
        assert_eq!(levels_of_detail(from_one, true, true, false, HdShown::Plain(8)), (2.0, 6.0, 0.0, true));
        assert_eq!(levels_of_detail(from_one, true, true, false, HdShown::Plain(-24)), (0.0, 2.0, 0.0, true));
        // Painted colour: the same levels, each asked for two further up than a texture of
        // four times the size would give.
        assert_eq!(levels_of_detail(word, true, true, true, HdShown::Painted(16)), (0.0, 5.0, -2.0, true));
        // Painted alpha only: the same levels, nothing shifted.
        assert_eq!(levels_of_detail(word, true, true, false, HdShown::Painted(16)), (0.0, 5.0, 0.0, true));
        // One level only: its plain HD copy blends from its two new levels down to that one.
        let one = sampler::pack(4 << 5, 0);
        assert_eq!(levels_of_detail(one, false, true, false, HdShown::No), (0.0, 0.0, 0.0, false));
        assert_eq!(levels_of_detail(one, false, true, false, HdShown::Plain(16)), (0.0, 2.0, 0.0, true));
        assert_eq!(levels_of_detail(one, false, true, false, HdShown::Plain(8)), (0.0, 1.0, 0.0, true));
        assert_eq!(levels_of_detail(one, false, true, false, HdShown::Plain(-8)), (0.0, 0.0, 0.0, true));
    }

    #[test]
    fn the_units_a_draw_reads_as_data_are_its_indirect_maps_or_all_for_a_depth_texture() {
        use sb4_gx::frame::{Blocks, RenderState, TextureBinding, Topology};
        let mut consts = vec![0u32; 300];
        let at = 40usize;
        let mut draw = Draw {
            source: 0,
            topology: Topology::Triangles,
            first_index: 0,
            index_count: 3,
            blocks: Blocks { bp: at as u32, ..Default::default() },
            state: RenderState::default(),
            textures: [TextureBinding::default(); 8],
            geometry: 0,
            six_bits: false,
        };
        // No indirect stages: every unit shows a picture.
        assert_eq!(data_units(&draw, &draw.blocks, &consts), 0);
        // Two indirect stages, reading units 3 and 5; a third order field is not in use.
        consts[at] = 2 << 16;
        consts[at + 0x27] = 3 | 5 << 6 | 7 << 12;
        assert_eq!(data_units(&draw, &draw.blocks, &consts), 1 << 3 | 1 << 5);
        // Depth from a texture: the last texel sampled is a depth, whichever unit it is.
        draw.state.depth_from_texture = true;
        assert_eq!(data_units(&draw, &draw.blocks, &consts), 0xFF);
        // Registers that cannot be read: nothing is taken for data.
        draw.state.depth_from_texture = false;
        draw.blocks.bp = 100;
        assert_eq!(data_units(&draw, &draw.blocks, &consts), 0);
    }

    #[test]
    fn only_what_matters_to_a_pipeline_is_in_its_key() {
        // Neither blending nor a logic operation: the factors, the dithering bit and the operation do not matter.
        assert_eq!(blend_kind(0x311C, true), (0x018, false));
        assert_eq!(blend_kind(0x3118, false), (0x018, false));
        assert_eq!(blend_kind(0x501A, false), (0x5000 | 0x1A, false));
        // Blending: the factors do, the operation does not; the framebuffer's alpha only if a factor is made of it.
        assert_eq!(blend_kind(0x34BD, true), (0x4B9, false));
        assert_eq!(blend_kind(0x5611, true), (0x611, true));
        assert_eq!(blend_kind(0x5611, false), (0x611, false));
        // A constant alpha does, where alpha is written and something is blended.
        assert_eq!(blend_kind(CONSTANT_ALPHA | 0x34BD, true), (CONSTANT_ALPHA | 0x4B9, false));
        assert_eq!(blend_kind(CONSTANT_ALPHA | 0x34AD, true), (0x4A9, false));
        assert_eq!(blend_kind(CONSTANT_ALPHA | 0x311C, true), (0x018, false));
        // Subtracting has no factors.
        assert_eq!(blend_kind(0x392D, true), (0x809, false));
        for (n, &(blend, has_alpha, topology, ztex, cutout)) in KINDS.iter().enumerate() {
            assert_eq!(blend_kind(blend, has_alpha), (blend, has_alpha));
            assert!(KINDS[..n].iter().all(|&k| k != (blend, has_alpha, topology, ztex, cutout)), "twice: {blend:#x}");
        }
    }
}
