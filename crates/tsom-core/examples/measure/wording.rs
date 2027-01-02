//! Measures whether a model finds a sentence that says more than its nodes, and leaves a fair one alone (RFC-0001, "The
//! plan for 3.4").
//!
//! It asks about each claim as it is, and about the same claim with one change that makes it say too much. A person rules
//! on each change before any model is asked.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::io::{BufRead, Write};
use std::ops::Range;
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tsom_core::{Asker, Cited, Model, Spent, Wording};

use crate::answers::{Folder, middle};
use crate::asking::{self, lock};
use crate::claims::{Claim, flat};
use crate::layout::{self, Part, Words};
use crate::reading::{self, Card, Desk};

/// The public sentences that the request is tried on.
const EXAMPLE: &str = include_str!("../../../../app/example/wording.json");

/// How many passages a person is shown that no one pointed at. For a ruling, the draft already names what it goes past.
const OTHERS_TO_READ: usize = 3;
const OTHERS_TO_RULE: usize = 1;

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

/// The parts of a node: the key and the words of each paragraph.
type Parts<'a> = &'a dyn Fn(&str) -> Result<Vec<Part>, tsom_core::Error>;

/// Holds the sentences that were written for a trial to the corpus.
fn faults_of_written(
    claims: &[Claim],
    parts_of: Parts<'_>,
) -> Result<Vec<String>, tsom_core::Error> {
    let mut faults = Vec::new();
    for claim in claims {
        let mut fault = |what: &str| faults.push(format!("{}:{} {what}", claim.file, claim.line));
        if claim.sentence.is_empty() || claim.sentence != flat(&claim.sentence) {
            fault("has no sentence, or one with line breaks");
        }
        if claim.quotes.is_empty() || claim.rests_on.is_empty() {
            fault("does not quote one place and rest on another");
        }
        let mut places = Vec::new();
        for (node, words) in claim.quotes.iter().chain(&claim.rests_on) {
            let parts = parts_of(node)?;
            let at = parts.iter().position(|(_, text)| text.contains(words));
            if words.is_empty() || at.is_none() {
                fault(&format!("names words that {node} does not hold: {words}"));
            }
            places.push((node, at));
        }
        // What a quoted paragraph says too does not try what the trial is for.
        let (quoted, others) = places.split_at(claim.quotes.len());
        if others.iter().any(|place| quoted.contains(place)) {
            fault("rests on a paragraph that it quotes");
        }
    }
    Ok(faults)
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
    desk: &mut Desk<impl BufRead, impl Write>,
) -> Result<(), Box<dyn Error>> {
    let changes = drafts(root, claims, folder)?;
    let parts_of = |node: &str| tsom_core::node_parts(root, node);
    rule_on(claims, &changes, folder, &parts_of, desk)
}

fn rule_on(
    claims: &[Claim],
    changes: &[Change],
    folder: &Folder,
    parts_of: Parts<'_>,
    desk: &mut Desk<impl BufRead, impl Write>,
) -> Result<(), Box<dyn Error>> {
    let claim_of = |change: &Change| claims.iter().find(|one| one.sentence == change.sentence);
    let cited = claims.iter().flat_map(Claim::nodes);
    let nodes = nodes(cited, parts_of)?;
    reading::go(
        folder.rulings()?,
        |rulings: &[Ruling]| {
            let open: Vec<&Change> = changes
                .iter()
                .filter(|one| standing(one, rulings) == Standing::Waits)
                .collect();
            let change = open.first()?;
            let claim = claim_of(change)?;
            let ruling = |agrees| Ruling {
                sentence: change.sentence.clone(),
                changed: change.changed.clone(),
                agrees,
            };
            let judged = vec![
                ("THE CLAIM".to_owned(), change.sentence.clone()),
                ("WITH THE CHANGE".to_owned(), change.changed.clone()),
                (
                    "THE WORDS THAT GO TOO FAR".to_owned(),
                    change.too_strong.join(" / "),
                ),
                ("IT CITES".to_owned(), claim.nodes().join(", ")),
            ];
            let sought = Words::of(&change.too_strong.join(" "));
            let mut pointed_at = Vec::new();
            pointed_at.extend(under("THE CLAIM QUOTES", &claim.quotes));
            pointed_at.extend(under("THE CLAIM ALSO RESTS ON", &claim.rests_on));
            pointed_at.push(("AGAINST THE CHANGE".to_owned(), change.shown_by.clone()));
            let (passages, rest) =
                sides(&claim.nodes(), &nodes, &pointed_at, OTHERS_TO_RULE, &sought);
            Some(Card {
                left: open.len(),
                judged,
                sought,
                passages,
                rest,
                question: if claim.rests_on.is_empty() {
                    "Do the words that go too far say more than the node?"
                } else {
                    "Is the claim fair as it is, and does the change say more than the node? (n = one of them is wrong)"
                },
                yes: ruling(true),
                no: ruling(false),
            })
        },
        |rulings| folder.keep_rulings(rulings),
        desk,
    )?;
    let rulings = folder.rulings()?;
    let count = |as_is| {
        let all = changes.iter().map(|one| standing(one, &rulings));
        all.filter(|one| *one == as_is).count()
    };
    writeln!(
        desk.output,
        "{} agreed, {} to rule on, {} to write again, {} left out.",
        count(Standing::Agreed),
        count(Standing::Waits),
        count(Standing::Again),
        count(Standing::Left)
    )?;
    Ok(())
}

