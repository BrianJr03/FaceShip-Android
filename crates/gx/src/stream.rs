//! The graphics command stream.
//!
//! The game writes commands into a write-gather pipe: register loads for the three register
//! families (CP: vertex formats and arrays, XF: transform and lighting, BP: everything else),
//! display-list calls, and primitives with inline vertex data. This module splits that byte
//! stream into commands, keeps the register state, and, when a renderer is attached, turns
//! draws, clears and display copies into [`Frame`]s.
//!
//! The rest of the machine also needs the "draw done" and "token" markers the game waits on;
//! those are reported whether or not anything is rendered.

use crate::frame::{Blocks, Clear, Command, Draw, Frame, Rect, RenderState, TextureBinding, TextureCopy, extra, sampler};
use crate::texture::{self, TextureCache, TextureKey};
use crate::vertex::{Loader, VERTEX_SIZE, primitive_indices};
use sb4_runtime::Mem;

/// Something in the stream the rest of the machine reacts to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    /// The frame's commands are all issued: raises the "finish" interrupt.
    DrawDone,
    /// A token for the game to read back; `interrupt` asks for the "token" interrupt.
    Token { value: u16, interrupt: bool },
}

mod op {
    pub const NOP: u8 = 0x00;
    pub const LOAD_CP: u8 = 0x08;
    pub const LOAD_XF: u8 = 0x10;
    pub const LOAD_INDEXED_A: u8 = 0x20;
    pub const LOAD_INDEXED_B: u8 = 0x28;
    pub const LOAD_INDEXED_C: u8 = 0x30;
    pub const LOAD_INDEXED_D: u8 = 0x38;
    pub const CALL_LIST: u8 = 0x40;
    pub const INVALIDATE_CACHE: u8 = 0x48;
    pub const LOAD_BP: u8 = 0x61;
    pub const DRAW_FIRST: u8 = 0x80;
    pub const DRAW_LAST: u8 = 0xBF;
}

/// Pixel-side register numbers.
pub mod bp {
    pub const GEN_MODE: usize = 0x00;
    pub const SCISSOR_TL: usize = 0x20;
    pub const SCISSOR_BR: usize = 0x21;
    pub const LINE_POINT: usize = 0x22;
    pub const IND_ORDER: usize = 0x27;
    pub const TEV_ORDER: usize = 0x28;
    pub const DEPTH_MODE: usize = 0x40;
    pub const BLEND_MODE: usize = 0x41;
    pub const PE_CONTROL: usize = 0x43;
    pub const DONE: usize = 0x45;
    pub const TOKEN: usize = 0x47;
    pub const TOKEN_INTERRUPT: usize = 0x48;
    pub const COPY_SOURCE: usize = 0x49;
    pub const COPY_SIZE: usize = 0x4A;
    pub const COPY_DEST: usize = 0x4B;
    pub const CLEAR_AR: usize = 0x4F;
    pub const CLEAR_GB: usize = 0x50;
    pub const CLEAR_Z: usize = 0x51;
    pub const COPY_EXECUTE: usize = 0x52;
    pub const SCISSOR_OFFSET: usize = 0x59;
    pub const TLUT_SOURCE: usize = 0x64;
    pub const TLUT_LOAD: usize = 0x65;
    pub const TEV_COLOR: usize = 0xE0;
    pub const ZTEX_BIAS: usize = 0xF4;
    pub const ZTEX_MODE: usize = 0xF5;
    pub const MASK: usize = 0xFE;
}

/// Transform-memory ranges sent to the renderer as blocks, in [`Blocks`] order.
const XF_BLOCKS: [(usize, usize); 5] = [(0x000, 0x100), (0x400, 0x460), (0x500, 0x600), (0x600, 0x680), (0x1000, 0x1058)];
const BLOCK_BP: usize = 5;
const BLOCK_EXTRA: usize = 6;
const ALL_BLOCKS: u8 = 0x7F;

/// Frames are cut here even without a display copy, so a game that never shows anything
/// does not grow one frame without bound.
const MAX_COMMANDS: usize = 100_000;

/// Ids of framebuffer copies have this bit set, apart from the texture cache's.
const COPY_ID: u64 = 1 << 63;

/// Frames a framebuffer copy may go unused before the renderer is told to drop it.
const COPY_KEEP_FRAMES: u64 = 600;

/// A framebuffer copy the game made to a texture.
struct CopiedTexture {
    id: u64,
    /// The texture format the copy is stored in.
    format: u32,
    width: u32,
    height: u32,
    /// Hash of the RAM the copy went to, as it was at the copy. The copy itself is not
    /// written there, so while RAM still holds these bytes, nothing else has been put there.
    hash: u64,
    /// Frame the copy was last made or bound in.
    used: u64,
    /// Frame RAM was last compared in, and whether it still matched.
    checked: (u64, bool),
}

/// Statistics for diagnostics.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub primitives: u64,
    pub vertices: u64,
    pub display_lists: u64,
    pub frames: u64,
    /// Display copies (frames shown).
    pub presents: u64,
}

/// Receives finished frames.
pub type FrameSink = Box<dyn FnMut(Frame) + Send>;

pub struct CommandStream {
    pending: Vec<u8>,
    /// Bytes `pending` must hold before the command at its start can be parsed.
    need: usize,
    pub cp: [u32; 256],
    pub bp: [u32; 256],
    pub xf: Vec<u32>,
    pub stats: Stats,
    desynced: bool,
    /// The last commands run (opcode, length, and for draws the vertex descriptors), printed
    /// when the stream is lost.
    history: [Recent; 48],
    history_next: usize,
    /// The last bytes written to the pipe, for the same report.
    tail: std::collections::VecDeque<u8>,
    bp_mask: u32,
    tev_colors: [[i32; 4]; 4],
    tev_konst: [[i32; 4]; 4],
    /// Texture memory; only palettes are loaded into it.
    tmem: Vec<u8>,

    sink: Option<FrameSink>,
    frame: Frame,
    frame_number: u64,
    textures: TextureCache,
    /// Framebuffer copies to textures, by destination address.
    copies: std::collections::HashMap<u32, CopiedTexture>,
    next_copy: u64,
    /// Copy ids to drop once the frame that may still use them is drawn.
    retired: Vec<u64>,
    dirty: u8,
    blocks: Blocks,
    /// The display list being run (its address), or 0 in the graphics pipe itself.
    list: u32,
    /// Where the command being run came from: see [`Draw::source`].
    source: u32,
    /// Development aid: print the draws and copies of these frames.
    trace: Option<std::ops::RangeInclusive<u64>>,
}

