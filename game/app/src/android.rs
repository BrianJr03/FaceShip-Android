//! The game on Android: `SDLActivity` loads the game as a library (`libmain.so`) and calls
//! `SDL_main` on a thread of its own. The arguments are the activity's; `--android-home <dir>`
//! names the app's own folder, where settings, saves and the log go. The library is a package of
//! its own (`game/android`), made from the same source as the program.
use std::ffi::{CStr, c_char, c_int};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::OnceLock;

const HOME_FLAG: &str = "--android-home";
/// `--android-env KEY=VALUE`: an environment variable for the game (its `SB4_*` switches),
/// which an app has no other way to set.
const ENV_FLAG: &str = "--android-env";
/// The HD texture pack, where `sb4` puts it in a checkout, relative to the app's folder.
const HD_PACK: &str = "hd/pack";
const LOG_FILE: &str = "game.log";

/// The app contract this library is built for: the SDL version the APK ships, the arguments and
/// environment above, and the JNI and hook libraries. Bump it here and as `FACESHIP_LIB_CONTRACT`
/// in the app's `GameLibrary.kt` together, whenever either side changes so an old library would
/// misbehave with the new app.
macro_rules! faceship_lib_contract {
    () => {
        1
    };
}

/// The app refuses a library that doesn't export `faceship_contract_v<N>` for its own N; it reads
/// only the name, never the value.
#[unsafe(export_name = concat!("faceship_contract_v", faceship_lib_contract!()))]
pub static FACESHIP_LIB_CONTRACT: u32 = faceship_lib_contract!();

static ARGS: OnceLock<Vec<String>> = OnceLock::new();

/// The activity's arguments, without those above and the program's name.
pub fn arguments() -> Vec<String> {
    ARGS.get().cloned().unwrap_or_default()
}

/// # Safety
/// `argv` holds `argc` C strings, as SDL passes them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn SDL_main(argc: c_int, argv: *const *const c_char) -> c_int {
    let mut args: Vec<String> = (0..usize::try_from(argc).unwrap_or(0))
        .map(|i| unsafe { *argv.add(i) })
        .filter(|p| !p.is_null())
        .map(|p| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
        .skip(1)
        .collect();
    if let Some(at) = args.iter().position(|a| a == HOME_FLAG) {
        let home = args.get(at + 1).map(PathBuf::from);
        args.drain(at..(at + 2).min(args.len()));
        if let Some(home) = home {
            set_home(&home);
        }
    }
    while let Some(at) = args.iter().position(|a| a == ENV_FLAG) {
        let pair = args.get(at + 1).cloned();
        args.drain(at..(at + 2).min(args.len()));
        if let Some((key, value)) = pair.as_deref().and_then(|p| p.split_once('=')) {
            // SAFETY: before the game starts any thread of its own.
            unsafe { std::env::set_var(key, value) };
        }
    }
    let _ = ARGS.set(args);
    if super::main() == ExitCode::SUCCESS { 0 } else { 1 }
}

/// Settings follow `XDG_CONFIG_HOME`, and Android drops stderr: both go to the app's folder.
fn set_home(home: &std::path::Path) {
    let _ = std::fs::create_dir_all(home.join("tmp"));
    // SAFETY: before the game starts any thread of its own.
    unsafe {
        std::env::set_var("HOME", home);
        std::env::set_var("XDG_CONFIG_HOME", home);
        std::env::set_var("TMPDIR", home.join("tmp"));
    }
    let _ = std::env::set_current_dir(home);
    if std::env::var_os("SB4_HD_PACK").is_none() && home.join(HD_PACK).is_dir() {
        // SAFETY: as above.
        unsafe { std::env::set_var("SB4_HD_PACK", home.join(HD_PACK)) };
    }
    match open_log(&home.join(LOG_FILE)) {
        Ok((log, made_anew)) => {
            // SAFETY: both descriptors are open; the file stays open as stdout and stderr.
            unsafe {
                libc::dup2(log.as_raw_fd(), 1);
                libc::dup2(log.as_raw_fd(), 2);
            }
            if let Some(e) = made_anew {
                eprintln!("[log] {LOG_FILE} could not be written ({e}), so it was made anew: copied in by another user?");
            }
        }
        // Nothing the game says reaches a file, so the system log hears why.
        Err(e) => system_log(&format!("{LOG_FILE} could not be opened in {}: {e}; the game's messages are lost", home.display())),
    }
}

/// Opens the log afresh. One the app cannot write (copied in over USB or adb, owned by another
/// user) is deleted and made again, which its folder allows; `Some` says why it was.
fn open_log(path: &std::path::Path) -> std::io::Result<(std::fs::File, Option<std::io::Error>)> {
    match std::fs::File::create(path) {
        Ok(file) => Ok((file, None)),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            std::fs::remove_file(path)?;
            std::fs::File::create(path).map(|file| (file, Some(e)))
        }
        Err(e) => Err(e),
    }
}

#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

/// A warning in the system log (logcat), for when there is no game.log to say it in.
fn system_log(text: &str) {
    const ANDROID_LOG_WARN: c_int = 5;
    let Ok(text) = std::ffi::CString::new(text) else { return };
    // SAFETY: both are NUL-terminated strings that outlive the call.
    unsafe { __android_log_write(ANDROID_LOG_WARN, c"FaceShip".as_ptr(), text.as_ptr()) };
}
