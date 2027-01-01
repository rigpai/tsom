//! `tsom init`: sets up a corpus's repository for tsom (RFC-0001, section 8).

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use toml_edit::{Array, DocumentMut, Item, Table, TableLike, value};

use crate::manifest::{self, Manifest};
use crate::{Error, build};

/// What `tsom init` wrote. Each line says one thing. It is empty when nothing was missing.
#[derive(Debug, Default)]
pub struct InitReport {
    pub changes: Vec<String>,
}

/// Adds `tsom.toml`, and the lines that `.yidam/config.toml` lacks.
///
/// Each folder becomes a work of the same name. When `tsom.toml` exists, `folders` must be empty.
///
/// # Errors
///
/// Returns an error when a file does not load, or when a folder cannot be a work. Nothing is written then.
pub fn init(root: &Path, folders: &[String]) -> Result<InitReport, Error> {
    let mut report = InitReport::default();
    let manifest_path = root.join(manifest::FILE);
    let (new_manifest, object_paths) = if manifest_path.exists() {
        if !folders.is_empty() {
            return Err(Error::ManifestExists);
        }
        (None, Manifest::load(root)?.folders()?)
    } else {
        let folders = check_folders(root, folders)?;
        report.changes.push(format!(
            "{}: added, with {}",
            manifest::FILE,
            quote(&folders)
        ));
        (Some(write_manifest(root, &folders)), folders)
    };

    let config_path = root.join(".yidam/config.toml");
    let text = if config_path.exists() {
        fs::read_to_string(&config_path).map_err(|source| Error::read(&config_path, source))?
    } else {
        String::new()
    };
    let mut config: DocumentMut = text
        .parse()
        .map_err(|error| Error::load(&config_path, error))?;
    let build_folder = BTreeSet::from([build::DERIVE.to_owned()]);
    for (table, wanted) in [("object", &object_paths), ("derive", &build_folder)] {
        let added = add_paths(&mut config, table, wanted)
            .map_err(|message| Error::load(&config_path, message))?;
        if !added.is_empty() {
            report.changes.push(format!(
                ".yidam/config.toml: added {} to `[{table}] paths`",
                quote(&added)
            ));
        }
    }

    // Nothing is written before every part is known to be right.
    let config = config.to_string();
    if config != text {
        fs::write(&config_path, config).map_err(|source| Error::write(&config_path, source))?;
    }
    if let Some(manifest) = new_manifest {
        fs::write(&manifest_path, manifest)
            .map_err(|source| Error::write(&manifest_path, source))?;
    }
    Ok(report)
}

fn check_folders(root: &Path, folders: &[String]) -> Result<BTreeSet<String>, Error> {
    if folders.is_empty() {
        return Err(Error::NoFolder);
    }
    let mut names = BTreeSet::new();
    let mut checked = BTreeSet::new();
    for folder in folders {
        // A shell completes a folder's name with a `/`.
        let path = folder.trim_end_matches('/');
        let refuse = |reason| {
            Err(Error::Folder {
                folder: folder.clone(),
                reason,
            })
        };
        if !manifest::is_inside(path) || path.contains(['*', '?', '[']) {
            return refuse("it is not a path inside the repository");
        }
        if manifest::is_reserved(path) {
            return refuse("a manuscript lives outside `.yidam` and `.tsom`");
        }
        if !root.join(path).is_dir() {
            return refuse("there is no such folder");
        }
        if !names.insert(work_name(path)) {
            return refuse("another folder has the same name");
        }
        checked.insert(path.to_owned());
    }
    Ok(checked)
}

fn work_name(folder: &str) -> String {
    folder.rsplit('/').next().unwrap_or(folder).to_owned()
}

