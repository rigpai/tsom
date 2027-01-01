//! `tsom adopt`: rewrites the older forms of a claim (RFC-0001, section 4).

use std::fs;
use std::path::Path;

use crate::manifest::{self, Manifest};
use crate::{Error, anchor, yaml};

/// What `tsom adopt` rewrote. A dry run gives the same report, and writes nothing.
#[derive(Debug, Default)]
pub struct AdoptReport {
    /// In the order of the files. A file that holds no older form is not named.
    pub files: Vec<AdoptedFile>,
}

/// One file, and the keys that have a new name.
#[derive(Debug, PartialEq, Eq)]
pub struct AdoptedFile {
    /// Relative to the root.
    pub file: String,
    /// The older key, the new one, and how many there are.
    pub keys: Vec<(&'static str, &'static str, usize)>,
}

/// Rewrites the older keys in every work of `tsom.toml`. With `dry_run` it writes nothing.
///
/// # Errors
///
/// Returns an error when a file does not read, or cannot be rewritten. Nothing is written then.
pub fn adopt(root: &Path, dry_run: bool) -> Result<AdoptReport, Error> {
    let manifest = Manifest::load(root)?;
    let mut report = AdoptReport::default();
    let mut writes = Vec::new();
    for file in manifest.files(root)?.into_keys() {
        let path = root.join(&file);
        let text = fs::read_to_string(&path).map_err(|source| Error::read(&path, source))?;
        let refuse = |(line, reason)| Error::Adopt {
            place: format!("{file}:{line}"),
            reason,
        };
        let Some((new, keys)) = rewrite(&file, &text).map_err(refuse)? else {
            continue;
        };
        if !is_own(root, &path)? {
            return Err(refuse((
                1,
                "it is a link to a file outside the manuscript".to_owned(),
            )));
        }
        report.files.push(AdoptedFile { file, keys });
        writes.push((path, new));
    }
    // Nothing is written before every file is known to be right.
    if !dry_run {
        for (path, text) in writes {
            fs::write(&path, text).map_err(|source| Error::write(&path, source))?;
        }
    }
    Ok(report)
}

/// The new text of a file and its new keys, or `None` when it holds no older form.
fn rewrite(file: &str, text: &str) -> Result<Option<yaml::Adopted>, (usize, String)> {
    match file.rsplit_once('.') {
        Some((_, "yml" | "yaml")) => yaml::adopt(text, false),
        Some((_, "md")) => {
            let Some(front) = anchor::frontmatter(text) else {
                return Ok(None);
            };
            let (before, after) = (&text[..front.keys.start], &text[front.keys.end..]);
            match yaml::adopt(&text[front.keys], true) {
                Ok(new) => Ok(new.map(|(new, keys)| (format!("{before}{new}{after}"), keys))),
                // The keys start on the line after the fence.
                Err((line, reason)) => Err((line + 1, reason)),
            }
        }
        _ => Ok(None),
    }
}

/// Whether the file is where it says. A link may lead to a node, and tsom never writes one.
fn is_own(root: &Path, path: &Path) -> Result<bool, Error> {
    let real = |path: &Path| {
        path.canonicalize()
            .map_err(|source| Error::read(path, source))
    };
    let (root, path) = (real(root)?, real(path)?);
    Ok(path
        .strip_prefix(&root)
        .ok()
        .and_then(Path::to_str)
        .is_some_and(|path| !manifest::is_reserved(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repository(files: &[(&str, &str)]) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("memo")).unwrap();
        fs::create_dir_all(root.path().join(".yidam/corpus")).unwrap();
        fs::write(
            root.path().join("tsom.toml"),
            "[work.memo]\nfiles = [\"memo/*\"]\n",
        )
        .unwrap();
        for (file, text) in files {
            fs::write(root.path().join(file), text).unwrap();
        }
        root
    }

    fn read(root: &tempfile::TempDir, file: &str) -> String {
        fs::read_to_string(root.path().join(file)).unwrap()
    }

    const OLD: &str = "---\nclaim: É\nrests_on:\n  - node: a/b # kept\n    quote: |\n      rests_on: x\n---\n\nrests_on:\n";
    const NEW: &str = "---\nclaim: É\ncites:\n  - node: a/b # kept\n    span: |\n      rests_on: x\n---\n\nrests_on:\n";

    #[test]
    fn only_the_keys_of_an_older_form_change() {
        let root = repository(&[
            ("memo/a.md", OLD),
            ("memo/b.yml", "claim: x\ncites: []\n"),
            (
                "memo/c.md",
                "# No claim\n\n---\nclaim: x\nrests_on: []\n---\n",
            ),
            ("memo/d.txt", "rests_on: []\n"),
            ("memo/e.yaml", "assertion: x\nrests_on: []\n"),
            ("memo/f.md", "---\nassertion: x\n---\n"),
            ("memo/g.md", "---\na: [\n---\n"),
        ]);
        let expected = [
            AdoptedFile {
                file: "memo/a.md".to_owned(),
                keys: vec![("quote", "span", 1), ("rests_on", "cites", 1)],
            },
            AdoptedFile {
                file: "memo/e.yaml".to_owned(),
                keys: vec![("assertion", "claim", 1), ("rests_on", "cites", 1)],
            },
        ];
        assert_eq!(adopt(root.path(), true).unwrap().files, expected);
        assert_eq!(read(&root, "memo/a.md"), OLD);
        assert_eq!(adopt(root.path(), false).unwrap().files, expected);
        assert_eq!(read(&root, "memo/a.md"), NEW);
        assert_eq!(read(&root, "memo/e.yaml"), "claim: x\ncites: []\n");
        assert_eq!(read(&root, "memo/d.txt"), "rests_on: []\n");
        assert_eq!(read(&root, "memo/f.md"), "---\nassertion: x\n---\n");
        assert!(adopt(root.path(), false).unwrap().files.is_empty());
    }

    #[test]
    fn one_file_that_cannot_be_rewritten_stops_them_all() {
        for (file, text, place) in [
            ("memo/b.yml", "claim: [\n", "memo/b.yml:1"),
            (
                "memo/b.md",
                "---\nclaim: x\nrests_on: [\n---\n",
                "memo/b.md:3",
            ),
            ("memo/b.yml", "claim: x\n\"rests_on\": []\n", "memo/b.yml:2"),
        ] {
            let root = repository(&[("memo/a.md", OLD), (file, text)]);
            let error = adopt(root.path(), false).unwrap_err().to_string();
            assert!(error.starts_with(place), "{error}");
            assert_eq!(read(&root, "memo/a.md"), OLD);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_node_or_out_of_the_repository_is_refused() {
        let elsewhere = tempfile::tempdir().unwrap();
        let text = "claim: x\nrests_on: []\n";
        fs::write(elsewhere.path().join("x.yml"), text).unwrap();
        let root = repository(&[(".yidam/corpus/x.yml", text)]);
        for folder in [root.path().join(".yidam/corpus"), elsewhere.path().into()] {
            let link = root.path().join("memo/x.yml");
            std::os::unix::fs::symlink(folder.join("x.yml"), &link).unwrap();
            let error = adopt(root.path(), false).unwrap_err().to_string();
            assert!(error.contains("outside the manuscript"), "{error}");
            assert_eq!(fs::read_to_string(&link).unwrap(), text);
            fs::remove_file(link).unwrap();
        }
    }
}
