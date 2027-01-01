//! Reads the anchors of a Markdown manuscript (RFC-0001, section 2).
//!
//! Only the form in the flow is read: a cite line, then a blockquote of the node's words. The other forms are found
//! and named, so that a check never passes over one in silence.

use pulldown_cmark::{Event, OffsetIter, Options, Parser, Tag, TagEnd};

/// One anchor: a node, and the words quoted from it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Anchor {
    /// The line of the cite line, from 1.
    pub line: usize,
    /// `<class>/<name>`, without `.yml`.
    pub node: String,
    pub tag: Option<String>,
    /// The quoted words as written, without the blockquote's markers.
    pub span: String,
}

/// A fault in an anchor's form.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Fault {
    pub line: usize,
    pub check: &'static str,
    pub message: &'static str,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Page {
    pub anchors: Vec<Anchor>,
    pub faults: Vec<Fault>,
    /// A form that tsom does not read yet: its line, and what it is.
    pub not_built: Vec<(usize, &'static str)>,
}

const UNREADABLE: &str = "anchor-unreadable";
const NO_QUOTE: &str = "anchor-no-quote";

pub(crate) fn read(text: &str) -> Page {
    let options = Options::ENABLE_FOOTNOTES | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let mut events = Parser::new_ext(text, options).into_offset_iter().peekable();
    let mut page = Page::default();
    // Text in a code block or in the frontmatter is not prose.
    let mut not_prose = false;
    while let Some((event, range)) = events.next() {
        let line = line_of(text, range.start);
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::MetadataBlock(_)) => not_prose = true,
            Event::End(TagEnd::CodeBlock | TagEnd::MetadataBlock(_)) => not_prose = false,
            Event::Start(Tag::HtmlBlock) => {
                let html = &text[range];
                let Some(at) = find_cite_line(html) else {
                    continue;
                };
                let line = line + line_of(html, at) - 1;
                let Some((node, tag)) = read_cite_line(html) else {
                    page.faults.push(unreadable(line));
                    continue;
                };
                skip_to(&mut events, TagEnd::HtmlBlock);
                let quote = events
                    .next_if(|(event, _)| matches!(event, Event::Start(Tag::BlockQuote(_))))
                    .map(|(_, range)| {
                        skip_quote(&mut events);
                        unquote(&text[range])
                    })
                    .filter(|span| !span.is_empty());
                match quote {
                    Some(span) => page.anchors.push(Anchor {
                        line,
                        node,
                        tag,
                        span,
                    }),
                    None => page.faults.push(Fault {
                        line,
                        check: NO_QUOTE,
                        message: "no blockquote follows this cite line, so the anchor quotes nothing",
                    }),
                }
            }
            // A comment inside a paragraph. A cite line stands on a line of its own.
            Event::InlineHtml(html) if find_cite_line(&html).is_some() => {
                page.faults.push(unreadable(line));
            }
            Event::Start(Tag::FootnoteDefinition(_)) => {
                let body = text[range]
                    .split_once("]:")
                    .map_or("", |(_, body)| body.trim_start());
                if body.starts_with("cite:") || body.starts_with("source:") {
                    page.not_built.push((line, "an anchor in a footnote"));
                }
            }
            Event::Text(_) if !not_prose && is_reference(text, range.start, range.end) => {
                page.not_built.push((line, "a reference to a source"));
            }
            _ => {}
        }
    }
    page
}

type Events<'a> = std::iter::Peekable<OffsetIter<'a>>;

fn skip_to(events: &mut Events, end: TagEnd) {
    for (event, _) in events.by_ref() {
        if event == Event::End(end) {
            return;
        }
    }
}

/// Passes over the rest of a blockquote. One may hold another.
fn skip_quote(events: &mut Events) {
    let mut depth = 1;
    for (event, _) in events.by_ref() {
        match event {
            Event::Start(Tag::BlockQuote(_)) => depth += 1,
            Event::End(TagEnd::BlockQuote(_)) => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return;
        }
    }
}