/// A command as remembered for diagnostics.
#[derive(Clone, Copy, Default)]
struct Recent {
    head: [u8; 9],
    len: usize,
    /// Vertex descriptors and the command's vertex format at the time.
    descriptors: [u32; 5],
}

impl Recent {
    fn describe(&self) -> String {
        let h = &self.head;
        match h[0] {
            op::DRAW_FIRST..=op::DRAW_LAST => {
                let [low, high, a, b, c] = self.descriptors;
                format!("draw {:#04x} x{} len {} vcd {low:08x}/{high:08x} vat {a:08x}/{b:08x}/{c:08x}", h[0], be16(&h[1..]), self.len)
            }
            op::LOAD_CP => format!("cp {:02x} = {:08x}", h[1], be32(&h[2..])),
            op::LOAD_BP => format!("bp {:08x}", be32(&h[1..])),
            op::LOAD_XF => format!("xf {:04x} x{}", be16(&h[3..]), be16(&h[1..]) + 1),
            op::CALL_LIST => format!("call list {:08x} size {}", be32(&h[1..]), be32(&h[5..])),
            other => format!("op {other:#04x} len {}", self.len),
        }
    }
}

fn be16(b: &[u8]) -> u32 {
    u16::from_be_bytes([b[0], b[1]]) as u32
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

fn sign11(v: u32) -> i32 {
    ((v << 21) as i32) >> 21
}

impl Default for CommandStream {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandStream {
    pub fn new() -> Self {
        CommandStream {
            pending: Vec::new(),
            need: 0,
            cp: [0; 256],
            bp: [0; 256],
            xf: vec![0; 0x1100],
            stats: Stats::default(),
            desynced: false,
            history: [Recent::default(); 48],
            history_next: 0,
            tail: std::collections::VecDeque::with_capacity(512),
            bp_mask: 0xFF_FFFF,
            tev_colors: [[0; 4]; 4],
            tev_konst: [[0; 4]; 4],
            tmem: vec![0; 0x10_0000],
            sink: None,
            frame: Frame::default(),
            frame_number: 0,
            textures: TextureCache::default(),
            copies: std::collections::HashMap::new(),
            next_copy: 0,
            retired: Vec::new(),
            dirty: ALL_BLOCKS,
            blocks: Blocks::default(),
            list: 0,
            source: 0,
            trace: None,
        }
    }

    /// Prints every draw and framebuffer copy of `frames` (counting from 1) to stderr.
    pub fn set_trace(&mut self, frames: std::ops::RangeInclusive<u64>) {
        self.trace = Some(frames);
    }

    fn tracing(&self) -> bool {
        self.tracing_frame(self.frame_number + 1)
    }

    fn tracing_frame(&self, frame: u64) -> bool {
        self.trace.as_ref().is_some_and(|r| r.contains(&frame))
    }

    /// One texture unit's setup, for traces.
    fn describe_map(&self, map: usize) -> String {
        let (bank, unit) = if map < 4 { (0x80, map) } else { (0xA0, map - 4) };
        let image0 = self.bp[bank + 8 + unit];
        let address = (self.bp[bank + 0x14 + unit] & 0xFF_FFFF) << 5;
        format!(
            "map{map} {address:08x} fmt {:x} {}x{}",
            image0 >> 20 & 0xF,
            (image0 & 0x3FF) + 1,
            (image0 >> 10 & 0x3FF) + 1
        )
    }

    /// Where a small draw lands on screen (framebuffer pixels) and the range of its first
    /// texture coordinate, worked out on the CPU from the vertices from `first` on.
    fn describe_placement(&self, first: usize) -> String {
        let f = |reg: usize| f32::from_bits(self.xf[reg]);
        let p = [f(0x1020), f(0x1021), f(0x1022), f(0x1023), f(0x1024), f(0x1025)];
        let ortho = self.xf[0x1026] != 0;
        let offset = self.bp[bp::SCISSOR_OFFSET];
        let (off_x, off_y) = ((offset & 0x3FF) as f32 * 2.0, ((offset >> 10) & 0x3FF) as f32 * 2.0);
        let (wd, ht, xo, yo) = (f(0x101A), f(0x101B), f(0x101D), f(0x101E));
        let (mut lo, mut hi) = ([f32::MAX; 4], [f32::MIN; 4]);
        for bytes in self.frame.vertices[first * VERTEX_SIZE..].chunks_exact(VERTEX_SIZE) {
            let v: crate::vertex::Vertex = unsafe { std::ptr::read_unaligned(bytes.as_ptr().cast()) };
            let row = v.matrix[0] as usize * 4;
            let m = |r: usize, c: usize| self.xf.get(row + r * 4 + c).map_or(0.0, |&w| f32::from_bits(w));
            let [x, y, z] = v.position;
            let e = [0, 1, 2].map(|r| m(r, 0) * x + m(r, 1) * y + m(r, 2) * z + m(r, 3));
            let (cx, cy, cw) = if ortho {
                (p[0] * e[0] + p[1], p[2] * e[1] + p[3], 1.0)
            } else {
                (p[0] * e[0] + p[1] * e[2], p[2] * e[1] + p[3] * e[2], -e[2])
            };
            let (sx, sy) = (xo + wd * cx / cw - off_x, yo + ht * cy / cw - off_y);
            for (i, value) in [sx, sy, v.texcoord[0][0], v.texcoord[0][1]].into_iter().enumerate() {
                lo[i] = lo[i].min(value);
                hi[i] = hi[i].max(value);
            }
        }
        format!(
            "screen ({:.1},{:.1})-({:.1},{:.1}) tc0 ({:.3},{:.3})-({:.3},{:.3})",
            lo[0], lo[1], hi[0], hi[1], lo[2], lo[3], hi[2], hi[3]
        )
    }

    /// Every TEV stage's raw setup: colour and alpha combiners, order, konst selection.
    fn describe_tev(&self) -> String {
        let stages = ((self.bp[bp::GEN_MODE] >> 10) & 0xF) as usize + 1;
        (0..stages)
            .map(|s| {
                let order = self.bp[bp::TEV_ORDER + s / 2] >> (12 * (s & 1)) & 0xFFF;
                let ksel = self.bp[0xF6 + s / 2] >> (10 * (s & 1) + 4) & 0x3FF;
                format!(
                    "s{s} c {:06x} a {:06x} ind {:06x} order {order:03x} ksel {ksel:03x}",
                    self.bp[0xC0 + 2 * s],
                    self.bp[0xC1 + 2 * s],
                    self.bp[0x10 + s]
                )
            })
            .collect::<Vec<_>>()
            .join(" ; ")
            + &if (self.bp[bp::GEN_MODE] >> 16) & 7 != 0 {
                format!(
                    " | ind order {:06x} scale {:06x} {:06x} | mtx {:06x?}",
                    self.bp[bp::IND_ORDER],
                    self.bp[0x25],
                    self.bp[0x26],
                    &self.bp[0x06..0x0F]
                )
            } else {
                String::new()
            }
    }

    fn trace_draw(&self, topology: crate::frame::Topology, index_count: u32, used: u8, first_vertex: usize) {
        if index_count <= 12 {
            eprintln!("[gx-trace]   {} | {} | ras {:?} konst {:?}", self.describe_placement(first_vertex), self.describe_tev(), self.tev_colors, self.tev_konst);
        }
        let gen_mode = self.bp[bp::GEN_MODE];
        let stages = ((gen_mode >> 10) & 0xF) + 1;
        let indirect = (gen_mode >> 16) & 7;
        let maps: Vec<String> = (0..8).filter(|m| used & (1 << m) != 0).map(|m| self.describe_map(m)).collect();
        let ind_cmds: Vec<String> =
            (0..stages as usize).map(|s| self.bp[0x10 + s]).filter(|&c| c != 0).map(|c| format!("{c:06x}")).collect();
        eprintln!(
            "[gx-trace] draw {topology:?} {index_count} idx | tev {stages} ind {indirect} {ind_cmds:?} | {} | blend {:04x} z {:02x} cull {} alpha {:06x} fog {} zmode {:x} ztex {:x}/{:06x} | proj {} vp {:?}",
            maps.join(", "),
            self.bp[bp::BLEND_MODE] & 0xFFFF,
            self.bp[bp::DEPTH_MODE] & 0x1F,
            gen_mode >> 14 & 3,
            self.bp[0xF3],
            self.bp[0xF1] >> 21 & 7,
            self.bp[bp::PE_CONTROL],
            self.bp[bp::ZTEX_MODE],
            self.bp[bp::ZTEX_BIAS],
            {
                let p = |i: u32| f32::from_bits(self.xf[0x1020 + i as usize]);
                if self.xf[0x1026] == 0 {
                    format!("persp {:.4} {:.4}", p(0), p(1))
                } else {
                    // Left and right edges, top and bottom: where clip x and y reach -1 and 1.
                    let (l, r) = ((-1.0 - p(1)) / p(0), (1.0 - p(1)) / p(0));
                    let (t, b) = ((1.0 - p(3)) / p(2), (-1.0 - p(3)) / p(2));
                    format!("ortho x {l:.1}..{r:.1} y {t:.1}..{b:.1}")
                }
            },
            [0x101A, 0x101B, 0x101D, 0x101E].map(|r| f32::from_bits(self.xf[r]) as i32),
        );
    }

    /// Attaches a renderer. Without one, draws are only counted.
    pub fn set_sink(&mut self, sink: FrameSink) {
        self.sink = Some(sink);
    }

    /// Shows the HD texture pack's copies, for the textures whose keys are given, or none.
    pub fn set_hd_pack(&mut self, keys: Option<std::sync::Arc<std::collections::HashSet<u64>>>) {
        self.textures.set_hd_pack(keys);
    }

    /// Size in bytes of one vertex for vertex format `vat`, from the current descriptors.
    pub fn vertex_size(&self, vat: usize) -> u32 {
        Loader::new(&self.cp, vat).size as u32
    }

    /// Appends bytes written to the pipe and processes every complete command.
    pub fn write(&mut self, bytes: &[u8], mem: Mem, markers: &mut Vec<Marker>) {
        if self.desynced {
            return;
        }
        for &b in bytes {
            if self.tail.len() == 512 {
                self.tail.pop_front();
            }
            self.tail.push_back(b);
        }
        self.pending.extend_from_slice(bytes);
        if self.pending.len() < self.need {
            return;
        }
        let mut data = std::mem::take(&mut self.pending);
        let (used, need) = self.run(&data, mem, markers, true);
        if !self.desynced {
            data.drain(..used);
            self.pending = data;
            self.need = need;
        }
    }

    /// Length of the command at the start of `rest`, or of its header if the header is not all
    /// there yet. `None` for a byte that is not a command.
    fn command_len(&self, rest: &[u8]) -> Option<usize> {
        Some(match rest[0] {
            op::NOP | op::INVALIDATE_CACHE => 1,
            op::LOAD_CP => 6,
            op::LOAD_XF => {
                if rest.len() < 5 {
                    5
                } else {
                    5 + 4 * (be16(&rest[1..]) as usize + 1)
                }
            }
            op::LOAD_INDEXED_A | op::LOAD_INDEXED_B | op::LOAD_INDEXED_C | op::LOAD_INDEXED_D => 5,
            op::CALL_LIST => 9,
            op::LOAD_BP => 5,
            op::DRAW_FIRST..=op::DRAW_LAST => {
                if rest.len() < 3 {
                    3
                } else {
                    3 + be16(&rest[1..]) as usize * self.vertex_size((rest[0] & 7) as usize) as usize
                }
            }
            _ => return None,
        })
    }

    /// Processes commands in `data`. Returns how many bytes were consumed and, if a command
    /// is incomplete, how many bytes it needs counted from its start.
    fn run(&mut self, data: &[u8], mem: Mem, markers: &mut Vec<Marker>, top_level: bool) -> (usize, usize) {
        let mut at = 0;
        while at < data.len() {
            let rest = &data[at..];
            let Some(len) = self.command_len(rest) else {
                eprintln!("[gx] unknown command byte {:#04x}; graphics command stream lost", rest[0]);
                eprintln!("[gx]   in {}, at byte {at} of {}", if top_level { "the FIFO" } else { "a display list" }, data.len());
                for i in 0..self.history.len() {
                    let r = self.history[(self.history_next + i) % self.history.len()];
                    if r.len != 0 {
                        eprintln!("[gx]   after {}", r.describe());
                    }
                }
                let from = at.saturating_sub(48);
                eprintln!("[gx]   bytes from {from}: {:02x?}", &data[from..(at + 16).min(data.len())]);
                if top_level {
                    let tail: Vec<String> = self.tail.iter().map(|b| format!("{b:02x}")).collect();
                    eprintln!("[gx]   last pipe bytes: {}", tail.join(""));
                }
                self.desynced = top_level;
                return (data.len(), 0);
            };
            if rest.len() < len {
                return (at, len);
            }
            if rest[0] == op::NOP {
                self.execute(&rest[..len], mem, markers, top_level);
                at += len;
                continue;
            }
            let mut head = [0u8; 9];
            head[..len.min(9)].copy_from_slice(&rest[..len.min(9)]);
            let vat = (rest[0] & 7) as usize;
            self.history[self.history_next] = Recent {
                head,
                len,
                descriptors: [self.cp[0x50], self.cp[0x60], self.cp[0x70 + vat], self.cp[0x80 + vat], self.cp[0x90 + vat]],
            };
            self.history_next = (self.history_next + 1) % self.history.len();
            self.source = if top_level { 0 } else { self.list.wrapping_add(at as u32) };
            self.execute(&rest[..len], mem, markers, top_level);
            at += len;
        }
        (at, 0)
    }

    fn execute(&mut self, cmd: &[u8], mem: Mem, markers: &mut Vec<Marker>, top_level: bool) {
        match cmd[0] {
            op::LOAD_CP => self.cp[cmd[1] as usize] = be32(&cmd[2..]),
            op::LOAD_XF => {
                let count = be16(&cmd[1..]) as usize + 1;
                let base = be16(&cmd[3..]) as usize;
                for i in 0..count {
                    if let Some(slot) = self.xf.get_mut(base + i) {
                        *slot = be32(&cmd[5 + 4 * i..]);
                    }
                }
                self.mark_xf(base, count);
            }
            op::LOAD_INDEXED_A | op::LOAD_INDEXED_B | op::LOAD_INDEXED_C | op::LOAD_INDEXED_D => {
                let array = 12 + ((cmd[0] - op::LOAD_INDEXED_A) >> 3) as usize;
                let word = be32(&cmd[1..]);
                let (index, count, base) = (word >> 16, ((word >> 12) & 0xF) as usize + 1, (word & 0xFFF) as usize);
                let src = (self.cp[0xA0 + array] & 0x3FFF_FFFF).wrapping_add(index * (self.cp[0xB0 + array] & 0xFF));
                if let Some(bytes) = mem.bytes(src, 4 * count as u32) {
                    for i in 0..count {
                        if let Some(slot) = self.xf.get_mut(base + i) {
                            *slot = be32(&bytes[4 * i..]);
                        }
                    }
                    self.mark_xf(base, count);
                }
            }
            op::CALL_LIST => {
                let (addr, size) = (be32(&cmd[1..]), be32(&cmd[5..]));
                if top_level && size > 0 {
                    if let Some(list) = mem.bytes(addr, size) {
                        self.stats.display_lists += 1;
                        self.list = addr;
                        self.run(list, mem, markers, false);
                        self.list = 0;
                    }
                }
            }
            op::LOAD_BP => {
                let word = be32(&cmd[1..]);
                self.load_bp((word >> 24) as usize, word & 0x00FF_FFFF, mem, markers);
            }
            op::DRAW_FIRST..=op::DRAW_LAST => {
                let count = be16(&cmd[1..]) as usize;
                self.stats.primitives += 1;
                self.stats.vertices += count as u64;
                if self.sink.is_some() && count > 0 {
                    self.draw(cmd[0], &cmd[3..], count, mem);
                }
            }
            _ => {}
        }
    }

    fn mark_xf(&mut self, base: usize, count: usize) {
        let end = base + count;
        for (i, &(lo, hi)) in XF_BLOCKS.iter().enumerate() {
            if base < hi && end > lo {
                self.dirty |= 1 << i;
            }
        }
    }

    fn load_bp(&mut self, register: usize, value: u32, mem: Mem, markers: &mut Vec<Marker>) {
        if register == bp::MASK {
            self.bp_mask = value;
            return;
        }
        let value = (self.bp[register] & !self.bp_mask) | (value & self.bp_mask);
        self.bp_mask = 0xFF_FFFF;
        self.bp[register] = value;
        self.dirty |= 1 << BLOCK_BP;
        match register {
            bp::DONE if value & 2 != 0 => {
                self.stats.frames += 1;
                markers.push(Marker::DrawDone);
            }
            bp::TOKEN => markers.push(Marker::Token { value: value as u16, interrupt: false }),
            bp::TOKEN_INTERRUPT => markers.push(Marker::Token { value: value as u16, interrupt: true }),
            bp::COPY_EXECUTE => self.copy(value, mem),
            bp::TLUT_LOAD => {
                let src = (self.bp[bp::TLUT_SOURCE] & 0xFF_FFFF) << 5;
                let dst = ((value & 0x3FF) << 9) as usize;
                let len = ((value >> 10) & 0x7FF) * 32;
                if let Some(bytes) = mem.bytes(src, len) {
                    let end = (dst + bytes.len()).min(self.tmem.len());
                    if dst < end {
                        self.tmem[dst..end].copy_from_slice(&bytes[..end - dst]);
                    }
                }
            }
            0xE0..=0xE7 => {
                let reg = (register - bp::TEV_COLOR) / 2;
                let bank = if value >> 23 & 1 != 0 { &mut self.tev_konst } else { &mut self.tev_colors };
                let (low, high) = (sign11(value & 0x7FF), sign11(value >> 12 & 0x7FF));
                if register % 2 == 0 {
                    bank[reg][0] = low; // R
                    bank[reg][3] = high; // A
                } else {
                    bank[reg][2] = low; // B
                    bank[reg][1] = high; // G
                }
                self.dirty |= 1 << BLOCK_EXTRA;
            }
            _ => {}
        }
    }

    /// Appends changed register blocks to the frame and records where each one starts.
    fn flush_blocks(&mut self) {
        if self.dirty == 0 {
            return;
        }
        let consts = &mut self.frame.consts;
        let offsets = [
            &mut self.blocks.matrices,
            &mut self.blocks.normals,
            &mut self.blocks.post,
            &mut self.blocks.lights,
            &mut self.blocks.xf_regs,
            &mut self.blocks.bp,
            &mut self.blocks.extra,
        ];
        for (i, offset) in offsets.into_iter().enumerate() {
            if self.dirty & (1 << i) == 0 {
                continue;
            }
            *offset = consts.len() as u32;
            match i {
                BLOCK_BP => consts.extend_from_slice(&self.bp),
                BLOCK_EXTRA => {
                    let start = consts.len();
                    consts.resize(start + extra::SIZE, 0);
                    for r in 0..4 {
                        for c in 0..4 {
                            consts[start + extra::COLORS + 4 * r + c] = self.tev_colors[r][c] as u32;
                            consts[start + extra::KONST + 4 * r + c] = self.tev_konst[r][c] as u32;
                        }
                    }
                }
                _ => {
                    let (lo, hi) = XF_BLOCKS[i];
                    consts.extend_from_slice(&self.xf[lo..hi]);
                }
            }
        }
        self.dirty = 0;
    }

    fn render_state(&self) -> RenderState {
        let f = |reg: usize| f32::from_bits(self.xf[reg]);
        let offset = self.bp[bp::SCISSOR_OFFSET];
        let (off_x, off_y) = ((offset & 0x3FF) as f32 * 2.0, ((offset >> 10) & 0x3FF) as f32 * 2.0);
        let (wd, ht, xo, yo) = (f(0x101A), f(0x101B), f(0x101D), f(0x101E));
        let viewport = [xo - wd - off_x, yo + ht - off_y, 2.0 * wd, -2.0 * ht];

        let (tl, br) = (self.bp[bp::SCISSOR_TL], self.bp[bp::SCISSOR_BR]);
        let (top, left) = ((tl & 0x7FF) as i32, (tl >> 12 & 0x7FF) as i32);
        let (bottom, right) = ((br & 0x7FF) as i32, (br >> 12 & 0x7FF) as i32);
        let scissor = Rect {
            x: left - off_x as i32,
            y: top - off_y as i32,
            width: (right - left + 1).max(0),
            height: (bottom - top + 1).max(0),
        };
        RenderState {
            blend: self.bp[bp::BLEND_MODE] & 0xFFFF,
            depth: self.bp[bp::DEPTH_MODE] & 0x1F,
            cull: (self.bp[bp::GEN_MODE] >> 14 & 3) as u8,
            has_alpha: self.bp[bp::PE_CONTROL] & 7 == 1,
            viewport: viewport.map(f32::to_bits),
            scissor,
            line_width: ((self.bp[bp::LINE_POINT] & 0xFF) as f32 / 6.0).to_bits(),
            // A Z texture reaches the depth buffer only when depth is tested after texturing.
            depth_from_texture: self.bp[bp::ZTEX_MODE] >> 2 & 3 != 0
                && self.bp[bp::PE_CONTROL] >> 6 & 1 == 0
                && self.bp[bp::DEPTH_MODE] & 1 != 0,
        }
    }

    /// Texture units the current TEV setup samples.
    fn used_texture_maps(&self) -> u8 {
        let gen_mode = self.bp[bp::GEN_MODE];
        let stages = ((gen_mode >> 10) & 0xF) as usize + 1;
        let mut used = 0u8;
        for s in 0..stages {
            let order = self.bp[bp::TEV_ORDER + s / 2] >> (12 * (s & 1));
            if order >> 6 & 1 != 0 {
                used |= 1 << (order & 7);
            }
        }
        used | self.indirect_texture_maps()
    }

    /// Texture units the current indirect stages read offsets from.
    fn indirect_texture_maps(&self) -> u8 {
        let indirect = ((self.bp[bp::GEN_MODE] >> 16) & 7) as usize;
        (0..indirect.min(4)).fold(0, |used, i| used | 1 << ((self.bp[bp::IND_ORDER] >> (6 * i)) & 7))
    }

    /// The texture in unit `map`; with `hd`, the HD pack's copy where it has one.
    fn bind_texture(&mut self, map: usize, mem: Mem, hd: bool) -> TextureBinding {
        let (bank, unit) = if map < 4 { (0x80, map) } else { (0xA0, map - 4) };
        let mode0 = self.bp[bank + unit];
        let mode1 = self.bp[bank + 4 + unit];
        let image0 = self.bp[bank + 8 + unit];
        let image3 = self.bp[bank + 0x14 + unit];
        let tlut = self.bp[bank + 0x18 + unit];

        let width = (image0 & 0x3FF) + 1;
        let height = (image0 >> 10 & 0x3FF) + 1;
        let fmt = image0 >> 20 & 0xF;
        let address = (image3 & 0xFF_FFFF) << 5;
        let max_levels = 32 - width.max(height).leading_zeros();
        let levels = if (mode0 >> 5) & 3 != 0 { ((mode1 >> 8 & 0xFF) / 16 + 1).min(max_levels) } else { 1 };
        let size: u32 = (0..levels).map(|l| texture::level_size(fmt, (width >> l).max(1), (height >> l).max(1))).sum();
        let Some(data) = mem.bytes(address, size) else {
            return TextureBinding::default();
        };
        let binding = |id| TextureBinding { id, sampler: sampler::pack(mode0, mode1) };
        if let Some(id) = self.copied_texture(address, fmt, width, height, data) {
            return binding(id);
        }

        let (palette, tlut_key) = if texture::is_paletted(fmt) {
            let offset = ((tlut & 0x3FF) << 9) as usize;
            let entries = match fmt {
                texture::format::C4 => 16,
                texture::format::C8 => 256,
                _ => 16384,
            };
            let end = (offset + 2 * entries).min(self.tmem.len());
            (&self.tmem[offset.min(end)..end], offset as u32 | (tlut >> 10 & 3) << 16)
        } else {
            (&[][..], 0)
        };
        let key = TextureKey { address, width, height, format: fmt, levels, tlut: tlut_key };
        let id = self.textures.resolve(key, data, palette, hd, self.frame_number + 1, &mut self.frame.uploads, &mut self.frame.evictions);
        binding(id)
    }

    /// The framebuffer copy at `address`, if the game reads it back in the format it was made
    /// in and nothing else has been written over it since. `data` is the RAM there.
    fn copied_texture(&mut self, address: u32, format: u32, width: u32, height: u32, data: &[u8]) -> Option<u64> {
        let frame = self.frame_number + 1;
        let copy = self.copies.get_mut(&address)?;
        if (copy.format, copy.width, copy.height) != (format, width, height) {
            return None;
        }
        if copy.checked.0 != frame {
            let size = texture::level_size(format, width, height) as usize;
            copy.checked = (frame, data.get(..size).is_some_and(|d| texture::hash_bytes(d, 0) == copy.hash));
        }
        if !copy.checked.1 {
            self.retired.push(copy.id);
            self.copies.remove(&address);
            return None;
        }
        copy.used = frame;
        Some(copy.id)
    }

    fn draw(&mut self, opcode: u8, data: &[u8], count: usize, mem: Mem) {
        let loader = Loader::new(&self.cp, (opcode & 7) as usize);
        let base = (self.frame.vertices.len() / VERTEX_SIZE) as u32;
        loader.decode(data, count, &self.cp, mem, &mut self.frame.vertices);
        let first_index = self.frame.indices.len() as u32;
        let topology = primitive_indices((opcode >> 3) & 7, base, count as u32, &mut self.frame.indices);
        let index_count = self.frame.indices.len() as u32 - first_index;
        if index_count == 0 {
            return;
        }

        self.flush_blocks();
        let state = self.render_state();
        let mut textures = [TextureBinding::default(); 8];
        let used = self.used_texture_maps();
        // HD copies only stand in for colours: indirect offsets and depth values stay exact.
        let exact = if state.depth_from_texture { 0xFF } else { self.indirect_texture_maps() };
        for (map, binding) in textures.iter_mut().enumerate() {
            if used & (1 << map) != 0 {
                *binding = self.bind_texture(map, mem, exact & (1 << map) == 0);
            }
        }
        if self.tracing() {
            self.trace_draw(topology, index_count, used, base as usize);
        }

        // Consecutive draws with the same state become one.
        if let Some(Command::Draw(last)) = self.frame.commands.last_mut() {
            if last.topology == topology
                && last.blocks == self.blocks
                && last.state == state
                && last.textures == textures
                && last.first_index + last.index_count == first_index
            {
                last.index_count += index_count;
                return;
            }
        }
        let source = self.source;
        self.frame.commands.push(Command::Draw(Draw { source, topology, first_index, index_count, blocks: self.blocks, state, textures }));
        if self.frame.commands.len() >= MAX_COMMANDS {
            self.finish_frame();
        }
    }

    /// An embedded-framebuffer copy: to the display (ends the frame) or to a texture, with an
    /// optional clear of the copied region afterwards.
    fn copy(&mut self, execute: u32, mem: Mem) {
        let (src, size) = (self.bp[bp::COPY_SOURCE], self.bp[bp::COPY_SIZE]);
        let rect = Rect {
            x: (src & 0x3FF) as i32,
            y: (src >> 10 & 0x3FF) as i32,
            width: (size & 0x3FF) as i32 + 1,
            height: (size >> 10 & 0x3FF) as i32 + 1,
        };
        let to_display = execute >> 14 & 1 != 0;
        if to_display {
            self.stats.presents += 1;
        }
        if self.tracing() {
            eprintln!(
                "[gx-trace] copy {:?} to {} | exec {execute:06x} fmt {:x} half {} clear {} intensity {} | dest {:08x} stride {} | pixel format {:x}",
                rect,
                if to_display { "display" } else { "texture" },
                (execute >> 4 & 7) | (execute >> 3 & 1) << 3,
                execute >> 9 & 1,
                execute >> 11 & 1,
                execute >> 15 & 1,
                (self.bp[bp::COPY_DEST] & 0xFF_FFFF) << 5,
                self.bp[0x4D] & 0x3FF,
                self.bp[bp::PE_CONTROL] & 7,
            );
        }
        if self.sink.is_none() {
            return;
        }
        if to_display {
            self.frame.commands.push(Command::Present { source: rect });
        } else {
            self.copy_to_texture(rect, execute, mem);
        }
        if execute >> 11 & 1 != 0 {
            let (ar, gb) = (self.bp[bp::CLEAR_AR], self.bp[bp::CLEAR_GB]);
            let blend = self.bp[bp::BLEND_MODE];
            let depth = self.bp[bp::DEPTH_MODE];
            self.frame.commands.push(Command::Clear(Clear {
                rect,
                color: [ar as u8, (gb >> 8) as u8, gb as u8, (ar >> 8) as u8],
                clear_color: blend >> 3 & 1 != 0,
                clear_alpha: blend >> 4 & 1 != 0,
                depth: (depth >> 4 & 1 != 0).then(|| (self.bp[bp::CLEAR_Z] & 0xFF_FFFF) as f32 / 16_777_215.0),
            }));
        }
        if to_display {
            self.finish_frame();
        }
    }

    /// A copy to a texture. The texture the game will read back is made on the GPU, at the
    /// address the copy goes to; RAM is left as it is.
    fn copy_to_texture(&mut self, source: Rect, execute: u32, mem: Mem) {
        let format = (execute >> 4 & 7) | (execute >> 3 & 1) << 3;
        let half = execute >> 9 & 1 != 0;
        let width = (source.width as u32 >> half as u32).max(1);
        let height = (source.height as u32 >> half as u32).max(1);
        let address = (self.bp[bp::COPY_DEST] & 0xFF_FFFF) << 5;
        let texture_format = texture::copy_texture_format(format);
        // On the console the copy overwrites whatever it lands on, so earlier copies there are
        // gone, apart from the same copy again, which redraws the same texture.
        let size = texture_format.map_or(0, |f| texture::level_size(f, width, height));
        let same = |c: &CopiedTexture| Some((c.format, c.width, c.height)) == texture_format.map(|f| (f, width, height));
        let end = address as u64 + size.max(1) as u64;
        let mut reused = None;
        let retired = &mut self.retired;
        self.copies.retain(|&at, c| {
            if at == address && same(c) {
                reused = Some(c.id);
                return true;
            }
            let overlaps = (at as u64) < end && address as u64 <= at as u64 + texture::level_size(c.format, c.width, c.height).max(1) as u64 - 1;
            if overlaps {
                retired.push(c.id);
            }
            !overlaps
        });
        let Some(texture_format) = texture_format else {
            return;
        };
        let Some(ram) = mem.bytes(address, size) else {
            if let Some(id) = reused {
                self.retired.push(id);
                self.copies.remove(&address);
            }
            return;
        };
        let hash = texture::hash_bytes(ram, 0);
        let frame = self.frame_number + 1;
        let id = reused.unwrap_or_else(|| {
            self.next_copy += 1;
            COPY_ID | self.next_copy
        });
        self.copies.insert(
            address,
            CopiedTexture { id, format: texture_format, width, height, hash, used: frame, checked: (frame, true) },
        );
        self.frame.commands.push(Command::CopyToTexture(TextureCopy {
            id,
            source,
            format,
            half,
            intensity: execute >> 15 & 1 != 0,
            depth: self.bp[bp::PE_CONTROL] & 7 == 3,
            alpha: self.bp[bp::PE_CONTROL] & 7 == 1,
            width,
            height,
        }));
    }

    fn finish_frame(&mut self) {
        if self.sink.is_none() {
            return;
        }
        self.frame_number += 1;
        if self.frame_number % 60 == 0 {
            self.textures.sweep(self.frame_number, &mut self.frame.evictions);
            let (now, retired) = (self.frame_number, &mut self.retired);
            self.copies.retain(|_, c| {
                let keep = now.saturating_sub(c.used) < COPY_KEEP_FRAMES;
                if !keep {
                    retired.push(c.id);
                }
                keep
            });
        }
        if self.tracing_frame(self.frame_number) {
            eprintln!("[gx-trace] end of frame {}", self.frame_number);
        }
        let Some(sink) = self.sink.as_mut() else {
            return;
        };
        let mut frame = std::mem::take(&mut self.frame);
        frame.number = self.frame_number;
        sink(frame);
        // Draws in the frame just sent may still use these.
        self.frame.evictions.append(&mut self.retired);
        self.dirty = ALL_BLOCKS;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn load_cp(register: u8, value: u32) -> Vec<u8> {
        let mut v = vec![op::LOAD_CP, register];
        v.extend(value.to_be_bytes());
        v
    }

    fn load_bp(register: u32, value: u32) -> Vec<u8> {
        let mut v = vec![op::LOAD_BP];
        v.extend((register << 24 | value).to_be_bytes());
        v
    }

    fn triangle() -> Vec<u8> {
        let mut stream = load_cp(0x50, 1 << 9);
        stream.extend(load_cp(0x70, 1 | 4 << 1));
        stream.extend([0x90, 0x00, 0x03]);
        stream.extend([0u8; 36]);
        stream
    }

    #[test]
    fn vertex_sizes_follow_the_descriptors() {
        let mut gx = CommandStream::new();
        gx.cp[0x50] = 1 << 9;
        gx.cp[0x70] = 1 | 4 << 1;
        assert_eq!(gx.vertex_size(0), 12);
        gx.cp[0x50] = 1 | 1 << 9 | 2 << 11 | 1 << 13;
        gx.cp[0x60] = 3;
        gx.cp[0x70] = 1 | 4 << 1 | 5 << 14;
        assert_eq!(gx.vertex_size(0), 1 + 12 + 1 + 4 + 2);
        gx.cp[0x50] = 0;
        gx.cp[0x60] = 1 << 2;
        gx.cp[0x80 + 3] = 1 | 3 << 1;
        assert_eq!(gx.vertex_size(3), 4);
    }

    #[test]
    fn stream_is_split_across_writes_and_markers_are_reported() {
        let mem = Mem::new();
        let mut gx = CommandStream::new();
        let mut markers = Vec::new();
        let mut stream = triangle();
        stream.extend(load_bp(0x47, 0x1234));
        stream.extend(load_bp(0x45, 2));
        for byte in &stream {
            gx.write(&[*byte], mem, &mut markers);
        }
        assert_eq!(markers, vec![Marker::Token { value: 0x1234, interrupt: false }, Marker::DrawDone]);
        assert_eq!((gx.stats.primitives, gx.stats.vertices, gx.stats.frames), (1, 3, 1));
        assert!(gx.pending.is_empty());
    }

    #[test]
    fn display_lists_are_followed() {
        let mem = Mem::new();
        let mut gx = CommandStream::new();
        let mut markers = Vec::new();
        let mut list = load_bp(0x48, 7);
        list.resize(32, 0);
        mem.write_bytes(0x8000_4000, &list);
        let mut call = vec![op::CALL_LIST];
        call.extend(0x8000_4000u32.to_be_bytes());
        call.extend(32u32.to_be_bytes());
        gx.write(&call, mem, &mut markers);
        assert_eq!(markers, vec![Marker::Token { value: 7, interrupt: true }]);
        assert_eq!(gx.stats.display_lists, 1);
    }

    #[test]
    fn draws_know_the_display_list_they_came_from() {
        let mem = Mem::new();
        let mut gx = CommandStream::new();
        let frames = collect(&mut gx);
        let mut markers = Vec::new();
        let tri = triangle();
        let (setup, draw) = tri.split_at(12);
        // A no-op first, so the draw sits one byte into the list.
        let mut list = vec![op::NOP];
        list.extend(draw);
        list.resize(64, op::NOP);
        mem.write_bytes(0x8000_4000, &list);
        let mut s = setup.to_vec();
        s.push(op::CALL_LIST);
        s.extend(0x8000_4000u32.to_be_bytes());
        s.extend(64u32.to_be_bytes());
        s.extend(show());
        s.extend(draw);
        s.extend(show());
        gx.write(&s, mem, &mut markers);
        let frames = frames.lock().unwrap();
        let source = |f: &Frame| f.commands.iter().find_map(|c| if let Command::Draw(d) = c { Some(d.source) } else { None });
        assert_eq!(source(&frames[0]), Some(0x8000_4001));
        assert_eq!(source(&frames[1]), Some(0));
    }

    #[test]
    fn bp_mask_limits_the_next_write() {
        let mem = Mem::new();
        let mut gx = CommandStream::new();
        let mut markers = Vec::new();
        let mut s = load_bp(0x41, 0xABCDEF);
        s.extend(load_bp(0xFE, 0x0000FF));
        s.extend(load_bp(0x41, 0x000012));
        s.extend(load_bp(0x40, 0x000003));
        gx.write(&s, mem, &mut markers);
        assert_eq!(gx.bp[0x41], 0xABCD12);
        assert_eq!(gx.bp[0x40], 3);
    }

    /// A triangle sampling map 0: an `fmt` texture of `w`×`h` at `address`.
    fn textured_triangle(address: u32, fmt: u32, w: u32, h: u32) -> Vec<u8> {
        let mut s = load_bp(0x28, 1 << 6);
        s.extend(load_bp(0x88, (w - 1) | (h - 1) << 10 | fmt << 20));
        s.extend(load_bp(0x94, address >> 5));
        s.extend(triangle());
        s
    }

    fn copy(address: u32, w: u32, h: u32, execute: u32) -> Vec<u8> {
        let mut s = load_bp(0x49, 0);
        s.extend(load_bp(0x4A, (w - 1) | (h - 1) << 10));
        s.extend(load_bp(0x4B, address >> 5));
        s.extend(load_bp(0x52, execute));
        s
    }

    fn show() -> Vec<u8> {
        copy(0x0020_0000, 640, 480, 1 << 14)
    }

    fn collect(gx: &mut CommandStream) -> Arc<Mutex<Vec<Frame>>> {
        let frames = Arc::new(Mutex::new(Vec::new()));
        let sink_frames = frames.clone();
        gx.set_sink(Box::new(move |f| sink_frames.lock().unwrap().push(f)));
        frames
    }

    #[test]
    fn copies_to_textures_stand_in_for_ram_until_it_changes() {
        let mem = Mem::new();
        let mut gx = CommandStream::new();
        let frames = collect(&mut gx);
        let mut markers = Vec::new();
        let address = 0x0010_0000;
        const A8: u32 = 7 << 4;
        const HALF: u32 = 1 << 9;

        // Frame 1: an A8 copy at half size, read back as I8.
        let mut s = copy(address, 128, 64, A8 | HALF);
        s.extend(textured_triangle(address, texture::format::I8, 64, 32));
        s.extend(show());
        gx.write(&s, mem, &mut markers);
        // Frame 2: the same copy and read; the texture stays the same one.
        gx.write(&s, mem, &mut markers);
        // Frame 3: read as I4, a format the copy was not made in.
        let mut s = textured_triangle(address, texture::format::I4, 64, 32);
        s.extend(show());
        gx.write(&s, mem, &mut markers);
        // Frame 4: the CPU has put something else there.
        mem.write_bytes(address, &[1u8; 32]);
        let mut s = textured_triangle(address, texture::format::I8, 64, 32);
        s.extend(show());
        gx.write(&s, mem, &mut markers);

        let frames = frames.lock().unwrap();
        let Command::CopyToTexture(c) = frames[0].commands[0] else { panic!("no copy: {:?}", frames[0].commands) };
        assert_eq!((c.format, c.width, c.height, c.half, c.depth, c.intensity), (7, 64, 32, true, false, false));
        assert_eq!(c.source, Rect { x: 0, y: 0, width: 128, height: 64 });
        let bound = |f: &Frame, i: usize| match &f.commands[i] {
            Command::Draw(d) => d.textures[0].id,
            other => panic!("not a draw: {other:?}"),
        };
        assert_eq!(bound(&frames[0], 1), c.id);
        assert!(frames[0].uploads.is_empty());
        assert!(matches!(frames[1].commands[0], Command::CopyToTexture(again) if again.id == c.id));
        assert_eq!(bound(&frames[1], 1), c.id);
        assert_ne!(bound(&frames[2], 0), c.id);
        assert_eq!(frames[2].uploads.len(), 1);
        assert_ne!(bound(&frames[3], 0), c.id);
        // The copy is dropped once the frame that last used it is drawn.
        assert!(frames[3].evictions.is_empty());
        assert_eq!(gx.frame.evictions, vec![c.id]);
    }

    #[test]
    fn a_copy_over_another_copy_replaces_it() {
        let mem = Mem::new();
        let mut gx = CommandStream::new();
        let frames = collect(&mut gx);
        let mut markers = Vec::new();
        let address = 0x0010_0000;
        const A8: u32 = 7 << 4;
        const RGB565: u32 = 4 << 4;
        const NO_SUCH_FORMAT: u32 = 5 << 4 | 1 << 3; // 0xD

        // An I8 128×64 copy (8 KiB), then an RGB565 copy over its second half, in a framebuffer
        // that keeps alpha.
        let mut s = copy(address, 128, 64, A8);
        s.extend(load_bp(0x43, 1));
        s.extend(copy(address + 4096, 64, 32, RGB565));
        s.extend(textured_triangle(address, texture::format::I8, 128, 64));
        s.extend(textured_triangle(address + 4096, texture::format::RGB565, 64, 32));
        // A copy in a format no texture reads still lands there.
        s.extend(copy(address + 4096, 64, 32, NO_SUCH_FORMAT));
        s.extend(textured_triangle(address + 4096, texture::format::RGB565, 64, 32));
        s.extend(show());
        gx.write(&s, mem, &mut markers);

        let frames = frames.lock().unwrap();
        let commands = &frames[0].commands;
        let (Command::CopyToTexture(first), Command::CopyToTexture(second)) = (&commands[0], &commands[1]) else {
            panic!("no copies: {commands:?}")
        };
        assert_ne!(first.id, second.id);
        assert!(!first.alpha && second.alpha);
        let bound: Vec<u64> = commands[2..]
            .iter()
            .filter_map(|c| match c {
                Command::Draw(d) => Some(d.textures[0].id),
                _ => None,
            })
            .collect();
        assert_eq!(bound.len(), 3);
        assert_ne!(bound[0], first.id);
        assert_eq!(bound[1], second.id);
        assert_ne!(bound[2], second.id);
        assert_eq!(gx.frame.evictions, vec![first.id, second.id]);
    }

    #[test]
    fn z_textures_write_depth_only_when_depth_is_tested_after_texturing() {
        let mut gx = CommandStream::new();
        gx.bp[bp::ZTEX_MODE] = 2 << 2 | 2; // replace, 24-bit
        gx.bp[bp::DEPTH_MODE] = 1 | 7 << 1 | 1 << 4;
        assert!(gx.render_state().depth_from_texture);
        gx.bp[bp::PE_CONTROL] = 1 << 6; // depth tested before texturing
        assert!(!gx.render_state().depth_from_texture);
        gx.bp[bp::PE_CONTROL] = 0;
        gx.bp[bp::DEPTH_MODE] = 0;
        assert!(!gx.render_state().depth_from_texture);
        gx.bp[bp::DEPTH_MODE] = 1;
        gx.bp[bp::ZTEX_MODE] = 2;
        assert!(!gx.render_state().depth_from_texture);
    }

    #[test]
    fn display_copy_sends_a_frame_with_its_draws() {
        let mem = Mem::new();
        let mut gx = CommandStream::new();
        let frames = Arc::new(Mutex::new(Vec::new()));
        let sink_frames = frames.clone();
        gx.set_sink(Box::new(move |f| sink_frames.lock().unwrap().push(f)));
        let mut markers = Vec::new();
        let mut s = triangle();
        s.extend(triangle()); // same state: merged into one draw
        s.extend(load_bp(0x49, 0));
        s.extend(load_bp(0x4A, 639 | 479 << 10));
        s.extend(load_bp(0x41, 1 << 3 | 1 << 4));
        s.extend(load_bp(0x52, 1 << 14 | 1 << 11));
        gx.write(&s, mem, &mut markers);

        let frames = frames.lock().unwrap();
        assert_eq!(frames.len(), 1);
        let f = &frames[0];
        assert_eq!(f.vertices.len(), 6 * VERTEX_SIZE);
        assert!(matches!(&f.commands[0], Command::Draw(d) if d.index_count == 6));
        assert!(matches!(f.commands[1], Command::Present { source: Rect { width: 640, height: 480, .. } }));
        assert!(matches!(f.commands[2], Command::Clear(c) if c.clear_color && c.clear_alpha && c.depth.is_none()));
    }
}
