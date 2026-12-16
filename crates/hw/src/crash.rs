//! Crash reports that are kept.
//!
//! When the game fails (a panic in host code, which is also how the game's own fatal errors
//! arrive; a fault the host does not handle: a guest access outside the console's memory, a
//! stack overflow, an illegal instruction and the like; the C runtime's `abort`; or an error the
//! program ends itself over, given to [`report_error`]), a report is written into a folder of
//! dated files (`crashes` beside the settings file): what happened, the program's version, the
//! guest state (registers, call stack, threads), the settings the run started with, and the
//! last lines of the log. The newest few are kept. It is written whether or not the launcher
//! started the game; the launcher's message about a game that stopped names the file.
//!
//! The report is put together on a thread of its own, started with the program and waiting:
//! the failing thread may have no stack left to do it on. That thread only says what happened
//! and waits for the file to be written.
//!
//! The last log lines are read back from where the log goes: the file the launcher (or a
//! shell) sends the program's messages to, or the console's own screen buffer. Nothing stands
//! between the program and its log while it runs.
//!
//! A report is meant to be passed on, so the player's home folder (`C:\Users\<name>`, which
//! names them) is written as `%USERPROFILE%` wherever a path in it starts there: the program's
//! place, its options, the settings, the log. Things that went wrong during the run without
//! ending it ([`note`], such as a save that could not be written) are listed in it too.

use crate::diag;
use sb4_runtime::{Cpu, Mem};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

/// What the names of the reports start with; the date and time follow, then `.txt`.
pub const PREFIX: &str = "crash-";
/// How many reports are kept.
pub const KEPT: usize = 10;
/// How many of the log's last lines a report has.
const LOG_LINES: usize = 200;
/// The failing thread waits this long for the report to be written.
const WAIT: Duration = Duration::from_secs(5);
/// How many of the run's notes a report lists (the first ones).
const NOTES_KEPT: usize = 20;
/// What the home folder is written as.
const HOME: &str = "%USERPROFILE%";

/// What every report says about the run, given once at the start.
#[derive(Clone, Debug)]
pub struct Config {
    /// The folder the reports go in.
    pub dir: PathBuf,
    /// The program's version, as the report shows it.
    pub version: String,
    /// The settings the run started with, as text.
    pub settings: String,
}

/// What happened.
#[derive(Clone, Debug)]
pub enum Kind {
    /// A panic: its message and where it was raised.
    Panic { message: String, location: String },
    /// A fault the host does not handle: the exception's code, the address of the host code,
    /// and for an access violation whether it wrote and which address it touched.
    Fault { code: u32, at: usize, access: Option<(bool, usize)> },
    /// An error the program ends itself over, with a message (the renderer cannot go on, the
    /// game's files are not there).
    Error { message: String },
    /// The C runtime's `abort()`, called by code that is not Rust's (a driver, a library).
    Abort,
}

/// A crash as the failing thread hands it over.
struct Crash {
    kind: Kind,
    /// The failing thread's name.
    thread: String,
    /// The guest CPU state of the failing thread, if it runs guest code. The thread waits
    /// while the report is written, so the state stays where it is.
    cpu: Option<*const Cpu>,
}

// The pointer is only read while the thread it belongs to waits for the report.
unsafe impl Send for Crash {}

/// The crash to report, and, once its report is done, the file (if one could be written).
type Slot = (Option<Crash>, Option<Option<PathBuf>>);

struct Reporter {
    config: Config,
    /// The guest's memory, once it exists.
    mem: OnceLock<Mem>,
    slot: Mutex<Slot>,
    wake: Condvar,
}

/// The name of the thread that writes the reports.
const REPORTER_THREAD: &str = "crash-report";

static REPORTER: OnceLock<Reporter> = OnceLock::new();
static REPORTED: AtomicBool = AtomicBool::new(false);
static NOTES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Keeps a line about something that went wrong during the run without ending it (a save that
/// could not be written), for a report if the run crashes later. The same line is kept once.
pub fn note(line: impl Into<String>) {
    keep(&mut NOTES.lock().unwrap_or_else(|e| e.into_inner()), line.into());
}

/// Adds `line` to `notes` unless it is there or there are enough.
fn keep(notes: &mut Vec<String>, line: String) {
    if notes.len() < NOTES_KEPT && !notes.contains(&line) {
        notes.push(line);
    }
}

/// The run's notes. Another thread adding one is waited for a moment; a thread that crashed
/// holding them is not: then there are none.
pub(crate) fn notes() -> Vec<String> {
    for _ in 0..1000 {
        match NOTES.try_lock() {
            Ok(notes) => return notes.clone(),
            Err(std::sync::TryLockError::Poisoned(poisoned)) => return poisoned.into_inner().clone(),
            Err(std::sync::TryLockError::WouldBlock) => std::thread::yield_now(),
        }
    }
    Vec::new()
}

/// The player's home folder as the system gives it, and on Windows its short (8.3) form too,
/// which a long name or one with a space has and some paths (the temporary folder's) use;
/// none if it is a whole drive or the root, which would hide every path.
fn home_folders() -> Vec<String> {
    let Ok(home) = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) else { return Vec::new() };
    let home = home.trim_end_matches(['\\', '/']).to_string();
    if home.len() <= 3 {
        return Vec::new();
    }
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut homes = vec![home];
    #[cfg(windows)]
    if let Some(short) = short_path(&homes[0])
        && !short.eq_ignore_ascii_case(&homes[0])
    {
        homes.push(short);
    }
    homes
}

