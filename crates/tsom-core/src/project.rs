//! What the app opens: a corpus's repository, and the documents of its works (RFC-0001, section 8).

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::anchor::{self, Format};
use crate::document::{self, Content, Run};
use crate::manifest::Manifest;
use crate::{Error, find_root, yaml};

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Project {
    pub root: PathBuf,
    /// The name of the root's folder.
    pub name: String,
    pub works: Vec<WorkFiles>,
}

/// A work, and its files in their order.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct WorkFiles {
    pub name: String,
    pub files: Vec<ListedFile>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct ListedFile {
    /// Relative to the root. [`crate::read_document`] takes it.
    pub file: String,
    /// The first heading, or the `title` of a YAML document, or the file's name.
    pub title: String,
}

/// Opens the repository that holds `start`.
///
/// # Errors
///
/// Returns an error when there is no corpus, or when its `tsom.toml` does not load.
pub fn open_project(start: &Path) -> Result<Project, Error> {
    let root = find_root(start)?;
    let manifest = Manifest::load(&root)?;
    let files = manifest.files(&root)?;
    let works = manifest.work.keys().map(|work| WorkFiles {
        name: work.clone(),
        files: files
            .iter()
            .filter(|(_, works)| works.contains(work.as_str()))
            .map(|(file, _)| ListedFile {
                file: file.clone(),
                title: title(&root, file),
            })
            .collect(),
    });
    Ok(Project {
        name: root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        works: works.collect(),
        root,
    })
}

/// A file that does not read still has its name, so the app can list it and say why when it is opened.
fn title(root: &Path, file: &str) -> String {
    let found = || {
        let format = anchor::format(file).ok()?;
        let text = fs::read_to_string(root.join(file)).ok()?;
        match format {
            Format::Yaml => yaml::title(&text),
            Format::Markdown => heading(&text),
        }
    };
    let name = || file.rsplit('/').next().unwrap_or(file).to_owned();
    found()
        .filter(|title| !title.is_empty())
        .unwrap_or_else(name)
}

fn heading(text: &str) -> Option<String> {
    let document = document::parse("", Format::Markdown, text);
    let sentences = document
        .blocks
        .into_iter()
        .find_map(|block| match block.content {
            Content::Heading { sentences, .. } => Some(sentences),
            _ => None,
        })?;
    let runs = sentences.into_iter().flat_map(|sentence| sentence.runs);
    let words: String = runs
        .filter_map(|run| match run {
            Run::Words { text, .. } | Run::Code { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    Some(anchor::flatten(&words))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_work_lists_its_files_by_their_titles() {
        let root = tempfile::tempdir().unwrap();
        for (file, text) in [
            (".yidam/config.toml", ""),
            (
                "tsom.toml",
                "[work.b]\nfiles = [\"b/*\"]\n[work.a]\nfiles = [\"b/1.md\"]\n",
            ),
            ("b/1.md", "Words.\n\n## The `gage`\n*moved*[^a]\n\n# Two\n"),
            ("b/2.yml", "title: Two\nclaim: x\n"),
            ("b/3.yaml", "claim: [\n"),
            ("b/4.md", "No heading.\n"),
            ("b/5.txt", "x"),
            ("b/6.md", "#\n\nWords.\n"),
        ] {
            let path = root.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let project = open_project(&root.path().join("b")).unwrap();
        assert_eq!(project.root, root.path().canonicalize().unwrap());
        assert_eq!(
            project.root.file_name().unwrap().to_str(),
            Some(project.name.as_str())
        );
        let found: Vec<(&str, Vec<&str>)> = project
            .works
            .iter()
            .map(|work| {
                (
                    work.name.as_str(),
                    work.files.iter().map(|file| file.title.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(
            found,
            [
                ("a", vec!["The gage"]),
                (
                    "b",
                    vec!["The gage", "Two", "3.yaml", "4.md", "5.txt", "6.md"]
                )
            ]
        );
        fs::remove_file(root.path().join("tsom.toml")).unwrap();
        let error = open_project(root.path()).unwrap_err().to_string();
        assert!(error.contains("there is no tsom.toml"), "{error}");
    }
}
