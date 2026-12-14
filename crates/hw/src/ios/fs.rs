//! Internal storage (`/dev/fs` and plain file paths), backed by a host folder.

use super::{Buf, Device, Reply, err};
use crate::log_at;
use sb4_runtime::Mem;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// File-system error codes.
mod fs_err {
    pub const EINVAL: i32 = -101;
    pub const EEXIST: i32 = -105;
    pub const ENOENT: i32 = -106;
}

mod ioctl {
    pub const GET_STATS: u32 = 2;
    pub const CREATE_DIR: u32 = 3;
    pub const READ_DIR: u32 = 4;
    pub const SET_ATTR: u32 = 5;
    pub const GET_ATTR: u32 = 6;
    pub const DELETE: u32 = 7;
    pub const RENAME: u32 = 8;
    pub const CREATE_FILE: u32 = 9;
    pub const GET_FILE_STATS: u32 = 11;
    pub const GET_USAGE: u32 = 12;
    pub const SHUTDOWN: u32 = 13;
}

/// Maps a storage path like `/title/00010000/…/data/save.bin` into the host folder. Returns
/// `None` for anything that would escape it.
pub fn host_path(root: &Path, path: &str) -> Option<PathBuf> {
    let mut out = root.to_path_buf();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        let safe = part != "." && part != ".." && !part.contains(['\\', ':']);
        if !safe {
            return None;
        }
        out.push(part);
    }
    Some(out)
}

/// The `/dev/fs` handle: directory and attribute operations.
pub struct FileSystem {
    pub root: PathBuf,
    /// Owner group reported for files: the title's two-character maker code.
    pub group_id: u16,
}

impl FileSystem {
    fn resolve(&self, mem: Mem, addr: u32) -> Result<(String, PathBuf), i32> {
        let path = mem.read_cstr(addr, 64);
        let host = host_path(&self.root, &path).ok_or(fs_err::EINVAL)?;
        Ok((path, host))
    }

    fn usage(dir: &Path) -> (u32, u32) {
        let (mut blocks, mut inodes) = (0u32, 1u32);
        if let Ok(read) = fs::read_dir(dir) {
            for entry in read.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    let (b, i) = FileSystem::usage(&path);
                    blocks += b;
                    inodes += i;
                } else {
                    let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    blocks += len.div_ceil(0x4000) as u32;
                    inodes += 1;
                }
            }
        }
        (blocks, inodes)
    }

    /// Writes the attribute block: owner, group, path, permissions.
    fn write_attributes(&self, mem: Mem, out: Buf, path: &str) {
        let mut block = [0u8; 0x4C];
        block[0..4].copy_from_slice(&0x1000u32.to_be_bytes());
        block[4..6].copy_from_slice(&self.group_id.to_be_bytes());
        let name = path.as_bytes();
        block[6..6 + name.len().min(63)].copy_from_slice(&name[..name.len().min(63)]);
        block[0x46..0x49].copy_from_slice(&[3, 3, 3]); // read/write for owner, group, others
        mem.write_bytes(out.addr, &block[..(out.len as usize).min(0x4C)]);
    }
}

