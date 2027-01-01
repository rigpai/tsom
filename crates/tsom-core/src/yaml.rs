//! Reads the claims of a YAML document, and the citations they rest on (RFC-0001, section 4).

use std::fmt;

use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_saphyr::{DuplicateKeyPolicy, MergeKeyPolicy, NonFiniteFloatPolicy, Options, Spanned};

use crate::anchor::{Anchor, Answer, Claim, NO_QUOTE, Page, UNREADABLE, flatten};
use crate::manifest::Reach;
use crate::parts::Part;

const NOT_YAML: &str = "yaml-unreadable";
const NO_CLAIM: &str = "claim-missing";
const CLAIM: &str = "claim-unreadable";
const NO_CITES: &str = "claim-no-cites";
const ANSWER: &str = "answer-unreadable";

pub(crate) fn read(text: &str) -> Page {
    let mut page = Page::default();
    match serde_saphyr::from_str_with_options::<Spanned<Value>>(text, options()) {
        Ok(document) => match document.value {
            Value::Map(map) => {
                read_document(&mut page, &map);
                page.parts = map.parts();
            }
            Value::Null => page.broken_claim(1, NO_CLAIM, STATES_NONE),
            _ => page.broken_claim(
                line(&document),
                NOT_YAML,
                "this file is not a set of keys, so it states no claim",
            ),
        },
        Err(error) => {
            let line = error.location().map_or(1, |at| to_line(at.line()));
            page.broken_claim(
                line,
                NOT_YAML,
                format!("this file does not read as one YAML document: {error}"),
            );
        }
    }
    page
}

/// The keys of a Markdown file's frontmatter. Frontmatter that does not read has none.
pub(crate) fn keys(text: &str) -> Vec<Part> {
    match serde_saphyr::from_str_with_options::<Spanned<Value>>(text, options()) {
        Ok(Spanned {
            value: Value::Map(map),
            ..
        }) => map.parts(),
        _ => Vec::new(),
    }
}

const STATES_NONE: &str = "this file states no claim. It needs `claim` and `cites`, or a list of `claims`. If it is not a part of the manuscript, leave it out of the work in tsom.toml";

/// How yidam reads every document, so that both read the same words.
///
/// yidam also lifts the caps on a document's size. tsom keeps them. A file past a cap is a fault, and is not skipped.
fn options() -> Options {
    let mut options = Options::default();
    options.leading_zero_numbers_as_strings = true;
    options.allow_numeric_underscores = false;
    options.lowercase_radix_prefixes_only = true;
    options.reject_tagged_field_names = false;
    options.strict_booleans = true;
    options.emit_comments = false;
    options.duplicate_keys = DuplicateKeyPolicy::Error;
    options.merge_keys = MergeKeyPolicy::AsOrdinary;
    options.non_finite_float_policy = NonFiniteFloatPolicy::PassThrough;
    options.ignore_binary_tag_for_string = true;
    options.with_snippet = false;
    options
}

fn read_document(page: &mut Page, map: &Map) {
    let reach = read_reach(page, map);
    let older = |map: &Map| {
        ["assertion", "rests_on"].into_iter().find_map(|key| {
            let (line, value) = map.get(key)?;
            // The ledger has a `rests_on` of its own, which is a word.
            (key == "assertion" || matches!(value, Value::List(_))).then_some(line)
        })
    };
    let first_claim = page.claims.len();
    match (map.get("claim"), map.get("claims")) {
        (Some(_), Some((line, _))) => page.broken_claim(
            line,
            CLAIM,
            "this file has both `claim` and `claims`. Put every claim in the list",
        ),
        (None, None) => match older(map) {
            Some(line) => page.not_built.push((line, OLDER)),
            None => page.broken_claim(1, NO_CLAIM, STATES_NONE),
        },
        (Some(_), None) => match older(map).filter(|_| map.get("cites").is_none()) {
            Some(line) => page.not_built.push((line, OLDER)),
            None => read_claim(page, map, "claim", 1),
        },
        (None, Some((_, Value::List(list)))) if !list.is_empty() => {
            for key in ["cites", "answers"] {
                if let Some((line, _)) = map.get(key) {
                    page.broken_claim(
                        line,
                        CLAIM,
                        format!("`{key}` stands outside the list of claims. Move it into the claim it belongs to"),
                    );
                }
            }
            for entry in list {
                let at = line(entry);
                match &entry.value {
                    Value::Map(map) => read_claim(page, map, "text", at),
                    _ => page.broken_claim(
                        at,
                        CLAIM,
                        "this claim is not a set of keys. It needs `text` and `cites`",
                    ),
                }
            }
        }
        (None, Some((line, _))) => {
            page.broken_claim(line, CLAIM, "`claims` is not a list that holds a claim")
        }
    }
    for claim in &mut page.claims[first_claim..] {
        claim.reach = claim.reach.max(reach);
    }
}

