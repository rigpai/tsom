//! The words of a paragraph, put back into Markdown with as many of the file's own bytes as can stay.
//!
//! The old words and the new ones are lined up. A word that stayed is written as the file had it, and so are the line
//! break and the markup beside it. Only the rest is written anew. Nothing here knows whether the result reads back as it
//! should: [`crate::save()`] reads it again, and asks for more care when it does not.

use std::cmp::Reverse;
use std::ops::Range;

use pulldown_cmark::{Event, Tag};

use crate::anchor::{Parsed, is_undefined_marker};
use crate::document::{Mark, Run};

/// The smallest thing that stays or goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum What {
    Word(String),
    /// Any number of spaces, or a line break in the file. The page shows them all as one space.
    Space,
    Code(String),
    Marker(String),
    Break,
    Html(String),
}

impl What {
    /// The tree gives these no marks, even between bold words.
    const fn has_marks(&self) -> bool {
        matches!(self, Self::Word(_) | Self::Code(_) | Self::Space)
    }
}

/// One thing in a paragraph. Two paragraphs with the same atoms are the same to a reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Atom {
    pub what: What,
    /// In the order of [`Mark`], because a reader sees no nesting.
    marks: Vec<Mark>,
}

const fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

/// Cuts `text` where words and spaces meet.
fn cut(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let rest = text.get(at..).filter(|rest| !rest.is_empty())?;
        let spaces = rest.starts_with(is_space);
        let len = rest.find(|c| is_space(c) != spaces).unwrap_or(rest.len());
        let from = at;
        at += len;
        Some((from, &rest[..len]))
    })
}

/// What a reader sees of `runs`. Spaces at the ends are left out, and so is the bold of a space at the end of bold words,
/// because Markdown holds neither.
pub(crate) fn atoms<'a>(runs: impl IntoIterator<Item = &'a Run>) -> Vec<Atom> {
    let mut atoms: Vec<Atom> = Vec::new();
    let mut add = |what: What, marks: &[Mark]| {
        let mut marks = marks.to_vec();
        marks.sort();
        marks.dedup();
        match (atoms.last_mut(), &what) {
            (None, What::Space | What::Break) => return,
            (Some(last), What::Space) if last.what == What::Break => return,
            (Some(last), What::Space) if last.what == What::Space => {
                last.marks.retain(|mark| marks.contains(mark));
                return;
            }
            (Some(last), What::Break) if last.what == What::Space => {
                atoms.pop();
            }
            (Some(last), What::Word(more)) if last.marks == marks => {
                if let What::Word(text) = &mut last.what {
                    text.push_str(more);
                    return;
                }
            }
            _ => {}
        }
        atoms.push(Atom { what, marks });
    };
    for run in runs {
        match run {
            Run::Words { text, marks } => {
                for (_, piece) in cut(text) {
                    let what = if piece.starts_with(is_space) {
                        What::Space
                    } else {
                        What::Word(piece.to_owned())
                    };
                    add(what, marks);
                }
            }
            Run::Code { text, .. } if text.is_empty() => {}
            Run::Code { text, marks } => add(What::Code(text.clone()), marks),
            Run::Marker { label, .. } => add(What::Marker(label.clone()), &[]),
            Run::Break => add(What::Break, &[]),
            Run::Html { text } => add(What::Html(text.clone()), &[]),
        }
    }
    while atoms
        .last()
        .is_some_and(|atom| matches!(atom.what, What::Space | What::Break))
    {
        atoms.pop();
    }
    for at in 0..atoms.len() {
        if atoms[at].what == What::Space {
            let around = around(&atoms, at);
            atoms[at]
                .marks
                .retain(|mark| matches!(mark, Mark::Link { .. }) || around.contains(mark));
        }
    }
    atoms
}

/// The marks that the nearest words on both sides have.
fn around(atoms: &[Atom], at: usize) -> Vec<Mark> {
    let is_word = |atom: &&Atom| matches!(atom.what, What::Word(_) | What::Code(_));
    let before = atoms[..at].iter().rev().find(is_word);
    let after = atoms[at..].iter().find(is_word);
    match (before, after) {
        (Some(before), Some(after)) => before
            .marks
            .iter()
            .filter(|mark| after.marks.contains(mark))
            .cloned()
            .collect(),
        _ => Vec::new(),
    }
}

/// A mark, and how the file writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Delimiter {
    mark: Mark,
    open: String,
    close: String,
}

