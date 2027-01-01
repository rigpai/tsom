//! The parts of a document that a destination can require: its sections and its keys (RFC-0001, section 7).

use std::ops::Range;

use pulldown_cmark::{Event, HeadingLevel, Tag, TagEnd};

/// A section of a Markdown file, or a key of a YAML document or of a file's frontmatter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Part {
    pub line: usize,
    /// The key, or the heading's words.
    pub name: String,
    pub is_section: bool,
    pub is_empty: bool,
}

impl Part {
    /// Whether `required` names this part. A heading may have any capitals. A key is exact, as it is in YAML.
    pub fn is(&self, required: &str) -> bool {
        self.name == required
            || self.is_section && self.name.to_lowercase() == required.to_lowercase()
    }
}

/// The sections of a Markdown file. A section ends at the next heading of its level, or of a level above it.
pub(crate) fn sections(text: &str, events: &[(Event, Range<usize>)]) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    // The sections that the text is in now: where each is in `parts`, and its level.
    let mut open: Vec<(usize, HeadingLevel)> = Vec::new();
    let mut heading = None;
    // A heading in a quote is the quote's, and a footnote belongs to no section.
    let (mut quotes, mut notes) = (0, 0);
    for (event, range) in events {
        match event {
            Event::Start(Tag::BlockQuote(_)) => quotes += 1,
            Event::End(TagEnd::BlockQuote(_)) => quotes -= 1,
            Event::Start(Tag::FootnoteDefinition(_)) => notes += 1,
            Event::End(TagEnd::FootnoteDefinition) => notes -= 1,
            _ if notes > 0 => {}
            Event::Start(Tag::Heading { level, .. }) if quotes == 0 => {
                open.retain(|(_, above)| above < level);
                heading = Some((*level, String::new()));
                parts.push(Part {
                    line: text[..range.start].matches('\n').count() + 1,
                    name: String::new(),
                    is_section: true,
                    is_empty: true,
                });
            }
            Event::End(TagEnd::Heading(_)) => {
                if let (Some((level, words)), Some(part)) = (heading.take(), parts.last_mut()) {
                    part.name = words.split_whitespace().collect::<Vec<_>>().join(" ");
                    open.push((parts.len() - 1, level));
                }
            }
            Event::Text(words) | Event::Code(words) => match &mut heading {
                Some((_, name)) => name.push_str(words),
                None if !words.trim().is_empty() => fill(&mut parts, &open),
                None => {}
            },
            Event::SoftBreak | Event::HardBreak => {
                if let Some((_, name)) = &mut heading {
                    name.push(' ');
                }
            }
            Event::Start(Tag::HtmlBlock) if !is_comment(&text[range.clone()]) => {
                fill(&mut parts, &open);
            }
            _ => {}
        }
    }
    parts
}

fn fill(parts: &mut [Part], open: &[(usize, HeadingLevel)]) {
    for (at, _) in open {
        parts[*at].is_empty = false;
    }
}

/// Whether the HTML is only comments.
fn is_comment(mut html: &str) -> bool {
    loop {
        html = html.trim_start();
        if html.is_empty() {
            return true;
        }
        let Some(comment) = html.strip_prefix("<!--") else {
            return false;
        };
        html = comment.split_once("-->").map_or("", |(_, rest)| rest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each section of the text: its line, its words, and whether it is empty.
    fn read(text: &str) -> Vec<(usize, String, bool)> {
        let parts = crate::anchor::read(text).parts;
        assert!(parts.iter().all(|part| part.is_section));
        parts
            .into_iter()
            .map(|part| (part.line, part.name, part.is_empty))
            .collect()
    }

    #[test]
    fn a_section_holds_the_sections_below_it() {
        let text = "# One\n\n## *What* this\n\n### Deep\n\nWords.\n\n## `Two`[^a]\n\nLast\n====\n\n[^a]: A note.\n";
        assert_eq!(
            read(text),
            [
                (1, "One".to_owned(), false),
                (3, "What this".to_owned(), false),
                (5, "Deep".to_owned(), false),
                (9, "Two".to_owned(), true),
                (11, "Last".to_owned(), true),
            ]
        );
    }

    #[test]
    fn a_section_with_no_words_is_empty() {
        for (body, is_empty) in [
            ("", true),
            ("### Only a heading\n", true),
            ("## Next\n\nWords.\n", true),
            ("# Above\n\nWords.\n", true),
            ("### Below\n\nWords.\n", false),
            ("<!-- Write this. -->\n", true),
            ("<!-- One\n\ntwo -->\n<!-- three -->\n", true),
            ("[^a]: A note.\n", true),
            ("---\n", true),
            ("Words.\n", false),
            ("- item\n", false),
            ("> ## Quoted\n", false),
            ("```\ncode\n```\n", false),
            ("<table><tr><td>1</td></tr></table>\n", false),
            ("<!-- x --> <b>y</b>\n", false),
            ("<!-- cite: a/b -->\n> Words.\n", false),
        ] {
            let parts = read(&format!("## Limits\n\n{body}"));
            assert_eq!(parts[0], (1, "Limits".to_owned(), is_empty), "{body}");
        }
    }

    #[test]
    fn a_heading_in_a_quote_or_in_code_is_no_section() {
        assert!(read("> ## Limits\n\n```\n## Limits\n```\n").is_empty());
    }

    #[test]
    fn capitals_count_in_a_key_and_not_in_a_heading() {
        let part = |is_section| Part {
            line: 1,
            name: "Limits".to_owned(),
            is_section,
            is_empty: false,
        };
        assert!(part(true).is("limits") && part(false).is("Limits"));
        assert!(!part(false).is("limits") && !part(true).is("limit"));
    }
}
