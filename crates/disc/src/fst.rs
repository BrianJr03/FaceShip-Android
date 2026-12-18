//! The partition's boot header and file-system table (FST).

use crate::wii::PartitionReader;
use crate::{Error, Result};

fn be32(b: &[u8], off: usize) -> u32 {
    u32::from_be_bytes(b[off..off + 4].try_into().unwrap())
}

/// Offsets from the partition's boot header (`boot.bin`). All are partition-relative bytes.
#[derive(Debug, Clone, Copy)]
pub struct BootInfo {
    pub dol_offset: u64,
    pub fst_offset: u64,
    pub fst_size: u64,
}

impl BootInfo {
    pub fn read(part: &mut PartitionReader) -> Result<BootInfo> {
        let b = part.read_vec(0x420, 12)?;
        // On Wii discs these three fields are stored shifted right by two.
        Ok(BootInfo {
            dol_offset: (be32(&b, 0) as u64) << 2,
            fst_offset: (be32(&b, 4) as u64) << 2,
            fst_size: (be32(&b, 8) as u64) << 2,
        })
    }
}

#[derive(Debug, Clone)]
pub struct FstFile {
    /// Forward-slash path relative to the disc's file root.
    pub path: String,
    pub offset: u64,
    pub size: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Fst {
    pub dirs: Vec<String>,
    pub files: Vec<FstFile>,
}

impl Fst {
    pub fn read(part: &mut PartitionReader, boot: &BootInfo) -> Result<Fst> {
        if boot.fst_size < 12 || boot.fst_size > 64 << 20 {
            return Err(Error::Format(format!("implausible FST size {:#x}", boot.fst_size)));
        }
        let data = part.read_vec(boot.fst_offset, boot.fst_size as usize)?;
        Fst::parse(&data)
    }

    /// Parses a Wii FST: 12-byte entries (type, 24-bit name offset, offset/parent, size/next)
    /// followed by the name string table. Entry 0 is the root; its size is the entry count.
    pub fn parse(data: &[u8]) -> Result<Fst> {
        if data.len() < 12 {
            return Err(Error::Format("FST too small".into()));
        }
        let total = be32(data, 8) as usize;
        let names = total.checked_mul(12).filter(|&n| n <= data.len()).ok_or_else(|| {
            Error::Format(format!("FST entry count {total} does not fit in {} bytes", data.len()))
        })?;
        let name_at = |off: usize| -> Result<String> {
            let start = names + off;
            let rest = data.get(start..).ok_or_else(|| Error::Format("FST name out of range".into()))?;
            let end = rest.iter().position(|&c| c == 0).unwrap_or(rest.len());
            Ok(sanitize(&String::from_utf8_lossy(&rest[..end])))
        };

        let mut fst = Fst::default();
        // The bytes of all the paths made so far: a table of directories inside directories, each
        // entry one more name on its parent's path, would otherwise cost the square of its length.
        let mut path_bytes = 0usize;
        // (path, index one past the directory's last entry)
        let mut stack: Vec<(String, usize)> = Vec::new();
        for i in 1..total {
            while stack.last().is_some_and(|&(_, end)| i >= end) {
                stack.pop();
            }
            let e = &data[i * 12..i * 12 + 12];
            let name = name_at((be32(e, 0) & 0x00FF_FFFF) as usize)?;
            let parent = stack.last().map(|(p, _)| p.as_str()).unwrap_or("");
            let path = if parent.is_empty() { name } else { format!("{parent}/{name}") };
            path_bytes += path.len();
            if path.len() > MOST_PATH || path_bytes > MOST_PATH_BYTES {
                return Err(Error::Format("FST paths are too long to be a disc's".into()));
            }
            if e[0] != 0 {
                let end = be32(e, 8) as usize;
                if end <= i || end > total {
                    return Err(Error::Format(format!("FST directory {path} has bad extent")));
                }
                fst.dirs.push(path.clone());
                stack.push((path, end));
            } else {
                fst.files.push(FstFile { path, offset: (be32(e, 4) as u64) << 2, size: be32(e, 8) });
            }
        }
        Ok(fst)
    }
}

/// The longest path of a disc's file the table may hold (the game's own are under 100 bytes), and
/// the most all of its paths may come to.
const MOST_PATH: usize = 1024;
const MOST_PATH_BYTES: usize = 256 << 20;

/// Names Windows opens as a device whatever the folder or extension: writing a file of one of
/// them writes to the device and leaves no file.
fn is_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end_matches(' ');
    let stem = stem.to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && matches!(stem.as_bytes()[3], b'0'..=b'9'))
}

/// The FST `data` with some files given another place and size: `moved` holds, for a file's
/// number in [`Fst::files`] order, its new offset (a multiple of 4, below 16 GiB) and size.
/// The tree and the names stay as they are, so the game finds each file under its own name
/// and reads it from the new place.
pub fn with_files_moved(data: &[u8], moved: &std::collections::HashMap<usize, (u64, u32)>) -> Result<Vec<u8>> {
    if data.len() < 12 {
        return Err(Error::Format("FST too small".into()));
    }
    let total = be32(data, 8) as usize;
    if total.checked_mul(12).is_none_or(|n| n > data.len()) {
        return Err(Error::Format(format!("FST entry count {total} does not fit in {} bytes", data.len())));
    }
    let mut out = data.to_vec();
    let mut file = 0;
    for i in 1..total {
        if data[i * 12] != 0 {
            continue;
        }
        if let Some(&(offset, size)) = moved.get(&file) {
            if offset % 4 != 0 || offset >> 2 > u64::from(u32::MAX) {
                return Err(Error::Format(format!("offset {offset:#x} cannot be written in an FST")));
            }
            out[i * 12 + 4..i * 12 + 8].copy_from_slice(&((offset >> 2) as u32).to_be_bytes());
            out[i * 12 + 8..i * 12 + 12].copy_from_slice(&size.to_be_bytes());
        }
        file += 1;
    }
    Ok(out)
}

