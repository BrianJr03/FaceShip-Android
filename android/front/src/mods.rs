//! The mods folder, the enabled list in `settings.toml`, and installing a zip: what the app's
//! Kotlin side asks for, answered with the desktop launcher's own code.

use std::path::Path;

use sb4_settings::Settings;
use serde::Serialize;

use crate::mod_install::{self, Format};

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

/// Installs the zip at `archive` as mods named after `name` in `mods_dir`. Only zips: Android
/// has no system program that unpacks 7z or rar archives.
pub fn install_zip(archive: &Path, name: &str, mods_dir: &Path) -> Result<Vec<String>, String> {
    match Format::of(archive) {
        Some(Format::Zip) => mod_install::install(archive, name, mods_dir),
        Some(other) => Err(format!(
            "{} archives cannot be installed on Android: unpack it on a computer and copy its folder into the mods folder, or use a zip",
            other.name()
        )),
        None => Err("the file is not a zip archive".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::PathBuf;

    use sb4_settings::{FramerateCap, WindowMode};

    use super::*;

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
        assert_eq!(install_zip(&archive, "Luigi", &mods).unwrap(), vec!["Luigi"]);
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
        assert_eq!(install_zip(&archive, "Galaxy 63", &mods).unwrap(), vec!["Galaxy 63"]);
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
        assert!(install_zip(&archive, "bad", &mods).is_err());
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
        assert!(install_zip(&archive, "t", &mods).unwrap_err().contains("not a Riivolution mod"));
        assert_eq!(std::fs::read_dir(&mods).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_zips_are_installed() {
        let dir = scratch("formats");
        let mods = dir.join("mods");
        let rar = dir.join("mod.zip");
        std::fs::write(&rar, mod_install::TEST_RAR).unwrap();
        assert!(install_zip(&rar, "m", &mods).unwrap_err().contains("rar archives cannot be installed on Android"));
        let text = dir.join("readme.zip");
        std::fs::write(&text, "hello").unwrap();
        assert!(install_zip(&text, "m", &mods).unwrap_err().contains("not a zip"));
        assert_eq!(std::fs::read_dir(&mods).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_mods_folder_has_no_mods() {
        assert!(list_mods(Path::new("/nonexistent/faceship/mods")).unwrap().is_empty());
    }
}
