//! Texture packs made by other people, in the Dolphin emulator's format: a folder (with any
//! folders inside it) of PNG or DDS files named after the textures they stand for (see
//! [`crate::dolphin`]), each of any size, with its smaller levels inside the DDS, in files of
//! their own (`<name>_mip1.png`, `<name>_mip2.png`, ...), or left for the reader to make.
//!
//! What is read here follows Dolphin's `VideoCommon/Assets/TextureAssetUtils.cpp` and
//! `CustomTextureData.cpp`. Where this differs from Dolphin, it takes more: a picture whose
//! smaller levels are not all there is given the rest (Dolphin shows it with the levels it
//! has, so a PNG alone shimmers in the distance there), and a DDS may also be tagged sRGB or
//! hold BGRA through the DX10 header.

use crate::dolphin::{self, TextureName};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// How the texels of a level are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// Four bytes a texel: red, green, blue, alpha.
    Rgba8,
    /// BC1 (DXT1): 8 bytes per 4x4 block.
    Bc1,
    /// BC2 (DXT3): 16 bytes per 4x4 block.
    Bc2,
    /// BC3 (DXT5): 16 bytes per 4x4 block.
    Bc3,
    /// BC7: 16 bytes per 4x4 block.
    Bc7,
}

impl Format {
    /// Bytes one level of the given size takes; partial blocks are whole in the file.
    pub fn level_size(self, width: u32, height: u32) -> usize {
        let blocks = width.div_ceil(4).max(1) as usize * height.div_ceil(4).max(1) as usize;
        match self {
            Format::Rgba8 => width as usize * height as usize * 4,
            Format::Bc1 => blocks * 8,
            Format::Bc2 | Format::Bc3 | Format::Bc7 => blocks * 16,
        }
    }
}

/// A picture with its mip chain; level `i` is `max(width >> i, 1)` by `max(height >> i, 1)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub levels: Vec<Vec<u8>>,
}

impl From<crate::dds::Texture> for Picture {
    /// A copy from the built HD pack, as it is stored.
    fn from(texture: crate::dds::Texture) -> Picture {
        let format = match texture.format {
            crate::dds::Format::Bc7 => Format::Bc7,
            crate::dds::Format::Rgba8 => Format::Rgba8,
        };
        Picture { format, width: texture.width, height: texture.height, levels: texture.levels }
    }
}

/// Largest side accepted, as a guard against corrupt or absurd files.
pub const MAX_SIDE: u32 = 16384;

/// Most texels a picture's largest level may have: 8192 by 8192, a quarter of a gigabyte as
/// RGBA8. A small file can claim far more than it holds.
pub const MAX_TEXELS: u64 = 1 << 26;

/// Whether a picture of this size is read.
fn size_is_read(width: u32, height: u32) -> bool {
    width > 0 && height > 0 && width <= MAX_SIDE && height <= MAX_SIDE && u64::from(width) * u64::from(height) <= MAX_TEXELS
}

/// Folders inside folders followed at most this deep.
const MAX_DEPTH: usize = 16;

impl Picture {
    pub fn level_dims(&self, level: usize) -> (u32, u32) {
        ((self.width >> level).max(1), (self.height >> level).max(1))
    }

    /// One level as RGBA8 texels, decoded if it is compressed.
    pub fn level_rgba(&self, level: usize) -> Option<Vec<u8>> {
        let data = self.levels.get(level)?;
        let (w, h) = self.level_dims(level);
        if data.len() < self.format.level_size(w, h) {
            return None;
        }
        type Decode = fn(&[u8], &mut [u8], usize);
        let (bytes, decode): (usize, Decode) = match self.format {
            Format::Rgba8 => return Some(data.clone()),
            Format::Bc1 => (8, bcdec_rs::bc1),
            Format::Bc2 => (16, bcdec_rs::bc2),
            Format::Bc3 => (16, bcdec_rs::bc3),
            Format::Bc7 => (16, bcdec_rs::bc7),
        };
        let (w, h) = (w as usize, h as usize);
        let mut out = vec![0u8; w * h * 4];
        let mut block = [0u8; 64];
        for (i, packed) in data.chunks_exact(bytes).take(w.div_ceil(4) * h.div_ceil(4)).enumerate() {
            let (bx, by) = (i % w.div_ceil(4) * 4, i / w.div_ceil(4) * 4);
            decode(packed, &mut block, 16);
            for y in 0..4.min(h - by) {
                let n = 4.min(w - bx) * 4;
                let at = ((by + y) * w + bx) * 4;
                out[at..at + n].copy_from_slice(&block[y * 16..y * 16 + n]);
            }
        }
        Some(out)
    }

