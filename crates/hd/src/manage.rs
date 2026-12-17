//! Looking after the HD texture pack of a checkout: what is there, what making it takes, and
//! taking it away again.
//!
//! The launcher's rows read [`inspect`] and [`takes`] to say what is there and what a build asks
//! of the PC before it starts, and [`uninstall`] removes the pack. Everything here stays inside
//! `hd/` of the checkout and never goes through a link: a folder of the player's own (their
//! texture pack, their texture dumps) is nowhere near it, and a link in `hd/` is taken away as a
//! link, never followed.

use crate::choices::{Choices, Part};
use std::path::{Path, PathBuf};

/// The room the pack takes on the drive when it is whole, in gigabytes (`sb4 build` asks for it
/// too).
pub const PACK_ROOM_GB: f64 = 4.0;

/// The recipe the pack builder makes a pack with now (`RECIPE` of `sb4-hd-pack`, which has a
/// test that the two are the same). A finished pack of another recipe is still used by the game,
/// and is offered to be made again.
pub const PACK_RECIPE: u32 = 8;

/// The models a pack is made with, as `hd/models` holds them, with the size of each file (the
/// builder has the table of where each is fetched from and its checksum, and a test that these
/// are the files it uses).
pub const MODELS: &[(&str, u64)] =
    &[("4x-PBRify_UpscalerV4.safetensors", 139_793_020), ("4xHDcube3_500k.pth", 67_020_101), ("4xHDcube-Alpha.pth", 2_500_870), ("4xHDcubeDigital-A.pth", 67_020_037)];

/// The models' folder of a checkout: `<checkout>/hd/models`.
pub fn models_dir_in_checkout(checkout: &Path) -> PathBuf {
    checkout.join("hd").join("models")
}

/// The file the builder keeps how far it has got in, beside the pack's folder (not in it, as
/// the folder is renamed into place when it is finished). `pack` is the pack's folder or the
/// `.next` one beside it.
pub fn progress_file(pack: &Path) -> PathBuf {
    let name = pack.file_name().unwrap_or_default().to_string_lossy();
    let base = name.strip_suffix(".next").map_or_else(|| pack.to_path_buf(), |base| pack.with_file_name(base));
    crate::sibling(&base, "progress")
}

/// How far a build has got: textures done of all the textures there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub of: usize,
}

impl Progress {
    pub fn parse(text: &str) -> Option<Progress> {
        let (mut done, mut of) = (None, None);
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            match key.trim() {
                "done" => done = value.trim().parse().ok(),
                "of" => of = value.trim().parse().ok(),
                _ => {}
            }
        }
        Some(Progress { done: done?, of: of? })
    }

    pub fn to_text(self) -> String {
        format!("done = {}\nof = {}\n", self.done, self.of)
    }
}

/// Keeps how far the build has got, whole or not at all. A failure to keep it is not the build's
/// to stop for.
pub fn write_progress(pack: &Path, progress: Progress) {
    let path = progress_file(pack);
    let part = crate::sibling(&path, "part");
    if std::fs::write(&part, progress.to_text()).and_then(|()| std::fs::rename(&part, &path)).is_err() {
        let _ = std::fs::remove_file(&part);
    }
}

/// How far the last build got, when it says.
pub fn read_progress(pack: &Path) -> Option<Progress> {
    Progress::parse(&std::fs::read_to_string(progress_file(pack)).ok()?)
}

/// A finished pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finished {
    pub textures: usize,
    pub bytes: u64,
    /// The recipe it was made with, as its `build.txt` says.
    pub recipe: Option<u32>,
}

impl Finished {
    /// Made the way the builder makes a pack now.
    pub fn up_to_date(&self) -> bool {
        self.recipe == Some(PACK_RECIPE)
    }
}

/// A pack that was begun and not finished (broken off, or still being made).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Partial {
    /// How far it got, when the builder said.
    pub progress: Option<Progress>,
    pub bytes: u64,
    /// Made by another version of the program: it is made again from the start.
    pub stale: bool,
}

/// What of the pack is in a checkout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inspection {
    pub finished: Option<Finished>,
    /// A pack begun: beside the finished one when there is one (it stays in use until the new
    /// one is whole), else in the pack's place.
    pub partial: Option<Partial>,
    /// The models the builder fetched, and how many bytes they are.
    pub models_bytes: u64,
}