impl Device for FileSystem {
    fn ioctl(&mut self, mem: Mem, request: u32, input: Buf, output: Buf) -> Reply {
        let result = (|| -> Result<i32, i32> {
            match request {
                ioctl::GET_STATS => {
                    let stats: [u32; 7] = [0x4000, 0x5DEC, 0x1DD4, 0x10, 0x02F0, 0x146B, 0x0394];
                    for (i, value) in stats.iter().enumerate() {
                        mem.w32(output.addr + 4 * i as u32, *value);
                    }
                    Ok(err::OK)
                }
                ioctl::CREATE_DIR | ioctl::CREATE_FILE => {
                    let (path, host) = self.resolve(mem, input.addr + 6)?;
                    log_at!(2, "[fs] create {path}");
                    if host.exists() {
                        return Err(fs_err::EEXIST);
                    }
                    if host.parent().is_some_and(|p| !p.is_dir()) {
                        return Err(fs_err::ENOENT);
                    }
                    note_change(0);
                    let created =
                        if request == ioctl::CREATE_DIR { fs::create_dir(&host) } else { File::create(&host).map(drop) };
                    created.map(|_| err::OK).map_err(|_| fs_err::EINVAL)
                }
                ioctl::SET_ATTR => {
                    let (_, host) = self.resolve(mem, input.addr + 6)?;
                    if host.exists() { Ok(err::OK) } else { Err(fs_err::ENOENT) }
                }
                ioctl::GET_ATTR => {
                    let (path, host) = self.resolve(mem, input.addr)?;
                    if !host.exists() {
                        return Err(fs_err::ENOENT);
                    }
                    self.write_attributes(mem, output, &path);
                    Ok(err::OK)
                }
                ioctl::DELETE => {
                    let (path, host) = self.resolve(mem, input.addr)?;
                    log_at!(2, "[fs] delete {path}");
                    note_change(0);
                    let removed = if host.is_dir() { fs::remove_dir_all(&host) } else { fs::remove_file(&host) };
                    removed.map(|_| err::OK).map_err(|_| fs_err::ENOENT)
                }
                ioctl::RENAME => {
                    let (from, host_from) = self.resolve(mem, input.addr)?;
                    let (to, host_to) = self.resolve(mem, input.addr + 0x40)?;
                    log_at!(2, "[fs] rename {from} -> {to}");
                    if !host_from.exists() {
                        return Err(fs_err::ENOENT);
                    }
                    note_change(0);
                    // Takes the place of a file already there in one step: a save being replaced is
                    // never gone, however the game is ended.
                    fs::rename(&host_from, &host_to).map(|_| err::OK).map_err(|_| fs_err::EINVAL)
                }
                ioctl::SHUTDOWN => Ok(err::OK),
                _ => {
                    log_at!(1, "[fs] unhandled ioctl {request:#x}");
                    Err(fs_err::EINVAL)
                }
            }
        })();
        Reply::Now(result.unwrap_or_else(|e| e))
    }

    fn ioctlv(&mut self, mem: Mem, request: u32, inputs: &[Buf], outputs: &[Buf]) -> Reply {
        let result = (|| -> Result<i32, i32> {
            match request {
                ioctl::READ_DIR => {
                    let (path, host) = self.resolve(mem, inputs.first().ok_or(fs_err::EINVAL)?.addr)?;
                    let read = fs::read_dir(&host).map_err(|_| fs_err::ENOENT)?;
                    let mut names: Vec<String> =
                        read.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                    names.sort();
                    log_at!(2, "[fs] read dir {path}: {} entries", names.len());
                    if let (Some(max), [list, count]) = (inputs.get(1), outputs) {
                        // With a buffer: names back to back, each NUL-terminated.
                        let max = mem.r32(max.addr) as usize;
                        let mut bytes = Vec::new();
                        let mut written = 0u32;
                        for name in names.iter().take(max) {
                            if bytes.len() + name.len() + 1 > list.len as usize {
                                break;
                            }
                            bytes.extend_from_slice(name.as_bytes());
                            bytes.push(0);
                            written += 1;
                        }
                        mem.write_bytes(list.addr, &bytes);
                        mem.w32(count.addr, written);
                    } else if let Some(count) = outputs.first() {
                        mem.w32(count.addr, names.len() as u32);
                    }
                    Ok(err::OK)
                }
                ioctl::GET_USAGE => {
                    let (_, host) = self.resolve(mem, inputs.first().ok_or(fs_err::EINVAL)?.addr)?;
                    if !host.is_dir() {
                        return Err(fs_err::ENOENT);
                    }
                    let (blocks, inodes) = FileSystem::usage(&host);
                    if let [b, i] = outputs {
                        mem.w32(b.addr, blocks);
                        mem.w32(i.addr, inodes);
                    }
                    Ok(err::OK)
                }
                _ => {
                    log_at!(1, "[fs] unhandled ioctlv {request:#x}");
                    Err(fs_err::EINVAL)
                }
            }
        })();
        Reply::Now(result.unwrap_or_else(|e| e))
    }
}

/// Files of the storage open for writing now, and when the storage was last changed.
static WRITING: Mutex<(usize, Option<Instant>)> = Mutex::new((0, None));

