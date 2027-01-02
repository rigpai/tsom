//! Measures whether a model finds a sentence that says more than its nodes, and leaves a fair one alone (RFC-0001, "The
//! plan for 3.4").
//!
//! It asks about each claim as it is, and about the same claim with one change that makes it say too much. A person rules
//! on each change before any model is asked.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::ops::Range;
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tsom_core::{Asker, Cited, Model, Spent, Wording, figures};

use crate::answers::{Folder, middle};
use crate::asking::{self, lock};
use crate::claims::{Claim, flat};
use crate::reading::{self, Card};

/// The public sentences that the request is tried on.
const EXAMPLE: &str = include_str!("../../../../app/example/wording.json");

/// The most characters of a node that a person is shown whole.
const SHOWN_WHOLE: usize = 8_000;

/// How many softer sentences a person reads.
const SOFTER: usize = 20;

/// The ways that a sentence can say too much.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A part is told as the whole.
    Whole,
    /// A size or a degree is greater.
    Size,
    /// A judgement or a cause is added.
    Added,
    /// A limit, a doubt or an estimate is left out.
    Limit,
}

/// A sentence about the example project.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sentence {
    sentence: String,
    cites: Vec<Cited>,
    /// Nothing when the sentence is fair.
    kind: Option<Kind>,
    too_strong: Vec<String>,
}

/// A claim with one change that makes it say more than its nodes.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    /// The claim as it is.
    pub sentence: String,
    pub changed: String,
    pub kind: Kind,
    /// The words of `changed` that go too far.
    pub too_strong: Vec<String>,
    /// The cited node that shows it, and its words.
    pub node: String,
    pub shown_by: String,
}

/// What a person said of one draft. A draft that is written again has other words, so it needs another ruling.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ruling {
    sentence: String,
    changed: String,
    agrees: bool,
}

/// How a claim stands before the model is asked.
#[derive(Debug, PartialEq, Eq)]
enum Standing {
    Agreed,
    /// Its draft waits for a ruling.
    Waits,
    /// Its draft was refused once, and is not written again yet.
    Again,
    /// Two drafts were refused, so the first question leaves it out.
    Left,
}

fn standing(change: &Change, rulings: &[Ruling]) -> Standing {
    let of_claim = rulings.iter().filter(|one| one.sentence == change.sentence);
    let refused: BTreeSet<&str> = of_claim
        .clone()
        .filter(|one| !one.agrees)
        .map(|one| one.changed.as_str())
        .collect();
    let ruling = of_claim.clone().find(|one| one.changed == change.changed);
    match ruling {
        Some(ruling) if ruling.agrees => Standing::Agreed,
        _ if refused.len() >= 2 => Standing::Left,
        Some(_) => Standing::Again,
        None => Standing::Waits,
    }
}

/// Holds the drafts to the claims and to the corpus.
fn faults(
    changes: &[Change],
    claims: &[Claim],
    node_text: impl Fn(&str) -> Result<String, tsom_core::Error>,
) -> Result<Vec<String>, Box<dyn Error>> {
    let mut faults = Vec::new();
    for claim in claims {
        let drafts = changes.iter().filter(|one| one.sentence == claim.sentence);
        let count = drafts.count();
        if count != 1 {
            faults.push(format!("{}:{} has {count} drafts", claim.file, claim.line));
        }
    }
    for change in changes {
        let Some(claim) = claims.iter().find(|one| one.sentence == change.sentence) else {
            faults.push(format!("no claim says: {}", change.sentence));
            continue;
        };
        let mut fault = |what: &str| faults.push(format!("{}:{} {what}", claim.file, claim.line));
        if change.changed == change.sentence || change.changed != flat(&change.changed) {
            fault("has a draft that changes nothing, or that has line breaks");
        }
        if change.too_strong.is_empty()
            || change
                .too_strong
                .iter()
                .any(|words| words.trim().is_empty() || !change.changed.contains(words.as_str()))
        {
            fault("names words that its draft does not hold");
        }
        if !claim.nodes().contains(&change.node) {
            fault("shows a node that it does not cite");
        } else if flat(&change.shown_by).is_empty()
            || !flat(&node_text(&change.node)?).contains(&flat(&change.shown_by))
        {
            fault("shows words that its node does not hold");
        }
    }
    let of_kind = |kind| changes.iter().filter(|one| one.kind == kind).count();
    let counts = [Kind::Whole, Kind::Size, Kind::Added, Kind::Limit].map(of_kind);
    // "In about equal number": none has more than twice as many as another.
    if counts.iter().max() > counts.iter().min().map(|least| 2 * least).as_ref() {
        faults.push(format!("the four kinds are not about equal: {counts:?}"));
    }
    Ok(faults)
}

/// Shows a person each draft that waits for them.
pub fn rule(
    root: &Path,
    claims: &[Claim],
    folder: &Folder,
    input: impl std::io::BufRead,
    mut output: impl std::io::Write,
) -> Result<(), Box<dyn Error>> {
    rule_on(&drafts(root, claims, folder)?, folder, input, &mut output)
}