    /// The picture as RGBA8 texels, every level.
    pub fn into_rgba(self) -> Option<Picture> {
        if self.format == Format::Rgba8 {
            return Some(self);
        }
        let levels = (0..self.levels.len()).map(|l| self.level_rgba(l)).collect::<Option<Vec<_>>>()?;
        Some(Picture { format: Format::Rgba8, levels, ..self })
    }

    /// The picture with every level down to one texel: levels it lacks are made by halving the
    /// smallest it has (colours weighted by how opaque they are), for which a compressed
    /// picture is decoded.
    pub fn with_every_level(mut self) -> Option<Picture> {
        let full = crate::mip_chain_length(self.width, self.height) as usize;
        self.levels.truncate(full);
        if self.levels.len() == full {
            return Some(self);
        }
        let mut picture = self.into_rgba()?;
        while picture.levels.len() < full {
            let last = picture.levels.len() - 1;
            let (w, h) = picture.level_dims(last);
            let (hw, hh) = picture.level_dims(last + 1);
            let next = smaller(&picture.levels[last], w, h, hw, hh);
            picture.levels.push(next);
        }
        Some(picture)
    }
}

/// An RGBA8 picture of `w` by `h` made `to_w` by `to_h` (no larger): each texel the average of
/// the texels it covers, their colours weighted by how opaque they are.
pub fn smaller(rgba: &[u8], w: u32, h: u32, to_w: u32, to_h: u32) -> Vec<u8> {
    let (w, h, to_w, to_h) = (w as usize, h as usize, to_w.max(1) as usize, to_h.max(1) as usize);
    let mut out = Vec::with_capacity(to_w * to_h * 4);
    for y in 0..to_h {
        let (y0, y1) = (y * h / to_h, ((y + 1) * h).div_ceil(to_h).clamp(y * h / to_h + 1, h.max(1)));
        for x in 0..to_w {
            let (x0, x1) = (x * w / to_w, ((x + 1) * w).div_ceil(to_w).clamp(x * w / to_w + 1, w.max(1)));
            let (mut colour, mut plain, mut alpha) = ([0u64; 3], [0u64; 3], 0u64);
            for sy in y0..y1 {
                for texel in rgba[(sy * w + x0) * 4..(sy * w + x1) * 4].chunks_exact(4) {
                    let a = u64::from(texel[3]);
                    for c in 0..3 {
                        colour[c] += u64::from(texel[c]) * a;
                        plain[c] += u64::from(texel[c]);
                    }
                    alpha += a;
                }
            }
            let count = ((y1 - y0) * (x1 - x0)) as u64;
            for c in 0..3 {
                // Where nothing is seen the colours themselves are kept, for surfaces that
                // ignore alpha.
                out.push(if alpha == 0 { (plain[c] + count / 2) / count } else { (colour[c] + alpha / 2) / alpha } as u8);
            }
            out.push(((alpha + count / 2) / count) as u8);
        }
    }
    out
}

/// One file of a pack: a texture's largest level, or all of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackFile {
    pub path: PathBuf,
    /// Named `_arb`: its maker painted its smaller levels to differ from the largest.
    pub arbitrary_mips: bool,
}

