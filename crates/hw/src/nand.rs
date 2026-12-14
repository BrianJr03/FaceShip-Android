//! Default contents for the host folder that stands in for the console's internal storage:
//! the system configuration file and the region settings file, generated on first run.

use std::fs;
use std::io;
use std::path::Path;

const SYSCONF_SIZE: usize = 0x4000;

enum Item {
    Byte(u8),
    Bool(bool),
    Long(u32),
    LongLong(u64),
    /// `len` bytes of zeros, stored with a one-byte length.
    Small(usize),
    /// `len` bytes of zeros, stored with a two-byte length.
    Big(usize),
    SmallData(&'static [u8]),
}

/// Builds a system configuration file with console settings a game can rely on.
fn build_sysconf(widescreen: bool) -> Vec<u8> {
    let nickname: &[u8] = &[0, b'P', 0, b'l', 0, b'a', 0, b'y', 0, b'e', 0, b'r', 0, 0, 0, 0, 0, 0, 0, 0, 0, 6];
    let items: Vec<(&str, Item)> = vec![
        ("IPL.CB", Item::Long(0)),
        ("IPL.AR", Item::Byte(widescreen as u8)),
        ("IPL.ARN", Item::Byte(0)),
        ("IPL.CD", Item::Bool(true)),
        ("IPL.CD2", Item::Bool(true)),
        ("IPL.DH", Item::Byte(0)),
        ("IPL.E60", Item::Byte(1)),
        ("IPL.EULA", Item::Bool(true)),
        ("IPL.FRC", Item::Long(0x28)),
        ("IPL.IDL", Item::SmallData(&[0, 1])),
        ("IPL.INC", Item::Long(8)),
        ("IPL.LNG", Item::Byte(1)), // English
        ("IPL.NIK", Item::SmallData(nickname)),
        ("IPL.PC", Item::Small(0x4A)),
        ("IPL.PGS", Item::Byte(1)), // progressive scan
        ("IPL.SSV", Item::Byte(1)),
        ("IPL.SADR", Item::Big(0x1008)),
        ("IPL.SND", Item::Byte(1)), // stereo
        ("IPL.UPT", Item::Byte(2)),
        ("IPL.TID", Item::LongLong(0)),
        ("NET.CNF", Item::Byte(0)),
        ("NET.CTPC", Item::Long(0)),
        ("NET.PROF", Item::Byte(0)),
        ("NET.WCPC", Item::Long(0)),
        ("NET.WCFG", Item::Long(1)),
        ("DEV.BTM", Item::Byte(0)),
        ("DEV.VIM", Item::Byte(0)),
        ("DEV.CTC", Item::Byte(0)),
        ("DEV.DSM", Item::Byte(0)),
        ("BT.DINF", Item::Big(0x461)),
        ("BT.CDIF", Item::Big(0x205)),
        ("BT.SENS", Item::Long(3)),
        ("BT.SPKV", Item::Byte(0x58)),
        ("BT.MOT", Item::Byte(1)),
        ("BT.BAR", Item::Byte(1)), // sensor bar above the screen
        ("DVD.CNF", Item::Byte(0)),
        ("WWW.RST", Item::Bool(false)),
        ("MPLS.MOVIE", Item::Byte(1)),
    ];

    let mut entries: Vec<Vec<u8>> = Vec::new();
    for (name, item) in &items {
        let kind = match item {
            Item::Big(_) => 1,
            Item::Small(_) | Item::SmallData(_) => 2,
            Item::Byte(_) => 3,
            Item::Long(_) => 5,
            Item::LongLong(_) => 6,
            Item::Bool(_) => 7,
        };
        let mut e = vec![(kind << 5) | (name.len() as u8 - 1)];
        e.extend_from_slice(name.as_bytes());
        match item {
            Item::Byte(v) => e.push(*v),
            Item::Bool(v) => e.push(*v as u8),
            Item::Long(v) => e.extend(v.to_be_bytes()),
            Item::LongLong(v) => e.extend(v.to_be_bytes()),
            // Array lengths are stored as (size - 1).
            Item::Small(len) => {
                e.push(*len as u8 - 1);
                e.extend(std::iter::repeat_n(0u8, *len));
            }
            Item::SmallData(data) => {
                e.push(data.len() as u8 - 1);
                e.extend_from_slice(data);
            }
            Item::Big(len) => {
                e.extend((*len as u16 - 1).to_be_bytes());
                e.extend(std::iter::repeat_n(0u8, *len));
            }
        }
        entries.push(e);
    }

    let mut out = Vec::with_capacity(SYSCONF_SIZE);
    out.extend_from_slice(b"SCv0");
    out.extend((entries.len() as u16).to_be_bytes());
    let mut offset = out.len() + 2 * (entries.len() + 1);
    for e in &entries {
        out.extend((offset as u16).to_be_bytes());
        offset += e.len();
    }
    out.extend((offset as u16).to_be_bytes());
    for e in &entries {
        out.extend_from_slice(e);
    }
    assert!(out.len() <= SYSCONF_SIZE - 4, "system configuration does not fit");
    out.resize(SYSCONF_SIZE - 4, 0);
    out.extend_from_slice(b"SCed");
    out
}

/// Builds the region settings file: `KEY=value` lines, lightly scrambled the way the console
/// stores them.
fn build_setting_txt() -> Vec<u8> {
    let text = "AREA=USA\r\nMODEL=RVL-001(USA)\r\nDVD=0\r\nMPCH=0x7FFE\r\nCODE=LU\r\nSERNO=100000000\r\nVIDEO=NTSC\r\nGAME=US\r\n";
    let mut out = text.as_bytes().to_vec();
    out.resize(0x100, 0);
    let mut key: u32 = 0x73B5_DBFA;
    for byte in &mut out {
        *byte ^= key as u8;
        key = key.rotate_left(1);
    }
    out
}

/// Creates the folders and system files a game expects, leaving anything that exists alone.
pub fn prepare(root: &Path, title_dir: &str) -> io::Result<()> {
    for dir in ["tmp", "shared2/sys", "shared2/wc24", "shared1", "sys", "meta", "import", "ticket", "title/00000001/00000002/data"] {
        fs::create_dir_all(root.join(dir))?;
    }
    fs::create_dir_all(root.join(title_dir).join("data"))?;
    fs::create_dir_all(root.join(title_dir).join("content"))?;
    // Each whole or not at all: one left cut off (the disk was full, the game was ended just
    // then) would be read as it is ever after, so it is made anew.
    let make = |path: &str, whole: fn(&[u8]) -> bool, bytes: fn() -> Vec<u8>| -> io::Result<()> {
        let path = root.join(path);
        if fs::read(&path).is_ok_and(|there| whole(&there)) {
            return Ok(());
        }
        let part = path.with_extension("part");
        fs::write(&part, bytes()).and_then(|()| fs::rename(&part, &path))
    };
    make("shared2/sys/SYSCONF", |b| b.len() == SYSCONF_SIZE && b.starts_with(b"SCv0") && b.ends_with(b"SCed"), || build_sysconf(true))?;
    make("title/00000001/00000002/data/setting.txt", |b| b.len() == 0x100 && b.iter().any(|&b| b != 0), build_setting_txt)
}

/// Takes the storage for this game alone, until the program ends: two games at once would write
/// the same save over each other. The file it is taken by stays, and means nothing by itself.
pub fn take(root: &Path) -> io::Result<()> {
    static TAKEN: std::sync::OnceLock<fs::File> = std::sync::OnceLock::new();
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0);
    }
    for tries in 0.. {
        match options.open(root.join(".in-use")) {
            Ok(file) => {
                let _ = TAKEN.set(file);
                break;
            }
            // ERROR_SHARING_VIOLATION: another game has it, or a virus scanner for a moment, or a
            // game that is just ending.
            Err(e) if e.raw_os_error() == Some(32) => {
                if tries >= 8 {
                    return Err(io::Error::new(io::ErrorKind::ResourceBusy, "the game is already running, and two at once would write over each other's save"));
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            // A storage that cannot be written to says so when the game saves.
            Err(_) => break,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sysconf_layout() {
        let data = build_sysconf(true);
        assert_eq!(data.len(), SYSCONF_SIZE);
        assert_eq!(&data[..4], b"SCv0");
        assert_eq!(&data[SYSCONF_SIZE - 4..], b"SCed");
        let count = u16::from_be_bytes([data[4], data[5]]) as usize;
        let offset = |i: usize| u16::from_be_bytes([data[6 + 2 * i], data[7 + 2 * i]]) as usize;
        // First entry: IPL.CB, a 4-byte value.
        let first = offset(0);
        assert_eq!(data[first], (5 << 5) | 5);
        assert_eq!(&data[first + 1..first + 7], b"IPL.CB");
        assert_eq!(offset(1) - first, 1 + 6 + 4);
        // Second entry: aspect ratio byte set to widescreen.
        let second = offset(1);
        assert_eq!(&data[second + 1..second + 7], b"IPL.AR");
        assert_eq!(data[second + 7], 1);
        assert!(offset(count) < SYSCONF_SIZE - 4);
    }

    #[test]
    fn system_files_cut_off_are_made_anew_and_whole_ones_left_alone() {
        let root = std::env::temp_dir().join(format!("sb4-nand-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        prepare(&root, "title/a").unwrap();
        let (sysconf, setting) = (root.join("shared2/sys/SYSCONF"), root.join("title/00000001/00000002/data/setting.txt"));
        let (whole, txt) = (fs::read(&sysconf).unwrap(), fs::read(&setting).unwrap());
        // Changed by the game, but whole: kept.
        let mut mine = whole.clone();
        mine[100] ^= 1;
        fs::write(&sysconf, &mine).unwrap();
        prepare(&root, "title/a").unwrap();
        assert_eq!(fs::read(&sysconf).unwrap(), mine);
        // Cut off, and filled with zeros.
        fs::write(&sysconf, &whole[..1000]).unwrap();
        fs::write(&setting, [0u8; 0x100]).unwrap();
        prepare(&root, "title/a").unwrap();
        assert!(fs::read(&sysconf).unwrap() == whole && fs::read(&setting).unwrap() == txt);
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn only_one_game_at_a_time_has_the_storage() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = std::env::temp_dir().join(format!("sb4-nand-taken-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        // As another game holds it.
        let other = fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(root.join(".in-use")).unwrap();
        assert!(take(&root).unwrap_err().to_string().contains("already running"));
        // It has ended: the file it left does not keep the next one out.
        drop(other);
        take(&root).unwrap();
    }

    #[test]
    fn setting_txt_unscrambles() {
        let mut data = build_setting_txt();
        assert_eq!(data.len(), 0x100);
        let mut key: u32 = 0x73B5_DBFA;
        for byte in &mut data {
            *byte ^= key as u8;
            key = key.rotate_left(1);
        }
        assert!(data.starts_with(b"AREA=USA\r\n"));
    }
}
