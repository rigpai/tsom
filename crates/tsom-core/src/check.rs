//! `tsom check`: compiles the claims, runs yidam, and puts each finding back at its file and line.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::anchor::{Claim, Page};
use crate::manifest::Manifest;
use crate::parts::Part;
use crate::{Error, anchor, build, yaml, yidam};

/// Who found something. tsom's own checks cover only the form of a claim, and the parts that a destination requires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finder {
    Tsom,
    Yidam,
}

/// One thing the check says about one claim, or about one of its anchors.
#[derive(Debug, PartialEq, Eq)]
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

/// The verdict on every work in `tsom.toml`.
#[derive(Debug)]
pub struct CheckReport {
    pub files: usize,
    pub claims: usize,
    /// How many claims have an error, whether in an anchor's form or from yidam.
    pub failing: usize,
    /// How many files lack a part that a destination requires.
    pub lacking: usize,
    /// In the order of the files, then of the lines.
    pub findings: Vec<Finding>,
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
    let (mut count, mut failing) = (0, 0);
    let mut lacking = 0;
    for (file, works) in &files {
        let demands = manifest.demands(works);
        let read: fn(&str) -> Page = match file.rsplit_once('.') {
            Some((_, "md")) => anchor::read,
            Some((_, "yml" | "yaml")) => yaml::read,
            _ => {
                return Err(Error::NotBuilt {
                    place: file.clone(),
                    what: "a file that is neither Markdown nor YAML",
                });
            }
        };
        let path = root.join(file);
        let text = fs::read_to_string(&path).map_err(|source| Error::read(&path, source))?;
        let page = read(&text);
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
        count += page.claims.len();
        findings.extend(page.faults.into_iter().map(|fault| Finding {
            file: file.clone(),
            line: fault.line,
            finder: Finder::Tsom,
            check: fault.check.to_owned(),
            severity: ERROR.to_owned(),
            node: None,
            message: fault.message.into_owned(),
        }));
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
        for mut claim in page.claims {
            claim.reach = claim.reach.max(demands.reach);
            if claim.broken && claim.anchors.is_empty() {
                // Its fault is found, and nothing is left for yidam to check.
                failing += 1;
                continue;
            }
            let path = build::artifact_path(file, &claim, &mut taken);
            claims.insert(path, (file.clone(), claim));
        }
    }

    let binary = yidam::find(root)?;
    build::write(root, &claims)?;
    let report = yidam::derive_check(&binary, root)?;
    if !report.passed && !has_error(&report) {
        return Err(Error::Unexplained);
    }

    // `[derive] paths` may name the corpus's own artifacts too. Those are not the manuscript's.
    let mut said = BTreeSet::new();
    let mut unreported = claims.keys().collect::<BTreeSet<_>>();
    for derivation in report.derivations {
        let Some((file, claim)) = claims.get(&derivation.path) else {
            continue;
        };
        unreported.remove(&derivation.path);
        if claim.broken
            || derivation
                .findings
                .iter()
                .any(|finding| finding.severity == ERROR)
        {
            failing += 1;
        }
        let found: Vec<Finding> = derivation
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
        claims: count,
        failing,
        lacking,
        findings,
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
