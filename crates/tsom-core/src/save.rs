//! Writes the blocks that the writer changed into their file (RFC-0001, "Step 2 in pieces").
//!
//! The rest of the file keeps its bytes. Before anything is written, the new text is read again, and it must be the
//! document on the page.

use std::fs::{self, File};
use std::io::Write as _;
use std::ops::Range;
use std::path::Path;

use pulldown_cmark::{Event, Tag};
use serde::Deserialize;

use crate::Error;
use crate::anchor::{self, Anchor, Format, Parsed};
use crate::build;
use crate::document::{self, AsIs, Block, Content, Document, Note, Run};
use crate::inline::{self, Atom, Care, Home, Passage, What, Writer};

/// Some blocks of a document, side by side, and what stands there now.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Change {
    /// The first block that changed, by its place in [`Document::blocks`].
    pub from: usize,
    /// The block after the last one that changed. With `from` the same, the new blocks go in before it.
    pub to: usize,
    pub blocks: Vec<Draft>,
}

/// A block as the page has it. One with no words is left out of the file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Draft {
    Heading {
        level: u8,
        runs: Vec<Run>,
    },
    Paragraph {
        runs: Vec<Run>,
    },
    Quote {
        paragraphs: Vec<Vec<Run>>,
    },
    Rule,
    /// An anchor in the flow.
    Anchor(Anchor),
    /// A footnote with all its notes. One that the file has already keeps its bytes.
    Footnote {
        label: String,
        notes: Vec<Note>,
    },
    /// A block of the file as it was, by its place in [`Document::blocks`]. The page sends what it cannot edit so.
    Kept {
        block: usize,
    },
}

/// Puts `changes` into a file that a work in `tsom.toml` names, and gives the document that the file is now.
///
/// `version` is the [`Document::version`] that the changes were made to.
///
/// # Errors
///
/// Returns an error when no work names the file, when the file is no longer that version, when it is not the
/// manuscript's own, and when the new text would not read back as the page has it. Nothing is written then.
pub fn save(root: &Path, file: &str, version: &str, changes: &[Change]) -> Result<Document, Error> {
    let (text, format) = document::open(root, file)?;
    let path = root.join(file);
    let refuse = |line: usize, reason: String| Error::Save {
        place: format!("{file}:{line}"),
        reason,
    };
    if let Some(reason) = document::locked(root, file, format)? {
        return Err(refuse(1, reason.to_owned()));
    }
    if document::version(&text) != version {
        return Err(Error::Changed(file.to_owned()));
    }
    let new = rewrite(&text, changes).map_err(|(line, reason)| refuse(line, reason))?;
    if new != text {
        replace(root, &path, &new)?;
    }
    Ok(document::parse(file, format, &new))
}

/// Puts the new text where the old one is, in one step. A computer that stops halfway leaves the old text.
fn replace(root: &Path, path: &Path, text: &str) -> Result<(), Error> {
    // A link inside the manuscript stays a link.
    let path = path
        .canonicalize()
        .map_err(|source| Error::read(path, source))?;
    let failed = |source| Error::write(&path, source);
    let permissions = fs::metadata(&path).map_err(failed)?.permissions();
    if permissions.readonly() {
        return Err(failed(std::io::ErrorKind::PermissionDenied.into()));
    }
    // In the build folder, because a work's pattern could name a file beside the manuscript.
    let folder = build::folder(root)?;
    let draft = folder.join(format!("save-{}", document::version(text)));
    let written = File::create(&draft)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.set_permissions(permissions)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&draft, &path));
    written.map_err(|source| {
        // What matters is why the write failed. A draft that stays is in a folder that git ignores.
        fs::remove_file(&draft).ok();
        failed(source)
    })
}

const CANNOT_HOLD: &str = "Markdown cannot hold this block as it stands on the page";

/// The line that a refusal is about, and the reason.
type Refusal = (usize, String);

/// What a reader sees of a block. Where it stands, and how it is written, are left out.
#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Heading(u8, Vec<Atom>),
    Paragraph(Vec<Atom>),
    Quote(Vec<Vec<Atom>>),
    Rule,
    Anchor(String, Option<String>, String),
    Answer(String, String, String),
    Footnote(String, Vec<Self>),
    AsIs(Option<AsIs>, String),
}

impl Seen {
    fn of(content: &Content) -> Self {
        let atoms = |sentences: &[document::Sentence]| {
            inline::atoms(sentences.iter().flat_map(|sentence| &sentence.runs))
        };
        match content {
            Content::Heading { level, sentences } => Self::Heading(*level, atoms(sentences)),
            Content::Paragraph { sentences } => Self::Paragraph(atoms(sentences)),
            Content::Quote { paragraphs } => {
                Self::Quote(paragraphs.iter().map(|words| atoms(words)).collect())
            }
            Content::Rule => Self::Rule,
            Content::Anchor(found) => Self::anchor(found),
            Content::Footnote { label, notes } => {
                Self::Footnote(label.clone(), notes.iter().map(Self::note).collect())
            }
            Content::AsIs { what, text } => Self::AsIs(Some(*what), text.clone()),
        }
    }

    fn anchor(anchor: &Anchor) -> Self {
        let span = quoted(&anchor.span);
        Self::Anchor(anchor.node.clone(), anchor.tag.clone(), span)
    }

    fn note(note: &Note) -> Self {
        match note {
            Note::Anchor(found) => Self::anchor(found),
            Note::Answer(found) => Self::Answer(
                found.node.clone(),
                quoted(&found.refusal),
                anchor::flatten(&found.answer),
            ),
            Note::Paragraph { sentences } => {
                let runs = sentences.iter().flat_map(|sentence| &sentence.runs);
                Self::Paragraph(inline::atoms(runs))
            }
            Note::AsIs { text } => Self::AsIs(None, text.clone()),
        }
    }

    fn paragraphs(&self) -> &[Vec<Atom>] {
        match self {
            Self::Heading(_, atoms) | Self::Paragraph(atoms) => std::slice::from_ref(atoms),
            Self::Quote(paragraphs) => paragraphs,
            _ => &[],
        }
    }
}

/// The lines of a quotation as they read back. The words are never changed.
fn quoted(words: &str) -> String {
    let lines: Vec<&str> = words.trim().lines().map(str::trim).collect();
    lines.join("\n")
}

/// A block of the new file.
struct Piece {
    seen: Seen,
    source: Source,
}

enum Source {
    /// A block of the file, with its own bytes.
    Kept(usize),
    /// A block to write: the change that it is in, and where each of its paragraphs was.
    Written {
        change: usize,
        homes: Vec<Vec<Home>>,
        /// The passage that gives each paragraph what stands around its words.
        shells: Vec<Option<usize>>,
        care: Care,
    },
    /// An anchor or a footnote, which has one form. `from` is the block that it was.
    Cited { text: String, from: Option<usize> },
}

/// A piece as text, and what it needs around it.
struct Body {
    text: String,
    /// The blocks of the file that its start and its end were in.
    starts_in: Option<usize>,
    ends_in: Option<usize>,
    /// Whether it is what it was there.
    is_same_kind: bool,
    /// Whether it needs no blank line on either side.
    stands_alone: bool,
}

/// The passages of a change's blocks, and the block of each.
struct Old {
    passages: Vec<Passage>,
    blocks: Vec<usize>,
}

