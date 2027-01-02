//! Reads the claims of a YAML document, and the citations they rest on (RFC-0001, section 4).

use std::collections::BTreeMap;
use std::fmt;

use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_saphyr::{DuplicateKeyPolicy, MergeKeyPolicy, NonFiniteFloatPolicy, Options, Spanned};

use crate::anchor::{ANSWER, Anchor, Answer, Claim, NO_QUOTE, Page, UNREADABLE, flatten};
use crate::manifest::Reach;
use crate::parts::Part;

const NOT_YAML: &str = "yaml-unreadable";
const NO_CLAIM: &str = "claim-missing";
const CLAIM: &str = "claim-unreadable";
const NO_CITES: &str = "claim-no-cites";

type Document = Result<Spanned<Value>, serde_saphyr::Error>;

fn load(text: &str) -> Document {
    serde_saphyr::from_str_with_options(text, options())
}

pub(crate) fn read(text: &str) -> Page {
    let mut page = Page::default();
    match load(text) {
        Ok(document) => match document.value {
            Value::Map(map) => read_document(&mut page, &map),
            Value::Null => page.broken_claim(1, NO_CLAIM, STATES_NONE),
            _ => page.broken_claim(
                line(&document),
                NOT_YAML,
                "this file is not a set of keys, so it states no claim",
            ),
        },
        Err(error) => {
            let (line, message) = not_yaml(&error);
            page.broken_claim(line, NOT_YAML, message);
        }
    }
    page
}

/// Reads the frontmatter of a Markdown file. It states a claim only when it has a key that only a claim has.
pub(crate) fn read_frontmatter(text: &str) -> Page {
    match load(text) {
        Ok(Spanned {
            value: Value::Map(map),
            ..
        }) if map.states_claim() => read(text),
        Ok(Spanned {
            value: Value::Map(map),
            ..
        }) => Page {
            parts: map.parts(),
            ..Page::default()
        },
        // A claim may be in it, so it is not passed over.
        Err(_) if text.lines().any(starts_claim) => read(text),
        _ => Page::default(),
    }
}

/// Whether a line starts what [`Map::states_claim`] looks for. It is for frontmatter that does not read.
fn starts_claim(line: &str) -> bool {
    let is_list =
        |rest: &str| rest.trim().is_empty() || rest.trim_start().starts_with(['[', '#', '&', '*']);
    line.starts_with("claim:")
        || ["claims:", "cites:", "rests_on:"]
            .iter()
            .filter_map(|key| line.strip_prefix(key))
            .any(is_list)
}

/// A document's own title.
pub(crate) fn title(text: &str) -> Option<String> {
    let document = load(text).ok()?;
    Some(flatten(document.value.as_map()?.text("title")?))
}

/// Every text in a document, in its order. One that does not read has none.
pub(crate) fn texts(text: &str) -> Vec<String> {
    let mut texts = Vec::new();
    if let Ok(document) = load(text) {
        document.value.add_texts(&mut texts);
    }
    texts
}

/// What a node says in words, and the refusals that it declares.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct NodeWords {
    /// Each text and number under `description` and then under `properties`, with the name of its key or its property.
    pub texts: Vec<(String, String)>,
    pub refusals: Vec<String>,
}

/// Reads a node's file. One that does not read has no words.
pub(crate) fn node(text: &str) -> NodeWords {
    let mut words = NodeWords::default();
    let Ok(document) = load(text) else {
        return words;
    };
    let Value::Map(map) = &document.value else {
        return words;
    };
    let mut add = |key: &str, value: &Value| {
        let mut texts = Vec::new();
        value.add_values(&mut texts);
        let texts = texts.into_iter().map(|text| (key.to_owned(), text));
        words.texts.extend(texts);
    };
    if let Some((_, description)) = map.get("description") {
        add("description", description);
    }
    if let Some((_, Value::Map(properties))) = map.get("properties") {
        for (name, value) in &properties.0 {
            add(&name.value, &value.value);
        }
    }
    let refuses = map.list("refuses").into_iter().flatten();
    words.refusals = refuses
        .filter_map(|refusal| refusal.value.as_map()?.text("span").map(str::to_owned))
        .collect();
    words
}

/// The line of a parser's error, and what to say of it.
fn not_yaml(error: &serde_saphyr::Error) -> (usize, String) {
    let line = error.location().map_or(1, |at| to_line(at.line()));
    (
        line,
        format!("this file does not read as one YAML document: {error}"),
    )
}

/// The new text of a document, and its new keys: the older one, the new one, and how many there are.
pub(crate) type Adopted = (String, Vec<(&'static str, &'static str, usize)>);

