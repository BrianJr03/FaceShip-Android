//! The words of the status line, in the languages the game is played in.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    English,
    French,
    Spanish,
}

/// "242 stars, 4 lives": with one star or one life, the singular. (French counts zero as singular too.)
pub fn counts(lang: Lang, stars: u32, lives: u32) -> String {
    let one = |n: u32| if lang == Lang::French { n <= 1 } else { n == 1 };
    let (star, life) = match lang {
        Lang::English => (["stars", "star"], ["lives", "life"]),
        Lang::French => (["étoiles", "étoile"], ["vies", "vie"]),
        Lang::Spanish => (["estrellas", "estrella"], ["vidas", "vida"]),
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
    }
}
