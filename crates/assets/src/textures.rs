//! Every GX texture stored in a game file, as the raw bytes the console's GPU reads.
//!
//! Textures are found in J3D models and material tables (the `TEX1` section of `.bdl`, `.bmd`
//! and `.bmt` files), standalone `.bti` files, `.tpl` files (layouts), the glyph sheets of
//! `.brfnt` fonts and the `TEX1` blocks of `JPAC` particle files. Archives (RARC, U8) and Yaz0
//! are opened along the way.

use crate::archive::Archive;
use crate::{be, yaz0};

/// How a texture repeats past its edges: GX_CLAMP, GX_REPEAT or GX_MIRROR.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrap {
    Clamp,
    Repeat,
    Mirror,
}

impl Wrap {
    fn from_gx(v: u32) -> Wrap {
        match v {
            1 => Wrap::Repeat,
            2 => Wrap::Mirror,
            _ => Wrap::Clamp,
        }
    }
}

/// A colour lookup table for the paletted formats.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    /// 0 IA8, 1 RGB565, 2 RGB5A3.
    pub format: u32,
    /// Big-endian 16-bit entries.
    pub entries: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameTexture {
    /// The file it came from, relative to the game folder, then `:` and the path inside each
    /// archive it sits in.
    pub source: String,
    /// The texture's own name where its container has one, else its index in the container.
    pub name: String,
    pub format: u32,
    pub width: u32,
    pub height: u32,
    /// Mip levels stored, at least 1.
    pub levels: u32,
    pub wrap_s: Wrap,
    pub wrap_t: Wrap,
    /// Every stored level, largest first, in the GPU's tiled layout.
    pub data: Vec<u8>,
    pub palette: Option<Palette>,
}

impl GameTexture {
    /// The bytes of the largest level.
    pub fn base_level(&self) -> &[u8] {
        let size = level_size(self.format, self.width, self.height).unwrap_or(0);
        &self.data[..size.min(self.data.len())]
    }
}

/// Block width, block height and bytes per block; `None` for an unknown format.
pub fn block_layout(format: u32) -> Option<(u32, u32, usize)> {
    Some(match format {
        0 | 8 | 14 => (8, 8, 32),
        1 | 2 | 9 => (8, 4, 32),
        3..=5 | 10 => (4, 4, 32),
        6 => (4, 4, 64),
        _ => return None,
    })
}

/// Bytes one mip level of the given size takes.
pub fn level_size(format: u32, width: u32, height: u32) -> Option<usize> {
    let (bw, bh, bytes) = block_layout(format)?;
    (width.div_ceil(bw) as usize).checked_mul(height.div_ceil(bh) as usize)?.checked_mul(bytes)
}

fn is_paletted(format: u32) -> bool {
    matches!(format, 8..=10)
}

/// Largest side accepted, as a guard against corrupt headers.
const MAX_SIDE: u32 = 4096;
/// Archives nest; deeper than this is treated as corrupt.
const MAX_DEPTH: usize = 8;

/// Every texture in a file's bytes. `source` names the file in the results.
pub fn textures_in(source: &str, bytes: Vec<u8>) -> Vec<GameTexture> {
    textures_and_filters_in(source, bytes).into_iter().map(|(texture, _)| texture).collect()
}

/// Every texture in a file's bytes, each with whether the file has it sampled with a mipmap
/// filter. That is not the same as being stored with smaller levels: some models store them
/// and sample the largest alone. Texture packs in Dolphin's format name a texture by it.
pub fn textures_and_filters_in(source: &str, bytes: Vec<u8>) -> Vec<(GameTexture, bool)> {
    let mut out = Vec::new();
    scan(source, bytes, 0, &mut out);
    out
}

/// What the finders fill: each texture and whether it is sampled with a mipmap filter.
type Out = Vec<(GameTexture, bool)>;

/// GX's minification filters from 2 up pick among mip levels.
fn mip_filter(min_filter: u32) -> bool {
    min_filter >= 2
}

