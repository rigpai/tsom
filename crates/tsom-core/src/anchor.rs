//! Reads the claims of a Markdown manuscript, and the anchors they rest on (RFC-0001, section 2).
//!
//! An anchor stands in the flow or in a footnote. In the flow, the quoted block is the claim. In a footnote, the claim
//! is the sentence that the marker ends. A form that tsom does not read yet is found and named, so that a check never
//! passes over one in silence.

use std::borrow::Cow;
use std::collections::{BTreeMap, btree_map::Entry};
use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::manifest::Reach;
use crate::parts::{self, Part};
use crate::yaml;

/// One node, and the words quoted from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    /// The line of the cite line, from 1.
    #[serde(default)]
    pub line: usize,
    /// `<class>/<name>`, without `.yml`.
    pub node: String,
    pub tag: Option<String>,
    /// The quoted words as written, without the blockquote's markers.
    pub span: String,
}

/// Why a claim stands although a cited paragraph refuses an inference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    /// The line of `refusal:` in a footnote, or of the entry in YAML.
    #[serde(default)]
    pub line: usize,
    pub node: String,
    pub refusal: String,
    pub answer: String,
}

/// What the manuscript says, and the anchors that it rests on.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Claim {
    /// The line of the marker, or of the cite line when the anchor is in the flow.
    pub line: usize,
    pub text: String,
    /// The label of its first footnote. An anchor in the flow has none.
    pub label: Option<String>,
    /// Empty when a fault leaves nothing to check, or when a YAML claim says that it rests on nothing.
    pub anchors: Vec<Anchor>,
    pub answers: Vec<Answer>,
    /// The reach that its document declares. The destinations may set a stricter one.
    pub reach: Reach,
    /// Whether its form has a fault. The check names it.
    pub broken: bool,
    /// Where its first marker is in the text. A claim that no marker makes has none.
    #[serde(skip)]
    pub(crate) marker: Option<usize>,
    /// The places of its faults in [`Page::faults`].
    #[serde(skip)]
    pub(crate) faults: Vec<usize>,
}

/// A fault in an anchor's form.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Fault {
    pub line: usize,
    pub check: &'static str,
    pub message: Cow<'static, str>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Page {
    pub claims: Vec<Claim>,
    pub faults: Vec<Fault>,
    /// A form that tsom does not read yet: its line, and what it is.
    pub not_built: Vec<(usize, &'static str)>,
    /// What a destination can require.
    pub parts: Vec<Part>,
    /// The line of a claim in an older form, which `tsom adopt` rewrites.
    pub older: Option<usize>,
}

impl Page {
    /// Moves every line down, for a text that starts `by` lines into its file.
    fn shift(&mut self, by: usize) {
        for claim in &mut self.claims {
            claim.line += by;
            claim
                .anchors
                .iter_mut()
                .for_each(|anchor| anchor.line += by);
            claim
                .answers
                .iter_mut()
                .for_each(|answer| answer.line += by);
        }
        self.faults.iter_mut().for_each(|fault| fault.line += by);
        self.not_built.iter_mut().for_each(|(line, _)| *line += by);
        self.parts.iter_mut().for_each(|part| part.line += by);
        self.older = self.older.map(|line| line + by);
    }

    /// A fault that leaves no claim to check.
    pub fn broken_claim(
        &mut self,
        line: usize,
        check: &'static str,
        message: impl Into<Cow<'static, str>>,
    ) {
        let mut claim = Claim {
            line,
            ..Claim::default()
        };
        self.break_claim(&mut claim, check, message);
        self.claims.push(claim);
    }

    /// A fault at the claim's own line.
    pub fn break_claim(
        &mut self,
        claim: &mut Claim,
        check: &'static str,
        message: impl Into<Cow<'static, str>>,
    ) {
        self.break_at(claim, claim.line, check, message);
    }

    /// A fault of `claim` at another line.
    pub fn break_at(
        &mut self,
        claim: &mut Claim,
        line: usize,
        check: &'static str,
        message: impl Into<Cow<'static, str>>,
    ) {
        claim.broken = true;
        claim.faults.push(self.fault(line, check, message));
    }

    /// Returns the fault's place.
    fn fault(
        &mut self,
        line: usize,
        check: &'static str,
        message: impl Into<Cow<'static, str>>,
    ) -> usize {
        self.faults.push(Fault {
            line,
            check,
            message: message.into(),
        });
        self.faults.len() - 1
    }
}

pub(crate) const UNREADABLE: &str = "anchor-unreadable";
pub(crate) const NO_QUOTE: &str = "anchor-no-quote";
pub(crate) const ANSWER: &str = "answer-unreadable";
const NO_FOOTNOTE: &str = "anchor-no-footnote";
const NO_DEFINITION: &str = "marker-no-definition";
const NO_MARKER: &str = "anchor-no-marker";
const NO_SENTENCE: &str = "anchor-no-sentence";
const REPEATED_LABEL: &str = "anchor-repeated-label";

/// Where a Markdown file's frontmatter is.
pub(crate) struct Frontmatter {
    /// The YAML between the fences.
    pub keys: Range<usize>,
    /// Where the prose starts.
    end: usize,
}