const OLDER: &str = "an older form of a claim (`assertion`, `rests_on` or `quote`)";

/// Reads one claim. `words` is the key that holds its text, and `start` is the line where it starts.
fn read_claim(page: &mut Page, map: &Map, words: &'static str, start: usize) {
    let mut claim = Claim {
        line: map.get(words).map_or(start, |(line, _)| line),
        ..Claim::default()
    };
    match map.text(words) {
        Some(text) => claim.text = flatten(text),
        None => page.break_claim(
            &mut claim,
            CLAIM,
            format!("this claim has no words. `{words}` holds them, as text"),
        ),
    }
    match map.get("cites") {
        Some((_, Value::List(list))) => {
            for entry in list {
                read_citation(page, &mut claim, entry);
            }
        }
        Some((line, _)) => page.break_at(&mut claim, line, NO_CITES, "`cites` is not a list"),
        None => page.break_claim(
            &mut claim,
            NO_CITES,
            "this claim has no `cites`. When it rests on nothing, write `cites: []`",
        ),
    }
    match map.get("answers") {
        Some((_, Value::List(list))) => {
            for entry in list {
                read_answer(page, &mut claim, entry);
            }
        }
        Some((line, _)) => page.break_at(&mut claim, line, ANSWER, "`answers` is not a list"),
        None => {}
    }
    page.claims.push(claim);
}

fn read_citation(page: &mut Page, claim: &mut Claim, entry: &Spanned<Value>) {
    let empty = Map::default();
    let map = entry.value.as_map().unwrap_or(&empty);
    let line = map
        .get("node")
        .map_or_else(|| line(entry), |(line, _)| line);
    let Some(node) = map.text("node") else {
        page.break_at(
            claim,
            line,
            UNREADABLE,
            "this citation has no `node`. It is `<class>/<name>`, as text",
        );
        return;
    };
    let tag = map.text("tag");
    if let (Some((line, _)), None) = (map.get("tag"), tag) {
        page.break_at(claim, line, UNREADABLE, "this `tag` is not a word");
        return;
    }
    let Some(span) = map.text("span") else {
        if map.get("quote").is_some() {
            page.not_built.push((line, OLDER));
        } else {
            page.break_at(
                claim,
                line,
                NO_QUOTE,
                "this citation has no `span`, so it quotes nothing",
            );
        }
        return;
    };
    let node = node.trim();
    claim.anchors.push(Anchor {
        line,
        node: node.strip_suffix(".yml").unwrap_or(node).to_owned(),
        tag: tag.map(|tag| tag.trim().to_owned()),
        span: span.trim().to_owned(),
    });
}

fn read_answer(page: &mut Page, claim: &mut Claim, entry: &Spanned<Value>) {
    let empty = Map::default();
    let map = entry.value.as_map().unwrap_or(&empty);
    let line = map
        .get("node")
        .map_or_else(|| line(entry), |(line, _)| line);
    let (Some(node), Some(refusal), Some(answer)) =
        (map.text("node"), map.text("refusal"), map.text("answer"))
    else {
        page.break_at(
            claim,
            line,
            ANSWER,
            "this answer needs `node`, `refusal` and `answer`, each as text",
        );
        return;
    };
    let node = node.trim();
    claim.answers.push(Answer {
        line,
        node: node.strip_suffix(".yml").unwrap_or(node).to_owned(),
        refusal: refusal.trim().to_owned(),
        answer: answer.trim().to_owned(),
    });
}

