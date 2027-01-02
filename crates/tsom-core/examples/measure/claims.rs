//! The claims that people cited, and the figures that tell one fact from another.

use std::collections::BTreeSet;
use std::error::Error;
use std::path::Path;

use serde::{Deserialize, Serialize};
use tsom_core::{Cited, figures};

/// One claim that a person cited.
#[derive(Clone)]
pub struct Claim {
    pub file: String,
    pub line: usize,
    pub sentence: String,
    /// Each node that it cites, with the words that it quotes from it.
    pub quotes: Vec<(String, String)>,
    /// Words that it rests on and does not quote, each with its node. Only a sentence that was written for a trial names
    /// them.
    pub rests_on: Vec<(String, String)>,
}

/// A sentence that was written for a trial, as the folder's `claims.json` holds it.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Written {
    pub sentence: String,
    pub cites: Vec<Cited>,
    /// Words of the cited nodes that it does not quote.
    pub rests_on: Vec<Cited>,
}

impl Written {
    /// `line` is its place in the file.
    pub fn claim(self, line: usize) -> Claim {
        let pairs = |all: Vec<Cited>| all.into_iter().map(|one| (one.node, flat(&one.span)));
        Claim {
            file: "claims.json".to_owned(),
            line,
            sentence: self.sentence,
            quotes: pairs(self.cites).collect(),
            rests_on: pairs(self.rests_on).collect(),
        }
    }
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
                rests_on: Vec::new(),
            });
        }
    }
    Ok(all)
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
            rests_on: Vec::new(),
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
    fn words_are_quoted_only_from_the_node_that_holds_them() {
        let claim = Claim {
            file: String::new(),
            line: 1,
            sentence: String::new(),
            quotes: vec![("a/one".to_owned(), "the bridge fell".to_owned())],
            rests_on: Vec::new(),
        };
        assert!(claim.is_quoted("a/one", "So the  bridge\nfell in May."));
        assert!(claim.is_quoted("a/one", "bridge fell"));
        assert!(!claim.is_quoted("a/two", "the bridge fell"));
        assert!(!claim.is_quoted("a/one", "the bridge stands"));
    }
}
