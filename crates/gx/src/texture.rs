//! Texture formats: the tiled layouts the GPU reads, decoded to RGBA8, and a cache that only
//! decodes a texture again when its bytes change.

use crate::frame::TextureUpload;
use std::collections::HashMap;

pub mod format {
    pub const I4: u32 = 0x0;
    pub const I8: u32 = 0x1;
    pub const IA4: u32 = 0x2;
    pub const IA8: u32 = 0x3;
    pub const RGB565: u32 = 0x4;
    pub const RGB5A3: u32 = 0x5;
    pub const RGBA8: u32 = 0x6;
    pub const C4: u32 = 0x8;
    pub const C8: u32 = 0x9;
    pub const C14X2: u32 = 0xA;
    pub const CMPR: u32 = 0xE;
}

/// The texture format a framebuffer copy in `copy_format` (see [`crate::frame::copy_format`])
/// is stored in, which is the format it is meant to be read back as.
pub fn copy_texture_format(copy_format: u32) -> Option<u32> {
    use crate::frame::copy_format as c;
    Some(match copy_format {
        c::R4 => format::I4,
        c::R8 | c::A8 | c::R8_ONLY | c::G8 | c::B8 => format::I8,
        c::RA4 => format::IA4,
        c::RA8 | c::RG8 | c::GB8 => format::IA8,
        c::RGB565 => format::RGB565,
        c::RGB5A3 => format::RGB5A3,
        c::RGBA8 => format::RGBA8,
        _ => return None,
    })
}

/// Block width, block height and bytes per block for a texture format.
pub fn block(fmt: u32) -> (u32, u32, u32) {
    match fmt {
        format::I4 | format::C4 | format::CMPR => (8, 8, 32),
        format::I8 | format::IA4 | format::C8 => (8, 4, 32),
        format::RGBA8 => (4, 4, 64),
        _ => (4, 4, 32),
    }
}

/// Bytes one mip level of `width`×`height` takes in memory.
pub fn level_size(fmt: u32, width: u32, height: u32) -> u32 {
    let (bw, bh, bytes) = block(fmt);
    width.div_ceil(bw) * height.div_ceil(bh) * bytes
}

pub fn is_paletted(fmt: u32) -> bool {
    matches!(fmt, format::C4 | format::C8 | format::C14X2)
}

fn rgb565(v: u16) -> [u8; 4] {
    let r = (v >> 11) as u8;
    let g = (v >> 5 & 0x3F) as u8;
    let b = (v & 0x1F) as u8;
    [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2, 255]
}

fn rgb5a3(v: u16) -> [u8; 4] {
    if v & 0x8000 != 0 {
        let c = |s: u16| {
            let x = (v >> s & 0x1F) as u8;
            x << 3 | x >> 2
        };
        [c(10), c(5), c(0), 255]
    } else {
        let c = |s: u16| (v >> s & 0xF) as u8 * 0x11;
        let a = (v >> 12 & 7) as u8;
        [c(8), c(4), c(0), a << 5 | a << 2 | a >> 1]
    }
}

fn ia8(v: u16) -> [u8; 4] {
    let (a, i) = ((v >> 8) as u8, v as u8);
    [i, i, i, a]
}

/// Palette entry decoder for a TLUT format (0 IA8, 1 RGB565, 2 RGB5A3).
fn palette_color(tlut_format: u32, v: u16) -> [u8; 4] {
    match tlut_format {
        0 => ia8(v),
        1 => rgb565(v),
        _ => rgb5a3(v),
    }
}

