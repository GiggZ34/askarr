//! Names compared the way people type them: lower case, without accents, in any
//! language TMDB is read in.

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Lower case, accents dropped: `Animación` reads `animacion`, `Amélie` reads `amelie`.
pub fn unaccented(text: &str) -> String {
    text.nfd()
        .filter(|c| !is_combining_mark(*c))
        .collect::<String>()
        .to_lowercase()
}

/// Letters and digits only: `Science-Fiction` and `science fiction` read the same.
pub fn letters(text: &str) -> String {
    unaccented(text).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The words, without punctuation: `Spider-Man: No Way Home` and
/// `Spider.Man.No.Way.Home` give the same ones.
pub fn words(text: &str) -> Vec<String> {
    unaccented(text)
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_of_every_language_are_dropped() {
        assert_eq!(unaccented("Animación Ñandú"), "animacion nandu");
        assert_eq!(unaccented("États-Unis"), "etats-unis");
        assert_eq!(
            letters("Science-Fiction & Fantastique"),
            "sciencefictionfantastique"
        );
        assert_eq!(letters("Amélie"), letters("Amelie"));
        assert_eq!(words("Spider-Man: No Way Home"), words("Spider.Man.No.Way.Home"));
        assert_eq!(words("  Léon  "), vec!["leon"]);
    }
}
