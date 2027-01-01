//! `tsom check`: compiles the claims, runs yidam, and puts each finding back at its file and line.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::anchor::{Claim, Format};
use crate::manifest::{Manifest, Reach};
use crate::parts::Part;
use crate::{Error, anchor, build, yaml, yidam};

/// Who found something. tsom's own checks cover only the form of a claim, and the parts that a destination requires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Finder {
    Tsom,
    Yidam,
}

/// One thing the check says about one claim, or about one of its anchors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    /// The manuscript's file, relative to the root.
    pub file: String,
    /// From 1. The cite line, when the finding is about one anchor. Otherwise the line of the claim.
    pub line: usize,
    pub finder: Finder,
    /// The check's name, such as `derive-span-drift`.
    pub check: String,
    /// As its finder wrote it. Only `error` fails the check.
    pub severity: String,
    pub node: Option<String>,
    pub message: String,
}

impl Finding {
    #[must_use]
    pub fn is_error(&self) -> bool {
        self.severity == ERROR
    }
}

/// What the check says of one claim.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Verdict {
    pub file: String,
    /// The claim's place in [`crate::Document::claims`].
    pub claim: usize,
    pub line: usize,
    /// The reach that the claim was held to.
    pub reach: Reach,
    /// As yidam said it. `None` when nothing was left to check.
    pub tier: Option<String>,
    /// The standing of each anchor, in the claim's order. `None` when yidam said none.
    pub standings: Vec<Option<String>>,
    /// Whether the claim has an error, in its form or from yidam.
    pub failed: bool,
    /// The faults in its form, and then what yidam said of it. Two claims may share an anchor, and each then has its
    /// findings.
    pub findings: Vec<Finding>,
    pub destinations: Vec<Admission>,
}

/// Whether a destination admits a claim.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Admission {
    pub destination: String,
    pub reach: Reach,
    /// As yidam said it. `None` when it gave the claim no tier, or when nothing was left to check.
    pub admits: Option<bool>,
}

impl Verdict {
    /// Keeps what yidam said of the claim at `reach`, for the destinations that set it.
    fn admit(&mut self, reach: Reach, said: &yidam::Derivation) {
        let is_beyond = said
            .findings
            .iter()
            .any(|finding| finding.check == BEYOND_REACH);
        // With no tier, yidam weighed nothing, so its silence admits nothing.
        let admits = (is_beyond || said.tier.is_some()).then_some(!is_beyond);
        for destination in &mut self.destinations {
            if destination.reach == reach {
                destination.admits = admits;
            }
        }
    }
}

/// A claim at a reach that is not its own.
struct Question {
    /// The path of the claim's own artifact.
    claim: String,
    /// The place of its verdict.
    verdict: usize,
    reach: Reach,
}

/// yidam's finding that a claim is too weak for its reach.
const BEYOND_REACH: &str = "derive-beyond-reach";

/// The verdict on every work in `tsom.toml`.
#[derive(Debug, Serialize)]
pub struct CheckReport {
    pub files: usize,
    pub claims: usize,
    /// How many claims have an error, whether in an anchor's form or from yidam.
    pub failing: usize,
    /// How many files lack a part that a destination requires.
    pub lacking: usize,
    /// In the order of the files, then of the lines.
    pub findings: Vec<Finding>,
    /// One for each claim, in the order of the files, then of the claims.
    pub verdicts: Vec<Verdict>,
    /// The version of the yidam that gave the verdict.
    pub yidam: String,
    /// What yidam said beside its report.
    pub notes: String,
}

impl CheckReport {
    #[must_use]
    pub fn passed(&self) -> bool {
        !self.findings.iter().any(Finding::is_error)
    }
}

const ERROR: &str = "error";