/// The frontmatter, which is only ever the first thing in a file. The parser takes any block between two `---` for one,
/// and an anchor in such a block would be passed over.
pub(crate) fn frontmatter(text: &str) -> Option<Frontmatter> {
    let from = text.len() - text.trim_start_matches('\u{feff}').len();
    let mut events = Parser::new_ext(&text[from..], Options::ENABLE_YAML_STYLE_METADATA_BLOCKS)
        .into_offset_iter();
    let (Event::Start(Tag::MetadataBlock(_)), block) = events.next()? else {
        return None;
    };
    if block.start != 0 {
        return None;
    }
    let words: Vec<Range<usize>> = events
        .map_while(|(event, range)| matches!(event, Event::Text(_)).then_some(range))
        .collect();
    Some(Frontmatter {
        keys: from + words.first()?.start..from + words.last()?.end,
        end: from + block.end,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Markdown,
    Yaml,
}

/// How a manuscript's file is read, by its name.
pub(crate) fn format(file: &str) -> Result<Format, Error> {
    match file.rsplit_once('.') {
        Some((_, "md")) => Ok(Format::Markdown),
        Some((_, "yml" | "yaml")) => Ok(Format::Yaml),
        _ => Err(Error::NotBuilt {
            place: file.to_owned(),
            what: "a file that is neither Markdown nor YAML",
        }),
    }
}

pub(crate) fn read(text: &str) -> Page {
    parse(text).page
}

/// A page, and what it was read from.
pub(crate) struct Parsed<'a> {
    text: &'a str,
    pub page: Page,
    /// The events after the frontmatter.
    pub events: Vec<(Event<'a>, Range<usize>)>,
    /// What tsom made of some events: by the first one, where the next event is, and what it is.
    pub made: BTreeMap<usize, (usize, Made)>,
    /// Where the frontmatter ends, or 0.
    pub front: usize,
}

pub(crate) enum Made {
    Anchor(Anchor),
    Answer(Answer),
}

impl Parsed<'_> {
    pub fn line(&self, at: usize) -> usize {
        line_of(self.text, at)
    }

    /// The place after the end of the element that starts at `start`.
    pub fn end_of(&self, start: usize) -> usize {
        end_of(&self.events, start)
    }
}

pub(crate) fn parse(text: &str) -> Parsed<'_> {
    let mut page = Page::default();
    let mut front_end = 0;
    // A byte order mark is not a word. The first line may be a heading.
    let mut start = text.len() - text.trim_start_matches('\u{feff}').len();
    if let Some(front) = frontmatter(text) {
        page = yaml::read_frontmatter(&text[front.keys]);
        // The keys start on the line after the fence.
        page.shift(1);
        start = front.end;
        front_end = front.end;
    }
    let mut reader = Reader {
        text,
        events: Parser::new_ext(&text[start..], OPTIONS)
            .into_offset_iter()
            .map(|(event, range)| (event, range.start + start..range.end + start))
            .collect(),
        page,
        prose: String::new(),
        code: Vec::new(),
        markers: Vec::new(),
        sentences: Vec::new(),
        footnotes: BTreeMap::new(),
        made: BTreeMap::new(),
    };
    reader.read();
    reader.page.claims.sort_by_key(|claim| claim.line);
    reader
        .page
        .parts
        .extend(parts::sections(text, &reader.events));
    Parsed {
        text,
        page: reader.page,
        events: reader.events,
        made: reader.made,
        front: front_end,
    }
}

const OPTIONS: Options = Options::ENABLE_FOOTNOTES
    .union(Options::ENABLE_GFM)
    .union(Options::ENABLE_TABLES)
    .union(Options::ENABLE_STRIKETHROUGH);

struct Reader<'a> {
    text: &'a str,
    events: Vec<(Event<'a>, Range<usize>)>,
    page: Page,
    /// The words of the block being read, without its markup.
    prose: String,
    /// Where code stands in `prose`.
    code: Vec<Range<usize>>,
    /// The markers in `prose`.
    markers: Vec<Marker>,
    /// Every sentence that a marker ends.
    sentences: Vec<Sentence>,
    /// By the label in lower case, because Markdown matches a label in any case.
    footnotes: BTreeMap<String, Footnote>,
    made: BTreeMap<usize, (usize, Made)>,
}

struct Marker {
    /// Where it stands in the prose.
    at: usize,
    /// Where it stands in the text.
    place: usize,
    line: usize,
    /// `None` when no footnote defines it.
    label: Option<String>,
    /// Its fault, when it has no label.
    fault: Option<usize>,
}

struct Sentence {
    line: usize,
    marker: usize,
    text: String,
    labels: Vec<String>,
    faults: Vec<usize>,
}

#[derive(Default)]
struct Footnote {
    line: usize,
    /// Empty, and not broken, for a note that holds no anchor.
    anchors: Vec<Anchor>,
    answers: Vec<Answer>,
    broken: bool,
    /// The places of its faults in [`Page::faults`].
    faults: Vec<usize>,
    used: bool,
}

impl Footnote {
    fn is_anchor(&self) -> bool {
        self.broken || !self.anchors.is_empty()
    }
}

