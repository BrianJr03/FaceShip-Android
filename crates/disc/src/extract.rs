//! Extracts a decrypted partition to a folder, using the same layout Dolphin produces:
//! `sys/boot.bin`, `sys/bi2.bin`, `sys/apploader.img`, `sys/main.dol`, `sys/fst.bin`, `files/…`.

use crate::fst::{BootInfo, Fst};
use crate::wii::PartitionReader;
use crate::{Error, Result};
use std::fs;
use std::io::Write;
use std::path::Path;

#[derive(Debug, Default, Clone, Copy)]
pub struct ExtractSummary {
    pub files: usize,
    pub bytes: u64,
}

fn be32(b: &[u8], off: usize) -> u32 {
    u32::from_be_bytes(b[off..off + 4].try_into().unwrap())
}

/// Size of a DOL from its header: the furthest end of any text or data section.
fn dol_size(header: &[u8]) -> u64 {
    (0..18)
        .map(|i| be32(header, i * 4) as u64 + be32(header, 0x90 + i * 4) as u64)
        .max()
        .unwrap_or(0x100)
        .max(0x100)
}

fn copy_range(
    part: &mut PartitionReader,
    mut offset: u64,
    mut len: u64,
    path: &Path,
    buf: &mut [u8],
) -> Result<()> {
    if offset + len > part.len() {
        return Err(Error::Format(format!("{} extends past the end of the partition", path.display())));
    }
    let mut out = fs::File::create(path)?;
    while len > 0 {
        let n = len.min(buf.len() as u64) as usize;
        part.read(offset, &mut buf[..n])?;
        out.write_all(&buf[..n])?;
        offset += n as u64;
        len -= n as u64;
    }
    Ok(())
}

/// Extracts everything. `progress(done_files, total_files, path)` is called before each file.
pub fn extract_partition(
    part: &mut PartitionReader,
    out_dir: &Path,
    mut progress: impl FnMut(usize, usize, &str),
) -> Result<ExtractSummary> {
    let boot = BootInfo::read(part)?;
    let fst = Fst::read(part, &boot)?;
    let sys = out_dir.join("sys");
    let files = out_dir.join("files");
    fs::create_dir_all(&sys)?;
    fs::create_dir_all(&files)?;

    let mut buf = vec![0u8; 1 << 20];
    let mut summary = ExtractSummary::default();

    copy_range(part, 0, 0x440, &sys.join("boot.bin"), &mut buf)?;
    copy_range(part, 0x440, 0x2000, &sys.join("bi2.bin"), &mut buf)?;

    let apploader = part.read_vec(0x2440, 0x20)?;
    let apploader_size = 0x20 + be32(&apploader, 0x14) as u64 + be32(&apploader, 0x18) as u64;
    copy_range(part, 0x2440, apploader_size, &sys.join("apploader.img"), &mut buf)?;

    let dol_header = part.read_vec(boot.dol_offset, 0x100)?;
    let dol_len = dol_size(&dol_header);
    copy_range(part, boot.dol_offset, dol_len, &sys.join("main.dol"), &mut buf)?;
    copy_range(part, boot.fst_offset, boot.fst_size, &sys.join("fst.bin"), &mut buf)?;
    summary.bytes += 0x2440 + apploader_size + dol_len + boot.fst_size;

    for dir in &fst.dirs {
        fs::create_dir_all(files.join(dir))?;
    }
    let total = fst.files.len();
    for (i, file) in fst.files.iter().enumerate() {
        progress(i, total, &file.path);
        copy_range(part, file.offset, file.size as u64, &files.join(&file.path), &mut buf)?;
        summary.files += 1;
        summary.bytes += file.size as u64;
    }
    Ok(summary)
}
