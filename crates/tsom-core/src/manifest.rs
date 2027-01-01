//! `tsom.toml`: the works, and the destinations they go to (RFC-0001, section 7).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::Error;

/// The manifest's name, at the repository's root.
pub(crate) const FILE: &str = "tsom.toml";

/// How far a claim travels, weakest first. The names are yidam's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Reach {
    #[default]
    Internal,
    Attributed,
    Public,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manifest {
    #[serde(default)]
    pub work: BTreeMap<String, Work>,
    #[serde(default)]
    destination: BTreeMap<String, Destination>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Work {
    pub files: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Destination {
    reach: Reach,
    /// Read so that the key is known. Rendering is a later step.
    #[serde(default, rename = "format")]
    _format: Option<String>,
    #[serde(default)]
    requires: Vec<String>,
}

impl Manifest {
    pub fn load(root: &Path) -> Result<Self, Error> {
        let path = root.join(FILE);
        let text = fs::read_to_string(&path).map_err(|source| match source.kind() {
            ErrorKind::NotFound => Error::NoManifest(root.to_path_buf()),
            _ => Error::read(&path, source),
        })?;
        let manifest: Self =
            toml_edit::de::from_str(&text).map_err(|error| Error::load(&path, error))?;
        if manifest.work.is_empty() {
            return Err(Error::NoWork);
        }
        Ok(manifest)
    }

    /// The reach each claim is held to: the strictest that a destination sets.
    pub fn reach(&self) -> Reach {
        self.destination
            .values()
            .map(|destination| destination.reach)
            .max()
            .unwrap_or_default()
    }

    /// Refuses a destination that asks for something tsom does not check yet.
    pub fn refuse_unbuilt(&self) -> Result<(), Error> {
        match self
            .destination
            .iter()
            .find(|(_, destination)| !destination.requires.is_empty())
        {
            Some((name, _)) => Err(Error::NotBuilt {
                place: format!("{FILE}, destination `{name}`"),
                what: "`requires`",
            }),
            None => Ok(()),
        }
    }

    /// Every file of every work, relative to `root` and with `/` between folders. A file in two works is named once.
    pub fn files(&self, root: &Path) -> Result<BTreeSet<String>, Error> {
        let mut files = BTreeSet::new();
        for (name, work) in &self.work {
            if work.files.is_empty() {
                return Err(refuse(name, "", "`files` is empty"));
            }
            for pattern in &work.files {
                check_pattern(name, pattern)?;
                let found = expand(root, pattern).ok_or_else(|| {
                    refuse(name, pattern, "it is not a pattern that tsom can read")
                })?;
                if found.is_empty() {
                    return Err(refuse(name, pattern, "no file matches it"));
                }
                if found.iter().any(|file| is_reserved(file)) {
                    return Err(refuse(name, pattern, RESERVED));
                }
                files.extend(found);
            }
        }
        Ok(files)
    }

    /// The folder that each pattern starts in, for `[object] paths`.
    pub fn folders(&self) -> Result<BTreeSet<String>, Error> {
        let mut folders = BTreeSet::new();
        for (name, work) in &self.work {
            for pattern in &work.files {
                check_pattern(name, pattern)?;
                let fixed: Vec<&str> = pattern
                    .split('/')
                    .take_while(|part| !part.contains(['*', '?', '[']))
                    .collect();
                if fixed.is_empty() {
                    return Err(refuse(name, pattern, "it starts in no folder"));
                }
                folders.insert(fixed.join("/"));
            }
        }
        Ok(folders)
    }
}

const RESERVED: &str = "a manuscript lives outside `.yidam` and `.tsom`";

fn refuse(work: &str, pattern: &str, reason: &'static str) -> Error {
    Error::Pattern {
        work: work.to_owned(),
        pattern: pattern.to_owned(),
        reason,
    }
}

fn check_pattern(work: &str, pattern: &str) -> Result<(), Error> {
    if !is_inside(pattern) {
        return Err(refuse(
            work,
            pattern,
            "it is not a path inside the repository",
        ));
    }
    if is_reserved(pattern) {
        return Err(refuse(work, pattern, RESERVED));
    }
    Ok(())
}

/// Whether `path` is relative, uses `/`, and never leaves the repository.
pub(crate) fn is_inside(path: &str) -> bool {
    !path.contains(['\\', ':'])
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Whether `path` is in a folder that yidam or tsom owns.
pub(crate) fn is_reserved(path: &str) -> bool {
    matches!(path.split('/').next(), Some(".yidam" | ".tsom" | ".git"))
}

/// The files that match `pattern`, or `None` when it is not a pattern.
fn expand(root: &Path, pattern: &str) -> Option<Vec<String>> {
    let full = format!("{}/{pattern}", glob::Pattern::escape(root.to_str()?));
    let mut files = Vec::new();
    for path in glob::glob(&full).ok()? {
        let path = path.ok()?;
        if path.is_file() {
            let parts: Option<Vec<&str>> = path
                .strip_prefix(root)
                .ok()?
                .components()
                .map(|part| part.as_os_str().to_str())
                .collect();
            files.push(parts?.join("/"));
        }
    }
    Some(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(toml: &str) -> (tempfile::TempDir, Result<Manifest, Error>) {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join(FILE), toml).unwrap();
        fs::create_dir_all(root.path().join("memo/deep")).unwrap();
        fs::create_dir_all(root.path().join(".yidam/corpus")).unwrap();
        for file in [
            "memo/b.md",
            "memo/a.md",
            "memo/deep/c.md",
            ".yidam/corpus/n.md",
        ] {
            fs::write(root.path().join(file), "").unwrap();
        }
        let manifest = Manifest::load(root.path());
        (root, manifest)
    }

    fn files(pattern: &str) -> Result<Vec<String>, String> {
        let (root, manifest) = load(&format!("[work.memo]\nfiles = [{pattern:?}]"));
        manifest
            .unwrap()
            .files(root.path())
            .map(|files| files.into_iter().collect())
            .map_err(|error| error.to_string())
    }

    #[test]
    fn a_pattern_names_files_in_order() {
        assert_eq!(files("memo/*.md").unwrap(), ["memo/a.md", "memo/b.md"]);
        assert_eq!(
            files("memo/**/*.md").unwrap(),
            ["memo/a.md", "memo/b.md", "memo/deep/c.md"]
        );
    }

    #[test]
    fn a_pattern_that_cannot_be_right_is_refused() {
        for (pattern, reason) in [
            ("memo/*.txt", "no file matches it"),
            ("../memo/*.md", "not a path inside"),
            ("/memo/*.md", "not a path inside"),
            ("memo/[", "not a pattern"),
            (".yidam/corpus/*.md", "outside `.yidam`"),
            ("*/corpus/*.md", "outside `.yidam`"),
        ] {
            let error = files(pattern).unwrap_err();
            assert!(error.contains(reason), "{pattern}: {error}");
        }
    }

    #[test]
    fn the_strictest_destination_sets_the_reach() {
        let work = "[work.memo]\nfiles = [\"memo/*.md\"]\n";
        for (destinations, reach) in [
            ("", Reach::Internal),
            ("[destination.a]\nreach = \"attributed\"", Reach::Attributed),
            (
                "[destination.a]\nreach = \"public\"\n[destination.b]\nreach = \"internal\"",
                Reach::Public,
            ),
        ] {
            let (_root, manifest) = load(&format!("{work}{destinations}"));
            assert_eq!(manifest.unwrap().reach(), reach);
        }
    }

    #[test]
    fn a_manifest_that_does_not_load_is_refused() {
        for (toml, reason) in [
            ("", "names no work"),
            ("[work.memo]\nfile = []", "unknown field"),
            ("[works.memo]\nfiles = []", "unknown field"),
            ("[destination.a]\nreach = \"everyone\"", "unknown variant"),
            ("[work", "does not load"),
        ] {
            let error = load(toml).1.unwrap_err().to_string();
            assert!(error.contains(reason), "{toml}: {error}");
        }
        let (root, manifest) = load("[work.memo]\nfiles = []");
        let error = manifest
            .unwrap()
            .files(root.path())
            .unwrap_err()
            .to_string();
        assert!(error.contains("`files` is empty"), "{error}");
    }

    #[test]
    fn requires_is_refused_until_it_is_built() {
        let (_root, manifest) = load(
            "[work.memo]\nfiles = [\"memo/*.md\"]\n[destination.site]\nreach = \"public\"\nrequires = [\"limits\"]",
        );
        let error = manifest.unwrap().refuse_unbuilt().unwrap_err().to_string();
        assert!(
            error.contains("destination `site`") && error.contains("`requires`"),
            "{error}"
        );
    }
}