fn write_manifest(root: &Path, folders: &BTreeSet<String>) -> String {
    let mut works = Table::new();
    works.set_implicit(true);
    for folder in folders {
        let mut work = Table::new();
        work["files"] = value(Array::from_iter(patterns(root, folder)));
        works.insert(&work_name(folder), Item::Table(work));
    }
    let mut manifest = DocumentMut::new();
    manifest["work"] = Item::Table(works);
    format!(
        "{manifest}\n\
         # A destination sets the reach that each claim is held to: public, attributed or internal.\n\
         # With no destination, a claim of any standing passes.\n\
         # [destination.site]\n\
         # reach = \"attributed\"\n"
    )
}

/// A pattern for each kind of manuscript file in the folder. An empty folder gets Markdown.
fn patterns(root: &Path, folder: &str) -> Vec<String> {
    let holds = |kind: &&str| {
        fs::read_dir(root.join(folder)).is_ok_and(|files| {
            files
                .filter_map(Result::ok)
                .any(|file| file.path().extension().is_some_and(|found| found == *kind))
        })
    };
    let mut kinds: Vec<&str> = ["md", "yml", "yaml"].into_iter().filter(holds).collect();
    if kinds.is_empty() {
        kinds.push("md");
    }
    kinds
        .iter()
        .map(|kind| format!("{folder}/*.{kind}"))
        .collect()
}

/// Adds each path to `[table] paths` that an entry there does not already cover. Returns the ones it added.
fn add_paths(
    config: &mut DocumentMut,
    table: &str,
    wanted: &BTreeSet<String>,
) -> Result<BTreeSet<String>, String> {
    let paths = config
        .entry(table)
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_like_mut()
        .ok_or_else(|| format!("`{table}` is not a table"))?;
    let paths = TableLike::entry(paths, "paths")
        .or_insert_with(|| value(Array::new()))
        .as_array_mut()
        .ok_or_else(|| format!("`[{table}] paths` is not a list"))?;
    let missing: BTreeSet<String> = wanted
        .iter()
        .filter(|path| {
            !paths
                .iter()
                .filter_map(|entry| entry.as_str())
                .any(|entry| covers(entry, path))
        })
        .cloned()
        .collect();
    paths.extend(missing.iter().map(String::as_str));
    Ok(missing)
}

