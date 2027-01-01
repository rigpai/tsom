//! A manuscript's file as a tree, for the app's page (RFC-0001, sections 8 and "Step 2 in pieces").
//!
//! The blocks cover the whole file. Each holds its own bytes and the blank lines after it, so that a later change to one
//! block leaves every other byte alone. What the page cannot edit is given as it is in the file, and never left out.

use std::collections::BTreeMap;
use std::fs;
use std::ops::Range;
use std::path::Path;

use pulldown_cmark::{Event, Tag};
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::anchor::{self, Anchor, Answer, Claim, Format, Made, Parsed, is_undefined_marker};
use crate::manifest::{self, Manifest};

/// One file of a work.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Document {
    /// Relative to the root.
    pub file: String,
    /// Tells this text of the file from any other. [`crate::save()`] takes it, and refuses a file that has changed since.
    pub version: String,
    /// Why [`crate::save()`] would refuse any change to the file. `None` when the writer may edit it.
    pub locked: Option<&'static str>,
    pub blocks: Vec<Block>,
    /// In the order of [`crate::Verdict::claim`].
    pub claims: Vec<Claim>,
}

/// One piece of the file. The blocks side by side are the file, byte for byte.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Block {
    /// The first byte, which starts a line.
    pub start: usize,
    /// The byte after the last one. Blank lines belong to the block above them.
    pub end: usize,
    /// From 1.
    pub line: usize,
    /// The claims that stand here, by their place in [`Document::claims`].
    pub claims: Vec<usize>,
    pub content: Content,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Content {
    Heading {
        /// From 1 to 6.
        level: u8,
        sentences: Vec<Sentence>,
    },
    Paragraph {
        sentences: Vec<Sentence>,
    },
    /// A quotation that is no anchor.
    Quote {
        paragraphs: Vec<Vec<Sentence>>,
    },
    Rule,
    /// An anchor in the flow: the cite line and its blockquote.
    Anchor(Anchor),
    Footnote {
        label: String,
        notes: Vec<Note>,
    },
    /// What the page shows and does not edit.
    AsIs {
        what: AsIs,
        text: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AsIs {
    Code,
    Frontmatter,
    Html,
    /// A paragraph or a heading that holds an image.
    Image,
    List,
    /// A quotation that holds more than paragraphs.
    Quote,
    Table,
    Yaml,
    /// Text that Markdown shows nowhere, such as the address of a link.
    Other,
}

/// A part of a footnote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Note {
    Anchor(Anchor),
    Answer(Answer),
    Paragraph { sentences: Vec<Sentence> },
    AsIs { text: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sentence {
    pub line: usize,
    /// The claims that a marker in it makes. A marker inside a sentence supports the words before it.
    pub claims: Vec<usize>,
    pub runs: Vec<Run>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Run {
    /// A line break in the file is a space here.
    Words {
        text: String,
        marks: Vec<Mark>,
    },
    Code {
        text: String,
        marks: Vec<Mark>,
    },
    /// A footnote's marker.
    Marker {
        label: String,
        #[serde(default)]
        is_defined: bool,
        /// The claim that it makes. Of markers side by side, only the first makes one. A plain note's makes none.
        #[serde(default)]
        claim: Option<usize>,
    },
    /// A line break that the writer asked for.
    Break,
    Html {
        text: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Mark {
    Strong,
    Emphasis,
    Strikethrough,
    Link { href: String, title: String },
}

/// Reads a file that a work in `tsom.toml` names.
///
/// # Errors
///
/// Returns an error when no work names the file, or when tsom cannot read it.
pub fn read_document(root: &Path, file: &str) -> Result<Document, Error> {
    let (text, format) = open(root, file)?;
    let mut document = parse(file, format, &text);
    document.locked = locked(root, file, format)?;
    Ok(document)
}

/// Why tsom never writes a file that it can read.
pub(crate) fn locked(
    root: &Path,
    file: &str,
    format: Format,
) -> Result<Option<&'static str>, Error> {
    Ok(if !manifest::is_own(root, &root.join(file))? {
        Some("it is a link to a file outside the manuscript")
    } else if format != Format::Markdown {
        Some("tsom edits only Markdown")
    } else {
        None
    })
}

/// The text of a file that a work names.
pub(crate) fn open(root: &Path, file: &str) -> Result<(String, Format), Error> {
    if !Manifest::load(root)?.files(root)?.contains_key(file) {
        return Err(Error::NotInAWork(file.to_owned()));
    }
    let format = anchor::format(file)?;
    let path = root.join(file);
    let text = fs::read_to_string(&path).map_err(|source| Error::read(&path, source))?;
    Ok((text, format))
}

/// A number that another text does not have, but for a chance of one in 2^64. It is the 64-bit FNV-1a hash.
pub(crate) fn version(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

pub(crate) fn parse(file: &str, format: Format, text: &str) -> Document {
    let mut document = if format == Format::Yaml {
        let block = (!text.is_empty()).then(|| Block {
            start: 0,
            end: text.len(),
            line: 1,
            claims: Vec::new(),
            content: Content::AsIs {
                what: AsIs::Yaml,
                text: text.to_owned(),
            },
        });
        Document {
            file: file.to_owned(),
            version: version(text),
            locked: None,
            blocks: block.into_iter().collect(),
            claims: crate::yaml::read(text).claims,
        }
    } else {
        let parsed = anchor::parse(text);
        let blocks = Builder::new(text, &parsed).blocks();
        Document {
            file: file.to_owned(),
            version: version(text),
            locked: None,
            blocks,
            claims: parsed.page.claims,
        }
    };
    for (at, claim) in document.claims.iter().enumerate() {
        let below = document
            .blocks
            .partition_point(|block| block.line <= claim.line);
        if let Some(block) = below
            .checked_sub(1)
            .and_then(|at| document.blocks.get_mut(at))
        {
            block.claims.push(at);
        }
    }
    document
}

/// The events of each note of a footnote.
fn notes_in(parsed: &Parsed<'_>, events: Range<usize>) -> Vec<Range<usize>> {
    let mut notes = Vec::new();
    let mut at = events.start;
    while at < events.end {
        let next = match parsed.made.get(&at) {
            Some((next, _)) => *next,
            None => parsed.end_of(at),
        };
        notes.push(at..next);
        at = next;
    }
    notes
}

/// The bytes of each note of the footnote that `block` is, in the order of its notes.
pub(crate) fn note_bytes(text: &str, parsed: &Parsed<'_>, block: &Block) -> Vec<Range<usize>> {
    let first = parsed
        .events
        .partition_point(|(_, range)| range.start < block.start);
    notes_in(parsed, first + 1..parsed.end_of(first) - 1)
        .into_iter()
        .map(|note| {
            let (from, to) = (
                parsed.events[note.start].1.start,
                parsed.events[note.end - 1].1.end,
            );
            from..from + text[from..to].trim_end().len()
        })
        .collect()
}

struct Builder<'a> {
    text: &'a str,
    parsed: &'a Parsed<'a>,
    /// The claim of each marker, by the marker's place in the text.
    markers: BTreeMap<usize, usize>,
}

impl<'a> Builder<'a> {
    fn new(text: &'a str, parsed: &'a Parsed<'a>) -> Self {
        let claims = parsed.page.claims.iter().enumerate();
        Self {
            text,
            parsed,
            markers: claims
                .filter_map(|(at, claim)| Some((claim.marker?, at)))
                .collect(),
        }
    }

    fn blocks(&self) -> Vec<Block> {
        let mut blocks = Vec::new();
        let front = self.parsed.front;
        if front > 0 {
            self.add(
                &mut blocks,
                0..front,
                self.as_is(AsIs::Frontmatter, 0..front),
            );
        }
        let mut at = 0;
        while at < self.parsed.events.len() {
            let (content, next) = self.block(at);
            let (first, last) = (&self.parsed.events[at].1, &self.parsed.events[next - 1].1);
            self.add(&mut blocks, first.start..last.end, content);
            at = next;
        }
        self.fill(&mut blocks, self.text.len());
        blocks
    }

    /// Adds a block, which starts where its first line does.
    fn add(&self, blocks: &mut Vec<Block>, range: Range<usize>, content: Content) {
        let line_start = self.text[..range.start].rfind('\n').map_or(0, |at| at + 1);
        let is_indent = self.text[line_start..range.start].trim().is_empty();
        let start = if is_indent { line_start } else { range.start };
        self.fill(blocks, start);
        // The first block takes what stands before it, which is blank.
        let start = blocks.last().map_or(0, |block| block.end);
        blocks.push(Block {
            start,
            end: range.end.max(start),
            line: self.parsed.line(range.start),
            claims: Vec::new(),
            content,
        });
    }

    /// Gives the text up to `to` a place. Blank lines go to the block above them, and other text is a block of its own.
    fn fill(&self, blocks: &mut Vec<Block>, to: usize) {
        let from = blocks.last().map_or(0, |block| block.end);
        let Some(gap) = self.text.get(from..to) else {
            return;
        };
        let words = gap.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
        let Some(last) = (if words.is_empty() {
            blocks.last_mut()
        } else {
            None
        }) else {
            if !words.is_empty() {
                let start = to - words.len();
                let start = self.text[from..start]
                    .rfind('\n')
                    .map_or(from, |at| from + at + 1);
                if let Some(last) = blocks.last_mut() {
                    last.end = start;
                }
                let start = blocks.last().map_or(0, |block| block.end);
                let mark = self.text[start..to].len()
                    - self.text[start..to].trim_start_matches('\u{feff}').len();
                blocks.push(Block {
                    start,
                    end: to,
                    line: self.parsed.line(to - words.len()),
                    claims: Vec::new(),
                    content: self.as_is(AsIs::Other, start + mark..to),
                });
            }
            return;
        };
        last.end = to;
    }

    fn as_is(&self, what: AsIs, range: Range<usize>) -> Content {
        Content::AsIs {
            what,
            text: self.text[range].trim_end().to_owned(),
        }
    }

    /// The block that starts at the event `at`, and where the next one is.
    fn block(&self, at: usize) -> (Content, usize) {
        let (event, range) = &self.parsed.events[at];
        let next = self.parsed.end_of(at);
        let as_is = |what| (self.as_is(what, range.clone()), next);
        match event {
            Event::Start(Tag::Heading { .. } | Tag::Paragraph) if self.has_image(at..next) => {
                as_is(AsIs::Image)
            }
            Event::Start(Tag::Heading { level, .. }) => {
                let sentences = self.sentences(at + 1..next - 1);
                let level = *level as u8;
                (Content::Heading { level, sentences }, next)
            }
            Event::Start(Tag::Paragraph) => {
                let sentences = self.sentences(at + 1..next - 1);
                (Content::Paragraph { sentences }, next)
            }
            Event::Start(Tag::BlockQuote(None)) => match self.paragraphs(at + 1..next - 1) {
                Some(paragraphs) => (Content::Quote { paragraphs }, next),
                None => as_is(AsIs::Quote),
            },
            Event::Start(Tag::BlockQuote(_)) => as_is(AsIs::Quote),
            Event::Start(Tag::HtmlBlock) => match self.parsed.made.get(&at) {
                Some((next, Made::Anchor(anchor))) => (Content::Anchor(anchor.clone()), *next),
                _ => as_is(AsIs::Html),
            },
            Event::Start(Tag::FootnoteDefinition(label)) => {
                let notes = self.notes(at + 1..next - 1);
                let label = label.to_string();
                (Content::Footnote { label, notes }, next)
            }
            Event::Start(Tag::CodeBlock(_)) => as_is(AsIs::Code),
            Event::Start(Tag::List(_)) => as_is(AsIs::List),
            Event::Start(Tag::Table(_)) => as_is(AsIs::Table),
            Event::Rule => (Content::Rule, next),
            _ => as_is(AsIs::Other),
        }
    }

    fn has_image(&self, events: Range<usize>) -> bool {
        self.parsed.events[events]
            .iter()
            .any(|(event, _)| matches!(event, Event::Start(Tag::Image { .. })))
    }

    /// The paragraphs in `events`, or `None` when something else is there too.
    fn paragraphs(&self, events: Range<usize>) -> Option<Vec<Vec<Sentence>>> {
        let mut paragraphs = Vec::new();
        let mut at = events.start;
        while at < events.end {
            let next = self.parsed.end_of(at);
            let is_paragraph = matches!(self.parsed.events[at].0, Event::Start(Tag::Paragraph));
            if !is_paragraph || self.has_image(at..next) {
                return None;
            }
            paragraphs.push(self.sentences(at + 1..next - 1));
            at = next;
        }
        Some(paragraphs)
    }

    fn notes(&self, events: Range<usize>) -> Vec<Note> {
        let notes = notes_in(self.parsed, events).into_iter();
        notes
            .map(|note| {
                match self.parsed.made.get(&note.start) {
                    Some((_, Made::Anchor(anchor))) => return Note::Anchor(anchor.clone()),
                    Some((_, Made::Answer(answer))) => return Note::Answer(answer.clone()),
                    None => {}
                }
                let (event, range) = &self.parsed.events[note.start];
                match event {
                    Event::Start(Tag::Paragraph) if !self.has_image(note.clone()) => {
                        Note::Paragraph {
                            sentences: self.sentences(note.start + 1..note.end - 1),
                        }
                    }
                    _ => Note::AsIs {
                        text: self.text[range.clone()].trim_end().to_owned(),
                    },
                }
            })
            .collect()
    }

    /// The words of a block, cut into the sentences that [`anchor::sentence_starts`] gives.
    fn sentences(&self, events: Range<usize>) -> Vec<Sentence> {
        let words = self.words(events);
        let starts = anchor::sentence_starts(&words.prose, &words.code);
        let mut sentences: Vec<Sentence> = Vec::new();
        let mut open = |at: usize, line: usize, run: Option<Run>, claim: Option<usize>| {
            while sentences.len() <= at {
                sentences.push(Sentence {
                    line,
                    claims: Vec::new(),
                    runs: Vec::new(),
                });
            }
            sentences[at].runs.extend(run);
            sentences[at].claims.extend(claim);
        };
        for piece in words.pieces {
            let Run::Words { text, marks } = &piece.run else {
                // What has no width and stands between two sentences ends the first.
                let before = match piece.run {
                    Run::Marker { .. } | Run::Html { .. } => {
                        starts.partition_point(|start| *start < piece.at)
                    }
                    _ => starts.partition_point(|start| *start <= piece.at),
                };
                open(before, piece.line, Some(piece.run), piece.claim);
                continue;
            };
            let mut from = 0;
            while from < text.len() {
                let sentence = starts.partition_point(|start| *start <= piece.at + from);
                let to = starts
                    .get(sentence)
                    .map_or(text.len(), |start| (start - piece.at).min(text.len()));
                let run = Run::Words {
                    text: text[from..to].to_owned(),
                    marks: marks.clone(),
                };
                open(sentence, piece.line, Some(run), None);
                from = to;
            }
        }
        for sentence in &mut sentences {
            sentence.runs = join(std::mem::take(&mut sentence.runs));
        }
        sentences
    }

    /// The words as the reader of anchors counts them, in pieces that each come from one line.
    fn words(&self, events: Range<usize>) -> Words {
        let mut words = Words::default();
        let mut marks = Vec::new();
        let mut at = events.start;
        while at < events.end {
            let (event, range) = &self.parsed.events[at];
            at += 1;
            let run = match event {
                Event::Start(Tag::Strong) => {
                    marks.push(Mark::Strong);
                    continue;
                }
                Event::Start(Tag::Emphasis) => {
                    marks.push(Mark::Emphasis);
                    continue;
                }
                Event::Start(Tag::Strikethrough) => {
                    marks.push(Mark::Strikethrough);
                    continue;
                }
                Event::Start(Tag::Link {
                    dest_url, title, ..
                }) => {
                    marks.push(Mark::Link {
                        href: dest_url.to_string(),
                        title: title.to_string(),
                    });
                    continue;
                }
                Event::End(_) => {
                    marks.pop();
                    continue;
                }
                Event::Text(label) if is_undefined_marker(self.text, label, range) => {
                    words.pop_bracket();
                    at += 1;
                    let claim = self.markers.get(&(range.start - 1)).copied();
                    let label = label[1..].to_owned();
                    let is_defined = false;
                    words.push(
                        Run::Marker {
                            label,
                            is_defined,
                            claim,
                        },
                        self.parsed.line(range.start),
                        claim,
                    );
                    continue;
                }
                Event::FootnoteReference(label) => Run::Marker {
                    label: label.to_string(),
                    is_defined: true,
                    claim: self.markers.get(&range.start).copied(),
                },
                Event::Text(text) => Run::Words {
                    text: text.to_string(),
                    marks: marks.clone(),
                },
                Event::SoftBreak => Run::Words {
                    text: " ".to_owned(),
                    marks: marks.clone(),
                },
                Event::Code(text) => Run::Code {
                    text: text.to_string(),
                    marks: marks.clone(),
                },
                Event::HardBreak => Run::Break,
                _ => Run::Html {
                    text: self.text[range.clone()].to_owned(),
                },
            };
            let claim = match run {
                Run::Marker { claim, .. } => claim,
                _ => None,
            };
            words.push(run, self.parsed.line(range.start), claim);
        }
        words
    }
}

#[derive(Default)]
struct Words {
    prose: String,
    /// Where code stands in the prose.
    code: Vec<Range<usize>>,
    pieces: Vec<Piece>,
}

struct Piece {
    /// Where it starts in the prose.
    at: usize,
    line: usize,
    run: Run,
    claim: Option<usize>,
}

impl Words {
    fn push(&mut self, run: Run, line: usize, claim: Option<usize>) {
        let at = self.prose.len();
        match &run {
            Run::Words { text, .. } => self.prose.push_str(text),
            Run::Code { text, .. } => {
                self.prose.push_str(text);
                self.code.push(at..self.prose.len());
            }
            Run::Break => self.prose.push(' '),
            Run::Marker { .. } | Run::Html { .. } => {}
        }
        self.pieces.push(Piece {
            at,
            line,
            run,
            claim,
        });
    }

    /// Takes back the `[` of a marker that the parser gave as text.
    fn pop_bracket(&mut self) {
        self.prose.pop();
        if let Some(Piece {
            run: Run::Words { text, .. },
            ..
        }) = self.pieces.last_mut()
        {
            text.pop();
        }
    }
}

/// Joins words that stand side by side and have the same marks.
fn join(runs: Vec<Run>) -> Vec<Run> {
    let mut joined: Vec<Run> = Vec::new();
    for run in runs {
        if let (
            Some(Run::Words { text, marks }),
            Run::Words {
                text: more,
                marks: same,
            },
        ) = (joined.last_mut(), &run)
            && marks == same
        {
            text.push_str(more);
            continue;
        }
        joined.push(run);
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads a file, and holds the tree to what is true of every one.
    fn document(file: &str, text: &str) -> Document {
        let document = parse(file, anchor::format(file).unwrap(), text);
        let mut end = 0;
        for block in &document.blocks {
            assert!(
                block.start == end && block.end > block.start,
                "{text:?}: {block:?}"
            );
            assert!(
                text[..block.start].is_empty() || text[..block.start].ends_with('\n'),
                "{text:?}: {block:?}"
            );
            end = block.end;
        }
        assert_eq!(
            end,
            if document.blocks.is_empty() {
                0
            } else {
                text.len()
            },
            "{text:?}"
        );
        let mut placed: Vec<usize> = document
            .blocks
            .iter()
            .flat_map(|block| block.claims.clone())
            .collect();
        placed.sort_unstable();
        assert!(
            placed.into_iter().eq(0..document.claims.len()),
            "{text:?}: {document:?}"
        );
        document
    }

    fn markdown(text: &str) -> Vec<Content> {
        document("a.md", text)
            .blocks
            .into_iter()
            .map(|block| block.content)
            .collect()
    }

    fn words(text: &str) -> Run {
        marked(text, &[])
    }

    fn marked(text: &str, marks: &[Mark]) -> Run {
        Run::Words {
            text: text.to_owned(),
            marks: marks.to_vec(),
        }
    }

    fn marker(label: &str, is_defined: bool, claim: Option<usize>) -> Run {
        Run::Marker {
            label: label.to_owned(),
            is_defined,
            claim,
        }
    }

    fn sentence(line: usize, claims: &[usize], runs: &[Run]) -> Sentence {
        Sentence {
            line,
            claims: claims.to_vec(),
            runs: runs.to_vec(),
        }
    }

    fn as_is(what: AsIs, text: &str) -> Content {
        Content::AsIs {
            what,
            text: text.to_owned(),
        }
    }

    fn anchor(line: usize, node: &str, span: &str) -> Anchor {
        Anchor {
            line,
            node: node.to_owned(),
            tag: None,
            span: span.to_owned(),
        }
    }

    #[test]
    fn each_kind_of_block_is_told_apart() {
        let text = "---\ntitle: x\n---\n\n## A *b*\n\nOne.\n\n> Two.\n>\n> Three.\n\n***\n\n<!-- cite: a/b -->\n\n> Words.\n\n<p>\nx\n</p>\n\n- item\n\n| a |\n| - |\n| b |\n\n    code\n\n> - list\n\n> ![x](a.png)\n\n> [!NOTE]\n> Four.\n\n![alt. Text](a.png) x\n\n[a]: b.html\n[c]: d.html\n\nEnd.\n";
        let paragraph = |line, text: &str| vec![sentence(line, &[], &[words(text)])];
        assert_eq!(
            markdown(text),
            [
                as_is(AsIs::Frontmatter, "---\ntitle: x\n---"),
                Content::Heading {
                    level: 2,
                    sentences: vec![sentence(
                        5,
                        &[],
                        &[words("A "), marked("b", &[Mark::Emphasis])]
                    )]
                },
                Content::Paragraph {
                    sentences: paragraph(7, "One.")
                },
                Content::Quote {
                    paragraphs: vec![paragraph(9, "Two."), paragraph(11, "Three.")]
                },
                Content::Rule,
                Content::Anchor(anchor(15, "a/b", "Words.")),
                as_is(AsIs::Html, "<p>\nx\n</p>"),
                as_is(AsIs::List, "- item"),
                as_is(AsIs::Table, "| a |\n| - |\n| b |"),
                as_is(AsIs::Code, "code"),
                as_is(AsIs::Quote, "> - list"),
                as_is(AsIs::Quote, "> ![x](a.png)"),
                as_is(AsIs::Quote, "> [!NOTE]\n> Four."),
                as_is(AsIs::Image, "![alt. Text](a.png) x"),
                as_is(AsIs::Other, "[a]: b.html\n[c]: d.html"),
                Content::Paragraph {
                    sentences: paragraph(43, "End.")
                },
            ]
        );
    }

    #[test]
    fn a_block_takes_its_indent_and_the_blank_lines_below_it() {
        let text = "\u{feff}\n\n  # One\r\n\r\n \n    code\n\nTwo.\n\n\n";
        let document = document("a.md", text);
        let places: Vec<_> = document
            .blocks
            .iter()
            .map(|b| (&text[b.start..b.end], b.line))
            .collect();
        assert_eq!(
            places,
            [
                ("\u{feff}\n\n  # One\r\n\r\n \n", 3),
                ("    code\n\n", 6),
                ("Two.\n\n\n", 8)
            ]
        );
        assert!(matches!(
            document.blocks[0].content,
            Content::Heading { level: 1, .. }
        ));
        for (text, count) in [("", 0), ("\n \n", 0), ("[a]: b\n", 1), ("x", 1)] {
            let blocks = parse("a.md", Format::Markdown, text).blocks;
            assert_eq!(blocks.len(), count, "{text:?}");
            assert!(
                blocks.last().is_none_or(|block| block.end == text.len()),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_byte_order_mark_is_in_no_block_of_text() {
        assert_eq!(markdown("\u{feff}[a]: b\n"), [as_is(AsIs::Other, "[a]: b")]);
    }

    #[test]
    fn a_sentence_holds_its_runs_and_the_claims_of_its_markers() {
        let text = "It **fell. It\nrose**[^a] then[^B][^a]. Run `ab. B` at &amp; \\*so\\*  \nhere.[^x] [Go. On](u \"t\") <b>~~x~~</b>\n\n[^a]: cite: x/y\n    > W.\n\n[^b]: cite: x/y\n    > V.\n";
        let strong = [Mark::Strong];
        let link = [Mark::Link {
            href: "u".to_owned(),
            title: "t".to_owned(),
        }];
        let html = |text: &str| Run::Html {
            text: text.to_owned(),
        };
        let document = document("a.md", text);
        let Content::Paragraph { sentences } = &document.blocks[0].content else {
            panic!("{document:?}");
        };
        let expected = [
            sentence(1, &[], &[words("It "), marked("fell. ", &strong)]),
            sentence(
                1,
                &[0, 1],
                &[
                    marked("It rose", &strong),
                    marker("a", true, Some(0)),
                    words(" then"),
                    marker("B", true, Some(1)),
                    marker("a", true, None),
                    words(". "),
                ],
            ),
            sentence(
                2,
                &[2],
                &[
                    words("Run "),
                    Run::Code {
                        text: "ab. B".to_owned(),
                        marks: Vec::new(),
                    },
                    words(" at & *so*"),
                    Run::Break,
                    words("here."),
                    marker("x", false, Some(2)),
                    words(" "),
                ],
            ),
            sentence(3, &[], &[marked("Go. ", &link)]),
            sentence(
                3,
                &[],
                &[
                    marked("On", &link),
                    words(" "),
                    html("<b>"),
                    marked("x", &[Mark::Strikethrough]),
                    html("</b>"),
                ],
            ),
        ];
        assert_eq!(*sentences, expected);
        let texts: Vec<_> = document
            .claims
            .iter()
            .map(|claim| claim.text.as_str())
            .collect();
        assert_eq!(
            texts,
            ["It rose", "It rose then", "Run ab. B at & *so* here."]
        );
    }

    #[test]
    fn a_marker_between_two_sentences_belongs_to_the_first() {
        for text in [
            "One. [^a]Two.\n\n[^a]: cite: x/y\n    > W.\n",
            "One.[^a] Two.\n\n[^a]: cite: x/y\n    > W.\n",
        ] {
            let document = document("a.md", text);
            let Content::Paragraph { sentences } = &document.blocks[0].content else {
                panic!("{document:?}");
            };
            let claims: Vec<_> = sentences
                .iter()
                .map(|sentence| sentence.claims.clone())
                .collect();
            assert_eq!(claims, [vec![0], vec![]], "{text}");
            assert_eq!(document.claims[0].text, "One.");
        }
    }

    #[test]
    fn a_footnote_keeps_its_anchors_its_answers_and_its_other_words_in_order() {
        let text = "So.[^a]\n\n[^a]: cite: x/y\n    > W.\n\n    refusal:\n    > R.\n\n    answer: A *b*.\n\n    See also.\n\n    - item\n\n    <!-- cite: z/w -->\n    > V.\n\n    cite: bad\n";
        let answer = Answer {
            line: 6,
            node: "x/y".to_owned(),
            refusal: "R.".to_owned(),
            answer: "A *b*.".to_owned(),
        };
        let note = |line, text| Note::Paragraph {
            sentences: vec![sentence(line, &[], &[words(text)])],
        };
        assert_eq!(
            markdown(text)[1],
            Content::Footnote {
                label: "a".to_owned(),
                notes: vec![
                    Note::Anchor(anchor(3, "x/y", "W.")),
                    Note::Answer(answer),
                    note(11, "See also."),
                    Note::AsIs {
                        text: "- item".to_owned()
                    },
                    Note::Anchor(anchor(15, "z/w", "V.")),
                    note(18, "cite: bad"),
                ]
            }
        );
    }

    #[test]
    fn a_claim_that_no_sentence_holds_is_still_in_its_block() {
        let text = "---\nclaim: x\ncites: []\n---\n\n- <!-- cite: a/b -->\n  > W.\n\n| a[^a] | b.[^a] |\n| - | - |\n\n<!-- cite: a/b -->\n\n[^a]: cite: x/y\n    > W.\n\n[^b]: cite: x/y\n    > W.\n";
        let document = document("a.md", text);
        let claims: Vec<_> = document
            .blocks
            .iter()
            .map(|block| block.claims.clone())
            .collect();
        assert_eq!(
            claims,
            [vec![0], vec![1], vec![2, 3], vec![4], vec![], vec![5]]
        );
        // Each cell of a table is read by itself.
        assert_eq!(
            (
                document.claims[2].text.as_str(),
                document.claims[3].text.as_str()
            ),
            ("a", "b.")
        );
    }

    #[test]
    fn a_yaml_document_is_shown_as_it_is_with_its_claims() {
        let text = "id: x\nclaim: So.\ncites: []\n";
        let document = document("a.yml", text);
        assert_eq!(document.blocks[0].content, as_is(AsIs::Yaml, text));
        assert_eq!(document.claims[0].text, "So.");
    }

    #[test]
    fn a_tree_is_json_that_the_page_can_read() {
        let tree = serde_json::to_value(parse(
            "a.md",
            Format::Markdown,
            "So.\n\n<!-- cite: a/b -->\n> W.\n",
        ))
        .unwrap();
        let claim = serde_json::json!({
            "line": 3, "text": "W.", "label": null, "reach": "internal", "broken": false, "answers": [],
            "anchors": [{"line": 3, "node": "a/b", "tag": null, "span": "W."}]});
        let expected = serde_json::json!({"file": "a.md", "version": "b72accbc0ac8ef4e", "locked": null,
            "claims": [claim], "blocks": [
            {"start": 0, "end": 5, "line": 1, "claims": [], "content": {"kind": "paragraph", "sentences": [
                {"line": 1, "claims": [], "runs": [{"kind": "words", "text": "So.", "marks": []}]}]}},
            {"start": 5, "end": 29, "line": 3, "claims": [0],
             "content": {"kind": "anchor", "line": 3, "node": "a/b", "tag": null, "span": "W."}}]});
        assert_eq!(tree, expected);
    }

    #[test]
    fn only_a_file_of_a_work_opens() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("memo")).unwrap();
        fs::write(
            root.path().join("tsom.toml"),
            "[work.memo]\nfiles = [\"memo/*.md\", \"memo/c*\"]\n",
        )
        .unwrap();
        for file in ["memo/a.md", "memo/b.txt", "memo/c.txt", "secret.md"] {
            fs::write(root.path().join(file), "So.\n").unwrap();
        }
        assert_eq!(
            read_document(root.path(), "memo/a.md")
                .unwrap()
                .blocks
                .len(),
            1
        );
        for file in [
            "secret.md",
            "memo/b.txt",
            "memo/../secret.md",
            "memo/none.md",
            "/etc/hosts",
        ] {
            let error = read_document(root.path(), file).unwrap_err().to_string();
            assert!(error.contains("no work in tsom.toml names"), "{error}");
        }
        let error = read_document(root.path(), "memo/c.txt")
            .unwrap_err()
            .to_string();
        assert!(error.contains("neither Markdown nor YAML"), "{error}");
    }
}