impl Reader<'_> {
    fn read(&mut self) {
        let mut at = 0;
        while at < self.events.len() {
            at = self.step(at);
        }
        self.end_block();
        self.resolve();
    }

    /// Reads the event at `at`, and returns where the next one is.
    fn step(&mut self, at: usize) -> usize {
        let (event, range) = self.events[at].clone();
        match event {
            // Text in a code block is not prose.
            Event::Start(Tag::CodeBlock(_)) => {
                self.end_block();
                return self.end_of(at);
            }
            Event::Start(Tag::HtmlBlock) => {
                self.end_block();
                let first = self.page.faults.len();
                let Some((line, anchor, next)) = self.cite_comment(at) else {
                    return self.end_of(at);
                };
                if let Some(anchor) = &anchor {
                    self.made.insert(at, (next, Made::Anchor(anchor.clone())));
                }
                self.page.claims.push(Claim {
                    line,
                    // A block in the flow claims the node's own words.
                    text: anchor
                        .as_ref()
                        .map(|anchor| flatten(&anchor.span))
                        .unwrap_or_default(),
                    label: None,
                    broken: anchor.is_none(),
                    faults: (first..self.page.faults.len()).collect(),
                    anchors: anchor.into_iter().collect(),
                    ..Claim::default()
                });
                return next;
            }
            Event::Start(Tag::FootnoteDefinition(label)) => {
                self.end_block();
                if self.footnote(at, &label) {
                    return self.end_of(at);
                }
            }
            Event::Start(Tag::Paragraph) => {
                self.end_block();
                if read_cite(&self.text[range.clone()]).is_some() {
                    self.page.broken_claim(
                        self.line(range.start),
                        NO_FOOTNOTE,
                        "this cite line stands in the prose. Put it in a footnote, or in a comment above its blockquote",
                    );
                }
            }
            Event::FootnoteReference(label) => self.markers.push(Marker {
                at: self.prose.len(),
                place: range.start,
                line: self.line(range.start),
                label: Some(label.to_lowercase()),
                fault: None,
            }),
            Event::Text(words) => return self.words(at, &words, &range),
            Event::Code(words) => {
                let from = self.prose.len();
                self.prose.push_str(&words);
                self.code.push(from..self.prose.len());
            }
            Event::SoftBreak | Event::HardBreak => self.prose.push(' '),
            // A comment inside a paragraph. A cite line stands on a line of its own.
            Event::InlineHtml(html) if find_cite_comment(&html).is_some() => {
                self.page
                    .broken_claim(self.line(range.start), UNREADABLE, NOT_READ);
            }
            Event::Start(tag) if !is_inline(&tag.to_end()) => self.end_block(),
            Event::End(tag) if !is_inline(&tag) => self.end_block(),
            _ => {}
        }
        at + 1
    }

    fn words(&mut self, at: usize, words: &str, range: &Range<usize>) -> usize {
        let line = self.line(range.start);
        let before = &self.text[..range.start];
        if is_undefined_marker(self.text, words, range) {
            self.prose.pop();
            let fault = self.page.fault(
                line,
                NO_DEFINITION,
                "no footnote defines this marker, so nothing supports the sentence",
            );
            self.markers.push(Marker {
                at: self.prose.len(),
                place: range.start - 1,
                line,
                label: None,
                fault: Some(fault),
            });
            return at + 2;
        }
        if before.ends_with("^[") && means_cite(words) {
            self.page.broken_claim(
                line,
                NO_FOOTNOTE,
                "this cite line stands in an inline note. Put it in a footnote with a label",
            );
        }
        if is_reference(self.text, range) {
            self.page.not_built.push((line, REFERENCE));
        }
        self.prose.push_str(words);
        at + 1
    }

    /// Reads a footnote. Returns whether it holds an anchor. One that holds none is prose.
    fn footnote(&mut self, start: usize, label: &str) -> bool {
        let line = self.line(self.events[start].1.start);
        let end = self.end_of(start);
        let mut footnote = Footnote {
            line,
            ..Footnote::default()
        };
        let first_fault = self.page.faults.len();
        let mut references = Vec::new();
        // Faults that count only beside an anchor. A plain note may start with the same words.
        let mut slips = Vec::new();
        // The node of the nearest cite line above. A cite line with a fault gives none.
        let mut node = None;
        let mut at = start + 1;
        while at < end {
            let (event, range) = self.events[at].clone();
            let found = match event {
                Event::Start(Tag::CodeBlock(_)) => {
                    at = self.end_of(at);
                    continue;
                }
                Event::Start(Tag::HtmlBlock) => self.cite_comment(at),
                Event::Start(Tag::Paragraph) => {
                    let words = self.text[range.clone()].trim();
                    if means_key(words, "refusal") {
                        let (answer, next) = self.refusal(at);
                        match (answer, &node) {
                            // The words need a cite line, so this is no plain note.
                            _ if words == REFUSAL && node.is_none() => {
                                if !footnote.broken {
                                    let line = self.line(range.start);
                                    self.page.fault(line, ANSWER, NO_CITE);
                                }
                                footnote.broken = true;
                            }
                            (Ok(answer), Some(node)) => {
                                let answer = Answer {
                                    node: String::clone(node),
                                    ..answer
                                };
                                footnote.answers.push(answer.clone());
                                // `next` is inside the answer's paragraph.
                                let after = self.end_of(next - 1);
                                self.made.insert(at, (after, Made::Answer(answer)));
                            }
                            (Err(slip), _) => slips.push(slip),
                            (Ok(_), None) => {}
                        }
                        at = next;
                        continue;
                    }
                    if means_key(words, "answer") {
                        slips.push((self.line(range.start), NO_REFUSAL));
                    }
                    let cite = read_cite(words);
                    cite.map(|cite| self.quote(cite, self.line(range.start), self.end_of(at)))
                }
                // Words that mean to be a cite line, and are not a paragraph that reads as one.
                Event::Text(words) if means_cite(&words) => {
                    self.page
                        .fault(self.line(range.start), UNREADABLE, NOT_READ);
                    footnote.broken = true;
                    node = None;
                    None
                }
                Event::Text(words) if words.starts_with("source:") => {
                    let line = self.line(range.start);
                    self.page.not_built.push((line, "a quotation of a source"));
                    None
                }
                Event::Text(_) if is_reference(self.text, &range) => {
                    references.push((self.line(range.start), REFERENCE));
                    None
                }
                _ => None,
            };
            let first = at;
            at += 1;
            if let Some((_, anchor, next)) = found {
                if let Some(anchor) = &anchor {
                    self.made
                        .insert(first, (next, Made::Anchor(anchor.clone())));
                }
                footnote.broken |= anchor.is_none();
                node = anchor.as_ref().map(|anchor| anchor.node.clone());
                footnote.anchors.extend(anchor);
                at = next;
            }
        }
        let is_anchor = footnote.is_anchor();
        if is_anchor {
            self.page.not_built.extend(references);
            footnote.broken |= !slips.is_empty();
            for (line, message) in slips {
                self.page.fault(line, ANSWER, message);
            }
        }
        footnote.faults = (first_fault..self.page.faults.len()).collect();
        let faults = footnote.faults.clone();
        let key = label.to_lowercase();
        // Markdown reads the first footnote of a label, and drops the others.
        if let Entry::Vacant(place) = self.footnotes.entry(key) {
            place.insert(footnote);
        } else if is_anchor {
            self.page.broken_claim(
                line,
                REPEATED_LABEL,
                "an earlier footnote has this label, so no marker reaches this one",
            );
            self.add_faults(faults);
        }
        is_anchor
    }

    /// Gives the claim that was just made the faults of its footnote.
    fn add_faults(&mut self, faults: Vec<usize>) {
        if let Some(claim) = self.page.claims.last_mut() {
            claim.faults.extend(faults);
        }
    }

    /// Reads the paragraph at `start` as a refusal, and the blockquote and the answer after it. Returns the answer with no
    /// node, or the line and the words of its fault, and where the next event is.
    fn refusal(&self, start: usize) -> (Result<Answer, (usize, &'static str)>, usize) {
        let range = &self.events[start].1;
        let line = self.line(range.start);
        let is_key = self.text[range.clone()].trim() == REFUSAL;
        let mut next = self.end_of(start);
        let refusal = self.blockquote(next).map(|(words, after)| {
            next = after;
            words
        });
        let mut answer = None;
        if let Some((Event::Start(Tag::Paragraph), range)) = self.events.get(next) {
            let words = &self.text[range.clone()];
            if means_key(words, "answer") {
                // What the answer holds is read as the rest of the footnote is.
                next += 1;
                answer = Some((self.line(range.start), words.trim().strip_prefix("answer:")));
            }
        }
        let result = match (refusal, answer) {
            _ if !is_key => Err((line, NOT_REFUSAL)),
            (None, _) => Err((line, NO_REFUSED_WORDS)),
            (_, None) => Err((line, NO_ANSWER)),
            (_, Some((line, None))) => Err((line, NOT_ANSWER)),
            (_, Some((line, Some(words)))) if words.trim().is_empty() => Err((line, EMPTY_ANSWER)),
            (Some(refusal), Some((_, Some(words)))) => Ok(Answer {
                line,
                node: String::new(),
                refusal,
                answer: flatten(words),
            }),
        };
        (result, next)
    }

    /// Reads the comment at `start`. Returns its line, its anchor if it has no fault, and where the next event is.
    /// Returns `None` when it does not mean to be a cite line.
    fn cite_comment(&mut self, start: usize) -> Option<(usize, Option<Anchor>, usize)> {
        let range = self.events[start].1.clone();
        let html = &self.text[range.clone()];
        let line = self.line(range.start + find_cite_comment(html)?);
        let after = self.end_of(start);
        let cite = html
            .trim()
            .strip_prefix("<!--")
            .and_then(|html| html.strip_suffix("-->"))
            .and_then(read_cite);
        let Some(cite) = cite else {
            self.page.fault(line, UNREADABLE, NOT_READ);
            return Some((line, None, after));
        };
        Some(self.quote(cite, line, after))
    }

    /// Reads the blockquote at `at`, which a cite line needs.
    fn quote(&mut self, cite: Cite, line: usize, at: usize) -> (usize, Option<Anchor>, usize) {
        if let Some((span, next)) = self.blockquote(at) {
            let anchor = Anchor {
                line,
                node: cite.node,
                tag: cite.tag,
                span,
            };
            return (line, Some(anchor), next);
        }
        self.page.fault(
            line,
            NO_QUOTE,
            "no blockquote follows this cite line, so the anchor quotes nothing. In a footnote, indent it by four spaces",
        );
        (line, None, at)
    }

    /// The words of the blockquote at `at`, and where the next event is. One with no words gives nothing.
    fn blockquote(&self, at: usize) -> Option<(String, usize)> {
        let (Event::Start(Tag::BlockQuote(_)), range) = self.events.get(at)? else {
            return None;
        };
        let words = unquote(&self.text[range.clone()]);
        (!words.is_empty()).then(|| (words, self.end_of(at)))
    }

    /// Ends a block of prose, and takes the sentence that each marker in it ends.
    fn end_block(&mut self) {
        let prose = std::mem::take(&mut self.prose);
        let code = std::mem::take(&mut self.code);
        let mut last = None;
        for marker in std::mem::take(&mut self.markers) {
            match self.sentences.last_mut() {
                // Markers side by side end one sentence.
                Some(sentence)
                    if last.is_some_and(|last| prose[last..marker.at].trim().is_empty()) =>
                {
                    sentence.labels.extend(marker.label);
                    sentence.faults.extend(marker.fault);
                }
                _ => self.sentences.push(Sentence {
                    line: marker.line,
                    marker: marker.place,
                    text: last_sentence(&prose[..marker.at], &code),
                    labels: marker.label.into_iter().collect(),
                    faults: marker.fault.into_iter().collect(),
                }),
            }
            last = Some(marker.at);
        }
    }

    /// Joins each sentence to the anchors of its footnotes.
    fn resolve(&mut self) {
        for sentence in std::mem::take(&mut self.sentences) {
            let mut claim = Claim {
                line: sentence.line,
                text: sentence.text,
                marker: Some(sentence.marker),
                broken: !sentence.faults.is_empty(),
                faults: sentence.faults,
                ..Claim::default()
            };
            let mut seen = Vec::new();
            for label in sentence.labels {
                let Some(footnote) = self.footnotes.get_mut(&label) else {
                    continue;
                };
                if !footnote.is_anchor() || seen.contains(&label) {
                    continue;
                }
                footnote.used = true;
                claim.broken |= footnote.broken;
                claim.faults.extend(&footnote.faults);
                claim.anchors.extend(footnote.anchors.iter().cloned());
                claim.answers.extend(footnote.answers.iter().cloned());
                claim.label.get_or_insert_with(|| label.clone());
                seen.push(label);
            }
            if claim.label.is_some() && claim.text.is_empty() {
                self.page.break_claim(
                    &mut claim,
                    NO_SENTENCE,
                    "no sentence stands before this marker. Put the marker at the end of the sentence it supports",
                );
            }
            if claim.broken || !claim.anchors.is_empty() {
                self.page.claims.push(claim);
            }
        }
        for footnote in std::mem::take(&mut self.footnotes).into_values() {
            if footnote.is_anchor() && !footnote.used {
                self.page.broken_claim(
                    footnote.line,
                    NO_MARKER,
                    "no marker in the prose points to this footnote, so it supports nothing",
                );
                self.add_faults(footnote.faults);
            }
        }
    }

    fn end_of(&self, start: usize) -> usize {
        end_of(&self.events, start)
    }

    fn line(&self, at: usize) -> usize {
        line_of(self.text, at)
    }
}