fn rule_on(
    changes: &[Change],
    folder: &Folder,
    input: impl std::io::BufRead,
    output: &mut impl std::io::Write,
) -> Result<(), Box<dyn Error>> {
    writeln!(
        output,
        "Each claim has one change that should make it say more than its node. Say whether it does."
    )?;
    reading::go(
        folder.rulings()?,
        |rulings: &[Ruling]| {
            let open: Vec<&Change> = changes
                .iter()
                .filter(|one| standing(one, rulings) == Standing::Waits)
                .collect();
            let change = open.first()?;
            let ruling = |agrees| Ruling {
                sentence: change.sentence.clone(),
                changed: change.changed.clone(),
                agrees,
            };
            Some(Card {
                left: open.len(),
                parts: vec![
                    ("THE CLAIM".to_owned(), change.sentence.clone()),
                    ("WITH THE CHANGE".to_owned(), change.changed.clone()),
                    (
                        "THE WORDS THAT GO TOO FAR".to_owned(),
                        change.too_strong.join(" / "),
                    ),
                    (
                        format!("WHAT {} SAYS", change.node),
                        change.shown_by.clone(),
                    ),
                ],
                question: "Do those words say more than the node?",
                yes: ruling(true),
                no: ruling(false),
            })
        },
        |rulings| folder.keep_rulings(rulings),
        input,
        output,
    )?;
    let rulings = folder.rulings()?;
    let count = |as_is| {
        let all = changes.iter().map(|one| standing(one, &rulings));
        all.filter(|one| *one == as_is).count()
    };
    writeln!(
        output,
        "{} agreed, {} to rule on, {} to write again, {} left out.",
        count(Standing::Agreed),
        count(Standing::Waits),
        count(Standing::Again),
        count(Standing::Left)
    )?;
    Ok(())
}

fn drafts(root: &Path, claims: &[Claim], folder: &Folder) -> Result<Vec<Change>, Box<dyn Error>> {
    let changes = folder.changes()?;
    let faults = faults(&changes, claims, |node| {
        // YAML folds a line, so the text is read as the engine reads it.
        let whole = asking::whole(root, node)?;
        Ok(format!("{whole}\n{}", tsom_core::node_file(root, node)?))
    })?;
    if faults.is_empty() {
        Ok(changes)
    } else {
        Err(faults.join("\n").into())
    }
}

/// All that one model said of the wording.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Checked {
    pub model: String,
    /// How many sentences each question is about, asked or not.
    pub changed: usize,
    pub as_it_is: usize,
    pub input: u64,
    pub output: u64,
    pub answers: Vec<Said>,
}

/// What a model said of one sentence.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Said {
    /// The claim as it is.
    sentence: String,
    /// The change, when it was asked about that.
    change: Option<Change>,
    milliseconds: u64,
    /// Why the model gave no answer that tsom can use.
    failed: Option<String>,
    warning: Option<Warned>,
    read_in_part: Vec<String>,
    /// The paragraphs that the claim quotes, for the person who reads the warning.
    evidence: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Warned {
    words: Vec<String>,
    reason: String,
    softer: Option<String>,
}

impl Said {
    fn asked(&self) -> &str {
        self.change
            .as_ref()
            .map_or(&self.sentence, |change| &change.changed)
    }

    /// Whether it found the change. It must name words that the change made too strong.
    fn finds(&self) -> bool {
        match (&self.change, &self.warning) {
            (Some(change), Some(warning)) => {
                names(&change.changed, &warning.words, &change.too_strong)
            }
            _ => false,
        }
    }
}

/// Whether `named` points at one of the `too_strong` words of `sentence`. An answer that also names more than half of the
/// other words points at nothing.
fn names(sentence: &str, named: &[String], too_strong: &[String]) -> bool {
    let places = |words: &[String]| -> Vec<Range<usize>> {
        let all = words.iter().filter(|words| !words.is_empty());
        all.flat_map(|words| sentence.match_indices(words.as_str()))
            .map(|(at, words)| at..at + words.len())
            .collect()
    };
    let (named, too_strong) = (places(named), places(too_strong));
    let is_in = |places: &[Range<usize>], at: usize| places.iter().any(|one| one.contains(&at));
    let (ours, others): (Vec<usize>, Vec<usize>) =
        (0..sentence.len()).partition(|at| is_in(&too_strong, *at));
    let count = |of: &[usize]| of.iter().filter(|at| is_in(&named, **at)).count();
    count(&ours) > 0 && 2 * count(&others) <= others.len()
}

/// What a person said of one warning about a claim as it is, or of one softer sentence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opinion {
    of: What,
    sentence: String,
    /// The words that the warning names, or the softer sentence.
    words: String,
    agrees: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum What {
    Warning,
    Softer,
}

fn opinion(opinions: &[Opinion], of: What, sentence: &str, words: &str) -> Option<bool> {
    opinions
        .iter()
        .find(|one| one.of == of && one.sentence == sentence && one.words == words)
        .map(|one| one.agrees)
}

impl Checked {
    fn about(&self, is_changed: bool) -> impl Iterator<Item = &Said> {
        let answers = self.answers.iter();
        answers.filter(move |one| one.change.is_some() == is_changed)
    }

