//! Sets the words to judge beside the few passages that bear on them (RFC-0001, "What the ledger showed").

use std::collections::{BTreeMap, BTreeSet};
use std::io::{IsTerminal, stdout};

use crate::claims::flat;

/// A heading, and the text under it.
pub type Part = (String, String);

/// Below this many columns, the passages stand under the words to judge.
const SIDE_BY_SIDE: usize = 90;

/// About how many characters of one passage are shown.
const SHOWN: usize = 500;

/// Words that tell nothing, of four letters or more. "Notes" is what the request calls the nodes. A shorter word tells nothing either, unless it is a figure.
const COMMON: &str = "about after alone also although always among another around because been before being between both but \
     came could does done down during each either else even ever every from give goes going have having here however \
     into itself just less like made make many more most much must near never next none note notes only other ours over same says \
     shall should since some still such than that their them then there these they this those though through under \
     until upon very well were what when where whether which while whose will with within without would your";

/// How the page looks.
#[derive(Clone, Copy)]
pub struct Look {
    pub columns: usize,
    /// Whether a match can be marked with a style. If not, it stands between stars.
    pub is_terminal: bool,
}

impl Look {
    /// A program cannot ask for the width without `unsafe` or a package, so the shell gives it in `COLUMNS`.
    pub fn of_this_terminal() -> Self {
        let columns = std::env::var("COLUMNS").ok();
        let columns = columns.and_then(|columns| columns.parse().ok());
        Self {
            columns: columns.unwrap_or(100).clamp(40, 160),
            is_terminal: stdout().is_terminal(),
        }
    }

    fn marked(self, word: &str) -> String {
        if self.is_terminal {
            format!("\x1b[1;4m{word}\x1b[0m")
        } else {
            format!("*{word}*")
        }
    }
}

/// The words of a text that can match another text.
#[derive(Clone, Default)]
pub struct Words(BTreeSet<String>);

impl Words {
    pub fn of(text: &str) -> Self {
        Self(text.split_whitespace().filter_map(key).collect())
    }

    fn of_parts(parts: &[Part]) -> Self {
        Self(
            parts
                .iter()
                .flat_map(|(_, text)| Self::of(text).0)
                .collect(),
        )
    }

    fn hold(&self, word: &str) -> bool {
        key(word).is_some_and(|key| self.0.contains(&key))
    }
}

/// Words with one beginning match, such as "repair" and "repaired".
fn key(word: &str) -> Option<String> {
    let word = word.trim_matches(|one: char| !one.is_alphanumeric());
    let word = word.to_lowercase().replace('’', "'");
    if word.contains(|one: char| one.is_ascii_digit()) {
        return Some(word.replace(',', ""));
    }
    if word.chars().count() < 4 || COMMON.split_whitespace().any(|one| one == word) {
        return None;
    }
    let word = word.strip_suffix("'s").unwrap_or(&word);
    let word = word.strip_suffix('s').unwrap_or(word);
    Some(word.chars().take(6).collect())
}

/// The words to judge beside the passages. A word of `sought` that stands on both sides is marked on both. More marks
/// than that hide the ones that matter.
pub fn page(judged: &[Part], passages: &[Part], sought: &Words, look: Look) -> String {
    let (left, right) = (Words::of_parts(judged), Words::of_parts(passages));
    let both = |one: &&String| left.0.contains(*one) && right.0.contains(*one);
    let words = Words(sought.0.iter().filter(both).cloned().collect());
    if look.columns < SIDE_BY_SIDE {
        let mut lines = lines(judged, &words, look.columns, look);
        lines.extend(self::lines(passages, &words, look.columns, look));
        return lines.into_iter().map(|(line, _)| line + "\n").collect();
    }
    let width = (look.columns - 3) * 2 / 5;
    let judged = lines(judged, &words, width, look);
    let passages = lines(passages, &words, look.columns - 3 - width, look);
    (0..judged.len().max(passages.len()))
        .map(|at| {
            let (one, shown) = judged.get(at).cloned().unwrap_or_default();
            let other = passages.get(at).map_or("", |(line, _)| line);
            format!("{one}{} | {other}", " ".repeat(width.saturating_sub(shown)))
                .trim_end()
                .to_owned()
                + "\n"
        })
        .collect()
}

/// Each part whole, one under another.
pub fn whole(parts: &[Part], words: &Words, look: Look) -> String {
    let lines = lines(parts, words, look.columns, look);
    lines.into_iter().map(|(line, _)| line + "\n").collect()
}

/// Lines of `width` columns at most, each with the number that it fills.
fn lines(parts: &[Part], words: &Words, width: usize, look: Look) -> Vec<(String, usize)> {
    let mut all = Vec::new();
    for (heading, text) in parts {
        all.extend(wrapped(heading, None, width, look));
        all.extend(wrapped(text, Some(words), width, look));
        all.push((String::new(), 0));
    }
    all
}

