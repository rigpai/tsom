//! Finds passages of the corpus for the writer to cite (RFC-0001, "How a sentence is cited").
//!
//! yidam searches and ranks. This module cuts a node's words into what a person can pick, and never changes them.

use std::ops::Range;
use std::path::Path;

use serde::Serialize;

use crate::anchor::{flatten, sentence_starts};
use crate::yidam::{self, Show};
use crate::{Error, yaml};

/// What yidam found for some words, the best first.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Search {
    pub hits: Vec<Hit>,
    /// Why yidam found nothing, in its words.
    pub absence: Option<String>,
    /// Whether yidam could compare only words and not meanings, because it had no index.
    pub by_words: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Hit {
    /// `<class>/<name>`.
    pub node: String,
    pub label: String,
    /// Some words of the node, near the ones that were looked for.
    pub snippet: String,
}

/// A node's own words, in the pieces that a writer can quote.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct NodeText {
    pub node: String,
    /// The node's own name for itself.
    pub label: Option<String>,
    pub passages: Vec<Passage>,
}

/// One paragraph of a node. A quote never runs past its end.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Passage {
    /// The key that holds it: `description`, or the name of a property.
    pub key: String,
    /// Side by side, they are the paragraph as the node has it.
    pub pieces: Vec<Piece>,
    /// The refusals that the node declares in this paragraph.
    pub refusals: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Piece {
    pub text: String,
    /// Whether it is a sentence. What stands between two sentences is a space, a tag or the mark of a list.
    pub is_sentence: bool,
}

/// Searches the corpus through its yidam.
///
/// # Errors
///
/// Returns an error when there is no yidam, or when it gives no answer.
pub fn search(root: &Path, query: &str) -> Result<Search, Error> {
    let binary = yidam::find(root)?;
    let found = yidam::retrieve(&binary, root, &flatten(query), 10, Show::Snippet)?;
    Ok(Search {
        hits: found
            .results
            .into_iter()
            .map(|hit| Hit {
                label: hit.label.unwrap_or_else(|| hit.id.clone()),
                node: hit.id,
                snippet: flatten(&hit.text),
            })
            .collect(),
        absence: found.absence.map(|absence| absence.message),
        by_words: found.degraded,
    })
}

/// Reads all the words of `node` that an anchor can quote.
///
/// # Errors
///
/// Returns an error when there is no yidam, or when it does not give the node.
pub fn read_node(root: &Path, node: &str) -> Result<NodeText, Error> {
    let shown = yidam::show(&yidam::find(root)?, root, node)?;
    let words = yaml::node(&shown.content);
    let mut passages = Vec::new();
    for (key, text) in words.texts {
        // A value of one word, such as the name of a kind, says nothing that a claim can rest on.
        if !text.trim().contains(char::is_whitespace) {
            continue;
        }
        passages.extend(paragraphs(&text).into_iter().map(|paragraph| Passage {
            key: key.clone(),
            pieces: pieces(&paragraph),
            refusals: refusals_in(&words.refusals, &paragraph),
        }));
    }
    Ok(NodeText {
        node: node.to_owned(),
        label: shown.label,
        passages,
    })
}

/// A node's whole file. It holds the values of one word too, which [`read_node`] leaves out. Only the measure needs this.
///
/// # Errors
///
/// Returns an error when there is no yidam, or when it does not know the node.
pub fn node_file(root: &Path, node: &str) -> Result<String, Error> {
    Ok(yidam::show(&yidam::find(root)?, root, node)?.content)
}

/// The refusals whose words are in `paragraph`.
pub(crate) fn refusals_in(refusals: &[String], paragraph: &str) -> Vec<String> {
    let paragraph = flatten(paragraph);
    refusals
        .iter()
        .filter(|refusal| paragraph.contains(&flatten(refusal)))
        .cloned()
        .collect()
}

/// The paragraphs of a text, which a blank line parts.
pub(crate) fn paragraphs(text: &str) -> Vec<String> {
    let text = text.replace("\r\n", "\n");
    let mut paragraphs = vec![String::new()];
    for line in text.lines() {
        if line.trim().is_empty() {
            paragraphs.push(String::new());
        } else if let Some(paragraph) = paragraphs.last_mut() {
            paragraph.push_str(line);
            paragraph.push('\n');
        }
    }
    paragraphs
        .iter()
        .map(|paragraph| paragraph.trim().to_owned())
        .filter(|paragraph| !paragraph.is_empty())
        .collect()
}

fn pieces(paragraph: &str) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut add = |text: &str, is_sentence: bool| match pieces.last_mut() {
        _ if text.is_empty() => {}
        Some(last) if !last.is_sentence && !is_sentence => last.text.push_str(text),
        _ => pieces.push(Piece {
            text: text.to_owned(),
            is_sentence,
        }),
    };
    for item in items(paragraph) {
        // To the reader of a sentence, the marks of bold words close it as a quotation mark does.
        let prose = item.replace(['*', '_'], "'");
        let starts = sentence_starts(&prose, &code(item));
        let mut from = 0;
        for to in starts.into_iter().chain([item.len()]) {
            let words = words_in(&item[from..to]);
            let (start, end) = (from + words.start, from + words.end);
            add(&item[from..start], false);
            add(&item[start..end], start < end);
            add(&item[end..to], false);
            from = to;
        }
    }
    pieces
}

/// Cuts a paragraph before each line that starts an item of a list, a heading or a quotation.
fn items(paragraph: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let mut from = 0;
    let mut at = 0;
    for line in paragraph.split_inclusive('\n') {
        if at > from && mark(line) > 0 {
            items.push(&paragraph[from..at]);
            from = at;
        }
        at += line.len();
    }
    items.push(&paragraph[from..]);
    items
}