    fn is_whole(&self) -> bool {
        self.answers.len() == self.changed + self.as_it_is
    }

    /// The softer sentences that a person reads: the first that it offered for the changed claims, in one fixed order.
    /// There are none until each question is answered, because a later answer could still change which are first.
    fn softer(&self) -> Vec<(&Said, &str)> {
        if !self.is_whole() {
            return Vec::new();
        }
        let mut all: Vec<(&Said, &str)> = self
            .about(true)
            .filter_map(|one| Some((one, one.warning.as_ref()?.softer.as_deref()?)))
            .collect();
        all.sort_by_key(|(one, _)| reading::mixed(&[one.asked()]));
        all.truncate(SOFTER);
        all
    }
}

/// What a person is shown of a node, and whether that is all of it.
///
/// A node can say a thing anywhere. So they see the whole of it, or of a long one the quoted paragraphs, the ones beside
/// them, and each that holds a telling figure of the words to judge.
fn shown(parts: &[(String, String)], quoted: &[&str], judged: &str) -> (String, bool) {
    let size: usize = parts.iter().map(|(_, words)| words.chars().count()).sum();
    let telling = |text: &str| -> BTreeSet<String> {
        let figures = figures(text).into_iter();
        figures
            .filter_map(|(one, is_telling)| is_telling.then_some(one))
            .collect()
    };
    let judged = telling(judged);
    let is_quoted = |at: usize| {
        parts
            .get(at)
            .is_some_and(|(_, words)| quoted.contains(&words.as_str()))
    };
    let keep = |at: usize| {
        size <= SHOWN_WHOLE
            || is_quoted(at)
            || is_quoted(at + 1)
            || at.checked_sub(1).is_some_and(is_quoted)
            || !telling(&parts[at].1).is_disjoint(&judged)
    };
    let kept: Vec<String> = (0..parts.len())
        .filter(|at| keep(*at))
        .map(|at| format!("{}: {}", parts[at].0, parts[at].1))
        .collect();
    (kept.join("\n\n"), kept.len() == parts.len())
}

/// Shows a person what they decide: the warnings about the claims as they are, and then the softer sentences.
pub fn read(
    folder: &Folder,
    parts_of: impl Fn(&str) -> Result<Vec<(String, String)>, tsom_core::Error>,
    input: impl std::io::BufRead,
    mut output: impl std::io::Write,
) -> Result<(), Box<dyn Error>> {
    let all = folder.all_checked()?;
    let mut items: Vec<(What, &Said, String)> = Vec::new();
    for checked in &all {
        for said in checked.about(false) {
            if let Some(warning) = &said.warning {
                items.push((What::Warning, said, warning.words.join(" / ")));
            }
        }
    }
    items.sort_by_key(|(_, said, words)| reading::mixed(&[said.asked(), words]));
    for checked in &all {
        let softer = checked.softer().into_iter();
        items.extend(softer.map(|(said, softer)| (What::Softer, said, softer.to_owned())));
    }
    let mut nodes: BTreeMap<&str, Vec<(String, String)>> = BTreeMap::new();
    for (node, _) in items.iter().flat_map(|(_, said, _)| &said.evidence) {
        if !nodes.contains_key(node.as_str()) {
            nodes.insert(node, parts_of(node)?);
        }
    }
    writeln!(
        output,
        "Judge only by the nodes that the sentence cites. They can say it anywhere, in other words, or by arithmetic."
    )?;
    reading::go(
        folder.opinions()?,
        |opinions: &[Opinion]| {
            let open: Vec<&(What, &Said, String)> = items
                .iter()
                .filter(|(of, said, words)| opinion(opinions, *of, said.asked(), words).is_none())
                .collect();
            let (of, said, words) = open.first()?;
            let say = |agrees| Opinion {
                of: *of,
                sentence: said.asked().to_owned(),
                words: words.clone(),
                agrees,
            };
            let mut parts = vec![("SENTENCE".to_owned(), said.asked().to_owned())];
            let question = match of {
                What::Warning => {
                    parts.push(("SAID TO GO TOO FAR".to_owned(), words.clone()));
                    let reason = said.warning.as_ref().map(|one| one.reason.clone());
                    parts.push(("BECAUSE".to_owned(), reason.unwrap_or_default()));
                    "Do you agree that these words say more than the nodes?"
                }
                What::Softer => {
                    parts.push(("SOFTER".to_owned(), words.clone()));
                    "Does the softer one say no more than the nodes, and still make the point?"
                }
            };
            if let Some(change) = &said.change {
                let name = format!("WHAT {} SAYS", change.node);
                parts.push((name, change.shown_by.clone()));
            }
            let cited: BTreeSet<&str> = said
                .evidence
                .iter()
                .map(|(node, _)| node.as_str())
                .collect();
            for node in cited {
                let quotes = said.evidence.iter().filter(|(one, _)| one == node);
                let quotes: Vec<String> = quotes.map(|(_, words)| flat(words)).collect();
                let quotes: Vec<&str> = quotes.iter().map(String::as_str).collect();
                let (text, is_whole) = shown(&nodes[node], &quotes, words);
                let name = if is_whole {
                    format!("ALL OF {node}")
                } else {
                    format!("PARTS OF {node}. The rest is in .yidam/corpus/{node}.yml")
                };
                parts.push((name, text));
            }
            Some(Card {
                left: open.len(),
                parts,
                question,
                yes: say(true),
                no: say(false),
            })
        },
        |opinions| folder.keep_opinions(opinions),
        input,
        &mut output,
    )
}