fn end_of(events: &[(Event, Range<usize>)], start: usize) -> usize {
    let mut depth = 0;
    for (at, (event, _)) in events.iter().enumerate().skip(start) {
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return at + 1;
        }
    }
    events.len()
}

fn line_of(text: &str, at: usize) -> usize {
    text[..at].matches('\n').count() + 1
}

/// Whether `words` are the label of a marker that no footnote defines. The parser gives such a marker as three pieces of
/// text: `[`, `^label` and `]`.
pub(crate) fn is_undefined_marker(text: &str, words: &str, range: &Range<usize>) -> bool {
    text[..range.start].ends_with('[')
        && text[range.end..].starts_with(']')
        && words.len() > 1
        && words.starts_with('^')
        && !words.contains(char::is_whitespace)
}

const REFERENCE: &str = "a reference to a source";
const NOT_READ: &str =
    "this cite line does not read. It is `cite: <class>/<name> [<tag>]`, on a line of its own";

const REFUSAL: &str = "refusal:";
const NOT_REFUSAL: &str = "this refusal does not read. It is `refusal:` on a line of its own, and the node's words in a blockquote below it";
const NO_REFUSED_WORDS: &str =
    "no blockquote follows this `refusal:`. Put the refusal's exact words in one";
const NO_CITE: &str =
    "no cite line stands above this refusal in its footnote, so it belongs to no node";
const NO_ANSWER: &str =
    "no answer follows this refusal. Start the next paragraph with `answer:`, after a blank line";
const NOT_ANSWER: &str = "this answer does not read. It starts with `answer:`, in small letters";
const EMPTY_ANSWER: &str = "this answer has no words. Say why the sentence survives the refusal";
const NO_REFUSAL: &str = "this answer follows no refusal. Put `refusal:` and the refusal's words above it, with a blank line before each";

const fn is_inline(tag: &TagEnd) -> bool {
    matches!(
        tag,
        TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Superscript
            | TagEnd::Subscript
            | TagEnd::Link
            | TagEnd::Image
    )
}

struct Cite {
    node: String,
    tag: Option<String>,
}