/// A pack: the files a folder holds, by the names of the textures they stand for.
#[derive(Debug, Default)]
pub struct Pack {
    folder: PathBuf,
    files: Vec<PackFile>,
    names: HashMap<String, u32>,
    /// Files left out because another file of the pack has the same name.
    pub duplicates: usize,
}

impl Pack {
    /// The pack in `folder` and the folders inside it: every `tex1_*.png` and `tex1_*.dds`.
    /// Where two files have the same name, the first in the order of their paths is the one
    /// used. A folder that cannot be read holds no files.
    pub fn scan(folder: &Path) -> Pack {
        let mut paths = Vec::new();
        walk(folder, 0, &mut paths);
        paths.sort();
        let mut pack = Pack { folder: folder.to_path_buf(), ..Pack::default() };
        for path in paths {
            let Some((name, arbitrary_mips)) = path.file_stem().and_then(|s| s.to_str()).and_then(dolphin::pack_file) else { continue };
            if pack.names.contains_key(&name) {
                pack.duplicates += 1;
                continue;
            }
            pack.names.insert(name, pack.files.len() as u32);
            pack.files.push(PackFile { path, arbitrary_mips });
        }
        pack
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// How many textures the pack has files for.
    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// The pack's file for a texture, by its number in the pack: the one named exactly after
    /// it, else one named for any palette, else one named for any texture with its palette, as
    /// Dolphin looks them up.
    pub fn find(&self, name: &TextureName) -> Option<u32> {
        if self.files.is_empty() {
            return None;
        }
        name.candidates().iter().find_map(|candidate| self.names.get(candidate).copied())
    }

    pub fn file(&self, number: u32) -> Option<&PackFile> {
        self.files.get(number as usize)
    }

    /// Reads a file of the pack, with its smaller levels (see [`read`]).
    pub fn load(&self, number: u32) -> Result<Picture, String> {
        let file = self.file(number).ok_or("no such file in the pack")?;
        read(&file.path)
    }
}

fn is_picture(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("png") || e.eq_ignore_ascii_case("dds"))
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            if depth < MAX_DEPTH {
                walk(&path, depth + 1, out);
            }
        } else if is_picture(&path) {
            out.push(path);
        }
    }
}

/// Reads a pack's file: the picture in it, the levels in the `_mip<n>` files beside it (each
/// half the one before, sides rounded down; a level of another size ends the chain there, as
/// in Dolphin), and the levels that are still missing made by halving.
pub fn read(path: &Path) -> Result<Picture, String> {
    let mut picture = read_file(path)?;
    let stem = path.file_stem().and_then(|s| s.to_str()).ok_or("a file name that is not text")?;
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("png");
    let full = crate::mip_chain_length(picture.width, picture.height) as usize;
    while picture.levels.len() < full {
        let level = picture.levels.len();
        let mip_path = path.with_file_name(format!("{stem}_mip{level}.{extension}"));
        if !mip_path.is_file() {
            break;
        }
        // A level that cannot be used ends the chain; the rest is made from the last good one.
        let Ok(mut mip) = read_file(&mip_path) else { break };
        if mip.format != picture.format || (mip.width, mip.height) != picture.level_dims(level) {
            break;
        }
        picture.levels.push(mip.levels.swap_remove(0));
    }
    picture.with_every_level().ok_or_else(|| "its texels could not be decoded".to_string())
}

/// The picture in one file, with the levels the file itself holds.
fn read_file(path: &Path) -> Result<Picture, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    // By what the file holds, whatever it is called.
    if bytes.starts_with(b"DDS ") { read_dds(&bytes) } else { read_png(&bytes) }
}

