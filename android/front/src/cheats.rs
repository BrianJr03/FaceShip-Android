//! A cheat file the player imports, read for the app's Cheats screen by the game's own reader
//! (`sb4-cheats`), so the app shows each code as the game will run it.

use sb4_cheats::{Code, Program, Unsupported};
use sb4_dol::{Dol, SectionKind};
use serde_json::{Value, json};
use std::path::Path;

/// `{"gameId": "SB4E01" | null, "codes": [{"name", "notes", "lines", "enabled", "unsupported"}]}`:
/// `lines` as `"XXXXXXXX YYYYYYYY"`, `enabled` true, false or null (where the file has no list
/// of the codes it turns on), `unsupported` null, a code type (`"C2"`), `"fill"`, `"truncated"`
/// or `"program"` (it writes into the game's program at an address known from the code, which
/// the game skips). `main_dol` is the game's `sys/main.dol`, or empty where it is not known;
/// without it, or where it cannot be read, no code is `"program"`.
pub fn parse(text: &str, main_dol: &str) -> Value {
    let file = sb4_cheats::parse(text);
    codes_json(file.game_id, &file.codes, main_dol)
}

/// A GCT file's lines as one code named `name`, in the same shape as [`parse`] (no game ID, no
/// notes, `enabled` null; no codes when it has no lines), or `{"error": "not a GCT file"}`.
pub fn parse_gct(bytes: &[u8], name: &str, main_dol: &str) -> Value {
    let Ok(lines) = sb4_cheats::parse_gct(bytes) else {
        return json!({ "error": "not a GCT file" });
    };
    let codes = if lines.is_empty() {
        Vec::new()
    } else {
        vec![Code { name: name.to_string(), notes: Vec::new(), lines, to_fill: false, enabled: None }]
    };
    codes_json(None, &codes, main_dol)
}

fn codes_json(game_id: Option<String>, codes: &[Code], main_dol: &str) -> Value {
    let program = program(main_dol);
    let codes: Vec<Value> = codes.iter().map(|code| code_json(code, program.as_ref())).collect();
    json!({ "gameId": game_id, "codes": codes })
}

fn code_json(code: &Code, program: Option<&Program>) -> Value {
    let unsupported = match sb4_cheats::compile(code) {
        Err(Unsupported::CodeType(t)) => Some(format!("{t:02X}")),
        Err(Unsupported::ToFill) => Some("fill".to_string()),
        Err(Unsupported::Truncated) => Some("truncated".to_string()),
        Ok(cheat) if program.is_some_and(|p| sb4_cheats::writes_program(&cheat, p)) => Some("program".to_string()),
        Ok(_) => None,
    };
    json!({
        "name": code.name,
        "notes": code.notes,
        "lines": code.lines.iter().map(|(a, b)| format!("{a:08X} {b:08X}")).collect::<Vec<_>>(),
        "enabled": code.enabled,
        "unsupported": unsupported,
    })
}

/// The text sections of the DOL at `main_dol`, as the game builds them for its cheats.
fn program(main_dol: &str) -> Option<Program> {
    if main_dol.is_empty() {
        return None;
    }
    let dol = Dol::parse(std::fs::read(Path::new(main_dol)).ok()?).ok()?;
    Some(Program(dol.sections.iter().filter(|s| s.kind == SectionKind::Text).map(|s| (s.address, s.end())).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_with_what_cannot_run() {
        let v = parse("SB4E01\nTitle\n\nLives\n04001000 00000063\n\nAsm\nC2001000 00000001\n60000000 00000000\n\nPick\n04001000 000000XX\n", "");
        assert_eq!(v["gameId"], "SB4E01");
        let codes = v["codes"].as_array().unwrap();
        assert_eq!(codes.len(), 3);
        assert_eq!(codes[0]["lines"][0], "04001000 00000063");
        assert!(codes[0]["unsupported"].is_null());
        assert!(codes[0]["enabled"].is_null());
        assert_eq!(codes[1]["unsupported"], "C2");
        assert_eq!(codes[2]["unsupported"], "fill");
    }

    fn gct(lines: &[(u32, u32)]) -> Vec<u8> {
        let mut out = vec![0x00, 0xD0, 0xC0, 0xDE, 0x00, 0xD0, 0xC0, 0xDE];
        for (a, b) in lines {
            out.extend_from_slice(&a.to_be_bytes());
            out.extend_from_slice(&b.to_be_bytes());
        }
        out
    }

    #[test]
    fn gct_is_one_code_named_by_the_player() {
        let v = parse_gct(&gct(&[(0x0400_1000, 0x63), (0x0400_1004, 1), (0xF000_0000, 0)]), "My codes", "");
        assert!(v["gameId"].is_null());
        let codes = v["codes"].as_array().unwrap();
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0]["name"], "My codes");
        assert_eq!(codes[0]["notes"].as_array().unwrap().len(), 0);
        assert_eq!(codes[0]["lines"], json!(["04001000 00000063", "04001004 00000001"]));
        assert!(codes[0]["enabled"].is_null());
        assert!(codes[0]["unsupported"].is_null());
        assert_eq!(parse_gct(&gct(&[(0xC200_1000, 1), (0x6000_0000, 0)]), "Asm", "")["codes"][0]["unsupported"], "C2");
        assert_eq!(parse_gct(&gct(&[(0xF000_0000, 0)]), "Empty", "")["codes"], json!([]));
        assert_eq!(parse_gct(b"[Gecko]\n$Lives\n04001000 00000063\n", "Text", ""), json!({ "error": "not a GCT file" }));
    }

    /// A DOL with one text section at `0x80004000..0x80004100` and one data section after it.
    fn write_dol(path: &Path) {
        let mut dol = vec![0u8; 0x300];
        let mut put = |at: usize, v: u32| dol[at..at + 4].copy_from_slice(&v.to_be_bytes());
        put(0x00, 0x100); // text0 file offset
        put(0x48, 0x8000_4000); // text0 address
        put(0x90, 0x100); // text0 size
        put(0x1C, 0x200); // data0 file offset
        put(0x64, 0x8000_5000); // data0 address
        put(0xAC, 0x100); // data0 size
        put(0xE0, 0x8000_4000); // entry
        std::fs::write(path, dol).unwrap();
    }

    #[test]
    fn codes_that_write_the_program() {
        let dir = std::env::temp_dir().join(format!("faceship-cheats-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dol = dir.join("main.dol");
        write_dol(&dol);
        let text = "[Gecko]\n$Patch\n04004010 60000000\n$Data\n04005010 00000063\n$Pointer\n48000000 80005000\n14000010 60000000\n";
        let v = parse(text, dol.to_str().unwrap());
        let codes = v["codes"].as_array().unwrap();
        assert_eq!(codes[0]["unsupported"], "program");
        assert!(codes[1]["unsupported"].is_null());
        assert!(codes[2]["unsupported"].is_null(), "where a pointer goes is not known here");
        // Without the game's program, or with one that cannot be read, nothing is marked.
        for main_dol in ["", dir.join("missing.dol").to_str().unwrap()] {
            assert!(parse(text, main_dol)["codes"][0]["unsupported"].is_null());
        }
        assert_eq!(parse_gct(&gct(&[(0x0400_4010, 0x6000_0000)]), "Patch", dol.to_str().unwrap())["codes"][0]["unsupported"], "program");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