fn scan(source: &str, bytes: Vec<u8>, depth: usize, out: &mut Out) {
    if depth > MAX_DEPTH {
        return;
    }
    let Some(data) = yaz0::decode_if_needed(bytes) else { return };
    match data.get(..4) {
        Some(b"RARC") | Some([0x55, 0xAA, 0x38, 0x2D]) => {
            if let Some(archive) = Archive::open(data) {
                for file in &archive.files {
                    let inner = format!("{source}:{}", file.path);
                    scan(&inner, archive.bytes(file).to_vec(), depth + 1, out);
                }
            }
        }
        Some(b"J3D2") => j3d(source, &data, out),
        Some([0x00, 0x20, 0xAF, 0x30]) => tpl(source, &data, out),
        Some(b"RFNT") => brfnt(source, &data, out),
        Some(b"JPAC") => jpac(source, &data, out),
        _ if source.to_ascii_lowercase().ends_with(".bti") => {
            let name = source.rsplit([':', '/']).next().unwrap_or(source).to_string();
            if let Some(t) = bti(source, name, &data, 0) {
                out.push(t);
            }
        }
        _ => {}
    }
}

/// A BTI header (32 bytes) at `at`; its offsets are relative to the header. With the texture,
/// whether the header's minification filter is a mipmap one.
fn bti(source: &str, name: String, d: &[u8], at: usize) -> Option<(GameTexture, bool)> {
    let format = be::u8(d, at)? as u32;
    let width = be::u16(d, at + 2)? as u32;
    let height = be::u16(d, at + 4)? as u32;
    let wrap_s = Wrap::from_gx(be::u8(d, at + 6)? as u32);
    let wrap_t = Wrap::from_gx(be::u8(d, at + 7)? as u32);
    let palette_format = be::u8(d, at + 9)? as u32;
    let palette_count = be::u16(d, at + 0x0A)? as usize;
    let palette_offset = be::u32(d, at + 0x0C)? as usize;
    let levels = (be::u8(d, at + 0x18)? as u32).max(1);
    let data_offset = be::u32(d, at + 0x1C)? as usize;
    let palette = if is_paletted(format) {
        let start = at.checked_add(palette_offset)?;
        Some(Palette { format: palette_format, entries: d.get(start..start.checked_add(palette_count * 2)?)?.to_vec() })
    } else {
        None
    };
    let min_filter = be::u8(d, at + 0x14)? as u32;
    Some((texture(source, name, d, at.checked_add(data_offset)?, format, width, height, levels, wrap_s, wrap_t, palette)?, mip_filter(min_filter)))
}

#[allow(clippy::too_many_arguments)]
fn texture(
    source: &str,
    name: String,
    d: &[u8],
    start: usize,
    format: u32,
    width: u32,
    height: u32,
    levels: u32,
    wrap_s: Wrap,
    wrap_t: Wrap,
    palette: Option<Palette>,
) -> Option<GameTexture> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return None;
    }
    let mut size = 0usize;
    let mut stored = 0;
    // No more levels than the texture's size has (down to 1x1): some headers claim more, and the
    // bytes after them belong to the next texture.
    let chain = 32 - width.max(height).leading_zeros();
    for level in 0..levels.min(chain).min(12) {
        let level_bytes = level_size(format, (width >> level).max(1), (height >> level).max(1))?;
        // Keep the levels that are really there; a few files claim more than they hold.
        if start + size + level_bytes > d.len() {
            break;
        }
        size += level_bytes;
        stored += 1;
    }
    if stored == 0 {
        return None;
    }
    Some(GameTexture {
        source: source.to_string(),
        name,
        format,
        width,
        height,
        levels: stored,
        wrap_s,
        wrap_t,
        data: d[start..start + size].to_vec(),
        palette,
    })
}

/// A J3D name table: count, then (hash, offset) pairs, offsets from the table's start.
fn name_table(d: &[u8], at: usize) -> Vec<String> {
    let Some(count) = be::u16(d, at) else { return Vec::new() };
    (0..count as usize)
        .map_while(|i| {
            let offset = be::u16(d, at + 4 + i * 4 + 2)? as usize;
            be::cstr(d, at + offset, 256)
        })
        .collect()
}

