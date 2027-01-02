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
pub enum Reach {
    #[default]
    Internal,
    Attributed,
    Public,
}

impl Reach {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Internal => "internal",
            Self::Attributed => "attributed",
            Self::Public => "public",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manifest {
    /// Whether a writer may ask a model about the words here.
    #[serde(default = "yes")]
    pub suggestions: bool,
    #[serde(default)]
    pub work: BTreeMap<String, Work>,
    #[serde(default)]
    destination: BTreeMap<String, Destination>,
}

const fn yes() -> bool {
    true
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
    /// The works that go there. Every work does when this is not written.
    works: Option<Vec<String>>,
}

/// What the destinations of a file ask of it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Demands {
    /// The strictest that one of them sets.
    pub reach: Reach,
    /// The destinations that it goes to, and the reach of each.
    pub destinations: Vec<(String, Reach)>,
    /// Each part that a file must have, and the destinations that require it.
    pub requires: BTreeMap<String, Vec<String>>,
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
        manifest.check_destinations()?;
        Ok(manifest)
    }

    fn check_destinations(&self) -> Result<(), Error> {
        for (name, destination) in &self.destination {
            let refuse = |reason| {
                Err(Error::Destination {
                    destination: name.clone(),
                    reason,
                })
            };
            if destination
                .requires
                .iter()
                .any(|part| part.trim().is_empty())
            {
                return refuse("`requires` names a part with no words".to_owned());
            }
            let Some(works) = &destination.works else {
                continue;
            };
            if works.is_empty() {
                return refuse("`works` is empty, so nothing goes there".to_owned());
            }
            if let Some(work) = works.iter().find(|work| !self.work.contains_key(*work)) {
                return refuse(format!("there is no work `{work}`"));
            }
        }
        Ok(())
    }

    /// What is asked of a file that is in `works`.
    pub fn demands(&self, works: &BTreeSet<&str>) -> Demands {
        let mut demands = Demands::default();
        for (name, destination) in &self.destination {
            let goes_there = destination
                .works
                .as_ref()
                .is_none_or(|named| named.iter().any(|work| works.contains(work.as_str())));
            if !goes_there {
                continue;
            }
            demands.reach = demands.reach.max(destination.reach);
            demands.destinations.push((name.clone(), destination.reach));
            for part in &destination.requires {
                let names = demands.requires.entry(part.clone()).or_default();
                if !names.contains(name) {
                    names.push(name.clone());
                }
            }
        }
        demands
    }

    /// Every file, relative to `root` and with `/` between folders, and the works that it is in.
    pub fn files(&self, root: &Path) -> Result<BTreeMap<String, BTreeSet<&str>>, Error> {
        let mut files = BTreeMap::<_, BTreeSet<_>>::new();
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
                for file in found {
                    files.entry(file).or_default().insert(name.as_str());
                }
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

/// Whether the file is where it says. A link may lead to a node, and tsom never writes one.
pub(crate) fn is_own(root: &Path, path: &Path) -> Result<bool, Error> {
    let real = |path: &Path| {
        path.canonicalize()
            .map_err(|source| Error::read(path, source))
    };
    let (root, path) = (real(root)?, real(path)?);
    Ok(path
        .strip_prefix(&root)
        .ok()
        .and_then(Path::to_str)
        .is_some_and(|path| !is_reserved(path)))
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
            .map(|files| files.into_keys().collect())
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

    const TWO_WORKS: &str =
        "[work.memo]\nfiles = [\"memo/*.md\"]\n[work.deep]\nfiles = [\"memo/**/*.md\"]\n";

    fn demands(destinations: &str, works: &[&str]) -> Demands {
        let (_root, manifest) = load(&format!("{TWO_WORKS}{destinations}"));
        manifest.unwrap().demands(&works.iter().copied().collect())
    }

    #[test]
    fn the_strictest_destination_sets_the_reach() {
        for (destinations, reach) in [
            ("", Reach::Internal),
            ("[destination.a]\nreach = \"attributed\"", Reach::Attributed),
            (
                "[destination.a]\nreach = \"public\"\n[destination.b]\nreach = \"internal\"",
                Reach::Public,
            ),
        ] {
            assert_eq!(demands(destinations, &["memo"]).reach, reach);
        }
    }

    #[test]
    fn a_destination_holds_only_the_works_that_go_there() {
        let text = "[destination.a]\nreach = \"public\"\nrequires = [\"limits\", \"limits\"]\nworks = [\"memo\"]\n[destination.b]\nreach = \"attributed\"\nrequires = [\"limits\", \"sources\"]\n";
        let asked = |works: &[&str]| {
            let demands = demands(text, works);
            let requires: Vec<String> = demands
                .requires
                .iter()
                .map(|(part, names)| format!("{part}: {}", names.join(" ")))
                .collect();
            (demands.reach, requires.join(", "))
        };
        let both = (Reach::Public, "limits: a b, sources: b".to_owned());
        assert_eq!(asked(&["memo"]), both);
        assert_eq!(
            asked(&["deep"]),
            (Reach::Attributed, "limits: b, sources: b".to_owned())
        );
        assert_eq!(asked(&["deep", "memo"]), both);
    }

    #[test]
    fn a_file_knows_every_work_it_is_in() {
        let (root, manifest) = load(TWO_WORKS);
        let manifest = manifest.unwrap();
        let files = manifest.files(root.path()).unwrap();
        assert_eq!(files["memo/a.md"], BTreeSet::from(["deep", "memo"]));
        assert_eq!(files["memo/deep/c.md"], BTreeSet::from(["deep"]));
    }

    #[test]
    fn a_destination_that_cannot_be_right_is_refused() {
        for (line, reason) in [
            ("works = []", "`works` is empty"),
            ("works = [\"memos\"]", "there is no work `memos`"),
            ("requires = [\" \"]", "a part with no words"),
            ("require = [\"limits\"]", "unknown field"),
        ] {
            let error = load(&format!(
                "{TWO_WORKS}[destination.site]\nreach = \"public\"\n{line}"
            ))
            .1
            .unwrap_err()
            .to_string();
            assert!(error.contains(reason), "{line}: {error}");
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
}
