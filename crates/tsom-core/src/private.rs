//! What tsom never sends anywhere (RFC-0001, sections 10 and "Step 3 in pieces").
//!
//! yidam gives `.yidam/private-paths` its meaning: one file or folder on each line, from the repository's root, and
//! comments on lines of their own. Where tsom cannot tell whether a path is private, it says that it is.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::Error;
use crate::manifest::{Manifest, is_inside};

const FILE: &str = ".yidam/private-paths";

/// The paths that the repository keeps private.
#[derive(Debug)]
pub(crate) struct Private {
    root: PathBuf,
    /// In small letters, because a disk may take `Notes` and `notes` for the same folder.
    paths: Vec<String>,
}

/// Checks that the project lets a sentence of `file` be sent, and returns what else it keeps private. With no file, it
/// checks only what holds for every file.
pub(crate) fn may_send(root: &Path, file: Option<&str>) -> Result<Private, Error> {
    let manifest = Manifest::load(root)?;
    if !manifest.suggestions {
        return Err(Error::SuggestionsOff);
    }
    if let Some(file) = file
        && !manifest.files(root)?.contains_key(file)
    {
        return Err(Error::NotInAWork(file.to_owned()));
    }
    let private = Private::load(root)?;
    match file {
        Some(file) if private.holds(file) => Err(Error::PrivateManuscript(file.to_owned())),
        _ => Ok(private),
    }
}

impl Private {
    fn load(root: &Path) -> Result<Self, Error> {
        let refuse = |reason: String| Err(Error::PrivatePaths(reason));
        let text = match fs::read_to_string(root.join(FILE)) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
            Err(error) => return refuse(error.to_string()),
        };
        let mut paths = Vec::new();
        for (at, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let path = line.strip_prefix("./").unwrap_or(line);
            let path = path.strip_suffix('/').unwrap_or(path);
            // A pattern or a comment here would match no file, and the writer would think that it did.
            if !is_inside(path) || path.contains(['*', '?', '[', '#']) {
                return refuse(format!("line {} is not a path: `{line}`", at + 1));
            }
            paths.push(path.to_lowercase());
        }
        let root = root
            .canonicalize()
            .map_err(|source| Error::read(root, source))?;
        Ok(Self { root, paths })
    }

    /// Whether `path` is private, or leads through a link to a file that is. No path at all may be any file.
    pub fn holds(&self, path: &str) -> bool {
        if self.paths.is_empty() {
            return false;
        }
        let real = self.root.join(path).canonicalize().ok();
        let real = real
            .as_deref()
            .and_then(|real| real.strip_prefix(&self.root).ok())
            .and_then(Path::to_str);
        match real {
            Some(real) if !real.is_empty() => self.names(path) || self.names(real),
            _ => true,
        }
    }

    fn names(&self, path: &str) -> bool {
        let path = path.to_lowercase();
        self.paths.iter().any(|private| {
            path.strip_prefix(private.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(private: &str) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for folder in [".yidam", "Notes/deep", "notebook"] {
            fs::create_dir_all(root.path().join(folder)).unwrap();
        }
        for file in ["Notes/a.md", "Notes/deep/b.md", "notebook/c.md", "d.md"] {
            fs::write(root.path().join(file), "").unwrap();
        }
        fs::write(root.path().join(FILE), private).unwrap();
        root
    }

    fn held(private: &str) -> Vec<&'static str> {
        let root = project(private);
        let private = Private::load(root.path()).unwrap();
        ["Notes/a.md", "Notes/deep/b.md", "notebook/c.md", "d.md"]
            .into_iter()
            .filter(|file| private.holds(file))
            .collect()
    }

    #[test]
    fn a_line_names_a_file_or_a_folder_with_all_that_is_in_it() {
        for (private, expected) in [
            ("", vec![]),
            ("# notes/\n\n", vec![]),
            (
                "\u{feff}# A reason.\nnotes/\n",
                vec!["Notes/a.md", "Notes/deep/b.md"],
            ),
            (
                "./Notes\r\n  d.md  \r\n",
                vec!["Notes/a.md", "Notes/deep/b.md", "d.md"],
            ),
            ("notes/deep/", vec!["Notes/deep/b.md"]),
            ("note", vec![]),
        ] {
            assert_eq!(held(private), expected, "{private:?}");
        }
    }

    #[test]
    fn a_line_that_is_no_path_stops_everything() {
        for line in [
            "notes/*.md",
            "../notes",
            "/notes",
            ".",
            "notes/ # mine",
            "a//b",
            "n[o]tes",
        ] {
            let root = project(&format!("d.md\n{line}\n"));
            let error = Private::load(root.path()).unwrap_err().to_string();
            assert!(error.contains("line 2") && error.contains(line), "{error}");
        }
    }

    #[test]
    fn a_list_that_cannot_be_read_stops_everything_and_no_list_does_not() {
        let root = project("");
        fs::write(root.path().join(FILE), [0xff, 0xfe]).unwrap();
        assert!(matches!(
            Private::load(root.path()),
            Err(Error::PrivatePaths(_))
        ));
        fs::remove_file(root.path().join(FILE)).unwrap();
        assert!(!Private::load(root.path()).unwrap().holds("d.md"));
        fs::create_dir(root.path().join(FILE)).unwrap();
        assert!(matches!(
            Private::load(root.path()),
            Err(Error::PrivatePaths(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_private_file_is_private_and_so_is_a_path_that_leads_nowhere() {
        let root = project("notes/");
        std::os::unix::fs::symlink("Notes/a.md", root.path().join("open.md")).unwrap();
        let private = Private::load(root.path()).unwrap();
        assert!(private.holds("open.md"));
        assert!(private.holds("gone.md"));
        assert!(private.holds(""));
        assert!(!private.holds("d.md"));
    }

    #[test]
    fn a_project_sends_only_what_a_work_names_and_never_when_it_says_no() {
        let root = project("notes/");
        let manifest = |text: &str| fs::write(root.path().join("tsom.toml"), text).unwrap();
        let ask = |file| may_send(root.path(), Some(file)).map(|_| ());
        manifest("[work.all]\nfiles = ['Notes/*.md', 'notebook/*.md']\n");
        assert!(ask("notebook/c.md").is_ok());
        assert!(matches!(
            ask("Notes/a.md"),
            Err(Error::PrivateManuscript(_))
        ));
        assert!(matches!(ask("d.md"), Err(Error::NotInAWork(_))));
        manifest("suggestions = true\n[work.all]\nfiles = ['notebook/*.md']\n");
        assert!(ask("notebook/c.md").is_ok());
        manifest("suggestions = false\n[work.all]\nfiles = ['notebook/*.md']\n");
        assert!(matches!(ask("notebook/c.md"), Err(Error::SuggestionsOff)));
    }
}
