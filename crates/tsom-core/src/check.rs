//! `tsom check`: compiles the claims, runs yidam, and puts each finding back at its file and line.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::anchor::Claim;
use crate::manifest::Manifest;
use crate::{Error, anchor, build, yidam};

/// Who found something. tsom's own checks cover only the form of an anchor.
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
    /// From 1. The cite line, when the finding is about one anchor. Otherwise the sentence's.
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
    manifest.refuse_unbuilt()?;
    let files = manifest.files(root)?;

    let mut claims = BTreeMap::new();
    let mut taken = BTreeSet::new();
    let mut findings = Vec::new();
    let (mut count, mut failing) = (0, 0);
    for file in &files {
        if !file.ends_with(".md") {
            return Err(Error::NotBuilt {
                place: file.clone(),
                what: "a file that is not Markdown",
            });
        }
        let path = root.join(file);
        let text = fs::read_to_string(&path).map_err(|source| Error::read(&path, source))?;
        let page = anchor::read(&text);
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
            message: fault.message.to_owned(),
        }));
        for claim in page.claims {
            if claim.anchors.is_empty() {
                // Its fault is found, and nothing is left for yidam to check.
                failing += 1;
                continue;
            }
            let path = build::artifact_path(file, &claim, &mut taken);
            claims.insert(path, (file.clone(), claim));
        }
    }

    let binary = yidam::find(root)?;
    build::write(root, manifest.reach(), &claims)?;
    let report = yidam::derive_check(&binary, root)?;
    if !report.passed && !has_error(&report) {
        return Err(Error::Unexplained);
    }

    // `[derive] paths` may name the corpus's own artifacts too. Those are not the manuscript's.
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
        findings.extend(derivation.findings.into_iter().map(|finding| Finding {
            file: file.clone(),
            line: line_of(claim, finding.node.as_deref()),
            finder: Finder::Yidam,
            check: finding.check,
            severity: finding.severity,
            node: finding.node,
            message: finding.message,
        }));
    }
    if let Some(path) = unreported.first() {
        return Err(Error::NotReported {
            path: (*path).clone(),
        });
    }
    // A stable sort, so that yidam's findings on one anchor keep their order.
    findings.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    // Two sentences may share a footnote, and yidam then says the same thing of its anchor twice.
    let mut said = BTreeSet::new();
    findings.retain(|finding| {
        finding.node.is_none()
            || said.insert((
                finding.file.clone(),
                finding.line,
                finding.check.clone(),
                finding.message.clone(),
            ))
    });
    Ok(CheckReport {
        files: files.len(),
        claims: count,
        failing,
        findings,
        yidam: report.yidam.version,
        notes: report.notes,
    })
}

/// Where a finding goes: the cite line of the node it names, and otherwise the sentence.
///
/// yidam names the node and not the span. When a claim quotes one node twice, the sentence is the nearest sure place.
fn line_of(claim: &Claim, node: Option<&str>) -> usize {
    let mut lines = claim
        .anchors
        .iter()
        .filter(|anchor| Some(anchor.node.as_str()) == node)
        .map(|anchor| anchor.line);
    match (lines.next(), lines.next()) {
        (Some(line), None) => line,
        _ => claim.line,
    }
}

fn has_error(report: &yidam::Report) -> bool {
    report
        .derivations
        .iter()
        .flat_map(|derivation| &derivation.findings)
        .any(|finding| finding.severity == ERROR)
}