/// An atom of the file, and its bytes.
#[derive(Debug)]
struct Source {
    what: What,
    range: Range<usize>,
    /// The marks it stands in, from the outside in.
    open: Vec<Delimiter>,
}

/// One paragraph of the file, or the words of a heading.
#[derive(Debug)]
pub(crate) struct Passage {
    /// Its words and their markup.
    pub range: Range<usize>,
    pub is_quoted: bool,
    sources: Vec<Source>,
}

impl Passage {
    /// Reads the events in `events`, which are those inside a paragraph or a heading that starts at `start`.
    pub fn read(
        text: &str,
        parsed: &Parsed,
        events: Range<usize>,
        start: usize,
        is_quoted: bool,
    ) -> Self {
        let mut passage = Self {
            range: start..start,
            is_quoted,
            sources: Vec::new(),
        };
        let mut open: Vec<Delimiter> = Vec::new();
        // Where the last thing ended, and whether the blank that follows it belongs to it.
        let (mut end, mut takes_blank) = (start, false);
        let mut at = events.start;
        while at < events.end {
            let (event, range) = &parsed.events[at];
            let mut range = range.clone();
            // The parser leaves out the backslash of an escape.
            if matches!(event, Event::Text(_))
                && range.start > end
                && text[..range.start].ends_with('\\')
            {
                range.start -= 1;
            }
            if at == events.start {
                passage.range.start = range.start;
            }
            if std::mem::take(&mut takes_blank)
                && !matches!(event, Event::End(_))
                && let Some(last) = passage.sources.last_mut()
            {
                last.range.end = range.start;
            }
            let whole = |what| (what, range.clone());
            let (what, place) = match event {
                Event::Start(tag) => {
                    let inner = parsed.end_of(at) - 1;
                    let last = parsed.events[inner - 1].1.end;
                    if let Some(delimiter) = delimiter(tag, text, &range, last) {
                        end = range.start + delimiter.open.len();
                        open.push(delimiter);
                    }
                    at += 1;
                    continue;
                }
                Event::End(_) => {
                    open.pop();
                    end = range.end;
                    at += 1;
                    continue;
                }
                Event::Text(label) if is_undefined_marker(text, label, &range) => {
                    // Its brackets are the text before it and after it.
                    at += 1;
                    passage.pop_bracket();
                    let what = What::Marker(label[1..].to_owned());
                    (what, range.start - 1..range.end + 1)
                }
                Event::Text(words) => {
                    let written = &text[range.clone()];
                    if written.ends_with(&**words) && written.len() - words.len() < 2 {
                        let first = range.end - words.len();
                        for (from, piece) in cut(words) {
                            let place = first + from..first + from + piece.len();
                            let place =
                                if from == 0 { range.start } else { place.start }..place.end;
                            passage.add_words(piece, place, &open);
                        }
                    } else {
                        // An entity, such as `&amp;`.
                        passage.add_words(words, range.clone(), &open);
                    }
                    end = range.end;
                    at += 1;
                    continue;
                }
                Event::SoftBreak => {
                    takes_blank = true;
                    (What::Space, end..range.end)
                }
                Event::HardBreak => {
                    takes_blank = true;
                    whole(What::Break)
                }
                Event::Code(code) => whole(What::Code(code.to_string())),
                Event::FootnoteReference(label) => whole(What::Marker(label.to_string())),
                _ => whole(What::Html(text[range.clone()].to_owned())),
            };
            end = place.end;
            passage.sources.push(Source {
                what,
                range: place,
                open: open.clone(),
            });
            at += 1;
        }
        passage.range.end = end.max(passage.range.start);
        passage.leave_out_blanks(text);
        passage
    }

    /// Leaves out the spaces and line breaks that [`atoms`] leaves out. Their bytes go to the gap that they stand in.
    fn leave_out_blanks(&mut self, text: &str) {
        let mut kept: Vec<Source> = Vec::new();
        for source in std::mem::take(&mut self.sources) {
            match (kept.last(), &source.what) {
                (None, What::Space | What::Break) => continue,
                (Some(last), What::Space) if last.what == What::Break => continue,
                (Some(last), What::Space) if last.what == What::Space => {
                    // Of two, the one in fewer marks is the space that the page has.
                    if last.open.len() <= source.open.len() {
                        continue;
                    }
                    kept.pop();
                }
                (Some(last), What::Break) if last.what == What::Space => {
                    kept.pop();
                }
                _ => {}
            }
            kept.push(source);
        }
        while kept
            .last()
            .is_some_and(|last| matches!(last.what, What::Space | What::Break))
        {
            kept.pop();
        }
        // A blank at the end belongs to the block. The parser may count it with the last word.
        let words = text[..self.range.end].trim_end_matches(is_space).len();
        self.range.end = words.max(self.range.start);
        if let Some(last) = kept.last_mut() {
            last.range.end = last.range.end.min(self.range.end);
        }
        self.sources = kept;
    }

