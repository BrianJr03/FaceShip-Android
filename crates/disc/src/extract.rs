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

    // One from an extraction before this one would make a folder broken off now pass for whole.
    match fs::remove_file(sys.join("main.dol")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    let mut buf = vec![0u8; 1 << 20];
    let mut summary = ExtractSummary::default();

    copy_range(part, 0, 0x440, &sys.join("boot.bin"), &mut buf)?;
    copy_range(part, 0x440, 0x2000, &sys.join("bi2.bin"), &mut buf)?;

    let apploader = part.read_vec(0x2440, 0x20)?;
    let apploader_size = 0x20 + be32(&apploader, 0x14) as u64 + be32(&apploader, 0x18) as u64;
    copy_range(part, 0x2440, apploader_size, &sys.join("apploader.img"), &mut buf)?;

    let dol_header = part.read_vec(boot.dol_offset, 0x100)?;
    let dol_len = dol_size(&dol_header);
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
    // Last, and whole or not at all: the folder passes for a complete one as soon as
    // `sys/main.dol` is there, so an extraction that stops half-way must not have written it.
    let (dol, dol_part) = (sys.join("main.dol"), sys.join("main.dol.part"));
    copy_range(part, boot.dol_offset, dol_len, &dol_part, &mut buf)?;
    fs::rename(&dol_part, &dol)?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container::DiscImage;
    use crate::wii::{DiscHeader, PartitionInfo, PartitionKind, WII_MAGIC};

    struct Memory(Vec<u8>);

    impl DiscImage for Memory {
        fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<()> {
            let from = offset as usize;
            buf.copy_from_slice(self.0.get(from..from + buf.len()).ok_or_else(|| Error::Format("past the end".into()))?);
            Ok(())
        }
        fn kind(&self) -> &'static str {
            "memory"
        }
    }

    /// A plain partition with one file, `f.bin`, whose data starts at `file_at`.
    fn disc(file_at: u32) -> Memory {
        let mut p = vec![0u8; 0x4000];
        p[..6].copy_from_slice(b"SB4E01");
        p[0x18..0x1C].copy_from_slice(&WII_MAGIC.to_be_bytes());
        for (at, value) in [(0x420, 0x3000u32 >> 2), (0x424, 0x3800 >> 2), (0x428, 32 >> 2)] {
            p[at..at + 4].copy_from_slice(&value.to_be_bytes());
        }
        // A DOL with one section of 0x10 bytes at 0x100.
        p[0x3000..0x3004].copy_from_slice(&0x100u32.to_be_bytes());
        p[0x3090..0x3094].copy_from_slice(&0x10u32.to_be_bytes());
        // Two FST entries: the root and the file, named `f.bin`.
        let fst = &mut p[0x3800..0x3820];
        fst[8..12].copy_from_slice(&2u32.to_be_bytes());
        fst[12..16].copy_from_slice(&1u32.to_be_bytes());
        fst[16..20].copy_from_slice(&(file_at >> 2).to_be_bytes());
        fst[20..24].copy_from_slice(&0x10u32.to_be_bytes());
        fst[24..30].copy_from_slice(b"\0f.bin");
        Memory(p)
    }

    fn extract_to(file_at: u32, out: &Path) -> Result<ExtractSummary> {
        let mut image = disc(file_at);
        let header = DiscHeader { game_id: "SB4E01".into(), disc_number: 0, revision: 0, title: String::new(), is_wii: true, hashes_disabled: true, encryption_disabled: true };
        let info = PartitionInfo { offset: 0, kind: PartitionKind::Data, title_id: [0; 8], encrypted_title_key: [0; 16], common_key_index: 0, tmd_offset: 0, tmd_size: 0, data_offset: 0, data_size: 0x4000 };
        let mut part = PartitionReader::open(&mut image, &header, &info, None)?;
        extract_partition(&mut part, out, |_, _, _| {})
    }

    #[test]
    fn the_executable_is_written_last() {
        let out = std::env::temp_dir().join(format!("sb4-disc-extract-{}", std::process::id()));
        let _ = fs::remove_dir_all(&out);
        // A file reaching past the end of the partition stops the extraction: no executable yet.
        assert!(extract_to(0x10000, &out).is_err());
        assert!(out.join("sys").join("boot.bin").is_file() && !out.join("sys").join("main.dol").exists());
        let _ = fs::remove_dir_all(&out);
        let summary = extract_to(0x3A00, &out).unwrap();
        assert_eq!((summary.files, fs::metadata(out.join("sys").join("main.dol")).unwrap().len()), (1, 0x110));
        let _ = fs::remove_dir_all(&out);
    }
}