/// The short (8.3) form of a path, as Windows gives it.
#[cfg(windows)]
fn short_path(path: &str) -> Option<String> {
    unsafe extern "system" {
        fn GetShortPathNameW(long: *const u16, short: *mut u16, len: u32) -> u32;
    }
    let long: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let mut short = vec![0u16; 1024];
    // SAFETY: both buffers are as long as said; the long one ends in a zero.
    let len = unsafe { GetShortPathNameW(long.as_ptr(), short.as_mut_ptr(), short.len() as u32) } as usize;
    (len > 0 && len < short.len()).then(|| String::from_utf16_lossy(&short[..len]))
}

/// `text` with the home folder `home` written as `%USERPROFILE%` wherever a path starts in it:
/// as Windows writes it, with forward slashes, and with the doubled backslashes of a string in
/// a TOML file; in any case of letters, as Windows reads paths. Only the whole folder: the home
/// `C:\Users\Al` leaves `C:\Users\Alex` alone.
fn hide_home(text: &str, home: &str) -> String {
    let home = home.trim_end_matches(['\\', '/']);
    if home.len() <= 3 {
        return text.to_string();
    }
    let mut out = text.to_string();
    let mut forms = vec![home.to_string(), home.replace('\\', "/"), home.replace('\\', "\\\\")];
    forms.dedup();
    for form in forms {
        out = replace_folder(&out, &form, HOME);
    }
    out
}

/// Whether a folder's name ends where `rest` starts: at the end, a separator, a space, a quote
/// or a mark that ends a phrase; not at a letter, a digit or a mark that names often carry on
/// with (`Al.Smith`, `Al-Smith`, `Al_2`), though a full stop that ends a sentence ends it.
fn name_ends_at(rest: &str) -> bool {
    let mut chars = rest.chars();
    match chars.next() {
        None => true,
        Some('.') => chars.next().is_none_or(char::is_whitespace),
        Some(c) => !(c.is_alphanumeric() || matches!(c, '-' | '_' | '~' | '(' | '@' | '#' | '$' | '&' | '+' | '=' | '!' | '{')),
    }
}

/// `text` with `folder` (matched in any case of its letters, not only A to Z: `José` is
/// `JOSÉ`, as Windows reads names; and only where its last name ends: [`name_ends_at`])
/// replaced by `with`.
fn replace_folder(text: &str, folder: &str, with: &str) -> String {
    let needle: String = folder.chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return text.to_string();
    }
    // Lowercased a letter at a time, which may change how many bytes it takes; `from` has, for
    // each byte of `lower` that starts a letter's lowercase, where that letter is in `text`
    // (and the end of `text` after the last), so that a place found in `lower` is a place in
    // `text` when it starts and ends at whole letters.
    let mut lower = String::with_capacity(text.len());
    let mut from = Vec::with_capacity(text.len() + 1);
    for (i, c) in text.char_indices() {
        let begin = lower.len();
        lower.extend(c.to_lowercase());
        from.extend((begin..lower.len()).map(|b| (b == begin).then_some(i)));
    }
    from.push(Some(text.len()));
    let mut out = String::with_capacity(text.len());
    let (mut at, mut search) = (0, 0);
    while let Some(found) = lower[search..].find(&needle) {
        let (low_start, low_end) = (search + found, search + found + needle.len());
        let (Some(start), Some(end)) = (from[low_start], from[low_end]) else {
            // Part of one letter's lowercase (`İ` is `i` and a dot above): not this folder.
            search = low_start + lower[low_start..].chars().next().map_or(1, char::len_utf8);
            continue;
        };
        let whole = name_ends_at(&text[end..]);
        out.push_str(&text[at..start]);
        out.push_str(if whole { with } else { &text[start..end] });
        (at, search) = (end, low_end);
    }
    out.push_str(&text[at..]);
    out
}

type PanicHook = Box<dyn Fn(&std::panic::PanicHookInfo<'_>) + Sync + Send + 'static>;

/// The panic hook that was in place before [`install`]'s (the standard library's, which prints
/// the message).
static PRINT_PANIC: OnceLock<PanicHook> = OnceLock::new();

/// Prints a panic's message as the hook before [`install`]'s did. False if `install` has not
/// put its own hook in place (the one there then is still that hook).
pub fn print_panic(info: &std::panic::PanicHookInfo<'_>) -> bool {
    PRINT_PANIC.get().map(|print| print(info)).is_some()
}

/// Starts keeping crash reports: from now on a panic (see [`report_panic`]), an unhandled
/// fault, an abort or an error given to [`report_error`] writes one. `mem`: the guest's memory,
/// for the guest threads' state, if it exists yet (else see [`attach_memory`]).
pub fn install(config: Config, mem: Option<Mem>) {
    let reporter = Reporter { config, mem: OnceLock::new(), slot: Mutex::new((None, None)), wake: Condvar::new() };
    if let Some(mem) = mem {
        let _ = reporter.mem.set(mem);
    }
    if REPORTER.set(reporter).is_err() {
        return;
    }
    let spawned = std::thread::Builder::new().name(REPORTER_THREAD.into()).spawn(|| {
        let reporter = REPORTER.get().expect("set above");
        let mut slot = reporter.slot.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(crash) = slot.0.take() {
                // Written with the lock let go: if writing stalls (the failing thread may hold
                // a lock the writing needs), the failing thread's wait still ends in time.
                drop(slot);
                let written = write_report(reporter, &crash);
                slot = reporter.slot.lock().unwrap_or_else(|e| e.into_inner());
                slot.1 = Some(written);
                reporter.wake.notify_all();
            }
            slot = reporter.wake.wait(slot).unwrap_or_else(|e| e.into_inner());
        }
    });
    if spawned.is_ok() {
        #[cfg(any(windows, target_os = "linux"))]
        fault::install();
        // Until the machine puts its own in place (which adds the guest's state; see
        // `sb4_hw::install`), a panic is reported as it is.
        if PRINT_PANIC.set(std::panic::take_hook()).is_ok() {
            std::panic::set_hook(Box::new(|info| {
                print_panic(info);
                report_panic(info);
            }));
        }
    }
}

