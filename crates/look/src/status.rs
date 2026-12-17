//! The words of the Discord status: where the player is, in the game's own words in the language it is played in (the galaxy's
//! name and the mission's, as the game's message files have them) and what they have (stars and lives).

use crate::assets::open_archive;
use crate::formats::msbt;
use crate::gamefiles::GameDir;
use sb4_presence::text::{Lang, counts};
use sb4_settings::Language;
use std::collections::HashMap;

/// What the game's own name for the ship that is the hub is, in all three languages.
const SHIP: &str = "Starship Mario";

const MESSAGES: &str = "MessageData/SystemMessage.arc";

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
}

impl StageNames {
    /// Reads them from the game's `files` folder, in the language's own folder.
    pub fn read(game: &GameDir, language: Language) -> StageNames {
        let menus = match language {
            Language::English => "In the menus",
            Language::French => "Dans les menus",
            Language::Spanish => "En los menús",
        };
        let mut names = StageNames { menus, ..Default::default() };
        let Some(archive) = open_archive(game, &format!("LocalizeData/{}/{MESSAGES}", language.folder())) else { return names };
        for (file, prefix, into) in [("GalaxyName.msbt", "GalaxyName_", 0), ("ScenarioName.msbt", "ScenarioName_", 1)] {
            let Some(messages) = archive.find_suffix(file).and_then(|f| msbt::decode(archive.bytes(f))) else { continue };
            for (label, text) in messages {
                let (Some(key), text) = (label.strip_prefix(prefix), text.trim()) else { continue };
                if !text.is_empty() {
                    let table = if into == 0 { &mut names.galaxies } else { &mut names.missions };
                    table.insert(key.to_string(), text.to_string());
                }
            }
        }
        names
    }

    pub fn from_pairs(galaxies: &[(&str, &str)], missions: &[(&str, &str)]) -> StageNames {
        let table = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        StageNames { galaxies: table(galaxies), missions: table(missions), menus: "In the menus" }
    }

    pub fn is_empty(&self) -> bool {
        self.galaxies.is_empty()
    }

    /// The first line of the status.
    pub fn details(&self, place: Place) -> String {
        match place {
            Place::Menu => self.menus.to_string(),
            Place::Ship => SHIP.to_string(),
            Place::Map(stage) => match self.galaxies.get(stage) {
                Some(world) => format!("{SHIP}: {world}"),
                None => SHIP.to_string(),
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

/// The second line: "242 stars, 4 lives" in the language.
pub fn counts_line(language: Language, stars: u32, lives: u32) -> String {
    counts(
        match language {
            Language::English => Lang::English,
            Language::French => Lang::French,
            Language::Spanish => Lang::Spanish,
        },
        stars,
        lives,
    )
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
    fn the_second_line_follows_the_language() {
        assert_eq!(counts_line(Language::French, 242, 4), "242 étoiles, 4 vies");
        assert_eq!(counts_line(Language::Spanish, 1, 1), "1 estrella, 1 vida");
    }
}