/// Decodes one mip level into `out` (RGBA8, row-major). `palette` holds big-endian entries.
pub fn decode_level(fmt: u32, width: u32, height: u32, src: &[u8], palette: &[u8], tlut_format: u32, out: &mut Vec<u8>) {
    let (w, h) = (width as usize, height as usize);
    let start = out.len();
    out.resize(start + w * h * 4, 0);
    let dst = &mut out[start..];
    let (bw, bh, bytes) = block(fmt);
    let (bw, bh, bytes) = (bw as usize, bh as usize, bytes as usize);
    let blocks_x = w.div_ceil(bw);
    let pal = |index: usize| -> [u8; 4] {
        let i = index * 2;
        if i + 1 < palette.len() {
            palette_color(tlut_format, u16::from_be_bytes([palette[i], palette[i + 1]]))
        } else {
            [0, 0, 0, 0]
        }
    };
    let mut put = |x: usize, y: usize, c: [u8; 4]| {
        if x < w && y < h {
            let i = (y * w + x) * 4;
            dst[i..i + 4].copy_from_slice(&c);
        }
    };

    for (n, blk) in src.chunks_exact(bytes).take(blocks_x * h.div_ceil(bh)).enumerate() {
        let (x0, y0) = ((n % blocks_x) * bw, (n / blocks_x) * bh);
        match fmt {
            format::I4 | format::C4 => {
                for (i, &byte) in blk.iter().enumerate() {
                    let (x, y) = (x0 + (i % 4) * 2, y0 + i / 4);
                    for (k, nib) in [byte >> 4, byte & 0xF].into_iter().enumerate() {
                        let c = if fmt == format::I4 {
                            let v = nib * 0x11;
                            [v, v, v, v]
                        } else {
                            pal(nib as usize)
                        };
                        put(x + k, y, c);
                    }
                }
            }
            format::I8 | format::C8 => {
                for (i, &v) in blk.iter().enumerate() {
                    let c = if fmt == format::I8 { [v, v, v, v] } else { pal(v as usize) };
                    put(x0 + i % 8, y0 + i / 8, c);
                }
            }
            format::IA4 => {
                for (i, &v) in blk.iter().enumerate() {
                    let (a, l) = ((v >> 4) * 0x11, (v & 0xF) * 0x11);
                    put(x0 + i % 8, y0 + i / 8, [l, l, l, a]);
                }
            }
            format::RGBA8 => {
                for i in 0..16 {
                    let (a, r) = (blk[2 * i], blk[2 * i + 1]);
                    let (g, b) = (blk[32 + 2 * i], blk[32 + 2 * i + 1]);
                    put(x0 + i % 4, y0 + i / 4, [r, g, b, a]);
                }
            }
            format::CMPR => {
                for (s, sub) in blk.chunks_exact(8).enumerate() {
                    let c0 = u16::from_be_bytes([sub[0], sub[1]]);
                    let c1 = u16::from_be_bytes([sub[2], sub[3]]);
                    let (a, b) = (rgb565(c0), rgb565(c1));
                    let mix = |p: u32, q: u32, d: u32| -> [u8; 4] {
                        std::array::from_fn(|k| ((a[k] as u32 * p + b[k] as u32 * q) / d) as u8)
                    };
                    let colors = if c0 > c1 {
                        [a, b, mix(2, 1, 3), mix(1, 2, 3)]
                    } else {
                        [a, b, mix(1, 1, 2), [0, 0, 0, 0]]
                    };
                    let (sx, sy) = (x0 + (s % 2) * 4, y0 + (s / 2) * 4);
                    for row in 0..4 {
                        let bits = sub[4 + row];
                        for col in 0..4 {
                            let index = (bits >> (6 - 2 * col)) & 3;
                            put(sx + col, sy + row, colors[index as usize]);
                        }
                    }
                }
            }
            _ => {
                // 4×4 blocks of 16-bit texels.
                for i in 0..16 {
                    let v = u16::from_be_bytes([blk[2 * i], blk[2 * i + 1]]);
                    let c = match fmt {
                        format::IA8 => ia8(v),
                        format::RGB565 => rgb565(v),
                        format::RGB5A3 => rgb5a3(v),
                        format::C14X2 => pal((v & 0x3FFF) as usize),
                        _ => [255, 0, 255, 255],
                    };
                    put(x0 + i % 4, y0 + i / 4, c);
                }
            }
        }
    }
}

/// What identifies a texture apart from its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureKey {
    pub address: u32,
    pub width: u32,
    pub height: u32,
    pub format: u32,
    pub levels: u32,
    /// TMEM palette offset and format, for paletted textures.
    pub tlut: u32,
}

struct Entry {
    hash: u64,
    id: u64,
    /// Frame the contents were last checked in.
    checked: u64,
    /// Frame the texture was last bound in.
    used: u64,
}

/// A fast non-cryptographic hash, good enough to notice that texture bytes changed.
pub fn hash_bytes(data: &[u8], seed: u64) -> u64 {
    const K: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut h = seed ^ (data.len() as u64).wrapping_mul(K);
    let mut chunks = data.chunks_exact(8);
    for c in &mut chunks {
        let v = u64::from_le_bytes(c.try_into().unwrap());
        h = (h.rotate_left(23) ^ v).wrapping_mul(K);
    }
    for &b in chunks.remainder() {
        h = (h.rotate_left(8) ^ b as u64).wrapping_mul(K);
    }
    h ^ (h >> 29)
}

/// Textures already sent to the renderer.
#[derive(Default)]
pub struct TextureCache {
    entries: HashMap<TextureKey, Entry>,
    next_id: u64,
}

/// Frames a texture may go unused before the renderer is told to drop it.
const KEEP_FRAMES: u64 = 600;