fn j3d(source: &str, d: &[u8], out: &mut Out) {
    let Some(sections) = be::u32(d, 0x0C) else { return };
    let mut at = 0x20usize;
    for _ in 0..sections.min(64) {
        let (Some(magic), Some(size)) = (d.get(at..at + 4), be::u32(d, at + 4)) else { return };
        if magic == b"TEX1" {
            let count = be::u16(d, at + 8).unwrap_or(0) as usize;
            let headers = at + be::u32(d, at + 0x0C).unwrap_or(0) as usize;
            let names = be::u32(d, at + 0x10).map(|o| name_table(d, at + o as usize)).unwrap_or_default();
            for i in 0..count {
                let name = names.get(i).cloned().unwrap_or_else(|| i.to_string());
                if let Some(t) = bti(source, name, d, headers + i * 0x20) {
                    out.push(t);
                }
            }
            return;
        }
        if size < 8 {
            return;
        }
        at += size as usize;
    }
}

fn tpl(source: &str, d: &[u8], out: &mut Out) {
    let file = source.rsplit([':', '/']).next().unwrap_or(source);
    let count = be::u32(d, 4).unwrap_or(0) as usize;
    let table = be::u32(d, 8).unwrap_or(0) as usize;
    for i in 0..count.min(1024) {
        let (Some(header), Some(palette_header)) = (be::u32(d, table + i * 8), be::u32(d, table + i * 8 + 4)) else { return };
        let h = header as usize;
        let (Some(height), Some(width), Some(format), Some(data_offset), Some(wrap_s), Some(wrap_t), Some(min_filter), Some(max_lod)) = (
            be::u16(d, h),
            be::u16(d, h + 2),
            be::u32(d, h + 4),
            be::u32(d, h + 8),
            be::u32(d, h + 0x0C),
            be::u32(d, h + 0x10),
            be::u32(d, h + 0x14),
            be::u8(d, h + 0x22),
        ) else {
            continue;
        };
        // The levels the sampler reaches: only mipmapping filters use more than the first.
        let levels = if min_filter >= 2 { max_lod as u32 + 1 } else { 1 };
        let palette = if is_paletted(format) && palette_header != 0 {
            let p = palette_header as usize;
            let entries = be::u16(d, p).unwrap_or(0) as usize;
            let format = be::u32(d, p + 4).unwrap_or(0);
            let start = be::u32(d, p + 8).unwrap_or(0) as usize;
            d.get(start..start + entries * 2).map(|e| Palette { format, entries: e.to_vec() })
        } else {
            None
        };
        let name = if count == 1 { file.to_string() } else { format!("{file}#{i}") };
        if let Some(t) = texture(source, name, d, data_offset as usize, format, width as u32, height as u32, levels, Wrap::from_gx(wrap_s), Wrap::from_gx(wrap_t), palette) {
            out.push((t, mip_filter(min_filter)));
        }
    }
}

fn brfnt(source: &str, d: &[u8], out: &mut Out) {
    let file = source.rsplit([':', '/']).next().unwrap_or(source);
    let Some(finf) = d.windows(4).position(|w| w == b"FINF") else { return };
    let Some(tglp) = be::u32(d, finf + 8 + 8) else { return };
    let t = tglp as usize;
    let (Some(sheet_size), Some(sheets), Some(format), Some(width), Some(height), Some(start)) = (
        be::u32(d, t + 4),
        be::u16(d, t + 8),
        be::u16(d, t + 10),
        be::u16(d, t + 16),
        be::u16(d, t + 18),
        be::u32(d, t + 20),
    ) else {
        return;
    };
    for i in 0..sheets as usize {
        let at = start as usize + i * sheet_size as usize;
        if let Some(t) = texture(source, format!("{file}#{i}"), d, at, (format & 0x7FFF) as u32, width as u32, height as u32, 1, Wrap::Clamp, Wrap::Clamp, None) {
            out.push((t, false));
        }
    }
}