fn wrapped(text: &str, words: Option<&Words>, width: usize, look: Look) -> Vec<(String, usize)> {
    let mut lines = vec![(String::new(), 0)];
    let words_of = text.split_whitespace().flat_map(|word| pieces(word, width));
    for word in words_of {
        let long = word.chars().count();
        if let Some((_, filled)) = lines.last()
            && *filled > 0
            && filled + 1 + long > width
        {
            lines.push((String::new(), 0));
        }
        if let Some((line, filled)) = lines.last_mut() {
            if *filled > 0 {
                line.push(' ');
                *filled += 1;
            }
            let is_marked = words.is_some_and(|words| words.hold(word));
            if is_marked {
                line.push_str(&look.marked(word));
            } else {
                line.push_str(word);
            }
            *filled += long + if is_marked && !look.is_terminal { 2 } else { 0 };
        }
    }
    lines
}

/// A word that is wider than its column, such as the name of a node, is cut.
fn pieces(word: &str, width: usize) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut left = word;
    while let Some((at, _)) = left.char_indices().nth(width) {
        pieces.push(&left[..at]);
        left = &left[at..];
    }
    pieces.push(left);
    pieces
}

/// The passages of a node that bear on `words`: each one that `pointed_at` names, and then `others_shown` that share the
/// most with them. A word that few paragraphs hold counts for more.
pub fn bearing(
    node: &[Part],
    pointed_at: &[Part],
    others_shown: usize,
    words: &Words,
) -> Vec<Part> {
    let mut kept: Vec<Part> = Vec::new();
    let mut seen = BTreeSet::new();
    for (heading, text) in pointed_at {
        let text = flat(text);
        let at = node.iter().position(|(_, words)| words.contains(&text));
        seen.extend(at);
        let shown = at.map_or_else(|| text.clone(), |at| excerpt(&node[at].1, &text, words));
        match kept.iter_mut().find(|(_, known)| *known == shown) {
            Some((known, _)) => *known = format!("{known}, {heading}"),
            None => kept.push((heading.clone(), shown)),
        }
    }
    let held: Vec<BTreeSet<String>> = node
        .iter()
        .map(|(_, text)| Words::of(text).0.intersection(&words.0).cloned().collect())
        .collect();
    let mut counts: BTreeMap<&String, usize> = BTreeMap::new();
    for word in held.iter().flatten() {
        *counts.entry(word).or_default() += 1;
    }
    // One rare word tells more than several common ones. Whole numbers are enough to put them in order.
    let worth = |word: &String| 1_000_000 / counts[word].pow(2);
    let weight = |at: usize| -> usize { held[at].iter().map(worth).sum() };
    let mut others: Vec<usize> = (0..node.len())
        .filter(|at| !seen.contains(at) && !held[*at].is_empty())
        .collect();
    others.sort_by_key(|at| (std::cmp::Reverse(weight(*at)), *at));
    others.truncate(others_shown);
    for at in others {
        let (key, text) = &node[at];
        kept.push((format!("ELSEWHERE, in {key}"), excerpt(text, "", words)));
    }
    kept
}