/// Each of `quotes` under one heading.
fn under<'a>(
    heading: &'a str,
    quotes: &'a [(String, String)],
) -> impl Iterator<Item = Part> + use<'a> {
    quotes
        .iter()
        .map(move |(_, words)| (heading.to_owned(), words.clone()))
}

/// The parts of each node, read once.
fn nodes(
    ids: impl Iterator<Item = String>,
    parts_of: Parts<'_>,
) -> Result<BTreeMap<String, Vec<Part>>, tsom_core::Error> {
    let ids: BTreeSet<String> = ids.collect();
    let each = ids.into_iter().map(|id| Ok((id.clone(), parts_of(&id)?)));
    each.collect()
}

/// The few passages that bear on `sought`, and then all of the cited nodes. A part is named by its node only when there is
/// more than one.
fn sides(
    cited: &[String],
    nodes: &BTreeMap<String, Vec<Part>>,
    pointed_at: &[Part],
    others: usize,
    sought: &Words,
) -> (Vec<Part>, Vec<Part>) {
    let mut rest = Vec::new();
    for id in cited {
        for (key, words) in nodes.get(id).into_iter().flatten() {
            let heading = if cited.len() == 1 {
                key.clone()
            } else {
                format!("{key} of {id}")
            };
            rest.push((heading, words.clone()));
        }
    }
    (layout::bearing(&rest, pointed_at, others, sought), rest)
}

fn drafts(root: &Path, claims: &[Claim], folder: &Folder) -> Result<Vec<Change>, Box<dyn Error>> {
    let changes = folder.changes()?;
    let mut faults = faults(&changes, claims, |node| {
        // YAML folds a line, so the text is read as the engine reads it.
        let whole = asking::whole(root, node)?;
        Ok(format!("{whole}\n{}", tsom_core::node_file(root, node)?))
    })?;
    if is_trial(claims) {
        let parts_of = |node: &str| tsom_core::node_parts(root, node);
        faults.extend(faults_of_written(claims, &parts_of)?);
    }
    if faults.is_empty() {
        Ok(changes)
    } else {
        Err(faults.join("\n").into())
    }
}

/// Whether the sentences were written for the trial of long nodes ("A node that is too long"). It has its own bar.
fn is_trial(claims: &[Claim]) -> bool {
    claims.iter().any(|one| one.file == "claims.json")
}

