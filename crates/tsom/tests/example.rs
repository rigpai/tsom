//! Holds the recording that the app's page is tested with to what the engine says.
//!
//! `app/example` is an invented project. `mise run record` asks the real yidam about it, and keeps both yidam's words
//! and the engine's answers in `app/example/recorded`. The test gives the engine yidam's recorded words, so it needs no
//! yidam.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use serde_json::{Value, json};
use tsom_core::{Content, Note};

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
        let in_notes = document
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
        for anchor in in_notes.chain(in_claims) {
            let found = tsom_core::evidence(root, &anchor.node, &anchor.span).unwrap();
            evidence.insert(format!("{}\n{}", anchor.node, anchor.span), found);
        }
        documents.insert(listed.file.clone(), document);
    }
    let mut project = serde_json::to_value(project).unwrap();
    project["root"] = ROOT.into();
    project["name"] = "example".into();
    json!({
        "project": project,
        "documents": documents,
        "check": check,
        "evidence": evidence,
    })
}

/// Puts [`ROOT`] in yidam's words for the folder that the recording was made in.
fn forget_the_folder(said: &Path, root: &Path) {
    let root = root.canonicalize().unwrap();
    for entry in fs::read_dir(said).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            forget_the_folder(&path, &root);
        } else {
            let text = fs::read_to_string(&path).unwrap();
            fs::write(&path, text.replace(root.to_str().unwrap(), ROOT)).unwrap();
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

    let found = answers(root.path());
    let file = recorded.join("engine.json");
    if is_recording {
        forget_the_folder(&recorded.join("yidam"), root.path());
        fs::write(&file, serde_json::to_string_pretty(&found).unwrap() + "\n").unwrap();
        return;
    }
    let expected: Value = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    for part in ["project", "documents", "check", "evidence"] {
        assert_eq!(
            found[part], expected[part],
            "{part}: `mise run record` records it again"
        );
    }
}