impl Inspection {
    /// Nothing of a pack is there.
    pub fn is_absent(&self) -> bool {
        self.finished.is_none() && self.partial.is_none()
    }

    /// What taking the pack away would free, without the models.
    pub fn pack_bytes(&self) -> u64 {
        self.finished.as_ref().map_or(0, |f| f.bytes) + self.partial.as_ref().map_or(0, |p| p.bytes)
    }
}

/// The recipe a pack folder's `build.txt` names.
pub fn recipe_of(pack: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(pack.join(crate::BUILD_NOTE)).ok()?;
    text.lines().find_map(|line| line.strip_prefix("recipe = ")?.trim().parse().ok())
}

/// How many picture files a folder holds, and how many bytes the files the builder made in it
/// are (the player's own files there are not the pack's). Links are not followed.
pub fn measure(dir: &Path) -> (usize, u64) {
    let (mut files, mut bytes) = (0, 0);
    let Ok(entries) = std::fs::read_dir(dir) else { return (0, 0) };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().is_ok_and(|kind| kind.is_file()) && is_builders(&name) {
            files += usize::from(name.ends_with(".dds"));
            bytes += entry.metadata().map_or(0, |m| m.len());
        }
    }
    (files, bytes)
}

/// Whether a folder holds anything a build made (pictures, or the builder's own note).
fn begun(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|mut entries| entries.any(|e| e.is_ok_and(|e| is_builders(&e.file_name().to_string_lossy()))))
}

/// What of the pack is in a checkout: the finished one, a begun one, and the models. Reads the
/// folder's files, so it is for a thread of its own.
pub fn inspect(checkout: &Path) -> Inspection {
    let pack = crate::pack_dir_in_checkout(checkout);
    let next = crate::sibling(&pack, "next");
    let finished = crate::read_manifest(&pack).map(|manifest| Finished { textures: manifest.textures, bytes: measure(&pack).1, recipe: recipe_of(&pack) });
    // A new pack is made beside a finished one; with none, the begun one is in the pack's place.
    let beginning = if finished.is_some() { next } else { pack.clone() };
    let partial = begun(&beginning).then(|| {
        let manifest_of_other_version = finished.is_none() && beginning.join(crate::MANIFEST).is_file();
        Partial { progress: read_progress(&pack), bytes: measure(&beginning).1, stale: manifest_of_other_version }
    });
    let models = models_dir_in_checkout(checkout);
    let models_bytes = MODELS.iter().filter_map(|(file, _)| std::fs::symlink_metadata(models.join(file)).ok()).filter(|m| m.is_file()).map(|m| m.len()).sum();
    Inspection { finished, partial, models_bytes }
}