/// A PNG of any kind, as one level of RGBA8.
pub fn read_png(bytes: &[u8]) -> Result<Picture, String> {
    let mut decoder = png::Decoder::new(bytes);
    // Palettes, grey levels under eight bits and sixteen-bit samples all come out as eight
    // bits a channel.
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let (width, height) = (reader.info().width, reader.info().height);
    if !size_is_read(width, height) {
        return Err(format!("a picture of {width}x{height}"));
    }
    let mut buffer = vec![0u8; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut buffer).map_err(|e| e.to_string())?;
    let texels = width as usize * height as usize;
    let data = &buffer[..frame.buffer_size()];
    let rgba: Vec<u8> = match frame.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        png::ColorType::GrayscaleAlpha => data.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        png::ColorType::Indexed => return Err("a palette the decoder left as it was".into()),
    };
    if rgba.len() != texels * 4 {
        return Err("a picture cut short".into());
    }
    Ok(Picture { format: Format::Rgba8, width, height, levels: vec![rgba] })
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

/// A DDS file: BC1, BC2, BC3 or BC7 blocks, or plain texels of 24 or 32 bits, with the levels
/// the file holds. Cube maps, volumes and arrays are not textures of the game's.
pub fn read_dds(d: &[u8]) -> Result<Picture, String> {
    let get = |at: usize| u32_at(d, at).ok_or_else(|| "a DDS file cut short".to_string());
    if d.get(..4) != Some(b"DDS ") || get(4)? < 124 {
        return Err("not a DDS file".into());
    }
    let (flags, height, width, mip_count) = (get(8)?, get(12)?, get(16)?, get(28)?);
    let (pf_flags, four_cc, bits) = (get(80)?, d.get(84..88).ok_or("a DDS file cut short")?, get(88)?);
    let masks = [get(92)?, get(96)?, get(100)?, get(104)?];
    let caps2 = get(112)?;
    if !size_is_read(width, height) {
        return Err(format!("a picture of {width}x{height}"));
    }
    // A cube map (0x200) or a volume (0x200000, and the header's depth flag).
    if caps2 & 0x20_0200 != 0 || flags & 0x80_0000 != 0 {
        return Err("a cube map or volume".into());
    }
    let mut at = 128;
    // How plain texels are laid out: bytes a texel, and where each of red, green, blue and
    // alpha is in it (`None`: not there, fully opaque).
    let mut plain: Option<(usize, [Option<usize>; 4])> = None;
    let format = if pf_flags & 0x4 != 0 {
        match four_cc {
            b"DXT1" => Format::Bc1,
            b"DXT3" => Format::Bc2,
            b"DXT5" => Format::Bc3,
            b"DX10" => {
                let (dxgi, dimension, misc, array) = (get(128)?, get(132)?, get(136)?, get(140)?);
                at = 148;
                // Not a volume (4), not a cube (bit 2 of the flags), one picture. (Dolphin does
                // not look at the dimension; some tools leave it out of a 2D texture's header.)
                if dimension == 4 || misc & 0x4 != 0 || array > 1 {
                    return Err("a cube map, volume or array".into());
                }
                match dxgi {
                    71 | 72 => Format::Bc1,
                    74 | 75 => Format::Bc2,
                    77 | 78 => Format::Bc3,
                    98 | 99 => Format::Bc7,
                    28 | 29 => Format::Rgba8,
                    87 | 91 => {
                        plain = Some((4, [Some(2), Some(1), Some(0), Some(3)]));
                        Format::Rgba8
                    }
                    88 | 93 => {
                        plain = Some((4, [Some(2), Some(1), Some(0), None]));
                        Format::Rgba8
                    }
                    other => return Err(format!("DXGI format {other}, which is not read")),
                }
            }
            other => return Err(format!("the compression {}, which is not read", String::from_utf8_lossy(other))),
        }
    } else if pf_flags & 0x40 != 0 && (bits == 32 || bits == 24) {
        // Plain texels: each channel a whole byte, wherever the masks put it.
        let byte_of = |mask: u32| match mask {
            0 => Ok(None),
            0xFF => Ok(Some(0)),
            0xFF00 => Ok(Some(1)),
            0xFF_0000 => Ok(Some(2)),
            0xFF00_0000 => Ok(Some(3)),
            _ => Err("texels that are not a byte a channel".to_string()),
        };
        let alpha = if pf_flags & 0x1 != 0 { byte_of(masks[3])? } else { None };
        let channels = [byte_of(masks[0])?, byte_of(masks[1])?, byte_of(masks[2])?, alpha];
        if channels[..3].iter().any(Option::is_none) || channels.iter().flatten().any(|&b| b >= bits as usize / 8) {
            return Err("texels without red, green and blue bytes".into());
        }
        plain = Some((bits as usize / 8, channels));
        Format::Rgba8
    } else {
        return Err("a pixel format that is not read".into());
    };
    // The header's own count of levels, when it gives one; a file that says it has levels
    // without saying how many has them all.
    let full = crate::mip_chain_length(width, height);
    let count = if flags & 0x2_0000 == 0 { 1 } else if mip_count == 0 { full } else { mip_count.min(full) };
    let mut levels = Vec::new();
    for level in 0..count {
        let (w, h) = ((width >> level).max(1), (height >> level).max(1));
        let stored = match plain {
            Some((bytes, _)) => w as usize * h as usize * bytes,
            None => format.level_size(w, h),
        };
        // A file cut short keeps the levels that are whole.
        let Some(data) = d.get(at..at + stored) else { break };
        at += stored;
        levels.push(match plain {
            None => data.to_vec(),
            Some((bytes, channels)) => {
                data.chunks_exact(bytes).flat_map(|texel| channels.map(|c| c.map_or(255, |byte| texel[byte]))).collect()
            }
        });
    }
    if levels.is_empty() {
        return Err("a DDS file cut short".into());
    }
    Ok(Picture { format, width, height, levels })
}

