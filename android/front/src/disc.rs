//! The player's disc image extracted on the phone with upstream's `sb4-disc`, for
//! `jr.brian.faceship.disc.DiscBridge`. The image comes in as a file descriptor (the app opens it
//! through the system file picker), so a 4 GB image is read where it is, never copied.
//!
//! WIA and RVZ images keep the game decrypted; ISO, WBFS and CISO images need the Wii common key,
//! which only the player supplies (as bytes read from their own file). No key is in this code.
//!
//! `extract` writes into the folder it is given and nothing else; the app makes that a staging
//! folder and renames it to `extracted/` once this returns whole (see `DiscExtraction.kt`).

use std::collections::HashMap;
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use sb4_disc::{
    BootInfo, Ciso, DiscHeader, DiscImage, Fst, PartitionInfo, PartitionKind, PartitionReader, Wbfs, Wia,
    extract_partition, read_partition_table, system_files,
};
use serde_json::{Value, json};

/// Why an image can't be extracted; `key()` is what the app maps to its own words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Not a Wii disc image, or a damaged one.
    NotADisc,
    /// A Wii disc, but not Super Mario Galaxy 2.
    OtherGame,
    /// Super Mario Galaxy 2 in a version the game can't run (Korea).
    OtherVersion,
    /// The image keeps the game encrypted and no key was given.
    KeyNeeded,
    /// The key file is not 16 bytes or 32 hex digits.
    BadKeyFile,
    /// The key does not decrypt this disc.
    WrongKey,
    /// The device ran out of space while writing.
    NoSpace,
    /// Reading the image or writing the files failed.
    Io,
    /// The app asked to stop.
    Stopped,
}

impl Problem {
    pub fn key(self) -> &'static str {
        match self {
            Problem::NotADisc => "not_a_disc",
            Problem::OtherGame => "other_game",
            Problem::OtherVersion => "other_version",
            Problem::KeyNeeded => "key_needed",
            Problem::BadKeyFile => "bad_key_file",
            Problem::WrongKey => "wrong_key",
            Problem::NoSpace => "no_space",
            Problem::Io => "io",
            Problem::Stopped => "stopped",
        }
    }
}

#[derive(Debug)]
pub struct Failure {
    pub problem: Problem,
    pub detail: String,
}

impl Failure {
    fn new(problem: Problem, detail: impl Into<String>) -> Self {
        Failure { problem, detail: detail.into() }
    }

    pub fn to_json(&self) -> Value {
        json!({ "error": self.detail, "problem": self.problem.key() })
    }
}

impl From<sb4_disc::Error> for Failure {
    fn from(e: sb4_disc::Error) -> Self {
        match e {
            sb4_disc::Error::Io(e) if e.kind() == ErrorKind::Interrupted => Failure::new(Problem::Stopped, "stopped"),
            sb4_disc::Error::Io(e) if e.kind() == ErrorKind::StorageFull || e.raw_os_error() == Some(ENOSPC) => {
                Failure::new(Problem::NoSpace, e.to_string())
            }
            sb4_disc::Error::Io(e) if e.kind() == ErrorKind::UnexpectedEof => Failure::new(Problem::NotADisc, e.to_string()),
            sb4_disc::Error::Io(e) => Failure::new(Problem::Io, e.to_string()),
            sb4_disc::Error::Key(why) if why.contains("required") => Failure::new(Problem::KeyNeeded, why),
            sb4_disc::Error::Key(why) => Failure::new(Problem::WrongKey, why),
            sb4_disc::Error::Format(why) => Failure::new(Problem::NotADisc, why),
        }
    }
}

const ENOSPC: i32 = 28;

/// A plain ISO read in place (sb4-disc's own takes a path; this takes the descriptor's file).
struct PlainIso(File);

impl DiscImage for PlainIso {
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> sb4_disc::Result<()> {
        self.0.read_exact_at(buf, offset)?;
        Ok(())
    }
    fn kind(&self) -> &'static str {
        "ISO"
    }
}