/// Reads `cite: <class>/<name> [<tag>]`, when that is the whole of `line`.
fn read_cite(line: &str) -> Option<Cite> {
    let body = line.trim().strip_prefix("cite:")?.trim();
    let (node, tag) = match body.split_once('[') {
        Some((node, tag)) => (node.trim_end(), Some(tag.strip_suffix(']')?)),
        None => (body, None),
    };
    let node = node.strip_suffix(".yml").unwrap_or(node);
    let (class, name) = node.split_once('/')?;
    let is_word = |word: &str| {
        !word.is_empty()
            && !word
                .contains(|c: char| c.is_whitespace() || matches!(c, '/' | '[' | ']' | '<' | '>'))
    };
    (is_word(class) && is_word(name) && tag.is_none_or(is_word)).then(|| Cite {
        node: node.to_owned(),
        tag: tag.map(str::to_owned),
    })
}

/// Whether the words start as a cite line does, in any case and with a slip that a person makes.
fn means_cite(words: &str) -> bool {
    means_key(words, "cite")
}

fn means_key(words: &str, key: &str) -> bool {
    let words = words.trim_start();
    words
        .get(..key.len())
        .is_some_and(|word| word.eq_ignore_ascii_case(key))
        && words[key.len()..]
            .trim_start_matches(['s', 'S'])
            .trim_start()
            .starts_with(':')
}

/// Where a comment that means to be a cite line starts.
fn find_cite_comment(html: &str) -> Option<usize> {
    html.match_indices("<!--")
        .map(|(at, _)| at)
        .find(|at| means_cite(&html[at + 4..]))
}

/// The last sentence of `prose`. It decides what a report shows, and never a verdict.
fn last_sentence(prose: &str, code: &[Range<usize>]) -> String {
    let start = sentence_starts(prose, code).last().copied();
    flatten(&prose[start.unwrap_or(0)..])
}

/// Where each sentence of `prose` starts, after the first.
///
/// A full stop after a single letter is an initial. One before a lower-case word, or in code, ends no sentence.
pub(crate) fn sentence_starts(prose: &str, code: &[Range<usize>]) -> Vec<usize> {
    const CLOSERS: [char; 7] = ['"', '\'', '”', '’', ')', ']', '»'];
    let mut starts = Vec::new();
    for (at, stop) in prose.match_indices(['.', '?', '!', '…']) {
        let after = prose[at + stop.len()..].trim_start_matches(CLOSERS);
        let next = after.trim_start();
        let word = prose[..at]
            .rsplit(|c: char| !c.is_alphanumeric())
            .next()
            .unwrap_or_default();
        let is_initial =
            stop == "." && word.chars().count() == 1 && word.starts_with(char::is_alphabetic);
        if !next.is_empty()
            && next.len() < after.len()
            && !next.starts_with(char::is_lowercase)
            && !is_initial
            && !code.iter().any(|code| code.contains(&at))
        {
            starts.push(prose.len() - next.len());
        }
    }
    starts
}

