//! Writes one derive artifact for each claim (RFC-0001, section 5).

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::Error;
use crate::anchor::Claim;
use crate::manifest::Reach;

const FOLDER: &str = ".tsom";

/// The folder that `[derive] paths` names.
pub(crate) const DERIVE: &str = ".tsom/derive";

/// What `yidam derive check` reads.
#[derive(Serialize)]
struct Artifact<'a> {
    claim: &'a str,
    reach: Reach,
    cites: Vec<Cite<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    answers: Vec<Answered<'a>>,
}

#[derive(Serialize)]
struct Cite<'a> {
    node: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    tag: Option<&'a str>,
    span: &'a str,
}

#[derive(Serialize)]
struct Answered<'a> {
    node: &'a str,
    refusal: &'a str,
    answer: &'a str,
}

/// The path of a claim's artifact, relative to the root. yidam's report names an artifact by it.
///
/// A path that is in `taken` gets a number. Two sentences may share a label, and a label may read `line-3`.
pub(crate) fn artifact_path(file: &str, claim: &Claim, taken: &mut BTreeSet<String>) -> String {
    let document = file.rsplit_once('.').map_or(file, |(name, _)| name);
    let is_plain = |label: &&String| {
        label
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    };
    let name = match claim.label.as_ref().filter(is_plain) {
        Some(label) => label.clone(),
        None => format!("line-{}", claim.line),
    };
    let mut path = format!("{DERIVE}/{document}/{name}.yml");
    let mut number = 1;
    while !taken.insert(path.clone()) {
        number += 1;
        path = format!("{DERIVE}/{document}/{name}.{number}.yml");
    }
    path
}

/// The path of the same claim at another reach. No label holds a full stop, so no other artifact has it.
pub(crate) fn question_path(path: &str, reach: Reach) -> String {
    let path = path.strip_suffix(".yml").unwrap_or(path);
    format!("{path}.{}.yml", reach.name())
}

/// The folder that tsom writes in, which git ignores.
pub(crate) fn folder(root: &Path) -> Result<PathBuf, Error> {
    let folder = root.join(FOLDER);
    if folder.is_symlink() {
        return Err(Error::BuildFolderIsLink(folder));
    }
    save(&folder.join(".gitignore"), "*\n")?;
    Ok(folder)
}

/// Empties the build folder, and writes the artifact of every claim, held to the reach beside it.
pub(crate) fn write<'a>(
    root: &Path,
    claims: impl Iterator<Item = (&'a String, &'a Claim, Reach)>,
) -> Result<(), Error> {
    folder(root)?;
    let derive = root.join(DERIVE);
    match fs::remove_dir_all(&derive) {
        Err(source) if source.kind() != ErrorKind::NotFound => {
            return Err(Error::write(&derive, source));
        }
        _ => {}
    }
    fs::create_dir_all(&derive).map_err(|source| Error::write(&derive, source))?;
    for (path, claim, reach) in claims {
        let artifact = Artifact {
            claim: &claim.text,
            reach,
            cites: claim
                .anchors
                .iter()
                .map(|anchor| Cite {
                    node: &anchor.node,
                    tag: anchor.tag.as_deref(),
                    span: &anchor.span,
                })
                .collect(),
            answers: claim
                .answers
                .iter()
                .map(|answer| Answered {
                    node: &answer.node,
                    refusal: &answer.refusal,
                    answer: &answer.answer,
                })
                .collect(),
        };
        let path = root.join(path);
        let json = serde_json::to_string_pretty(&artifact)
            .map_err(|error| Error::write(&path, error.into()))?;
        save(&path, &format!("{json}\n"))?;
    }
    Ok(())
}

fn save(path: &Path, text: &str) -> Result<(), Error> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|source| Error::write(folder, source))?;
    }
    fs::write(path, text).map_err(|source| Error::write(path, source))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anchor::Anchor;

    fn claim(label: Option<&str>) -> Claim {
        let anchor = |node: &str, tag: Option<&str>| Anchor {
            line: 5,
            node: node.to_owned(),
            tag: tag.map(str::to_owned),
            span: "It is \"so\":\nwords".to_owned(),
        };
        Claim {
            line: 3,
            text: "So.".to_owned(),
            label: label.map(str::to_owned),
            anchors: vec![anchor("a/b", None), anchor("c/d", Some("open"))],
            reach: Reach::Attributed,
            ..Claim::default()
        }
    }

    /// Writes one claim.
    fn write_one(root: &Path) -> Result<(), Error> {
        let claim = claim(None);
        let path = artifact_path("memo/one.md", &claim, &mut BTreeSet::new());
        write(root, std::iter::once((&path, &claim, claim.reach)))
    }

    #[test]
    fn an_artifact_takes_its_label_and_never_the_place_of_another() {
        let mut taken = BTreeSet::new();
        let mut name = |label| artifact_path("m/one.md", &claim(label), &mut taken);
        assert_eq!(name(Some("due")), ".tsom/derive/m/one/due.yml");
        assert_eq!(name(Some("due")), ".tsom/derive/m/one/due.2.yml");
        assert_eq!(name(None), ".tsom/derive/m/one/line-3.yml");
        assert_eq!(name(Some("line-3")), ".tsom/derive/m/one/line-3.2.yml");
        assert_eq!(name(Some("../é")), ".tsom/derive/m/one/line-3.3.yml");
    }

    #[test]
    fn a_build_holds_this_check_and_nothing_older() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join(".tsom/derive/memo/gone/line-1.yml");
        save(&old, "old").unwrap();
        write_one(root.path()).unwrap();
        assert!(!old.exists());
        let text =
            fs::read_to_string(root.path().join(".tsom/derive/memo/one/line-3.yml")).unwrap();
        let artifact: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            artifact,
            serde_json::json!({
                "claim": "So.",
                "reach": "attributed",
                "cites": [
                    { "node": "a/b", "span": "It is \"so\":\nwords" },
                    { "node": "c/d", "tag": "open", "span": "It is \"so\":\nwords" },
                ],
            })
        );
        let ignore = fs::read_to_string(root.path().join(".tsom/.gitignore")).unwrap();
        assert_eq!(ignore, "*\n");
    }

    #[cfg(unix)]
    #[test]
    fn a_build_folder_that_is_a_link_is_refused_and_kept() {
        let root = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let kept = elsewhere.path().join("derive/kept");
        save(&kept, "mine").unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), root.path().join(FOLDER)).unwrap();
        let error = write_one(root.path()).unwrap_err();
        assert!(error.to_string().contains("symbolic link"), "{error}");
        assert!(kept.exists());
    }
}