/// Gives the reports the guest's memory, made after [`install`]: from now on they have the
/// guest threads' state.
pub fn attach_memory(mem: Mem) {
    if let Some(reporter) = REPORTER.get() {
        let _ = reporter.mem.set(mem);
    }
}

/// Reports an error the program is about to end itself over (after its message is printed),
/// and says where the report is. Nothing is written before [`install`].
pub fn report_error(message: &str) {
    announce(report(Kind::Error { message: message.to_string() }));
}

/// Hands a crash to the reporting thread and waits for its report. Only the first crash of a
/// run is reported: what follows it is the same failure going on. Returns the report's file.
fn report(kind: Kind) -> Option<PathBuf> {
    let reporter = REPORTER.get()?;
    if REPORTED.swap(true, Ordering::AcqRel) {
        // A failure after the first (often its consequence, on another thread): not reported,
        // but the first one's report is given its time before this thread ends the program.
        // (Not on the reporting thread itself, which would wait for its own work.)
        if std::thread::current().name() != Some(REPORTER_THREAD) {
            let slot = reporter.slot.lock().unwrap_or_else(|e| e.into_inner());
            let _ = reporter.wake.wait_timeout_while(slot, WAIT, |slot| slot.1.is_none());
        }
        return None;
    }
    let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
    let mut cpu = None;
    crate::sched::with_current_cpu(|c| cpu = Some(c as *const Cpu));
    let mut slot = reporter.slot.lock().unwrap_or_else(|e| e.into_inner());
    slot.0 = Some(Crash { kind, thread, cpu });
    reporter.wake.notify_all();
    let (slot, _) = reporter.wake.wait_timeout_while(slot, WAIT, |slot| slot.1.is_none()).unwrap_or_else(|e| e.into_inner());
    slot.1.clone().flatten()
}

/// Reports a panic (from the panic hook, after its message is printed) and says where the
/// report is.
pub fn report_panic(info: &std::panic::PanicHookInfo) {
    let payload = info.payload();
    let message = payload.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_else(|| "(no message)".into());
    let location = info.location().map(|l| l.to_string()).unwrap_or_else(|| "an unknown place".into());
    announce(report(Kind::Panic { message, location }));
}

fn announce(file: Option<PathBuf>) {
    if let Some(file) = file {
        eprintln!("[crash] a report of this was written to {}", file.display());
    }
}

/// The signals a report names (Linux: a fault's code is its signal).
#[cfg(not(windows))]
fn fault_name(code: u32) -> &'static str {
    match code as i32 {
        libc::SIGSEGV => "segmentation fault",
        libc::SIGBUS => "bus error",
        libc::SIGILL => "illegal instruction",
        libc::SIGFPE => "arithmetic fault",
        _ => "fault",
    }
}

/// The exception codes a report names.
#[cfg(windows)]
fn fault_name(code: u32) -> &'static str {
    match code {
        0xC000_0005 => "access violation",
        0xC000_0006 => "in-page error (a file could not be read from the disk)",
        0xC000_001D => "illegal instruction",
        0xC000_008C => "array bounds exceeded",
        0xC000_0094 => "integer division by zero",
        0xC000_0096 => "privileged instruction",
        0xC000_00FD => "stack overflow",
        0xC000_0374 => "heap corruption",
        0xC000_0409 => "stack buffer overrun",
        0xE06D_7363 => "C++ exception",
        _ => "exception",
    }
}

/// One line saying what happened.
fn describe(kind: &Kind, mem: Option<Mem>) -> String {
    match kind {
        Kind::Panic { message, location } => format!("panic at {location}: {message}"),
        Kind::Error { message } => format!("the program ended itself over an error: {message}"),
        Kind::Abort if cfg!(windows) => "abort() was called (by code that is not the program's own Rust: a driver or a library)".into(),
        Kind::Abort => "abort() was called (by a driver or a library, or by Rust's own after a failure it printed)".into(),
        Kind::Fault { code, at, access } => {
            let mut text = match cfg!(windows) {
                true => format!("{} ({code:#010x}) in host code at {at:#x}", fault_name(*code)),
                false => format!("{} (signal {code}) in host code at {at:#x}", fault_name(*code)),
            };
            if let Some((write, address)) = access {
                let did = if *write { "writing" } else { "reading" };
                match mem.and_then(|m| m.physical_of(*address)) {
                    Some(physical) => {
                        let _ = write!(text, ", {did} guest physical address {physical:#010x}, outside the console's memory");
                    }
                    None => {
                        let _ = write!(text, ", {did} host address {address:#x}");
                    }
                }
            }
            text
        }
    }
}

