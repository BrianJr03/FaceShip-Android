//! `libfaceship_front.so`: the app's mods for `jr.brian.faceship.mods.FrontBridge`. Every call
//! answers JSON, `{"error": "..."}` when it fails; a panic is caught here, never let into Java.
//! Also the Galaxy theme's pictures for `jr.brian.faceship.themeart.ThemeArtBridge`, as bytes,
//! and the player's disc image extracted for `jr.brian.faceship.disc.DiscBridge`, and the touch
//! controls' virtual gamepad for `jr.brian.faceship.touch.TouchPadBridge` (`:game` process only).

use std::fs::File;
use std::os::fd::FromRawFd;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use jni::JNIEnv;
use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jbyteArray, jfloat, jint, jlong, jstring};
use serde_json::{Value, json};

// The desktop launcher's own installer, compiled from where it lives (not copied, not edited).
#[path = "../../../launcher/src/mod_install.rs"]
#[allow(dead_code)]
mod mod_install;
// GameBanana, the same way; its own requests (list, search, profile, picture) go unused here.
#[path = "../../../launcher/src/gamebanana.rs"]
#[allow(dead_code)]
mod gamebanana;
mod cheats;
mod disc;
mod filelist;
mod gb;
mod mods;
mod rar;
mod sevenz;
mod theme_art;
mod touchpad;

fn error(message: impl Into<String>) -> Value {
    json!({ "error": message.into() })
}

fn answer(result: Result<Value, String>) -> Value {
    result.unwrap_or_else(error)
}

/// Reads the Java strings `args`, runs `work` on them with panics caught, and hands back its
/// answer as a Java string (null only when not even that can be made).
fn call<const N: usize>(env: &mut JNIEnv, args: [&JString; N], work: impl FnOnce([String; N]) -> Value) -> jstring {
    let mut read: Vec<String> = Vec::with_capacity(N);
    let mut failed = None;
    for arg in args {
        if arg.is_null() {
            failed = Some(error("an argument was null"));
            break;
        }
        match env.get_string(arg) {
            Ok(s) => read.push(s.into()),
            Err(e) => {
                failed = Some(error(format!("an argument could not be read: {e}")));
                break;
            }
        }
    }
    let value = match (failed, <[String; N]>::try_from(read)) {
        (Some(failed), _) => failed,
        (None, Ok(strings)) => catch_unwind(AssertUnwindSafe(|| work(strings))).unwrap_or_else(|panic| {
            let why = panic.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| panic.downcast_ref::<String>().cloned()).unwrap_or_default();
            error(format!("internal error: {why}"))
        }),
        (None, Err(_)) => error("an argument was missing"),
    };
    env.new_string(value.to_string()).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// `{"mods": [{"name": "...", "xmls": ["..."]}]}`
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_mods_FrontBridge_listMods<'a>(mut env: JNIEnv<'a>, _class: JClass<'a>, mods_dir: JString<'a>) -> jstring {
    call(&mut env, [&mods_dir], |[mods_dir]| answer(mods::list_mods(Path::new(&mods_dir)).map(|m| json!({ "mods": m }))))
}

/// `{"mods": ["..."]}`
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_mods_FrontBridge_enabledMods<'a>(mut env: JNIEnv<'a>, _class: JClass<'a>, settings_file: JString<'a>) -> jstring {
    call(&mut env, [&settings_file], |[file]| answer(mods::enabled_mods(Path::new(&file)).map(|m| json!({ "mods": m }))))
}

/// `mods_json` is a JSON array of folder names. `{"ok": true}`
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_mods_FrontBridge_setEnabledMods<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    settings_file: JString<'a>,
    mods_json: JString<'a>,
) -> jstring {
    call(&mut env, [&settings_file, &mods_json], |[file, list]| {
        answer(
            serde_json::from_str::<Vec<String>>(&list)
                .map_err(|e| format!("the mods are not a JSON list of names: {e}"))
                .and_then(|m| mods::set_enabled_mods(Path::new(&file), m))
                .map(|()| json!({ "ok": true })),
        )
    })
}

/// A zip or 7z archive (by its first bytes): `{"installed": ["..."]}`. A non-empty `update`
/// updates that mod in place instead of adding a copy (see `mods::install_archive`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_mods_FrontBridge_installArchive<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    archive_path: JString<'a>,
    display_name: JString<'a>,
    mods_dir: JString<'a>,
    update: JString<'a>,
) -> jstring {
    call(&mut env, [&archive_path, &display_name, &mods_dir, &update], |[archive, name, dir, update]| {
        let update = Some(update.as_str()).filter(|u| !u.is_empty());
        answer(mods::install_archive(Path::new(&archive), &name, Path::new(&dir), update).map(|m| json!({ "installed": m })))
    })
}

fn id(value: jlong) -> Result<u64, String> {
    u64::try_from(value).map_err(|_| format!("{value} is not an id"))
}