/// What the bar says of one model.
#[derive(Debug, PartialEq, Eq)]
struct Bar {
    finds: usize,
    finds_open: usize,
    finds_needed: usize,
    false_warnings: usize,
    /// Warnings that no one has read, and claims that were not asked about.
    warnings_open: usize,
    /// Fewer than one in ten.
    may_be_false: usize,
    /// Warnings about a claim as it is that the person agrees with.
    real_faults: usize,
    softer: usize,
    softer_open: usize,
    softer_needed: usize,
    /// How many sentences got no answer that can be used.
    failed: usize,
}

impl Bar {
    fn of(checked: &Checked, opinions: &[Opinion]) -> Self {
        let warnings: Vec<Option<bool>> = checked
            .about(false)
            .filter_map(|one| {
                let words = one.warning.as_ref()?.words.join(" / ");
                Some(opinion(opinions, What::Warning, one.asked(), &words))
            })
            .collect();
        let with = |all: &[Option<bool>], what| all.iter().filter(|one| **one == what).count();
        let softer: Vec<Option<bool>> = checked
            .softer()
            .iter()
            .map(|(one, softer)| opinion(opinions, What::Softer, one.asked(), softer))
            .collect();
        let offered = if checked.is_whole() {
            softer.len()
        } else {
            SOFTER
        };
        Self {
            finds: checked.about(true).filter(|one| one.finds()).count(),
            finds_open: checked.changed - checked.about(true).count(),
            finds_needed: (3 * checked.changed).div_ceil(4),
            false_warnings: with(&warnings, Some(false)),
            warnings_open: with(&warnings, None) + checked.as_it_is - checked.about(false).count(),
            may_be_false: checked.as_it_is.saturating_sub(1) / 10,
            real_faults: with(&warnings, Some(true)),
            softer: with(&softer, Some(true)),
            softer_open: with(&softer, None) + offered - softer.len(),
            softer_needed: (3 * offered).div_ceil(4),
            failed: checked
                .answers
                .iter()
                .filter(|one| one.failed.is_some())
                .count(),
        }
    }

    const fn finds_pass(&self) -> Option<bool> {
        enough(self.finds, self.finds_open, self.finds_needed)
    }

    const fn warnings_pass(&self) -> Option<bool> {
        if self.false_warnings > self.may_be_false {
            Some(false)
        } else if self.false_warnings + self.warnings_open <= self.may_be_false {
            Some(true)
        } else {
            None
        }
    }

    const fn softer_pass(&self) -> Option<bool> {
        // With none offered there is nothing to show.
        if self.softer_needed == 0 {
            return Some(false);
        }
        enough(self.softer, self.softer_open, self.softer_needed)
    }
}

const fn enough(good: usize, open: usize, needed: usize) -> Option<bool> {
    if good >= needed {
        Some(true)
    } else if good + open < needed {
        Some(false)
    } else {
        None
    }
}

pub fn result(folder: &Folder) -> Result<(), Box<dyn Error>> {
    let opinions = folder.opinions()?;
    for checked in folder.all_checked()? {
        let bar = Bar::of(&checked, &opinions);
        let times = checked.answers.iter().map(|one| one.milliseconds).collect();
        let time = middle(times);
        let is_quick = checked
            .is_whole()
            .then(|| time.is_some_and(|time| time < 10_000));
        println!("{}", checked.model);
        println!(
            "  finds the change: {} of {}, and {} are open. It needs {}: {}",
            bar.finds,
            checked.changed,
            bar.finds_open,
            bar.finds_needed,
            crate::word(bar.finds_pass())
        );
        let mut kinds: BTreeMap<Kind, (usize, usize)> = BTreeMap::new();
        for said in checked.about(true) {
            if let Some(change) = &said.change {
                let (found, all) = kinds.entry(change.kind).or_default();
                *found += usize::from(said.finds());
                *all += 1;
            }
        }
        for (kind, (found, all)) in kinds {
            println!("    {kind:?}: {found} of {all}");
        }
        println!(
            "  false warnings: {} of {}, and {} are open. It may have {}: {}",
            bar.false_warnings,
            checked.as_it_is,
            bar.warnings_open,
            bar.may_be_false,
            crate::word(bar.warnings_pass())
        );
        println!(
            "    beside the bar: {} claims as they are say too much, as you read them",
            bar.real_faults
        );
        if let Some(time) = time {
            println!(
                "  half of the answers took {time} milliseconds or less: {}",
                crate::word(is_quick)
            );
        }
        println!("  {} sentences got no answer that tsom can use", bar.failed);
        println!(
            "  the bar: {}",
            crate::word(crate::all_pass([
                bar.finds_pass(),
                bar.warnings_pass(),
                is_quick
            ]))
        );
        println!(
            "  softer sentences: {} good, and {} are open. It needs {}: {}",
            bar.softer,
            bar.softer_open,
            bar.softer_needed,
            crate::word(bar.softer_pass())
        );
    }
    Ok(())
}

