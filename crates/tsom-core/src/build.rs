//! Writes one derive artifact for each anchor (RFC-0001, section 5).

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::Serialize;

use crate::Error;
use crate::anchor::Anchor;
use crate::manifest::Reach;

const FOLDER: &str = ".tsom";

/// The folder that `[derive] paths` names.
pub(crate) const DERIVE: &str = ".tsom/derive";

/// What `yidam derive check` reads.
#[derive(Serialize)]
struct Artifact<'a> {
    claim: String,
    reach: Reach,
    cites: [Cite<'a>; 1],
}

#[derive(Serialize)]
struct Cite<'a> {
    node: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    tag: Option<&'a str>,
    span: &'a str,
}

/// An artifact's path, relative to the root. yidam's report names an artifact by it.
pub(crate) fn artifact_path(file: &str, line: usize) -> String {
    let document = file.strip_suffix(".md").unwrap_or(file);
    format!("{DERIVE}/{document}/line-{line}.yml")
}

/// Empties the build folder, and writes the artifact of every anchor.
pub(crate) fn write(
    root: &Path,
    reach: Reach,
    anchors: &BTreeMap<String, (String, Anchor)>,
) -> Result<(), Error> {
    let folder = root.join(FOLDER);
    if folder.is_symlink() {
        return Err(Error::BuildFolderIsLink(folder));
    }
    let derive = root.join(DERIVE);
    match fs::remove_dir_all(&derive) {
        Err(source) if source.kind() != ErrorKind::NotFound => {
            return Err(Error::write(&derive, source));
        }
        _ => {}
    }
    save(&folder.join(".gitignore"), "*\n")?;
    fs::create_dir_all(&derive).map_err(|source| Error::write(&derive, source))?;
    for (path, (_, anchor)) in anchors {
        let artifact = Artifact {
            // A block in the flow claims the node's own words.
            claim: flatten(&anchor.span),
            reach,
            cites: [Cite {
                node: &anchor.node,
                tag: anchor.tag.as_deref(),
                span: &anchor.span,
            }],
        };
        let path = root.join(path);
        let json = serde_json::to_string_pretty(&artifact)
            .map_err(|error| Error::write(&path, error.into()))?;
        save(&path, &format!("{json}\n"))?;
    }
    Ok(())
}

fn flatten(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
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

    fn one() -> BTreeMap<String, (String, Anchor)> {
        let anchor = Anchor {
            line: 3,
            node: "a/b".to_owned(),
            tag: None,
            span: "It is \"so\":\nwords".to_owned(),
        };
        BTreeMap::from([(
            artifact_path("memo/one.md", 3),
            ("memo/one.md".to_owned(), anchor),
        )])
    }

    #[test]
    fn a_build_holds_this_check_and_nothing_older() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join(".tsom/derive/memo/gone/line-1.yml");
        save(&old, "old").unwrap();
        write(root.path(), Reach::Attributed, &one()).unwrap();
        assert!(!old.exists());
        let text =
            fs::read_to_string(root.path().join(".tsom/derive/memo/one/line-3.yml")).unwrap();
        let artifact: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            artifact,
            serde_json::json!({
                "claim": "It is \"so\": words",
                "reach": "attributed",
                "cites": [{ "node": "a/b", "span": "It is \"so\":\nwords" }],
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
        let error = write(root.path(), Reach::Internal, &one()).unwrap_err();
        assert!(error.to_string().contains("symbolic link"), "{error}");
        assert!(kept.exists());
    }
}