/// The whole report as text, with the home folder hidden in each of its forms `homes` (see
/// [`hide_home`]).
#[allow(clippy::too_many_arguments)]
fn compose(config: &Config, mem: Option<Mem>, crash: &Crash, when: &str, log: &[String], log_from: &str, notes: &[String], homes: &[String]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Starship crash report");
    let _ = writeln!(out, "When:     {when}");
    let _ = writeln!(out, "Version:  {}", config.version);
    let _ = writeln!(out, "Program:  {}", std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default());
    let _ = writeln!(out, "Options:  {}", std::env::args().skip(1).collect::<Vec<_>>().join(" "));
    let _ = writeln!(out, "System:   {}", std::env::consts::OS);
    let _ = writeln!(out);
    let _ = writeln!(out, "What happened");
    let _ = writeln!(out, "  {}", describe(&crash.kind, mem));
    let _ = writeln!(out, "  on the thread \"{}\"", crash.thread);
    let _ = writeln!(out);
    if !notes.is_empty() {
        let _ = writeln!(out, "Noted during the run");
        for line in notes {
            let _ = writeln!(out, "  {line}");
        }
        let _ = writeln!(out);
    }
    let _ = writeln!(out, "Guest state");
    match crash.cpu {
        // SAFETY: the failing thread, whose state this is, waits until the report is written.
        Some(cpu) => diag::write_cpu(&mut out, unsafe { &*cpu }),
        None => {
            let _ = writeln!(out, "  (this thread was not running the game's code)");
            if let Some(mem) = mem {
                diag::write_threads(&mut out, mem);
            }
        }
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "Settings the game started with");
    for line in config.settings.lines() {
        let _ = writeln!(out, "  {line}");
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "Last lines of the log ({log_from})");
    for line in log {
        let _ = writeln!(out, "  {line}");
    }
    for home in homes {
        out = hide_home(&out, home);
    }
    out
}

fn write_report(reporter: &Reporter, crash: &Crash) -> Option<PathBuf> {
    let (log, log_from) = last_log_lines(LOG_LINES);
    let (stamp, when) = now_stamps();
    let text = compose(&reporter.config, reporter.mem.get().copied(), crash, &when, &log, &log_from, &notes(), &home_folders());
    let dir = &reporter.config.dir;
    let written = (|| {
        std::fs::create_dir_all(dir)?;
        let mut path = dir.join(format!("{PREFIX}{stamp}.txt"));
        let mut again = 2;
        while path.exists() {
            path = dir.join(format!("{PREFIX}{stamp}-{again}.txt"));
            again += 1;
        }
        std::fs::write(&path, text)?;
        Ok::<_, std::io::Error>(path)
    })();
    match written {
        Ok(path) => {
            prune(dir, KEPT);
            Some(path)
        }
        Err(e) => {
            eprintln!("[crash] no report could be written in {}: {e}", dir.display());
            None
        }
    }
}

/// Whether `name` is a report: the prefix, `YYYYMMDD-HHMMSS`, perhaps `-N`, `.txt`.
pub fn is_report(name: &str) -> bool {
    let Some(rest) = name.strip_prefix(PREFIX).and_then(|rest| rest.strip_suffix(".txt")) else { return false };
    if !rest.is_ascii() {
        return false;
    }
    let (stamp, again) = rest.split_at(rest.len().min(15));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    stamp.len() == 15 && digits(&stamp[..8]) && stamp.as_bytes()[8] == b'-' && digits(&stamp[9..]) && (again.is_empty() || again.strip_prefix('-').is_some_and(digits))
}

/// Deletes the oldest reports in `dir` beyond `kept`; any other file is left alone.
fn prune(dir: &Path, kept: usize) {
    crate::saves::prune_oldest(dir, kept, is_report);
}

/// Now, as a report's name has it (`YYYYMMDD-HHMMSS`) and as its text has it.
fn now_stamps() -> (String, String) {
    let (y, mo, d, h, mi, s) = crate::saves::local_time();
    (format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}"), format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}"))
}

/// The last `count` lines of `text` that say something.
fn tail_lines(text: &str, count: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().map(str::trim_end).filter(|l| !l.is_empty()).collect();
    lines[lines.len().saturating_sub(count)..].iter().map(|l| l.to_string()).collect()
}

/// The log's last lines, and where they were read from: the file the error output goes to.
#[cfg(not(windows))]
fn last_log_lines(count: usize) -> (Vec<String>, String) {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(path) = std::fs::read_link("/proc/self/fd/2") else { return (Vec::new(), "the program has no log output".into()) };
    if !std::fs::metadata(&path).is_ok_and(|m| m.is_file()) {
        return (Vec::new(), "the log goes to a terminal or another program, which has them".into());
    }
    // (The most of a log file that is read for its last lines.)
    let tail = std::fs::File::open(&path).and_then(|mut file| {
        let len = file.metadata()?.len();
        file.seek(SeekFrom::Start(len.saturating_sub(256 << 10)))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    });
    match tail {
        Ok(text) => (tail_lines(&text, count), format!("from {}", path.display())),
        Err(e) => (Vec::new(), format!("{} could not be read: {e}", path.display())),
    }
}

#[cfg(windows)]
fn last_log_lines(count: usize) -> (Vec<String>, String) {
    log::last_lines(count)
}

#[cfg(windows)]
mod log {
    use super::tail_lines;
    use core::ffi::c_void;
    use std::io::{Read, Seek, SeekFrom};

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Coord {
        x: i16,
        y: i16,
    }

    /// `CONSOLE_SCREEN_BUFFER_INFO`.
    #[repr(C)]
    #[derive(Default)]
    struct ScreenInfo {
        size: Coord,
        cursor: Coord,
        attributes: u16,
        window: [i16; 4],
        largest: Coord,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> *mut c_void;
        fn GetFileType(handle: *mut c_void) -> u32;
        fn GetFinalPathNameByHandleW(handle: *mut c_void, path: *mut u16, len: u32, flags: u32) -> u32;
        fn GetConsoleScreenBufferInfo(handle: *mut c_void, info: *mut ScreenInfo) -> i32;
        fn ReadConsoleOutputCharacterW(handle: *mut c_void, text: *mut u16, len: u32, at: Coord, read: *mut u32) -> i32;
    }

    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const FILE_TYPE_DISK: u32 = 1;
    const FILE_TYPE_CHAR: u32 = 2;
    /// The most of a log file that is read for its last lines.
    const TAIL_BYTES: u64 = 256 << 10;