/// The image in `file`, its container told from its first bytes as `sb4_disc::open_image` does.
fn open(mut file: File) -> Result<Box<dyn DiscImage>, Failure> {
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic).map_err(|e| Failure::new(Problem::NotADisc, e.to_string()))?;
    file.seek(SeekFrom::Start(0)).map_err(|e| Failure::new(Problem::Io, e.to_string()))?;
    Ok(match &magic {
        b"WBFS" => Box::new(Wbfs::open(file)?),
        b"RVZ\x01" | b"WIA\x01" => Box::new(Wia::open(file)?),
        b"CISO" => Box::new(Ciso::open(file)?),
        _ => Box::new(PlainIso(file)),
    })
}

/// 16 raw bytes or 32 hex digits, as `sb4_disc::load_key_file` reads a key file.
pub fn parse_key(bytes: &[u8]) -> Result<[u8; 16], Failure> {
    if let Ok(raw) = <[u8; 16]>::try_from(bytes) {
        return Ok(raw);
    }
    let hex: Vec<u8> = bytes.iter().copied().filter(u8::is_ascii_hexdigit).collect();
    if hex.len() != 32 {
        return Err(Failure::new(Problem::BadKeyFile, format!("{} bytes, not 16 bytes or 32 hex digits", bytes.len())));
    }
    let mut key = [0u8; 16];
    for (i, k) in key.iter_mut().enumerate() {
        let pair = std::str::from_utf8(&hex[2 * i..2 * i + 2]).unwrap_or("00");
        *k = u8::from_str_radix(pair, 16).unwrap_or(0);
    }
    Ok(key)
}

/// What the picked image is, before anything is written.
#[derive(Debug, PartialEq, Eq)]
pub struct Info {
    pub game_id: String,
    /// The image keeps the game encrypted: extracting it needs the player's key.
    pub needs_key: bool,
    /// About what the extracted files take, once the game can be read (null until a key is given
    /// to an image that needs one).
    pub bytes: Option<u64>,
}

impl Info {
    pub fn to_json(&self) -> Value {
        json!({ "gameId": self.game_id, "needsKey": self.needs_key, "bytes": self.bytes })
    }
}

fn check_game(header: &DiscHeader) -> Result<(), Failure> {
    if sb4_settings::Region::from_game_id(&header.game_id).is_some() {
        return Ok(());
    }
    if sb4_settings::unknown_version(&header.game_id).is_some() {
        return Err(Failure::new(Problem::OtherVersion, header.game_id.clone()));
    }
    Err(Failure::new(Problem::OtherGame, header.game_id.clone()))
}

struct Opened {
    image: Box<dyn DiscImage>,
    header: DiscHeader,
    info: PartitionInfo,
    needs_key: bool,
}

fn open_game(file: File) -> Result<Opened, Failure> {
    let mut image = open(file)?;
    let header = DiscHeader::read(image.as_mut())?;
    check_game(&header)?;
    let entries = read_partition_table(image.as_mut())?;
    let entry = entries
        .iter()
        .find(|e| e.kind == PartitionKind::Data)
        .ok_or_else(|| Failure::new(Problem::NotADisc, "no game data partition found"))?;
    let info = PartitionInfo::read(image.as_mut(), *entry)?;
    let needs_key = !header.encryption_disabled && !image.keeps_decrypted();
    Ok(Opened { image, header, info, needs_key })
}

fn be32(b: &[u8], at: usize) -> u64 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap()) as u64
}

/// What `extract_partition` and `system_files` write, read from the partition's own tables.
fn extracted_bytes(part: &mut PartitionReader, info: &PartitionInfo) -> Result<u64, Failure> {
    let boot = BootInfo::read(part)?;
    let fst = Fst::read(part, &boot)?;
    let apploader = part.read_vec(0x2440, 0x20)?;
    let dol = part.read_vec(boot.dol_offset, 0x100)?;
    let dol_len = (0..18).map(|i| be32(&dol, i * 4) + be32(&dol, 0x90 + i * 4)).max().unwrap_or(0).max(0x100);
    let files: u64 = fst.files.iter().map(|f| f.size as u64).sum();
    let system = 0x100 + 0x20 + 0x2A4 + info.tmd_size as u64 + info.cert_size as u64 + 0x1_8000;
    Ok(files + boot.fst_size + 0x2440 + 0x20 + be32(&apploader, 0x14) + be32(&apploader, 0x18) + dol_len + system)
}

