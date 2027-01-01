//! What the corpus holds around an anchor's words, for a person to read (RFC-0001, section 8).
//!
//! This is no check. yidam says whether the words are in the node.

use std::path::Path;

use serde::Serialize;

use crate::anchor::flatten;
use crate::{Error, yaml, yidam};

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Evidence {
    pub node: String,
    /// The node's own name for itself.
    pub label: Option<String>,
    /// The node's paragraph that holds the words. `None` when none does.
    pub passage: Option<String>,
    /// The catalog entries that the node names, which may be more than the passage rests on.
    pub sources: Vec<String>,
}

/// Reads `node` through the corpus's yidam.
///
/// # Errors
///
/// Returns an error when there is no yidam, or when it does not give the node.
pub fn evidence(root: &Path, node: &str, span: &str) -> Result<Evidence, Error> {
    let binary = yidam::find(root)?;
    let shown = yidam::show(&binary, root, node)?;
    let claims = yidam::claims(&binary, root, node)?;
    let mut sources = Vec::new();
    for source in claims.claims.into_iter().flat_map(|claim| claim.sources) {
        let name = source.strip_prefix(".yidam/catalog/").unwrap_or(&source);
        let name = name.strip_suffix(".md").unwrap_or(name).to_owned();
        if !sources.contains(&name) {
            sources.push(name);
        }
    }
    Ok(Evidence {
        node: node.to_owned(),
        label: shown.label,
        passage: passage(&shown.content, span),
        sources,
    })
}

fn passage(content: &str, span: &str) -> Option<String> {
    let span = flatten(span);
    yaml::texts(content).iter().find_map(|text| {
        let text = text.replace("\r\n", "\n");
        let mut paragraphs = Vec::new();
        for line in text.lines() {
            if line.trim().is_empty() || paragraphs.is_empty() {
                paragraphs.push(String::new());
            }
            if let Some(paragraph) = paragraphs.last_mut() {
                paragraph.push_str(line);
                paragraph.push('\n');
            }
        }
        let found = paragraphs
            .iter()
            .find(|paragraph| flatten(paragraph).contains(&span))?;
        Some(found.trim().to_owned())
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_passage_is_the_paragraph_that_holds_the_words() {
        let content = "class: gage\ndescription: |\n  One.\n\n  The gage\n  was moved. It reads\n  in feet.\n\n  Three.\nproperties:\n  list:\n    - note: 'It''s steel. Really.'\n";
        for (span, passage) in [
            (
                "was\nmoved.",
                Some("The gage\nwas moved. It reads\nin feet."),
            ),
            ("It's steel.", Some("It's steel. Really.")),
            ("One. The gage", None),
            ("Nowhere.", None),
        ] {
            assert_eq!(super::passage(content, span).as_deref(), passage, "{span}");
        }
        assert_eq!(super::passage("a: [", "a"), None);
    }
}