/// Notes a change of the storage, and `files` more (or fewer) open for writing.
fn note_change(files: isize) {
    let mut writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    *writing = (writing.0.saturating_add_signed(files), Some(Instant::now()));
}

/// Whether the game is in the middle of saving: it has a file open for writing, or has changed
/// the storage a moment ago (a save is several files, written one after another).
pub fn saving() -> bool {
    let writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    writing.0 > 0 || writing.1.is_some_and(|at| at.elapsed() < Duration::from_millis(250))
}

/// An open file in internal storage.
pub struct StorageFile {
    file: File,
    writes: bool,
}

impl Drop for StorageFile {
    fn drop(&mut self) {
        if self.writes {
            note_change(-1);
        }
    }
}

impl StorageFile {
    /// Opens `path` for reading (1), writing (2) or both (3). Returns the storage error code if
    /// it cannot be opened.
    pub fn open(root: &Path, path: &str, mode: u32) -> Result<StorageFile, i32> {
        let host = host_path(root, path).ok_or(fs_err::EINVAL)?;
        if !host.is_file() {
            return Err(fs_err::ENOENT);
        }
        let file = OpenOptions::new()
            .read(mode & 1 != 0)
            .write(mode & 2 != 0)
            .open(&host)
            .map_err(|_| fs_err::ENOENT)?;
        let writes = mode & 2 != 0;
        if writes {
            note_change(1);
        }
        Ok(StorageFile { file, writes })
    }
}

impl Device for StorageFile {
    fn read(&mut self, mem: Mem, buf: Buf) -> Reply {
        let mut data = vec![0u8; buf.len as usize];
        let mut total = 0;
        while total < data.len() {
            match self.file.read(&mut data[total..]) {
                Ok(0) | Err(_) => break,
                Ok(n) => total += n,
            }
        }
        mem.write_bytes(buf.addr, &data[..total]);
        Reply::Now(total as i32)
    }

    fn write(&mut self, mem: Mem, buf: Buf) -> Reply {
        let data = mem.read_bytes(buf.addr, buf.len);
        match self.file.write_all(&data) {
            Ok(()) => Reply::Now(buf.len as i32),
            Err(_) => Reply::Now(fs_err::EINVAL),
        }
    }

    fn seek(&mut self, offset: u32, whence: u32) -> Reply {
        let target = match whence {
            0 => SeekFrom::Start(offset as u64),
            1 => SeekFrom::Current(offset as i32 as i64),
            2 => SeekFrom::End(offset as i32 as i64),
            _ => return Reply::Now(fs_err::EINVAL),
        };
        match self.file.seek(target) {
            Ok(position) => Reply::Now(position as i32),
            Err(_) => Reply::Now(fs_err::EINVAL),
        }
    }

    fn ioctl(&mut self, mem: Mem, request: u32, _input: Buf, output: Buf) -> Reply {
        if request != ioctl::GET_FILE_STATS {
            return Reply::Now(fs_err::EINVAL);
        }
        let size = self.file.metadata().map(|m| m.len()).unwrap_or(0);
        let position = self.file.stream_position().unwrap_or(0);
        mem.w32(output.addr, size as u32);
        mem.w32(output.addr + 4, position as u32);
        Reply::Now(err::OK)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_is_saving_while_a_file_is_open_for_writing_and_a_moment_after() {
        let root = std::env::temp_dir().join(format!("sb4-fs-saving-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a"), b"x").unwrap();
        drop(StorageFile::open(&root, "/a", 1).unwrap());
        assert!(!saving(), "reading is not saving");
        let file = StorageFile::open(&root, "/a", 2).unwrap();
        assert!(saving());
        std::thread::sleep(Duration::from_millis(300));
        assert!(saving(), "for as long as it is open");
        drop(file);
        assert!(saving(), "another file of the save may follow");
        std::thread::sleep(Duration::from_millis(300));
        assert!(!saving());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn host_paths_stay_inside_the_root() {
        let root = Path::new("nand");
        assert_eq!(host_path(root, "/title/0001/data"), Some(root.join("title").join("0001").join("data")));
        assert_eq!(host_path(root, "/../secret"), None);
        assert_eq!(host_path(root, "/a/c:evil"), None);
    }
}