    /// The last lines of what the program wrote to its error output: read back from the file
    /// it goes to, or from the console's screen buffer.
    pub fn last_lines(count: usize) -> (Vec<String>, String) {
        // SAFETY: plain calls on the process's own standard handle, with buffers of the sizes given.
        unsafe {
            let handle = GetStdHandle(STD_ERROR_HANDLE);
            if handle.is_null() || handle as isize == -1 {
                return (Vec::new(), "the program has no log output".into());
            }
            match GetFileType(handle) {
                FILE_TYPE_DISK => {
                    let mut wide = [0u16; 1024];
                    let len = GetFinalPathNameByHandleW(handle, wide.as_mut_ptr(), wide.len() as u32, 0) as usize;
                    if len == 0 || len >= wide.len() {
                        return (Vec::new(), "the log file's name could not be told".into());
                    }
                    let path = String::from_utf16_lossy(&wide[..len]);
                    // As a path is usually written: without the prefix for long paths.
                    let path = match (path.strip_prefix(r"\\?\UNC\"), path.strip_prefix(r"\\?\")) {
                        (Some(share), _) => format!(r"\\{share}"),
                        (None, Some(plain)) => plain.to_string(),
                        (None, None) => path,
                    };
                    match file_tail(&path) {
                        Ok(text) => (tail_lines(&text, count), format!("from {path}")),
                        Err(e) => (Vec::new(), format!("{path} could not be read: {e}")),
                    }
                }
                FILE_TYPE_CHAR => {
                    let mut info = ScreenInfo::default();
                    if GetConsoleScreenBufferInfo(handle, &mut info) == 0 || info.size.x <= 0 {
                        return (Vec::new(), "the console's text could not be read".into());
                    }
                    let width = info.size.x as usize;
                    let last = info.cursor.y.max(0);
                    let first = (last as usize).saturating_sub(count * 2) as i16;
                    let mut text = String::new();
                    let mut row = vec![0u16; width];
                    for y in first..=last {
                        let mut read = 0u32;
                        if ReadConsoleOutputCharacterW(handle, row.as_mut_ptr(), width as u32, Coord { x: 0, y }, &mut read) == 0 {
                            continue;
                        }
                        text.push_str(String::from_utf16_lossy(&row[..read as usize]).trim_end());
                        text.push('\n');
                    }
                    (tail_lines(&text, count), "from the console, as it showed them".into())
                }
                _ => (Vec::new(), "the log goes to another program, which has them".into()),
            }
        }
    }

    fn file_tail(path: &str) -> std::io::Result<String> {
        let mut file = std::fs::File::open(path)?;
        let len = file.metadata()?.len();
        file.seek(SeekFrom::Start(len.saturating_sub(TAIL_BYTES)))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

/// Faults the host does not handle: the top-level exception filter, which Windows calls when
/// no handler took an exception, just before it ends the program.
#[cfg(windows)]
mod fault {
    use super::{Kind, announce, report};
    use core::ffi::c_void;

    #[repr(C)]
    struct ExceptionRecord {
        code: u32,
        flags: u32,
        next: *mut ExceptionRecord,
        address: *mut c_void,
        parameter_count: u32,
        information: [usize; 15],
    }

    #[repr(C)]
    struct ExceptionPointers {
        record: *mut ExceptionRecord,
        context: *mut c_void,
    }

    type Filter = unsafe extern "system" fn(*mut ExceptionPointers) -> i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetUnhandledExceptionFilter(filter: Option<Filter>) -> Option<Filter>;
    }

    // The C runtime's, which Rust's standard library links on Windows.
    unsafe extern "C" {
        fn signal(sig: i32, handler: usize) -> usize;
    }

    const ACCESS_VIOLATION: u32 = 0xC000_0005;
    const CONTINUE_SEARCH: i32 = 0;
    const SIGABRT: i32 = 22;

    pub fn install() {
        // SAFETY: the filter and the handler are plain functions that live as long as the
        // program.
        unsafe {
            SetUnhandledExceptionFilter(Some(filter));
            signal(SIGABRT, aborted as extern "C" fn(i32) as usize);
        }
    }

    /// The C runtime's `abort()` (Rust's own abort is a fast fail no handler in the program
    /// sees): reported, then the runtime ends the program as it would have.
    extern "C" fn aborted(_sig: i32) {
        announce(report(Kind::Abort));
    }

    /// Hands the fault over to be reported, then lets Windows end the program as it would.
    /// Kept small: after a stack overflow there is little stack to run on.
    unsafe extern "system" fn filter(info: *mut ExceptionPointers) -> i32 {
        // SAFETY: Windows hands the filter a valid record for the exception being raised.
        let record = unsafe { &*(*info).record };
        let access = (record.code == ACCESS_VIOLATION && record.parameter_count >= 2).then(|| (record.information[0] == 1, record.information[1]));
        announce(report(Kind::Fault { code: record.code, at: record.address as usize, access }));
        CONTINUE_SEARCH
    }
}

/// Faults the host does not handle (Linux): signal handlers for the faults and for `abort()`,
/// which report, then put back what was there before (Rust's own, which tells a stack
/// overflow, or the system's) and let the fault come again, to end the program as it would
/// have. They run on the thread's signal stack, which Rust gives every thread it starts.
#[cfg(target_os = "linux")]
mod fault {
    use super::{Kind, announce, report};
    use core::ffi::c_void;
    use std::sync::OnceLock;

    const FAULTS: [libc::c_int; 4] = [libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGFPE];

    /// What each signal was handled by before.
    static BEFORE: OnceLock<Vec<(libc::c_int, libc::sigaction)>> = OnceLock::new();

    pub fn install() {
        let mut before = Vec::new();
        // SAFETY: the handlers are plain functions that live as long as the program; each
        // structure is filled before it is given.
        unsafe {
            for (signal, handler) in FAULTS.iter().map(|&s| (s, faulted as *const () as usize)).chain([(libc::SIGABRT, aborted as *const () as usize)]) {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = handler;
                action.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
                libc::sigemptyset(&mut action.sa_mask);
                let mut old: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(signal, &action, &mut old) == 0 {
                    before.push((signal, old));
                }
            }
        }
        let _ = BEFORE.set(before);
    }

    /// Puts back what handled `signal` before.
    fn put_back(signal: libc::c_int) {
        if let Some((_, old)) = BEFORE.get().and_then(|b| b.iter().find(|(s, _)| *s == signal)) {
            // SAFETY: `old` is what the system handed back for this signal.
            unsafe { libc::sigaction(signal, old, std::ptr::null_mut()) };
        }
    }

    /// The C runtime's `abort()` (by a driver or a library, or Rust's own after a failure it
    /// has said): reported, then the runtime ends the program as it would have.
    extern "C" fn aborted(signal: libc::c_int, _info: *mut libc::siginfo_t, _context: *mut c_void) {
        announce(report(Kind::Abort));
        put_back(signal);
    }

    /// Hands the fault over to be reported; returning, the fault comes again, to what handled it
    /// before. (Put back only then: a fault on another thread meanwhile waits for this report,
    /// as on Windows.) Kept small: after a stack overflow there is little stack to run on.
    extern "C" fn faulted(signal: libc::c_int, info: *mut libc::siginfo_t, context: *mut c_void) {
        // SAFETY: the system hands the handler the signal's information and the thread's state.
        if unsafe { (*info).si_code } <= 0 {
            // Not a fault but the signal sent (`kill`, `raise`): passed on, unreported, to what
            // handled it before, once this handler returns.
            put_back(signal);
            unsafe { libc::raise(signal) };
            return;
        }
        let (at, wrote) = unsafe { where_and_how(context) };
        let address = unsafe { (*info).si_addr() } as usize;
        let access = matches!(signal, libc::SIGSEGV | libc::SIGBUS).then_some((wrote, address));
        announce(report(Kind::Fault { code: signal as u32, at, access }));
        put_back(signal);
    }

    /// The faulting instruction's address, and whether it wrote, from the thread's state.
    #[cfg(target_arch = "x86_64")]
    unsafe fn where_and_how(context: *mut c_void) -> (usize, bool) {
        if context.is_null() {
            return (0, false);
        }
        let state = unsafe { &(*(context as *const libc::ucontext_t)).uc_mcontext };
        // The page fault's error code says a write in its second bit.
        (state.gregs[libc::REG_RIP as usize] as usize, state.gregs[libc::REG_ERR as usize] & 2 != 0)
    }

    #[cfg(not(target_arch = "x86_64"))]
    unsafe fn where_and_how(_context: *mut c_void) -> (usize, bool) {
        (0, false)
    }
}

/// Development aid, `SB4_CRASH=<kind>@<seconds>`: fails on purpose that long after the start,
/// to see the report that is kept: `panic` (a panic on a thread of the host's), `fault` (a
/// write through a null pointer), `overflow` (a thread that runs out of stack), `guest-panic`
/// and `guest-fault` (a panic, and a read outside the console's memory, on the thread running
/// the game's code, at its next poll point).
pub fn crash_on_request() {
    let Ok(text) = std::env::var("SB4_CRASH") else { return };
    let Some((kind, seconds)) = text.split_once('@').and_then(|(kind, at)| Some((kind.to_string(), at.parse::<f64>().ok().filter(|s| (0.0..=86_400.0).contains(s))?))) else {
        eprintln!("[crash] SB4_CRASH takes <panic|fault|overflow|guest-panic|guest-fault>@<seconds>, not {text}");
        return;
    };
    let _ = std::thread::Builder::new().name("crash-on-request".into()).stack_size(256 << 10).spawn(move || {
        std::thread::sleep(Duration::from_secs_f64(seconds));
        eprintln!("[crash] SB4_CRASH: failing on purpose ({kind})");
        match kind.as_str() {
            "panic" => panic!("SB4_CRASH asked for a panic"),
            // SAFETY: none: this is the fault asked for.
            "fault" => unsafe { std::ptr::null_mut::<u32>().write_volatile(1) },
            "overflow" => {
                #[allow(unconditional_recursion)]
                fn deeper(n: u64) -> u64 {
                    let pad = std::hint::black_box([n; 64]);
                    deeper(n + 1) + pad[0]
                }
                std::hint::black_box(deeper(0));
            }
            "guest-panic" => crate::sched::fail_at_next_poll(false),
            "guest-fault" => crate::sched::fail_at_next_poll(true),
            other => eprintln!("[crash] SB4_CRASH: no such kind as {other}"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sb4-hw-crash-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn config(dir: &Path) -> Config {
        Config { dir: dir.to_path_buf(), version: "0.1.0 (abc1234)".into(), settings: "version = 2\n[graphics]\nmsaa = 4\n".into() }
    }

    fn reporter(dir: &Path) -> Reporter {
        Reporter { config: config(dir), mem: OnceLock::new(), slot: Mutex::new((None, None)), wake: Condvar::new() }
    }

    fn panic_on(thread: &str) -> Crash {
        Crash { kind: Kind::Panic { message: "index out of bounds".into(), location: "src/lib.rs:10:5".into() }, thread: thread.into(), cpu: None }
    }

    #[test]
    fn a_report_says_what_happened_with_the_version_the_settings_and_the_log() {
        let log = vec!["sound on Speakers".to_string(), "error: something".to_string()];
        let text = compose(&config(Path::new("x")), None, &panic_on("guest-main"), "2026-12-14 10:15:00", &log, "from game.log", &[], &[]);
        for part in [
            "Starship crash report",
            "When:     2026-12-14 10:15:00",
            "Version:  0.1.0 (abc1234)",
            "  panic at src/lib.rs:10:5: index out of bounds",
            "  on the thread \"guest-main\"",
            "  (this thread was not running the game's code)",
            "  [graphics]",
            "  msaa = 4",
            "Last lines of the log (from game.log)",
            "  error: something",
        ] {
            assert!(text.contains(part), "missing {part:?} in:\n{text}");
        }
    }

    #[test]
    fn the_home_folder_is_hidden_wherever_a_path_in_the_report_starts_there() {
        let home = r"C:\Users\Al Smith";
        let settings = "[game]\nextracted_dir = 'C:\\Users\\Al Smith\\Games\\smg2'\ndisc_image = \"C:\\\\Users\\\\Al Smith\\\\iso\\\\smg2.iso\"\n";
        let config = Config { dir: PathBuf::from("x"), version: "0.1.0".into(), settings: settings.into() };
        let log = vec![
            r"game files from c:\users\al smith\Games\smg2\DATA, saves in C:/Users/Al Smith/nand".to_string(),
            r"another player's folder C:\Users\Al Smithers stays".to_string(),
            r"temporary files in C:\Users\ALSMIT~1\AppData\Local\Temp".to_string(),
        ];
        let notes = vec!["the save could not be written: the disk is full".to_string()];
        let text = compose(&config, None, &panic_on("guest-main"), "now", &log, r"from C:\Users\Al Smith\AppData\game.log", &notes, &[home.to_string(), r"C:\Users\ALSMIT~1".to_string()]);
        for part in [
            r"  extracted_dir = '%USERPROFILE%\Games\smg2'",
            r#"  disc_image = "%USERPROFILE%\\iso\\smg2.iso""#,
            r"  game files from %USERPROFILE%\Games\smg2\DATA, saves in %USERPROFILE%/nand",
            r"Last lines of the log (from %USERPROFILE%\AppData\game.log)",
            r"C:\Users\Al Smithers stays",
            r"temporary files in %USERPROFILE%\AppData\Local\Temp",
            "Noted during the run\n  the save could not be written: the disk is full\n",
        ] {
            assert!(text.contains(part), "missing {part:?} in:\n{text}");
        }
        assert!(!text.to_ascii_lowercase().contains(r"al smith\"), "{text}");
        assert!(!text.to_ascii_lowercase().contains("al smith/"), "{text}");
        // The program's own place and options, read from the system, are hidden the same way.
        let exe = std::env::current_exe().unwrap();
        let folder = exe.parent().unwrap().to_string_lossy().into_owned();
        let text = compose(&config, None, &panic_on("guest-main"), "now", &[], "none", &[], std::slice::from_ref(&folder));
        assert!(text.contains(&format!("Program:  {HOME}")), "{text}");
        assert!(!text.contains(&folder), "{text}");
        // Only where the name ends: other folders whose names carry on are left alone.
        let home = r"C:\Users\Al";
        for (text, hidden) in [
            (r"C:\Users\Al\x", r"%USERPROFILE%\x"),
            (r"C:\Users\Al", "%USERPROFILE%"),
            (r"'C:\Users\Al', C:/Users/Al.", "'%USERPROFILE%', %USERPROFILE%."),
            (r"in C:\Users\Al now", "in %USERPROFILE% now"),
            (r"C:\Users\Alex C:\Users\Al.Smith C:\Users\Al-Smith C:\Users\Al_2", r"C:\Users\Alex C:\Users\Al.Smith C:\Users\Al-Smith C:\Users\Al_2"),
            (r"\\?\C:\Users\Al\x", r"\\?\%USERPROFILE%\x"),
        ] {
            assert_eq!(hide_home(text, home), hidden);
        }
        // Letters past A to Z in any case too, as Windows reads names; a letter whose lowercase
        // is two (`İ`) is not a part of one.
        for (text, home, hidden) in [
            (r"C:\USERS\JOSÉ\AppData", r"C:\Users\José", r"%USERPROFILE%\AppData"),
            (r"c:\users\straße\x und C:\Users\STRASSE\x", r"C:\Users\Straße", r"%USERPROFILE%\x und C:\Users\STRASSE\x"),
            (r"C:\Users\JOSÉA\x", r"C:\Users\José", r"C:\Users\JOSÉA\x"),
            (r"C:\Users\İ\x C:\Users\I\x", r"C:\Users\i", r"C:\Users\İ\x %USERPROFILE%\x"),
            (r"C:\Users\Ål\x ok", r"C:\Users\ål", r"%USERPROFILE%\x ok"),
        ] {
            assert_eq!(hide_home(text, home), hidden, "{text}");
        }
        // A home that is a whole drive hides nothing; no home, nothing either.
        assert_eq!(hide_home(r"C:\Users\x", r"C:\"), r"C:\Users\x");
        assert_eq!(hide_home(r"C:\Users\x", ""), r"C:\Users\x");
    }

    #[test]
    fn a_note_is_kept_once_and_only_so_many() {
        let mut notes = Vec::new();
        for _ in 0..3 {
            keep(&mut notes, "the same line".into());
        }
        assert_eq!(notes, ["the same line"]);
        for n in 0..NOTES_KEPT + 5 {
            keep(&mut notes, format!("line {n}"));
        }
        assert_eq!(notes.len(), NOTES_KEPT);
        assert_eq!(notes.last().unwrap(), &format!("line {}", NOTES_KEPT - 2), "the first ones");
        // The run's own list takes them the same way.
        note("crash-test: a note");
        assert!(super::notes().iter().any(|n| n == "crash-test: a note"));
    }

    #[test]
    fn faults_are_named_and_a_guest_access_is_told_from_a_host_one() {
        // The system's code for a bad access, and how a report names it.
        #[cfg(windows)]
        let (bad_access, named) = (0xC000_0005, "access violation (0xc0000005)");
        #[cfg(not(windows))]
        let (bad_access, named) = (libc::SIGSEGV as u32, "segmentation fault (signal 11)");
        let null = Kind::Fault { code: bad_access, at: 0x7FF6_1234_5678, access: Some((true, 0)) };
        assert_eq!(describe(&null, None), format!("{named} in host code at 0x7ff612345678, writing host address 0x0"));
        #[cfg(windows)]
        {
            let overflow = Kind::Fault { code: 0xC000_00FD, at: 0x10, access: None };
            assert_eq!(describe(&overflow, None), "stack overflow (0xc00000fd) in host code at 0x10");
            assert_eq!(describe(&Kind::Fault { code: 0x1234, at: 0, access: None }, None), "exception (0x00001234) in host code at 0x0");
        }
        #[cfg(not(windows))]
        assert_eq!(describe(&Kind::Fault { code: 99, at: 0, access: None }, None), "fault (signal 99) in host code at 0x0");
        assert_eq!(describe(&Kind::Error { message: "no Vulkan device".into() }, None), "the program ended itself over an error: no Vulkan device");
        assert!(describe(&Kind::Abort, None).starts_with("abort() was called"));
        // An address inside the guest's reserved space is given as the guest's.
        let mem = Mem::new();
        let inside = mem.bytes(0x8000_0000, 1).unwrap().as_ptr() as usize + 0x0400_0000;
        let read = Kind::Fault { code: bad_access, at: 0x10, access: Some((false, inside)) };
        assert_eq!(describe(&read, Some(mem)), format!("{named} in host code at 0x10, reading guest physical address 0x04000000, outside the console's memory"));
    }

    #[test]
    fn the_guest_state_of_the_failing_thread_is_in_the_report() {
        let mem = Mem::new();
        let mut cpu = Cpu::new(mem);
        cpu.lr = 0x8012_3456;
        cpu.r[3] = 0xDEAD_BEEF;
        let crash = Crash { cpu: Some(&*cpu as *const Cpu), ..panic_on("guest-main") };
        let text = compose(&config(Path::new("x")), Some(mem), &crash, "now", &[], "none", &[], &[]);
        assert!(text.contains("lr 80123456"), "{text}");
        assert!(text.contains("r3  deadbeef"), "{text}");
        assert!(text.contains("guest call stack: 80123456"), "{text}");
        assert!(text.contains("guest threads"), "{text}");
    }

    #[test]
    fn reports_are_written_dated_and_only_the_newest_are_kept() {
        let dir = temp("kept");
        std::fs::create_dir_all(&dir).unwrap();
        let now = std::time::SystemTime::now();
        for i in 0..KEPT + 3 {
            let path = dir.join(format!("{PREFIX}20201214-10{i:02}00.txt"));
            std::fs::write(&path, "old").unwrap();
            // Written in that order, a minute apart, some time ago.
            let written = now - Duration::from_secs(3600) + Duration::from_secs(60 * i as u64);
            std::fs::File::options().write(true).open(&path).unwrap().set_modified(written).unwrap();
        }
        std::fs::write(dir.join("notes.txt"), "mine").unwrap();
        std::fs::write(dir.join("crash-notes.txt"), "mine too").unwrap();
        let reporter = reporter(&dir);
        let path = write_report(&reporter, &panic_on("t")).expect("written");
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert!(is_report(&name), "{name}");
        assert!(std::fs::read_to_string(&path).unwrap().starts_with("Starship crash report"));
        let names = |dir: &Path| -> Vec<String> { std::fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect() };
        let now = names(&dir);
        assert_eq!(now.iter().filter(|n| is_report(n)).count(), KEPT);
        assert!(now.contains(&name), "the new one is among those kept");
        assert!(!now.contains(&format!("{PREFIX}20201214-100000.txt")), "the oldest are gone");
        assert!(now.contains(&"notes.txt".to_string()) && now.contains(&"crash-notes.txt".to_string()), "other files stay");
        // A second report in the same second gets a name of its own.
        let second = write_report(&reporter, &panic_on("t")).expect("written");
        assert_ne!(second, path);
        assert!(path.is_file() && second.is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn report_names_are_told_from_other_files() {
        for (name, is) in [
            ("crash-20261214-101500.txt", true),
            ("crash-20261214-101500-2.txt", true),
            ("crash-20261214-101500.log", false),
            ("crash-notes.txt", false),
            ("playing-20261214-101500.bin", false),
        ] {
            assert_eq!(is_report(name), is, "{name}");
        }
    }

    #[test]
    fn the_last_lines_of_a_log_leave_out_empty_ones() {
        let text = "one\r\n\r\ntwo  \nthree\n\n";
        assert_eq!(tail_lines(text, 2), ["two", "three"]);
        assert_eq!(tail_lines(text, 10), ["one", "two", "three"]);
        assert!(tail_lines("", 5).is_empty());
    }

    #[test]
    fn a_folder_that_cannot_be_made_gives_no_report_and_no_failure() {
        let blocked = temp("blocked");
        std::fs::write(&blocked, b"in the way").unwrap();
        assert_eq!(write_report(&reporter(&blocked), &panic_on("t")), None);
        let _ = std::fs::remove_file(&blocked);
    }
}