    fn add_words(&mut self, piece: &str, range: Range<usize>, open: &[Delimiter]) {
        let is_blank = piece.chars().all(is_space);
        if let Some(last) = self.sources.last_mut()
            && last.range.end == range.start
            && last.open == open
        {
            match &mut last.what {
                What::Word(text) if !is_blank => {
                    text.push_str(piece);
                    last.range.end = range.end;
                    return;
                }
                What::Space if is_blank => {
                    last.range.end = range.end;
                    return;
                }
                _ => {}
            }
        }
        self.sources.push(Source {
            what: if is_blank {
                What::Space
            } else {
                What::Word(piece.to_owned())
            },
            range,
            open: open.to_vec(),
        });
    }

    /// Takes back the `[` of a marker that the parser gave as text.
    fn pop_bracket(&mut self) {
        let Some(last) = self.sources.last_mut() else {
            return;
        };
        if let What::Word(text) = &mut last.what {
            text.pop();
            last.range.end -= 1;
            if text.is_empty() {
                self.sources.pop();
            }
        }
    }

    /// The bytes between an atom and the one before it, which are the ends and the starts of marks.
    fn gap(&self, at: usize) -> Range<usize> {
        let from = match at.checked_sub(1) {
            Some(before) => self.sources[before].range.end,
            None => self.range.start,
        };
        let to = self
            .sources
            .get(at)
            .map_or(self.range.end, |source| source.range.start);
        from..to
    }
}

/// How the file writes a mark. `last` is where the last thing inside it ends.
fn delimiter(tag: &Tag, text: &str, range: &Range<usize>, last: usize) -> Option<Delimiter> {
    let (mark, len) = match tag {
        Tag::Strong => (Mark::Strong, 2),
        Tag::Emphasis => (Mark::Emphasis, 1),
        Tag::Strikethrough if text[range.clone()].starts_with("~~") => (Mark::Strikethrough, 2),
        Tag::Strikethrough => (Mark::Strikethrough, 1),
        Tag::Link {
            dest_url, title, ..
        } => {
            let mark = Mark::Link {
                href: dest_url.to_string(),
                title: title.to_string(),
            };
            return Some(Delimiter {
                mark,
                open: text[range.start..=range.start].to_owned(),
                close: text[last.max(range.start + 1)..range.end].to_owned(),
            });
        }
        _ => return None,
    };
    Some(Delimiter {
        mark,
        open: text[range.start..range.start + len].to_owned(),
        close: text[range.end - len..range.end].to_owned(),
    })
}

/// Where an atom of the page was in the file: the passage, and the place in it.
pub(crate) type Home = Option<(usize, usize)>;

/// Lines up the paragraphs of the page with the passages of the file.
pub(crate) fn align(passages: &[Passage], paragraphs: &[Vec<Atom>]) -> Vec<Vec<Home>> {
    // `None` stands between two paragraphs.
    let mut old: Vec<(Option<&What>, Home)> = Vec::new();
    for (at, passage) in passages.iter().enumerate() {
        let sources = passage.sources.iter().enumerate();
        old.extend(sources.map(|(place, source)| (Some(&source.what), Some((at, place)))));
        old.push((None, None));
    }
    let mut new: Vec<Option<&What>> = Vec::new();
    for paragraph in paragraphs {
        new.extend(paragraph.iter().map(|atom| Some(&atom.what)));
        new.push(None);
    }
    let words: Vec<Option<&What>> = old.iter().map(|(what, _)| *what).collect();
    let mut homes = pair(&words, &new)
        .into_iter()
        .map(|at| at.and_then(|at| old[at].1));
    paragraphs
        .iter()
        .map(|paragraph| {
            let here = homes.by_ref().take(paragraph.len()).collect();
            homes.next();
            here
        })
        .collect()
}