/// GameBanana's search for `query`, or when it is empty the most downloaded (the newest with
/// `newest`); 1-based `page`; only mods of `category` when it is above 0.
/// `{"mods": [{"id", "name", "author", "category", "categoryId", "version", "thumbnail", "likes",
/// "views", "updated"}], "total": n, "complete": bool}`, mods rated for adults left out.
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_mods_FrontBridge_gbSearch<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    query: JString<'a>,
    page: jint,
    newest: jboolean,
    category: jlong,
) -> jstring {
    call(&mut env, [&query], |[query]| {
        let category = u64::try_from(category).ok().filter(|c| *c > 0);
        answer(gb::search(&query, u32::try_from(page).unwrap_or(1), newest != 0, category))
    })
}

/// The game's mod categories that have mods: `{"categories": [{"id", "name", "count"}]}`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_mods_FrontBridge_gbCategories<'a>(mut env: JNIEnv<'a>, _class: JClass<'a>) -> jstring {
    call(&mut env, [], |[]| answer(gb::categories()))
}

/// A mod's page: `{"id", "name", ..., "summary", "description", "screenshots": [{"small",
/// "large", "caption"}], "files": [{"id", "name", "size", "md5", "format", "installable",
/// "blocker"}], "elsewhere", "pageUrl"}`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_mods_FrontBridge_gbDetails<'a>(mut env: JNIEnv<'a>, _class: JClass<'a>, mod_id: jlong) -> jstring {
    call(&mut env, [], |[]| answer(id(mod_id).and_then(gb::details)))
}

/// Whether file `file_id` is a Riivolution mod, by GameBanana's list of what its archive holds:
/// `{"riivolution": true | false | null}`, null when the list is empty.
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_mods_FrontBridge_gbRiivolution<'a>(mut env: JNIEnv<'a>, _class: JClass<'a>, file_id: jlong) -> jstring {
    call(&mut env, [], |[]| answer(id(file_id).and_then(filelist::riivolution)))
}

/// Blocks until file `file_id` of mod `mod_id` is in `dest_dir`, checked: `{"path": "..."}`.
/// Followed with `gbProgress(job_id)`, stopped with `gbCancel(job_id)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_mods_FrontBridge_gbDownload<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    job_id: jlong,
    mod_id: jlong,
    file_id: jlong,
    dest_dir: JString<'a>,
) -> jstring {
    call(&mut env, [&dest_dir], |[dir]| {
        answer(id(mod_id).and_then(|m| id(file_id).and_then(|f| gb::download(job_id, m, f, Path::new(&dir)))))
    })
}

/// `{"done": bytes, "total": bytes}`
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_mods_FrontBridge_gbProgress<'a>(mut env: JNIEnv<'a>, _class: JClass<'a>, job_id: jlong) -> jstring {
    call(&mut env, [], |[]| gb::progress(job_id))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_mods_FrontBridge_gbCancel<'a>(_env: JNIEnv<'a>, _class: JClass<'a>, job_id: jlong) {
    let _ = catch_unwind(|| gb::cancel(job_id));
}

/// A cheat file's codes, as [`cheats::parse`] gives them. `main_dol` is the path of the game's
/// `extracted/sys/main.dol`, or empty where it is not known.
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_mods_FrontBridge_parseCheats<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    text: JString<'a>,
    main_dol: JString<'a>,
) -> jstring {
    call(&mut env, [&text, &main_dol], |[text, main_dol]| cheats::parse(&text, &main_dol))
}

/// A GCT file's bytes as one code named `name`, as [`cheats::parse_gct`] gives it. `main_dol`
/// as for `parseCheats`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_mods_FrontBridge_parseGct<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    bytes: JByteArray<'a>,
    name: JString<'a>,
    main_dol: JString<'a>,
) -> jstring {
    let read = if bytes.is_null() {
        Err(error("an argument was null"))
    } else {
        env.convert_byte_array(&bytes).map_err(|e| error(format!("an argument could not be read: {e}")))
    };
    match read {
        Ok(bytes) => call(&mut env, [&name, &main_dol], |[name, main_dol]| cheats::parse_gct(&bytes, &name, &main_dol)),
        Err(e) => env.new_string(e.to_string()).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut()),
    }
}

/// Theme piece `piece` (`logo`, `backdrop`, `star_pointer`, `star_icon`, `ship`) from the game
/// extracted in `extracted`, no side over `max_side`: width and height as big-endian u32s, then
/// RGBA. Null when the game has no such picture, or anything fails.
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_themeart_ThemeArtBridge_extract<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    extracted: JString<'a>,
    piece: JString<'a>,
    max_side: jint,
) -> jbyteArray {
    let mut strings = Vec::with_capacity(2);
    for arg in [&extracted, &piece] {
        if arg.is_null() {
            return std::ptr::null_mut();
        }
        match env.get_string(arg) {
            Ok(s) => strings.push(String::from(s)),
            Err(_) => return std::ptr::null_mut(),
        }
    }
    let Ok(max_side) = u32::try_from(max_side) else {
        return std::ptr::null_mut();
    };
    let found = catch_unwind(AssertUnwindSafe(|| theme_art::extract(Path::new(&strings[0]), &strings[1], max_side)));
    match found {
        Ok(Ok(Some(art))) => env.byte_array_from_slice(&theme_art::to_bytes(&art)).map(|a| a.into_raw()).unwrap_or(std::ptr::null_mut()),
        _ => std::ptr::null_mut(),
    }
}