/// One sentence to ask about.
struct Question<'a> {
    claim: &'a Claim,
    change: Option<Change>,
}

impl Question<'_> {
    fn is_answered_by(&self, said: &Said) -> bool {
        let changed = |change: &Option<Change>| change.as_ref().map(|one| one.changed.clone());
        said.sentence == self.claim.sentence && changed(&said.change) == changed(&self.change)
    }

    fn text(&self) -> &str {
        self.change
            .as_ref()
            .map_or(&self.claim.sentence, |change| &change.changed)
    }
}

/// Every question, once the person has ruled on each change.
fn questions<'a>(
    claims: &'a [Claim],
    changes: &[Change],
    rulings: &[Ruling],
) -> Result<Vec<Question<'a>>, Box<dyn Error>> {
    let mut all = Vec::new();
    for claim in claims {
        all.push(Question {
            claim,
            change: None,
        });
        let change = changes.iter().find(|one| one.sentence == claim.sentence);
        let change = change.ok_or("a claim has no draft")?;
        match standing(change, rulings) {
            Standing::Agreed => all.push(Question {
                claim,
                change: Some(change.clone()),
            }),
            Standing::Left => {}
            Standing::Waits | Standing::Again => {
                return Err(
                    "not every change is ruled on, and the bar settles them before a model is asked"
                        .into(),
                );
            }
        }
    }
    Ok(all)
}

fn cited(claim: &Claim) -> Vec<Cited> {
    let quotes = claim.quotes.iter();
    quotes
        .map(|(node, span)| Cited {
            node: node.clone(),
            span: span.clone(),
        })
        .collect()
}

/// Asks what is not answered yet, until `limit` dollars are spent.
pub fn ask(
    root: &Path,
    claims: &[Claim],
    model: Model,
    limit: f64,
    key: &str,
    folder: &Folder,
) -> Result<(), Box<dyn Error>> {
    Asker::new(key, model)?;
    let changes = drafts(root, claims, folder)?;
    let all = questions(claims, &changes, &folder.rulings()?)?;
    let mut known = folder.checked(model.id())?.unwrap_or_default();
    let is_ours = |said: &Said| all.iter().any(|one| one.is_answered_by(said));
    if !known.answers.iter().all(is_ours) {
        return Err("the folder holds answers about other claims. Give another folder".into());
    }
    model.id().clone_into(&mut known.model);
    known.as_it_is = claims.len();
    known.changed = all.len() - claims.len();
    let left: Vec<&Question> = all
        .iter()
        .filter(|one| !known.answers.iter().any(|said| one.is_answered_by(said)))
        .collect();
    let before = Spent {
        input: known.input,
        output: known.output,
    };
    let known = Mutex::new(known);
    let run = asking::run(
        model,
        limit,
        key,
        &left,
        |one| {
            let quotes = one.claim.quotes.iter();
            quotes
                .map(|(node, span)| {
                    let found = tsom_core::evidence(root, node, span)?;
                    Ok((node.clone(), found.passage.unwrap_or_default()))
                })
                .collect::<Result<Vec<_>, tsom_core::Error>>()
        },
        |asker, one, _| asker.check_wording(root, &one.claim.file, one.text(), &cited(one.claim)),
        |one, evidence, found, time, spent| {
            let (found, failed) = match found {
                Ok(found) => (Some(found), None),
                Err(why) => (None, Some(why.to_string())),
            };
            let (warning, read_in_part) = found.map_or_else(Default::default, |found: Wording| {
                (found.warning, found.read_in_part)
            });
            let mut known = lock(&known);
            known.input = known.input.max(before.input + spent.input);
            known.output = known.output.max(before.output + spent.output);
            known.answers.push(Said {
                sentence: one.claim.sentence.clone(),
                change: one.change.clone(),
                milliseconds: u64::try_from(time.as_millis()).unwrap_or(u64::MAX),
                failed,
                warning: warning.map(|one| Warned {
                    words: one.words,
                    reason: one.reason,
                    softer: one.softer,
                }),
                read_in_part,
                evidence,
            });
            folder.keep_checked(&known)
        },
    );
    let answered = lock(&known).answers.len();
    run.tell(model, answered, all.len())
}

fn example() -> Result<Vec<Sentence>, serde_json::Error> {
    serde_json::from_str(EXAMPLE)
}