/// The most that [`pair`] compares. Above it, what lies between the same start and the same end is written anew.
const MOST: usize = 1 << 24;

/// For each of `new`, the one of `old` that it is. The pairs keep the order of both, and hold as many words as can be.
fn pair(old: &[Option<&What>], new: &[Option<&What>]) -> Vec<Option<usize>> {
    let mut pairs = vec![None; new.len()];
    let same = |(old, new): &(&Option<&What>, &Option<&What>)| old == new;
    let start = old.iter().zip(new).take_while(same).count();
    let (rest_old, rest_new) = (&old[start..], &new[start..]);
    let end = rest_old
        .iter()
        .rev()
        .zip(rest_new.iter().rev())
        .take_while(same)
        .count();
    for (at, pair) in pairs.iter_mut().enumerate().take(start) {
        *pair = Some(at);
    }
    for back in 1..=end {
        pairs[new.len() - back] = Some(old.len() - back);
    }
    let (old, new) = (
        &rest_old[..rest_old.len() - end],
        &rest_new[..rest_new.len() - end],
    );
    let width = new.len() + 1;
    if old.len().saturating_mul(width) > MOST {
        return pairs;
    }
    // A word counts for more than a space, or the spaces alone would decide.
    let worth = |what: Option<&What>| match what {
        None | Some(What::Space) => 1_u32,
        _ => 4,
    };
    let mut best = vec![0_u32; (old.len() + 1) * width];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            best[i * width + j] = if old[i] == new[j] {
                worth(old[i]) + best[(i + 1) * width + j + 1]
            } else {
                best[(i + 1) * width + j].max(best[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < old.len() && j < new.len() {
        if old[i] == new[j] {
            pairs[start + j] = Some(start + i);
            (i, j) = (i + 1, j + 1);
        } else if best[(i + 1) * width + j] >= best[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

/// How much is done to make the words read back as they stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(crate) enum Care {
    /// The old bytes stay, and a new word is escaped where it clearly must be.
    #[default]
    Light,
    /// Each mark of punctuation in a new word is escaped.
    New,
    /// The old words of the block are escaped too. Its line breaks stay.
    All,
}

impl Care {
    pub const fn more(self) -> Option<Self> {
        match self {
            Self::Light => Some(Self::New),
            Self::New => Some(Self::All),
            Self::All => None,
        }
    }
}

/// Writes one paragraph.
pub(crate) struct Writer<'a> {
    pub text: &'a str,
    pub passages: &'a [Passage],
    /// The file's own line end.
    pub line_end: &'static str,
    pub is_quoted: bool,
    /// A heading after `#` has no second line.
    pub is_one_line: bool,
    pub care: Care,
}

impl Writer<'_> {
    pub fn write(&self, atoms: &[Atom], homes: &[Home]) -> String {
        let targets: Vec<Vec<Mark>> = (0..atoms.len())
            .map(|at| {
                if atoms[at].what.has_marks() {
                    atoms[at].marks.clone()
                } else {
                    around(atoms, at)
                }
            })
            .collect();
        let mut out = String::new();
        let mut open: Vec<Delimiter> = Vec::new();
        let mut is_line_start = true;
        for (at, atom) in atoms.iter().enumerate() {
            let before = out.len();
            match self.same_markup(atom, &targets[at], at, homes, &open) {
                Some((passage, place)) => {
                    out.push_str(&self.text[passage.gap(place)]);
                    open.clone_from(&passage.sources[place].open);
                }
                None => self.turn(&mut out, &mut open, &targets[at..], &homes[at..]),
            }
            is_line_start &= out.len() == before;
            let piece = self.atom(atom, at, homes[at], is_line_start);
            is_line_start = piece.contains('\n');
            out.push_str(&piece);
        }
        let end = homes.last().copied().flatten().map(|(passage, place)| {
            let passage = &self.passages[passage];
            (passage, place)
        });
        match end {
            Some((passage, place))
                if self.care < Care::All
                    && place + 1 == passage.sources.len()
                    && passage.sources[place].open == open =>
            {
                out.push_str(&self.text[passage.gap(place + 1)]);
            }
            _ => {
                for delimiter in open.iter().rev() {
                    out.push_str(&delimiter.close);
                }
            }
        }
        out
    }

    /// The atom's place in the file, when the markup before it is the same there as here.
    fn same_markup(
        &self,
        atom: &Atom,
        target: &[Mark],
        at: usize,
        homes: &[Home],
        open: &[Delimiter],
    ) -> Option<(&Passage, usize)> {
        let (number, place) = homes[at].filter(|_| self.care < Care::All)?;
        let passage = &self.passages[number];
        let (follows, was_open): (bool, &[Delimiter]) = match place.checked_sub(1) {
            Some(before) => (
                at > 0 && homes[at - 1] == Some((number, before)),
                &passage.sources[before].open,
            ),
            None => (at == 0, &[]),
        };
        let mut marks: Vec<Mark> = passage.sources[place]
            .open
            .iter()
            .map(|delimiter| delimiter.mark.clone())
            .collect();
        marks.sort();
        let is_same = follows && was_open == open && (!atom.what.has_marks() || marks == target);
        is_same.then_some((passage, place))
    }

    /// Ends the marks that stop here, and starts the ones that start here.
    fn turn(
        &self,
        out: &mut String,
        open: &mut Vec<Delimiter>,
        targets: &[Vec<Mark>],
        homes: &[Home],
    ) {
        let target = &targets[0];
        let stays = open
            .iter()
            .take_while(|delimiter| target.contains(&delimiter.mark))
            .count();
        for delimiter in open.drain(stays..).rev() {
            out.push_str(&delimiter.close);
        }
        let mut starts: Vec<(usize, &Mark)> = target
            .iter()
            .filter(|mark| !open.iter().any(|delimiter| delimiter.mark == **mark))
            .map(|mark| {
                let holds = targets.iter().take_while(|target| target.contains(mark));
                (holds.count(), mark)
            })
            .collect();
        // The one that lasts longest goes outside, so that none crosses another.
        starts.sort_by_key(|(holds, mark)| (Reverse(*holds), !matches!(mark, Mark::Link { .. })));
        for (holds, mark) in starts {
            let delimiter = self
                .old_delimiter(mark, &homes[..holds])
                .unwrap_or_else(|| self.new_delimiter(mark));
            out.push_str(&delimiter.open);
            open.push(delimiter);
        }
    }

    /// How the file writes the mark around one of the words that stayed, or else near them. A link's text can be its
    /// address too, so a link with no word left is written anew.
    fn old_delimiter(&self, mark: &Mark, homes: &[Home]) -> Option<Delimiter> {
        if self.care == Care::All {
            return None;
        }
        let stayed = homes
            .iter()
            .flatten()
            .map(|(passage, place)| &self.passages[*passage].sources[*place]);
        let near = self
            .passages
            .iter()
            .filter(|_| !matches!(mark, Mark::Link { .. }))
            .flat_map(|passage| &passage.sources);
        stayed
            .chain(near)
            .flat_map(|source| &source.open)
            .find(|delimiter| delimiter.mark == *mark)
            .cloned()
    }

    fn new_delimiter(&self, mark: &Mark) -> Delimiter {
        let (open, close) = match mark {
            Mark::Strong => ("**", "**".to_owned()),
            Mark::Emphasis => ("*", "*".to_owned()),
            Mark::Strikethrough => ("~~", "~~".to_owned()),
            Mark::Link { href, title } => ("[", self.link_end(href, title)),
        };
        Delimiter {
            mark: mark.clone(),
            open: open.to_owned(),
            close,
        }
    }

    fn link_end(&self, href: &str, title: &str) -> String {
        let escape = |text: &str, also: &[char]| -> String {
            let mut escaped = String::new();
            for c in text.chars() {
                if c == '\\' || also.contains(&c) || (c == '&' && self.care > Care::Light) {
                    escaped.push('\\');
                }
                escaped.push(c);
            }
            escaped
        };
        let address = escape(href, &['<', '>']);
        let needs_brackets = href.is_empty() || href.contains([' ', '(', ')']);
        let address = if needs_brackets {
            format!("<{address}>")
        } else {
            address
        };
        if title.is_empty() {
            format!("]({address})")
        } else {
            format!("]({address} \"{}\")", escape(title, &['"']))
        }
    }

    fn atom(&self, atom: &Atom, at: usize, home: Home, is_line_start: bool) -> String {
        let home = home.map(|(passage, place)| (&self.passages[passage], place));
        let old = home.map(|(passage, place)| &self.text[passage.sources[place].range.clone()]);
        let next_line = || {
            let quote = if self.is_quoted { "> " } else { "" };
            format!("{}{quote}", self.line_end)
        };
        // A line break holds the start of the next line, which is another one inside a quotation.
        let fits = |old: &&str| {
            !old.contains('\n')
                || (!self.is_one_line
                    && home.is_some_and(|(passage, _)| passage.is_quoted == self.is_quoted))
        };
        let kept = old.filter(fits);
        let kept_word = kept.filter(|_| self.care < Care::All);
        match &atom.what {
            What::Space => match (kept, old) {
                (Some(kept), _) => kept.to_owned(),
                (None, Some(_)) if !self.is_one_line => next_line(),
                _ => " ".to_owned(),
            },
            What::Break => kept.map_or_else(|| format!("\\{}", next_line()), str::to_owned),
            What::Word(word) => {
                let written = kept_word.map_or_else(|| escape(word, self.care), str::to_owned);
                // It stood at the start of a line before, and it was read as a word.
                let is_proven = self.care == Care::Light
                    && kept_word.is_some()
                    && home.is_some_and(|(passage, place)| match place.checked_sub(1) {
                        Some(before) => {
                            at > 0
                                && self.text[passage.sources[before].range.clone()].contains('\n')
                        }
                        None => true,
                    });
                if is_line_start && !is_proven && starts_a_block(word, self.care) {
                    escape_start(&written)
                } else {
                    written
                }
            }
            What::Code(code) => kept_word.map_or_else(|| fence(code), str::to_owned),
            What::Marker(label) => kept_word.map_or_else(|| format!("[^{label}]"), str::to_owned),
            What::Html(html) => html.clone(),
        }
    }
}

fn fence(code: &str) -> String {
    let longest = code
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or_default();
    let ticks = "`".repeat(longest + 1);
    let is_padded = code.starts_with(' ') && code.ends_with(' ') && !code.trim().is_empty();
    let pad = if is_padded || code.starts_with('`') || code.ends_with('`') {
        " "
    } else {
        ""
    };
    format!("{ticks}{pad}{code}{pad}{ticks}")
}

/// Writes a word so that no character in it is markup.
///
/// With light care `[open]` stays as typed, because yidam reads such a tag in the prose.
fn escape(word: &str, care: Care) -> String {
    let mut escaped = String::new();
    let mut before = None;
    let mut rest = word.chars();
    while let Some(c) = rest.next() {
        let after = rest.clone().next();
        let is_markup = if care == Care::Light {
            match c {
                '\\' => after.is_none_or(|c| c.is_ascii_punctuation()),
                '`' => true,
                '*' => word != "*",
                '_' => {
                    !(before.is_some_and(char::is_alphanumeric)
                        && after.is_some_and(char::is_alphanumeric))
                }
                '~' => before == Some('~') || after == Some('~'),
                '<' => after.is_some_and(|c| c.is_alphabetic() || matches!(c, '/' | '!' | '?')),
                '&' => {
                    after.is_some_and(|c| c.is_alphanumeric() || c == '#')
                        && rest.as_str().contains(';')
                }
                '[' => after == Some('^'),
                ']' => matches!(after, Some('(' | '[')),
                _ => false,
            }
        } else {
            matches!(
                c,
                '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '&' | '~' | '|' | '#' | '!' | ':'
            )
        };
        if is_markup {
            escaped.push('\\');
        }
        escaped.push(c);
        before = Some(c);
    }
    escaped
}

/// Whether a line that starts with `word` could be something else than a line of words.
fn starts_a_block(word: &str, care: Care) -> bool {
    let all = |of: &[char]| word.chars().all(|c| of.contains(&c));
    let digits = word.trim_start_matches(|c: char| c.is_ascii_digit());
    let is_number = digits.len() < word.len() && digits.starts_with(['.', ')']);
    if care > Care::Light {
        return is_number || word.starts_with(['-', '+', '=', '#', '>', '|', ':', '~', '*']);
    }
    (is_number && digits.len() == 1)
        || matches!(word, "-" | "+" | "*")
        || word.starts_with(['>', '|'])
        || word.starts_with("~~~")
        || all(&['#'])
        || all(&['='])
        || all(&['-', ':', '|'])
}

fn escape_start(written: &str) -> String {
    let digits = written.len()
        - written
            .trim_start_matches(|c: char| c.is_ascii_digit())
            .len();
    let (number, rest) = written.split_at(digits);
    if rest.starts_with(['\\', '&']) {
        written.to_owned()
    } else {
        format!("{number}\\{rest}")
    }
}