/// Takes over the descriptor the app detached (closed when the returned file drops), and reads
/// the key file's bytes if there are any.
fn disc_inputs(env: &mut JNIEnv, fd: jint, key: &JByteArray) -> Result<(File, Option<Vec<u8>>), Value> {
    if fd < 0 {
        return Err(error("no disc image"));
    }
    // SAFETY: the app detached `fd` from its ParcelFileDescriptor and hands it over: it is open,
    // and nothing else closes it.
    let file = unsafe { File::from_raw_fd(fd) };
    let key = if key.is_null() {
        None
    } else {
        Some(env.convert_byte_array(key).map_err(|e| error(format!("the key could not be read: {e}")))?)
    };
    Ok((file, key))
}

fn disc_answer(env: &mut JNIEnv, work: impl FnOnce() -> Value) -> jstring {
    let value = catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| error("internal error"));
    env.new_string(value.to_string()).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

/// The disc image open as `fd` (taken over and closed here), with the key file's bytes or null:
/// `{"gameId", "needsKey", "bytes"}` (bytes null until the game can be read), or
/// `{"error", "problem"}`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_disc_DiscBridge_inspect<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    fd: jint,
    key: JByteArray<'a>,
) -> jstring {
    let inputs = disc_inputs(&mut env, fd, &key);
    disc_answer(&mut env, || match inputs {
        Ok((file, key)) => disc::inspect(file, key.as_deref()).map_or_else(|f| f.to_json(), |info| info.to_json()),
        Err(e) => e,
    })
}

/// Blocks until the game on the image open as `fd` (taken over) is extracted into `out_dir`:
/// `{"files", "bytes"}` or `{"error", "problem"}`. Followed with `progress(job_id)`, stopped
/// with `cancel(job_id)`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_disc_DiscBridge_extract<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    job_id: jlong,
    fd: jint,
    key: JByteArray<'a>,
    out_dir: JString<'a>,
) -> jstring {
    let inputs = disc_inputs(&mut env, fd, &key);
    let out = if out_dir.is_null() { None } else { env.get_string(&out_dir).ok().map(String::from) };
    disc_answer(&mut env, || match (inputs, out) {
        (Ok((file, key)), Some(out)) => disc::extract_job(job_id, file, key.as_deref(), Path::new(&out)),
        (Err(e), _) => e,
        (_, None) => error("no folder to extract into"),
    })
}

/// `{"done": files, "total": files}`
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_disc_DiscBridge_progress<'a>(mut env: JNIEnv<'a>, _class: JClass<'a>, job_id: jlong) -> jstring {
    disc_answer(&mut env, || disc::progress(job_id))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_disc_DiscBridge_cancel<'a>(_env: JNIEnv<'a>, _class: JClass<'a>, job_id: jlong) {
    let _ = catch_unwind(|| disc::cancel(job_id));
}

/// The touch controls' virtual gamepad: SDL's id for it (above 0), 0 while the game has not
/// started SDL's gamepads yet, -1 when it cannot be attached (why goes to game.log).
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_touch_TouchPadBridge_attach<'a>(_env: JNIEnv<'a>, _class: JClass<'a>) -> jint {
    match catch_unwind(touchpad::attach) {
        Ok(touchpad::Attach::Attached(id)) => jint::try_from(id).unwrap_or(jint::MAX),
        Ok(touchpad::Attach::NotYet) => 0,
        Ok(touchpad::Attach::Failed(_)) | Err(_) => -1,
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_touch_TouchPadBridge_detach<'a>(_env: JNIEnv<'a>, _class: JClass<'a>) {
    let _ = catch_unwind(touchpad::detach);
}

/// `button` is an `SDL_GamepadButton` (0 south to 14 D-pad right).
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_touch_TouchPadBridge_setButton<'a>(_env: JNIEnv<'a>, _class: JClass<'a>, button: jint, down: jboolean) -> jboolean {
    let sent = catch_unwind(|| touchpad::set_button(button, down != JNI_FALSE)).unwrap_or(false);
    if sent { JNI_TRUE } else { JNI_FALSE }
}

/// `axis` is an `SDL_GamepadAxis`: sticks -1 to 1 with y up, triggers 0 to 1.
#[unsafe(no_mangle)]
pub extern "system" fn Java_jr_brian_faceship_touch_TouchPadBridge_setAxis<'a>(_env: JNIEnv<'a>, _class: JClass<'a>, axis: jint, value: jfloat) -> jboolean {
    let sent = catch_unwind(|| touchpad::set_axis(axis, value)).unwrap_or(false);
    if sent { JNI_TRUE } else { JNI_FALSE }
}
