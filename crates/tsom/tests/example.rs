//! Holds the recording that the app's page is tested with to what the engine says.
//!
//! `app/example` is an invented project. `mise run record` asks the real yidam about it, and keeps both yidam's words
//! and the engine's answers in `app/example/recorded`. The test gives the engine yidam's recorded words, so it needs no
//! yidam.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use tsom_core::{Anchor, Change, Content, Document, Note};

/// Where the recording says that the project is.
const ROOT: &str = "/example";

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if from.ends_with("recorded") || from.ends_with(".tsom") {
            continue;
        }
        if from.is_dir() {
            copy(&from, &to);
        } else {
            fs::copy(&from, &to).unwrap();
        }
    }
}

/// Everything that the page can ask the engine about the project.
fn answers(root: &Path) -> Value {
    let project = tsom_core::open_project(root).unwrap();
    let check = tsom_core::check(root).unwrap();
    let mut documents = BTreeMap::new();
    let mut evidence = BTreeMap::new();
    for listed in project.works.iter().flat_map(|work| &work.files) {
        let document = tsom_core::read_document(root, &listed.file).unwrap();
        documents.insert(listed.file.clone(), document);
    }
    let (mut searches, mut nodes) = (BTreeMap::new(), BTreeMap::new());
    let queries = fs::read_to_string(root.join("searches.json")).unwrap();
    for query in serde_json::from_str::<Vec<String>>(&queries).unwrap() {
        let search = tsom_core::search(root, &query).unwrap();
        for hit in &search.hits {
            let node = tsom_core::read_node(root, &hit.node).unwrap();
            nodes.insert(hit.node.clone(), node);
        }
        searches.insert(query, search);
    }
    let (saves, saved) = saves(root);
    for anchor in documents.values().chain(&saved).flat_map(anchors) {
        let key = format!("{}\n{}", anchor.node, anchor.span);
        evidence
            .entry(key)
            .or_insert_with(|| tsom_core::evidence(root, &anchor.node, &anchor.span).unwrap());
    }
    let mut project = serde_json::to_value(project).unwrap();
    project["root"] = ROOT.into();
    project["name"] = "example".into();
    json!({
        "project": project,
        "documents": documents,
        "check": check,
        "evidence": evidence,
        "searches": searches,
        "nodes": nodes,
        "saves": saves,
        "notice": tsom_core::notice(),
    })
}

/// Every anchor of a document, also those that stand at no claim.
fn anchors(document: &Document) -> Vec<&Anchor> {
    let in_blocks = document
        .blocks
        .iter()
        .flat_map(|block| match &block.content {
            Content::Anchor(anchor) => vec![anchor],
            Content::Footnote { notes, .. } => notes
                .iter()
                .filter_map(|note| match note {
                    Note::Anchor(anchor) => Some(anchor),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        });
    let in_claims = document.claims.iter().flat_map(|claim| &claim.anchors);
    in_blocks.chain(in_claims).collect()
}

/// Each edit of `app/example/edits.json`, made to the files as they were, and the document that the engine gave back.
///
/// The page's tests make the same edits, and hold what the page sends to the same file.
fn saves(root: &Path) -> (Vec<Value>, Vec<Document>) {
    let edits: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(root.join("edits.json")).unwrap()).unwrap();
    edits
        .into_iter()
        .map(|edit| {
            let file = edit["file"].as_str().unwrap();
            let changes: Vec<Change> = serde_json::from_value(edit["changes"].clone()).unwrap();
            let text = fs::read_to_string(root.join(file)).unwrap();
            let version = tsom_core::read_document(root, file).unwrap().version;
            let saved = tsom_core::save(root, file, &version, &changes).unwrap();
            fs::write(root.join(file), text).unwrap();
            let said = json!({"file": file, "version": version, "changes": edit["changes"], "document": saved});
            (said, saved)
        })
        .unzip()
}

/// Puts [`ROOT`] in yidam's words for the folder that the recording was made in.
///
/// macOS gives a temporary folder two names, `/var/…` and `/private/var/…`. The second holds the first, so it goes first.
fn forget_the_folder(said: &Path, root: &Path) {
    let names = [root.canonicalize().unwrap(), root.to_path_buf()];
    for path in files(said) {
        let mut text = fs::read_to_string(&path).unwrap();
        for name in &names {
            text = text.replace(name.to_str().unwrap(), ROOT);
        }
        fs::write(&path, text).unwrap();
    }
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let paths = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    paths
        .flat_map(|path| {
            if path.is_dir() {
                files(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

#[test]
fn the_recording_names_no_folder_of_the_computer_that_made_it() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let recorded = files(&here.join("../../app/example/recorded"));
    assert!(!recorded.is_empty());
    for path in recorded {
        let text = fs::read_to_string(&path).unwrap();
        for folder in ["/var/", "/private/", "/tmp", "/home/", "/Users/"] {
            assert!(!text.contains(folder), "{}: {folder}", path.display());
        }
    }
}

#[test]
fn the_recorded_project_is_what_the_engine_says() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let example = here.join("../../app/example").canonicalize().unwrap();
    let recorded = example.join("recorded");
    let root = tempfile::tempdir().unwrap();
    copy(&example, root.path());
    let bin = root.path().join(".yidam/bin");
    fs::create_dir(&bin).unwrap();

    let is_recording = std::env::var_os("TSOM_RECORD_WITH").is_some();
    let script = if is_recording { "record" } else { "replay" };
    symlink(
        here.join(format!("tests/{script}-yidam.sh")),
        bin.join("yidam"),
    )
    .unwrap();
    symlink(recorded.join("yidam"), bin.join("said")).unwrap();

    let mut found = answers(root.path());
    let file = recorded.join("engine.json");
    if is_recording {
        forget_the_folder(&recorded.join("yidam"), root.path());
        // In the order of the alphabet, so that a new recording differs only where the answers do.
        found.sort_all_objects();
        fs::write(&file, serde_json::to_string_pretty(&found).unwrap() + "\n").unwrap();
        return;
    }
    let expected: Value = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    for part in [
        "project",
        "documents",
        "check",
        "evidence",
        "searches",
        "nodes",
        "saves",
        "notice",
    ] {
        assert_eq!(
            found[part], expected[part],
            "{part}: `mise run record` records it again"
        );
    }
}
