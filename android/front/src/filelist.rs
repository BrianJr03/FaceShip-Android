//! Whether a GameBanana file is a Riivolution mod, read from the list of what its archive holds
//! (GameBanana's `RawFileList`, one path a line) before it is downloaded. The rule is the
//! installer's own ([`crate::mod_install::riivolution_roots`]), so a file said not to be one here
//! is one an install would refuse after the download.

use serde_json::{Value, json};

use crate::gb;

/// The URL of the list of what file `file_id`'s archive holds.
pub fn list_url(file_id: u64) -> String {
    format!("{}/File/{file_id}/RawFileList", gb::API)
}

/// Whether `name` has the extension `xml` in any letter case, as [`std::path::Path::extension`]
/// reads it (a name that starts with its only dot has none).
fn is_xml(name: &str) -> bool {
    name != ".." && name.rfind('.').is_some_and(|dot| dot > 0 && name[dot + 1..].eq_ignore_ascii_case("xml"))
}

/// Whether the archive path `path` puts an XML file (or folder) directly in a folder named
/// `riivolution` (any letter case) that the installer looks in: none of the folders above it
/// hidden (a leading dot) or `__MACOSX`.
fn has_riivolution_xml(path: &str) -> bool {
    let parts: Vec<&str> = path.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".").collect();
    for (i, part) in parts.iter().enumerate() {
        if i + 1 < parts.len() && part.eq_ignore_ascii_case("riivolution") && is_xml(parts[i + 1]) {
            return true;
        }
        if part.starts_with('.') || *part == "__MACOSX" {
            return false;
        }
    }
    false
}

/// What GameBanana's list `list` says: `Some(true)` when some folder in it is a Riivolution root,
/// `Some(false)` when none is, `None` when it lists nothing (not scanned, or an empty file). An
/// answer that is not a list (GameBanana's error) is an error.
pub fn riivolution_in_list(list: &str) -> Result<Option<bool>, String> {
    let trimmed = list.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return Err(match serde_json::from_str::<Value>(trimmed) {
            Ok(v) => format!("GameBanana's file list could not be had ({})", v["_sErrorCode"].as_str().unwrap_or("not a list")),
            Err(_) => "GameBanana's file list is not a list".to_string(),
        });
    }
    let mut lines = list.lines().map(str::trim).filter(|l| !l.is_empty()).peekable();
    if lines.peek().is_none() {
        return Ok(None);
    }
    Ok(Some(lines.any(has_riivolution_xml)))
}

/// `{"riivolution": true | false | null}` for file `file_id`; null when GameBanana lists nothing.
pub fn riivolution(file_id: u64) -> Result<Value, String> {
    let found = riivolution_in_list(&gb::get_text(&list_url(file_id))?)?;
    Ok(json!({ "riivolution": found }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mod_install::riivolution_roots;
    use std::path::Path;

    /// Lists pinned from GameBanana and made up around the rule's edges, with the answer.
    const SAMPLES: &[(&str, &[&str], bool)] = &[
        (
            "Phun E (file 1342765)",
            &[
                "SMG2 Phun E/PhunESMG2/AudioRes/SMR.szs",
                "SMG2 Phun E/riivolution/PhunESMG2.xml",
                "SMG2 Phun E/riivolution/config/PhunESMG2.xml",
            ],
            true,
        ),
        ("upper case", &["Mod/RIIVOLUTION/MOD.XML", "Mod/Mod/StageData/a.arc"], true),
        ("at the top of the archive", &["riivolution/a.xml", "a/b.arc"], true),
        ("deep", &["a/b/c/Riivolution/z.xml"], true),
        ("two dots", &["Mod/riivolution/a.b.xml"], true),
        ("a folder named like XML", &["Mod/riivolution/x.xml/inner.bin"], true),
        ("only in config", &["Mod/riivolution/config/a.xml", "Mod/riivolution/readme.txt"], false),
        (
            "XML beside the mod, no riivolution folder (Blink Block Highway, file 732667)",
            &["Blink Block Highway/blinkblock.xml", "Blink Block Highway/StageData/DigMineGalaxy/DigMineGalaxyMap.arc"],
            false,
        ),
        (
            "a Dolphin texture pack (Smg4 Over Mario, file 868831)",
            &["SB4E01/tex1_128x128_f7426dd4cd5183b2_5.png", "SB4E01/tex1_256x128_ab7c6426be28a009_14.png"],
            false,
        ),
        ("only in __MACOSX", &["__MACOSX/Mod/riivolution/a.xml", "Mod/a.arc"], false),
        ("under a hidden folder", &["Mod/.old/riivolution/a.xml"], false),
        ("a name that is only an extension", &["Mod/riivolution/.xml"], false),
        ("riivolution as a file", &["Mod/riivolution.xml"], false),
        ("a near name", &["Mod/notriivolution/a.xml", "Mod/riivolution2/a.xml"], false),
        ("XML not directly in it", &["Mod/riivolution/sub/a.xml"], false),
    ];

    #[test]
    fn the_list_is_read_by_the_installers_rule() {
        for (what, list, riivolution) in SAMPLES {
            assert_eq!(riivolution_in_list(&list.join("\n")), Ok(Some(*riivolution)), "{what}");
        }
    }

    /// Each sample laid out as files and handed to the installer's own rule: the same answer.
    #[test]
    fn the_installer_agrees_on_every_sample() {
        let top = std::env::temp_dir().join(format!("faceship-front-filelist-{}", std::process::id()));
        for (i, (what, list, riivolution)) in SAMPLES.iter().enumerate() {
            let dir = top.join(i.to_string());
            for path in *list {
                let file = dir.join(path);
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(&file, b"").unwrap();
            }
            assert_eq!(!riivolution_roots(Path::new(&dir)).is_empty(), *riivolution, "{what}");
        }
        let _ = std::fs::remove_dir_all(&top);
    }

    #[test]
    fn windows_separators_and_line_ends_are_read() {
        assert_eq!(riivolution_in_list("Mod\\riivolution\\a.xml\r\nMod\\a.arc\r\n"), Ok(Some(true)));
        assert_eq!(riivolution_in_list("./Mod/riivolution/a.xml"), Ok(Some(true)));
    }

    #[test]
    fn an_empty_list_says_nothing_and_an_error_is_an_error() {
        assert_eq!(riivolution_in_list(""), Ok(None));
        assert_eq!(riivolution_in_list(" \n\r\n"), Ok(None));
        assert!(riivolution_in_list(r#"{"_sErrorCode":"Model_RecordNotFound"}"#).is_err());
        assert!(riivolution_in_list("[]").is_err());
    }

    #[test]
    fn the_url_names_the_file() {
        assert_eq!(list_url(1342765), "https://gamebanana.com/apiv11/File/1342765/RawFileList");
    }

    /// `cargo test -- --ignored`: Phun E is a Riivolution mod, Smg4 Over Mario a texture pack.
    #[test]
    #[ignore = "needs the network"]
    fn smoke_file_lists_over_the_network() {
        assert_eq!(riivolution(1342765).unwrap(), json!({ "riivolution": true }));
        assert_eq!(riivolution(868831).unwrap(), json!({ "riivolution": false }));
        assert!(riivolution(999_999_999).is_err());
    }
}
