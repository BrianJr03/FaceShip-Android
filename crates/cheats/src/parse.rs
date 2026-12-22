//! Cheat files as players have them: Dolphin's game settings (`[Gecko]`, with `$Name` before
//! each code and optional `[Gecko_Enabled]` and `[Gecko_Disabled]` lists), or a code list in
//! text (the game's ID, its title, then each code's name and lines, codes apart by a blank
//! line). Section names are read as Dolphin reads them, whatever their case.

/// One code of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    pub name: String,
    /// Its lines that are no code (`*` lines, and text after the name in a code list).
    pub notes: Vec<String>,
    pub lines: Vec<(u32, u32)>,
    /// A line with letters to fill in (`04xxxxxx 000000XX`): the code is not whole as written.
    pub to_fill: bool,
    /// Whether the file turns it on: false where `[Gecko_Disabled]` lists it, else whether
    /// `[Gecko_Enabled]` does, where the file has that list.
    pub enabled: Option<bool>,
}

/// What a cheat file holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheatFile {
    /// The game's ID, where the file says it (a code list's first line).
    pub game_id: Option<String>,
    pub codes: Vec<Code>,
}

impl CheatFile {
    /// The codes the file turns on: all of them, unless it has a `[Gecko_Enabled]` list.
    pub fn enabled(&self) -> impl Iterator<Item = &Code> {
        self.codes.iter().filter(|c| c.enabled != Some(false))
    }
}

pub fn parse(text: &str) -> CheatFile {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    if text.lines().filter_map(section_name).any(|name| is_dolphin_section(&name)) {
        parse_ini(text)
    } else {
        parse_list(text)
    }
}

/// A line's section name, trimmed and in lowercase.
fn section_name(line: &str) -> Option<String> {
    let name = line.trim().strip_prefix('[')?.strip_suffix(']')?;
    Some(name.trim().to_ascii_lowercase())
}

/// The sections of Dolphin's game settings that say a file is one: a `[Ralf]` credit line in a
/// code list does not.
fn is_dolphin_section(name: &str) -> bool {
    ["gecko", "actionreplay", "onframe", "onload", "core", "video", "emustate"].iter().any(|s| name.starts_with(s))
}

enum Line {
    Code(u32, u32),
    ToFill,
    Other,
}

/// Letters code writers put in place of digits the player picks (`000000XX`, `0000????`).
const PLACEHOLDERS: &str = "XYZNVWQP?";

fn code_line(line: &str) -> Line {
    let mut words = line.split_whitespace();
    let (Some(a), Some(b), None) = (words.next(), words.next(), words.next()) else { return Line::Other };
    if a.len() != 8 || b.len() != 8 || !a.chars().chain(b.chars()).all(|c| c.is_ascii_alphanumeric() || c == '?') {
        return Line::Other;
    }
    match (u32::from_str_radix(a, 16), u32::from_str_radix(b, 16)) {
        (Ok(a), Ok(b)) => Line::Code(a, b),
        // Hex digits with placeholders in place of some: a value the player picks. Any other
        // letter makes it words (`Infinite Lifeline`).
        _ if a.chars().chain(b.chars()).all(|c| c.is_ascii_hexdigit() || PLACEHOLDERS.contains(c.to_ascii_uppercase())) => {
            Line::ToFill
        }
        _ => Line::Other,
    }
}

fn new_code(name: &str) -> Code {
    Code { name: name.trim().to_string(), notes: Vec::new(), lines: Vec::new(), to_fill: false, enabled: None }
}

fn parse_ini(text: &str) -> CheatFile {
    let mut codes: Vec<Code> = Vec::new();
    let mut enabled: Option<Vec<String>> = None;
    let mut disabled: Vec<String> = Vec::new();
    let mut section = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(name) = section_name(line) {
            section = name;
            if section == "gecko_enabled" {
                enabled.get_or_insert_with(Vec::new);
            }
            continue;
        }
        if line.is_empty() {
            continue;
        }
        match section.as_str() {
            "gecko" => {
                if let Some(name) = line.strip_prefix('$') {
                    codes.push(new_code(name));
                } else if let Some(code) = codes.last_mut() {
                    match code_line(line) {
                        Line::Code(a, b) => code.lines.push((a, b)),
                        Line::ToFill => code.to_fill = true,
                        Line::Other => code.notes.push(line.trim_start_matches('*').trim().to_string()),
                    }
                }
            }
            "gecko_enabled" => {
                if let (Some(list), Some(name)) = (enabled.as_mut(), line.strip_prefix('$')) {
                    list.push(name.trim().to_string());
                }
            }
            "gecko_disabled" => {
                if let Some(name) = line.strip_prefix('$') {
                    disabled.push(name.trim().to_string());
                }
            }
            _ => {}
        }
    }
    for code in &mut codes {
        if disabled.contains(&code.name) {
            code.enabled = Some(false);
        } else if let Some(list) = &enabled {
            code.enabled = Some(list.contains(&code.name));
        }
    }
    codes.retain(|c| !c.lines.is_empty() || c.to_fill);
    CheatFile { game_id: None, codes }
}

