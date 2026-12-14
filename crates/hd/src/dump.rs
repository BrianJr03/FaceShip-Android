//! Writing the game's textures to files, for people who make texture packs: each texture once,
//! as a PNG named as a pack in the Dolphin emulator's format must name its file for it (see
//! [`crate::dolphin`]), so a picture painted over a dumped one and put in a pack folder under
//! the same name takes its place.
//!
//! The files are game data: the folder they go to is the player's, never the repository.

use crate::community::write_png;
use crate::dolphin::TextureName;
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};

struct Job {
    file: String,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// Writes textures to a folder on threads of its own, so the game only waits when it shows new
/// textures faster than they can be written.
pub struct Dumper {
    folder: PathBuf,
    /// The files there already, or on their way: by name, without the folder.
    known: Mutex<HashSet<String>>,
    jobs: SyncSender<Job>,
    written: Arc<AtomicUsize>,
    failed: Arc<AtomicUsize>,
}

/// Threads writing files, and pictures that may wait for them.
const THREADS: usize = 2;
const WAITING: usize = 64;

impl Dumper {
    /// Dumps into `folder`, made if it is not there. A texture whose file is already there,
    /// in the folder or a folder inside it (a pack maker may sort them), is not written again.
    pub fn start(folder: &Path) -> std::io::Result<Arc<Dumper>> {
        std::fs::create_dir_all(folder)?;
        let mut known = HashSet::new();
        list(folder, 0, &mut known);
        let (jobs, queue) = sync_channel::<Job>(WAITING);
        let queue = Arc::new(Mutex::new(queue));
        let (written, failed) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        for i in 0..THREADS {
            let (queue, folder, written, failed) = (Arc::clone(&queue), folder.to_path_buf(), Arc::clone(&written), Arc::clone(&failed));
            std::thread::Builder::new().name(format!("texture-dump-{i}")).spawn(move || write_jobs(&queue, &folder, &written, &failed))?;
        }
        Ok(Arc::new(Dumper { folder: folder.to_path_buf(), known: Mutex::new(known), jobs, written, failed }))
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Files there before this run.
    pub fn known(&self) -> usize {
        self.known.lock().map_or(0, |known| known.len())
    }

    /// Files written in this run, and files that could not be written.
    pub fn counts(&self) -> (usize, usize) {
        (self.written.load(Ordering::Relaxed), self.failed.load(Ordering::Relaxed))
    }

    /// Dumps a texture, unless it has been: `rgba` holds its `levels` mip levels back to back,
    /// the first `width` by `height`. The largest level is written; the smaller ones too when
    /// they are painted (`arbitrary_mips`: not plain smaller copies), named `_arb` and
    /// `_mip<n>` as Dolphin names them.
    pub fn texture(&self, name: &TextureName, width: u32, height: u32, levels: u32, arbitrary_mips: bool, rgba: &[u8]) {
        let mut at = 0usize;
        for level in 0..if arbitrary_mips { levels.max(1) } else { 1 } {
            let (w, h) = ((width >> level).max(1), (height >> level).max(1));
            let size = w as usize * h as usize * 4;
            let Some(texels) = rgba.get(at..at + size) else { return };
            at += size;
            // Each file by itself, as Dolphin does: a level that was deleted is written again.
            let file = name.dump_file(level, arbitrary_mips);
            if !self.known.lock().is_ok_and(|mut known| known.insert(file.clone())) {
                continue;
            }
            // Waits when the writers are behind: a dump is to be whole rather than quick.
            if self.jobs.send(Job { file, width: w, height: h, rgba: texels.to_vec() }).is_err() {
                return;
            }
        }
    }
}

fn write_jobs(queue: &Mutex<Receiver<Job>>, folder: &Path, written: &AtomicUsize, failed: &AtomicUsize) {
    loop {
        let Ok(job) = queue.lock().map_err(|_| ()).and_then(|queue| queue.recv().map_err(|_| ())) else { return };
        match write_png(&folder.join(&job.file), job.width, job.height, &job.rgba) {
            Ok(()) => written.fetch_add(1, Ordering::Relaxed),
            Err(e) => {
                if failed.fetch_add(1, Ordering::Relaxed) == 0 {
                    let _ = writeln!(std::io::stderr(), "[textures] could not write {}: {e}", folder.join(&job.file).display());
                }
                0
            }
        };
    }
}

/// The names of the PNG files in a folder and the folders inside it, in small letters as the dump
/// names them: a paint program may have saved one as `.PNG`, which is the same file to Windows.
fn list(dir: &Path, depth: usize, out: &mut HashSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            if depth < 16 {
                list(&entry.path(), depth + 1, out);
            }
        } else if let Some(name) = entry.file_name().to_str().map(str::to_ascii_lowercase).filter(|name| name.ends_with(".png")) {
            out.insert(name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::community;

    fn wait_for(dumper: &Dumper, files: usize) {
        for _ in 0..500 {
            if dumper.counts().0 >= files {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("{} of {files} files written", dumper.counts().0);
    }

    #[test]
    fn a_picture_the_player_saved_in_capitals_is_not_written_over() {
        let dir = std::env::temp_dir().join(format!("sb4-dump-capitals-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mine = dir.join("tex1_2x2_m_0000000000001234_6.PNG");
        std::fs::write(&mine, "painted over").unwrap();
        let name = TextureName { width: 2, height: 2, mipmapped: true, texture: 0x1234, tlut: None, format: 6 };
        let dumper = Dumper::start(&dir).unwrap();
        dumper.texture(&name, 2, 2, 1, false, &[7; 16]);
        dumper.texture(&TextureName { texture: 0x5678, ..name }, 2, 2, 1, false, &[7; 16]);
        wait_for(&dumper, 1);
        assert_eq!(std::fs::read_to_string(&mine).unwrap(), "painted over");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_texture_is_written_once_under_its_dolphin_name() {
        let dir = std::env::temp_dir().join(format!("sb4-dump-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let name = TextureName { width: 2, height: 2, mipmapped: true, texture: 0x1234, tlut: None, format: 6 };
        let painted = TextureName { texture: 0x5678, ..name.clone() };
        // 2x2 and 1x1.
        let rgba: Vec<u8> = (0..20).collect();
        {
            let dumper = Dumper::start(&dir).unwrap();
            dumper.texture(&name, 2, 2, 2, false, &rgba);
            dumper.texture(&name, 2, 2, 2, false, &rgba);
            dumper.texture(&painted, 2, 2, 2, true, &rgba);
            wait_for(&dumper, 3);
            assert_eq!(dumper.counts(), (3, 0));
        }
        let read = |file: &str| community::read_png(&std::fs::read(dir.join(file)).unwrap()).unwrap();
        // The largest level alone for a plain texture; every level for a painted one.
        let plain = read("tex1_2x2_m_0000000000001234_6.png");
        assert_eq!((plain.width, plain.height, &plain.levels[0]), (2, 2, &rgba[..16].to_vec()));
        assert!(!dir.join("tex1_2x2_m_0000000000001234_6_mip1.png").exists());
        assert_eq!(read("tex1_2x2_m_0000000000005678_6_arb.png").levels[0], rgba[..16]);
        assert_eq!(read("tex1_2x2_m_0000000000005678_6_arb_mip1.png").levels[0], rgba[16..]);
        // Nothing is left half written.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        // A later run leaves what is there alone, wherever the maker moved it inside the folder.
        std::fs::create_dir_all(dir.join("sorted")).unwrap();
        std::fs::rename(dir.join("tex1_2x2_m_0000000000001234_6.png"), dir.join("sorted").join("tex1_2x2_m_0000000000001234_6.png")).unwrap();
        let dumper = Dumper::start(&dir).unwrap();
        assert_eq!(dumper.known(), 3);
        dumper.texture(&name, 2, 2, 2, false, &rgba);
        let other = TextureName { texture: 0x9999, ..name.clone() };
        dumper.texture(&other, 2, 2, 2, false, &rgba);
        wait_for(&dumper, 1);
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert_eq!(dumper.counts(), (1, 0));
        assert!(!dir.join("tex1_2x2_m_0000000000001234_6.png").exists());
        // What it wrote reads back as a pack's file would.
        let pack = community::Pack::scan(&dir);
        assert_eq!(pack.len(), 3);
        assert!(pack.find(&other).is_some() && pack.find(&painted).is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