/// The sentences of `text` that hold `must`, and that share the most with `words`. Of two such pieces, the longer one.
fn excerpt(text: &str, must: &str, words: &Words) -> String {
    let length = |text: &str| text.chars().count();
    if length(text) <= SHOWN {
        return text.to_owned();
    }
    let mut ends: Vec<usize> = text.match_indices(". ").map(|(at, _)| at + 2).collect();
    ends.push(text.len());
    let starts: Vec<usize> = std::iter::once(0)
        .chain(ends.iter().copied())
        .take(ends.len())
        .collect();
    let must = if length(must) > SHOWN { "" } else { must };
    let mut best: Option<((usize, usize), &str)> = None;
    for (from, start) in starts.iter().enumerate() {
        for end in &ends[from..] {
            let piece = &text[*start..*end];
            // One long sentence is shown all the same, when it holds what must be seen.
            if piece.contains(must) && (length(piece) <= SHOWN || *end == ends[from]) {
                let shared = Words::of(piece).0.intersection(&words.0).count();
                let worth = (shared, length(piece));
                if best.is_none_or(|(most, _)| worth > most) {
                    best = Some((worth, piece));
                }
            }
        }
    }
    let piece = best.map_or(if must.is_empty() { text } else { must }, |(_, piece)| {
        piece
    });
    let before = if text.starts_with(piece) { "" } else { "... " };
    let after = if text.ends_with(piece) { "" } else { " ..." };
    format!("{before}{}{after}", piece.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Look = Look {
        columns: 100,
        is_terminal: false,
    };

    fn part(heading: &str, text: &str) -> Part {
        (heading.to_owned(), text.to_owned())
    }

    #[test]
    fn what_stands_on_both_sides_is_marked_on_both() {
        let judged = [part(
            "SENTENCE",
            "Most homes were repaired by 1,200 owners.",
        )];
        let passages = [part("a/one", "Owners could not repair 1200 of them.")];
        let all = Words::of_parts(&judged);
        let page_of = |sought: &Words| page(&judged, &passages, sought, PLAIN);
        let few = page_of(&Words::of("repaired homes"));
        assert!(few.contains("*repair*") && !few.contains("*Owners*") && !few.contains("*homes*"));
        let page = page_of(&all);
        for seen in [
            "*repaired*",
            "*1,200*",
            "*owners.*",
            "*Owners*",
            "*repair*",
            "*1200*",
        ] {
            assert!(page.contains(seen), "{seen}: {page}");
        }
        assert!(!page.contains("*Most*") && !page.contains("*of*") && !page.contains("*homes*"));
        assert!(page.lines().next().unwrap().starts_with("SENTENCE"));
        assert!(page.lines().next().unwrap().ends_with("| a/one"));
    }

    #[test]
    fn a_page_stays_within_its_columns_and_a_narrow_one_has_one_column() {
        let text = "The river fell to its lowest level in many years. ".repeat(20);
        let parts = [part("SENTENCE", &text)];
        for columns in [40, 89, 90, 140] {
            let page = page(&parts, &parts, &Words::of(&text), Look { columns, ..PLAIN });
            let widest = page.lines().map(|line| line.chars().count()).max().unwrap();
            // The stars of the last word can stand out.
            assert!(widest <= columns + 4, "{columns}: {widest}");
            assert_eq!(page.contains(" | "), columns >= 90, "{columns}");
        }
        let styled = Look {
            is_terminal: true,
            ..PLAIN
        };
        let name = "a".repeat(200);
        let named = page(&[part("S", &name)], &[], &Words::default(), PLAIN);
        assert!(named.lines().all(|line| line.chars().count() <= 100));
        assert_eq!(named.matches('a').count(), 200);
        // A style fills no column, so the second column stays in line.
        let repair = Words::of("repair");
        let page = page(
            &[part("S", "repair")],
            &[part("P", "repair")],
            &repair,
            styled,
        );
        assert!(page.contains(&format!("\x1b[1;4mrepair\x1b[0m{} | ", " ".repeat(32))));
    }

    fn node() -> Vec<Part> {
        let long = "Nothing is said here. ".repeat(40);
        vec![
            part("description", "The river fell in 2019."),
            part(
                "account",
                &format!("{long}The bridge was closed in May. {long}"),
            ),
            part("account", "The river is long."),
            part(
                "note",
                "The ferry ran by the bridge, and the ferry was full.",
            ),
            part("note", "Of the river no more is known."),
        ]
    }

    #[test]
    fn the_passages_are_those_pointed_at_and_the_few_that_share_the_most() {
        let pointed = [
            part("IT QUOTES", "bridge\n was closed"),
            part("IT ALSO SAYS", "closed in May"),
        ];
        let found = bearing(
            &node(),
            &pointed,
            3,
            &Words::of("The ferry and the river by the bridge."),
        );
        assert_eq!(found.len(), 1 + 3);
        // Two that stand together are shown once.
        assert_eq!(found[0].0, "IT QUOTES, IT ALSO SAYS");
        assert!(found[0].1.contains("The bridge was closed in May."));
        assert!(found[0].1.starts_with("... ") && found[0].1.ends_with(" ..."));
        assert!(found[0].1.chars().count() <= SHOWN + 8);
        // Three paragraphs hold "river", and one holds "ferry".
        assert_eq!(found[1].0, "ELSEWHERE, in note");
        assert!(found[1].1.contains("ferry"));
    }

    #[test]
    fn one_rare_word_tells_more_than_several_common_ones() {
        let node = [
            part("a", "The river and the bridge and the ferry."),
            part("b", "The river and the bridge and the ferry closed."),
            part("c", "It is a forecast."),
        ];
        let words = Words::of("river bridge ferry forecast");
        let found = bearing(&node, &[], 1, &words);
        assert_eq!(found, [part("ELSEWHERE, in c", "It is a forecast.")]);
    }

    #[test]
    fn words_that_the_node_no_longer_holds_are_shown_all_the_same() {
        let found = bearing(
            &node(),
            &[part("IT QUOTES", "It rose.")],
            3,
            &Words::default(),
        );
        assert_eq!(found, [part("IT QUOTES", "It rose.")]);
    }

    #[test]
    fn an_excerpt_holds_what_must_be_seen_however_long_it_is() {
        let long = format!("It was {}late. Then it ended.", "very ".repeat(200));
        assert!(excerpt(&long, "late.", &Words::default()).contains("late."));
        assert_eq!(
            excerpt(&long, "", &Words::of("ended")),
            "... Then it ended."
        );
        let must = "a. ".repeat(100);
        let text = format!("{must}{}", "b. ".repeat(200));
        assert!(excerpt(&text, must.trim(), &Words::default()).contains(must.trim()));
    }
}
