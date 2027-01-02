//! Runs the corpus's yidam, and reads its report (RFC-0001, section 9).
//!
//! yidam gives every verdict. This module takes no dependency on its crates: it reads the JSON that the command prints.

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::Error;

/// The report of `yidam derive check --format json`. Fields that tsom does not use are ignored.
#[derive(Debug, Deserialize)]
pub(crate) struct Report {
    pub yidam: Version,
    pub derivations: Vec<Derivation>,
    /// Whether yidam said that every gate passed.
    #[serde(skip)]
    pub passed: bool,
    /// What yidam said beside its report. It warns there when it is not the version that the corpus pins.
    #[serde(skip)]
    pub notes: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Version {
    pub version: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Derivation {
    pub path: String,
    /// The weakest standing beneath the claim.
    pub tier: Option<String>,
    /// One for each citation, in its order.
    #[serde(default)]
    pub spans: Vec<Span>,
    pub findings: Vec<Finding>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Span {
    pub node: String,
    pub standing: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Finding {
    pub check: String,
    pub severity: String,
    pub node: Option<String>,
    pub message: String,
}

/// Where the corpus's yidam is.
pub(crate) fn find(root: &Path) -> Result<PathBuf, Error> {
    let shims = env::var_os("MISE_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|home| home.join(".local/share/mise")))
        .map(|data| data.join("shims"));
    search(root, env::var_os("YIDAM_BIN"), env::var_os("PATH"), shims).ok_or(Error::NoYidam)
}

fn search(
    root: &Path,
    setting: Option<OsString>,
    path: Option<OsString>,
    shims: Option<PathBuf>,
) -> Option<PathBuf> {
    let name = format!("yidam{}", env::consts::EXE_SUFFIX);
    let on_path: Vec<PathBuf> = path
        .map(|path| env::split_paths(&path).collect())
        .unwrap_or_default();
    std::iter::once(root.join(".yidam/bin").join(&name))
        .chain(setting.map(PathBuf::from))
        .chain(
            on_path
                .into_iter()
                .chain(shims)
                .map(|folder| folder.join(&name)),
        )
        .find(|file| file.is_file())
}

/// Runs `yidam derive check` over the corpus at `root`.
pub(crate) fn derive_check(yidam: &Path, root: &Path) -> Result<Report, Error> {
    let (code, mut report, notes): (_, Report, _) = ask(
        yidam,
        root,
        "derive",
        &["check", "--format", "json"],
        &[0, 1],
    )?;
    report.passed = code == 0;
    report.notes = notes;
    Ok(report)
}

/// The part of `yidam show --format json` that tsom reads.
#[derive(Debug, Deserialize)]
pub(crate) struct Shown {
    pub label: Option<String>,
    /// The node's file.
    pub content: String,
}

pub(crate) fn show(yidam: &Path, root: &Path, node: &str) -> Result<Shown, Error> {
    // After `--`, a name from a manuscript is never read as an option.
    let (_, shown, _) = ask(yidam, root, "show", &["--format", "json", "--", node], &[0])?;
    Ok(shown)
}

/// How much of each node `yidam retrieve` gives.
#[derive(Clone, Copy)]
pub(crate) enum Show {
    /// Some words around those that matched, for a person to look through.
    Snippet,
    /// The whole passage that matched.
    Passage,
}

/// The part of `yidam retrieve --format json` that tsom reads.
#[derive(Debug, Deserialize)]
pub(crate) struct Retrieved {
    pub results: Vec<Found>,
    pub absence: Option<Absence>,
    /// Whether it searched by words alone.
    #[serde(default)]
    pub degraded: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Found {
    pub id: String,
    pub label: Option<String>,
    /// The node's file. Without it, no private path can be told from an open one.
    #[serde(default)]
    pub path: String,
    pub text: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Absence {
    pub message: String,
}

pub(crate) fn retrieve(
    yidam: &Path,
    root: &Path,
    query: &str,
    count: usize,
    show: Show,
) -> Result<Retrieved, Error> {
    // After `--`, what the writer looks for is never read as an option.
    let count = count.to_string();
    let mut args = vec!["--format", "json", "--k", &count];
    if matches!(show, Show::Passage) {
        args.extend(["--text", "passage"]);
    }
    args.extend(["--", query]);
    let (_, found, _) = ask(yidam, root, "retrieve", &args, &[0])?;
    Ok(found)
}

/// The part of `yidam claims --format json` that tsom reads.
#[derive(Debug, Deserialize)]
pub(crate) struct Claims {
    pub claims: Vec<Stated>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Stated {
    /// The catalog entries of the node.
    #[serde(default)]
    pub sources: Vec<String>,
}

pub(crate) fn claims(yidam: &Path, root: &Path, node: &str) -> Result<Claims, Error> {
    // Every claim names the same entries, so one is enough.
    let node = format!("--node={node}");
    let (_, claims, _) = ask(
        yidam,
        root,
        "claims",
        &["--format", "json", "--k", "1", &node],
        &[0],
    )?;
    Ok(claims)
}

/// Runs yidam, and reads what it printed. Returns its exit code, its answer, and what it said beside that.
///
/// An exit code that is not in `answers` means that there is no answer.
fn ask<T: DeserializeOwned>(
    yidam: &Path,
    root: &Path,
    command: &str,
    args: &[&str],
    answers: &[i32],
) -> Result<(i32, T, String), Error> {
    let output = Command::new(yidam)
        .arg(command)
        .arg("--root")
        .arg(root)
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|source| Error::YidamStart {
            path: yidam.to_path_buf(),
            source,
        })?;
    let notes = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let failed = || Error::YidamFailed {
        path: yidam.to_path_buf(),
        status: output.status.to_string(),
        stderr: notes.clone(),
    };
    let Some(code) = output.status.code().filter(|code| answers.contains(code)) else {
        return Err(failed());
    };
    let answer = read(&output.stdout).map_err(|error| match error {
        // A tool in front of yidam, such as a mise shim, also exits with 1. What it said is the reason.
        ReadError::Json(_) if code != 0 && !notes.is_empty() => failed(),
        ReadError::Json(error) => Error::YidamReport {
            path: yidam.to_path_buf(),
            message: error.to_string(),
        },
        ReadError::Format(version) => Error::YidamFormat(version),
    })?;
    Ok((code, answer, notes))
}

#[derive(Debug)]
enum ReadError {
    Json(serde_json::Error),
    Format(String),
}

/// Reads the format version first. tsom knows no other field of a version it does not know.
fn read<T: DeserializeOwned>(json: &[u8]) -> Result<T, ReadError> {
    #[derive(Deserialize)]
    struct Format {
        format_version: String,
    }
    let Format { format_version } = serde_json::from_slice(json).map_err(ReadError::Json)?;
    if format_version.split('.').next() != Some("1") {
        return Err(ReadError::Format(format_version));
    }
    serde_json::from_slice(json).map_err(ReadError::Json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_format_version_is_read_first() {
        for (json, known) in [
            (r#"{"format_version":"2","new":true}"#, false),
            (r#"{"format_version":"10","new":true}"#, false),
            (
                r#"{"format_version":"1","yidam":{"version":"9"},"derivations":[],"new":1}"#,
                true,
            ),
            (
                r#"{"format_version":"1.4","yidam":{"version":"9"},"derivations":[]}"#,
                true,
            ),
        ] {
            let report = read::<Report>(json.as_bytes());
            assert_eq!(report.is_ok(), known, "{json}");
            assert!(
                known || matches!(report, Err(ReadError::Format(_))),
                "{json}"
            );
        }
        assert!(matches!(read::<Report>(b"{}"), Err(ReadError::Json(_))));
    }

    #[test]
    fn the_corpus_own_yidam_comes_first_then_the_setting_then_the_path_then_the_shims() {
        let root = tempfile::tempdir().unwrap();
        let name = format!("yidam{}", env::consts::EXE_SUFFIX);
        let places = [".yidam/bin", "set", "path", "shims"]
            .map(|folder| root.path().join(folder).join(&name));
        for file in &places {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
        let look = || {
            search(
                root.path(),
                Some(places[1].clone().into()),
                Some(root.path().join("path").into()),
                Some(root.path().join("shims")),
            )
        };
        for file in &places {
            assert_eq!(look().as_ref(), Some(file));
            fs::remove_file(file).unwrap();
        }
        assert_eq!(look(), None);
    }
}
