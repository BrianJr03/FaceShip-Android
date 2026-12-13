//! What the command stream hands to the renderer: one frame's draws, clears and copies, with the
//! vertex, index and register data they refer to.
//!
//! Register state travels as raw register words (`consts`): the renderer's shaders decode the
//! same bit fields the hardware does, so nothing here needs to know what a TEV stage means.

/// A rectangle in embedded-framebuffer pixels (640×528 at native resolution).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Topology {
    Triangles,
    Lines,
    Points,
}

/// Where each register block of a draw starts in [`Frame::consts`], in words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(C)]
pub struct Blocks {
    /// Position and texture matrices (transform memory 0x000–0x0FF).
    pub matrices: u32,
    /// Normal matrices (0x400–0x45F).
    pub normals: u32,
    /// Post-transform texture matrices (0x500–0x5FF).
    pub post: u32,
    /// Lights (0x600–0x67F).
    pub lights: u32,
    /// Transform registers (0x1000–0x1057).
    pub xf_regs: u32,
    /// The 256 pixel-side registers.
    pub bp: u32,
    /// Values the registers cannot hold on their own: see [`extra`].
    pub extra: u32,
    /// Render-target pixels per framebuffer pixel across (an `f32`'s bits). The command stream
    /// leaves it 0; the renderer fills it in.
    pub x_scale: u32,
}

/// Layout of the "extra" block.
pub mod extra {
    /// TEV colour registers PREV, C0, C1, C2 as four signed 11-bit (r, g, b, a) each.
    pub const COLORS: usize = 0;
    /// TEV konstant colours K0–K3, four (r, g, b, a) each.
    pub const KONST: usize = 16;
    pub const SIZE: usize = 32;
}

/// The fixed-function state a draw needs beyond its shaders' registers. Kept small and
/// hashable so the renderer can look up pipelines by it and merge consecutive draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct RenderState {
    /// Blend mode register (pixel engine 0x41).
    pub blend: u32,
    /// Depth mode register (0x40).
    pub depth: u32,
    /// 0 none, 1 back, 2 front, 3 all.
    pub cull: u8,
    /// The framebuffer keeps an alpha channel (pixel format RGBA6_Z24).
    pub has_alpha: bool,
    /// Viewport x, y, width, height in framebuffer pixels, as f32 bits.
    pub viewport: [u32; 4],
    pub scissor: Rect,
    /// Line width / point size in framebuffer pixels, as f32 bits.
    pub line_width: u32,
    /// Depth comes from a texture (a "Z texture"), so the pixel shader writes it.
    pub depth_from_texture: bool,
}

/// A texture bound to one of the eight texture units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextureBinding {
    /// Texture id from a [`TextureUpload`]; 0 means "nothing bound".
    pub id: u64,
    /// Sampler: wrap modes, filters, LOD bias and range, packed by [`sampler`].
    pub sampler: u32,
}

/// Sampler word layout.
pub mod sampler {
    /// 0 clamp, 1 repeat, 2 mirror.
    pub fn wrap_s(s: u32) -> u32 {
        s & 3
    }
    pub fn wrap_t(s: u32) -> u32 {
        (s >> 2) & 3
    }
    pub fn mag_linear(s: u32) -> bool {
        (s >> 4) & 1 != 0
    }
    /// 0 no mipmaps, 1 nearest mip, 2 linear between mips.
    pub fn mip_mode(s: u32) -> u32 {
        (s >> 5) & 3
    }
    pub fn min_linear(s: u32) -> bool {
        (s >> 7) & 1 != 0
    }
    /// LOD bias in 1/32 steps (signed 8 bits).
    pub fn lod_bias(s: u32) -> f32 {
        ((s >> 8) as u8 as i8) as f32 / 32.0
    }
    /// Highest LOD in 1/16 steps.
    pub fn max_lod(s: u32) -> f32 {
        ((s >> 16) & 0xFF) as f32 / 16.0
    }
    /// Lowest LOD in 1/16 steps.
    pub fn min_lod(s: u32) -> f32 {
        ((s >> 24) & 0xFF) as f32 / 16.0
    }

    pub fn pack(mode0: u32, mode1: u32) -> u32 {
        let wrap = mode0 & 0xF;
        let filters = mode0 & 0xF0;
        let bias = (mode0 >> 9) & 0xFF;
        let min_lod = mode1 & 0xFF;
        let max_lod = (mode1 >> 8) & 0xFF;
        wrap | filters | bias << 8 | max_lod << 16 | min_lod << 24
    }
}