/// The new text of a file.
fn rewrite(text: &str, changes: &[Change]) -> Result<String, Refusal> {
    let parsed = anchor::parse(text);
    let old = document::parse("", Format::Markdown, text).blocks;
    let file = Page {
        text,
        blocks: &old,
        parsed: &parsed,
        line_end: if text.find('\n').is_some_and(|at| text[..at].ends_with('\r')) {
            "\r\n"
        } else {
            "\n"
        },
    };
    let (olds, mut pieces) = file.pieces(changes)?;
    loop {
        let new = file.compose(&olds, &pieces);
        let blocks = document::parse("", Format::Markdown, &new).blocks;
        let seen: Vec<Seen> = blocks
            .iter()
            .map(|block| Seen::of(&block.content))
            .collect();
        let good = pieces
            .iter()
            .zip(&seen)
            .take_while(|(piece, seen)| piece.seen == **seen)
            .count();
        if good == pieces.len().max(seen.len()) {
            return Ok(new);
        }
        // The first block that differs is the one to write with more care, or the one that swallowed it.
        let at = good.min(pieces.len().saturating_sub(1));
        let reason = match pieces.get_mut(at).map(|piece| &mut piece.source) {
            Some(Source::Written { care, .. }) => match care.more() {
                Some(more) => {
                    *care = more;
                    continue;
                }
                None => CANNOT_HOLD,
            },
            Some(Source::Cited { .. }) => CANNOT_HOLD,
            _ => "this block did not change, and it would no longer read as it does",
        };
        return Err((file.line_near(&pieces, at), reason.to_owned()));
    }
}

/// The file as it was.
struct Page<'a> {
    text: &'a str,
    blocks: &'a [Block],
    parsed: &'a Parsed<'a>,
    line_end: &'static str,
}