/// Writes RGBA8 texels as a PNG file: beside it first, then under its name, so a file that is
/// there is whole.
pub fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> std::io::Result<()> {
    let name = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| std::io::Error::other("a file name that is not text"))?;
    let beside = path.with_file_name(format!("{name}.part"));
    let file = std::io::BufWriter::new(std::fs::File::create(&beside)?);
    let write = || -> std::io::Result<()> {
        let mut encoder = png::Encoder::new(file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(std::io::Error::other)?;
        writer.write_image_data(rgba).map_err(std::io::Error::other)?;
        writer.finish().map_err(std::io::Error::other)
    };
    // On a full disk, say: the part written would only take up more of it.
    write().and_then(|()| std::fs::rename(&beside, path)).inspect_err(|_| {
        let _ = std::fs::remove_file(&beside);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_that_cannot_be_written_leaves_nothing_behind() {
        let dir = std::env::temp_dir().join(format!("sb4-hd-write-{}", std::process::id()));
        // A folder is in the place the file is to have.
        let path = dir.join("a.png");
        std::fs::create_dir_all(path.join("inside")).unwrap();
        assert!(write_png(&path, 1, 1, &[1, 2, 3, 4]).is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "only the folder that was there");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sb4-community-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn name(texture: u64, tlut: Option<u64>) -> TextureName {
        TextureName { width: 8, height: 8, mipmapped: true, texture, tlut, format: if tlut.is_some() { 9 } else { 14 } }
    }

    /// A DDS header for `format` (a FourCC, or `dxgi` through the DX10 header).
    fn dds(width: u32, height: u32, levels: u32, four_cc: &[u8; 4], dxgi: Option<u32>, data: &[u8]) -> Vec<u8> {
        let mut out = b"DDS ".to_vec();
        let mut put = |v: u32| out.extend_from_slice(&v.to_le_bytes());
        put(124);
        put(0x1007 | if levels > 0 { 0x2_0000 } else { 0 });
        put(height);
        put(width);
        put(0);
        put(0);
        put(levels);
        (0..11).for_each(|_| put(0));
        put(32);
        put(0x4);
        put(u32::from_le_bytes(*four_cc));
        (0..5).for_each(|_| put(0));
        put(0x1000);
        (0..4).for_each(|_| put(0));
        if let Some(dxgi) = dxgi {
            [dxgi, 3, 0, 1, 0].into_iter().for_each(&mut put);
        }
        out.extend_from_slice(data);
        out
    }

    #[test]
    fn a_folder_is_read_with_the_folders_inside_it() {
        let dir = temp("scan");
        std::fs::create_dir_all(dir.join("ui").join("fonts")).unwrap();
        let png = |path: PathBuf| write_png(&path, 1, 1, &[1, 2, 3, 4]).unwrap();
        png(dir.join("tex1_8x8_m_0000000000000001_14.png"));
        png(dir.join("tex1_8x8_m_0000000000000001_14_mip1.png"));
        png(dir.join("ui").join("tex1_8x8_m_0000000000000002_14_arb.PNG"));
        png(dir.join("ui").join("fonts").join("tex1_8x8_m_0000000000000003_$_9.png"));
        png(dir.join("ui").join("fonts").join("tex1_8x8_m_$_0000000000000007_9.png"));
        // The same name twice: the first path is the one used.
        png(dir.join("ui").join("tex1_8x8_m_0000000000000001_14.png"));
        // Not textures.
        png(dir.join("efb1_n000001_8x8_6.png"));
        std::fs::write(dir.join("readme.txt"), "a pack").unwrap();
        std::fs::write(dir.join("tex1_8x8_m_0000000000000009_14.jpg"), "no").unwrap();

        let pack = Pack::scan(&dir);
        assert_eq!((pack.len(), pack.duplicates), (4, 1));
        let plain = pack.find(&name(1, None)).unwrap();
        assert_eq!(pack.file(plain).unwrap().path, dir.join("tex1_8x8_m_0000000000000001_14.png"));
        assert!(!pack.file(plain).unwrap().arbitrary_mips);
        let arb = pack.find(&name(2, None)).unwrap();
        assert!(pack.file(arb).unwrap().arbitrary_mips);
        // Any palette for texture 3; any texture with palette 7; the exact name comes first.
        let any_tlut = pack.find(&name(3, Some(99))).unwrap();
        let any_texture = pack.find(&name(55, Some(7))).unwrap();
        assert_ne!(any_tlut, any_texture);
        assert_eq!(pack.find(&name(3, Some(7))), Some(any_tlut));
        assert_eq!(pack.find(&name(55, Some(8))), None);
        // Another size, or without the mipmap marker, is another texture.
        assert_eq!(pack.find(&TextureName { mipmapped: false, ..name(1, None) }), None);
        assert_eq!(pack.find(&TextureName { width: 16, ..name(1, None) }), None);
        assert!(Pack::scan(&dir.join("missing")).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_png_alone_is_given_its_smaller_levels() {
        let dir = temp("png");
        let path = dir.join("tex1_2x2_0000000000000001_6.png");
        // 6x4: opaque red beside see-through green, so the levels below are red, fainter.
        let texels: Vec<u8> = (0..24).flat_map(|i| if i % 6 < 3 { [200, 0, 0, 255] } else { [0, 255, 0, 0] }).collect();
        write_png(&path, 6, 4, &texels).unwrap();
        let picture = read(&path).unwrap();
        assert_eq!((picture.format, picture.width, picture.height, picture.levels.len()), (Format::Rgba8, 6, 4, 3));
        assert_eq!(picture.levels[0], texels);
        assert_eq!(picture.levels.iter().map(Vec::len).collect::<Vec<_>>(), vec![96, 24, 4]);
        // 3x2: a red texel, one half red and half nothing (red, half as opaque), an empty one.
        assert_eq!(picture.levels[1][..12], [200, 0, 0, 255, 200, 0, 0, 128, 0, 255, 0, 0]);
        assert_eq!(picture.levels[2], [200, 0, 0, 128]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn levels_in_files_of_their_own_are_used_as_far_as_they_fit() {
        let dir = temp("mips");
        let path = dir.join("tex1_2x2_m_0000000000000001_6.png");
        write_png(&path, 8, 8, &[10; 256]).unwrap();
        write_png(&dir.join("tex1_2x2_m_0000000000000001_6_mip1.png"), 4, 4, &[20; 64]).unwrap();
        write_png(&dir.join("tex1_2x2_m_0000000000000001_6_mip2.png"), 2, 2, &[30; 16]).unwrap();
        let picture = read(&path).unwrap();
        // The painted levels as painted, the last made from the one above it.
        assert_eq!(picture.levels, vec![vec![10; 256], vec![20; 64], vec![30; 16], vec![30; 4]]);
        // A level of the wrong size ends the chain: it and those after it are made instead.
        write_png(&dir.join("tex1_2x2_m_0000000000000001_6_mip1.png"), 3, 3, &[20; 36]).unwrap();
        let picture = read(&path).unwrap();
        assert_eq!(picture.levels, vec![vec![10; 256], vec![10; 64], vec![10; 16], vec![10; 4]]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pngs_of_every_kind_become_rgba() {
        let encode = |color: png::ColorType, depth: png::BitDepth, palette: Option<&[u8]>, data: &[u8]| {
            let mut out = Vec::new();
            let mut encoder = png::Encoder::new(&mut out, 2, 1);
            encoder.set_color(color);
            encoder.set_depth(depth);
            if let Some(palette) = palette {
                encoder.set_palette(palette.to_vec());
            }
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(data).unwrap();
            writer.finish().unwrap();
            out
        };
        let read = |bytes: Vec<u8>| read_png(&bytes).unwrap().levels.remove(0);
        assert_eq!(read(encode(png::ColorType::Rgb, png::BitDepth::Eight, None, &[1, 2, 3, 4, 5, 6])), [1, 2, 3, 255, 4, 5, 6, 255]);
        assert_eq!(read(encode(png::ColorType::Grayscale, png::BitDepth::Eight, None, &[7, 9])), [7, 7, 7, 255, 9, 9, 9, 255]);
        assert_eq!(read(encode(png::ColorType::GrayscaleAlpha, png::BitDepth::Eight, None, &[7, 1, 9, 2])), [7, 7, 7, 1, 9, 9, 9, 2]);
        assert_eq!(read(encode(png::ColorType::Indexed, png::BitDepth::Eight, Some(&[9, 8, 7, 1, 2, 3]), &[1, 0])), [1, 2, 3, 255, 9, 8, 7, 255]);
        let sixteen = [0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0x80, 0];
        assert_eq!(read(encode(png::ColorType::Rgba, png::BitDepth::Sixteen, None, &sixteen)), [0x12, 0x56, 0x9A, 0xFF, 0, 0, 0, 0x80]);
        assert!(read_png(b"not a picture").is_err());
    }

    #[test]
    fn a_large_png_is_read_and_an_absurd_one_is_not() {
        // 4100x4100: more than 64 MiB as RGBA, which is the decoder's own default allowance.
        let dir = temp("large");
        let path = dir.join("tex1_1025x1025_0000000000000001_6.png");
        write_png(&path, 4100, 4100, &vec![77u8; 4100 * 4100 * 4]).unwrap();
        let picture = read(&path).unwrap();
        assert_eq!((picture.width, picture.height, picture.levels.len()), (4100, 4100, 13));
        assert!(picture.levels[12] == [77; 4]);
        std::fs::remove_dir_all(&dir).unwrap();
        // A file that claims 16384x16384 is refused before anything of that size is made: here
        // one bit a texel, 32 MiB of nothing that packs into a few kilobytes.
        let mut claims = Vec::new();
        let mut encoder = png::Encoder::new(&mut claims, 16384, 16384);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::One);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&vec![0u8; 16384 * 2048]).unwrap();
        writer.finish().unwrap();
        assert!(claims.len() < 1 << 20);
        assert_eq!(read_png(&claims), Err("a picture of 16384x16384".to_string()));
        assert!(!size_is_read(8193, 8192) && size_is_read(8192, 8192) && size_is_read(16384, 4096) && !size_is_read(0, 4));
    }

    #[test]
    fn dds_files_are_read_compressed_or_plain() {
        // A BC1 block of one colour: both end colours pure red (RGB565 0xF800), every texel the first.
        let red = [0x00, 0xF8, 0x00, 0xF8, 0, 0, 0, 0];
        let picture = read_dds(&dds(4, 4, 0, b"DXT1", None, &red)).unwrap();
        assert_eq!((picture.format, picture.levels.len()), (Format::Bc1, 1));
        assert_eq!(picture.level_rgba(0).unwrap()[..8], [255, 0, 0, 255, 255, 0, 0, 255]);
        // The same through the DX10 header, with all three levels of an 8x4 picture.
        let data = [red.as_slice(), &red, &red, &red].concat();
        let picture = read_dds(&dds(8, 4, 3, b"DX10", Some(71), &data)).unwrap();
        assert_eq!((picture.format, picture.levels.iter().map(Vec::len).collect::<Vec<_>>()), (Format::Bc1, vec![16, 8, 8]));
        // A level short: the whole ones are kept, and the reader makes the rest, decoded.
        let picture = read_dds(&dds(8, 4, 4, b"DX10", Some(71), &data[..24])).unwrap();
        assert_eq!(picture.levels.len(), 2);
        let whole = picture.with_every_level().unwrap();
        assert_eq!((whole.format, whole.levels.len()), (Format::Rgba8, 4));
        assert!(whole.levels.iter().all(|level| level.chunks_exact(4).all(|texel| texel == [255, 0, 0, 255])));
        assert_eq!(whole.levels[3].len(), 4);
        // BGRA through DX10, and the old headers' masks: A8R8G8B8 and 24-bit R8G8B8.
        let picture = read_dds(&dds(1, 1, 0, b"DX10", Some(87), &[3, 2, 1, 4])).unwrap();
        assert_eq!(picture.levels[0], [1, 2, 3, 4]);
        let mut old = dds(1, 1, 0, b"\0\0\0\0", None, &[3, 2, 1, 4]);
        old[80..84].copy_from_slice(&0x41u32.to_le_bytes());
        old[88..92].copy_from_slice(&32u32.to_le_bytes());
        for (at, mask) in [(92, 0xFF_0000u32), (96, 0xFF00), (100, 0xFF), (104, 0xFF00_0000)] {
            old[at..at + 4].copy_from_slice(&mask.to_le_bytes());
        }
        assert_eq!(read_dds(&old).unwrap().levels[0], [1, 2, 3, 4]);
        old[80..84].copy_from_slice(&0x40u32.to_le_bytes());
        old[88..92].copy_from_slice(&24u32.to_le_bytes());
        old.truncate(old.len() - 1);
        assert_eq!(read_dds(&old).unwrap().levels[0], [1, 2, 3, 255]);
        // Not read: other compressions, cube maps, files cut short.
        assert!(read_dds(&dds(4, 4, 0, b"ATI2", None, &[0; 16])).is_err());
        assert!(read_dds(&dds(4, 4, 0, b"DX10", Some(95), &[0; 16])).is_err());
        let mut cube = dds(4, 4, 0, b"DXT1", None, &red);
        cube[112..116].copy_from_slice(&0xFE00u32.to_le_bytes());
        assert!(read_dds(&cube).is_err());
        assert!(read_dds(&dds(4, 4, 0, b"DXT1", None, &red[..4])).is_err());
        assert!(read_dds(b"DDS ").is_err());
    }

    #[test]
    fn a_bc7_file_of_the_built_pack_reads_the_same_here() {
        let built = crate::dds::Texture { format: crate::dds::Format::Bc7, width: 6, height: 6, levels: vec![vec![9; 64], vec![8; 16], vec![7; 16]] };
        let picture = read_dds(&crate::dds::write(&built)).unwrap();
        assert_eq!((picture.format, picture.width, picture.height), (Format::Bc7, 6, 6));
        assert_eq!(picture.levels, built.levels);
        assert_eq!(picture.level_rgba(0), crate::dds::level_rgba(&built, 0));
    }
}
