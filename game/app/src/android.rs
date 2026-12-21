//! The game on Android: `SDLActivity` loads the game as a library (`libmain.so`) and calls
//! `SDL_main` on a thread of its own. The arguments are the activity's; `--android-home <dir>` names the app's
//! own folder, where settings, saves and the log go.
use std::ffi::{CStr, c_char, c_int};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::process::ExitCode;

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
    let _ = super::ANDROID_ARGS.set(args);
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
    if let Ok(log) = std::fs::File::create(home.join(LOG_FILE)) {
        // SAFETY: both descriptors are open; the file stays open as stdout and stderr.
        unsafe {
            libc::dup2(log.as_raw_fd(), 1);
            libc::dup2(log.as_raw_fd(), 2);
        }
    }
}
