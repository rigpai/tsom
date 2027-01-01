//! `tsom check`: compiles the anchors, runs yidam, and puts each finding back at its file and line.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::manifest::Manifest;
use crate::{Error, anchor, build, yidam};

/// Who found something. tsom's own checks cover only the form of an anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finder {
    Tsom,
    Yidam,
}

/// One thing the check says about one anchor.
#[derive(Debug, PartialEq, Eq)]
pub struct Finding {
    /// The manuscript's file, relative to the root.
    pub file: String,
    /// The line of the anchor's cite line, from 1.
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
    pub anchors: usize,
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

    /// How many anchors have an error, whether in their form or from yidam.
    #[must_use]
    pub fn failing(&self) -> usize {
        self.findings
            .iter()
            .filter(|finding| finding.is_error())
            .map(|finding| (&finding.file, finding.line))
            .collect::<BTreeSet<_>>()
            .len()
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

    let mut anchors = BTreeMap::new();
    let mut findings = Vec::new();
    let mut count = 0;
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
        count += page.anchors.len() + page.faults.len();
        findings.extend(page.faults.into_iter().map(|fault| Finding {
            file: file.clone(),
            line: fault.line,
            finder: Finder::Tsom,
            check: fault.check.to_owned(),
            severity: ERROR.to_owned(),
            node: None,
            message: fault.message.to_owned(),
        }));
        for anchor in page.anchors {
            let path = build::artifact_path(file, anchor.line);
            anchors.insert(path, (file.clone(), anchor));
        }
    }

    let binary = yidam::find(root)?;
    build::write(root, manifest.reach(), &anchors)?;
    let report = yidam::derive_check(&binary, root)?;
    if !report.passed && !has_error(&report) {
        return Err(Error::Unexplained);
    }

    // `[derive] paths` may name the corpus's own artifacts too. Those are not the manuscript's.
    let mut unreported = anchors.keys().collect::<BTreeSet<_>>();
    for derivation in report.derivations {
        let Some((file, anchor)) = anchors.get(&derivation.path) else {
            continue;
        };
        unreported.remove(&derivation.path);
        findings.extend(derivation.findings.into_iter().map(|finding| Finding {
            file: file.clone(),
            line: anchor.line,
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
    Ok(CheckReport {
        files: files.len(),
        anchors: count,
        findings,
        yidam: report.yidam.version,
        notes: report.notes,
    })
}

fn has_error(report: &yidam::Report) -> bool {
    report
        .derivations
        .iter()
        .flat_map(|derivation| &derivation.findings)
        .any(|finding| finding.severity == ERROR)
}
