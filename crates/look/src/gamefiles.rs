//! Finding and checking the player's game files: the disc image, the key file, and an extracted
//! game folder.

use sb4_settings::{GAME_ID, GameSettings};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The result of checking one path, with the sentence shown next to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Check {
    /// Nothing chosen yet.
    Empty,
    /// A neutral remark: neither good nor bad.
    Note(String),
    Good(String),
    /// Usable, but something is worth knowing.
    Warn(String),
    Bad(String),
}

impl Check {
    pub fn is_usable(&self) -> bool {
        matches!(self, Check::Good(_) | Check::Warn(_))
    }

    pub fn message(&self) -> &str {
        match self {
            Check::Empty => "Not set",
            Check::Note(m) | Check::Good(m) | Check::Warn(m) | Check::Bad(m) => m,
        }
    }
}

/// What the first bytes of a disc image say about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscHeader {
    /// The six-character game ID.
    pub id: String,
    /// True when the Wii magic word is present.
    pub is_wii: bool,
    /// Container the image is stored in.
    pub container: &'static str,
}

const WII_MAGIC: u32 = 0x5D1C_9EA3;

/// Reads the game ID from a disc image. The inner disc header starts at byte 0 of a plain ISO
/// and after the container's own header otherwise (byte 512 in a standard WBFS file).
pub fn read_disc_header(path: &Path) -> Result<DiscHeader, String> {
    let mut file = File::open(path).map_err(|e| format!("Can't open the file: {e}"))?;
    let mut start = [0u8; 16];
    file.read_exact(&mut start)
        .map_err(|_| "The file is too small to be a disc image".to_string())?;

    let (container, offset): (&'static str, u64) = match &start[..4] {
        b"WBFS" => {
            // Byte 8 holds log2 of the sector size; the disc header follows the first sector.
            let shift = start[8];
            let sector = if (9..=15).contains(&shift) {
                1u64 << shift
            } else {
                512
            };
            ("WBFS", sector)
        }
        b"RVZ\x01" => ("RVZ", 0x58),
        b"WIA\x01" => ("WIA", 0x58),
        b"CISO" => ("CISO", 0x8000),
        [0x01, 0xC0, 0x0B, 0xB1] => {
            return Err("GCZ images are compressed; convert it to ISO or WBFS first".into());
        }
        _ => ("ISO", 0),
    };

    let mut header = [0u8; 0x20];
    file.seek(SeekFrom::Start(offset))
        .and_then(|_| file.read_exact(&mut header))
        .map_err(|_| "The file is too small to be a disc image".to_string())?;
    let id_bytes = &header[..6];
    if !id_bytes.iter().all(|b| b.is_ascii_alphanumeric()) {
        return Err("This doesn't look like a disc image".into());
    }
    Ok(DiscHeader {
        id: String::from_utf8_lossy(id_bytes).into_owned(),
        is_wii: u32::from_be_bytes([header[0x18], header[0x19], header[0x1A], header[0x1B]])
            == WII_MAGIC,
        container,
    })
}

pub fn check_disc_image(path: Option<&Path>) -> Check {
    let Some(path) = path else {
        return Check::Empty;
    };
    if !path.is_file() {
        return Check::Bad("File not found".into());
    }
    match read_disc_header(path) {
        Err(why) => Check::Bad(why),
        Ok(h) if h.id != GAME_ID => Check::Bad(format!(
            "Wrong game: this disc is {}, expected {GAME_ID}",
            h.id
        )),
        Ok(h) if !h.is_wii => Check::Warn(format!(
            "{GAME_ID} found, but the disc header is unusual ({})",
            h.container
        )),
        Ok(h) => Check::Good(format!("Game found: {GAME_ID} ({} image)", h.container)),
    }
}

pub fn check_common_key(path: Option<&Path>) -> Check {
    let Some(path) = path else {
        return Check::Empty;
    };
    match std::fs::metadata(path) {
        Err(_) => Check::Bad("File not found".into()),
        Ok(m) if !m.is_file() => Check::Bad("That is a folder, not a key file".into()),
        Ok(m) if m.len() == 16 => Check::Good("Key file found (16 bytes)".into()),
        Ok(m) => Check::Bad(format!(
            "A key file is exactly 16 bytes; this one is {} bytes",
            m.len()
        )),
    }
}

/// An extracted game on disk: the `files` folder, plus `sys` when it is there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameDir {
    pub files: PathBuf,
    pub sys: Option<PathBuf>,
}

/// Folders that exist at the top of the game's file tree.
const KNOWN_FOLDERS: [&str; 4] = ["AudioRes", "LayoutData", "ObjectData", "StageData"];