/// Whether the entry names `path` or a folder above it. yidam reads `web` and `web/**` as the same thing.
fn covers(entry: &str, path: &str) -> bool {
    let entry = entry.trim_end_matches("/**").trim_end_matches('/');
    path == entry
        || path
            .strip_prefix(entry)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn quote(names: &BTreeSet<String>) -> String {
    let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    names.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repository(config: Option<&str>) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for folder in [".yidam", "platform", "web/platform"] {
            fs::create_dir_all(root.path().join(folder)).unwrap();
        }
        if let Some(config) = config {
            fs::write(root.path().join(".yidam/config.toml"), config).unwrap();
        }
        root
    }

    fn run(root: &tempfile::TempDir, folders: &[&str]) -> Result<InitReport, String> {
        let folders: Vec<String> = folders.iter().map(|&folder| folder.to_owned()).collect();
        init(root.path(), &folders).map_err(|error| error.to_string())
    }

    fn read(root: &tempfile::TempDir, file: &str) -> String {
        fs::read_to_string(root.path().join(file)).unwrap()
    }

    #[test]
    fn init_adds_the_manifest_and_keeps_the_config_as_it_was() {
        let before =
            "# Why each interval is what it is.\n[due]\nphases_after = 20 # argued elsewhere\n";
        let root = repository(Some(before));
        let report = run(&root, &["platform/"]).unwrap();
        assert_eq!(report.changes.len(), 3, "{:?}", report.changes);
        let after = read(&root, ".yidam/config.toml");
        assert_eq!(
            after,
            format!(
                "{before}\n[object]\npaths = [\"platform\"]\n\n[derive]\npaths = [\".tsom/derive\"]\n"
            )
        );
        let manifest = Manifest::load(root.path()).unwrap();
        assert_eq!(manifest.work["platform"].files, ["platform/*.md"]);
    }

    #[test]
    fn init_names_the_kinds_of_file_that_a_folder_holds() {
        for (files, patterns) in [
            (&["a.yml", "b.yml", "c.txt"][..], &["platform/*.yml"][..]),
            (
                &["a.yaml", "b.md"][..],
                &["platform/*.md", "platform/*.yaml"][..],
            ),
        ] {
            let root = repository(None);
            for file in files {
                fs::write(root.path().join("platform").join(file), "").unwrap();
            }
            run(&root, &["platform"]).unwrap();
            let manifest = Manifest::load(root.path()).unwrap();
            assert_eq!(manifest.work["platform"].files, patterns);
        }
    }

    #[test]
    fn a_second_init_changes_nothing() {
        let root = repository(None);
        run(&root, &["platform"]).unwrap();
        let before = (read(&root, "tsom.toml"), read(&root, ".yidam/config.toml"));
        assert!(run(&root, &[]).unwrap().changes.is_empty());
        let after = (read(&root, "tsom.toml"), read(&root, ".yidam/config.toml"));
        assert_eq!(before, after);
    }

    #[test]
    fn init_adds_only_what_the_config_lacks() {
        let root = repository(Some(
            "[object]\npaths = [\n  \"platform/**\", # the planks\n]\n[derive]\npaths = [\"dossier\"]\n",
        ));
        let report = run(&root, &["platform"]).unwrap();
        assert_eq!(report.changes.len(), 2, "{:?}", report.changes);
        let config = read(&root, ".yidam/config.toml");
        assert!(
            config.contains("  \"platform/**\", # the planks\n]"),
            "{config}"
        );
        assert!(
            config.contains("paths = [\"dossier\", \".tsom/derive\"]"),
            "{config}"
        );
    }

    #[test]
    fn a_path_is_covered_by_itself_or_by_a_folder_above_it() {
        assert!(covers("web", "web/memo"));
        assert!(covers("web/", "web"));
        assert!(!covers("web", "website"));
        assert!(!covers("!web", "web"));
    }

    #[test]
    fn a_folder_that_cannot_be_a_work_is_refused_and_nothing_is_written() {
        for (folders, reason) in [
            (&[][..], "name the folders"),
            (&["missing"][..], "no such folder"),
            (&["../elsewhere"][..], "not a path inside"),
            (&["."][..], "not a path inside"),
            (&[".yidam"][..], "outside `.yidam`"),
            (&["platform", "web/platform"][..], "same name"),
        ] {
            let root = repository(None);
            let error = run(&root, folders).unwrap_err();
            assert!(error.contains(reason), "{folders:?}: {error}");
            assert!(!root.path().join("tsom.toml").exists());
            assert!(!root.path().join(".yidam/config.toml").exists());
        }
    }

    #[test]
    fn a_folder_is_refused_when_the_manifest_exists() {
        let root = repository(None);
        run(&root, &["platform"]).unwrap();
        assert!(
            run(&root, &["web"])
                .unwrap_err()
                .contains("takes no folder")
        );
    }

    #[test]
    fn a_pattern_in_no_folder_is_refused() {
        let root = repository(None);
        fs::write(
            root.path().join("tsom.toml"),
            "[work.all]\nfiles = [\"*.md\"]",
        )
        .unwrap();
        assert!(run(&root, &[]).unwrap_err().contains("starts in no folder"));
    }

    #[test]
    fn a_config_that_does_not_fit_is_refused_and_nothing_is_written() {
        for (config, reason) in [
            ("[derive", "does not load"),
            ("derive = 1", "`derive` is not a table"),
            (
                "[object]\npaths = \"web\"",
                "`[object] paths` is not a list",
            ),
        ] {
            let root = repository(Some(config));
            let error = run(&root, &["platform"]).unwrap_err();
            assert!(error.contains(reason), "{config}: {error}");
            assert_eq!(read(&root, ".yidam/config.toml"), config);
            assert!(!root.path().join("tsom.toml").exists());
        }
    }
}