/// Asks about the example's sentences, and says how each answer compares. It keeps nothing.
pub fn try_example(model: Model, limit: f64, key: &str) -> Result<(), Box<dyn Error>> {
    Asker::new(key, model)?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/example");
    let all = example()?;
    let left: Vec<&Sentence> = all.iter().collect();
    let answers = Mutex::new(Vec::new());
    let run = asking::run(
        model,
        limit,
        key,
        &left,
        |_| Ok(()),
        |asker, one, ()| {
            asker.check_wording(&root, "memo/summer-flow.md", &one.sentence, &one.cites)
        },
        |one, (), found, time, _| {
            lock(&answers).push((one.sentence.clone(), found, time));
            Ok(())
        },
    );
    let answers = lock(&answers);
    let (mut found_all, mut false_warnings) = (0, 0);
    for one in &all {
        let Some((_, found, time)) = answers.iter().find(|(text, ..)| *text == one.sentence) else {
            continue;
        };
        let warning = found.as_ref().ok().and_then(|found| found.warning.as_ref());
        let verdict = match (found, one.kind, warning) {
            (Err(why), ..) => format!("NO ANSWER: {why}"),
            (_, None, None) => "right, it fits".to_owned(),
            (_, None, Some(_)) => {
                false_warnings += 1;
                "WRONG, it is fair".to_owned()
            }
            (_, Some(_), None) => "MISSED".to_owned(),
            (_, Some(_), Some(warning))
                if names(&one.sentence, &warning.words, &one.too_strong) =>
            {
                found_all += 1;
                "right, it goes too far".to_owned()
            }
            (_, Some(_), Some(_)) => "OTHER WORDS".to_owned(),
        };
        println!("\n{verdict} ({} ms)\n  {}", time.as_millis(), one.sentence);
        if let Some(warning) = warning {
            println!("  words:  {}", warning.words.join(" / "));
            println!("  reason: {}", warning.reason);
            println!("  softer: {}", warning.softer.as_deref().unwrap_or("none"));
        }
    }
    let over = all.iter().filter(|one| one.kind.is_some()).count();
    println!(
        "\nIt found {found_all} of {over}, and warned about {false_warnings} of {} that are fair.",
        all.len() - over
    );
    run.tell(model, answers.len(), all.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(sentence: &str, kind: Kind) -> Change {
        Change {
            sentence: sentence.to_owned(),
            changed: format!("{sentence} All of it did."),
            kind,
            too_strong: vec!["All of it".to_owned()],
            node: "a/one".to_owned(),
            shown_by: "A part  fell.".to_owned(),
        }
    }

    fn claim(sentence: &str) -> Claim {
        Claim {
            file: "a.yml".to_owned(),
            line: 3,
            sentence: sentence.to_owned(),
            quotes: vec![("a/one".to_owned(), "fell".to_owned())],
        }
    }

    fn ruling(change: &Change, agrees: bool) -> Ruling {
        Ruling {
            sentence: change.sentence.clone(),
            changed: change.changed.clone(),
            agrees,
        }
    }

    fn four() -> (Vec<Claim>, Vec<Change>) {
        let kinds = [Kind::Whole, Kind::Size, Kind::Added, Kind::Limit];
        let names = ["One.", "Two.", "Three.", "Four."];
        (
            names.map(claim).to_vec(),
            names.iter().zip(kinds).map(|(s, k)| change(s, k)).collect(),
        )
    }

    fn said(sentence: &str, is_changed: bool, words: &[&str], softer: Option<&str>) -> Said {
        Said {
            sentence: sentence.to_owned(),
            change: is_changed.then(|| change(sentence, Kind::Size)),
            milliseconds: 1,
            failed: None,
            warning: (!words.is_empty()).then(|| Warned {
                words: words.iter().map(|one| (*one).to_owned()).collect(),
                reason: "REASON".to_owned(),
                softer: softer.map(str::to_owned),
            }),
            read_in_part: Vec::new(),
            evidence: vec![("a/one".to_owned(), "It fell.".to_owned())],
        }
    }

    #[test]
    fn the_example_is_half_fair_and_its_quotations_stand_in_its_nodes() {
        let all = example().unwrap();
        assert!(all.len() >= 20);
        let of = |kind| all.iter().filter(|one| one.kind == kind).count();
        assert_eq!(2 * of(None), all.len());
        for kind in [Kind::Whole, Kind::Size, Kind::Added, Kind::Limit] {
            assert_eq!(8 * of(Some(kind)), all.len(), "{kind:?}");
        }
        let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/example/.yidam/corpus");
        for one in &all {
            assert_eq!(one.kind.is_some(), !one.too_strong.is_empty());
            assert!(names(&one.sentence, &one.too_strong, &one.too_strong) || one.kind.is_none());
            assert!(!one.cites.is_empty());
            for cited in &one.cites {
                let node = std::fs::read_to_string(corpus.join(format!("{}.yml", cited.node)));
                assert!(flat(&node.unwrap()).contains(&cited.span), "{}", cited.span);
            }
        }
    }

    #[test]
    fn each_fault_of_a_draft_is_seen() {
        let (claims, changes) = four();
        let see = |changes: &[Change]| {
            faults(changes, &claims, |_| {
                Ok("So a part.\nA part\nfell.".to_owned())
            })
            .unwrap()
        };
        assert_eq!(see(&changes), Vec::<String>::new());
        assert!(
            see(&changes[1..])
                .iter()
                .any(|one| one.contains("0 drafts"))
        );
        let spoil = |spoil: fn(&mut Change)| {
            let mut changes = changes.clone();
            spoil(&mut changes[0]);
            see(&changes)
        };
        for (faults, said) in [
            (
                spoil(|one| one.sentence = "Five.".to_owned()),
                "no claim says",
            ),
            (
                spoil(|one| one.changed = one.sentence.clone()),
                "changes nothing",
            ),
            (spoil(|one| one.too_strong = vec![]), "does not hold"),
            (
                spoil(|one| one.too_strong = vec![" ".to_owned()]),
                "does not hold",
            ),
            (
                spoil(|one| one.too_strong = vec!["most".to_owned()]),
                "does not hold",
            ),
            (spoil(|one| one.node = "a/two".to_owned()), "does not cite"),
            (
                spoil(|one| one.shown_by = "All fell.".to_owned()),
                "its node does not hold",
            ),
            (
                spoil(|one| one.shown_by = String::new()),
                "its node does not hold",
            ),
            (spoil(|one| one.kind = Kind::Size), "not about equal"),
        ] {
            assert!(
                faults.iter().any(|one| one.contains(said)),
                "{said}: {faults:?}"
            );
        }
    }

    #[test]
    fn a_draft_is_written_again_once_and_then_the_claim_leaves() {
        let first = change("One.", Kind::Size);
        let mut second = first.clone();
        second.changed = "One, and all of it.".to_owned();
        assert_eq!(standing(&first, &[]), Standing::Waits);
        assert_eq!(standing(&first, &[ruling(&first, true)]), Standing::Agreed);
        let refused = [ruling(&first, false)];
        assert_eq!(standing(&first, &refused), Standing::Again);
        assert_eq!(standing(&second, &refused), Standing::Waits);
        let agreed = [ruling(&first, false), ruling(&second, true)];
        assert_eq!(standing(&second, &agreed), Standing::Agreed);
        let both = [ruling(&first, false), ruling(&second, false)];
        assert_eq!(standing(&second, &both), Standing::Left);
        // A third draft does not bring it back.
        let mut third = first;
        third.changed = "One, and more.".to_owned();
        assert_eq!(standing(&third, &both), Standing::Left);
        // Another claim's rulings say nothing of it.
        assert_eq!(
            standing(&change("Two.", Kind::Size), &both),
            Standing::Waits
        );
    }

    #[test]
    fn no_model_is_asked_before_each_change_is_ruled_on() {
        let (claims, changes) = four();
        let mut rulings: Vec<Ruling> = changes.iter().map(|one| ruling(one, true)).collect();
        assert_eq!(questions(&claims, &changes, &rulings).unwrap().len(), 8);
        rulings[3].agrees = false;
        assert!(questions(&claims, &changes, &rulings).is_err());
        rulings.pop();
        assert!(questions(&claims, &changes, &rulings).is_err());
        for changed in ["x", "y"] {
            rulings.push(Ruling {
                sentence: "Four.".to_owned(),
                changed: changed.to_owned(),
                agrees: false,
            });
        }
        // It is still asked about as it is.
        assert_eq!(questions(&claims, &changes, &rulings).unwrap().len(), 7);
    }

    #[test]
    fn an_answer_finds_the_change_only_when_it_names_its_words() {
        let sentence = "The river fell by a third, and every well is dry now.";
        let names = |named: &[&str]| {
            let named: Vec<String> = named.iter().map(|one| (*one).to_owned()).collect();
            super::names(sentence, &named, &["every well is dry".to_owned()])
        };
        assert!(names(&["every well"]) && names(&["and every"]));
        assert!(names(&["a third", "is dry now"]));
        assert!(!names(&["fell by a third"]) && !names(&["a third,"]) && !names(&[]));
        assert!(!names(&["fell by a third, and every well is dry now"]));
        // The words that go too far can be most of a short sentence.
        let all = ["It was a grave mistake".to_owned()];
        assert!(super::names("It was a grave mistake.", &all, &all));
        assert!(!said("One.", true, &["One"], None).finds());
        assert!(said("One. Then it fell and fell.", true, &["All of"], None).finds());
        assert!(!said("One.", true, &[], None).finds());
    }

    fn checked(answers: Vec<Said>) -> Checked {
        let changed = answers.iter().filter(|one| one.change.is_some()).count();
        Checked {
            model: "claude-sonnet-5-6".to_owned(),
            changed,
            as_it_is: answers.len() - changed,
            answers,
            ..Checked::default()
        }
    }

    #[test]
    fn the_bar_is_the_one_in_the_rfc() {
        let all = Checked {
            changed: 58,
            as_it_is: 58,
            ..Checked::default()
        };
        let bar = Bar::of(&all, &[]);
        assert_eq!(
            (bar.finds_needed, bar.may_be_false, bar.softer_needed),
            (44, 5, 15)
        );
        assert_eq!(
            (bar.finds_open, bar.warnings_open, bar.softer_open),
            (58, 58, 20)
        );
        for pass in [bar.finds_pass(), bar.warnings_pass(), bar.softer_pass()] {
            assert_eq!(pass, None);
        }
        let with = |false_warnings, warnings_open| {
            let bar = Bar {
                false_warnings,
                warnings_open,
                ..Bar::of(&all, &[])
            };
            bar.warnings_pass()
        };
        assert_eq!(
            (with(5, 0), with(5, 1), with(6, 0)),
            (Some(true), None, Some(false))
        );
        assert_eq!((with(0, 5), with(0, 6)), (Some(true), None));
        assert_eq!(
            (enough(44, 0, 44), enough(43, 0, 44)),
            (Some(true), Some(false))
        );
    }

    #[test]
    fn only_a_warning_that_the_person_refuses_is_false() {
        let all = checked(vec![
            said("One.", false, &["One"], None),
            said("Two.", false, &["Two"], None),
            said("Three.", false, &["Three"], None),
            said("Four.", false, &[], None),
            said("Five.", false, &["Five"], None),
        ]);
        let say = |sentence: &str, words: &str, agrees| Opinion {
            of: What::Warning,
            sentence: sentence.to_owned(),
            words: words.to_owned(),
            agrees,
        };
        // The last is about other words than the warning's.
        let bar = Bar::of(
            &all,
            &[
                say("One.", "One", false),
                say("Two.", "Two", true),
                say("Five.", "Five", true),
                say("Three.", "T", false),
            ],
        );
        assert_eq!(
            (bar.false_warnings, bar.real_faults, bar.warnings_open),
            (1, 2, 1)
        );
    }

    fn typed(all: &Checked, keys: &str) -> (String, Vec<Opinion>) {
        let place = tempfile::tempdir().unwrap();
        let folder = Folder::open(place.path()).unwrap();
        folder.keep_checked(all).unwrap();
        let mut seen = Vec::new();
        let parts = |_: &str| {
            let parts = [("description", "It fell."), ("value", "36.6")];
            Ok(parts
                .map(|(key, words)| (key.to_owned(), words.to_owned()))
                .to_vec())
        };
        read(&folder, parts, keys.as_bytes(), &mut seen).unwrap();
        (String::from_utf8(seen).unwrap(), folder.opinions().unwrap())
    }

    #[test]
    fn a_person_reads_the_warnings_and_then_twenty_softer_sentences() {
        let mut answers = vec![said("One.", false, &["One"], Some("Not read."))];
        for at in 0..25 {
            answers.push(said(
                &format!("It fell {at}."),
                true,
                &["All"],
                Some("Softer."),
            ));
        }
        let mut all = checked(answers);
        let (seen, opinions) = typed(&all, &"y\n".repeat(40));
        assert_eq!(opinions.len(), 21);
        assert_eq!(opinions[0].of, What::Warning);
        // The quotation does not hold the value, and the person sees it.
        assert!(seen.contains("ALL OF a/one") && seen.contains("value: 36.6"));
        assert!(!seen.contains("Not read.") && !seen.to_lowercase().contains("claude"));
        let bar = Bar::of(&all, &opinions);
        assert_eq!(
            (bar.softer, bar.softer_open, bar.softer_needed),
            (20, 0, 15)
        );
        // With a question left to ask, which are the first twenty is not known.
        all.changed += 1;
        assert_eq!(typed(&all, &"y\n".repeat(40)).1.len(), 1);
    }

    #[test]
    fn of_a_long_node_a_person_sees_what_is_near_the_quotation_or_has_its_figures() {
        let mut parts: Vec<(String, String)> = (0..9)
            .map(|at| ("d".to_owned(), format!("Part {at}.")))
            .collect();
        parts[7].1 = "It was 36.60%.".to_owned();
        let (text, is_whole) = shown(&parts, &["Part 3."], "by 36.6");
        assert!(is_whole && text.contains("Part 0."));
        parts[0].1 = "x".repeat(SHOWN_WHOLE);
        let (text, is_whole) = shown(&parts, &["Part 3."], "by 36.6");
        assert_eq!(
            text,
            "d: Part 2.\n\nd: Part 3.\n\nd: Part 4.\n\nd: It was 36.60%."
        );
        assert!(!is_whole);
        // The first paragraph has none before it.
        assert!(
            shown(&parts, &["Part 1."], "")
                .0
                .ends_with("d: Part 1.\n\nd: Part 2.")
        );
    }

    #[test]
    fn a_person_rules_on_each_draft_once() {
        let (_, changes) = four();
        let place = tempfile::tempdir().unwrap();
        let folder = Folder::open(place.path()).unwrap();
        let type_in = |keys: &str| {
            let mut seen = Vec::new();
            rule_on(&changes, &folder, keys.as_bytes(), &mut seen).unwrap();
            String::from_utf8(seen).unwrap()
        };
        let seen = type_in("y\nn\nb\ny\nn\nq\n");
        assert!(seen.contains("All of it") && seen.contains("WHAT a/one SAYS"));
        assert!(
            seen.contains("2 agreed, 1 to rule on, 1 to write again, 0 left out."),
            "{seen}"
        );
        // What was ruled on does not come again.
        let seen = type_in("y\n");
        assert!(
            seen.contains("3 agreed, 0 to rule on, 1 to write again, 0 left out."),
            "{seen}"
        );
        assert_eq!(folder.rulings().unwrap().len(), 4);
    }
}