impl GameDir {
    /// Accepts the folder that holds `files` and `sys`, a Dolphin extraction root (which puts
    /// them under `DATA`), or the `files` folder itself.
    pub fn locate(dir: &Path) -> Option<GameDir> {
        let looks_like_files =
            |d: &Path| KNOWN_FOLDERS.iter().filter(|f| d.join(f).is_dir()).count() >= 2;
        for base in [dir.to_path_buf(), dir.join("DATA")] {
            let files = base.join("files");
            if looks_like_files(&files) {
                let sys = base.join("sys");
                return Some(GameDir {
                    files,
                    sys: sys.is_dir().then_some(sys),
                });
            }
        }
        if looks_like_files(dir) {
            let sys = dir.parent().map(|p| p.join("sys")).filter(|s| s.is_dir());
            return Some(GameDir {
                files: dir.to_path_buf(),
                sys,
            });
        }
        None
    }

    /// The game ID from `sys/boot.bin`, when that file is present.
    pub fn game_id(&self) -> Option<String> {
        let mut id = [0u8; 6];
        File::open(self.sys.as_ref()?.join("boot.bin"))
            .ok()?
            .read_exact(&mut id)
            .ok()?;
        id.iter()
            .all(|b| b.is_ascii_alphanumeric())
            .then(|| String::from_utf8_lossy(&id).into_owned())
    }

    /// The first thing the game cannot start without that is not there, as after an extraction
    /// that was broken off.
    pub fn missing(&self) -> Option<String> {
        let system = ["main.dol", "boot.bin", "bi2.bin", "fst.bin"]
            .iter()
            .find(|name| !self.sys.as_ref().is_some_and(|sys| std::fs::metadata(sys.join(name)).is_ok_and(|m| m.is_file() && m.len() > 0)))
            .map(|name| format!("sys/{name}"));
        system.or_else(|| KNOWN_FOLDERS.iter().find(|name| !self.files.join(name).is_dir()).map(|name| format!("files/{name}")))
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        let mut p = self.files.clone();
        for part in rel.split('/').filter(|s| !s.is_empty()) {
            p.push(part);
        }
        p
    }

    pub fn read(&self, rel: &str) -> Option<Vec<u8>> {
        std::fs::read(self.path(rel)).ok()
    }

    /// Reads `len` bytes at `offset` of a file, without loading the rest of it.
    pub fn read_range(&self, rel: &str, offset: u64, len: usize) -> Option<Vec<u8>> {
        let mut file = File::open(self.path(rel)).ok()?;
        if file.metadata().ok()?.len() < offset.checked_add(len as u64)? {
            return None;
        }
        file.seek(SeekFrom::Start(offset)).ok()?;
        let mut out = vec![0u8; len];
        file.read_exact(&mut out).ok()?;
        Some(out)
    }

    pub fn file_size(&self, rel: &str) -> Option<u64> {
        std::fs::metadata(self.path(rel)).ok().map(|m| m.len())
    }

    fn entries(&self, rel: &str, want_dirs: bool) -> Vec<String> {
        let mut out: Vec<String> = std::fs::read_dir(self.path(rel))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() == want_dirs))
            .filter_map(|e| e.file_name().into_string().ok())
            .collect();
        out.sort_by_key(|n| n.to_ascii_lowercase());
        out
    }

    /// File names directly inside a folder, sorted.
    pub fn files_in(&self, rel: &str) -> Vec<String> {
        self.entries(rel, false)
    }

    /// Folder names directly inside a folder, sorted.
    pub fn folders_in(&self, rel: &str) -> Vec<String> {
        self.entries(rel, true)
    }
}

pub fn check_extracted_dir(path: Option<&Path>) -> Check {
    let Some(path) = path else {
        return Check::Empty;
    };
    if !path.is_dir() {
        return Check::Bad("Folder not found".into());
    }
    let Some(game) = GameDir::locate(path) else {
        return Check::Bad(
            "No game files here: pick the folder that holds 'files' and 'sys'".into(),
        );
    };
    match game.game_id() {
        Some(id) if id != GAME_ID => {
            return Check::Bad(format!(
                "Wrong game: this folder is {id}, expected {GAME_ID}"
            ));
        }
        _ => {}
    }
    if let Some(missing) = game.missing() {
        return Check::Warn(format!("Game data found, but {missing} is missing: extract the whole disc again"));
    }
    Check::Good(format!("Extracted game found: {GAME_ID}"))
}

/// The three checks of the game-files page, and whether together they are enough to play.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameChecks {
    pub disc_image: Check,
    pub common_key: Check,
    pub extracted_dir: Check,
}

impl GameChecks {
    pub fn run(game: &GameSettings) -> GameChecks {
        GameChecks {
            disc_image: check_disc_image(game.disc_image.as_deref()),
            common_key: check_common_key(game.common_key.as_deref()),
            extracted_dir: check_extracted_dir(game.extracted_dir.as_deref()),
        }
    }

