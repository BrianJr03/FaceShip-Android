//! The mods folder, the enabled list in `settings.toml`, and installing a zip, 7z or rar archive: what
//! the app's Kotlin side asks for, answered with the desktop launcher's own code.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sb4_settings::Settings;
use serde::Serialize;

use crate::mod_install::{self, Format};
use crate::{rar, sevenz};

/// A folder of the mods folder laid out as an SD card for Riivolution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ModInfo {
    pub name: String,
    /// The XML files in its `riivolution` folder.
    pub xmls: Vec<String>,
}

/// The mods in `mods_dir`, by name: each folder with `riivolution/*.xml` (in any letter case)
/// at its top. A missing folder has none.
pub fn list_mods(mods_dir: &Path) -> Result<Vec<ModInfo>, String> {
    if !mods_dir.exists() {
        return Ok(Vec::new());
    }
    // (The app may have been closed in the middle of an update: the mod is not to be missing.)
    restore_backups(mods_dir);
    let entries = std::fs::read_dir(mods_dir).map_err(|e| format!("{}: {e}", mods_dir.display()))?;
    let mut mods = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        // `.unpacking-*` is an install in progress.
        if name.starts_with('.') || !path.is_dir() {
            continue;
        }
        if mod_install::riivolution_roots(&path).first() != Some(&path) {
            continue;
        }
        mods.push(ModInfo { name, xmls: riivolution_xmls(&path) });
    }
    mods.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(mods)
}

fn riivolution_xmls(mod_dir: &Path) -> Vec<String> {
    let mut xmls: Vec<String> = std::fs::read_dir(mod_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir() && e.file_name().to_string_lossy().eq_ignore_ascii_case("riivolution"))
        .flat_map(|dir| std::fs::read_dir(dir.path()).into_iter().flatten().flatten())
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("xml")))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    xmls.sort();
    xmls
}

/// The mods turned on in `settings_file` (`game.mods`); none when there is no file yet.
pub fn enabled_mods(settings_file: &Path) -> Result<Vec<String>, String> {
    if !settings_file.exists() {
        return Ok(Vec::new());
    }
    Settings::load_from(settings_file).map(|s| s.game.mods).map_err(|e| e.to_string())
}

/// Writes `mods` as the mods turned on, through the settings crate so that every other value
/// stays as it was and the file is replaced whole. A file that cannot be read is left alone.
pub fn set_enabled_mods(settings_file: &Path, mods: Vec<String>) -> Result<(), String> {
    let mut unique: Vec<String> = Vec::with_capacity(mods.len());
    for name in mods {
        if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\']) {
            return Err(format!("\"{name}\" is not a mod folder's name"));
        }
        if !unique.contains(&name) {
            unique.push(name);
        }
    }
    let mut settings = if settings_file.exists() { Settings::load_from(settings_file).map_err(|e| e.to_string())? } else { Settings::default() };
    settings.game.mods = unique;
    settings.save_to(settings_file).map_err(|e| e.to_string())
}