fn unreadable(line: usize) -> Fault {
    Fault {
        line,
        check: UNREADABLE,
        message: "this cite line does not read. Write `<!-- cite: <class>/<name> [<tag>] -->` on a line of its own",
    }
}

fn line_of(text: &str, at: usize) -> usize {
    text[..at].matches('\n').count() + 1
}

/// Where a comment that means to be a cite line starts.
fn find_cite_line(html: &str) -> Option<usize> {
    html.match_indices("<!--").map(|(at, _)| at).find(|at| {
        let body = html[at + 4..].trim_start();
        body.get(..4)
            .is_some_and(|word| word.eq_ignore_ascii_case("cite"))
            && body[4..].trim_start().starts_with(':')
    })
}

/// The node and the tag of a cite line that is the whole of `html`.
fn read_cite_line(html: &str) -> Option<(String, Option<String>)> {
    let body = html
        .trim()
        .strip_prefix("<!--")?
        .strip_suffix("-->")?
        .trim()
        .strip_prefix("cite:")?
        .trim();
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
    (is_word(class) && is_word(name) && tag.is_none_or(is_word))
        .then(|| (node.to_owned(), tag.map(str::to_owned)))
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

/// Whether the text at `start..end` holds Pandoc's `[@key]`. The parser may split it after the bracket.
fn is_reference(text: &str, start: usize, end: usize) -> bool {
    let from = start - usize::from(text[..start].ends_with('['));
    text[from..end]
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

    fn faults(text: &str) -> Vec<(usize, &'static str)> {
        let page = read(text);
        assert!(page.anchors.is_empty(), "{text}: {:?}", page.anchors);
        page.faults.iter().map(|f| (f.line, f.check)).collect()
    }

    #[test]
    fn a_cite_line_and_its_blockquote_are_an_anchor() {
        let text = "---\ntitle: One\n---\n\nProse.\n\n<!-- cite: actor/assembly.yml [inference] -->\n> It **sets** the\n> framework — \"all\" of it.\n\nMore.\n\n<!-- cite: actor/county -->\n> Two.\n";
        let page = read(text);
        assert_eq!(
            page.anchors,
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
        assert!(page.faults.is_empty() && page.not_built.is_empty());
    }

    #[test]
    fn a_quote_keeps_its_paragraphs_lists_and_inner_quotes() {
        let page = read("<!-- cite: a/b -->\n> One.\n>\n> - two\n> > three\n\n> Another quote.\n");
        assert_eq!(
            page.anchors,
            [anchor(1, "a/b", None, "One.\n\n- two\n> three")]
        );
    }

    #[test]
    fn an_anchor_in_a_list_is_read() {
        let page = read("- item\n\n  <!-- cite: a/b -->\n  > One\n  > two.\n");
        assert_eq!(page.anchors, [anchor(3, "a/b", None, "One\ntwo.")]);
    }

    #[test]
    fn windows_line_ends_are_read() {
        let page = read("x\r\n\r\n<!-- cite: a/b [open] -->\r\n> One\r\n> two.\r\n");
        assert_eq!(page.anchors, [anchor(3, "a/b", Some("open"), "One\ntwo.")]);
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
        let page = read("    ```\n\n<!-- cite: a/b -->\n> words\n");
        assert_eq!(page.anchors, [anchor(3, "a/b", None, "words")]);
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
        let text = "A claim.[^a]\n\nAnother [@acfr-2025, p. 94].\n\n[^a]: cite: a/b [open]\n    > words\n\n[^n]: A note.\n";
        assert_eq!(
            read(text).not_built,
            [
                (3, "a reference to a source"),
                (5, "an anchor in a footnote")
            ]
        );
        assert_eq!(read("Mail a [@ sign](x) or a@b.c.\n"), Page::default());
    }
}
