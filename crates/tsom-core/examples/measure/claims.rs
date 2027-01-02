//! The claims that people cited, and the figures that tell one fact from another.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::path::Path;

/// One claim that a person cited.
#[derive(Clone)]
pub struct Claim {
    pub file: String,
    pub line: usize,
    pub sentence: String,
    /// Each node that it cites, with the words that it quotes from it.
    pub quotes: Vec<(String, String)>,
}

impl Claim {
    pub fn nodes(&self) -> Vec<String> {
        let nodes: BTreeSet<&String> = self.quotes.iter().map(|(node, _)| node).collect();
        nodes.into_iter().cloned().collect()
    }

    /// Whether `words` of `node` hold a quotation of this claim, or are a part of one.
    pub fn is_quoted(&self, node: &str, words: &str) -> bool {
        let words = flat(words);
        self.quotes
            .iter()
            .filter(|(cited, _)| cited == node)
            .any(|(_, quote)| words.contains(quote.as_str()) || quote.contains(&words))
    }

    pub fn telling_figures(&self) -> BTreeSet<String> {
        let figures = figures(&self.sentence).into_iter();
        figures
            .filter_map(|(figure, is_telling)| is_telling.then_some(figure))
            .collect()
    }
}

pub fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn read(root: &Path, work: &str) -> Result<Vec<Claim>, Box<dyn Error>> {
    let project = tsom_core::open_project(root)?;
    let work = project
        .works
        .iter()
        .find(|known| known.name == work)
        .ok_or_else(|| format!("tsom.toml names no work `{work}`"))?;
    let mut all = Vec::new();
    for listed in &work.files {
        let document = tsom_core::read_document(root, &listed.file)?;
        for claim in document.claims {
            // A claim of several paragraphs is looked for by its first.
            let sentence = flat(claim.text.trim().split("\n\n").next().unwrap_or_default());
            if claim.anchors.is_empty() || sentence.is_empty() {
                continue;
            }
            let quotes = claim.anchors.iter();
            all.push(Claim {
                file: listed.file.clone(),
                line: claim.line,
                sentence,
                quotes: quotes.map(|a| (a.node.clone(), flat(&a.span))).collect(),
            });
        }
    }
    Ok(all)
}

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

    fn telling(text: &str) -> Vec<String> {
        let claim = Claim {
            file: String::new(),
            line: 1,
            sentence: text.to_owned(),
            quotes: Vec::new(),
        };
        claim.telling_figures().into_iter().collect()
    }

    #[test]
    fn a_telling_figure_has_a_decimal_or_three_digits_and_is_no_year() {
        assert_eq!(telling("It was 36.6% of 87 in FY2023."), ["36.6"]);
        assert_eq!(
            telling("In 1980 and 2019–2023, 103 of 293."),
            ["103", "293"]
        );
        assert_eq!(
            telling("It holds $8,438,389, not 2,019."),
            ["2019", "8438389"]
        );
        assert!(telling("Fifty-four of 54, or 3.0, by 1999.").is_empty());
    }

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

    #[test]
    fn words_are_quoted_only_from_the_node_that_holds_them() {
        let claim = Claim {
            file: String::new(),
            line: 1,
            sentence: String::new(),
            quotes: vec![("a/one".to_owned(), "the bridge fell".to_owned())],
        };
        assert!(claim.is_quoted("a/one", "So the  bridge\nfell in May."));
        assert!(claim.is_quoted("a/one", "bridge fell"));
        assert!(!claim.is_quoted("a/two", "the bridge fell"));
        assert!(!claim.is_quoted("a/one", "the bridge stands"));
    }
}