/// Installs the zip, 7z or rar archive at `archive` as mods named after `name` in `mods_dir`. 7z
/// and rar are unpacked here ([`sevenz`], [`rar`]), as Android has none of the programs the
/// launcher runs for them.
///
/// With `update`, it updates a mod already there instead of adding a copy: one mod in the archive
/// replaces the folder `update` (kept as named when it is there), several replace `<name> 1`,
/// `<name> 2`... in place, so their place in the load order, on or off, and cover stay. Without,
/// a name already taken gets ` (2)`.
pub fn install_archive(archive: &Path, name: &str, mods_dir: &Path, update: Option<&str>) -> Result<Vec<String>, String> {
    let Some(format) = Format::of(archive) else {
        return Err("the file is not a zip, 7z or rar archive".to_string());
    };
    restore_backups(mods_dir);
    let staging = mods_dir.join(format!(".unpacking-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    mod_install::remove_stale(mods_dir, |name| name.starts_with(".unpacking-"), SystemTime::now());
    std::fs::create_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    let unpacked = match format {
        Format::SevenZip => sevenz::unpack(archive, &staging, &|| false),
        Format::Rar => rar::unpack(archive, &staging, &|| false),
        Format::Zip => mod_install::unpack(archive, &staging),
    };
    let result = unpacked.and_then(|()| move_roots(&staging, name, mods_dir, update, &|from, to| std::fs::rename(from, to)));
    let _ = std::fs::remove_dir_all(&staging);
    result
}

/// Where an updated mod's old folder waits until the new one is in.
const BACKUP_PREFIX: &str = ".replaced-";

/// Puts back the old folder of an update the app was closed in the middle of, or deletes it when
/// the new one made it in. One that cannot be put back stays for the next try: it is the only copy.
fn restore_backups(mods_dir: &Path) {
    for entry in std::fs::read_dir(mods_dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(folder) = name.strip_prefix(BACKUP_PREFIX) else { continue };
        let target = mods_dir.join(folder);
        if folder.is_empty() || target.exists() {
            let _ = std::fs::remove_dir_all(entry.path());
        } else if let Err(e) = std::fs::rename(entry.path(), &target) {
            eprintln!("[mods] {folder} could not be put back: {e}");
        }
    }
}

/// The folder each of `count` Riivolution roots goes to (see [`install_archive`]).
fn targets(count: usize, name: &str, mods_dir: &Path, update: Option<&str>) -> Vec<String> {
    if let Some(folder) = update.filter(|_| count == 1) {
        let safe = !folder.starts_with('.') && !folder.contains(['/', '\\']);
        let kept = safe && mods_dir.join(folder).is_dir();
        return vec![if kept { folder.to_string() } else { mod_install::folder_name(folder) }];
    }
    let base = mod_install::folder_name(name);
    (0..count)
        .map(|i| {
            let first = if count == 1 { base.clone() } else { format!("{base} {}", i + 1) };
            let mut folder = first.clone();
            let mut n = 2;
            while update.is_none() && mods_dir.join(&folder).exists() {
                folder = format!("{first} ({n})");
                n += 1;
            }
            folder
        })
        .collect()
}

/// Moves each Riivolution root of `staging` in, setting a folder already there aside first and
/// deleting it once all are in: all of the archive or none of it, old folders put back on failure.
/// `rename` moves the new folders in (a test makes it fail).
fn move_roots(
    staging: &Path,
    name: &str,
    mods_dir: &Path,
    update: Option<&str>,
    rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
) -> Result<Vec<String>, String> {
    let roots = mod_install::riivolution_roots(staging);
    if roots.is_empty() {
        return Err(
            "it has no riivolution folder with an XML file in it, so it is not a Riivolution mod: see its page on GameBanana for how it is used".to_string(),
        );
    }
    let folders = targets(roots.len(), name, mods_dir, update);
    // Each folder moved in, and where the old one it replaced waits.
    let mut moved: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
    let undo = |moved: &[(PathBuf, Option<PathBuf>)]| {
        for (dest, backup) in moved.iter().rev() {
            let _ = std::fs::remove_dir_all(dest);
            if let Some(backup) = backup {
                let _ = std::fs::rename(backup, dest);
            }
        }
    };
    for (root, folder) in roots.iter().zip(&folders) {
        let dest = mods_dir.join(folder);
        let backup = if dest.exists() {
            let backup = mods_dir.join(format!("{BACKUP_PREFIX}{folder}"));
            let _ = std::fs::remove_dir_all(&backup);
            if let Err(e) = std::fs::rename(&dest, &backup) {
                undo(&moved);
                return Err(format!("{}: {e}", dest.display()));
            }
            Some(backup)
        } else {
            None
        };
        let result = rename(root, &dest);
        moved.push((dest.clone(), backup));
        if let Err(e) = result {
            undo(&moved);
            return Err(format!("{}: {e}", dest.display()));
        }
    }
    for backup in moved.iter().filter_map(|(_, b)| b.as_ref()) {
        let _ = std::fs::remove_dir_all(backup);
    }
    Ok(folders)
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::PathBuf;

    use sb4_settings::{FramerateCap, WindowMode};

    use super::*;
    use crate::sevenz::tests::sevenz_with;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("faceship-front-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        dir
    }

    fn zip_with(path: &Path, files: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, bytes) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    fn non_default_settings() -> Settings {
        let mut s = Settings::default();
        s.game.extracted_dir = Some(PathBuf::from("/sdcard/extracted"));
        s.display.window_mode = WindowMode::Windowed;
        s.display.width = 1920;
        s.display.height = 1080;
        s.display.monitor_name = "Thor".into();
        s.graphics.framerate_cap = FramerateCap::Custom;
        s.graphics.framerate_custom = 90;
        s.graphics.msaa = 4;
        s.audio.master_volume = 0.25;
        s.audio.music_volume = 0.5;
        s.launcher.mute_music = true;
        s.launcher.music_track = "track".into();
        s.sanitize();
        s
    }

    #[test]
    fn setting_the_enabled_mods_keeps_every_other_value() {
        let dir = scratch("settings");
        let file = dir.join("sb4-recomp/settings.toml");
        let before = non_default_settings();
        assert_ne!(before, Settings::default());
        before.save_to(&file).unwrap();

        set_enabled_mods(&file, vec!["Luigi".into(), "Galaxy 63".into(), "Luigi".into()]).unwrap();
        assert_eq!(enabled_mods(&file).unwrap(), vec!["Luigi", "Galaxy 63"]);
        let after = Settings::load_from(&file).unwrap();
        let mut expected = before.clone();
        expected.game.mods = vec!["Luigi".into(), "Galaxy 63".into()];
        assert_eq!(after, expected);

        set_enabled_mods(&file, Vec::new()).unwrap();
        assert!(enabled_mods(&file).unwrap().is_empty());
        assert_eq!(Settings::load_from(&file).unwrap(), before);
        // Nothing left of the atomic write.
        assert_eq!(std::fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_settings_file_has_no_mods_and_is_made_on_set() {
        let dir = scratch("missing");
        let file = dir.join("sb4-recomp/settings.toml");
        assert!(enabled_mods(&file).unwrap().is_empty());
        set_enabled_mods(&file, vec!["Luigi".into()]).unwrap();
        assert_eq!(enabled_mods(&file).unwrap(), vec!["Luigi"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unreadable_settings_file_is_not_written_over() {
        let dir = scratch("unreadable");
        let file = dir.join("settings.toml");
        std::fs::write(&file, "this is [not toml").unwrap();
        assert!(enabled_mods(&file).is_err());
        assert!(set_enabled_mods(&file, vec!["Luigi".into()]).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "this is [not toml");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_that_leave_the_mods_folder_are_refused() {
        let dir = scratch("names");
        let file = dir.join("settings.toml");
        for bad in ["../x", "a/b", "a\\b", ".hidden", ""] {
            assert!(set_enabled_mods(&file, vec![bad.into()]).is_err(), "{bad}");
        }
        assert!(!file.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_good_zip_installs_and_is_listed() {
        let dir = scratch("good");
        let mods = dir.join("mods");
        let archive = dir.join("luigi.zip");
        zip_with(&archive, &[("riivolution/luigi.xml", b"<wiidisc/>"), ("Luigi/files/a.arc", b"a")]);
        assert_eq!(install_archive(&archive, "Luigi", &mods, None).unwrap(), vec!["Luigi"]);
        assert!(mods.join("Luigi/riivolution/luigi.xml").is_file());
        // A folder that is not a mod, and an install in progress, are not listed.
        std::fs::create_dir_all(mods.join("textures/stuff")).unwrap();
        std::fs::create_dir_all(mods.join(".unpacking-1/riivolution")).unwrap();
        std::fs::write(mods.join(".unpacking-1/riivolution/x.xml"), "<wiidisc/>").unwrap();
        assert_eq!(list_mods(&mods).unwrap(), vec![ModInfo { name: "Luigi".into(), xmls: vec!["luigi.xml".into()] }]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_nested_top_folder_is_handled() {
        let dir = scratch("nested");
        let mods = dir.join("mods");
        let archive = dir.join("g63.zip");
        zip_with(&archive, &[("Galaxy 63 v1.2/Riivolution/g63.xml", b"<wiidisc/>"), ("Galaxy 63 v1.2/Riivolution/extra.XML", b"<wiidisc/>"), ("Galaxy 63 v1.2/files/a.arc", b"a")]);
        assert_eq!(install_archive(&archive, "Galaxy 63", &mods, None).unwrap(), vec!["Galaxy 63"]);
        assert!(mods.join("Galaxy 63/files/a.arc").is_file());
        let listed = list_mods(&mods).unwrap();
        assert_eq!(listed, vec![ModInfo { name: "Galaxy 63".into(), xmls: vec!["extra.XML".into(), "g63.xml".into()] }]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_zip_slip_zip_is_refused() {
        let dir = scratch("slip");
        let mods = dir.join("mods");
        let archive = dir.join("bad.zip");
        zip_with(&archive, &[("riivolution/x.xml", b"<wiidisc/>"), ("../../evil.txt", b"x")]);
        assert!(install_archive(&archive, "bad", &mods, None).is_err());
        assert!(!dir.join("evil.txt").exists() && !std::env::temp_dir().join("evil.txt").exists());
        assert_eq!(std::fs::read_dir(&mods).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_zip_that_is_not_a_riivolution_mod_is_refused() {
        let dir = scratch("notamod");
        let mods = dir.join("mods");
        let archive = dir.join("textures.zip");
        zip_with(&archive, &[("tex1_64x64_abc.png", b"x")]);
        assert!(install_archive(&archive, "t", &mods, None).unwrap_err().contains("not a Riivolution mod"));
        assert_eq!(std::fs::read_dir(&mods).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_rar_mod_installs_by_its_first_bytes_and_other_files_do_not() {
        let dir = scratch("formats");
        let mods = dir.join("mods");
        // Named .zip on purpose: the format is read from the first bytes.
        let rar = dir.join("mod.zip");
        std::fs::write(&rar, mod_install::TEST_RAR).unwrap();
        assert_eq!(install_archive(&rar, "Rar Mod", &mods, None).unwrap(), vec!["Rar Mod"]);
        assert_eq!(std::fs::read(mods.join("Rar Mod/riivolution/mod.xml")).unwrap(), b"<wiidisc/>");
        assert_eq!(std::fs::read(mods.join("Rar Mod/files/a.arc")).unwrap(), b"a");
        let text = dir.join("readme.zip");
        std::fs::write(&text, "hello").unwrap();
        assert!(install_archive(&text, "m", &mods, None).unwrap_err().contains("not a zip, 7z or rar"));
        assert_eq!(entries(&mods), ["Rar Mod"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_rar_that_slips_or_is_locked_leaves_nothing() {
        use crate::rar::tests::{Item, rar4_with};
        let dir = scratch("rar-bad");
        let mods = dir.join("mods");
        let slip = dir.join("slip.rar");
        std::fs::write(&slip, rar4_with(&[Item::File("riivolution/x.xml", b"<wiidisc/>"), Item::File("../../evil.txt", b"x")])).unwrap();
        assert!(install_archive(&slip, "bad", &mods, None).unwrap_err().contains("leaves its folder"));
        assert!(!dir.join("evil.txt").exists());
        let locked = dir.join("locked.rar");
        std::fs::write(&locked, include_bytes!("../testdata/rar/rar5_encrypted.rar")).unwrap();
        assert!(install_archive(&locked, "locked", &mods, None).unwrap_err().contains("locked with a password"));
        assert_eq!(std::fs::read_dir(&mods).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_7z_mod_installs_by_its_first_bytes_and_is_listed() {
        let dir = scratch("7z");
        let mods = dir.join("mods");
        // Named .zip on purpose: the format is read from the first bytes.
        let archive = dir.join("g63.zip");
        sevenz_with(&archive, &[("Galaxy 63 v1.2/riivolution/g63.xml", b"<wiidisc/>"), ("Galaxy 63 v1.2/files/a.arc", b"a")]);
        assert_eq!(install_archive(&archive, "Galaxy 63", &mods, None).unwrap(), vec!["Galaxy 63"]);
        assert_eq!(install_archive(&archive, "Galaxy 63", &mods, None).unwrap(), vec!["Galaxy 63 (2)"]);
        assert!(mods.join("Galaxy 63/files/a.arc").is_file());
        let names: Vec<String> = list_mods(&mods).unwrap().into_iter().map(|m| m.name).collect();
        assert_eq!(names, ["Galaxy 63", "Galaxy 63 (2)"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_7z_that_slips_or_is_not_a_mod_leaves_nothing() {
        let dir = scratch("7z-bad");
        let mods = dir.join("mods");
        let slip = dir.join("slip.7z");
        sevenz_with(&slip, &[("riivolution/x.xml", b"<wiidisc/>"), ("../../evil.txt", b"x")]);
        assert!(install_archive(&slip, "bad", &mods, None).unwrap_err().contains("leaves its folder"));
        assert!(!dir.join("evil.txt").exists());
        let textures = dir.join("textures.7z");
        sevenz_with(&textures, &[("tex1_64x64_abc.png", b"x")]);
        assert!(install_archive(&textures, "t", &mods, None).unwrap_err().contains("not a Riivolution mod"));
        assert_eq!(std::fs::read_dir(&mods).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_mods_folder_has_no_mods() {
        assert!(list_mods(Path::new("/nonexistent/faceship/mods")).unwrap().is_empty());
    }

    fn entries(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    #[test]
    fn an_update_replaces_the_folder_in_place_and_keeps_settings() {
        let dir = scratch("update");
        let mods = dir.join("mods");
        let settings = dir.join("settings.toml");
        let v1 = dir.join("kaizo1.zip");
        zip_with(&v1, &[("riivolution/kaizo.xml", b"<wiidisc/>"), ("Kaizo/files/old.arc", b"1")]);
        let v2 = dir.join("kaizo2.7z");
        sevenz_with(&v2, &[("Kaizo v2/riivolution/kaizo.xml", b"<wiidisc/>"), ("Kaizo v2/Kaizo/files/new.arc", b"2")]);
        install_archive(&v1, "Kaizo Mario Galaxy 2", &mods, None).unwrap();
        set_enabled_mods(&settings, vec!["Other".into(), "Kaizo Mario Galaxy 2".into()]).unwrap();

        assert_eq!(install_archive(&v2, "Kaizo Mario Galaxy 2", &mods, Some("Kaizo Mario Galaxy 2")).unwrap(), vec!["Kaizo Mario Galaxy 2"]);
        assert_eq!(entries(&mods), ["Kaizo Mario Galaxy 2"]);
        assert!(mods.join("Kaizo Mario Galaxy 2/Kaizo/files/new.arc").is_file());
        assert!(!mods.join("Kaizo Mario Galaxy 2/Kaizo/files/old.arc").exists());
        assert_eq!(enabled_mods(&settings).unwrap(), vec!["Other", "Kaizo Mario Galaxy 2"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_update_keeps_the_folder_name_it_was_given() {
        let dir = scratch("update-name");
        let mods = dir.join("mods");
        std::fs::create_dir_all(mods.join("Kaizo!/riivolution")).unwrap();
        std::fs::write(mods.join("Kaizo!/riivolution/old.xml"), "<wiidisc/>").unwrap();
        let archive = dir.join("k.zip");
        zip_with(&archive, &[("riivolution/new.xml", b"<wiidisc/>")]);
        assert_eq!(install_archive(&archive, "Kaizo Mario Galaxy 2", &mods, Some("Kaizo!")).unwrap(), vec!["Kaizo!"]);
        assert_eq!(list_mods(&mods).unwrap(), vec![ModInfo { name: "Kaizo!".into(), xmls: vec!["new.xml".into()] }]);
        // Several mods in one archive update `<name> 1`, `<name> 2` in place.
        let pair = dir.join("pair.zip");
        zip_with(&pair, &[("a/riivolution/a.xml", b"<wiidisc/>"), ("b/riivolution/b.xml", b"<wiidisc/>")]);
        install_archive(&pair, "Pair", &mods, None).unwrap();
        assert_eq!(install_archive(&pair, "Pair", &mods, Some("Pair")).unwrap(), vec!["Pair 1", "Pair 2"]);
        assert_eq!(entries(&mods), ["Kaizo!", "Pair 1", "Pair 2"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_update_puts_every_old_folder_back() {
        let dir = scratch("rollback");
        let mods = dir.join("mods");
        for folder in ["Pair 1", "Pair 2"] {
            std::fs::create_dir_all(mods.join(folder).join("riivolution")).unwrap();
            std::fs::write(mods.join(folder).join("riivolution/old.xml"), "<wiidisc/>").unwrap();
        }
        let staging = dir.join("staging");
        for root in ["a", "b"] {
            std::fs::create_dir_all(staging.join(root).join("riivolution")).unwrap();
            std::fs::write(staging.join(root).join("riivolution/new.xml"), "<wiidisc/>").unwrap();
        }
        let calls = std::cell::Cell::new(0);
        let second_fails = |from: &Path, to: &Path| {
            calls.set(calls.get() + 1);
            if calls.get() == 2 { Err(std::io::Error::other("disk full")) } else { std::fs::rename(from, to) }
        };
        let error = move_roots(&staging, "Pair", &mods, Some("Pair"), &second_fails).unwrap_err();
        assert!(error.contains("disk full"));
        assert_eq!(entries(&mods), ["Pair 1", "Pair 2"]);
        for folder in ["Pair 1", "Pair 2"] {
            assert!(mods.join(folder).join("riivolution/old.xml").is_file(), "{folder}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_update_cut_short_is_put_back_by_the_next_install() {
        let dir = scratch("orphan");
        let mods = dir.join("mods");
        std::fs::create_dir_all(mods.join(".replaced-Kaizo/riivolution")).unwrap();
        std::fs::write(mods.join(".replaced-Kaizo/riivolution/k.xml"), "<wiidisc/>").unwrap();
        std::fs::create_dir_all(mods.join(".replaced-Luigi")).unwrap();
        std::fs::create_dir_all(mods.join("Luigi/riivolution")).unwrap();
        std::fs::write(mods.join("Luigi/riivolution/l.xml"), "<wiidisc/>").unwrap();
        let archive = dir.join("g.zip");
        zip_with(&archive, &[("riivolution/g.xml", b"<wiidisc/>")]);
        install_archive(&archive, "Galaxy", &mods, None).unwrap();
        assert_eq!(entries(&mods), ["Galaxy", "Kaizo", "Luigi"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_update_that_is_not_a_mod_leaves_the_old_one() {
        let dir = scratch("update-bad");
        let mods = dir.join("mods");
        std::fs::create_dir_all(mods.join("Kaizo/riivolution")).unwrap();
        std::fs::write(mods.join("Kaizo/riivolution/k.xml"), "<wiidisc/>").unwrap();
        let archive = dir.join("t.zip");
        zip_with(&archive, &[("tex1_64x64_abc.png", b"x")]);
        assert!(install_archive(&archive, "Kaizo", &mods, Some("Kaizo")).unwrap_err().contains("not a Riivolution mod"));
        assert_eq!(entries(&mods), ["Kaizo"]);
        assert!(mods.join("Kaizo/riivolution/k.xml").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