/// Makes one path component safe to create on the host (no separators, no traversal).
fn sanitize(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c })
        .collect();
    match cleaned.as_str() {
        "" | "." | ".." => "_".into(),
        // Windows drops the dots and spaces that end a name, so `.. ` would be `..` there.
        _ if is_device_name(&cleaned) => format!("_{cleaned}"),
        _ => match cleaned.trim_end_matches(['.', ' ']).len() {
            kept if kept == cleaned.len() => cleaned,
            kept => format!("{}{}", &cleaned[..kept], "_".repeat(cleaned.len() - kept)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(is_dir: bool, name: u32, a: u32, b: u32) -> Vec<u8> {
        let mut v = (((is_dir as u32) << 24) | name).to_be_bytes().to_vec();
        v.extend(a.to_be_bytes());
        v.extend(b.to_be_bytes());
        v
    }

    #[test]
    fn parses_nested_tree() {
        // root, dir "a" [2..4), file "a/x", file "a/y", file "z"
        let strings = b"\0a\0x\0y\0z\0";
        let mut data = Vec::new();
        data.extend(entry(true, 0, 0, 5));
        data.extend(entry(true, 1, 0, 4));
        data.extend(entry(false, 3, 0x100, 10));
        data.extend(entry(false, 5, 0x200, 20));
        data.extend(entry(false, 7, 0x300, 30));
        data.extend_from_slice(strings);
        let fst = Fst::parse(&data).unwrap();
        assert_eq!(fst.dirs, vec!["a"]);
        let paths: Vec<_> = fst.files.iter().map(|f| (f.path.as_str(), f.offset, f.size)).collect();
        assert_eq!(paths, vec![("a/x", 0x400, 10), ("a/y", 0x800, 20), ("z", 0xC00, 30)]);
    }

    #[test]
    fn moved_files_keep_their_names_and_take_their_new_place() {
        let strings = b"\0a\0x\0y\0z\0";
        let mut data = Vec::new();
        data.extend(entry(true, 0, 0, 5));
        data.extend(entry(true, 1, 0, 4));
        data.extend(entry(false, 3, 0x100, 10));
        data.extend(entry(false, 5, 0x200, 20));
        data.extend(entry(false, 7, 0x300, 30));
        data.extend_from_slice(strings);
        let moved = std::collections::HashMap::from([(1, (0x1_0000_0000, 99))]);
        let fst = Fst::parse(&with_files_moved(&data, &moved).unwrap()).unwrap();
        let paths: Vec<_> = fst.files.iter().map(|f| (f.path.as_str(), f.offset, f.size)).collect();
        assert_eq!(paths, vec![("a/x", 0x400, 10), ("a/y", 0x1_0000_0000, 99), ("z", 0xC00, 30)]);
        assert!(with_files_moved(&data, &std::collections::HashMap::from([(0, (2, 1))])).is_err());
    }

    #[test]
    fn sanitizes_traversal() {
        assert_eq!(sanitize(".."), "_");
        assert_eq!(sanitize(".. "), "___", "Windows would read this as a way up");
        assert_eq!(sanitize("a. "), "a__");
        assert_eq!(sanitize(". ."), "___");
        assert_eq!(sanitize("a/b"), "a_b");
        assert_eq!(sanitize("ok.arc"), "ok.arc");
    }

    #[test]
    fn a_name_windows_opens_as_a_device_is_not_one() {
        for name in ["NUL", "nul.txt", "Con", "AUX.bin", "COM1", "lpt9.x", "NUL .txt", "PRN"] {
            assert_eq!(sanitize(name), format!("_{name}"));
        }
        for name in ["NULL", "COM", "COM10", "console.bin", "lpt", "ok.nul"] {
            assert_eq!(sanitize(name), name);
        }
    }

    #[test]
    fn directories_inside_directories_without_end_are_refused_before_they_cost_the_square() {
        // 60,000 entries, each a directory inside the one before it, all called "a": the last path is 120,000 bytes long.
        let n = 60_000usize;
        let mut data = entry(true, 0, 0, n as u32 + 1);
        for _ in 1..=n {
            data.extend(entry(true, 0, 0, n as u32 + 1));
        }
        data.extend_from_slice(b"a\0");
        let started = std::time::Instant::now();
        assert!(Fst::parse(&data).is_err());
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn a_name_that_points_past_the_table_or_an_entry_that_points_back_is_refused() {
        let mut data = entry(true, 0, 0, 3);
        data.extend(entry(false, 0x00FF_FFFF, 0, 1));
        data.extend(entry(true, 0, 0, 1));
        data.extend_from_slice(b"\0");
        assert!(Fst::parse(&data).is_err());
        let mut data = entry(true, 0, 0, u32::MAX);
        data.extend_from_slice(&[0; 24]);
        assert!(Fst::parse(&data).is_err());
    }
}
