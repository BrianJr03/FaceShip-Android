//! The words of the status line, in the languages the game is played in.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    English,
    French,
    Spanish,
    German,
    Italian,
    Japanese,
    Chinese,
}

impl Lang {
    /// The language of a folder of the disc's `LocalizeData` (`UsFrench`, `EuFrench`, `JpJapanese`).
    pub fn of_folder(folder: &str) -> Lang {
        use Lang::*;
        let all = [("French", French), ("Spanish", Spanish), ("German", German), ("Italian", Italian), ("Japanese", Japanese), ("Chinese", Chinese)];
        all.into_iter().find(|(name, _)| folder.ends_with(name)).map_or(English, |(_, lang)| lang)
    }

    /// What stands for the title screen and the file select.
    pub fn in_the_menus(self) -> &'static str {
        match self {
            Lang::English => "In the menus",
            Lang::French => "Dans les menus",
            Lang::Spanish => "En los menús",
            Lang::German => "In den Menüs",
            Lang::Italian => "Nei menu",
            Lang::Japanese => "メニュー画面",
            Lang::Chinese => "選單畫面",
        }
    }
}

/// "242 stars, 4 lives": with one star or one life, the singular. (French counts zero as singular too.)
pub fn counts(lang: Lang, stars: u32, lives: u32) -> String {
    let one = |n: u32| if lang == Lang::French { n <= 1 } else { n == 1 };
    let (star, life) = match lang {
        Lang::English => (["stars", "star"], ["lives", "life"]),
        Lang::French => (["étoiles", "étoile"], ["vies", "vie"]),
        Lang::Spanish => (["estrellas", "estrella"], ["vidas", "vida"]),
        Lang::German => (["Sterne", "Stern"], ["Leben", "Leben"]),
        Lang::Italian => (["stelle", "stella"], ["vite", "vita"]),
        Lang::Japanese => return format!("スター {stars}、残り人数 {lives}"),
        Lang::Chinese => return format!("星星 {stars}，生命 {lives}"),
    };
    format!("{stars} {}, {lives} {}", star[one(stars) as usize], life[one(lives) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_are_said_in_each_language_with_the_singular_for_one() {
        assert_eq!(counts(Lang::English, 242, 4), "242 stars, 4 lives");
        assert_eq!(counts(Lang::English, 1, 1), "1 star, 1 life");
        assert_eq!(counts(Lang::English, 0, 5), "0 stars, 5 lives");
        assert_eq!(counts(Lang::French, 242, 4), "242 étoiles, 4 vies");
        assert_eq!(counts(Lang::French, 1, 1), "1 étoile, 1 vie");
        assert_eq!(counts(Lang::French, 0, 2), "0 étoile, 2 vies");
        assert_eq!(counts(Lang::Spanish, 242, 4), "242 estrellas, 4 vidas");
        assert_eq!(counts(Lang::Spanish, 1, 1), "1 estrella, 1 vida");
        assert_eq!(counts(Lang::German, 1, 1), "1 Stern, 1 Leben");
        assert_eq!(counts(Lang::Italian, 242, 1), "242 stelle, 1 vita");
        assert_eq!(counts(Lang::Japanese, 1, 4), "スター 1、残り人数 4");
    }

    #[test]
    fn a_folder_says_its_language() {
        let folders = ["UsEnglish", "EuFrench", "UsSpanish", "EuGerman", "EuItalian", "JpJapanese", "AsTradChinese"];
        use Lang::*;
        assert_eq!(folders.map(Lang::of_folder), [English, French, Spanish, German, Italian, Japanese, Chinese]);
    }
}