impl TextureCache {
    /// The renderer's id for this texture, decoding it into `uploads` if it is new or changed.
    /// `data` holds every mip level; `palette` the TLUT bytes for paletted formats.
    pub fn resolve(
        &mut self,
        key: TextureKey,
        data: &[u8],
        palette: &[u8],
        frame: u64,
        uploads: &mut Vec<TextureUpload>,
        evictions: &mut Vec<u64>,
    ) -> u64 {
        if let Some(e) = self.entries.get_mut(&key) {
            e.used = frame;
            if e.checked == frame {
                return e.id;
            }
            e.checked = frame;
            let hash = hash_bytes(data, hash_bytes(palette, 0));
            if hash == e.hash {
                return e.id;
            }
            evictions.push(e.id);
            self.entries.remove(&key);
        }

        self.next_id += 1;
        let id = self.next_id;
        let hash = hash_bytes(data, hash_bytes(palette, 0));
        let mut rgba = Vec::new();
        let mut offset = 0usize;
        for level in 0..key.levels {
            let (w, h) = ((key.width >> level).max(1), (key.height >> level).max(1));
            let size = level_size(key.format, w, h) as usize;
            let src = data.get(offset..offset + size).unwrap_or(&[]);
            decode_level(key.format, w, h, src, palette, key.tlut >> 16, &mut rgba);
            offset += size;
        }
        uploads.push(TextureUpload { id, width: key.width, height: key.height, levels: key.levels, rgba });
        self.entries.insert(key, Entry { hash, id, checked: frame, used: frame });
        id
    }

    /// Forgets textures not used for a while, listing their ids in `evictions`.
    pub fn sweep(&mut self, frame: u64, evictions: &mut Vec<u64>) {
        self.entries.retain(|_, e| {
            let keep = frame.saturating_sub(e.used) < KEEP_FRAMES;
            if !keep {
                evictions.push(e.id);
            }
            keep
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb5a3_has_two_encodings() {
        assert_eq!(rgb5a3(0xFFFF), [255, 255, 255, 255]);
        assert_eq!(rgb5a3(0x7F00), [255, 0, 0, 255]);
        assert_eq!(rgb5a3(0x0000), [0, 0, 0, 0]);
    }

    #[test]
    fn i8_blocks_are_tiled() {
        // A 16×4 I8 texture is two 8×4 blocks side by side.
        let mut src = vec![0u8; 64];
        src[0] = 10; // block 0, (0,0)
        src[32 + 9] = 20; // block 1, (1,1) → texel (9,1)
        let mut out = Vec::new();
        decode_level(format::I8, 16, 4, &src, &[], 0, &mut out);
        assert_eq!(out[0], 10);
        assert_eq!(out[(16 + 9) * 4], 20);
    }

    #[test]
    fn rgba8_splits_ar_and_gb() {
        let mut src = vec![0u8; 64];
        src[0] = 0x11; // A
        src[1] = 0x22; // R
        src[32] = 0x33; // G
        src[33] = 0x44; // B
        let mut out = Vec::new();
        decode_level(format::RGBA8, 4, 4, &src, &[], 0, &mut out);
        assert_eq!(&out[..4], &[0x22, 0x33, 0x44, 0x11]);
    }

    #[test]
    fn cmpr_uses_the_dxt1_palette() {
        // One 8×8 block; first sub-block all white (index 0), others black.
        let mut src = vec![0u8; 32];
        src[0..2].copy_from_slice(&0xFFFFu16.to_be_bytes());
        let mut out = Vec::new();
        decode_level(format::CMPR, 8, 8, &src, &[], 0, &mut out);
        assert_eq!(&out[..4], &[255, 255, 255, 255]);
        // Texel (4,0) is in sub-block 1: c0 == c1 == 0, index 0 → black, opaque.
        assert_eq!(&out[16..20], &[0, 0, 0, 255]);
    }

    #[test]
    fn paletted_textures_use_the_tlut() {
        let src = vec![0x10u8; 32]; // C4: every texel index 1 or 0
        let mut palette = vec![0u8; 32];
        palette[2..4].copy_from_slice(&0xF800u16.to_be_bytes()); // entry 1: red (RGB565)
        let mut out = Vec::new();
        decode_level(format::C4, 8, 8, &src, &palette, 1, &mut out);
        assert_eq!(&out[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn cache_reuses_unchanged_textures() {
        let mut cache = TextureCache::default();
        let key = TextureKey { address: 0x1000, width: 4, height: 4, format: format::I8, levels: 1, tlut: 0 };
        let (mut up, mut ev) = (Vec::new(), Vec::new());
        let data = vec![1u8; 32];
        let a = cache.resolve(key, &data, &[], 1, &mut up, &mut ev);
        let b = cache.resolve(key, &data, &[], 2, &mut up, &mut ev);
        assert_eq!((a, up.len()), (b, 1));
        let changed = vec![2u8; 32];
        let c = cache.resolve(key, &changed, &[], 3, &mut up, &mut ev);
        assert_ne!(a, c);
        assert_eq!(ev, vec![a]);
    }
}