/// Checks every work in `tsom.toml` against the corpus at `root`.
///
/// # Errors
///
/// Returns an error when the check could not run. A manuscript that fails is a report, not an error.
pub fn check(root: &Path) -> Result<CheckReport, Error> {
    let manifest = Manifest::load(root)?;
    let files = manifest.files(root)?;

    let mut claims = BTreeMap::new();
    let mut taken = BTreeSet::new();
    let mut findings = Vec::new();
    let mut verdicts: Vec<Verdict> = Vec::new();
    // By the path of the claim's artifact.
    let mut places = BTreeMap::new();
    // A claim is held to one reach. These ask yidam about the other reaches of its destinations, and only about those.
    let mut questions = BTreeMap::new();
    let mut lacking = 0;
    for (file, works) in &files {
        let demands = manifest.demands(works);
        let format = anchor::format(file)?;
        let path = root.join(file);
        let text = fs::read_to_string(&path).map_err(|source| Error::read(&path, source))?;
        let page = match format {
            Format::Markdown => anchor::read(&text),
            Format::Yaml => yaml::read(&text),
        };
        if let Some(line) = page.older {
            return Err(Error::Older {
                place: format!("{file}:{line}"),
            });
        }
        if let Some((line, what)) = page.not_built.first() {
            return Err(Error::NotBuilt {
                place: format!("{file}:{line}"),
                what,
            });
        }
        let faults: Vec<Finding> = page
            .faults
            .into_iter()
            .map(|fault| Finding {
                file: file.clone(),
                line: fault.line,
                finder: Finder::Tsom,
                check: fault.check.to_owned(),
                severity: ERROR.to_owned(),
                node: None,
                message: fault.message.into_owned(),
            })
            .collect();
        findings.extend(faults.iter().cloned());
        // A file that states no claim, such as a folder's README, is not a document of the work.
        if !page.claims.is_empty() {
            let lacks: Vec<Finding> = demands
                .requires
                .iter()
                .filter_map(|(part, names)| lack(file, &page.parts, part, names))
                .collect();
            lacking += usize::from(!lacks.is_empty());
            findings.extend(lacks);
        }
        for (at, mut claim) in page.claims.into_iter().enumerate() {
            claim.reach = claim.reach.max(demands.reach);
            verdicts.push(Verdict {
                file: file.clone(),
                claim: at,
                line: claim.line,
                reach: claim.reach,
                tier: None,
                standings: vec![None; claim.anchors.len()],
                failed: claim.broken,
                findings: claim.faults.iter().map(|at| faults[*at].clone()).collect(),
                destinations: demands
                    .destinations
                    .iter()
                    .map(|(destination, reach)| Admission {
                        destination: destination.clone(),
                        reach: *reach,
                        admits: None,
                    })
                    .collect(),
            });
            if claim.broken && claim.anchors.is_empty() {
                // Its fault is found, and nothing is left for yidam to check.
                continue;
            }
            let path = build::artifact_path(file, &claim, &mut taken);
            places.insert(path.clone(), verdicts.len() - 1);
            for (_, reach) in &demands.destinations {
                if *reach != claim.reach {
                    let question = Question {
                        claim: path.clone(),
                        verdict: verdicts.len() - 1,
                        reach: *reach,
                    };
                    questions.insert(build::question_path(&path, *reach), question);
                }
            }
            claims.insert(path, (file.clone(), claim));
        }
    }

    let binary = yidam::find(root)?;
    let asked = questions.iter().filter_map(|(path, question)| {
        let (_, claim) = claims.get(&question.claim)?;
        Some((path, claim, question.reach))
    });
    let own = claims
        .iter()
        .map(|(path, (_, claim))| (path, claim, claim.reach));
    build::write(root, own.chain(asked))?;
    let report = yidam::derive_check(&binary, root)?;
    if !report.passed && !has_error(&report) {
        return Err(Error::Unexplained);
    }

    // `[derive] paths` may name the corpus's own artifacts too. Those are not the manuscript's.
    let mut said = BTreeSet::new();
    let mut unreported = claims
        .keys()
        .chain(questions.keys())
        .collect::<BTreeSet<_>>();
    for derivation in report.derivations {
        if let Some(question) = questions.get(&derivation.path) {
            unreported.remove(&derivation.path);
            verdicts[question.verdict].admit(question.reach, &derivation);
            continue;
        }
        let Some((file, claim)) = claims.get(&derivation.path) else {
            continue;
        };
        unreported.remove(&derivation.path);
        if let Some(at) = places.get(&derivation.path) {
            verdicts[*at].admit(claim.reach, &derivation);
        }
        let of_claim: Vec<Finding> = derivation
            .findings
            .into_iter()
            .map(|finding| Finding {
                file: file.clone(),
                line: line_of(claim, &finding.check, finding.node.as_deref()),
                finder: Finder::Yidam,
                check: finding.check,
                severity: finding.severity,
                node: finding.node,
                message: finding.message,
            })
            .collect();
        if let Some(verdict) = places.get(&derivation.path).map(|at| &mut verdicts[*at]) {
            verdict.failed |= of_claim.iter().any(Finding::is_error);
            verdict.tier = derivation.tier;
            let cited = claim.anchors.iter().map(|anchor| &anchor.node);
            if derivation.spans.iter().map(|span| &span.node).eq(cited) {
                let standings = derivation.spans.into_iter().map(|span| span.standing);
                verdict.standings = standings.collect();
            }
            verdict.findings.extend(of_claim.iter().cloned());
        }
        let found: Vec<Finding> = of_claim
            .into_iter()
            // Two sentences may share a footnote, and yidam then says the same thing of its anchor for each. A claim that
            // quotes one node twice may get the same words twice too, and those are two findings.
            .filter(|finding| finding.line == claim.line || !said.contains(&key_of(finding)))
            .collect();
        said.extend(found.iter().map(key_of));
        findings.extend(found);
    }
    if let Some(path) = unreported.first() {
        return Err(Error::NotReported {
            path: (*path).clone(),
        });
    }
    // A stable sort, so that yidam's findings on one anchor keep their order.
    findings.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    Ok(CheckReport {
        files: files.len(),
        claims: verdicts.len(),
        failing: verdicts.iter().filter(|verdict| verdict.failed).count(),
        lacking,
        findings,
        verdicts,
        yidam: report.yidam.version,
        notes: report.notes,
    })
}

