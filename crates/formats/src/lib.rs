//! Readers for the game's own file formats, so the launcher and the game can show the fonts, textures and
//! sounds that are already in the player's copy of the game. Nothing here is specific to one
//! file: each module reads one container or encoding and returns plain pixels or samples.
//!
//! Every reader is bounds-checked and returns `None` on data it does not understand; none of them
//! panics on a malformed file.

pub mod archive;
pub mod ast;
pub mod baa;
pub mod bcsv;
pub mod brfnt;
pub mod brlyt;
pub mod bti;
#[cfg(any(test, feature = "test-support"))]
pub mod encode;
pub mod gxtex;
pub mod jaudio;
pub mod msbt;
pub mod tpl;
pub mod yaz0;

/// Big-endian reads that return `None` past the end of the data.
pub(crate) mod be {
    pub fn u8(d: &[u8], o: usize) -> Option<u8> {
        d.get(o).copied()
    }

    pub fn u16(d: &[u8], o: usize) -> Option<u16> {
        let b = d.get(o..o.checked_add(2)?)?;
        Some(u16::from_be_bytes([b[0], b[1]]))
    }

    pub fn u32(d: &[u8], o: usize) -> Option<u32> {
        let b = d.get(o..o.checked_add(4)?)?;
        Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn f32(d: &[u8], o: usize) -> Option<f32> {
        u32(d, o).map(f32::from_bits)
    }

    /// A NUL-terminated string starting at `o`, at most `max` bytes long.
    pub fn cstr(d: &[u8], o: usize, max: usize) -> Option<String> {
        let tail = d.get(o..)?;
        let tail = &tail[..tail.len().min(max)];
        let end = tail.iter().position(|b| *b == 0).unwrap_or(tail.len());
        Some(String::from_utf8_lossy(&tail[..end]).into_owned())
    }
}

/// A decoded picture: 8-bit RGBA, not premultiplied, rows top to bottom.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// The GX texture format the picture was stored in.
    pub format: u32,
}

impl Image {
    pub fn pixel_count(&self) -> u64 {
        self.width as u64 * self.height as u64
    }

    /// Mean alpha, 0.0 to 1.0. Used to tell opaque backdrops from sprites.
    pub fn coverage(&self) -> f32 {
        if self.rgba.is_empty() {
            return 0.0;
        }
        let sum: u64 = self.rgba.chunks_exact(4).map(|p| p[3] as u64).sum();
        sum as f32 / (255.0 * (self.rgba.len() / 4) as f32)
    }
}