/// What making the pack asks of the PC.
#[derive(Clone, Debug, PartialEq)]
pub struct Takes {
    /// The room the drive must have free, in gigabytes: the pack, less what a begun one holds
    /// already.
    pub room_gb: f64,
    /// The models that are not on the drive yet: file and bytes. They are downloaded.
    pub downloads: Vec<(&'static str, u64)>,
}

impl Takes {
    pub fn download_bytes(&self) -> u64 {
        self.downloads.iter().map(|(_, bytes)| bytes).sum()
    }
}

/// What making (or finishing) the pack takes, given what is there.
pub fn takes(checkout: &Path, there: &Inspection) -> Takes {
    let models = models_dir_in_checkout(checkout);
    let downloads: Vec<(&'static str, u64)> =
        MODELS.iter().filter(|(file, size)| !std::fs::metadata(models.join(file)).is_ok_and(|m| m.is_file() && m.len() == *size)).copied().collect();
    let held = there.partial.as_ref().map_or(0.0, |p| p.bytes as f64 / 1e9);
    let download_gb = downloads.iter().map(|(_, bytes)| *bytes as f64).sum::<f64>() / 1e9;
    Takes { room_gb: (PACK_ROOM_GB - held).max(0.2) + download_gb, downloads }
}

/// What taking the pack away did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Removed {
    /// Bytes freed: the pack, what was left of an unfinished one, and the models when asked.
    pub bytes: u64,
    /// Of those, the models'.
    pub models_bytes: u64,
    /// Files that could not be deleted now because a program has them open (the game, say). The
    /// pack no longer counts as one; they go with the next removal or the next build.
    pub left_in_use: usize,
    /// Why the choice that updates keep it away could not be kept, when so.
    pub choice_error: Option<String>,
}

/// The folders a removal takes, in `hd/`: the pack, a pack being made beside it, one being put in
/// its place, one set aside by an earlier removal.
fn pack_folders(checkout: &Path) -> Vec<PathBuf> {
    let pack = crate::pack_dir_in_checkout(checkout);
    ["removing", "next", "old"].iter().map(|suffix| crate::sibling(&pack, suffix)).chain([pack.clone()]).collect()
}

/// Deletes one file, even a read-only one; false when it could not be. A program that looks
/// at a file for a moment (the game reading a texture, a virus scanner) can make a delete fail
/// once, so a few more tries are made.
fn delete_file(path: &Path) -> bool {
    for attempt in 0..4 {
        match std::fs::remove_file(path) {
            Ok(()) => return true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return true,
            Err(_) => {}
        }
        if let Ok(meta) = std::fs::metadata(path) {
            let mut permissions = meta.permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            let _ = std::fs::set_permissions(path, permissions);
        }
        if attempt < 3 {
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
    }
    false
}

/// Takes away a link as a link: what it points at is not touched. A link to a folder is a folder
/// to Windows' `remove_dir` and a file to Unix's `remove_file`; either is tried.
fn delete_link(path: &Path) -> bool {
    std::fs::remove_file(path).is_ok() || std::fs::remove_dir(path).is_ok()
}

/// The name of the list the builder keeps of how each copy was made, in the pack's folder.
pub const MADE_NOTE: &str = "made.txt";

/// Whether a file in the pack's folder is one the builder makes: a copy (a sixteen-digit key and
/// `.dds`, with `.tmp` while it is written), the marker beside one (`.original`), and its three
/// notes. Anything else there is the player's own and stays, as the builder itself leaves it.
fn is_builders(name: &str) -> bool {
    let keyed = |stem: &str| stem.len() == 16 && stem.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    let stem = name.strip_suffix(".dds.tmp").or_else(|| name.strip_suffix(".dds")).or_else(|| name.strip_suffix(".original"));
    stem.is_some_and(keyed) || [crate::MANIFEST, crate::BUILD_NOTE, MADE_NOTE].contains(&name)
}

/// Deletes the files the builder made in `dir` (a folder of the pack's has no folders in it, and
/// a link or a folder in it is the player's), counting the bytes freed and the files that stay.
fn delete_below(dir: &Path, freed: &mut u64, stuck: &mut usize) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) || !is_builders(&entry.file_name().to_string_lossy()) {
            continue;
        }
        let size = entry.metadata().map_or(0, |m| m.len());
        if delete_file(&path) {
            *freed += size;
        } else {
            *stuck += 1;
        }
    }
}

/// Whether everything in `dir` is the builder's, so that the folder can be moved as a whole.
fn only_builders(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| entries.flatten().all(|e| e.file_type().is_ok_and(|kind| kind.is_file()) && is_builders(&e.file_name().to_string_lossy())))
}

/// Removes a folder of the pack's: first what makes it a finished pack (its manifest), so that
/// it stops being used at once even if files in it are held open, then the folder is moved out
/// of the pack's place when it can be, then every file. Returns the bytes freed and the files
/// left.
fn remove_pack_folder(dir: &Path) -> (u64, usize) {
    let Ok(meta) = std::fs::symlink_metadata(dir) else { return (0, 0) };
    if meta.file_type().is_symlink() {
        return (0, usize::from(!delete_link(dir)));
    }
    if !meta.is_dir() {
        return (0, usize::from(!delete_file(dir)));
    }
    let _ = std::fs::remove_file(dir.join(crate::MANIFEST));
    let _ = std::fs::remove_file(dir.join(crate::BUILD_NOTE));
    // Out of the way of the game and of a build, which look at the pack's own name (only a folder
    // with nothing of the player's in it: that stays where it is).
    let gone = if dir.extension().is_some_and(|e| e == "removing") { dir.to_path_buf() } else { crate::sibling(dir, "removing") };
    let target = if gone == dir || (only_builders(dir) && !gone.exists() && std::fs::rename(dir, &gone).is_ok()) { gone } else { dir.to_path_buf() };
    let (mut freed, mut stuck) = (0, 0);
    delete_below(&target, &mut freed, &mut stuck);
    // (Only when empty: a folder with the player's files in it stays.)
    if stuck == 0 {
        let _ = std::fs::remove_dir(&target);
    }
    (freed, stuck)
}