/// The reach that the document declares. With none, the destinations' stands alone.
fn read_reach(page: &mut Page, map: &Map) -> Reach {
    let Some((line, _)) = map.get("reach") else {
        return Reach::default();
    };
    match map.text("reach").map(str::trim) {
        Some("internal") => Reach::Internal,
        Some("attributed") => Reach::Attributed,
        Some("public") => Reach::Public,
        _ => {
            page.broken_claim(line, CLAIM, "`reach` is public, attributed or internal");
            Reach::default()
        }
    }
}

/// A YAML value. Each part of it knows its line.
#[derive(Debug)]
enum Value {
    Null,
    Text(String),
    /// A number or a boolean. tsom reads none.
    Other,
    List(Vec<Spanned<Self>>),
    Map(Map),
}

impl Value {
    const fn as_map(&self) -> Option<&Map> {
        match self {
            Self::Map(map) => Some(map),
            _ => None,
        }
    }
}

impl Value {
    /// Whether no value is in it, at any depth.
    fn is_empty(&self) -> bool {
        match self {
            Self::Null => true,
            Self::Text(text) => text.trim().is_empty(),
            Self::Other => false,
            Self::List(list) => list.iter().all(|item| item.value.is_empty()),
            Self::Map(map) => map.0.iter().all(|(_, item)| item.value.is_empty()),
        }
    }
}

#[derive(Debug, Default)]
struct Map(Vec<(Spanned<String>, Spanned<Value>)>);

impl Map {
    /// The line of `key`, and its value. A key with nothing after it is not there.
    fn get(&self, key: &str) -> Option<(usize, &Value)> {
        self.0
            .iter()
            .find(|(name, value)| name.value == key && !matches!(value.value, Value::Null))
            .map(|(name, value)| (line(name), &value.value))
    }

    fn parts(&self) -> Vec<Part> {
        self.0
            .iter()
            .map(|(name, value)| Part {
                line: line(name),
                name: name.value.clone(),
                is_section: false,
                is_empty: value.value.is_empty(),
            })
            .collect()
    }

    /// The words after `key`, when there are any.
    fn text(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some((_, Value::Text(text))) if !text.trim().is_empty() => Some(text),
            _ => None,
        }
    }
}

fn line<T>(value: &Spanned<T>) -> usize {
    to_line(value.referenced.line())
}

fn to_line(line: u64) -> usize {
    usize::try_from(line).unwrap_or(usize::MAX).max(1)
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(ValueVisitor)
    }
}

struct ValueVisitor;