pub(crate) fn flatten(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A blockquote's words: each line without its marker. The words themselves are never changed.
fn unquote(quote: &str) -> String {
    let lines: Vec<&str> = quote
        .lines()
        .map(|line| {
            let line = line.trim();
            line.strip_prefix('>').unwrap_or(line).trim()
        })
        .collect();
    lines.join("\n").trim().to_owned()
}

/// Whether the check would read `words` as an answer and nothing else. They stand on one line.
pub(crate) fn is_answer(words: &str) -> bool {
    let text = format!(
        "x[^x]\n\n[^x]: cite: a/b\n    > a\n\n    refusal:\n    > a\n\n    answer: {words}\n"
    );
    let Page {
        claims,
        faults,
        not_built,
        ..
    } = parse(&text).page;
    faults.is_empty()
        && not_built.is_empty()
        && matches!(&claims[..], [claim] if matches!(&claim.answers[..], [answer] if answer.answer == words))
}

/// Whether the text in `range` holds Pandoc's `[@key]`. The parser may split it after the bracket.
fn is_reference(text: &str, range: &Range<usize>) -> bool {
    let from = range.start - usize::from(text[..range.start].ends_with('['));
    text[from..range.end]
        .split("[@")
        .skip(1)
        .any(|key| key.starts_with(char::is_alphanumeric))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anchor(line: usize, node: &str, tag: Option<&str>, span: &str) -> Anchor {
        Anchor {
            line,
            node: node.to_owned(),
            tag: tag.map(str::to_owned),
            span: span.to_owned(),
        }
    }

    fn assert_each_fault_has_its_claim(page: &Page, text: &str) {
        for claim in &page.claims {
            assert_eq!(claim.broken, !claim.faults.is_empty(), "{text}: {claim:?}");
        }
        for at in 0..page.faults.len() {
            let is_held = page.claims.iter().any(|claim| claim.faults.contains(&at));
            assert!(is_held, "{text}: {:?}", page.faults[at]);
        }
    }

    /// The faults of a page on which nothing is left to check.
    fn faults(text: &str) -> Vec<(usize, &'static str)> {
        let page = read(text);
        assert_each_fault_has_its_claim(&page, text);
        for claim in &page.claims {
            assert!(
                claim.broken && claim.anchors.is_empty(),
                "{text}: {claim:?}"
            );
        }
        page.faults.iter().map(|f| (f.line, f.check)).collect()
    }

    /// The anchors of a page that has no fault.
    fn anchors(text: &str) -> Vec<Anchor> {
        let page = read(text);
        assert!(
            page.faults.is_empty() && page.not_built.is_empty(),
            "{text}: {page:?}"
        );
        page.claims
            .into_iter()
            .flat_map(|claim| claim.anchors)
            .collect()
    }

    /// Each claim of a page that has no fault: its line, its words, its label, and the nodes it rests on.
    fn claims(text: &str) -> Vec<(usize, String, Option<String>, Vec<String>)> {
        let page = read(text);
        assert!(
            page.faults.is_empty() && page.not_built.is_empty(),
            "{text}: {page:?}"
        );
        page.claims
            .into_iter()
            .map(|claim| {
                assert!(!claim.broken);
                let nodes = claim
                    .anchors
                    .into_iter()
                    .map(|anchor| anchor.node)
                    .collect();
                (claim.line, claim.text, claim.label, nodes)
            })
            .collect()
    }

    fn claim(
        line: usize,
        text: &str,
        label: &str,
        nodes: &[&str],
    ) -> (usize, String, Option<String>, Vec<String>) {
        let nodes = nodes.iter().map(|&node| node.to_owned()).collect();
        (line, text.to_owned(), Some(label.to_owned()), nodes)
    }

    const WORDS: &str = "[^a]: cite: x/y.yml [open]\n    > One\n    > two.\n";

    #[test]
    fn a_cite_line_and_its_blockquote_are_an_anchor() {
        let text = "---\ntitle: One\n---\n\nProse.\n\n<!-- cite: actor/assembly.yml [inference] -->\n> It **sets** the\n> framework — \"all\" of it.\n\nMore.\n\n<!-- cite: actor/county -->\n> Two.\n";
        assert_eq!(
            anchors(text),
            [
                anchor(
                    7,
                    "actor/assembly",
                    Some("inference"),
                    "It **sets** the\nframework — \"all\" of it."
                ),
                anchor(13, "actor/county", None, "Two."),
            ]
        );
    }

    #[test]
    fn a_quote_keeps_its_paragraphs_lists_and_inner_quotes() {
        assert_eq!(
            anchors("<!-- cite: a/b -->\n> One.\n>\n> - two\n> > three\n\n> Another quote.\n"),
            [anchor(1, "a/b", None, "One.\n\n- two\n> three")]
        );
    }

    #[test]
    fn an_anchor_in_a_list_is_read() {
        assert_eq!(
            anchors("- item\n\n  <!-- cite: a/b -->\n  > One\n  > two.\n"),
            [anchor(3, "a/b", None, "One\ntwo.")]
        );
    }

    #[test]
    fn windows_line_ends_are_read() {
        assert_eq!(
            anchors("x\r\n\r\n<!-- cite: a/b [open] -->\r\n> One\r\n> two.\r\n"),
            [anchor(3, "a/b", Some("open"), "One\ntwo.")]
        );
    }

    #[test]
    fn a_cite_line_in_a_code_block_is_an_example() {
        for text in [
            "```markdown\n<!-- cite: a/b -->\n> words\n```\n",
            "~~~~\n```\n<!-- cite: a/b -->\n> words\n~~~~\n",
            "Text.\n\n    <!-- cite: a/b -->\n    > words\n",
            "Write `<!-- cite: a/b -->` and `[@key]`.\n",
            "```\n[@key]\n```\n",
        ] {
            assert_eq!(read(text), Page::default(), "{text}");
        }
    }

    #[test]
    fn an_anchor_after_a_code_block_is_still_read() {
        assert_eq!(
            anchors("    ```\n\n<!-- cite: a/b -->\n> words\n"),
            [anchor(3, "a/b", None, "words")]
        );
    }

    #[test]
    fn a_cite_line_that_quotes_nothing_is_a_fault() {
        for text in [
            "<!-- cite: a/b -->\n\nProse.\n",
            "<!-- cite: a/b -->\n>\n",
            "<!-- cite: a/b -->",
        ] {
            assert_eq!(faults(text), [(1, NO_QUOTE)], "{text}");
        }
    }

    #[test]
    fn a_cite_line_that_does_not_read_is_a_fault() {
        for line in [
            "<!-- cite: -->",
            "<!-- cite: assembly -->",
            "<!-- cite: actor/the assembly -->",
            "<!-- cite: actor/assembly/x -->",
            "<!-- cite: actor/assembly [inference -->",
            "<!-- cite: actor/assembly [] -->",
            "<!-- cite: actor/assembly [open] x -->",
            "<!-- Cite: actor/assembly -->",
            "<!-- cite : actor/assembly -->",
            "<!-- cite: actor/assembly --> and more",
            "Prose <!-- cite: actor/assembly -->",
        ] {
            let text = format!("First.\n\n{line}\n> words\n");
            assert_eq!(faults(&text), [(3, UNREADABLE)], "{line}");
        }
        let inside = "<div>\n<!-- cite: a/b -->\n> words\n</div>\n";
        assert_eq!(faults(inside), [(2, UNREADABLE)]);
    }

    #[test]
    fn another_comment_is_not_a_cite_line() {
        assert_eq!(read("<!-- citation needed -->\n> words\n"), Page::default());
        assert_eq!(read("<!-- é -->\n"), Page::default());
    }

    #[test]
    fn the_forms_that_are_not_built_are_named() {
        let text = "A claim.[^a]\n\nAnother [@acfr-2025, p. 94].\n\n[^a]: source: acfr-2025, p. 94\n    > words\n\n[^n]: A note, [@x].\n";
        assert_eq!(
            read(text).not_built,
            [
                (3, REFERENCE),
                (5, "a quotation of a source"),
                (8, REFERENCE)
            ]
        );
        let beside = format!("So.[^a]\n\n{WORDS}\n    See [@x].\n");
        assert_eq!(read(&beside).not_built, [(7, REFERENCE)]);
        assert_eq!(read("Mail a [@ sign](x) or a@b.c.\n"), Page::default());
    }

    #[test]
    fn a_claim_in_frontmatter_is_read_with_its_lines() {
        let text = format!(
            "---\ntitle: x\nclaim: So.\ncites:\n  - node: x/y\n    span: w\nanswers:\n  - node: x/y\n    refusal: r\n    answer: a\n---\n\nIt fell.[^a]\n\n{WORDS}"
        );
        assert_eq!(
            claims(&text),
            [
                (3, "So.".to_owned(), None, vec!["x/y".to_owned()]),
                claim(13, "It fell.", "a", &["x/y"]),
            ]
        );
        let page = read(&text);
        assert_eq!(
            (
                page.claims[0].anchors[0].line,
                page.claims[0].answers[0].line
            ),
            (5, 8)
        );
        let marked = format!("\u{feff}{}", text.replace('\n', "\r\n"));
        assert_eq!(claims(&marked), claims(&text));
    }

    #[test]
    fn a_fault_in_frontmatter_has_its_line() {
        for (keys, line, check) in [
            ("claim: x\n", 2, "claim-no-cites"),
            ("a: 1\ncites: []\n", 2, "claim-missing"),
            ("claims:\n  - text: x\n", 3, "claim-no-cites"),
            ("a: 1\ncites:\n  - [\n", 4, "yaml-unreadable"),
        ] {
            assert_eq!(
                faults(&format!("---\n{keys}---\n\nx\n")),
                [(line, check)],
                "{keys}"
            );
        }
        assert_eq!(read("---\nclaim: x\nrests_on: []\n---\n").older, Some(3));
    }

    #[test]
    fn frontmatter_that_states_no_claim_is_the_repositorys() {
        for keys in [
            "rests_on: verified\nclaims: two\ncites: x\nassertion: y\n",
            "list:\n  cites: [x]\n",
            "a: [\n",
            "- cites\n",
        ] {
            let page = read(&format!("---\n{keys}---\n\nx\n"));
            assert_eq!(
                Page {
                    parts: Vec::new(),
                    ..page
                },
                Page::default(),
                "{keys}"
            );
        }
    }

    /// A footnote whose anchor is good, and then `rest`, which starts on line 6.
    fn below(rest: &str) -> String {
        format!("It fell.[^a]\n\n[^a]: cite: x/y.yml\n    > Words.\n\n{rest}")
    }

    fn answer(line: usize, node: &str, refusal: &str, answer: &str) -> Answer {
        Answer {
            line,
            node: node.to_owned(),
            refusal: refusal.to_owned(),
            answer: answer.to_owned(),
        }
    }

    /// The answers of each claim on a page that has no fault.
    fn answers(text: &str) -> Vec<Vec<Answer>> {
        let page = read(text);
        assert!(
            page.faults.is_empty() && page.not_built.is_empty(),
            "{text}: {page:?}"
        );
        page.claims.into_iter().map(|claim| claim.answers).collect()
    }

    #[test]
    fn a_footnote_answers_the_refusals_of_the_cite_line_above() {
        let text = below(
            "    refusal:\n    > It is **not**\n    > why.\n\n    answer: It *says*\n    when: 1.\n\n    refusal:\n\n    > Two.\n\n    answer:\n    So.\n\n    More words.\n\n    <!-- cite: z/w -->\n    > Other.\n\n    refusal:\n    > Three.\n\n    answer: Yes.\n",
        );
        let expected = vec![
            answer(6, "x/y", "It is **not**\nwhy.", "It *says* when: 1."),
            answer(13, "x/y", "Two.", "So."),
            answer(25, "z/w", "Three.", "Yes."),
        ];
        for text in [text.replace('\n', "\r\n"), text.clone()] {
            assert_eq!(answers(&text), std::slice::from_ref(&expected));
        }
        assert_eq!(anchors(&text).len(), 2);
    }

    #[test]
    fn an_answer_serves_every_sentence_of_its_footnote() {
        let text = "One.[^a] Two.[^b][^a]\n\n[^a]: cite: x/y\n    > W.\n\n    refusal:\n    > R.\n\n    answer: A.\n\n[^b]: cite: z/w\n    > V.\n";
        let one = vec![answer(6, "x/y", "R.", "A.")];
        assert_eq!(answers(text), [one.clone(), one]);
    }

    #[test]
    fn a_refusal_or_an_answer_that_does_not_read_is_one_fault() {
        for (rest, line, message) in [
            ("    refusal: Not why.\n\n    answer: So.\n", 6, NOT_REFUSAL),
            (
                "    Refusal:\n    > Not why.\n\n    answer: So.\n",
                6,
                NOT_REFUSAL,
            ),
            (
                "    refusals:\n    > Not why.\n\n    answer: So.\n",
                6,
                NOT_REFUSAL,
            ),
            ("    refusal:\n\n    answer: So.\n", 6, NO_REFUSED_WORDS),
            ("    refusal:\n    >\n\n    Words.\n", 6, NO_REFUSED_WORDS),
            ("    refusal:\n    > Not why.\n", 6, NO_ANSWER),
            (
                "    refusal:\n    > Not why.\n    answer: So.\n",
                6,
                NO_ANSWER,
            ),
            ("    refusal:\n    > Not why.\n\n    Words.\n", 6, NO_ANSWER),
            (
                "    refusal:\n    > Not why.\n\nanswer: So.\n",
                6,
                NO_ANSWER,
            ),
            (
                "    refusal:\n    > Not why.\n\n    Answer: So.\n",
                9,
                NOT_ANSWER,
            ),
            (
                "    refusal:\n    > Not why.\n\n    answer:\n",
                9,
                EMPTY_ANSWER,
            ),
            ("    answer: So.\n", 6, NO_REFUSAL),
            ("    Answers: So.\n", 6, NO_REFUSAL),
        ] {
            let page = read(&below(rest));
            let found: Vec<_> = page
                .faults
                .iter()
                .map(|f| (f.line, f.check, &*f.message))
                .collect();
            assert_eq!(found, [(line, ANSWER, message)], "{rest}");
            assert_each_fault_has_its_claim(&page, rest);
            let claim = &page.claims[0];
            assert!(
                claim.broken && claim.anchors.len() == 1 && claim.answers.is_empty(),
                "{rest}"
            );
        }
    }

    #[test]
    fn a_refusal_with_no_cite_line_above_it_is_a_fault() {
        for rest in ["", "\n    cite: x/y\n    > W.\n"] {
            let text =
                format!("It fell.[^a]\n\n[^a]: refusal:\n    > R.\n\n    answer: A.\n{rest}");
            let page = read(&text);
            let found: Vec<_> = page.faults.iter().map(|f| (f.line, &*f.message)).collect();
            assert_eq!(found, [(3, NO_CITE)], "{text}");
            assert!(
                page.claims[0].broken && page.claims[0].answers.is_empty(),
                "{text}"
            );
        }
    }

    #[test]
    fn a_refusal_below_a_broken_cite_line_is_never_given_to_another_node() {
        for cite in [
            "cite: z\n    > W.",
            "cite: z/w",
            "<!-- cite: z -->\n    > W.",
        ] {
            let page = read(&below(&format!(
                "    {cite}\n\n    refusal:\n    > R.\n\n    answer: A.\n"
            )));
            assert_eq!(page.faults.len(), 1, "{cite}: {:?}", page.faults);
            assert!(
                page.claims[0].broken && page.claims[0].answers.is_empty(),
                "{cite}"
            );
        }
    }

    #[test]
    fn a_plain_note_may_start_with_the_same_words() {
        for note in [
            "answer: yes.",
            "Refusal: the clerk sent none.",
            "refusal: none.\n\n    answer: none.",
        ] {
            let page = read(&format!("It fell.[^a]\n\n[^a]: {note}\n"));
            assert_eq!((page.claims.len(), page.faults.len()), (0, 0), "{note}");
        }
    }

    #[test]
    fn what_an_answer_holds_is_not_passed_over() {
        let page = read(&below(
            "    refusal:\n    > R.\n\n    answer: See [@key].\n",
        ));
        assert_eq!(page.not_built, [(9, REFERENCE)]);
    }

    #[test]
    fn a_block_between_two_rules_is_prose() {
        let text = "One.\n\n---\n<!-- cite: a/b -->\n> Words.\n\n---\n\nTwo.\n";
        assert_eq!(anchors(text), [anchor(4, "a/b", None, "Words.")]);
        assert_eq!(
            anchors(&format!("\n{}", &text[6..])),
            [anchor(3, "a/b", None, "Words.")]
        );
    }

    #[test]
    fn the_keys_of_frontmatter_are_parts() {
        let parts = read("---\ntitle: x\n\nlimits:\n---\n\n# One\n").parts;
        let found: Vec<_> = parts
            .iter()
            .map(|part| {
                (
                    part.line,
                    part.name.as_str(),
                    part.is_section,
                    part.is_empty,
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                (2, "title", false, false),
                (4, "limits", false, true),
                (7, "One", true, true)
            ]
        );
        assert!(read("---\n---\n\nx\n").parts.is_empty());
        assert!(read("---\na: [\n---\n\nx\n").parts.is_empty());
    }

    #[test]
    fn a_footnote_supports_the_sentence_that_its_marker_ends() {
        let text = format!("First. The *second*\nholds `x`.[^A] Third.\n\n{WORDS}");
        assert_eq!(
            claims(&text),
            [claim(2, "The second holds x.", "a", &["x/y"])]
        );
        assert_eq!(
            anchors(&text),
            [anchor(4, "x/y", Some("open"), "One\ntwo.")]
        );
    }

    #[test]
    fn a_marker_inside_a_sentence_supports_the_words_before_it() {
        let text = format!(
            "It fell. It rose[^a] and fell.[^b]\n\n{WORDS}\n[^b]: cite: z/w\n    > Three.\n"
        );
        assert_eq!(
            claims(&text),
            [
                claim(1, "It rose", "a", &["x/y"]),
                claim(1, "It rose and fell.", "b", &["z/w"])
            ]
        );
    }

    #[test]
    fn markers_side_by_side_support_one_sentence() {
        let text = format!(
            "One.[^n][^a] [^b][^a]\n\n{WORDS}\n[^b]: cite: z/w\n    > Three.\n\n[^n]: A note.\n"
        );
        assert_eq!(claims(&text), [claim(1, "One.", "a", &["x/y", "z/w"])]);
    }

    #[test]
    fn two_sentences_may_share_a_footnote() {
        let text = format!("One.[^a] Two.[^a]\n\n{WORDS}");
        assert_eq!(
            claims(&text),
            [
                claim(1, "One.", "a", &["x/y"]),
                claim(1, "Two.", "a", &["x/y"])
            ]
        );
    }

    #[test]
    fn a_footnote_may_hold_two_anchors_and_other_words() {
        let text = format!(
            "- One.[^a]\n\n{WORDS}\n    The log agrees.\n\n    cite: z/w\n    > Three.\n\n    <!-- cite: q/r -->\n    > Four.\n"
        );
        assert_eq!(
            claims(&text),
            [claim(1, "One.", "a", &["x/y", "z/w", "q/r"])]
        );
        let lines: Vec<usize> = anchors(&text).iter().map(|anchor| anchor.line).collect();
        assert_eq!(lines, [3, 9, 12]);
    }

    #[test]
    fn a_note_with_no_anchor_is_prose() {
        assert_eq!(
            read("One.[^n]\n\n[^n]: See p. 4.\n\n[^m]: Unused.\n"),
            Page::default()
        );
        let text = format!("One.[^n]\n\n[^n]: It fell.[^a]\n\n{WORDS}");
        assert_eq!(claims(&text), [claim(3, "It fell.", "a", &["x/y"])]);
        let code = "One.[^n]\n\n[^n]: Write this:\n\n        cite: a/b\n";
        assert_eq!(read(code), Page::default());
    }

    #[test]
    fn a_footnote_with_a_fault_breaks_its_claim() {
        for (note, line, check) in [
            ("[^a]: cite: x/y\n", 3, NO_QUOTE),
            ("[^a]: cite: x/y\n> not indented\n", 3, NO_QUOTE),
            ("[^a]: cite: x\n    > words\n", 3, UNREADABLE),
            ("[^a]: Cites: x/y\n    > words\n", 3, UNREADABLE),
            ("[^a]: A note.\n    cite: x/y\n    > words\n", 4, UNREADABLE),
            ("[^a]: - cite: x/y\n      > words\n", 3, UNREADABLE),
            ("[^a]: <!-- cite: x -->\n    > words\n", 3, UNREADABLE),
        ] {
            let text = format!("One.[^a]\n\n{note}");
            assert_eq!(faults(&text), [(line, check)], "{note}");
            assert_eq!(read(&text).claims.len(), 1, "{note}");
        }
        // The anchor that reads is still checked.
        let page = read(&format!("One.[^a]\n\n{WORDS}\n    cite: z\n"));
        assert_eq!(page.claims.len(), 1);
        assert!(page.claims[0].broken && page.claims[0].anchors.len() == 1);
    }

    #[test]
    fn a_marker_and_a_footnote_need_each_other() {
        assert_eq!(faults("One.[^no] Two.\n"), [(1, NO_DEFINITION)]);
        assert_eq!(
            read("Code `[^no]`, \\[^no], and [^ no].\n"),
            Page::default()
        );
        assert_eq!(faults(&format!("One.\n\n{WORDS}")), [(3, NO_MARKER)]);
        let page = read(&format!("One.[^no][^a]\n\n{WORDS}"));
        assert_eq!(page.claims.len(), 1);
        assert!(page.claims[0].broken && page.claims[0].text == "One.");
    }

    #[test]
    fn a_second_footnote_with_the_same_label_is_a_fault() {
        for first in [WORDS, "[^A]: A note.\n"] {
            let page = read(&format!("One.[^a]\n\n{first}\n{WORDS}"));
            let found: Vec<&str> = page.faults.iter().map(|fault| fault.check).collect();
            assert_eq!(found, [REPEATED_LABEL], "{first}");
        }
    }

    #[test]
    fn a_marker_with_no_sentence_before_it_is_a_fault() {
        let page = read(&format!("[^a] One.\n\n{WORDS}"));
        assert_eq!(page.faults[0].check, NO_SENTENCE);
        assert!(page.claims.len() == 1 && page.claims[0].broken);
    }

    #[test]
    fn a_cite_line_in_the_prose_is_a_fault() {
        assert_eq!(
            faults("One.\n\ncite: x/y [open]\n> words\n"),
            [(3, NO_FOOTNOTE)]
        );
        assert_eq!(faults("One.^[cite: x/y] Two.\n"), [(1, NO_FOOTNOTE)]);
        assert_eq!(read("Cite: the statute, in full.\n"), Page::default());
    }

    #[test]
    fn a_sentence_starts_after_the_one_before_it() {
        for (prose, last) in [
            ("One. Two.", "Two."),
            ("Is it? \"Yes.\" So", "So"),
            ("He said (at last.) Then", "Then"),
            (
                "The U.S. Census of J. Smith counts $3.5 million.",
                "The U.S. Census of J. Smith counts $3.5 million.",
            ),
            ("See p. 94 e.g. here", "See p. 94 e.g. here"),
            ("It was 1954. The gage moved", "The gage moved"),
            ("Été. Élan … fin!", "Élan … fin!"),
            ("", ""),
        ] {
            assert_eq!(last_sentence(prose, &[]), last);
        }
    }
}