/// What the image is; with `key` (the key file's bytes) also checks the key and counts the bytes.
pub fn inspect(file: File, key: Option<&[u8]>) -> Result<Info, Failure> {
    let mut opened = open_game(file)?;
    let key = key.map(parse_key).transpose()?;
    let bytes = if opened.needs_key && key.is_none() {
        None
    } else {
        let mut part = PartitionReader::open(opened.image.as_mut(), &opened.header, &opened.info, key.as_ref())?;
        Some(extracted_bytes(&mut part, &opened.info)?)
    };
    Ok(Info { game_id: opened.header.game_id, needs_key: opened.needs_key, bytes })
}

/// Extracts the game into `out` (Dolphin's layout, `sys/main.dol` last) as
/// `sb4_disc::extract_image` does, from the open `file`. `progress(done, total)` counts files and
/// stops the extraction where it returns false. What was written stays for the caller to remove.
pub fn extract(
    file: File,
    key: Option<&[u8]>,
    out: &Path,
    mut progress: impl FnMut(usize, usize) -> bool,
) -> Result<sb4_disc::ExtractSummary, Failure> {
    let mut opened = open_game(file)?;
    let key = key.map(parse_key).transpose()?;
    let system = system_files(opened.image.as_mut(), &opened.info)?;
    let mut part = PartitionReader::open(opened.image.as_mut(), &opened.header, &opened.info, key.as_ref())?;
    let write = |e: std::io::Error| Failure::from(sb4_disc::Error::Io(e));
    for (path, bytes) in &system {
        let path = out.join(path);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(write)?;
        }
        std::fs::write(&path, bytes).map_err(write)?;
    }
    let mut summary = extract_partition(&mut part, out, |done, total, _| {
        if progress(done, total) { Ok(()) } else { Err(std::io::Error::new(ErrorKind::Interrupted, "stopped").into()) }
    })?;
    progress(summary.files, summary.files);
    summary.bytes += system.iter().map(|(_, b)| b.len() as u64).sum::<u64>();
    Ok(summary)
}

/// An extraction in progress: files written of how many, and whether the app asked to stop.
#[derive(Default)]
struct Job {
    done: AtomicU64,
    total: AtomicU64,
    cancelled: AtomicBool,
}

fn jobs() -> &'static Mutex<HashMap<i64, Arc<Job>>> {
    static JOBS: OnceLock<Mutex<HashMap<i64, Arc<Job>>>> = OnceLock::new();
    JOBS.get_or_init(Default::default)
}

fn job(id: i64) -> Arc<Job> {
    jobs().lock().unwrap_or_else(|p| p.into_inner()).entry(id).or_default().clone()
}

/// `{"done": files, "total": files}`; zeros for a job not (or no longer) running.
pub fn progress(job_id: i64) -> Value {
    let job = jobs().lock().unwrap_or_else(|p| p.into_inner()).get(&job_id).cloned();
    let (done, total) = job.map_or((0, 0), |j| (j.done.load(Ordering::Relaxed), j.total.load(Ordering::Relaxed)));
    json!({ "done": done, "total": total })
}

/// Asks the job to stop; also before it starts (it then stops at once).
pub fn cancel(job_id: i64) {
    job(job_id).cancelled.store(true, Ordering::Relaxed);
}

