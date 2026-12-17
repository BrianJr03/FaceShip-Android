//! The words of the Discord status: where the player is, in the game's own words in the language it is played in (the galaxy's
//! name and the mission's, as the game's message files have them) and what they have (stars and lives).

use crate::assets::open_archive;
use crate::formats::{bcsv::Table, msbt};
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
    /// The scenarios that are Green Stars, by stage and scenario (`StarCreekGalaxy4`): which Green Star of its galaxy each is.
    /// The game names these `GreenStar1` to `GreenStar3`, not after the galaxy.
    greens: HashMap<String, u32>,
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
            let Some(messages) = archive.find_suffix(file).and_then(|f| msbt::decode_units(archive.bytes(f))) else { continue };
            for (label, units) in messages {
                let text = plain(&units);
                let (Some(key), text) = (label.strip_prefix(prefix), text.trim()) else { continue };
                if !text.is_empty() {
                    let table = if into == 0 { &mut names.galaxies } else { &mut names.missions };
                    table.insert(key.to_string(), text.to_string());
                }
            }
        }
        let stages: Vec<String> = names.galaxies.keys().filter(|k| !k.starts_with("WorldMap")).cloned().collect();
        for stage in stages {
            let Some(scenarios) = open_archive(game, &format!("StageData/{stage}/{stage}Scenario.arc")) else { continue };
            let Some(data) = scenarios.find_suffix("ScenarioData.bcsv").and_then(|f| Table::decode(scenarios.bytes(f))) else { continue };
            let mut green: Vec<i64> = (0..data.len())
                .filter(|&row| data.text(row, "PowerStarType") == Some("Green"))
                .filter_map(|row| data.int(row, "ScenarioNo"))
                .collect();
            green.sort_unstable();
            for (index, scenario) in green.into_iter().enumerate() {
                names.greens.insert(format!("{stage}{scenario}"), index as u32 + 1);
            }
        }
        names
    }

    pub fn from_pairs(galaxies: &[(&str, &str)], missions: &[(&str, &str)]) -> StageNames {
        let table = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        StageNames { galaxies: table(galaxies), missions: table(missions), menus: "In the menus", ..Default::default() }
    }

    /// Marks a scenario as the `n`th Green Star of its galaxy (for tests).
    pub fn with_green(mut self, stage: &str, scenario: u32, n: u32) -> StageNames {
        self.greens.insert(format!("{stage}{scenario}"), n);
        self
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
                let key = match self.greens.get(&format!("{stage}{mission}")) {
                    Some(n) => format!("GreenStar{n}"),
                    None => format!("{stage}{mission}"),
                };
                match self.missions.get(&key) {
                    Some(mission) => format!("{galaxy} - {mission}"),
                    None => galaxy.to_string(),
                }
            }
        }
    }
}

/// What the player's name stands for in the messages that carry it (the status does not know whose it is).
const PLAYER: &str = "Mario";
/// The control code's first unit, the unit that ends a region of one, and the group of the player's name.
const CODE: u16 = 0x0E;
const REGION_END: u16 = 0x0F;
const NAME_GROUP: u16 = 5;

