//! Larger copies of the game's textures, from the HD texture pack and from the player's own
//! texture pack, read from disk and decoded on threads of their own, so a level's textures show
//! at once in their original form and become sharper as they arrive.

use sb4_gx::frame::HdCopy;
use sb4_hd::community::{Format, Pack, Picture};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

/// A copy that finished loading: `None` when its file could not be read.
pub struct Loaded {
    pub id: u64,
    pub picture: Option<Picture>,
    /// The size of the texture it is a copy of.
    pub original: (u32, u32),
}

struct Request {
    id: u64,
    copy: HdCopy,
    original: (u32, u32),
}

pub struct HdLoader {
    requests: Sender<Request>,
    finished: Receiver<Loaded>,
}

/// Threads reading the packs.
const THREADS: usize = 4;

impl HdLoader {
    /// Reads copies from the HD pack's folder `built` and from the player's own pack
    /// `community`, whichever a texture's copy is in. Without `bc` (a GPU that cannot sample
    /// block-compressed textures), compressed copies are decoded to RGBA8 first.
    pub fn new(built: Option<PathBuf>, community: Option<Arc<Pack>>, bc: bool) -> HdLoader {
        let (requests, queue) = channel::<Request>();
        let (done, finished) = channel();
        let queue = Arc::new(Mutex::new(queue));
        for i in 0..THREADS {
            let (queue, done, built, community) = (Arc::clone(&queue), done.clone(), built.clone(), community.clone());
            let spawned = std::thread::Builder::new().name(format!("hd-textures-{i}")).spawn(move || {
                loop {
                    let Ok(Request { id, copy, original }) = queue.lock().unwrap().recv() else { return };
                    let picture = load(built.as_deref(), community.as_deref(), copy, bc);
                    if done.send(Loaded { id, picture, original }).is_err() {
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

    /// Starts loading `copy` for texture `id`, which is `original` texels wide and high.
    pub fn request(&self, id: u64, copy: HdCopy, original: (u32, u32)) {
        let _ = self.requests.send(Request { id, copy, original });
    }

    /// The copies loaded since last asked.
    pub fn finished(&self) -> impl Iterator<Item = Loaded> + '_ {
        self.finished.try_iter()
    }
}

/// How many mip levels further up a copy's largest level is than the texture's own, in eighths
/// of a level: 16 for a copy four times the size, 8 for twice, 24 for eight times, 13 for three
/// times. Of a copy enlarged more one way than the other, the larger way counts, as it does
/// when the GPU picks a level.
pub fn lod_shift(original: (u32, u32), copy: (u32, u32)) -> i8 {
    let ratio = |copy: u32, original: u32| copy.max(1) as f32 / original.max(1) as f32;
    let scale = ratio(copy.0, original.0).max(ratio(copy.1, original.1));
    (scale.log2() * 8.0).round().clamp(-64.0, 64.0) as i8
}

fn load(built: Option<&Path>, community: Option<&Pack>, copy: HdCopy, bc: bool) -> Option<Picture> {
    let (picture, content) = match copy {
        HdCopy::Built(key) => {
            let path = built?.join(sb4_hd::file_name(key));
            let texture = std::fs::read(&path).ok().and_then(|bytes| sb4_hd::dds::read(&bytes));
            let Some(texture) = texture else {
                eprintln!("[hd] could not read {}", path.display());
                return None;
            };
            (Picture::from(texture), Some(key))
        }
        HdCopy::Community { file, content } => {
            let pack = community?;
            match pack.load(file) {
                Ok(picture) => (picture, content),
                Err(why) => {
                    let path = pack.file(file).map(|f| f.path.display().to_string()).unwrap_or_default();
                    eprintln!("[textures] {path} is not used: {why}");
                    // A picture that cannot be read is as good as not in the pack: the texture
                    // keeps the built pack's copy, when that has one.
                    let copy = content.zip(built).map(|(key, built)| built.join(sb4_hd::file_name(key)));
                    let texture = copy.and_then(|path| std::fs::read(path).ok()).and_then(|bytes| sb4_hd::dds::read(&bytes))?;
                    (Picture::from(texture), content)
                }
            }
        }
    };
    // A texture that shows buttons has the buttons of the controller in use painted on it.
    let picture = match (crate::prompts::current(), content) {
        (Some(prompts), Some(key)) => crate::prompts::repaint_hd(prompts.as_ref(), key, picture),
        _ => picture,
    };
    if picture.format == Format::Rgba8 || bc {
        return Some(picture);
    }
    picture.into_rgba()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_of_any_size_says_how_many_levels_it_adds() {
        assert_eq!(lod_shift((64, 64), (256, 256)), 16);
        assert_eq!(lod_shift((64, 64), (128, 128)), 8);
        assert_eq!(lod_shift((64, 32), (512, 256)), 24);
        assert_eq!(lod_shift((64, 64), (192, 192)), 13);
        assert_eq!(lod_shift((64, 64), (64, 64)), 0);
        // Enlarged more one way than the other: the larger way counts.
        assert_eq!(lod_shift((64, 64), (128, 256)), 16);
        // A copy that is smaller takes levels away.
        assert_eq!(lod_shift((64, 64), (32, 32)), -8);
    }

    #[test]
    fn copies_come_from_the_pack_they_are_in() {
        let dir = std::env::temp_dir().join(format!("sb4-hd-loader-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (built, theirs) = (dir.join("built"), dir.join("theirs"));
        std::fs::create_dir_all(&built).unwrap();
        std::fs::create_dir_all(&theirs).unwrap();
        // The built pack's copy of texture 7: a BC7 file with one block a level.
        let copy = sb4_hd::dds::Texture { format: sb4_hd::dds::Format::Bc7, width: 4, height: 4, levels: vec![vec![0; 16], vec![0; 16], vec![0; 16]] };
        std::fs::write(built.join(sb4_hd::file_name(7)), sb4_hd::dds::write(&copy)).unwrap();
        // The player's pack: one 2x2 PNG.
        sb4_hd::community::write_png(&theirs.join("tex1_1x1_0000000000000001_6.png"), 2, 2, &[50; 16]).unwrap();
        let pack = Pack::scan(&theirs);
        assert_eq!(pack.len(), 1);
        let from_built = load(Some(&built), Some(&pack), HdCopy::Built(7), true).unwrap();
        assert_eq!((from_built.format, from_built.width, from_built.levels.len()), (Format::Bc7, 4, 3));
        // A GPU without block compression gets it decoded.
        assert_eq!(load(Some(&built), None, HdCopy::Built(7), false).unwrap().format, Format::Rgba8);
        let from_theirs = load(None, Some(&pack), HdCopy::Community { file: 0, content: None }, true).unwrap();
        assert_eq!((from_theirs.format, from_theirs.width, from_theirs.levels.len()), (Format::Rgba8, 2, 2));
        assert_eq!(from_theirs.levels[1], [50; 4]);
        // A picture of the player's that cannot be read gives way to the built pack's copy.
        std::fs::write(theirs.join("tex1_1x1_0000000000000002_6.png"), b"not a picture").unwrap();
        let pack = Pack::scan(&theirs);
        let broken = pack.find(&sb4_hd::dolphin::TextureName { width: 1, height: 1, mipmapped: false, texture: 2, tlut: None, format: 6 }).unwrap();
        let fallen_back = load(Some(&built), Some(&pack), HdCopy::Community { file: broken, content: Some(7) }, true).unwrap();
        assert_eq!((fallen_back.format, fallen_back.width), (Format::Bc7, 4));
        assert!(load(Some(&built), Some(&pack), HdCopy::Community { file: broken, content: Some(8) }, true).is_none());
        assert!(load(None, Some(&pack), HdCopy::Community { file: broken, content: Some(7) }, true).is_none());
        // What is not there leaves the original in place.
        assert!(load(Some(&built), Some(&pack), HdCopy::Built(8), true).is_none());
        assert!(load(Some(&built), Some(&pack), HdCopy::Community { file: 5, content: None }, true).is_none());
        assert!(load(None, None, HdCopy::Built(7), true).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
