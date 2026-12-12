//! Disc image containers: WBFS (sparse block container) and plain ISO.

use crate::{Error, Result};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Random access to the raw (still partition-encrypted) Wii disc.
pub trait DiscImage {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<()>;
    fn kind(&self) -> &'static str;
}

/// Opens a disc image, detecting the container from its first bytes.
pub fn open_image(path: &Path) -> Result<Box<dyn DiscImage>> {
    let mut file = File::open(path)?;
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic)?;
    file.seek(SeekFrom::Start(0))?;
    match &magic {
        b"WBFS" => Ok(Box::new(Wbfs::open(file)?)),
        b"RVZ\x01" | b"WIA\x01" => Err(Error::Format(
            "RVZ/WIA images are not supported yet; convert to ISO or WBFS first".into(),
        )),
        b"CISO" => Err(Error::Format("CISO images are not supported yet".into())),
        _ => Ok(Box::new(RawIso { file })),
    }
}

struct RawIso {
    file: File,
}

impl DiscImage for RawIso {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<()> {
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.read_exact(buf)?;
        Ok(())
    }
    fn kind(&self) -> &'static str {
        "ISO"
    }
}

/// A single-file WBFS container holding one disc.
///
/// Layout: a header sector (magic, sector shifts, one used-flag byte per disc slot), then for each
/// slot a disc-info block: 0x100 bytes of disc header followed by a big-endian `u16` table mapping
/// each WBFS-sized block of the disc to a block in the file (0 = block not stored, reads as zero).
pub struct Wbfs {
    file: File,
    block_shift: u32,
    table: Vec<u16>,
}

/// Wii sectors in a dual-layer disc, the fixed disc size WBFS tables are sized for.
const WII_SECTORS_PER_DISC: u64 = 143_432 * 2;
const WII_SECTOR_SHIFT: u32 = 15;

impl Wbfs {
    pub fn open(mut file: File) -> Result<Self> {
        let mut head = [0u8; 12];
        file.read_exact(&mut head)?;
        if &head[0..4] != b"WBFS" {
            return Err(Error::Format("not a WBFS file".into()));
        }
        let hd_shift = head[8] as u32;
        let block_shift = head[9] as u32;
        if !(9..=16).contains(&hd_shift) || !(WII_SECTOR_SHIFT..=32).contains(&block_shift) {
            return Err(Error::Format(format!(
                "unsupported WBFS geometry (sector shift {hd_shift}, block shift {block_shift})"
            )));
        }
        let hd_size = 1u64 << hd_shift;

        let mut slots = vec![0u8; hd_size as usize - 12];
        file.read_exact(&mut slots)?;
        let slot = slots
            .iter()
            .position(|&b| b != 0)
            .ok_or_else(|| Error::Format("WBFS file contains no disc".into()))? as u64;

        let blocks_per_disc = WII_SECTORS_PER_DISC >> (block_shift - WII_SECTOR_SHIFT);
        let info_size = (0x100 + blocks_per_disc * 2).div_ceil(hd_size) * hd_size;
        let info_offset = hd_size + slot * info_size;

        let mut raw = vec![0u8; blocks_per_disc as usize * 2];
        file.seek(SeekFrom::Start(info_offset + 0x100))?;
        file.read_exact(&mut raw)?;
        let table = raw.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();

        Ok(Wbfs { file, block_shift, table })
    }

    /// Number of disc blocks actually stored in the file.
    pub fn stored_blocks(&self) -> usize {
        self.table.iter().filter(|&&b| b != 0).count()
    }
}

impl DiscImage for Wbfs {
    fn read_at(&mut self, mut offset: u64, mut buf: &mut [u8]) -> Result<()> {
        let block_size = 1u64 << self.block_shift;
        while !buf.is_empty() {
            let block = (offset >> self.block_shift) as usize;
            let within = offset & (block_size - 1);
            let n = buf.len().min((block_size - within) as usize);
            let (head, tail) = buf.split_at_mut(n);
            match self.table.get(block).copied().unwrap_or(0) {
                0 => head.fill(0),
                lba => {
                    self.file.seek(SeekFrom::Start(((lba as u64) << self.block_shift) + within))?;
                    self.file.read_exact(head)?;
                }
            }
            buf = tail;
            offset += n as u64;
        }
        Ok(())
    }
    fn kind(&self) -> &'static str {
        "WBFS"
    }
}