/// A message's text without its control codes, where the game puts the player's name in: `Mario`. A code is its first unit,
/// its group, its type, the bytes of its parameters, then the parameters.
fn plain(units: &[u16]) -> String {
    let mut text: Vec<u16> = Vec::with_capacity(units.len());
    let mut at = 0;
    while at < units.len() {
        match units[at] {
            CODE => {
                if units.get(at + 1) == Some(&NAME_GROUP) {
                    text.extend(PLAYER.encode_utf16());
                }
                at += 4 + units.get(at + 3).map_or(0, |bytes| *bytes as usize / 2);
            }
            REGION_END => at += 3,
            unit => {
                text.push(unit);
                at += 1;
            }
        }
    }
    String::from_utf16_lossy(&text)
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
        // While the scenario select is open the game holds -1 as the scenario: the galaxy alone is said.
        assert_eq!(names.details(Place::Level { stage: "StarCreekGalaxy", mission: u32::MAX }), "Cosmic Cove Galaxy");
        assert_eq!(names.details(Place::Level { stage: "StarCreekGalaxy", mission: 0 }), "Cosmic Cove Galaxy");
        assert_eq!(names.details(Place::Level { stage: "Unknown", mission: 1 }), "Super Mario Galaxy 2");
        assert_eq!(names.details(Place::Map("WorldMap02Galaxy")), "Starship Mario: World 2");
        assert_eq!(names.details(Place::Map("WorldMap05Galaxy")), "Starship Mario");
        assert_eq!(names.details(Place::Ship), "Starship Mario");
        assert_eq!(names.details(Place::Menu), "In the menus");
    }

    #[test]
    fn a_green_star_scenario_is_named_by_its_number_among_the_galaxys_green_stars() {
        let names = StageNames::from_pairs(&[("StarCreekGalaxy", "Cosmic Cove Galaxy")], &[("GreenStar2", "Green Star 2")]).with_green("StarCreekGalaxy", 5, 2);
        assert_eq!(names.details(Place::Level { stage: "StarCreekGalaxy", mission: 5 }), "Cosmic Cove Galaxy - Green Star 2");
        assert_eq!(names.details(Place::Level { stage: "StarCreekGalaxy", mission: 6 }), "Cosmic Cove Galaxy");
    }

    #[test]
    fn the_players_name_is_put_in_and_other_codes_are_dropped() {
        let name = [0x0E, 5, 0, 2, 0xCD];
        let colour = [0x0E, 0, 3, 2, 0xFFFF];
        let units: Vec<u16> = [&[0xA1][..], &name, &[0x20], &colour, &[0x76, 0x73, 0x0F, 0, 0, 0x21]].concat();
        assert_eq!(plain(&units), "\u{a1}Mario vs!");
    }

    #[test]
    fn the_second_line_follows_the_language() {
        assert_eq!(counts_line(Language::French, 242, 4), "242 étoiles, 4 vies");
        assert_eq!(counts_line(Language::Spanish, 1, 1), "1 estrella, 1 vida");
    }

    /// Development aid: `SB4_GAME_FILES=<files folder or its parent> SB4_STATUS_OUT=<file> cargo test -p sb4-look status -- --ignored`
    /// writes the first line the status would show for every stage and scenario on the disc, in each language, and fails if one
    /// is over what Discord takes.
    #[test]
    #[ignore]
    fn every_stage_of_the_disc_has_a_line_that_fits() {
        let (Ok(dir), Ok(out)) = (std::env::var("SB4_GAME_FILES"), std::env::var("SB4_STATUS_OUT")) else { return };
        let game = GameDir::locate(std::path::Path::new(&dir)).unwrap();
        let mut report = String::new();
        let mut stages: Vec<String> = std::fs::read_dir(game.files.join("StageData")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        stages.sort();
        for language in [Language::English, Language::French, Language::Spanish] {
            let names = StageNames::read(&game, language);
            for stage in stages.iter().filter(|s| s.ends_with("Galaxy")) {
                let count = open_archive(&game, &format!("StageData/{stage}/{stage}Scenario.arc"))
                    .and_then(|a| a.find_suffix("ScenarioData.bcsv").and_then(|f| Table::decode(a.bytes(f))))
                    .map_or(1, |t| t.len() as u32);
                for mission in 1..=count {
                    let place = if stage.starts_with("WorldMap") { Place::Map(stage) } else { Place::Level { stage, mission } };
                    let line = names.details(place);
                    assert!(sb4_presence::fit(&line).is_some(), "{stage}:{mission}: {line}");
                    report += &format!("{language:?}\t{stage}:{mission}\t{line}\n");
                }
            }
        }
        std::fs::write(out, report).unwrap();
    }
}