/// Gives each older key its new name, or returns `None` when there is none. An error has a line and a reason.
pub(crate) fn adopt(text: &str, is_frontmatter: bool) -> Result<Option<Adopted>, (usize, String)> {
    let old = match load(text) {
        Ok(old) => old,
        Err(_) if is_frontmatter && !text.lines().any(starts_claim) => return Ok(None),
        Err(error) => return Err(not_yaml(&error)),
    };
    let Value::Map(map) = &old.value else {
        return Ok(None);
    };
    if is_frontmatter && !map.states_claim() {
        return Ok(None);
    }
    // By the place in the text. A YAML alias can lead to one key twice.
    let mut places = BTreeMap::new();
    for older in map.older() {
        let at = older
            .key
            .defined
            .span()
            .byte_offset()
            .and_then(|at| usize::try_from(at).ok());
        let at = at.filter(|&at| {
            text.get(at..)
                .and_then(|rest| rest.strip_prefix(older.key.value.as_str()))
                .is_some_and(|rest| rest.trim_start_matches(' ').starts_with(':'))
        });
        let Some(at) = at else {
            let reason = format!(
                "`{}` is not written as a plain key. Rename it to `{}` by hand",
                older.key.value, older.new
            );
            return Err((line(older.key), reason));
        };
        places.insert(at, older);
    }
    if places.is_empty() {
        return Ok(None);
    }
    let (mut new, mut end) = (String::new(), 0);
    let mut counts = BTreeMap::new();
    for (at, older) in &places {
        new.push_str(&text[end..*at]);
        new.push_str(older.new);
        end = at + older.old.len();
        *counts.entry((older.old, older.new)).or_insert(0) += 1;
    }
    new.push_str(&text[end..]);
    let is_right = load(&new).is_ok_and(|new| {
        new.value.is_renamed_from(&old.value)
            && new.value.as_map().is_some_and(|map| map.older().is_empty())
    });
    if !is_right {
        let first = places.values().next().map_or(1, |older| line(older.key));
        return Err((
            first,
            "the new names do not fit this file. Rename the keys by hand".to_owned(),
        ));
    }
    let counts = counts
        .into_iter()
        .map(|((old, new), count)| (old, new, count))
        .collect();
    Ok(Some((new, counts)))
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
    page.parts = map.parts();
    if let Some(older) = map.older().first() {
        page.older = Some(line(older.key));
        return;
    }
    let first_claim = page.claims.len();
    match (map.get("claim"), map.get("claims")) {
        (Some(_), Some((line, _))) => page.broken_claim(
            line,
            CLAIM,
            "this file has both `claim` and `claims`. Put every claim in the list",
        ),
        (None, None) => page.broken_claim(1, NO_CLAIM, STATES_NONE),
        (Some(_), None) => read_claim(page, map, "claim", 1),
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
        page.break_at(
            claim,
            line,
            NO_QUOTE,
            "this citation has no `span`, so it quotes nothing",
        );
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
    /// A number or a boolean, as it is written in words. Only [`node`] reads one.
    Other(String),
    List(Vec<Spanned<Self>>),
    Map(Map),
}

impl Value {
    /// Adds every text in it, in its order.
    fn add_texts(&self, texts: &mut Vec<String>) {
        match self {
            Self::Text(text) => texts.push(text.clone()),
            Self::List(list) => list.iter().for_each(|item| item.value.add_texts(texts)),
            Self::Map(map) => map
                .0
                .iter()
                .for_each(|(_, item)| item.value.add_texts(texts)),
            Self::Null | Self::Other(_) => {}
        }
    }

    /// The same, with each number and boolean in its place.
    fn add_values(&self, values: &mut Vec<String>) {
        match self {
            Self::Other(value) => values.push(value.clone()),
            Self::List(list) => list.iter().for_each(|item| item.value.add_values(values)),
            Self::Map(map) => map
                .0
                .iter()
                .for_each(|(_, item)| item.value.add_values(values)),
            Self::Null | Self::Text(_) => self.add_texts(values),
        }
    }

    /// Whether the two hold the same things in the same order, but for keys that [`Map::older`] names.
    fn is_renamed_from(&self, old: &Self) -> bool {
        const NAMES: [(&str, &str); 3] = [
            ("assertion", "claim"),
            ("rests_on", "cites"),
            ("quote", "span"),
        ];
        match (self, old) {
            (Self::Null, Self::Null) | (Self::Other(_), Self::Other(_)) => true,
            (Self::Text(new), Self::Text(old)) => new == old,
            (Self::List(new), Self::List(old)) => {
                new.len() == old.len()
                    && new
                        .iter()
                        .zip(old)
                        .all(|(new, old)| new.value.is_renamed_from(&old.value))
            }
            (Self::Map(new), Self::Map(old)) => {
                new.0.len() == old.0.len()
                    && new
                        .0
                        .iter()
                        .zip(&old.0)
                        .all(|((new_key, new), (old_key, old))| {
                            let (new_key, old_key) =
                                (new_key.value.as_str(), old_key.value.as_str());
                            (new_key == old_key || NAMES.contains(&(old_key, new_key)))
                                && new.value.is_renamed_from(&old.value)
                        })
            }
            _ => false,
        }
    }

    const fn as_list(&self) -> Option<&Vec<Spanned<Self>>> {
        match self {
            Self::List(list) => Some(list),
            _ => None,
        }
    }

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
            Self::Other(_) => false,
            Self::List(list) => list.iter().all(|item| item.value.is_empty()),
            Self::Map(map) => map.0.iter().all(|(_, item)| item.value.is_empty()),
        }
    }
}