    /// True when the runtime has what it needs: a complete extracted folder. It cannot read a
    /// disc image by itself yet.
    pub fn ready(&self) -> bool {
        matches!(self.extracted_dir, Check::Good(_))
    }

    /// One sentence for the title screen.
    pub fn summary(&self) -> String {
        if self.ready() {
            return "Game files ready".into();
        }
        if let Check::Bad(why) = &self.extracted_dir {
            return format!("Extracted folder: {why}");
        }
        if let Check::Warn(why) = &self.extracted_dir {
            return why.clone();
        }
        if let Check::Bad(why) = &self.disc_image {
            return format!("Disc image: {why}");
        }
        if self.disc_image.is_usable() {
            return "The game cannot play a disc image by itself yet: choose its extracted folder".into();
        }
        "Choose your game files to play".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sb4-launcher-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn disc_header(id: &[u8; 6], wii: bool) -> Vec<u8> {
        let mut h = vec![0u8; 0x60];
        h[..6].copy_from_slice(id);
        if wii {
            h[0x18..0x1C].copy_from_slice(&WII_MAGIC.to_be_bytes());
        }
        h
    }

    fn write(path: &Path, parts: &[&[u8]]) {
        let mut f = File::create(path).unwrap();
        for part in parts {
            f.write_all(part).unwrap();
        }
    }

    #[test]
    fn wbfs_header_is_read_at_byte_512() {
        let dir = scratch("wbfs");
        let path = dir.join("game.wbfs");
        let mut container = vec![0u8; 512];
        container[..4].copy_from_slice(b"WBFS");
        container[8] = 9;
        write(&path, &[&container, &disc_header(b"SB4E01", true)]);
        let header = read_disc_header(&path).unwrap();
        assert_eq!(
            header,
            DiscHeader {
                id: "SB4E01".into(),
                is_wii: true,
                container: "WBFS"
            }
        );
        assert_eq!(
            check_disc_image(Some(&path)),
            Check::Good("Game found: SB4E01 (WBFS image)".into())
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn wbfs_with_bigger_sectors_follows_the_header() {
        let dir = scratch("wbfs4k");
        let path = dir.join("game.wbfs");
        let mut container = vec![0u8; 4096];
        container[..4].copy_from_slice(b"WBFS");
        container[8] = 12;
        write(&path, &[&container, &disc_header(b"SB4E01", true)]);
        assert_eq!(read_disc_header(&path).unwrap().id, "SB4E01");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn iso_header_is_read_at_byte_0() {
        let dir = scratch("iso");
        let path = dir.join("game.iso");
        write(&path, &[&disc_header(b"SB4E01", true)]);
        assert_eq!(read_disc_header(&path).unwrap().container, "ISO");
        assert!(matches!(check_disc_image(Some(&path)), Check::Good(_)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn other_games_and_junk_are_refused() {
        let dir = scratch("wrong");
        let other = dir.join("other.iso");
        write(&other, &[&disc_header(b"RMGE01", true)]);
        assert_eq!(
            check_disc_image(Some(&other)),
            Check::Bad("Wrong game: this disc is RMGE01, expected SB4E01".into())
        );
        let junk = dir.join("junk.iso");
        write(&junk, &[&[0xFFu8; 0x60]]);
        assert!(matches!(check_disc_image(Some(&junk)), Check::Bad(_)));
        let tiny = dir.join("tiny.iso");
        write(&tiny, &[b"SB4"]);
        assert!(matches!(check_disc_image(Some(&tiny)), Check::Bad(_)));
        assert_eq!(
            check_disc_image(Some(&dir.join("missing.iso"))),
            Check::Bad("File not found".into())
        );
        assert_eq!(check_disc_image(None), Check::Empty);
        let odd = dir.join("odd.iso");
        write(&odd, &[&disc_header(b"SB4E01", false)]);
        assert!(matches!(check_disc_image(Some(&odd)), Check::Warn(_)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn key_file_must_be_sixteen_bytes() {
        let dir = scratch("key");
        let good = dir.join("key.bin");
        write(&good, &[&[7u8; 16]]);
        assert!(matches!(check_common_key(Some(&good)), Check::Good(_)));
        let bad = dir.join("long.bin");
        write(&bad, &[&[7u8; 32]]);
        assert!(matches!(check_common_key(Some(&bad)), Check::Bad(_)));
        assert!(matches!(check_common_key(Some(&dir)), Check::Bad(_)));
        assert_eq!(check_common_key(None), Check::Empty);
        let _ = std::fs::remove_dir_all(dir);
    }

    fn make_extracted(root: &Path, id: &[u8; 6], with_dol: bool) {
        for folder in [
            "files/AudioRes",
            "files/LayoutData",
            "files/ObjectData",
            "files/StageData",
            "sys",
        ] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        write(&root.join("sys/boot.bin"), &[&disc_header(id, true)]);
        write(&root.join("sys/bi2.bin"), &[&[0u8; 8]]);
        write(&root.join("sys/fst.bin"), &[&[0u8; 8]]);
        if with_dol {
            write(&root.join("sys/main.dol"), &[&[0u8; 8]]);
        }
        write(&root.join("files/LayoutData/b.arc"), &[b"0123456789"]);
        write(&root.join("files/LayoutData/A.arc"), &[b"x"]);
    }

    #[test]
    fn extracted_folder_is_found_in_every_layout() {
        let dir = scratch("extracted");
        make_extracted(&dir.join("plain"), b"SB4E01", true);
        make_extracted(&dir.join("dolphin/DATA"), b"SB4E01", true);

        let plain = GameDir::locate(&dir.join("plain")).unwrap();
        assert_eq!(plain.game_id().as_deref(), Some("SB4E01"));
        assert_eq!(plain.missing(), None);
        assert_eq!(
            GameDir::locate(&dir.join("dolphin")).unwrap().files,
            dir.join("dolphin/DATA/files")
        );
        let inner = GameDir::locate(&dir.join("plain/files")).unwrap();
        assert_eq!(inner.sys, Some(dir.join("plain/sys")));
        assert!(GameDir::locate(&dir).is_none());

        assert_eq!(plain.files_in("LayoutData"), vec!["A.arc", "b.arc"]);
        assert_eq!(
            plain.folders_in(""),
            vec!["AudioRes", "LayoutData", "ObjectData", "StageData"]
        );
        assert_eq!(plain.read("LayoutData/b.arc").unwrap(), b"0123456789");
        assert_eq!(plain.read_range("LayoutData/b.arc", 3, 4).unwrap(), b"3456");
        assert!(plain.read_range("LayoutData/b.arc", 8, 4).is_none());
        assert_eq!(plain.file_size("LayoutData/b.arc"), Some(10));

        assert!(matches!(
            check_extracted_dir(Some(&dir.join("plain"))),
            Check::Good(_)
        ));
        assert!(matches!(check_extracted_dir(Some(&dir)), Check::Bad(_)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn extracted_folder_problems_are_explained() {
        let dir = scratch("extracted-bad");
        make_extracted(&dir.join("other"), b"RMGE01", true);
        make_extracted(&dir.join("nodol"), b"SB4E01", false);
        assert_eq!(
            check_extracted_dir(Some(&dir.join("other"))),
            Check::Bad("Wrong game: this folder is RMGE01, expected SB4E01".into())
        );
        assert!(matches!(
            check_extracted_dir(Some(&dir.join("nodol"))),
            Check::Warn(_)
        ));
        assert!(matches!(
            check_extracted_dir(Some(&dir.join("nope"))),
            Check::Bad(_)
        ));
        // An extraction that was broken off: each thing the game needs is named when it is missing.
        for (i, gone) in ["sys/fst.bin", "sys/bi2.bin", "sys/boot.bin", "files/StageData"].into_iter().enumerate() {
            let half = dir.join(format!("half{i}"));
            make_extracted(&half, b"SB4E01", true);
            let path = half.join(gone);
            if path.is_dir() { std::fs::remove_dir(&path).unwrap() } else { File::create(&path).map(|_| ()).unwrap() }
            match check_extracted_dir(Some(&half)) {
                Check::Warn(why) => assert!(why.contains(gone), "{why}"),
                other => panic!("{gone}: {other:?}"),
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn readiness_needs_a_complete_folder() {
        let good = || Check::Good("ok".into());
        let mut checks = GameChecks {
            disc_image: Check::Empty,
            common_key: Check::Empty,
            extracted_dir: Check::Empty,
        };
        assert!(!checks.ready());
        assert_eq!(checks.summary(), "Choose your game files to play");
        // The game cannot read a disc image by itself, with or without its key.
        checks.disc_image = good();
        checks.common_key = good();
        assert!(!checks.ready());
        assert!(checks.summary().contains("extracted folder"), "{}", checks.summary());
        let folder_only = GameChecks {
            disc_image: Check::Empty,
            common_key: Check::Empty,
            extracted_dir: good(),
        };
        assert!(folder_only.ready());
        let warn = GameChecks {
            disc_image: Check::Empty,
            common_key: Check::Empty,
            extracted_dir: Check::Warn("Game data found, but sys/main.dol is missing".into()),
        };
        assert!(
            !warn.ready(),
            "data without the executable can theme the launcher but not play"
        );
    }
}