impl<'de> Visitor<'de> for ValueVisitor {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a YAML value")
    }

    fn visit_str<E: Error>(self, text: &str) -> Result<Value, E> {
        Ok(Value::Text(text.to_owned()))
    }

    fn visit_bool<E: Error>(self, _: bool) -> Result<Value, E> {
        Ok(Value::Other)
    }

    fn visit_i64<E: Error>(self, _: i64) -> Result<Value, E> {
        Ok(Value::Other)
    }

    fn visit_u64<E: Error>(self, _: u64) -> Result<Value, E> {
        Ok(Value::Other)
    }

    fn visit_i128<E: Error>(self, _: i128) -> Result<Value, E> {
        Ok(Value::Other)
    }

    fn visit_u128<E: Error>(self, _: u128) -> Result<Value, E> {
        Ok(Value::Other)
    }

    fn visit_f64<E: Error>(self, _: f64) -> Result<Value, E> {
        Ok(Value::Other)
    }

    fn visit_unit<E: Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_none<E: Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        Value::deserialize(deserializer)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Value, A::Error> {
        let mut list = Vec::new();
        while let Some(item) = items.next_element()? {
            list.push(item);
        }
        Ok(Value::List(list))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Value, A::Error> {
        let mut map = Map::default();
        while let Some(entry) = entries.next_entry()? {
            map.0.push(entry);
        }
        Ok(Value::Map(map))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The faults of a document: each line and check.
    fn faults(text: &str) -> Vec<(usize, &'static str)> {
        let page = read(text);
        assert!(page.not_built.is_empty(), "{text}: {page:?}");
        assert!(page.claims.iter().any(|claim| claim.broken), "{text}");
        page.faults
            .iter()
            .map(|fault| (fault.line, fault.check))
            .collect()
    }

    fn claims(text: &str) -> Vec<Claim> {
        let page = read(text);
        assert!(
            page.faults.is_empty() && page.not_built.is_empty(),
            "{text}: {page:?}"
        );
        page.claims
    }

    const CITE: &str = "  - node: a/b\n    span: words\n";

    #[test]
    fn one_claim_is_read_with_its_lines() {
        let text = "id: x\nclaim: >-\n  It fell\n  twice.\nreach: public\ncites:\n  - tag: open\n    node: a/b.yml\n    span: |\n      One\n      two.\n  - node: c/d\n    span: 'Three'\nanswers:\n  - node: a/b\n    refusal: Not why.\n    answer: It says when.\nlimits: 3\n";
        assert_eq!(
            claims(text),
            [Claim {
                line: 2,
                text: "It fell twice.".to_owned(),
                label: None,
                anchors: vec![
                    Anchor {
                        line: 8,
                        node: "a/b".to_owned(),
                        tag: Some("open".to_owned()),
                        span: "One\ntwo.".to_owned(),
                    },
                    Anchor {
                        line: 12,
                        node: "c/d".to_owned(),
                        tag: None,
                        span: "Three".to_owned(),
                    },
                ],
                answers: vec![Answer {
                    line: 15,
                    node: "a/b".to_owned(),
                    refusal: "Not why.".to_owned(),
                    answer: "It says when.".to_owned(),
                }],
                reach: Reach::Public,
                broken: false,
            }]
        );
    }

    #[test]
    fn a_list_of_claims_is_read_and_the_repositorys_keys_are_not() {
        let text = "rests_on: verified\nreach: attributed\nclaims:\n  - text: One.\n    cites:\n      - node: a/b\n        span: words\n  - cites: []\n    text: Two.\n    figure: 2\nlimits: none\n";
        let read: Vec<_> = claims(text)
            .into_iter()
            .map(|claim| (claim.line, claim.text, claim.anchors.len(), claim.reach))
            .collect();
        assert_eq!(
            read,
            [
                (4, "One.".to_owned(), 1, Reach::Attributed),
                (9, "Two.".to_owned(), 0, Reach::Attributed),
            ]
        );
    }

    #[test]
    fn words_are_read_as_yidam_reads_them() {
        let text =
            "claim: no\ncites:\n  - node: a/b\n    span: 00060\n  - node: a/b\n    span: 1_000\n";
        let claims = claims(text);
        assert_eq!(claims[0].text, "no");
        let spans: Vec<&str> = claims[0]
            .anchors
            .iter()
            .map(|anchor| anchor.span.as_str())
            .collect();
        assert_eq!(spans, ["00060", "1_000"]);
    }

    #[test]
    fn a_file_that_states_no_claim_is_a_fault() {
        for (text, line, check) in [
            ("", 1, NO_CLAIM),
            ("# only\n", 1, NO_CLAIM),
            ("examined:\n  - what: x\n", 1, NO_CLAIM),
            ("cites: []\n", 1, NO_CLAIM),
            ("rests_on: verified\n", 1, NO_CLAIM),
            ("- claim: x\n", 1, NOT_YAML),
            ("claim: x\ncites: [\n", 2, NOT_YAML),
            ("claim: x\nclaim: y\n", 2, NOT_YAML),
            ("claim: x\ncites: []\n---\nclaim: y\n", 4, NOT_YAML),
        ] {
            assert_eq!(faults(text), [(line, check)], "{text}");
        }
    }

    #[test]
    fn a_claim_that_does_not_read_is_a_fault() {
        for (text, line, check) in [
            ("a: 1\nclaim: 1954\ncites: []\n", 2, CLAIM),
            ("claims:\n  - cites: []\n", 2, CLAIM),
            ("claims:\n  - claim: x\n    cites: []\n", 2, CLAIM),
            ("claims:\n  - text: ' '\n    cites: []\n", 2, CLAIM),
            ("claims:\n  - words\n", 2, CLAIM),
            ("a: 1\nclaims: []\n", 2, CLAIM),
            ("a: 1\nclaims: words\n", 2, CLAIM),
            ("claim: x\nclaims:\n  - text: y\n", 2, CLAIM),
            ("claims:\n  - text: y\n    cites: []\ncites: []\n", 4, CLAIM),
            (
                "claims:\n  - text: y\n    cites: []\nanswers: []\n",
                4,
                CLAIM,
            ),
            ("claim: x\ncites: []\nreach: everyone\n", 3, CLAIM),
            ("a: 1\nclaim: x\n", 2, NO_CITES),
            ("a: 1\nclaim: x\ncites:\n", 2, NO_CITES),
            ("claim: x\ncites: a/b\n", 2, NO_CITES),
            ("claims:\n  - text: y\n    cite: []\n", 2, NO_CITES),
        ] {
            assert_eq!(faults(text), [(line, check)], "{text}");
        }
    }

    #[test]
    fn a_citation_or_an_answer_that_does_not_read_is_a_fault() {
        for (entry, line, check) in [
            ("  - a/b\n", 5, UNREADABLE),
            ("  - span: words\n", 5, UNREADABLE),
            ("  - node: 4\n    span: words\n", 5, UNREADABLE),
            (
                "  - node: a/b\n    tag: [open]\n    span: words\n",
                6,
                UNREADABLE,
            ),
            ("  - tag: open\n    node: a/b\n", 6, NO_QUOTE),
            ("  - node: a/b\n    span:\n", 5, NO_QUOTE),
            ("  - node: a/b\n    span: 12\n", 5, NO_QUOTE),
            ("answers: words\n", 5, ANSWER),
            ("answers:\n  - words\n", 6, ANSWER),
            (
                "answers:\n  - node: a/b\n    refusal: Not why.\n",
                6,
                ANSWER,
            ),
            ("answers:\n  - node: a/b\n    answer: So.\n", 6, ANSWER),
            (
                "answers:\n  - refusal: Not why.\n    answer: So.\n",
                6,
                ANSWER,
            ),
        ] {
            let text = format!("claim: x\ncites:\n{CITE}{entry}");
            assert_eq!(faults(&text), [(line, check)], "{text}");
            // The citation that reads is still checked.
            assert_eq!(read(&text).claims[0].anchors.len(), 1, "{text}");
        }
    }

    #[test]
    fn each_key_at_the_top_is_a_part() {
        let text = "claim: x\ncites: []\nlimits: ' '\nfigure: 2\nnotes:\n  - ''\n  - a:\nmore:\n  b: [0]\n";
        let parts: Vec<_> = read(text)
            .parts
            .into_iter()
            .map(|part| (part.line, part.name, part.is_empty))
            .collect();
        let part = |line, name: &str, is_empty| (line, name.to_owned(), is_empty);
        assert_eq!(
            parts,
            [
                part(1, "claim", false),
                part(2, "cites", true),
                part(3, "limits", true),
                part(4, "figure", false),
                part(5, "notes", true),
                part(8, "more", false),
            ]
        );
    }

    #[test]
    fn an_older_form_is_named() {
        for (text, line) in [
            ("id: x\nassertion: y\nrests_on: []\n", 2),
            ("id: x\nrests_on:\n  - node: a/b\n", 2),
            ("claim: x\nrests_on:\n  - node: a/b\n", 2),
            ("claim: x\ncites:\n  - node: a/b\n    quote: words\n", 3),
        ] {
            assert_eq!(read(text).not_built, [(line, OLDER)], "{text}");
        }
    }
}