fn parse_list(text: &str) -> CheatFile {
    let lines: Vec<&str> = text.lines().map(str::trim).skip_while(|l| l.is_empty()).collect();
    let mut game_id = None;
    let mut start = 0;
    if let Some(first) = lines.first()
        && first.len() == 6
        && first.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    {
        game_id = Some(first.to_string());
        // The game's title: the lines up to the first blank one, unless a code's lines start
        // among them, where the line before those is the code's name (no title, or one with no
        // blank line after it).
        let block = lines[1..].iter().take_while(|l| !l.is_empty()).count();
        start = match (2..=block).find(|&i| !matches!(code_line(lines[i]), Line::Other)) {
            Some(first_code_line) => first_code_line - 1,
            None => 1 + block,
        };
    }
    let mut codes = Vec::new();
    let mut current: Option<Code> = None;
    for &line in &lines[start..] {
        if line.is_empty() {
            codes.extend(current.take());
            continue;
        }
        let Some(code) = current.as_mut() else {
            current = Some(new_code(line));
            continue;
        };
        match code_line(line) {
            Line::Code(a, b) => code.lines.push((a, b)),
            Line::ToFill => code.to_fill = true,
            Line::Other => code.notes.push(line.trim_start_matches('*').trim().to_string()),
        }
    }
    codes.extend(current);
    codes.retain(|c| !c.lines.is_empty() || c.to_fill);
    CheatFile { game_id, codes }
}

