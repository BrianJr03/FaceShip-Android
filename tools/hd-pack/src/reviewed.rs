//! The textures whose HD copy a review found wrong (`reviewed.txt`): soft glows, smoke and
//! clouds redrawn with hard edges, detail invented on smooth surfaces, outlines and halos added,
//! seams. No measure the build takes of a copy tells these from good ones reliably (a copy that
//! invents texture finer than the original's texels looks the same as a sharper one once it is
//! brought back to the original's size), so they are listed by key, as a review of every copy
//! found them, each with what the pack does about it.

use std::collections::HashMap;
use std::sync::OnceLock;

const LIST: &str = include_str!("reviewed.txt");

/// What the pack does about a listed texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// The pack leaves it out and the game keeps its original.
    Leave,
    /// Its copy is made by the other colour network than the one the build would pick: a surface
    /// on which one network invented detail, where the other's copy was found fair.
    Other,
}

fn list() -> &'static HashMap<u64, Action> {
    static KEYS: OnceLock<HashMap<u64, Action>> = OnceLock::new();
    KEYS.get_or_init(|| parse(LIST))
}

/// The entries of a list in `reviewed.txt`'s form: one texture per line, its key first, as 16
/// hex digits, then `leave` or `other`; `#` starts a comment line. A line that says neither is
/// not an entry.
fn parse(text: &str) -> HashMap<u64, Action> {
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let key = words.next().filter(|key| key.len() == 16)?;
            let action = match words.next()? {
                "leave" => Action::Leave,
                "other" => Action::Other,
                _ => return None,
            };
            Some((u64::from_str_radix(key, 16).ok()?, action))
        })
        .collect()
}

/// What the review says of the texture, if it lists it.
pub fn action(key: u64) -> Option<Action> {
    list().get(&key).copied()
}

/// Whether the texture's copy is left out of the pack.
pub fn left_out(key: u64) -> bool {
    action(key) == Some(Action::Leave)
}

/// Whether the texture's copy is made by the other colour network.
pub fn other_network(key: u64) -> bool {
    action(key) == Some(Action::Other)
}

/// How many textures the review lists.
pub fn count() -> usize {
    list().len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_read_entry_by_entry() {
        let entries = parse(
            "# a comment\n0161a4658b2231e9 other invented colour major | A.arc Rock | note\n\nshort leave\nzz61a4658b2231e9 leave not hex\n\
             00000000000000ff leave kind\n00000000000000aa keep no such action\n00000000000000bb\n",
        );
        assert_eq!(entries, HashMap::from([(0x0161_a465_8b22_31e9, Action::Other), (0xff, Action::Leave)]));
    }

    #[test]
    fn every_line_of_the_review_names_a_texture_once_and_says_what_to_do() {
        let lines: Vec<&str> = LIST.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).collect();
        assert!(lines.len() > 100, "{} lines", lines.len());
        assert_eq!(count(), lines.len(), "a line without a key or an action, or a key listed twice");
        // Each says what was wrong and where it was seen.
        for line in &lines {
            assert_eq!(line.matches(" | ").count(), 2, "{line}");
        }
        assert!(action(0).is_none() && !left_out(0) && !other_network(0));
        assert!(lines.iter().any(|l| l.contains(" leave ")));
    }
}