/// How long the mark is that starts a line of a list, a heading or a quotation, with the space around it.
fn mark(line: &str) -> usize {
    let words = line.trim_start();
    let number = words.trim_start_matches(|c: char| c.is_ascii_digit());
    let rest = if number.len() < words.len() {
        number.strip_prefix(['.', ')'])
    } else if words.starts_with('#') {
        Some(words.trim_start_matches('#'))
    } else {
        words.strip_prefix(['-', '*', '+', '>'])
    };
    match rest {
        Some(rest) if rest.starts_with(char::is_whitespace) => line.len() - rest.trim_start().len(),
        _ => 0,
    }
}

/// Where the words of a sentence are, without the spaces, the mark and the tags at its ends.
fn words_in(sentence: &str) -> Range<usize> {
    let mut start = mark(sentence);
    let mut end = sentence.trim_end().len().max(start);
    loop {
        let rest = &sentence[start..end];
        let words = rest.trim_start();
        let space = rest.len() - words.len();
        let Some(tag) = tag_at_start(words) else {
            start += space;
            break;
        };
        start += space + tag;
    }
    while let Some(tag) = tag_at_end(&sentence[start..end]) {
        end = start + sentence[start..end - tag].trim_end().len();
    }
    start..end
}

/// How long the tag is that `words` start with, such as `[verified]`, with the backticks around it.
fn tag_at_start(words: &str) -> Option<usize> {
    let body = words.strip_prefix('`').unwrap_or(words);
    let inner = body.strip_prefix('[')?;
    let to = inner.find([']', '['])?;
    let after = inner[to..].strip_prefix(']')?;
    let after = if body.len() < words.len() {
        after.strip_prefix('`')?
    } else {
        after
    };
    let is_tag =
        inner.starts_with(|c: char| c.is_ascii_lowercase()) && !after.starts_with(['(', '[', ':']);
    is_tag.then_some(words.len() - after.len())
}

/// How long the tag is that `words` end with.
fn tag_at_end(words: &str) -> Option<usize> {
    let at = words.rfind('[')?;
    let at = at - usize::from(words[..at].ends_with('`'));
    let is_apart = words[..at].is_empty() || words[..at].ends_with(char::is_whitespace);
    (is_apart && tag_at_start(&words[at..]) == Some(words.len() - at)).then_some(words.len() - at)
}

/// Where code stands in some Markdown, by its backticks.
fn code(text: &str) -> Vec<Range<usize>> {
    let ticks: Vec<usize> = text.match_indices('`').map(|(at, _)| at).collect();
    let (pairs, _) = ticks.as_chunks();
    pairs.iter().map(|[from, to]| *from..*to).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sentences(paragraph: &str) -> Vec<String> {
        let pieces = pieces(paragraph);
        let all: String = pieces.iter().map(|piece| piece.text.as_str()).collect();
        assert_eq!(all, paragraph, "the pieces are the paragraph");
        pieces
            .into_iter()
            .filter(|piece| piece.is_sentence)
            .map(|piece| piece.text)
            .collect()
    }

    #[test]
    fn a_sentence_is_picked_without_the_tags_at_its_ends() {
        for (paragraph, expected) in [
            (
                "It reads.\n[verified] It was moved\nin 1968, by the\n[record](../a.md). [verified]",
                vec![
                    "It reads.",
                    "It was moved\nin 1968, by the\n[record](../a.md).",
                ],
            ),
            (
                "`[inference]` He is late. `[closed 2026-09-13]` **It is\nsharp.** So.",
                vec!["He is late.", "**It is\nsharp.**", "So."],
            ),
            (
                "It fell [verified] and rose [open]",
                vec!["It fell [verified] and rose"],
            ),
            (
                "See [the record] for it [x](y)",
                vec!["See [the record] for it [x](y)"],
            ),
            (
                "[record](../a.md) says so.",
                vec!["[record](../a.md) says so."],
            ),
            ("[verified]", vec![]),
            ("[Sic] is a[bc]", vec!["[Sic] is a[bc]"]),
            ("`[open] is no tag", vec!["`[open] is no tag"]),
        ] {
            assert_eq!(sentences(paragraph), expected, "{paragraph}");
        }
    }

    #[test]
    fn the_items_of_a_list_are_picked_one_by_one_without_their_marks() {
        assert_eq!(
            sentences(
                "It has two:\n- It is *made* of steel. [verified]\n  It stands.\n2. Read each hour\n> Never - ever.\n## A head"
            ),
            [
                "It has two:",
                "It is *made* of steel.",
                "It stands.",
                "Read each hour",
                "Never - ever.",
                "A head"
            ]
        );
        assert_eq!(
            sentences("-5 degrees is *cold*.\n1968 was dry."),
            ["-5 degrees is *cold*.", "1968 was dry."]
        );
    }

    #[test]
    fn a_full_stop_in_code_ends_no_sentence() {
        assert_eq!(
            sentences("Run `a. B` now. Then stop."),
            ["Run `a. B` now.", "Then stop."]
        );
    }

    #[test]
    fn a_blank_line_parts_two_paragraphs() {
        assert_eq!(
            paragraphs("\n One.\r\nTwo.\n  \n\nThree.\n"),
            ["One.\nTwo.", "Three."]
        );
        assert!(paragraphs(" \n").is_empty());
    }

    #[test]
    fn a_refusal_belongs_to_the_paragraph_that_holds_it() {
        let refusals = [
            "It does not\nsay **why**.".to_owned(),
            "Nor when.".to_owned(),
        ];
        assert_eq!(
            refusals_in(&refusals, "It fell. It does\nnot say **why**."),
            refusals[..1]
        );
        assert!(refusals_in(&refusals, "It does not say why.").is_empty());
    }
}