#[derive(Debug, Default)]
struct Map(Vec<(Spanned<String>, Spanned<Value>)>);

/// A key in an older form, and its new name.
struct Older<'a> {
    key: &'a Spanned<String>,
    old: &'static str,
    new: &'static str,
}

impl Map {
    /// Whether it has a key that only a claim has. Another tool may own a key with a plain value.
    fn states_claim(&self) -> bool {
        self.get("claim").is_some()
            || ["claims", "cites", "rests_on"]
                .into_iter()
                .any(|key| self.list(key).is_some())
    }

    fn list(&self, key: &str) -> Option<&Vec<Spanned<Value>>> {
        self.get(key)?.1.as_list()
    }

    /// The older keys of a document. Each one stands where the new one is not.
    fn older(&self) -> Vec<Older<'_>> {
        let mut found = Vec::new();
        let mut citations = Vec::new();
        if let Some((_, claims)) = self.get("claims") {
            let claims = claims.as_list().into_iter().flatten();
            citations.extend(claims.filter_map(|claim| claim.value.as_map()?.list("cites")));
        } else {
            if self.get("claim").is_none() {
                found.extend(self.older_key("assertion", "claim"));
            }
            if self.get("cites").is_some() {
                citations.extend(self.list("cites"));
            } else if let Some(list) = self.list("rests_on") {
                found.extend(self.older_key("rests_on", "cites"));
                citations.push(list);
            }
        }
        for citation in citations.into_iter().flatten() {
            if let Some(map) = citation
                .value
                .as_map()
                .filter(|map| map.get("span").is_none())
            {
                found.extend(map.older_key("quote", "span"));
            }
        }
        found
    }

    fn older_key(&self, old: &'static str, new: &'static str) -> Option<Older<'_>> {
        self.get(old)?;
        let (key, _) = self.0.iter().find(|(key, _)| key.value == old)?;
        Some(Older { key, old, new })
    }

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

    fn visit_bool<E: Error>(self, value: bool) -> Result<Value, E> {
        Ok(Value::Other(value.to_string()))
    }

    fn visit_i64<E: Error>(self, value: i64) -> Result<Value, E> {
        Ok(Value::Other(value.to_string()))
    }

    fn visit_u64<E: Error>(self, value: u64) -> Result<Value, E> {
        Ok(Value::Other(value.to_string()))
    }

    fn visit_i128<E: Error>(self, value: i128) -> Result<Value, E> {
        Ok(Value::Other(value.to_string()))
    }

    fn visit_u128<E: Error>(self, value: u128) -> Result<Value, E> {
        Ok(Value::Other(value.to_string()))
    }

    fn visit_f64<E: Error>(self, value: f64) -> Result<Value, E> {
        Ok(Value::Other(value.to_string()))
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
    fn a_node_says_its_description_then_its_properties_and_its_refusals() {
        let text = "class: gage\nlabel: The gage\nproperties:\n  kind: river\n  notes:\n    - One.\n    - text: Two.\n  size: 3\ndescription: |\n  It fell.\nrefuses:\n  - span: Not why.\n  - span: ''\n  - Not when.\nlinks:\n  - target: a.yml\n";
        let words = node(text);
        let texts: Vec<(&str, &str)> = words
            .texts
            .iter()
            .map(|(key, text)| (key.as_str(), text.as_str()))
            .collect();
        assert_eq!(
            texts,
            [
                ("description", "It fell.\n"),
                ("kind", "river"),
                ("notes", "One."),
                ("notes", "Two."),
                ("size", "3"),
            ]
        );
        assert_eq!(words.refusals, ["Not why."]);
        for text in ["a: [", "- a", "", "description:\nproperties: x\nrefuses: y"] {
            assert_eq!(node(text), NodeWords::default(), "{text}");
        }
    }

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
                marker: None,
                faults: Vec::new(),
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
            ("id: x\nassertion: y\ncites: []\n", 2),
            ("id: x\nrests_on:\n  - node: a/b\n", 2),
            ("claim: x\nrests_on:\n  - node: a/b\n", 2),
            ("claim: x\ncites:\n  - node: a/b\n    quote: words\n", 4),
            (
                "claims:\n  - text: x\n    cites:\n      - node: a/b\n        quote: words\n",
                5,
            ),
        ] {
            let page = read(text);
            assert_eq!(page.older, Some(line), "{text}");
            assert!(page.claims.is_empty() && page.faults.is_empty(), "{text}");
        }
    }

    /// The new text of a document that has an older form.
    fn adopted(text: &str) -> String {
        let (new, _) = adopt(text, false).unwrap().unwrap();
        assert!(read(&new).older.is_none(), "{new}");
        new
    }

    #[test]
    fn an_older_key_gets_its_new_name_and_nothing_else_changes() {
        let text = "# rests_on: first\r\nquote: mine\r\nassertion : |\r\n  É. rests_on: [quote]\r\nrests_on:\r\n- {node: a/b, quote: \"quote: 🙂\"}\r\n-   quote:   'x'   # quote: y\r\n    node: c/d\r\n    notes: {quote: 1}\r\nassertions: 007\r\n";
        let new = "# rests_on: first\r\nquote: mine\r\nclaim : |\r\n  É. rests_on: [quote]\r\ncites:\r\n- {node: a/b, span: \"quote: 🙂\"}\r\n-   span:   'x'   # quote: y\r\n    node: c/d\r\n    notes: {quote: 1}\r\nassertions: 007\r\n";
        assert_eq!(adopted(text), new);
        let (_, counts) = adopt(text, false).unwrap().unwrap();
        assert_eq!(
            counts,
            [
                ("assertion", "claim", 1),
                ("quote", "span", 2),
                ("rests_on", "cites", 1)
            ]
        );
        assert_eq!(
            adopted(&format!("\u{feff}{text}")),
            format!("\u{feff}{new}")
        );
    }

    #[test]
    fn a_key_that_stands_beside_the_new_one_is_the_repositorys() {
        for text in [
            "claim: x\ncites: []\nrests_on: []\nassertion: y\n",
            "claim: x\ncites:\n  - node: a/b\n    span: w\n    quote: q\n",
            "claims:\n  - text: x\n    cites: []\nrests_on: [a]\nassertion: y\n",
            "claim: x\nrests_on: verified\n",
            "examined: []\n",
            "- x\n",
            "",
        ] {
            assert_eq!(adopt(text, false).unwrap(), None, "{text}");
            assert_eq!(read(text).older, None, "{text}");
        }
    }

    #[test]
    fn an_alias_is_renamed_where_it_is_written() {
        let text = "claim: x\nrests_on:\n  - &one\n    node: a/b\n    quote: w\n  - *one\n";
        assert_eq!(
            adopted(text),
            "claim: x\ncites:\n  - &one\n    node: a/b\n    span: w\n  - *one\n"
        );
    }

    #[test]
    fn only_an_older_key_may_differ_in_the_result() {
        let is_renamed = |new: &str, old: &str| {
            load(new)
                .unwrap()
                .value
                .is_renamed_from(&load(old).unwrap().value)
        };
        let old = "assertion: x\nrests_on:\n  - quote: w\n    n: 1\n";
        assert!(is_renamed("claim: x\ncites:\n  - span: w\n    n: 1\n", old));
        for new in [
            "claims: x\ncites:\n  - span: w\n    n: 1\n",
            "claim: y\ncites:\n  - span: w\n    n: 1\n",
            "claim: x\ncites:\n  - span: w\n",
            "claim: x\ncites:\n  - span: w\n    n: one\n",
            "claim: x\ncites: []\n",
        ] {
            assert!(!is_renamed(new, old), "{new}");
        }
    }

    #[test]
    fn a_rename_that_does_not_fit_is_refused() {
        for (text, line, reason) in [
            ("claim:\nassertion: x\nrests_on: []\n", 2, "do not fit"),
            (
                "claim: x\n'rests_on': []\n",
                2,
                "not written as a plain key",
            ),
            (
                "claim: x\n? rests_on\n: []\n",
                2,
                "not written as a plain key",
            ),
            ("claim: x\nrests_on: [\n", 2, "does not read"),
        ] {
            let (at, why) = adopt(text, false).unwrap_err();
            assert!(at == line && why.contains(reason), "{text}: {at}: {why}");
        }
    }
}
