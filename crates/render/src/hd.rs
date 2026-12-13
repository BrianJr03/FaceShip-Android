//! The HD texture pack's copies, read from disk and decoded on threads of their own, so a
//! level's textures show at once in their original form and become sharper as they arrive.

use sb4_hd::dds::{self, Format, Texture};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

/// A copy that finished loading: `None` when its file could not be read.
pub struct Loaded {
    pub id: u64,
    pub texture: Option<Texture>,
}

pub struct HdLoader {
    requests: Sender<(u64, u64)>,
    finished: Receiver<Loaded>,
}

/// Threads reading the pack.
const THREADS: usize = 4;

impl HdLoader {
    /// Reads copies from the pack folder `pack`. Without `bc7` (a GPU that cannot sample BC7),
    /// the copies are decoded to RGBA8 first.
    pub fn new(pack: PathBuf, bc7: bool) -> HdLoader {
        let (requests, queue) = channel::<(u64, u64)>();
        let (done, finished) = channel();
        let queue = Arc::new(Mutex::new(queue));
        for i in 0..THREADS {
            let (queue, done, pack) = (Arc::clone(&queue), done.clone(), pack.clone());
            let spawned = std::thread::Builder::new().name(format!("hd-textures-{i}")).spawn(move || {
                loop {
                    let Ok((id, key)) = queue.lock().unwrap().recv() else { return };
                    let texture = load(&pack, key, bc7);
                    if done.send(Loaded { id, texture }).is_err() {
                        return;
                    }
                }
            });
            if spawned.is_err() {
                eprintln!("[hd] could not start a texture loading thread");
            }
        }
        HdLoader { requests, finished }
    }

    /// Starts loading the copy stored under `key` for texture `id`.
    pub fn request(&self, id: u64, key: u64) {
        let _ = self.requests.send((id, key));
    }

    /// The copies loaded since last asked.
    pub fn finished(&self) -> impl Iterator<Item = Loaded> + '_ {
        self.finished.try_iter()
    }
}

fn load(pack: &std::path::Path, key: u64, bc7: bool) -> Option<Texture> {
    let path = pack.join(sb4_hd::file_name(key));
    let texture = std::fs::read(&path).ok().and_then(|bytes| dds::read(&bytes));
    let Some(texture) = texture else {
        eprintln!("[hd] could not read {}", path.display());
        return None;
    };
    // A texture that shows buttons has the buttons of the controller in use painted on it.
    let texture = match crate::prompts::current() {
        Some(prompts) => crate::prompts::repaint_hd(prompts.as_ref(), key, texture),
        None => texture,
    };
    if texture.format == Format::Rgba8 || bc7 {
        return Some(texture);
    }
    let levels = (0..texture.levels.len()).map(|l| dds::level_rgba(&texture, l)).collect::<Option<Vec<_>>>()?;
    Some(Texture { format: Format::Rgba8, levels, ..texture })
}