/// The finding on a part that the destinations `names` require, when the file does not have it or it is empty.
fn lack(file: &str, parts: &[Part], required: &str, names: &[String]) -> Option<Finding> {
    let found: Vec<&Part> = parts.iter().filter(|part| part.is(required)).collect();
    if found.iter().any(|part| !part.is_empty) {
        return None;
    }
    let (noun, verb) = match names {
        [_] => ("destination", "requires"),
        _ => ("destinations", "require"),
    };
    let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    let names = names.join(" and ");
    let (line, check, fault) = match found.first() {
        Some(part) => (part.line, "required-empty", "it is empty here"),
        None => (
            1,
            "required-missing",
            "this file has no such key or section",
        ),
    };
    Some(Finding {
        file: file.to_owned(),
        line,
        finder: Finder::Tsom,
        check: check.to_owned(),
        severity: ERROR.to_owned(),
        node: None,
        message: format!("the {noun} {names} {verb} `{required}`, and {fault}"),
    })
}

/// What makes a finding of one claim the same as a finding of another.
fn key_of(finding: &Finding) -> (String, usize, String, String) {
    (
        finding.file.clone(),
        finding.line,
        finding.check.clone(),
        finding.message.clone(),
    )
}

/// Where a finding goes: the cite line of the node it names, and otherwise the claim.
///
/// yidam names the node and not the span. When a claim quotes one node twice, the claim is the nearest sure place.
fn line_of(claim: &Claim, check: &str, node: Option<&str>) -> usize {
    let is_named = |name: &String| Some(name.as_str()) == node;
    let lines: Vec<usize> = if check == STALE_ANSWER {
        let answers = claim.answers.iter();
        answers
            .filter(|answer| is_named(&answer.node))
            .map(|answer| answer.line)
            .collect()
    } else {
        let anchors = claim.anchors.iter();
        anchors
            .filter(|anchor| is_named(&anchor.node))
            .map(|anchor| anchor.line)
            .collect()
    };
    match lines[..] {
        [line] => line,
        _ => claim.line,
    }
}

/// yidam's one finding about an answer, and not about a citation.
const STALE_ANSWER: &str = "derive-stale-answer";

fn has_error(report: &yidam::Report) -> bool {
    report
        .derivations
        .iter()
        .flat_map(|derivation| &derivation.findings)
        .any(|finding| finding.severity == ERROR)
}
