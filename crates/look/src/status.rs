//! The words of the Discord status: where the player is, in the game's own words in the language it is played in (the galaxy's
//! name and the mission's, as the game's message files have them) and what they have (stars and lives).

use crate::assets::open_archive;
use crate::formats::msbt;
use crate::gamefiles::GameDir;
pub use sb4_presence::text::counts as counts_line;
use sb4_presence::text::Lang;
use sb4_settings::DiscLanguage;
use std::collections::HashMap;

const MESSAGES: &str = "MessageData/SystemMessage.arc";
/// The message that says where the ship's button on the map goes, which ends in the ship's name.
const SHIP_MESSAGES: &str = "MessageData/LayoutMessage.arc";
const SHIP_LABEL: &str = "GalaxySelect_StartMarioFace";

/// Where in the game the player is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place<'a> {
    /// The title screen and the file select.
    Menu,
    /// The hub, Starship Mario.
    Ship,
    /// A world's map: the stage's name (`WorldMap03Galaxy`).
    Map(&'a str),
    /// A level and its mission (from 1).
    Level { stage: &'a str, mission: u32 },
}

/// The names of the galaxies and of their missions.
#[derive(Default)]
pub struct StageNames {
    galaxies: HashMap<String, String>,
    missions: HashMap<String, String>,
    /// What stands for the title screen and the file select, in the language.
    menus: &'static str,
    /// What the game's own text of the language calls the hub, Starship Mario in America's English.
    ship: String,
}

impl StageNames {
    /// Reads them from the game's `files` folder, in the language's own folder.
    pub fn read(game: &GameDir, language: DiscLanguage) -> StageNames {
        let lang = Lang::of_folder(language.folder);
        let mut names = StageNames { menus: lang.in_the_menus(), ship: lang.ship().to_string(), ..Default::default() };
        names.read_ship(game, language, lang);
        let Some(archive) = open_archive(game, &format!("LocalizeData/{}/{MESSAGES}", language.folder)) else { return names };
        for (file, prefix, into) in [("GalaxyName.msbt", "GalaxyName_", 0), ("ScenarioName.msbt", "ScenarioName_", 1)] {
            let Some(messages) = archive.find_suffix(file).and_then(|f| msbt::decode(archive.bytes(f))) else { continue };
            for (label, text) in messages {
                // A name may be on two lines in the game; the status has it on one, with one space.
                let (Some(key), text) = (label.strip_prefix(prefix), text.split_whitespace().collect::<Vec<_>>().join(" ")) else { continue };
                if !text.is_empty() {
                    let table = if into == 0 { &mut names.galaxies } else { &mut names.missions };
                    table.insert(key.to_string(), text);
                }
            }
        }
        names
    }

    /// The hub's name in the game's own words, from the sentence that ends in it, where the
    /// language's files have one; else the language's table has it.
    fn read_ship(&mut self, game: &GameDir, language: DiscLanguage, lang: Lang) {
        let Some(archive) = open_archive(game, &format!("LocalizeData/{}/{SHIP_MESSAGES}", language.folder)) else { return };
        let Some(messages) = archive.find_suffix("Layout_GalaxySelect.msbt").and_then(|f| msbt::decode(archive.bytes(f))) else { return };
        let sentence = messages.into_iter().find(|(label, _)| label == SHIP_LABEL).and_then(|(_, text)| lang.ship_in(&text));
        if let Some(name) = sentence {
            self.ship = name;
        }
    }

    /// The hub's name.
    pub fn ship(&self) -> &str {
        if self.ship.is_empty() { Lang::English.ship() } else { &self.ship }
    }

    pub fn from_pairs(galaxies: &[(&str, &str)], missions: &[(&str, &str)]) -> StageNames {
        let table = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        StageNames { galaxies: table(galaxies), missions: table(missions), menus: "In the menus", ship: Lang::English.ship().to_string() }
    }

    pub fn is_empty(&self) -> bool {
        self.galaxies.is_empty()
    }

    /// The first line of the status.
    pub fn details(&self, place: Place) -> String {
        match place {
            Place::Menu => self.menus.to_string(),
            Place::Ship => self.ship().to_string(),
            Place::Map(stage) => match self.galaxies.get(stage) {
                Some(world) => format!("{}: {world}", self.ship()),
                None => self.ship().to_string(),
            },
            Place::Level { stage, mission } => {
                let galaxy = self.galaxies.get(stage).map(String::as_str).unwrap_or("Super Mario Galaxy 2");
                match self.missions.get(&format!("{stage}{mission}")) {
                    Some(mission) => format!("{galaxy} - {mission}"),
                    None => galaxy.to_string(),
                }
            }
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_line_is_the_galaxy_and_the_mission_in_the_games_words() {
        let names = StageNames::from_pairs(
            &[("StarCreekGalaxy", "Cosmic Cove Galaxy"), ("WorldMap02Galaxy", "World 2")],
            &[("StarCreekGalaxy2", "Dive into the Cosmic Cove")],
        );
        assert_eq!(names.details(Place::Level { stage: "StarCreekGalaxy", mission: 2 }), "Cosmic Cove Galaxy - Dive into the Cosmic Cove");
        assert_eq!(names.details(Place::Level { stage: "StarCreekGalaxy", mission: 9 }), "Cosmic Cove Galaxy");
        assert_eq!(names.details(Place::Level { stage: "Unknown", mission: 1 }), "Super Mario Galaxy 2");
        assert_eq!(names.details(Place::Map("WorldMap02Galaxy")), "Starship Mario: World 2");
        assert_eq!(names.details(Place::Map("WorldMap05Galaxy")), "Starship Mario");
        assert_eq!(names.details(Place::Ship), "Starship Mario");
        assert_eq!(names.details(Place::Menu), "In the menus");
    }

    #[test]
    fn the_hub_is_named_as_each_language_of_each_version_names_it() {
        use sb4_settings::Region;
        let mut seen = 0;
        for folder in crate::gamefiles::test_games() {
            let Some(game) = GameDir::locate(&folder) else { continue };
            let Some(region) = game.game_id().as_deref().and_then(Region::from_game_id) else { continue };
            // The languages the version has: Japan's and Asia's have one, which any choice gets.
            let chosen = if region.languages().is_empty() { vec![sb4_settings::Language::English] } else { region.languages().to_vec() };
            for language in chosen {
                let disc = region.language(language);
                let names = StageNames::read(&game, disc);
                let lang = Lang::of_folder(disc.folder);
                // Read from the game's sentence, it is what the table says; the lines are named by it.
                assert_eq!(names.ship(), lang.ship(), "{}", disc.folder);
                assert_eq!(names.details(Place::Ship), lang.ship());
                assert!(names.details(Place::Map("NoSuchWorld")).starts_with(lang.ship()));
                // The galaxies are there, with no furigana or code in their names.
                assert!(!names.is_empty(), "{}", disc.folder);
                for place in [Place::Level { stage: "BigGalaxy", mission: 1 }, Place::Level { stage: "GhostConveyorGalaxy", mission: 1 }] {
                    let line = names.details(place);
                    assert!(!line.chars().any(|c| c.is_control() || c == '\u{FFFD}'), "{}: {line}", disc.folder);
                    assert!(!line.contains("  "), "{}: {line}", disc.folder);
                    assert_ne!(line, "Super Mario Galaxy 2", "{} has the galaxy's name", disc.folder);
                    eprintln!("{}: {line} | {}", disc.folder, counts_line(lang, 242, 4));
                }
                seen += 1;
            }
        }
        eprintln!("{seen} languages of the game's files read");
    }

    #[test]
    fn the_second_line_follows_the_language() {
        assert_eq!(counts_line(Lang::French, 242, 4), "242 étoiles, 4 vies");
        assert_eq!(counts_line(Lang::Spanish, 1, 1), "1 estrella, 1 vida");
    }
}