/// The codes, as Dolphin's game settings with each one turned on: what the game reads.
pub fn write_ini<'a>(codes: impl IntoIterator<Item = (&'a str, &'a [(u32, u32)])>) -> String {
    let mut out = String::from("[Gecko]\n");
    for (name, lines) in codes {
        out.push('$');
        out.push_str(name);
        out.push('\n');
        for (a, b) in lines {
            out.push_str(&format!("{a:08X} {b:08X}\n"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dolphin_ini_with_enabled_list() {
        let file = parse(
            "[OnFrame]\n$Not gecko\n[Gecko]\n$Lives [someone]\n04001000 00000063\n*Keeps lives at 99\n$Jump\n20001000 00000001\n02001004 00000100\nE2000001 00000000\n$Off\n04001008 00000001\n[Gecko_Enabled]\n$Lives [someone]\n$Jump\n",
        );
        assert_eq!(file.game_id, None);
        assert_eq!(file.codes.len(), 3);
        assert_eq!(file.codes[0].name, "Lives [someone]");
        assert_eq!(file.codes[0].lines, vec![(0x0400_1000, 0x63)]);
        assert_eq!(file.codes[0].notes, vec!["Keeps lives at 99"]);
        assert_eq!(file.enabled().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["Lives [someone]", "Jump"]);
    }

    #[test]
    fn ini_without_enabled_list_turns_every_code_on() {
        let file = parse("[Gecko]\n$A\n04001000 00000001\n$B\n04001004 00000001\n");
        assert_eq!(file.enabled().count(), 2);
    }

    #[test]
    fn code_list_with_game_id_title_and_values_to_fill() {
        let file = parse("SB4E01\nSome game title\n\nLives\n04001000 00000063\nKeeps them\n\nPick a size\n04001004 000000XX\n\n");
        assert_eq!(file.game_id.as_deref(), Some("SB4E01"));
        assert_eq!(file.codes.len(), 2);
        assert_eq!(file.codes[0].notes, vec!["Keeps them"]);
        assert!(file.codes[1].to_fill);
        assert!(!file.codes[0].to_fill);
    }

    #[test]
    fn written_ini_reads_back() {
        let lines = [(0x0400_1000, 0x63)];
        let text = write_ini([("Lives", &lines[..])]);
        let file = parse(&text);
        assert_eq!(file.codes.len(), 1);
        assert_eq!(file.codes[0].lines, lines);
    }

    #[test]
    fn crlf_ini_reads_like_lf() {
        let file = parse("[Gecko]\r\n$Lives\r\n04001000 00000063\r\n*Keeps them\r\n[Gecko_Enabled]\r\n$Lives\r\n");
        assert_eq!(file.codes.len(), 1);
        assert_eq!(file.codes[0].name, "Lives");
        assert_eq!(file.codes[0].lines, vec![(0x0400_1000, 0x63)]);
        assert_eq!(file.codes[0].notes, vec!["Keeps them"]);
        assert_eq!(file.codes[0].enabled, Some(true));
    }

    #[test]
    fn crlf_code_list_reads_like_lf() {
        let file = parse("SB4E01\r\nTitle\r\n\r\nLives\r\n04001000 00000063\r\n\r\nJump\r\n04001004 00000001\r\n");
        assert_eq!(file.game_id.as_deref(), Some("SB4E01"));
        assert_eq!(file.codes.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["Lives", "Jump"]);
    }

    #[test]
    fn section_headers_with_spaces_around_them() {
        let file = parse("  [Gecko]  \n$A\n  04001000 00000001  \n\t[Gecko_Enabled]\n  $A  \n");
        assert_eq!(file.codes.len(), 1);
        assert_eq!(file.codes[0].enabled, Some(true));
    }

    // Dolphin finds sections whatever their case.
    #[test]
    fn section_names_in_another_case() {
        let file = parse("[gecko]\n$A\n04001000 00000001\n[GECKO_ENABLED]\n$A\n");
        assert_eq!(file.codes.len(), 1);
        assert_eq!(file.codes[0].enabled, Some(true));
    }

    #[test]
    fn section_names_with_spaces_inside_the_brackets() {
        let file = parse("[ Gecko ]\n$A\n04001000 00000001\n");
        assert_eq!(file.codes.len(), 1);
    }

    #[test]
    fn ini_with_a_byte_order_mark() {
        let file = parse("\u{FEFF}[Gecko]\n$A\n04001000 00000001\n");
        assert_eq!(file.codes.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["A"]);
    }

    #[test]
    fn codes_with_no_lines_are_left_out() {
        let file = parse("[Gecko]\n$Empty\n$Also empty\n*Only a note\n$Real\n04001000 00000001\n");
        assert_eq!(file.codes.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["Real"]);
        let file = parse("Empty\n\nReal\n04001000 00000001\n");
        assert_eq!(file.codes.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["Real"]);
    }

    #[test]
    fn code_list_without_a_game_id() {
        let file = parse("Lives\n04001000 00000063\n\nJump\n04001004 00000001\n04001008 00000002\n");
        assert_eq!(file.game_id, None);
        assert_eq!(file.codes.len(), 2);
        assert_eq!(file.codes[1].lines.len(), 2);
    }

    #[test]
    fn code_list_with_several_blank_lines_between_codes() {
        let file = parse("\n\nSB4E01\nTitle\n\n\n\nLives\n04001000 00000063\n\n\n\nJump\n04001004 00000001");
        assert_eq!(file.game_id.as_deref(), Some("SB4E01"));
        assert_eq!(file.codes.len(), 2);
    }

    #[test]
    fn code_list_with_a_game_id_and_no_title() {
        let file = parse("SB4E01\nLives\n04001000 00000063\n");
        assert_eq!(file.codes.len(), 1);
    }

    #[test]
    fn enabled_list_without_a_gecko_section_turns_nothing_on() {
        let file = parse("[Gecko_Enabled]\n$A\n");
        assert!(file.codes.is_empty());
    }

    #[test]
    fn empty_enabled_list_turns_every_code_off() {
        let file = parse("[Gecko]\n$A\n04001000 00000001\n[Gecko_Enabled]\n");
        assert_eq!(file.enabled().count(), 0);
    }

    #[test]
    fn lines_with_extra_words_are_notes() {
        let file = parse("[Gecko]\n$A\n04001000 00000001 extra\n04001004 00000002\n");
        assert_eq!(file.codes[0].lines, vec![(0x0400_1004, 2)]);
        assert_eq!(file.codes[0].notes, vec!["04001000 00000001 extra"]);
    }

    #[test]
    fn lowercase_hex_reads() {
        let file = parse("[Gecko]\n$A\n04001000 deadbeef\n");
        assert_eq!(file.codes[0].lines, vec![(0x0400_1000, 0xDEAD_BEEF)]);
    }

    #[test]
    fn code_list_with_a_title_and_no_blank_line_after_it() {
        let file = parse("SB4E01\nSome game title\nLives\n04001000 00000063\n\nJump\n04001004 00000001\n");
        assert_eq!(file.codes.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["Lives", "Jump"]);
    }

    #[test]
    fn code_list_with_a_credit_in_brackets_stays_a_code_list() {
        let file = parse("SB4E01\nTitle\n\n[Ralf]\n\nLives\n04001000 00000063\n");
        assert_eq!(file.game_id.as_deref(), Some("SB4E01"));
        assert_eq!(file.codes.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["Lives"]);
    }

    #[test]
    fn two_eight_letter_words_are_a_note_not_a_value_to_fill() {
        let file = parse("[Gecko]\n$A\nInfinite Lifeline\n04001000 00000001\n");
        assert!(!file.codes[0].to_fill);
        assert_eq!(file.codes[0].notes, vec!["Infinite Lifeline"]);
        for fill in ["04001000 000000XX", "04001000 0000ZZZZ", "0400yyyy 00000001", "04001000 0000????"] {
            assert!(parse(&format!("[Gecko]\n$A\n{fill}\n")).codes[0].to_fill, "{fill}");
        }
    }

    #[test]
    fn disabled_list_turns_codes_off() {
        let file = parse("[Gecko]\n$A\n04001000 00000001\n$B\n04001004 00000001\n[Gecko_Disabled]\n$B\n");
        assert_eq!(file.codes.iter().map(|c| c.enabled).collect::<Vec<_>>(), vec![None, Some(false)]);
        let file = parse("[Gecko]\n$A\n04001000 00000001\n[Gecko_Enabled]\n$A\n[Gecko_Disabled]\n$A\n");
        assert_eq!(file.enabled().count(), 0, "disabled wins");
    }

    #[test]
    fn empty_file_has_no_codes() {
        assert_eq!(parse(""), CheatFile::default());
        assert_eq!(parse("\r\n\n  \n"), CheatFile::default());
    }
}