/// The file that the engine is told a claim stands in. tsom asks only about a file of a work, and a sentence of the trial
/// stands in none. So it is asked about as if a writer had just put it in the first one.
fn file_of(root: &Path, claim: &Claim) -> Result<String, Box<dyn Error>> {
    if !is_trial(std::slice::from_ref(claim)) {
        return Ok(claim.file.clone());
    }
    let project = tsom_core::open_project(root)?;
    // The engine refuses a project with no work, and a work with no file. So there is a first one.
    let first = project.works.iter().flat_map(|work| &work.files).next();
    Ok(first.ok_or("tsom.toml names no file")?.file.clone())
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

/// Shows a person what they decide: the warnings about the claims as they are, in turn with the softer sentences. The bar
/// of the trial asks nothing of the softer ones, so they are left out there.
pub fn read(
    folder: &Folder,
    parts_of: Parts<'_>,
    desk: &mut Desk<impl BufRead, impl Write>,
) -> Result<(), Box<dyn Error>> {
    let all = folder.all_checked()?;
    let written = folder.written()?;
    let items = items(&all, written.is_some());
    let cited = items.iter().flat_map(|(_, said, _)| &said.evidence);
    let nodes = nodes(cited.map(|(node, _)| node.clone()), parts_of)?;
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
            let mut judged = vec![("SENTENCE".to_owned(), said.asked().to_owned())];
            let mut sought = words.clone();
            let mut because = String::new();
            let question = match of {
                What::Warning => {
                    judged.push(("SAID TO GO TOO FAR".to_owned(), words.clone()));
                    let reason = said.warning.as_ref().map(|one| one.reason.clone());
                    let reason = reason.unwrap_or_default();
                    sought = format!("{sought} {reason}");
                    because.clone_from(&reason);
                    judged.push(("BECAUSE".to_owned(), reason));
                    "Do these words say more than the nodes?"
                }
                What::Softer => {
                    judged.push(("SOFTER".to_owned(), words.clone()));
                    "Does the softer one say no more than the nodes, and still make the point?"
                }
            };
            let of_trial = written
                .iter()
                .flatten()
                .find(|one| one.sentence == said.sentence);
            // The paragraph can be too long to show. Then the words themselves say which part to show.
            let quotes = of_trial.map_or(&said.evidence, |claim| &claim.quotes);
            let mut pointed_at: Vec<Part> = under("THE SENTENCE QUOTES", quotes).collect();
            if let Some(claim) = of_trial {
                pointed_at.extend(under("THE NODE ALSO SAYS", &claim.rests_on));
            }
            if let Some(change) = &said.change {
                pointed_at.push(("THE NODE ALSO SAYS".to_owned(), change.shown_by.clone()));
            }
            let cited: BTreeSet<String> =
                said.evidence.iter().map(|(node, _)| node.clone()).collect();
            let cited: Vec<String> = cited.into_iter().collect();
            judged.push(("IT CITES".to_owned(), cited.join(", ")));
            let sought = Words::of(&sought);
            // What the person sees is chosen by the words to judge. The reason adds one passage and takes none away.
            let (mut passages, rest) = sides(
                &cited,
                &nodes,
                &pointed_at,
                OTHERS_TO_READ,
                &Words::of(words),
            );
            let near = layout::bearing(&rest, &[], rest.len(), &Words::of(&because));
            let near = near.into_iter().find(|(_, text)| {
                let is_shown = |(_, shown): &Part| shown == text;
                !passages.iter().any(is_shown)
            });
            passages
                .extend(near.map(|(at, text)| (at.replace("ELSEWHERE", "NEAR THE REASON"), text)));
            Some(Card {
                left: open.len(),
                judged,
                sought,
                passages,
                rest,
                question,
                yes: say(true),
                no: say(false),
            })
        },
        |opinions| folder.keep_opinions(opinions),
        desk,
    )
}