fn jpac(source: &str, d: &[u8], out: &mut Out) {
    let count = be::u16(d, 0x0A).unwrap_or(0) as usize;
    let mut at = be::u32(d, 0x0C).unwrap_or(0) as usize;
    for i in 0..count {
        if d.get(at..at + 4) != Some(b"TEX1") {
            return;
        }
        let Some(size) = be::u32(d, at + 4) else { return };
        let name = be::cstr(d, at + 0x0C, 0x14).filter(|n| !n.is_empty()).unwrap_or_else(|| i.to_string());
        if let Some(t) = bti(source, name, d, at + 0x20) {
            out.push(t);
        }
        if size < 0x20 {
            return;
        }
        at += size as usize;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::{rarc_build, yaz0_encode};

    fn bti_bytes(format: u8, width: u16, height: u16, levels: u8, data: &[u8]) -> Vec<u8> {
        let mut h = vec![0u8; 0x20];
        h[0] = format;
        h[2..4].copy_from_slice(&width.to_be_bytes());
        h[4..6].copy_from_slice(&height.to_be_bytes());
        h[6] = 1; // repeat
        h[7] = 2; // mirror
        h[0x18] = levels;
        h[0x1C..0x20].copy_from_slice(&0x20u32.to_be_bytes());
        h.extend_from_slice(data);
        h
    }

    #[test]
    fn bti_inside_a_compressed_archive() {
        // 8x8 I8: two 8x4 blocks of 32 bytes; a second 4x4 level of one block.
        let pixels: Vec<u8> = (0..96).map(|i| i as u8).collect();
        let arc = yaz0_encode(&rarc_build("root", &[("timg/Icon.bti", bti_bytes(1, 8, 8, 2, &pixels))]));
        let found = textures_in("LayoutData/Test.arc", arc);
        assert_eq!(found.len(), 1);
        let t = &found[0];
        assert_eq!(t.source, "LayoutData/Test.arc:timg/Icon.bti");
        assert_eq!(t.name, "Icon.bti");
        assert_eq!((t.format, t.width, t.height, t.levels), (1, 8, 8, 2));
        assert_eq!((t.wrap_s, t.wrap_t), (Wrap::Repeat, Wrap::Mirror));
        assert_eq!(t.data, pixels);
        assert_eq!(t.base_level(), &pixels[..64]);
    }

    #[test]
    fn the_mipmap_filter_is_the_headers_not_the_number_of_levels() {
        // Two levels stored; the header's minification filter (byte 0x14) says how it is sampled.
        let pixels: Vec<u8> = (0..96).map(|i| i as u8).collect();
        let with = |filter: u8| {
            let mut file = bti_bytes(1, 8, 8, 2, &pixels);
            file[0x14] = filter;
            textures_and_filters_in("Icon.bti", file)
        };
        // Nearest and linear sample the largest level alone; the four from 2 up pick levels.
        assert_eq!(with(0).iter().map(|(t, mip)| (t.levels, *mip)).collect::<Vec<_>>(), vec![(2, false)]);
        assert!(!with(1)[0].1);
        assert!(with(2)[0].1 && with(5)[0].1);
    }

    #[test]
    fn levels_past_the_end_are_dropped() {
        let pixels = vec![7u8; 64];
        let found = textures_in("Short.bti", bti_bytes(1, 8, 8, 4, &pixels));
        assert_eq!(found[0].levels, 1);
        assert_eq!(found[0].data.len(), 64);
    }

    #[test]
    fn levels_stop_at_one_texel() {
        // An 8x8 texture claiming 11 levels, with plenty of bytes after it: 8x8, 4x4, 2x2, 1x1.
        let pixels = vec![7u8; 4096];
        let found = textures_in("Long.bti", bti_bytes(1, 8, 8, 11, &pixels));
        assert_eq!(found[0].levels, 4);
    }

    #[test]
    fn garbage_finds_nothing() {
        assert!(textures_in("x.bti", vec![1, 2, 3]).is_empty());
        assert!(textures_in("x.arc", b"RARC\0\0\0\0".to_vec()).is_empty());
    }
}
