//! The figures in a text, so that two texts can be held to each other.

use std::collections::BTreeMap;

/// The figures in a text, and whether each is telling: it has a decimal, or three digits or more, and is not a year.
/// `1,158` and `1158` are the same figure, and so are `36.6` and `36.60`.
pub fn figures(text: &str) -> BTreeMap<String, bool> {
    let letters: Vec<char> = text.chars().collect();
    let is_digit = |at: usize| letters.get(at).is_some_and(char::is_ascii_digit);
    let mut found = BTreeMap::new();
    let mut at = 0;
    while at < letters.len() {
        let (mut figure, mut has_comma, mut has_point) = (String::new(), false, false);
        while let Some(&letter) = letters.get(at) {
            let is_thousands = (1..=3).all(|next| is_digit(at + next)) && !is_digit(at + 4);
            match letter {
                '0'..='9' => figure.push(letter),
                ',' if !figure.is_empty() && !has_point && is_thousands => has_comma = true,
                '.' if !figure.is_empty() && !has_point && is_digit(at + 1) => {
                    has_point = true;
                    figure.push(letter);
                }
                _ => break,
            }
            at += 1;
        }
        if figure.is_empty() {
            at += 1;
            continue;
        }
        if has_point {
            figure = figure
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned();
        }
        let is_year = figure.len() == 4
            && !has_comma
            && (figure.starts_with("19") || figure.starts_with("20"));
        let is_telling = figure.contains('.') || (figure.len() >= 3 && !is_year);
        *found.entry(figure).or_default() |= is_telling;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_is_the_same_however_it_is_written() {
        let same = |one: &str, other: &str| figures(one).keys().eq(figures(other).keys());
        assert!(same("1,158 places", "1158"));
        assert!(same("36.60%", "36.6"));
        assert!(!same("36.6", "36.65"));
        // A list with no spaces is not one large number.
        assert!(same("12,13", "12 and 13"));
        assert!(same("1,2345", "1 2345"));
    }
}