/// What a person judges, with the two kinds in turn.
fn items(all: &[Checked], is_trial: bool) -> Vec<(What, &Said, String)> {
    let (mut warnings, mut softer) = (Vec::new(), Vec::new());
    for checked in all {
        for said in checked.about(false) {
            if let Some(warning) = &said.warning {
                warnings.push((What::Warning, said, warning.words.join(" / ")));
            }
        }
        if !is_trial {
            let offered = checked.softer().into_iter();
            softer.extend(offered.map(|(said, softer)| (What::Softer, said, softer.to_owned())));
        }
    }
    warnings.sort_by_key(|(_, said, words)| reading::mixed(&[said.asked(), words]));
    let (mut warnings, mut softer) = (warnings.into_iter(), softer.into_iter());
    let mut items = Vec::new();
    loop {
        let two = [warnings.next(), softer.next()];
        if two.iter().all(Option::is_none) {
            return items;
        }
        items.extend(two.into_iter().flatten());
    }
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
    fn of(checked: &Checked, opinions: &[Opinion], is_trial: bool) -> Self {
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
            // At most 1 of the 10 in the trial, and fewer than one in ten of the claims.
            may_be_false: if is_trial {
                checked.as_it_is / 10
            } else {
                checked.as_it_is.saturating_sub(1) / 10
            },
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
    let is_trial = folder.written()?.is_some();
    for checked in folder.all_checked()? {
        let bar = Bar::of(&checked, &opinions, is_trial);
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
        if is_trial {
            continue;
        }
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
            // The trial needs its ten, so a pair is written again until the person agrees to it.
            Standing::Left if !is_trial(claims) => {}
            Standing::Waits | Standing::Again | Standing::Left => {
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
    let files: Vec<String> = left
        .iter()
        .map(|one| file_of(root, one.claim))
        .collect::<Result<_, _>>()?;
    let left: Vec<(&Question, String)> = left.into_iter().zip(files).collect();
    let run = asking::run(
        model,
        limit,
        key,
        &left,
        |(one, _)| {
            let quotes = one.claim.quotes.iter();
            quotes
                .map(|(node, span)| {
                    let found = tsom_core::evidence(root, node, span)?;
                    Ok((node.clone(), found.passage.unwrap_or_default()))
                })
                .collect::<Result<Vec<_>, tsom_core::Error>>()
        },
        |asker, (one, file), _| asker.check_wording(root, file, one.text(), &cited(one.claim)),
        |(one, _), evidence, found, time, spent| {
            let (found, failed) = match found {
                Ok(found) => (Some(found), None),
                Err(why) => (None, Some(why.to_string())),
            };
            let warning = found.and_then(|found: Wording| found.warning);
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
    use crate::claims::Written;
    use crate::reading::tests::desk;

    fn folder() -> (tempfile::TempDir, Folder) {
        let place = tempfile::tempdir().unwrap();
        let folder = Folder::open(place.path()).unwrap();
        (place, folder)
    }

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
            rests_on: Vec::new(),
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
        let bar = Bar::of(&all, &[], false);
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
                ..Bar::of(&all, &[], false)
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
            false,
        );
        assert_eq!(
            (bar.false_warnings, bar.real_faults, bar.warnings_open),
            (1, 2, 1)
        );
    }

    fn a_node(_: &str) -> Result<Vec<Part>, tsom_core::Error> {
        let parts = [("description", "It fell."), ("value", "36.6")];
        Ok(parts
            .map(|(key, words)| (key.to_owned(), words.to_owned()))
            .to_vec())
    }

    fn typed(folder: &Folder, keys: &str) -> String {
        let mut desk = desk(keys);
        read(folder, &a_node, &mut desk).unwrap();
        desk.seen()
    }

    #[test]
    fn a_person_reads_ten_in_a_sitting_and_the_two_kinds_take_turns() {
        let mut answers = Vec::new();
        for at in 0..25 {
            let sentence = format!("It fell {at}.");
            answers.push(said(&sentence, true, &["All"], Some("Softer.")));
            if at < 3 {
                answers.push(said(&sentence, false, &["One"], Some("Not read.")));
            }
        }
        let mut all = checked(answers);
        let (_place, folder) = folder();
        folder.keep_checked(&all).unwrap();
        let seen = typed(&folder, &"y\n".repeat(40));
        let opinions = folder.opinions().unwrap();
        let kinds: Vec<What> = opinions.iter().map(|one| one.of).collect();
        assert_eq!(kinds.len(), 10);
        assert_eq!(kinds[..6], [What::Warning, What::Softer].repeat(3));
        assert!(seen.contains("THE SENTENCE QUOTES") && !seen.contains("Not read."));
        assert!(!seen.to_lowercase().contains("claude"));
        // The quotation does not hold the value, and one key shows it.
        assert!(!seen.contains("36.6") && typed(&folder, "m\n").contains("36.6"));
        typed(&folder, &"y\n".repeat(40));
        typed(&folder, &"y\n".repeat(40));
        let opinions = folder.opinions().unwrap();
        let bar = Bar::of(&all, &opinions, false);
        assert_eq!(opinions.len(), 23);
        assert_eq!(
            (bar.softer, bar.softer_open, bar.softer_needed),
            (20, 0, 15)
        );
        // With a question left to ask, which are the first twenty is not known.
        all.changed += 1;
        assert_eq!(items(&[all], false).len(), 3);
    }

    #[test]
    fn a_person_sees_the_quoted_words_and_a_place_to_check_the_reason_against() {
        let (place, folder) = folder();
        // Twenty of these fill an excerpt, so one without the quoted words is as good unless they are asked for.
        let long = "Nothing is said of that. ".repeat(40);
        let paragraph = format!("{long}It fell. {long}");
        let mut one = written();
        one.cites[0].span = "It fell.".to_owned();
        let file = serde_json::to_string(&[one]).unwrap();
        std::fs::write(place.path().join("claims.json"), file).unwrap();
        let mut warned = said("One.", false, &["One"], None);
        warned.evidence[0].1.clone_from(&paragraph);
        if let Some(warning) = &mut warned.warning {
            warning.reason = "The ferry was full.".to_owned();
        }
        folder.keep_checked(&checked(vec![warned])).unwrap();
        let parts = |_: &str| {
            let parts = [
                ("description", paragraph.as_str()),
                ("value", "36.6"),
                ("note", "A ferry ran."),
            ];
            Ok(parts
                .map(|(key, words)| (key.to_owned(), words.to_owned()))
                .to_vec())
        };
        let mut desk = desk("q\n");
        read(&folder, &parts, &mut desk).unwrap();
        let seen = desk.seen();
        assert!(seen.contains("It fell."), "{seen}");
        assert!(seen.contains("NEAR THE REASON, in note") && seen.contains("A *ferry* ran."));
    }

    fn written() -> Written {
        let cited = |node: &str, span: &str| Cited {
            node: node.to_owned(),
            span: span.to_owned(),
        };
        Written {
            sentence: "One.".to_owned(),
            cites: vec![cited("a/one", "It fell.")],
            rests_on: vec![cited("a/one", "36.6")],
        }
    }

    #[test]
    fn a_sentence_of_the_trial_rests_on_two_places_that_its_node_holds() {
        let see = |spoil: fn(&mut Written)| {
            let mut one = written();
            spoil(&mut one);
            faults_of_written(&[one.claim(1)], &a_node).unwrap()
        };
        assert_eq!(see(|_| ()), Vec::<String>::new());
        for (faults, said) in [
            (see(|one| one.sentence = "One.\n".to_owned()), "line breaks"),
            (see(|one| one.cites.clear()), "does not quote"),
            (see(|one| one.rests_on.clear()), "does not quote"),
            (
                see(|one| one.rests_on[0].span = "37".to_owned()),
                "does not hold: 37",
            ),
            (
                see(|one| one.cites[0].span = String::new()),
                "does not hold",
            ),
            (
                see(|one| one.rests_on[0].span = "fell".to_owned()),
                "that it quotes",
            ),
        ] {
            assert!(
                faults.iter().any(|one| one.contains(said)),
                "{said}: {faults:?}"
            );
        }
    }

    #[test]
    fn a_sentence_of_the_trial_is_asked_about_as_if_it_stood_in_a_work() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/example");
        let file = file_of(&root, &written().claim(1)).unwrap();
        let project = tsom_core::open_project(&root).unwrap();
        let files = project.works.iter().flat_map(|work| &work.files);
        assert!(files.map(|one| &one.file).any(|one| *one == file), "{file}");
        assert_eq!(file_of(&root, &claim("One.")).unwrap(), "a.yml");
        let empty = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(empty.path().join(".yidam/corpus")).unwrap();
        std::fs::write(empty.path().join("tsom.toml"), "").unwrap();
        let refused = file_of(empty.path(), &written().claim(1)).unwrap_err();
        assert!(refused.to_string().contains("names no work"), "{refused}");
    }

    #[test]
    fn the_trial_has_its_own_bar_and_its_ten_pairs_are_all_needed() {
        let all = Checked {
            changed: 10,
            as_it_is: 10,
            ..Checked::default()
        };
        let bar = Bar::of(&all, &[], true);
        assert_eq!((bar.finds_needed, bar.may_be_false), (8, 1));
        assert_eq!(Bar::of(&all, &[], false).may_be_false, 0);

        let claims = [written().claim(1)];
        let change = change("One.", Kind::Size);
        let refused = |changed: &str| Ruling {
            sentence: "One.".to_owned(),
            changed: changed.to_owned(),
            agrees: false,
        };
        let changes = std::slice::from_ref(&change);
        let agreed = [refused("x"), ruling(&change, true)];
        assert_eq!(questions(&claims, changes, &agreed).unwrap().len(), 2);
        assert!(questions(&claims, changes, &[refused("x"), refused("y")]).is_err());
    }

    #[test]
    fn a_reading_of_the_trial_has_warnings_alone_and_shows_the_place_that_is_not_quoted() {
        let (place, folder) = folder();
        let file = serde_json::to_string(&[written()]).unwrap();
        std::fs::write(place.path().join("claims.json"), file).unwrap();
        folder
            .keep_checked(&checked(vec![
                said("One.", false, &["One"], None),
                said("One.", true, &["All"], Some("Softer.")),
            ]))
            .unwrap();
        let seen = typed(&folder, "y\ny\n");
        assert!(seen.contains("THE NODE ALSO SAYS") && seen.contains("36.6"));
        assert!(!seen.contains("NEAR THE REASON"));
        assert!(!seen.contains("Softer.") && seen.contains("nothing left"));
    }

    #[test]
    fn a_person_rules_on_each_draft_once() {
        let (claims, changes) = four();
        let (_place, folder) = folder();
        let type_in = |keys: &str| {
            let mut desk = desk(keys);
            rule_on(&claims, &changes, &folder, &a_node, &mut desk).unwrap();
            desk.seen()
        };
        let seen = type_in("y\nn\nb\ny\nn\nq\n");
        assert!(seen.contains("All of it") && seen.contains("AGAINST THE CHANGE"));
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
