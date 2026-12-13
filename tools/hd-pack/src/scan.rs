//! Finds every texture in the game's files, once per distinct texture.

use sb4_assets::textures::{GameTexture, textures_in};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A distinct texture and every place it is stored.
pub struct Found {
    pub key: u64,
    pub texture: GameTexture,
    pub uses: Vec<String>,
}

/// The folder holding `sys/main.dol` and `files/`, given it, its `DATA` child or its `files`.
pub fn game_root(dir: &Path) -> Option<PathBuf> {
    let mut bases = vec![dir.to_path_buf(), dir.join("DATA")];
    if dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case("files")) {
        bases.extend(dir.parent().map(Path::to_path_buf));
    }
    bases.into_iter().find(|b| b.join("sys").join("main.dol").is_file() && b.join("files").is_dir())
}

pub fn key_of(t: &GameTexture) -> u64 {
    sb4_hd::texture_key(t.format, t.width, t.height, t.base_level(), t.palette.as_ref().map(|p| (p.format, p.entries.as_slice())))
}

fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        if path.is_dir() {
            walk(&path, root, out);
        } else {
            let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
            // Audio is the only large kind of file that holds no textures.
            if matches!(ext.as_str(), "aw" | "ast") {
                continue;
            }
            let rel = path.strip_prefix(root).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            out.push((rel, path));
        }
    }
}

/// Every distinct texture under `root/files`, in a stable order (by first file, then position).
pub fn scan(root: &Path) -> Vec<Found> {
    let files_dir = root.join("files");
    let mut files = Vec::new();
    walk(&files_dir, &files_dir, &mut files);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(32);
    let chunk = files.len().div_ceil(threads).max(1);
    let per_file: Vec<Vec<GameTexture>> = std::thread::scope(|s| {
        let handles: Vec<_> = files
            .chunks(chunk)
            .map(|part| {
                s.spawn(move || {
                    part.iter()
                        .map(|(rel, path)| std::fs::read(path).map(|bytes| textures_in(rel, bytes)).unwrap_or_default())
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    let mut found: Vec<Found> = Vec::new();
    let mut index: HashMap<u64, usize> = HashMap::new();
    for t in per_file.into_iter().flatten() {
        let key = key_of(&t);
        let place = format!("{} ({})", t.source, t.name);
        match index.get(&key) {
            Some(&i) => {
                let f = &mut found[i];
                f.uses.push(place);
                // Keep the copy with the most mip levels: the pack follows its chain.
                if t.levels > f.texture.levels {
                    f.texture = t;
                }
            }
            None => {
                index.insert(key, found.len());
                found.push(Found { key, texture: t, uses: vec![place] });
            }
        }
    }
    found
}