/// [`extract`] as job `job_id`: `{"files": n, "bytes": n}`, or the failure.
pub fn extract_job(job_id: i64, file: File, key: Option<&[u8]>, out: &Path) -> Value {
    let job = job(job_id);
    let result = if job.cancelled.load(Ordering::Relaxed) {
        Err(Failure::new(Problem::Stopped, "stopped"))
    } else {
        extract(file, key, out, |done, total| {
            job.done.store(done as u64, Ordering::Relaxed);
            job.total.store(total as u64, Ordering::Relaxed);
            !job.cancelled.load(Ordering::Relaxed)
        })
    };
    jobs().lock().unwrap_or_else(|p| p.into_inner()).remove(&job_id);
    match result {
        Ok(summary) => json!({ "files": summary.files, "bytes": summary.bytes }),
        Err(failure) => failure.to_json(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sb4_disc::Aes128;
    use std::path::PathBuf;

    const PART: usize = 0x5_0000;
    /// Partition-relative: the TMD, certificates, H3 table and the data, as on a disc.
    const TMD: usize = 0x2C0;
    const CERT: usize = 0x500;
    const H3: usize = 0x8000;
    const DATA: usize = 0x2_0000;
    const CLUSTER: usize = 0x8000;
    const CLUSTER_DATA: usize = 0x7C00;
    const TITLE_ID: [u8; 8] = [0, 1, 0, 0, b'S', b'B', b'4', b'E'];
    /// Made up for the tests: not any console's key.
    const TEST_COMMON_KEY: [u8; 16] = [0x5A; 16];
    const TEST_TITLE_KEY: [u8; 16] = [0x3C; 16];
    const FILE_BYTES: &[u8] = b"made-up file\0\0\0\0";

    fn put(b: &mut [u8], at: usize, value: u32) {
        b[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }

    /// The game partition's plain data: boot header, an empty apploader, a 0x10-byte DOL at
    /// 0x3000, and an FST at 0x3800 listing one file, `f.bin`, at 0x3A00.
    fn partition(game_id: &[u8; 6]) -> Vec<u8> {
        let mut p = vec![0u8; CLUSTER_DATA];
        p[..6].copy_from_slice(game_id);
        put(&mut p, 0x18, 0x5D1C_9EA3);
        put(&mut p, 0x420, 0x3000 >> 2);
        put(&mut p, 0x424, 0x3800 >> 2);
        put(&mut p, 0x428, 32 >> 2);
        put(&mut p, 0x3000, 0x100);
        put(&mut p, 0x3090, 0x10);
        let fst = 0x3800;
        put(&mut p, fst + 8, 2);
        put(&mut p, fst + 12, 1);
        put(&mut p, fst + 16, 0x3A00 >> 2);
        put(&mut p, fst + 20, FILE_BYTES.len() as u32);
        p[fst + 24..fst + 30].copy_from_slice(b"\0f.bin");
        p[0x3A00..0x3A00 + FILE_BYTES.len()].copy_from_slice(FILE_BYTES);
        p
    }

    /// A tiny Wii disc as a plain ISO: encrypted with the test keys, or with encryption and
    /// hashes off (then the data is flat).
    fn iso(game_id: &[u8; 6], encrypted: bool) -> Vec<u8> {
        let mut disc = vec![0u8; PART + DATA + CLUSTER];
        disc[..6].copy_from_slice(game_id);
        put(&mut disc, 0x18, 0x5D1C_9EA3);
        if !encrypted {
            disc[0x60] = 1;
            disc[0x61] = 1;
        }
        put(&mut disc, 0x4_0000, 1);
        put(&mut disc, 0x4_0004, 0x4_0020 >> 2);
        put(&mut disc, 0x4_0020, (PART >> 2) as u32);
        let h = PART;
        disc[h + 0x1DC..h + 0x1E4].copy_from_slice(&TITLE_ID);
        let mut iv = [0u8; 16];
        iv[..8].copy_from_slice(&TITLE_ID);
        let mut title_key = TEST_TITLE_KEY;
        Aes128::new(&TEST_COMMON_KEY).encrypt_cbc(&iv, &mut title_key);
        disc[h + 0x1BF..h + 0x1CF].copy_from_slice(&title_key);
        put(&mut disc, h + 0x2A4, 0x208);
        put(&mut disc, h + 0x2A8, (TMD >> 2) as u32);
        put(&mut disc, h + 0x2AC, 0xA00);
        put(&mut disc, h + 0x2B0, (CERT >> 2) as u32);
        put(&mut disc, h + 0x2B4, (H3 >> 2) as u32);
        put(&mut disc, h + 0x2B8, (DATA >> 2) as u32);
        put(&mut disc, h + 0x2BC, (CLUSTER >> 2) as u32);
        let data = partition(game_id);
        let at = PART + DATA;
        if encrypted {
            let iv: [u8; 16] = [0x11; 16];
            disc[at + 0x3D0..at + 0x3E0].copy_from_slice(&iv);
            let mut cluster = data;
            Aes128::new(&TEST_TITLE_KEY).encrypt_cbc(&iv, &mut cluster);
            disc[at + 0x400..at + CLUSTER].copy_from_slice(&cluster);
        } else {
            disc[at..at + CLUSTER_DATA].copy_from_slice(&data);
        }
        disc
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("faceship-front-disc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn image(dir: &Path, bytes: &[u8]) -> PathBuf {
        let path = dir.join("disc.iso");
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn file(path: &Path) -> File {
        File::open(path).unwrap()
    }

    #[test]
    fn an_unencrypted_disc_needs_no_key_and_extracts_whole() {
        let dir = scratch("plain");
        let path = image(&dir, &iso(b"SB4E01", false));
        let info = inspect(file(&path), None).unwrap();
        assert_eq!((info.game_id.as_str(), info.needs_key), ("SB4E01", false));
        let out = dir.join("out");
        let mut seen = Vec::new();
        let summary = extract(file(&path), None, &out, |done, total| {
            seen.push((done, total));
            true
        })
        .unwrap();
        assert_eq!(summary.files, 1);
        assert_eq!(seen.last(), Some(&(1, 1)), "the last call says every file is in");
        assert_eq!(std::fs::read(out.join("files").join("f.bin")).unwrap(), FILE_BYTES);
        assert_eq!(std::fs::metadata(out.join("sys").join("main.dol")).unwrap().len(), 0x110);
        for name in ["ticket.bin", "tmd.bin", "cert.bin", "h3.bin", "disc/header.bin", "sys/fst.bin"] {
            assert!(out.join(name).is_file(), "{name}");
        }
        let written: u64 = walk(&out).iter().map(|f| std::fs::metadata(f).unwrap().len()).sum();
        assert_eq!(info.bytes, Some(written), "the space asked for is what is written");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() { out.extend(walk(&path)) } else { out.push(path) }
        }
        out
    }

    #[test]
    fn an_encrypted_disc_asks_for_the_key_and_refuses_a_wrong_one_before_writing() {
        let dir = scratch("key");
        let path = image(&dir, &iso(b"SB4P01", true));
        let info = inspect(file(&path), None).unwrap();
        assert_eq!((info.needs_key, info.bytes), (true, None));
        let out = dir.join("out");
        assert_eq!(extract(file(&path), None, &out, |_, _| true).unwrap_err().problem, Problem::KeyNeeded);
        assert_eq!(inspect(file(&path), Some(&[0x77; 16])).unwrap_err().problem, Problem::WrongKey);
        assert_eq!(extract(file(&path), Some(&[0x77; 16]), &out, |_, _| true).unwrap_err().problem, Problem::WrongKey);
        assert!(!out.exists(), "nothing written with a wrong key");
        assert_eq!(inspect(file(&path), Some(b"short")).unwrap_err().problem, Problem::BadKeyFile);
        // The same key as 32 hex digits with a line end, as a text key file has it.
        let hex: String = TEST_COMMON_KEY.iter().map(|b| format!("{b:02x}")).collect::<String>() + "\n";
        assert!(inspect(file(&path), Some(hex.as_bytes())).unwrap().bytes.is_some());
        extract(file(&path), Some(&TEST_COMMON_KEY), &out, |_, _| true).unwrap();
        assert_eq!(std::fs::read(out.join("files").join("f.bin")).unwrap(), FILE_BYTES);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn other_games_versions_and_files_are_refused_in_words() {
        let dir = scratch("refused");
        let other = image(&dir, &iso(b"RMGE01", false));
        assert_eq!(inspect(file(&other), None).unwrap_err().problem, Problem::OtherGame);
        let korea = image(&dir, &iso(b"SB4K01", false));
        assert_eq!(inspect(file(&korea), None).unwrap_err().problem, Problem::OtherVersion);
        let notes = image(&dir, b"not a disc at all");
        assert_eq!(inspect(file(&notes), None).unwrap_err().problem, Problem::NotADisc);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_job_stops_when_asked_and_says_so() {
        let dir = scratch("stop");
        let path = image(&dir, &iso(b"SB4E01", false));
        cancel(-11);
        let answer = extract_job(-11, file(&path), None, &dir.join("out"));
        assert_eq!(answer["problem"], "stopped");
        assert!(!dir.join("out").join("sys").join("main.dol").exists());
        assert!(!jobs().lock().unwrap().contains_key(&-11), "a finished job is forgotten");
        let answer = extract_job(-12, file(&path), None, &dir.join("out"));
        assert_eq!(answer["files"], 1);
        assert_eq!(progress(-12), json!({ "done": 0, "total": 0 }));
        let _ = std::fs::remove_dir_all(dir);
    }
}