impl Page<'_> {
    /// Every block of the new file, in order.
    fn pieces(&self, changes: &[Change]) -> Result<(Vec<Old>, Vec<Piece>), Refusal> {
        let mut pieces = Vec::new();
        let mut olds = Vec::new();
        let mut at = 0;
        let keep = |block: usize| Piece {
            seen: Seen::of(&self.blocks[block].content),
            source: Source::Kept(block),
        };
        for (number, change) in changes.iter().enumerate() {
            if change.from < at || change.to < change.from || change.to > self.blocks.len() {
                let reason = format!(
                    "the change to the blocks {} to {} is out of order, or names no block",
                    change.from, change.to
                );
                return Err((self.line(at), reason));
            }
            pieces.extend((at..change.from).map(keep));
            at = change.to;
            let old = self.old(change.from..change.to);
            let first = pieces.len();
            let mut unchanged = change.from..change.to;
            for draft in &change.blocks {
                let seen = match draft {
                    Draft::Kept { block } if *block < self.blocks.len() => {
                        pieces.push(keep(*block));
                        continue;
                    }
                    Draft::Kept { block } => {
                        return Err((self.line(at), format!("there is no block {block}")));
                    }
                    Draft::Heading { level, .. } if !(1..=6).contains(level) => {
                        let reason = format!("a heading has a level from 1 to 6, and not {level}");
                        return Err((self.line(change.from), reason));
                    }
                    Draft::Heading { level, runs } => Seen::Heading(*level, inline::atoms(runs)),
                    Draft::Paragraph { runs } => Seen::Paragraph(inline::atoms(runs)),
                    Draft::Quote { paragraphs } => {
                        let paragraphs = paragraphs.iter().map(inline::atoms);
                        Seen::Quote(paragraphs.filter(|atoms| !atoms.is_empty()).collect())
                    }
                    Draft::Rule => Seen::Rule,
                    Draft::Anchor(anchor) => Seen::anchor(anchor),
                    Draft::Footnote { label, notes } => {
                        Seen::Footnote(label.clone(), notes.iter().map(Seen::note).collect())
                    }
                };
                // A block that the page sends back as it was keeps every byte.
                let mut rest = unchanged.clone();
                if let Some(block) =
                    rest.find(|block| Seen::of(&self.blocks[*block].content) == seen)
                {
                    unchanged = rest;
                    pieces.push(keep(block));
                    continue;
                }
                if let Seen::Anchor(..) | Seen::Footnote(..) = seen {
                    let refuse = |reason: String| (self.line(change.from), reason);
                    let (text, from) = self.cited(&seen).map_err(refuse)?;
                    let from = from.filter(|block| (change.from..change.to).contains(block));
                    let source = Source::Cited { text, from };
                    pieces.push(Piece { seen, source });
                    continue;
                }
                if seen != Seen::Rule && seen.paragraphs().iter().all(Vec::is_empty) {
                    continue;
                }
                pieces.push(Piece {
                    seen,
                    source: Source::Written {
                        change: number,
                        homes: Vec::new(),
                        shells: Vec::new(),
                        care: Care::default(),
                    },
                });
            }
            self.find_homes(&old, &mut pieces[first..]);
            olds.push(old);
        }
        pieces.extend((at..self.blocks.len()).map(keep));
        Ok((olds, pieces))
    }

    /// Writes an anchor in the flow or a footnote, and names the block of the file that holds the notes it had.
    fn cited(&self, seen: &Seen) -> Result<(String, Option<usize>), String> {
        let Seen::Footnote(label, notes) = seen else {
            return Ok((self.note(seen, "")?, None));
        };
        let from = self.blocks.iter().position(
            |block| matches!(&block.content, Content::Footnote { label: old, .. } if old == label),
        );
        let (mut old, mut bytes) = (Vec::new(), Vec::new());
        if let Some(block) = from {
            if let Seen::Footnote(_, notes) = Seen::of(&self.blocks[block].content) {
                old = notes;
            }
            bytes = document::note_bytes(self.text, self.parsed, &self.blocks[block]);
        }
        // What stands before an old note: the label, or the space after the note above it.
        let before = |at: usize| {
            let start = match at.checked_sub(1) {
                Some(above) => bytes[above].end,
                None => self.words(from.unwrap_or_default()).start,
            };
            &self.text[start..bytes[at].start]
        };
        let indent = " ".repeat(4);
        let mut text = String::new();
        // The first old note that is not passed yet.
        let mut next = 0;
        for (at, note) in notes.iter().enumerate() {
            let found = (next..old.len()).find(|place| old[*place] == *note);
            // A new note stands in the place of an old one that is gone.
            let gone = (next < old.len() && !notes[at..].contains(&old[next])).then_some(next);
            match found.or(gone) {
                Some(place) => {
                    text.push_str(before(place));
                    next = place + 1;
                }
                None if at == 0 => text = format!("[^{label}]: "),
                None => {
                    for part in [self.line_end, self.line_end, &indent] {
                        text.push_str(part);
                    }
                }
            }
            match found {
                Some(place) => text.push_str(&self.text[bytes[place].clone()]),
                None => text.push_str(&self.note(note, &indent)?),
            }
        }
        if let (Some(block), Some(last)) = (from, bytes.last()) {
            text.push_str(&self.text[last.end..self.words(block).end.max(last.end)]);
        }
        Ok((text, from))
    }

    /// Writes one anchor or answer. Its first line stands after what is there already.
    fn note(&self, note: &Seen, indent: &str) -> Result<String, String> {
        let end = self.line_end;
        let quote = |words: &str| -> String {
            let lines = words.lines().map(|line| {
                let space = if line.is_empty() { "" } else { " " };
                format!("{end}{indent}>{space}{line}")
            });
            lines.collect()
        };
        match note {
            Seen::Anchor(node, tag, span) => {
                let tag = tag
                    .as_ref()
                    .map_or(String::new(), |tag| format!(" [{tag}]"));
                let words = quote(span);
                Ok(if indent.is_empty() {
                    format!("<!-- cite: {node}{tag} -->{words}")
                } else {
                    format!("cite: {node}{tag}{words}")
                })
            }
            Seen::Answer(_, _, answer) if answer.is_empty() => {
                Err("an answer needs words of the writer's own".to_owned())
            }
            Seen::Answer(_, _, answer) if !anchor::is_answer(answer) => {
                Err("an answer cannot hold a reference to a source, such as `[@key]`".to_owned())
            }
            Seen::Answer(_, refusal, answer) => {
                let words = quote(refusal);
                Ok(format!("refusal:{words}{end}{end}{indent}answer: {answer}"))
            }
            _ => Err("this part of a footnote is no longer in the file".to_owned()),
        }
    }

    /// The passages of some blocks.
    fn old(&self, range: Range<usize>) -> Old {
        let mut old = Old {
            passages: Vec::new(),
            blocks: Vec::new(),
        };
        for number in range {
            let block = &self.blocks[number];
            let first = self
                .parsed
                .events
                .partition_point(|(_, range)| range.start < block.start);
            let mut add = |at: usize, is_quoted: bool| {
                let events = at + 1..self.parsed.end_of(at) - 1;
                let start = self.parsed.events[at].1.start;
                let passage = Passage::read(self.text, self.parsed, events, start, is_quoted);
                old.passages.push(passage);
                old.blocks.push(number);
            };
            match &block.content {
                Content::Heading { .. } | Content::Paragraph { .. } => add(first, false),
                Content::Quote { .. } => {
                    let end = self.parsed.end_of(first);
                    (first..end)
                        .filter(|at| {
                            matches!(self.parsed.events[*at].0, Event::Start(Tag::Paragraph))
                        })
                        .for_each(|at| add(at, true));
                }
                _ => {}
            }
        }
        old
    }

    /// Finds where the words of each new block were, and the passage that each paragraph takes its place from.
    fn find_homes(&self, old: &Old, pieces: &mut [Piece]) {
        let paragraphs: Vec<Vec<Atom>> = pieces
            .iter()
            .filter(|piece| matches!(piece.source, Source::Written { .. }))
            .flat_map(|piece| piece.seen.paragraphs().to_vec())
            .collect();
        let found = inline::align(&old.passages, &paragraphs);
        let mut all: Vec<Option<usize>> = paragraphs
            .iter()
            .zip(&found)
            .map(|(atoms, homes)| most_words(atoms, homes, old.passages.len()))
            .collect();
        // A block with no old word in it may still be an old block, such as a heading of one word.
        for at in 0..all.len() {
            if all[at].is_none() {
                let from = all[..at]
                    .iter()
                    .rev()
                    .flatten()
                    .next()
                    .map_or(0, |at| at + 1);
                let to = all[at..].iter().flatten().next();
                let to = to.copied().unwrap_or(old.passages.len());
                all[at] = (from < to).then_some(from);
            }
        }
        let mut found = found.into_iter().zip(all);
        for piece in pieces {
            let count = piece.seen.paragraphs().len();
            if let Source::Written { homes, shells, .. } = &mut piece.source {
                (*homes, *shells) = found.by_ref().take(count).unzip();
            }
        }
    }

    fn compose(&self, olds: &[Old], pieces: &[Piece]) -> String {
        let bodies: Vec<Body> = pieces.iter().map(|piece| self.body(olds, piece)).collect();
        let mut new = self.text[..self.head()].to_owned();
        for (at, body) in bodies.iter().enumerate() {
            new.push_str(&body.text);
            let Some(next) = bodies.get(at + 1) else {
                // The end of the file stays as it was.
                new.push_str(match self.blocks.len().checked_sub(1) {
                    Some(last) => self.blank(last),
                    None => self.line_end,
                });
                break;
            };
            // A new block takes the blank lines that stood before the next one.
            let above = next.starts_in.and_then(|block| block.checked_sub(1));
            let blank = body.ends_in.or(above).map_or("", |block| self.blank(block));
            let were_together = body.ends_in.is_some()
                && body.ends_in.map(|block| block + 1) == next.starts_in
                && (body.is_same_kind && next.is_same_kind
                    || body.stands_alone
                    || next.stands_alone);
            let were_one = body.ends_in.is_some() && body.ends_in == next.starts_in;
            if were_together || (!were_one && blank.matches('\n').count() > 1) {
                new.push_str(blank);
            } else {
                new.push_str(self.line_end);
                new.push_str(self.line_end);
            }
        }
        new
    }

    fn body(&self, olds: &[Old], piece: &Piece) -> Body {
        let (change, homes, shells, care) = match &piece.source {
            Source::Cited { text, from } => {
                return Body {
                    text: text.clone(),
                    starts_in: *from,
                    ends_in: *from,
                    is_same_kind: true,
                    stands_alone: false,
                };
            }
            Source::Kept(block) => {
                return Body {
                    text: self.text[self.words(*block)].to_owned(),
                    starts_in: Some(*block),
                    ends_in: Some(*block),
                    is_same_kind: true,
                    stands_alone: false,
                };
            }
            Source::Written {
                change,
                homes,
                shells,
                care,
            } => (*change, homes, shells, *care),
        };
        let old = &olds[change];
        // Two blocks that were joined start as the first did, and end as the second did.
        let from = homes
            .first()
            .and_then(|homes| homes.iter().flatten().next());
        let to = homes
            .last()
            .and_then(|homes| homes.iter().rev().flatten().next());
        let block_of = |home: Option<&(usize, usize)>, shell: Option<&Option<usize>>| {
            let passage = home.map(|(passage, _)| *passage).or(*shell?)?;
            Some(old.blocks[passage])
        };
        let (starts_in, ends_in) = (block_of(from, shells.first()), block_of(to, shells.last()));
        let is_kind = |block: usize| match (&piece.seen, &self.blocks[block].content) {
            (Seen::Heading(new, _), Content::Heading { level, .. }) => new == level,
            (Seen::Paragraph(_), Content::Paragraph { .. })
            | (Seen::Quote(_), Content::Quote { .. }) => true,
            _ => false,
        };
        let first = shells.first().copied().flatten();
        let first = first.filter(|passage| is_kind(old.blocks[*passage]));
        let last = shells.last().copied().flatten();
        let last = last.filter(|passage| is_kind(old.blocks[*passage]));
        let before = first.map(|passage| {
            let start = self.words(old.blocks[passage]).start;
            &self.text[start..old.passages[passage].range.start]
        });
        let after = last.map_or("", |passage| {
            let end = self.words(old.blocks[passage]).end;
            &self.text[old.passages[passage].range.end..end]
        });
        let is_last = |passage: usize| old.blocks.get(passage + 1) != Some(&old.blocks[passage]);
        let is_first =
            |passage: usize| passage == 0 || old.blocks[passage - 1] != old.blocks[passage];
        let is_quoted = matches!(piece.seen, Seen::Quote(_));
        let is_heading = matches!(piece.seen, Seen::Heading(..));
        let is_one_line = is_heading && !after.contains('\n');
        let writer = Writer {
            text: self.text,
            passages: &old.passages,
            line_end: self.line_end,
            is_quoted,
            is_one_line,
            care,
        };
        let mut text = match (&piece.seen, before) {
            (Seen::Rule, _) => "---".to_owned(),
            (Seen::Quote(_), Some(before)) if first.is_some_and(is_first) => before.to_owned(),
            (Seen::Quote(_), _) => "> ".to_owned(),
            (_, Some(before)) => before.to_owned(),
            (Seen::Heading(level, _), None) => format!("{} ", "#".repeat(usize::from(*level))),
            _ => String::new(),
        };
        for (at, atoms) in piece.seen.paragraphs().iter().enumerate() {
            if let Some(before) = at.checked_sub(1) {
                match (shells[before], shells[at]) {
                    (Some(above), Some(here))
                        if above + 1 == here
                            && old.passages[here].is_quoted
                            && old.blocks[above] == old.blocks[here] =>
                    {
                        let between = old.passages[above].range.end..old.passages[here].range.start;
                        text.push_str(&self.text[between]);
                    }
                    _ => {
                        for part in [self.line_end, ">", self.line_end, "> "] {
                            text.push_str(part);
                        }
                    }
                }
            }
            text.push_str(&writer.write(atoms, &homes[at]));
        }
        if !is_quoted || last.is_some_and(is_last) {
            text.push_str(after);
        }
        Body {
            text,
            starts_in,
            ends_in,
            is_same_kind: starts_in.is_some_and(is_kind) && ends_in.is_some_and(is_kind),
            stands_alone: is_one_line,
        }
    }

    /// The bytes of a block without the blank lines around it.
    fn words(&self, number: usize) -> Range<usize> {
        let block = &self.blocks[number];
        let start = if number == 0 {
            self.head()
        } else {
            block.start
        };
        let text = &self.text[start..block.end];
        start..start + text.trim_end_matches([' ', '\t', '\n', '\r']).len()
    }

    fn blank(&self, number: usize) -> &str {
        &self.text[self.words(number).end..self.blocks[number].end]
    }

    /// Where the first block's own line starts. A byte order mark and blank lines may stand before it.
    fn head(&self) -> usize {
        let words = self
            .text
            .trim_start_matches([' ', '\t', '\n', '\r', '\u{feff}']);
        if self.blocks.is_empty() {
            return self.text.len();
        }
        let before = &self.text[..self.text.len() - words.len()];
        let mark = before.len() - before.trim_start_matches('\u{feff}').len();
        before.rfind('\n').map_or(mark, |at| at + 1)
    }

    fn line(&self, number: usize) -> usize {
        let block = self.blocks.get(number).or_else(|| self.blocks.last());
        block.map_or(1, |block| block.line)
    }

    /// The line in the file that is nearest to a piece.
    fn line_near(&self, pieces: &[Piece], at: usize) -> usize {
        let before = pieces
            .iter()
            .take(at + 1)
            .rev()
            .find_map(|piece| match &piece.source {
                Source::Kept(block) => Some(*block),
                Source::Written { .. } | Source::Cited { .. } => None,
            });
        let is_here = matches!(
            pieces.get(at),
            Some(Piece {
                source: Source::Kept(_),
                ..
            })
        );
        self.line(before.map_or(0, |block| block + usize::from(!is_here)))
    }
}