#[derive(Clone, Debug)]
pub struct Draw {
    /// Where the draw command came from: its address in the display list that held it, or 0
    /// when the game wrote it to the graphics pipe directly. A model's draws come from the same
    /// display lists every frame, so this finds a draw again in the next frame.
    pub source: u32,
    pub topology: Topology,
    /// Range in [`Frame::indices`].
    pub first_index: u32,
    pub index_count: u32,
    pub blocks: Blocks,
    pub state: RenderState,
    pub textures: [TextureBinding; 8],
}

#[derive(Clone, Copy, Debug)]
pub struct Clear {
    pub rect: Rect,
    /// RGBA 0–255, when colour (or alpha) is cleared.
    pub color: [u8; 4],
    pub clear_color: bool,
    pub clear_alpha: bool,
    /// Depth 0–1, when depth is cleared.
    pub depth: Option<f32>,
}

/// A framebuffer region copied into a texture. The Wii writes the copy to RAM in a texture
/// format; here it stays on the GPU, as the RGBA texture the game will read back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureCopy {
    /// The texture's id; draws bind it like an uploaded texture.
    pub id: u64,
    pub source: Rect,
    /// The copy format (pixel engine 0x52 bits 3–6, reordered): see [`copy_format`].
    pub format: u32,
    /// Each texel averages a 2×2 block, so the texture is half the source size.
    pub half: bool,
    /// Intensity formats take luma (the Y of YUV) rather than red.
    pub intensity: bool,
    /// The source is the depth buffer.
    pub depth: bool,
    /// The framebuffer keeps alpha (pixel format RGBA6_Z24). Without it, copies read alpha as
    /// opaque, whatever draws left in the alpha channel.
    pub alpha: bool,
    /// Size in texels.
    pub width: u32,
    pub height: u32,
}

/// Framebuffer copy formats.
pub mod copy_format {
    /// Intensity or red, 4 bits (depth: the top 4 bits).
    pub const R4: u32 = 0x0;
    /// Intensity or red, 8 bits (depth: the top 8 bits).
    pub const R8: u32 = 0x1;
    pub const RA4: u32 = 0x2;
    /// Intensity or red, and alpha (depth: the top 16 bits).
    pub const RA8: u32 = 0x3;
    pub const RGB565: u32 = 0x4;
    pub const RGB5A3: u32 = 0x5;
    /// (depth: all 24 bits)
    pub const RGBA8: u32 = 0x6;
    pub const A8: u32 = 0x7;
    pub const R8_ONLY: u32 = 0x8;
    /// (depth: the middle 8 bits)
    pub const G8: u32 = 0x9;
    /// (depth: the low 8 bits)
    pub const B8: u32 = 0xA;
    pub const RG8: u32 = 0xB;
    /// (depth: the low 16 bits)
    pub const GB8: u32 = 0xC;
}

#[derive(Clone, Debug)]
pub enum Command {
    Draw(Draw),
    Clear(Clear),
    /// The framebuffer region is finished and goes to the screen.
    Present { source: Rect },
    CopyToTexture(TextureCopy),
}

/// A texture decoded to RGBA8, all mip levels back to back, each `max(w >> i, 1)` wide.
#[derive(Clone, Debug)]
pub struct TextureUpload {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    pub rgba: Vec<u8>,
    /// The HD texture pack's copy to show in its place once it is loaded: its key in the pack
    /// (see `sb4_hd::texture_key`). `rgba` is shown until then, and if it cannot be loaded.
    pub hd: Option<u64>,
}

/// Everything the renderer needs for one frame, in submission order.
#[derive(Default)]
pub struct Frame {
    /// Vertices in the [`crate::vertex::Vertex`] layout.
    pub vertices: Vec<u8>,
    pub indices: Vec<u32>,
    pub consts: Vec<u32>,
    pub commands: Vec<Command>,
    /// Textures to create before running the commands.
    pub uploads: Vec<TextureUpload>,
    /// Textures no longer referenced by anything.
    pub evictions: Vec<u64>,
    /// Sequence number, counting from 1.
    pub number: u64,
    /// When the console would first show it (the start of the display's next field when the
    /// game finished it), if known.
    pub due: Option<std::time::Instant>,
}

impl Frame {
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty() && self.uploads.is_empty() && self.evictions.is_empty()
    }
}