/// Removes what was set aside by an earlier removal, and could not go then.
pub fn sweep(checkout: &Path) {
    let Ok(entries) = std::fs::read_dir(checkout.join("hd")) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("pack.") && name.ends_with(".removing") {
            remove_pack_folder(&entry.path());
        }
    }
}

/// Takes the pack away: the finished one, what is left of an unfinished one, and with `models`
/// the models too (only the files the builder fetches; anything else in `hd/models` is left).
/// Sets the choice so that an update does not make the pack again. Nothing outside `hd/` of the
/// checkout is touched, and a link in it is removed, not followed.
///
/// A file a program has open (the game reading its textures) is not a reason to stop: the pack
/// stops counting as a pack first, and what could not be deleted is counted in the answer.
/// Fails, changing nothing, while a build holds the pack's lock.
pub fn uninstall(checkout: &Path, models: bool) -> Result<Removed, String> {
    let hd = checkout.join("hd");
    match std::fs::symlink_metadata(&hd) {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
        Ok(_) => return Err(format!("{} is not a plain folder, so nothing in it is removed", hd.display())),
        Err(_) => return Ok(Removed::default()),
    }
    let pack = crate::pack_dir_in_checkout(checkout);
    // A build at work holds the lock for as long as it runs; nothing is removed under it. (Made
    // here when it is not there yet, so that a build that starts meanwhile finds it held.)
    let lock_path = crate::sibling(&pack, "lock");
    let lock = match std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(&lock_path) {
        Ok(file) => match file.try_lock() {
            Ok(()) => Some(file),
            Err(std::fs::TryLockError::WouldBlock) => return Err("A build of the HD texture pack is at work. Stop it first.".to_string()),
            Err(std::fs::TryLockError::Error(_)) => None,
        },
        Err(_) => None,
    };
    let mut removed = Removed::default();
    // The choice first, so that an update that starts meanwhile does not make the pack again.
    let mut choices = Choices::read(checkout);
    choices.set(Part::Hd, false);
    removed.choice_error = choices.write(checkout).err().map(|e| format!("Could not keep the choice in {}: {e}", Choices::path(checkout).display()));
    for folder in pack_folders(checkout) {
        let (freed, stuck) = remove_pack_folder(&folder);
        removed.bytes += freed;
        removed.left_in_use += stuck;
    }
    let _ = std::fs::remove_file(progress_file(&pack));
    if models {
        let dir = models_dir_in_checkout(checkout);
        let mut stuck = 0;
        for (file, _) in MODELS {
            for name in [file.to_string(), format!("{file}.part")] {
                let path = dir.join(&name);
                let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
                if meta.file_type().is_symlink() {
                    stuck += usize::from(!delete_link(&path));
                } else if meta.is_file() {
                    if delete_file(&path) {
                        removed.models_bytes += meta.len();
                    } else {
                        stuck += 1;
                    }
                }
            }
        }
        removed.bytes += removed.models_bytes;
        removed.left_in_use += stuck;
        // (Only when nothing else is in it.)
        let _ = std::fs::remove_dir(&dir);
    }
    drop(lock);
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checkout(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sb4-manage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("hd")).unwrap();
        dir
    }

    /// A link to a folder: a symbolic link, or on Windows, where making one may need a privilege,
    /// a junction. False where neither can be made.
    fn link(at: &Path, to: &Path) -> bool {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(to, at).is_ok();
        #[cfg(windows)]
        return std::os::windows::fs::symlink_dir(to, at).is_ok()
            || std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(at).arg(to).output().is_ok_and(|out| out.status.success());
    }

    fn finished_pack(dir: &Path, files: usize, recipe: u32) {
        std::fs::create_dir_all(dir).unwrap();
        for i in 0..files {
            std::fs::write(dir.join(crate::file_name(i as u64)), vec![0u8; 1000]).unwrap();
        }
        std::fs::write(dir.join(crate::BUILD_NOTE), format!("version = {}\nrecipe = {recipe}\n", crate::PACK_VERSION)).unwrap();
        std::fs::write(dir.join(crate::MANIFEST), crate::Manifest { version: crate::PACK_VERSION, model: "m".into(), textures: files }.to_text()).unwrap();
    }

    #[test]
    fn what_is_there_is_told_from_the_folders() {
        let dir = checkout("inspect");
        let pack = crate::pack_dir_in_checkout(&dir);
        assert!(inspect(&dir).is_absent());
        // Begun in the pack's place.
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(pack.join(crate::file_name(1)), vec![0u8; 500]).unwrap();
        write_progress(&pack, Progress { done: 7, of: 40 });
        let there = inspect(&dir);
        assert_eq!(there.finished, None);
        assert_eq!(there.partial, Some(Partial { progress: Some(Progress { done: 7, of: 40 }), bytes: 500, stale: false }));
        // Finished, of an older recipe.
        std::fs::remove_dir_all(&pack).unwrap();
        finished_pack(&pack, 3, 7);
        let there = inspect(&dir);
        let finished = there.finished.clone().unwrap();
        assert_eq!((finished.textures, finished.recipe, finished.up_to_date()), (3, Some(7), false));
        assert!(finished.bytes >= 3000);
        assert_eq!(there.partial, None);
        // A new one begun beside it.
        let next = crate::sibling(&pack, "next");
        std::fs::create_dir_all(&next).unwrap();
        std::fs::write(next.join(crate::BUILD_NOTE), b"x").unwrap();
        assert!(inspect(&dir).partial.is_some() && inspect(&dir).finished.is_some());
        // A pack of another layout is not a finished one.
        std::fs::remove_dir_all(&next).unwrap();
        std::fs::write(pack.join(crate::MANIFEST), "version = 1\nmodel = \"m\"\ntextures = 3\n").unwrap();
        let there = inspect(&dir);
        assert_eq!(there.finished, None);
        assert!(there.partial.is_some_and(|p| p.stale));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn making_it_takes_the_room_and_the_models_that_are_not_there() {
        let dir = checkout("takes");
        let empty = inspect(&dir);
        let all = takes(&dir, &empty);
        assert_eq!(all.downloads.len(), MODELS.len());
        assert_eq!(all.download_bytes(), MODELS.iter().map(|(_, bytes)| bytes).sum::<u64>());
        assert!(all.room_gb > PACK_ROOM_GB);
        // A model that is there whole is not fetched again; a cut-off one is.
        let models = models_dir_in_checkout(&dir);
        std::fs::create_dir_all(&models).unwrap();
        std::fs::write(models.join(MODELS[2].0), vec![0u8; MODELS[2].1 as usize]).unwrap();
        std::fs::write(models.join(MODELS[0].0), b"cut off").unwrap();
        let some = takes(&dir, &inspect(&dir));
        assert_eq!(some.downloads.len(), MODELS.len() - 1);
        assert!(some.downloads.iter().all(|(file, _)| *file != MODELS[2].0));
        assert!(some.room_gb < all.room_gb);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn taking_it_away_leaves_the_players_own_things_and_the_other_kits() {
        let dir = checkout("uninstall");
        let pack = crate::pack_dir_in_checkout(&dir);
        finished_pack(&pack, 4, 8);
        let next = crate::sibling(&pack, "next");
        std::fs::create_dir_all(&next).unwrap();
        std::fs::write(next.join(crate::file_name(9)), vec![0u8; 100]).unwrap();
        std::fs::write(next.join(crate::BUILD_NOTE), b"x").unwrap();
        write_progress(&pack, Progress { done: 1, of: 2 });
        let kits = dir.join("hd").join("kits").join("fsr");
        std::fs::create_dir_all(&kits).unwrap();
        std::fs::write(kits.join("kit.txt"), b"x").unwrap();
        let models = models_dir_in_checkout(&dir);
        std::fs::create_dir_all(&models).unwrap();
        std::fs::write(models.join(MODELS[2].0), vec![0u8; 10]).unwrap();
        std::fs::write(models.join("mine.pth"), b"a model of the player's").unwrap();
        // Their own folders, beside the checkout's hd/ (never inside it).
        let theirs = dir.join("textures");
        std::fs::create_dir_all(&theirs).unwrap();
        std::fs::write(theirs.join("tex1_64x64_abc_9.png"), b"x").unwrap();
        let mut choices = Choices::default();
        choices.set(Part::Hd, true);
        choices.set(Part::Fsr, true);
        choices.write(&dir).unwrap();

        let removed = uninstall(&dir, false).unwrap();
        assert_eq!(removed.left_in_use, 0);
        assert!(removed.bytes >= 4100, "{removed:?}");
        assert!(inspect(&dir).is_absent());
        assert!(!pack.exists() && !next.exists() && !progress_file(&pack).exists());
        assert!(!crate::sibling(&pack, "removing").exists());
        assert!(models.join(MODELS[2].0).is_file(), "the models stay unless asked");
        assert!(kits.join("kit.txt").is_file() && theirs.join("tex1_64x64_abc_9.png").is_file());
        let after = Choices::read(&dir);
        assert_eq!((after.hd, after.fsr), (Some(false), Some(true)), "updates are told not to bring it back; the rest is as it was");

        // With the models: only the files the builder fetches.
        let removed = uninstall(&dir, true).unwrap();
        assert_eq!(removed.models_bytes, 10);
        assert!(!models.join(MODELS[2].0).exists());
        assert!(models.join("mine.pth").is_file());
        // Nothing to remove is not an error.
        assert_eq!(uninstall(&dir, true).unwrap().bytes, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_link_is_taken_away_as_a_link_and_never_followed() {
        let dir = checkout("link");
        let elsewhere = std::env::temp_dir().join(format!("sb4-manage-elsewhere-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&elsewhere);
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("keep.txt"), b"mine").unwrap();
        let pack = crate::pack_dir_in_checkout(&dir);
        let linked = link(&pack, &elsewhere);
        if linked {
            let removed = uninstall(&dir, false).unwrap();
            assert_eq!(removed.bytes, 0);
            assert!(!pack.exists());
            assert!(elsewhere.join("keep.txt").is_file(), "what the link pointed at is untouched");
        }
        // A link inside the pack is not the builder's: it and what it points at stay.
        finished_pack(&pack, 1, 8);
        let linked = link(&pack.join("inner"), &elsewhere);
        uninstall(&dir, false).unwrap();
        assert!(inspect(&dir).is_absent());
        if linked {
            assert!(elsewhere.join("keep.txt").is_file() && pack.join("inner").exists());
            let _ = std::fs::remove_dir(pack.join("inner"));
        }
        let _ = std::fs::remove_dir_all(&pack);
        // hd/ itself a link: nothing is removed through it.
        let _ = std::fs::remove_dir_all(dir.join("hd"));
        let linked = link(&dir.join("hd"), &elsewhere);
        if linked {
            assert!(uninstall(&dir, true).is_err());
            assert!(elsewhere.join("keep.txt").is_file());
            let _ = std::fs::remove_dir(dir.join("hd"));
        }
        let _ = std::fs::remove_dir_all(&elsewhere);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file another program holds open so that it cannot be deleted (the game does not: it
    /// reads a texture and lets go, in the way that allows deleting): the pack stops counting as
    /// one all the same, the file is counted, and a second removal takes it when it is let go.
    #[cfg(windows)]
    #[test]
    fn a_file_held_open_is_left_and_counted_and_the_pack_stops_counting_at_once() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = checkout("held");
        let pack = crate::pack_dir_in_checkout(&dir);
        finished_pack(&pack, 3, 8);
        let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(pack.join(crate::file_name(1))).unwrap();
        let removed = uninstall(&dir, false).unwrap();
        assert_eq!(removed.left_in_use, 1, "{removed:?}");
        assert!(!crate::is_complete(&pack) && inspect(&dir).finished.is_none(), "it no longer counts as a pack");
        drop(held);
        let removed = uninstall(&dir, false).unwrap();
        assert_eq!(removed.left_in_use, 0);
        assert!(inspect(&dir).is_absent());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file opened the way the game opens its textures does not stop the delete.
    #[cfg(windows)]
    #[test]
    fn a_file_the_game_is_reading_does_not_stop_the_removal() {
        let dir = checkout("reading");
        let pack = crate::pack_dir_in_checkout(&dir);
        finished_pack(&pack, 3, 8);
        let reading = std::fs::File::open(pack.join(crate::file_name(1))).unwrap();
        let removed = uninstall(&dir, false).unwrap();
        assert_eq!(removed.left_in_use, 0, "{removed:?}");
        assert!(!crate::is_complete(&pack));
        drop(reading);
        sweep(&dir);
        assert!(inspect(&dir).is_absent());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Only what the builder made goes, also from a pack folder the player has put their own
    /// files in; the folder stays where it is, and a later sweep does not take them either.
    #[test]
    fn the_players_own_files_in_the_pack_folder_stay() {
        let dir = checkout("own");
        let pack = crate::pack_dir_in_checkout(&dir);
        finished_pack(&pack, 3, 8);
        std::fs::write(pack.join("made.txt"), b"x").unwrap();
        std::fs::write(pack.join(format!("{}.original", &crate::file_name(2)[..16])), b"x").unwrap();
        let own = ["notes.txt", "tex1_64x64_abc_9.dds", "0123456789abcdef.png", "0123456789abcdeg.dds"];
        for name in own {
            std::fs::write(pack.join(name), b"mine").unwrap();
        }
        std::fs::create_dir_all(pack.join("mine")).unwrap();
        std::fs::write(pack.join("mine").join("a.dds"), b"mine").unwrap();
        let removed = uninstall(&dir, false).unwrap();
        assert_eq!(removed.left_in_use, 0);
        let left: Vec<String> = std::fs::read_dir(&pack).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left.len(), own.len() + 1, "{left:?}");
        assert!(own.iter().all(|name| pack.join(name).is_file()) && pack.join("mine").join("a.dds").is_file());
        assert!(!crate::sibling(&pack, "removing").exists(), "their files are not moved either");
        assert!(inspect(&dir).is_absent() && !crate::is_complete(&pack));
        sweep(&dir);
        assert!(pack.join("notes.txt").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Files that are read-only go, and a path past the 260 characters old Windows programs stop at
    /// is no hindrance.
    #[test]
    fn read_only_files_and_long_paths_are_no_hindrance() {
        let mut dir = checkout("long");
        for _ in 0..4 {
            dir = dir.join("a-folder-with-a-rather-long-name-to-pass-two-hundred-and-sixty-characters");
        }
        std::fs::create_dir_all(dir.join("hd")).unwrap();
        let pack = crate::pack_dir_in_checkout(&dir);
        finished_pack(&pack, 3, 8);
        for i in 0..2 {
            let path = pack.join(crate::file_name(i));
            let mut permissions = std::fs::metadata(&path).unwrap().permissions();
            permissions.set_readonly(true);
            std::fs::set_permissions(&path, permissions).unwrap();
        }
        assert!(pack.join(crate::file_name(0)).to_string_lossy().len() > 260);
        let removed = uninstall(&dir, false).unwrap();
        assert_eq!((removed.left_in_use, removed.bytes >= 3000), (0, true), "{removed:?}");
        assert!(inspect(&dir).is_absent() && !pack.exists());
        let mut top = dir.clone();
        for _ in 0..4 {
            top = top.parent().unwrap().to_path_buf();
        }
        let _ = std::fs::remove_dir_all(&top);
    }

    #[test]
    fn a_build_at_work_is_not_taken_from_under() {
        let dir = checkout("locked");
        let pack = crate::pack_dir_in_checkout(&dir);
        finished_pack(&pack, 2, 8);
        let lock = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(crate::sibling(&pack, "lock")).unwrap();
        lock.try_lock().unwrap();
        assert!(uninstall(&dir, true).unwrap_err().contains("at work"));
        assert!(crate::is_complete(&pack), "nothing was changed");
        drop(lock);
        assert!(uninstall(&dir, false).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn progress_is_kept_beside_the_pack_whichever_folder_is_named() {
        let pack = Path::new("/x/hd/pack");
        assert_eq!(progress_file(pack), Path::new("/x/hd/pack.progress"));
        assert_eq!(progress_file(&crate::sibling(pack, "next")), Path::new("/x/hd/pack.progress"));
        assert_eq!(Progress::parse("done = 3\nof = 9\n"), Some(Progress { done: 3, of: 9 }));
        assert_eq!(Progress::parse("done = 3\n"), None);
    }
}