/// The passage that gave a paragraph the most of its words.
fn most_words(atoms: &[Atom], homes: &[Home], passages: usize) -> Option<usize> {
    let mut counts = vec![0_usize; passages];
    for (atom, home) in atoms.iter().zip(homes) {
        if let Some((passage, _)) = home
            && atom.what != What::Space
        {
            counts[*passage] += 1;
        }
    }
    let most = counts.iter().copied().max().filter(|most| *most > 0)?;
    counts.iter().position(|count| *count == most)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Mark, Sentence};

    fn words(text: &str) -> Run {
        marked(text, &[])
    }

    fn marked(text: &str, marks: &[Mark]) -> Run {
        Run::Words {
            text: text.to_owned(),
            marks: marks.to_vec(),
        }
    }

    fn link(href: &str, title: &str) -> Mark {
        Mark::Link {
            href: href.to_owned(),
            title: title.to_owned(),
        }
    }

    fn paragraph(runs: &[Run]) -> Draft {
        Draft::Paragraph {
            runs: runs.to_vec(),
        }
    }

    /// The blocks as the page would send them back with nothing changed.
    fn drafts(text: &str) -> Vec<Draft> {
        let runs = |sentences: Vec<Sentence>| -> Vec<Run> {
            sentences.into_iter().flat_map(|it| it.runs).collect()
        };
        let blocks = document::parse("", Format::Markdown, text).blocks;
        blocks
            .into_iter()
            .enumerate()
            .map(|(block, it)| match it.content {
                Content::Heading { level, sentences } => Draft::Heading {
                    level,
                    runs: runs(sentences),
                },
                Content::Paragraph { sentences } => Draft::Paragraph {
                    runs: runs(sentences),
                },
                Content::Quote { paragraphs } => Draft::Quote {
                    paragraphs: paragraphs.into_iter().map(runs).collect(),
                },
                _ => Draft::Kept { block },
            })
            .collect()
    }

    fn all_runs(draft: &mut Draft) -> Vec<&mut Run> {
        match draft {
            Draft::Heading { runs, .. } | Draft::Paragraph { runs } => runs.iter_mut().collect(),
            Draft::Quote { paragraphs } => paragraphs.iter_mut().flatten().collect(),
            _ => Vec::new(),
        }
    }

    /// Types `new` over `old` in the one block that has it.
    fn typed(text: &str, old: &str, new: &str) -> Result<String, Refusal> {
        let mut drafts = drafts(text);
        let mut found = 0;
        let mut changes = Vec::new();
        for (at, draft) in drafts.iter_mut().enumerate() {
            let before = found;
            for run in all_runs(draft) {
                if let Run::Words { text, .. } = run
                    && text.contains(old)
                {
                    *text = text.replacen(old, new, 1);
                    found += 1;
                }
            }
            if found > before {
                changes.push(change(at, at + 1, std::slice::from_ref(draft)));
            }
        }
        assert_eq!(found, 1, "{old:?} in {text:?}");
        rewrite(text, &changes)
    }

    fn change(from: usize, to: usize, blocks: &[Draft]) -> Change {
        Change {
            from,
            to,
            blocks: blocks.to_vec(),
        }
    }

    fn put(text: &str, from: usize, to: usize, blocks: &[Draft]) -> Result<String, Refusal> {
        rewrite(text, &[change(from, to, blocks)])
    }

    #[track_caller]
    fn refuses(result: Result<String, Refusal>, line: usize, reason: &str) {
        let (at, why) = result.unwrap_err();
        assert!(at == line && why.contains(reason), "{at}: {why}");
    }

    /// Every form that a paragraph can take, with the ways to write it that tsom itself would not choose.
    const FORMS: &str = "\u{feff}\n  # One `x` ##\nTwo __three\nfour__ &amp; *five*  \n six\\\nseven \\* eight.\n\n\nSet\n_ten_\n===\n\n> nine\n> ten\nlazy\n>\n>   more [a **b**](u 't') [r][k] [k]\n>\n\n***\n\n<!-- cite: a/b -->\n\n> Words.\n\n- item\n\nx[^n] y[^u] <b>z</b> <http://q.r> ~~old~~ caf&eacute;s 2 * 3 R&D\n\n[k]: /w 'q'\n\n[^n]: A note.\n";

    #[test]
    fn a_block_that_did_not_change_keeps_every_byte() {
        let crlf = FORMS.replace('\n', "\r\n");
        for text in [FORMS, &crlf, FORMS.trim_end()] {
            let drafts = drafts(text);
            let all = drafts.len();
            assert_eq!(put(text, 0, all, &drafts).unwrap(), *text);
            assert_eq!(rewrite(text, &[]).unwrap(), *text);
            for (at, draft) in drafts.iter().enumerate() {
                let new = put(text, at, at + 1, std::slice::from_ref(draft)).unwrap();
                assert_eq!(new, *text, "{draft:?}");
            }
        }
        for text in ["**a****b** c\n", "x\n\n>\n\ny\n", "x\n\n\n\nx\n"] {
            let drafts = drafts(text);
            assert_eq!(put(text, 0, drafts.len(), &drafts).unwrap(), text);
        }
    }

    #[test]
    fn the_start_of_the_file_stays_when_the_first_block_goes() {
        let text = "\u{feff}\none\n\ntwo\n";
        let swapped = [Draft::Kept { block: 1 }, Draft::Kept { block: 0 }];
        for text in [text, &text.replacen('\n', "", 1)] {
            let start = text.split("one").next().unwrap();
            assert_eq!(
                put(text, 0, 2, &swapped).unwrap(),
                format!("{start}two\n\none\n")
            );
            assert_eq!(put(text, 0, 1, &[]).unwrap(), format!("{start}two\n"));
        }
    }

    #[test]
    fn a_word_that_is_typed_over_changes_only_itself() {
        for form in [FORMS, &FORMS.replace('\n', "\r\n")] {
            for word in [
                "One", "Two", "three", "four", "five", "six", "seven", "eight", "Set", "ten",
                "nine", "lazy", "more", "old", "R&D",
            ] {
                // "ten" stands in two blocks, and each is changed on its own below.
                if word == "ten" {
                    continue;
                }
                let new = typed(form, word, "Kestrel").unwrap();
                assert_eq!(new, form.replacen(word, "Kestrel", 1), "{word}");
            }
        }
        for (text, old, new, want) in [
            ("> nine\n> ten\n", "ten", "zz", "> nine\n> zz\n"),
            ("Set\n_ten_\n===\n", "ten", "zz", "Set\n_zz_\n===\n"),
            ("# A\nText.\n", "A", "B", "# B\nText.\n"),
            ("# A\nText.\n", "Text.", "New.", "# A\nNew.\n"),
            ("a b\nc d\n", "b c", "b new c", "a b\nnew c d\n"),
            ("a b\nc d\n", "b c", "b", "a b\nd\n"),
            ("a\nb\nc\n", "b ", "", "a\nc\n"),
            ("a  b c\n", "c", "d", "a  b d\n"),
            ("a b \\\nc\n", "a", "z", "z b \\\nc\n"),
            ("x [a\nb](u) y\n", "a", "z", "x [z\nb](u) y\n"),
            ("[a b](<u> 't')\n", "a", "z", "[z b](<u> 't')\n"),
            ("[a b][k]\n\n[k]: u\n", "a", "z", "[z b][k]\n\n[k]: u\n"),
            // The label is the text, so a new text needs the address.
            ("[k]\n\n[k]: u\n", "k", "z", "[z](u)\n\n[k]: u\n"),
            ("**a** b\n", "b", "c ", "**a** c\n"),
            // `R&D` is escaped only when the first try did not read back, so here each first try is right.
            ("a \\*b R&D\n", "a ", "a new ", "a new \\*b R&D\n"),
            ("[k] R&D\n\n[k]: u\n", "k", "z", "[z](u) R&D\n\n[k]: u\n"),
            ("[k m]\n\n[k m]: u\n", "k", "z", "[z m](u)\n\n[k m]: u\n"),
            (
                "**a[^n]** b\n\n[^n]: A.\n",
                "b",
                "c",
                "**a[^n]** c\n\n[^n]: A.\n",
            ),
            ("R&amp;D[^u] x\n", "x", "y", "R&amp;D[^u] y\n"),
            ("a\n2) b c\n", "c", "d", "a\n2) b d\n"),
            ("# A `b` \t\nx\n", "A", "B", "# B `b` \t\nx\n"),
        ] {
            assert_eq!(typed(text, old, new).unwrap(), want, "{text:?} {old:?}");
        }
    }

    #[test]
    fn typed_words_never_become_markup() {
        for (new, want) in [
            ("a*b*", "a\\*b\\*"),
            ("a * b", "a * b"),
            ("snake_case", "snake_case"),
            ("_x_", "\\_x\\_"),
            ("`x`", "\\`x\\`"),
            ("<b>", "\\<b>"),
            ("1 < 2", "1 < 2"),
            ("&amp;", "\\&amp;"),
            ("R&D", "R&D"),
            ("~~x~~", "\\~\\~x\\~\\~"),
            ("[x](y)", "[x\\](y)"),
            ("[^n]", "\\[^n]"),
            ("C:\\x", "C:\\x"),
            ("\\*", "\\\\\\*"),
            // yidam reads a tag like this one in the prose.
            ("[open]", "[open]"),
            // This one is a link, so the brackets cannot stay.
            ("[k]", "\\[k\\]"),
            ("<!-- cite: a/b -->", "\\<!-- cite: a/b -->"),
        ] {
            let text = "Before this after.\n\n[k]: u\n\n[^n]: A note.\n";
            let want = text.replace("this", want);
            assert_eq!(typed(text, "this", new).unwrap(), want, "{new:?}");
            if new != "[k]" {
                // The colon shows that the first try read back.
                let (new, want) = (format!("{new} a:b"), want.replace(" after", " a:b after"));
                assert_eq!(typed(text, "this", &new).unwrap(), want, "{new:?}");
            }
        }
        for (new, want) in [
            ("- a", "\\- a"),
            ("-5", "-5"),
            ("# a", "\\# a"),
            ("#a", "#a"),
            ("> a", "\\> a"),
            ("1. a", "1\\. a"),
            ("12) a", "12\\) a"),
            ("1.5 a", "1.5 a"),
            ("+ a", "\\+ a"),
            ("* a", "\\* a"),
            ("~~~ a", "\\~\\~\\~ a"),
            ("---", "\\---"),
            ("===", "\\==="),
        ] {
            for before in ["", "First\n"] {
                let text = format!("{before}X\n");
                let want = format!("{before}{want}\n");
                assert_eq!(typed(&text, "X", new).unwrap(), want, "{text:?} {new:?}");
            }
        }
        // At the start of a paragraph this would be the address of a link, which nobody sees.
        assert_eq!(typed("X\n", "X", "[a]: b").unwrap(), "\\[a\\]\\: b\n");
        assert_eq!(typed("a\nX\n", "X", "[a]: b").unwrap(), "a\n[a]: b\n");
        // A word that stayed can come to the start of a line.
        assert_eq!(typed("a\nb - c\n", "b ", "").unwrap(), "a\n\\- c\n");
        assert_eq!(typed("a\nb = c\n", "b = c", "=").unwrap(), "a\n\\=\n");
        assert_eq!(typed("# A B\n", "B", "#").unwrap(), "# A \\#\n");
    }

    #[test]
    fn marks_go_on_and_off() {
        let strong = [Mark::Strong];
        let both = [Mark::Strong, Mark::Emphasis];
        let u = [link("u", "")];
        for (text, runs, want) in [
            (
                "a b\nc d\n",
                vec![words("a "), marked("b c", &strong), words(" d")],
                "a **b\nc** d\n",
            ),
            ("a __b\nc__ d\n", vec![words("a b c d")], "a b\nc d\n"),
            // The bold of a space at the end is nothing to see.
            (
                "a b\n",
                vec![marked("a ", &strong), words("b")],
                "**a** b\n",
            ),
            (
                "a __b c__\n",
                vec![words("a "), marked("new c", &strong)],
                "a __new c__\n",
            ),
            (
                "a b c\n",
                vec![marked("a ", &strong), marked("b", &both), words(" c")],
                "**a *b*** c\n",
            ),
            (
                "a b\n",
                vec![marked("a", &both), marked(" b", &strong)],
                "***a* b**\n",
            ),
            (
                "a __b__ R&D\n",
                vec![marked("a b", &strong), words(" R&D")],
                "__a b__ R&D\n",
            ),
            ("a __b\nc__ R&D\n", vec![words("a b c R&D")], "a b\nc R&D\n"),
            // The word decides which is which, and not the three spaces.
            ("a b c\nd\n", vec![words("d e f g")], "d e f g\n"),
            (
                "a b c\n",
                vec![
                    marked("a ", &[Mark::Emphasis]),
                    marked("b", &both),
                    words(" c"),
                ],
                "*a **b*** c\n",
            ),
            ("a b\n", vec![words("a "), marked("b", &u)], "a [b](u)\n"),
            (
                "a b\n",
                vec![words("a "), marked("b", &[link("x (y)", "a \"t\"")])],
                "a [b](<x (y)> \"a \\\"t\\\"\")\n",
            ),
            (
                "a b\n",
                vec![words("a "), marked("b", &[Mark::Strikethrough])],
                "a ~~b~~\n",
            ),
            (
                "a b\n",
                vec![
                    words("a"),
                    Run::Break,
                    Run::Code {
                        text: "x`y".to_owned(),
                        marks: Vec::new(),
                    },
                ],
                "a\\\n``x`y``\n",
            ),
        ] {
            assert_eq!(put(text, 0, 1, &[paragraph(&runs)]).unwrap(), want);
        }
        // The tree gives a marker no marks, so bold words around one stay whole.
        let text = "**a[^n] b** c\n\n[^n]: A note.\n";
        assert_eq!(typed(text, "c", "d").unwrap(), text.replace(" c", " d"));
        assert_eq!(
            typed(text, "b", "new").unwrap(),
            text.replace(" b*", " new*")
        );
    }

    #[test]
    fn blocks_are_split_joined_moved_and_taken_out() {
        let text = "# A\nOne\ntwo.\n\n\nThree\nfour.\n\n> q\n";
        let one = paragraph(&[words("One two.")]);
        let kept = |block| Draft::Kept { block };
        let quote = |words: &[&str]| Draft::Quote {
            paragraphs: words.iter().map(|text| vec![self::words(text)]).collect(),
        };
        let heading = |level, text: &str| Draft::Heading {
            level,
            runs: vec![words(text)],
        };
        for (from, to, blocks, want) in [
            (
                1,
                2,
                vec![paragraph(&[words("One")]), paragraph(&[words("two.")])],
                "# A\nOne\n\ntwo.\n\n\nThree\nfour.\n\n> q\n",
            ),
            (
                1,
                3,
                vec![paragraph(&[words("One two. Three four.")])],
                "# A\nOne\ntwo. Three\nfour.\n\n> q\n",
            ),
            (
                1,
                3,
                vec![kept(2), kept(1)],
                "# A\n\nThree\nfour.\n\nOne\ntwo.\n\n\n> q\n",
            ),
            (1, 2, vec![], "# A\n\nThree\nfour.\n\n> q\n"),
            (0, 4, vec![], ""),
            // One with no words is not written.
            (
                1,
                2,
                vec![one.clone(), paragraph(&[words(" ")]), quote(&[""])],
                text,
            ),
            (
                4,
                4,
                vec![Draft::Rule, paragraph(&[words("End.")])],
                "# A\nOne\ntwo.\n\n\nThree\nfour.\n\n> q\n\n---\n\nEnd.\n",
            ),
            (
                0,
                0,
                vec![heading(2, "New")],
                "## New\n\n# A\nOne\ntwo.\n\n\nThree\nfour.\n\n> q\n",
            ),
            (
                0,
                1,
                vec![heading(3, "A")],
                "### A\nOne\ntwo.\n\n\nThree\nfour.\n\n> q\n",
            ),
            (
                0,
                1,
                vec![paragraph(&[words("A")])],
                "A\n\nOne\ntwo.\n\n\nThree\nfour.\n\n> q\n",
            ),
            (
                1,
                2,
                vec![heading(2, "One two.")],
                "# A\n## One two.\n\n\nThree\nfour.\n\n> q\n",
            ),
            (
                1,
                2,
                vec![quote(&["One two.", "New."])],
                "# A\n\n> One\n> two.\n>\n> New.\n\n\nThree\nfour.\n\n> q\n",
            ),
        ] {
            assert_eq!(
                put(text, from, to, &blocks).unwrap(),
                want,
                "{from} {to} {blocks:?}"
            );
        }
        let text = "> a\n> b\n>\n>  c\n";
        assert_eq!(
            put(text, 0, 1, &[paragraph(&[words("a b")])]).unwrap(),
            "a\nb\n"
        );
        assert_eq!(
            put(text, 0, 1, &[quote(&["a b", "new", "c"])]).unwrap(),
            "> a\n> b\n>\n> new\n>\n> c\n"
        );
        assert_eq!(
            put("", 0, 0, std::slice::from_ref(&one)).unwrap(),
            "One two.\n"
        );
        assert_eq!(
            put("a", 1, 1, std::slice::from_ref(&one)).unwrap(),
            "a\n\nOne two."
        );
        assert_eq!(
            put("a\r\n", 1, 1, std::slice::from_ref(&one)).unwrap(),
            "a\r\n\r\nOne two.\r\n"
        );
        // A rule at the start of a file is no frontmatter, because a blank line follows it.
        assert_eq!(
            put("a: b\n\n---\n", 0, 0, &[Draft::Rule]).unwrap(),
            "---\n\na: b\n\n---\n"
        );
    }

    #[test]
    fn changes_to_more_than_one_block_are_made_together() {
        let text = "one\n\ntwo\n\nthree\n";
        let to = |words: &str| [paragraph(&[self::words(words)])];
        let changes = [change(0, 1, &to("1a")), change(2, 3, &to("3a"))];
        assert_eq!(rewrite(text, &changes).unwrap(), "1a\n\ntwo\n\n3a\n");
        // The block that needs more care gets it, and the other does not.
        let changes = [change(0, 1, &to("a:b [z]")), change(2, 3, &to("[x]: y"))];
        assert_eq!(
            rewrite(text, &changes).unwrap(),
            "a:b [z]\n\ntwo\n\n\\[x\\]\\: y\n"
        );
        let (a, b) = (change(0, 2, &to("x")), change(1, 3, &to("y")));
        refuses(rewrite(text, &[a, b]), 5, "out of order");
        refuses(rewrite(text, &[change(2, 1, &[])]), 1, "out of order");
        refuses(rewrite(text, &[change(2, 4, &[])]), 1, "names no block");
        refuses(
            put(text, 0, 0, &[Draft::Kept { block: 3 }]),
            1,
            "no block 3",
        );
    }

    #[test]
    fn what_markdown_cannot_hold_is_refused() {
        // The closing mark stands between a quotation mark and a letter, so it closes nothing.
        let quoted = [marked("\"a\"", &[Mark::Emphasis]), words("b")];
        refuses(
            put("x\n\ny\n", 1, 2, &[paragraph(&quoted)]),
            3,
            "cannot hold this block",
        );
        let heading = Draft::Heading {
            level: 2,
            runs: vec![words("a"), Run::Break, words("b")],
        };
        refuses(put("x\n", 0, 1, &[heading]), 1, "cannot hold");
        for level in [0, 7] {
            let heading = Draft::Heading {
                level,
                runs: vec![words("a")],
            };
            refuses(put("x\n", 0, 1, &[heading]), 1, "a level from 1 to 6");
        }
        // It leaves no trace in the file, so the page would have a block more.
        let nothing = Run::Html {
            text: String::new(),
        };
        refuses(put("x\n", 1, 1, &[paragraph(&[nothing])]), 1, "cannot hold");
        // The first block rests on the one that goes.
        let text = "See [k].\n\n[k]: u\n";
        refuses(put(text, 1, 2, &[]), 1, "did not change");
        // A quotation under a broken cite line would become an anchor that nobody accepted.
        let text = "<!-- cite: a/b -->\n\nx\n";
        let quote = Draft::Quote {
            paragraphs: vec![vec![words("x")]],
        };
        refuses(put(text, 1, 2, &[quote]), 1, "did not change");
    }

    fn anchor(node: &str, span: &str) -> Anchor {
        Anchor {
            line: 0,
            node: node.to_owned(),
            tag: None,
            span: span.to_owned(),
        }
    }

    fn answer(node: &str, refusal: &str, answer: &str) -> Note {
        Note::Answer(anchor::Answer {
            line: 0,
            node: node.to_owned(),
            refusal: refusal.to_owned(),
            answer: answer.to_owned(),
        })
    }

    /// The notes of the footnote that `block` is, as the page would send them back.
    fn notes(text: &str, block: usize) -> Vec<Note> {
        match document::parse("", Format::Markdown, text)
            .blocks
            .remove(block)
            .content
        {
            Content::Footnote { notes, .. } => notes,
            other => panic!("{other:?}"),
        }
    }

    fn footnote(label: &str, notes: Vec<Note>) -> Draft {
        Draft::Footnote {
            label: label.to_owned(),
            notes,
        }
    }

    #[test]
    fn a_sentence_gets_an_anchor_in_a_footnote() {
        let marker = Run::Marker {
            label: "dam".to_owned(),
            is_defined: false,
            claim: None,
        };
        let cited = [
            paragraph(&[words("It fell."), marker, words(" So.")]),
            footnote(
                "dam",
                vec![
                    Note::Anchor(anchor(
                        "gage/dam",
                        " It **fell**\n  in [1968](../a.md), and\n- # > rose.\n",
                    )),
                    answer(
                        "gage/dam",
                        "It does not\nsay why.",
                        "The sentence\n gives *no* cause.",
                    ),
                    Note::Anchor(Anchor {
                        tag: Some("open".to_owned()),
                        ..anchor("a/b", "Two.")
                    }),
                ],
            ),
        ];
        for end in ["\n", "\r\n"] {
            let text = "It fell. So.\n\nNext.\n".replace('\n', end);
            let want = "It fell.[^dam] So.\n\n[^dam]: cite: gage/dam\n    > It **fell**\n    > in [1968](../a.md), and\n    > - # > rose.\n\n    refusal:\n    > It does not\n    > say why.\n\n    answer: The sentence gives *no* cause.\n\n    cite: a/b [open]\n    > Two.\n\nNext.\n";
            let new = put(&text, 0, 1, &cited).unwrap();
            assert_eq!(new, want.replace('\n', end));
            let claims = document::parse("", Format::Markdown, &new).claims;
            assert!(claims.len() == 1 && !claims[0].broken, "{claims:?}");
            assert_eq!((claims[0].anchors.len(), claims[0].answers.len()), (2, 1));
        }
        // At the end of the file, the file ends as it did.
        let note = footnote("n", vec![Note::Anchor(anchor("a/b", "Q."))]);
        assert_eq!(
            put("x[^n]", 1, 1, &[note]).unwrap(),
            "x[^n]\n\n[^n]: cite: a/b\n    > Q."
        );
    }

    #[test]
    fn an_anchor_is_written_in_the_flow() {
        let draft = Draft::Anchor(anchor("gage/dam", "It fell\nin 1968."));
        assert_eq!(
            put("One.\n\nTwo.\n", 1, 1, &[draft]).unwrap(),
            "One.\n\n<!-- cite: gage/dam -->\n> It fell\n> in 1968.\n\nTwo.\n"
        );
    }

    /// A footnote in a form that tsom itself would not choose.
    const NOTED: &str = "x[^N] y.\n\n\n[^N]:\n      cite:  a/b.yml  [open]\n\n    > One\n    two.\n\n\n    refusal:\n    > No\n    > why.\n\n    answer: Old\n    words.\n\n    A *plain*  note.\n\n    - item\n\n    cite: c/d\n    > Three.\n\n\nNext.\n";

    #[test]
    fn a_footnote_keeps_the_bytes_of_the_notes_that_did_not_change() {
        for text in [NOTED, &NOTED.replace('\n', "\r\n")] {
            let end = if text.contains('\r') { "\r\n" } else { "\n" };
            let old = notes(text, 1);
            assert_eq!(old.len(), 5, "{old:?}");
            assert_eq!(
                put(text, 1, 2, &[footnote("N", old.clone())]).unwrap(),
                *text
            );
            // An answer that changes, and nothing else.
            let mut changed = old.clone();
            changed[1] = answer("a/b", "No\nwhy.", "New words.");
            let want = text.replacen(&format!("Old{end}    words."), "New words.", 1);
            let new = put(text, 1, 2, &[footnote("N", changed)]).unwrap();
            assert_eq!(new, want);
            // And back again, as an undo after a save asks.
            let back = put(&new, 1, 2, &[footnote("N", old.clone())]).unwrap();
            assert_eq!(
                back,
                text.replacen(&format!("Old{end}    words."), "Old words.", 1)
            );
            // A new answer, at the end and in the middle.
            let mut added = old.clone();
            added.push(answer("c/d", "Nor when.", "It says so."));
            added.insert(2, answer("a/b", "Nor how.", "It asks not."));
            let given = |refusal: &str, answer: &str| {
                format!("{end}{end}    refusal:{end}    > {refusal}{end}{end}    answer: {answer}")
            };
            let want = text
                .replacen(
                    &format!("{end}    words."),
                    &format!("{end}    words.{}", given("Nor how.", "It asks not.")),
                    1,
                )
                .replacen(
                    "> Three.",
                    &format!("> Three.{}", given("Nor when.", "It says so.")),
                    1,
                );
            assert_eq!(put(text, 1, 2, &[footnote("N", added)]).unwrap(), want);
            // One that left the file comes back whole, but for a note that only the file knew.
            let gone = put(text, 1, 2, &[]).unwrap();
            refuses(
                put(&gone, 1, 1, &[footnote("N", old)]),
                4,
                "no longer in the file",
            );
        }
    }

    #[test]
    fn a_heading_right_below_a_footnote_stays_there() {
        let text = "x[^n]\n\n[^n]: cite: a/b\n    > Q.\n# H\n";
        let mut notes = notes(text, 1);
        notes.push(answer("a/b", "No.", "Yes."));
        let new = put(text, 1, 2, &[footnote("n", notes)]).unwrap();
        assert!(new.ends_with("    answer: Yes.\n# H\n"), "{new}");
    }

    #[test]
    fn what_no_footnote_can_hold_is_refused() {
        let with = |note: Note| {
            let notes = vec![Note::Anchor(anchor("a/b", "Q.")), note];
            put("x[^n]\n\n[^m]: M.\n", 1, 1, &[footnote("n", notes)])
        };
        assert!(
            with(answer(
                "a/b",
                "No.",
                "See [1968] & *so*[^m][^q]: a@b.c, `x`. <!-- cite: a/b --> [x](y)"
            ))
            .is_ok()
        );
        for words in ["", " \n"] {
            refuses(with(answer("a/b", "No.", words)), 3, "needs words");
        }
        for words in ["As [@key] says.", "[@key]"] {
            refuses(
                with(answer("a/b", "No.", words)),
                3,
                "cannot hold a reference",
            );
        }
        // The answer is for another node than the anchor above it.
        refuses(
            with(answer("c/d", "No.", "Yes.")),
            3,
            "cannot hold this block",
        );
        refuses(
            with(Note::Anchor(anchor("no node", "Q."))),
            3,
            "cannot hold this block",
        );
        refuses(
            with(Note::Anchor(anchor("a/b", ""))),
            3,
            "cannot hold this block",
        );
        let note = || footnote("m", vec![Note::Anchor(anchor("a/b", "Q."))]);
        refuses(
            put(
                "x\n",
                1,
                1,
                &[footnote("a]b", vec![Note::Anchor(anchor("a/b", "Q."))])],
            ),
            1,
            "cannot hold",
        );
        assert!(put("x[^m]\n\n[^m]: M.\n", 1, 2, &[note()]).is_ok());
    }

    #[test]
    fn a_very_long_change_is_still_written() {
        let long = |word: &str| {
            let words: Vec<String> = (0..5000).map(|at| format!("{word}{at}")).collect();
            words.join(" ")
        };
        // It is too long to line up, so the line breaks inside it are not found. Those around it are.
        let text = format!("Start\n{}\n{}\nend.\n", long("a"), long("b"));
        let old = format!("{} {}", long("a"), long("b"));
        let new = format!("{} {}", long("c"), long("d"));
        assert_eq!(
            typed(&text, &old, &new).unwrap(),
            format!("Start\n{new}\nend.\n")
        );
    }

    fn repository(text: &str) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("memo")).unwrap();
        fs::create_dir_all(root.path().join(".yidam/corpus")).unwrap();
        let manifest = "[work.memo]\nfiles = [\"memo/*\"]\n";
        fs::write(root.path().join("tsom.toml"), manifest).unwrap();
        fs::write(root.path().join("memo/a.md"), text).unwrap();
        root
    }

    fn says(root: &Path, file: &str, version: &str) -> String {
        let change = change(0, 1, &[paragraph(&[words("New.")])]);
        save(root, file, version, &[change])
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn a_save_writes_the_file_and_gives_the_new_document() {
        let root = repository("One.\n\nTwo.\n");
        let path = root.path().join("memo/a.md");
        let opened = document::read_document(root.path(), "memo/a.md").unwrap();
        let first = change(0, 1, &[paragraph(&[words("New.")])]);
        let saved = save(root.path(), "memo/a.md", &opened.version, &[first]).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "New.\n\nTwo.\n");
        assert_eq!(
            saved,
            document::read_document(root.path(), "memo/a.md").unwrap()
        );
        assert_ne!(saved.version, opened.version);
        // The next save starts from the document that this one gave.
        let second = change(1, 2, &[]);
        save(root.path(), "memo/a.md", &saved.version, &[second]).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "New.\n");
        let left: Vec<_> = fs::read_dir(root.path().join(".tsom")).unwrap().collect();
        assert_eq!(left.len(), 1, "{left:?}");
    }

    #[test]
    fn a_file_that_changed_since_is_refused() {
        let root = repository("One.\n");
        let opened = document::read_document(root.path(), "memo/a.md").unwrap();
        let path = root.path().join("memo/a.md");
        fs::write(&path, "Ona.\n").unwrap();
        let error = says(root.path(), "memo/a.md", &opened.version);
        assert!(error.contains("changed on disk"), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "Ona.\n");
    }

    #[test]
    fn a_file_that_tsom_does_not_edit_is_refused() {
        let root = repository("One.\n");
        fs::write(root.path().join("memo/b.yml"), "claim: x\n").unwrap();
        fs::write(root.path().join("other.md"), "One.\n").unwrap();
        let version = document::version("One.\n");
        let error = says(root.path(), "other.md", &version);
        assert!(error.contains("no work in tsom.toml names"), "{error}");
        let error = says(root.path(), "memo/b.yml", &document::version("claim: x\n"));
        assert!(error.contains("only Markdown"), "{error}");
        let locked = |file| document::read_document(root.path(), file).unwrap().locked;
        assert_eq!(locked("memo/b.yml"), Some("tsom edits only Markdown"));
        assert_eq!(locked("memo/a.md"), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_manuscript_is_refused_and_one_inside_stays_a_link() {
        use std::os::unix::fs::symlink;
        let root = repository("One.\n");
        let version = document::version("One.\n");
        let node = root.path().join(".yidam/corpus/x.md");
        fs::write(&node, "One.\n").unwrap();
        symlink(&node, root.path().join("memo/node.md")).unwrap();
        let error = says(root.path(), "memo/node.md", &version);
        assert!(error.contains("outside the manuscript"), "{error}");
        let opened = document::read_document(root.path(), "memo/node.md").unwrap();
        assert!(opened.locked.unwrap().contains("outside the manuscript"));
        assert_eq!(fs::read_to_string(&node).unwrap(), "One.\n");

        fs::write(root.path().join("real.md"), "One.\n").unwrap();
        let inside = root.path().join("memo/inside.md");
        symlink(root.path().join("real.md"), &inside).unwrap();
        let change = change(0, 1, &[paragraph(&[words("New.")])]);
        save(root.path(), "memo/inside.md", &version, &[change]).unwrap();
        assert!(inside.is_symlink());
        let text = fs::read_to_string(root.path().join("real.md")).unwrap();
        assert_eq!(text, "New.\n");
    }

    #[cfg(unix)]
    #[test]
    fn the_file_keeps_its_permissions_and_a_locked_one_is_refused() {
        use std::os::unix::fs::PermissionsExt as _;
        let root = repository("One.\n");
        let path = root.path().join("memo/a.md");
        let version = document::version("One.\n");
        let mode = |to| fs::set_permissions(&path, fs::Permissions::from_mode(to)).unwrap();
        mode(0o444);
        let error = says(root.path(), "memo/a.md", &version);
        assert!(error.contains("could not be written"), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "One.\n");
        mode(0o640);
        let change = change(0, 1, &[paragraph(&[words("New.")])]);
        save(root.path(), "memo/a.md", &version, &[change]).unwrap();
        let now = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(now & 0o777, 0o640);
    }

    #[test]
    fn the_page_sends_a_change_as_json() {
        let sent = r#"{"from": 1, "to": 2, "blocks": [
            {"kind": "heading", "level": 2, "runs": [{"kind": "words", "text": "A", "marks": [{"kind": "link", "href": "u", "title": ""}]}]},
            {"kind": "paragraph", "runs": [{"kind": "marker", "label": "n"}, {"kind": "break"}]},
            {"kind": "quote", "paragraphs": [[]]},
            {"kind": "rule"},
            {"kind": "kept", "block": 3}
        ]}"#;
        let marker = Run::Marker {
            label: "n".to_owned(),
            is_defined: false,
            claim: None,
        };
        let blocks = [
            Draft::Heading {
                level: 2,
                runs: vec![marked("A", &[link("u", "")])],
            },
            paragraph(&[marker, Run::Break]),
            Draft::Quote {
                paragraphs: vec![Vec::new()],
            },
            Draft::Rule,
            Draft::Kept { block: 3 },
        ];
        let read: Change = serde_json::from_str(sent).unwrap();
        assert_eq!(read, change(1, 2, &blocks));
    }
}
