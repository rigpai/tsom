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
use tsom_core::{
    Anchor, Change, Checked, Content, Document, Note, Suggested, Suggestions, Warning, Wording,
    figures,
};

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

/// The suggestions of the browser example are written by hand, because no test asks a model.
#[test]
fn the_written_suggestions_are_what_the_engine_could_say() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/example");
    let read = |file: &str| -> Value {
        serde_json::from_str(&fs::read_to_string(example.join(file)).unwrap()).unwrap()
    };
    let (written, recorded) = (read("suggestions.json"), read("recorded/engine.json"));
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    let count = |value: &Value| usize::try_from(value.as_u64().unwrap()).unwrap();
    let texts = |value: &Value| {
        value
            .as_array()
            .unwrap()
            .iter()
            .map(text)
            .collect::<Vec<_>>()
    };
    let mut passages = 0;
    for (sentence, answer) in written.as_object().unwrap() {
        let suggestions = Suggestions {
            passages: answer["passages"]
                .as_array()
                .unwrap()
                .iter()
                .map(|one| Suggested {
                    node: text(&one["node"]),
                    label: one["label"].as_str().map(str::to_owned),
                    passage: count(&one["passage"]),
                    from: count(&one["from"]),
                    to: count(&one["to"]),
                    span: text(&one["span"]),
                    reason: text(&one["reason"]),
                })
                .collect(),
            offered: count(&answer["offered"]),
            read: texts(&answer["read"]),
            read_in_part: texts(&answer["read_in_part"]),
            withheld: texts(&answer["withheld"]),
        };
        // It has each key that the engine writes, and no other.
        assert_eq!(&serde_json::to_value(&suggestions).unwrap(), answer);
        for one in &suggestions.passages {
            let node = &recorded["nodes"][&one.node];
            assert_eq!(node["label"].as_str(), one.label.as_deref(), "{sentence}");
            let pieces = node["passages"][one.passage]["pieces"].as_array().unwrap();
            let words: String = pieces[one.from..=one.to]
                .iter()
                .map(|piece| text(&piece["text"]))
                .collect();
            assert_eq!(words, one.span, "{sentence}");
            assert!(suggestions.read.contains(&one.node), "{sentence}");
            passages += 1;
        }
    }
    assert!(passages > 0);
}

/// So are the warnings about the wording.
#[test]
fn the_written_warnings_are_what_the_engine_could_say() {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/example");
    let read = |file: &str| -> Value {
        serde_json::from_str(&fs::read_to_string(example.join(file)).unwrap()).unwrap()
    };
    let (written, recorded) = (read("warnings.json"), read("recorded/engine.json"));
    let texts = |value: &Value| {
        let texts = value.as_array().unwrap().iter();
        texts
            .map(|one| one.as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let claims: Vec<&str> = recorded["documents"]
        .as_object()
        .unwrap()
        .values()
        .flat_map(|document| document["claims"].as_array().unwrap())
        .filter(|claim| claim["label"].is_string())
        .map(|claim| claim["text"].as_str().unwrap())
        .collect();
    let (mut warnings, mut fitting) = (0, 0);
    for (sentence, answer) in written.as_object().unwrap() {
        assert!(claims.contains(&sentence.as_str()), "{sentence}");
        let nodes = texts(&answer["read"]);
        let warning = answer["warning"].as_object().map(|warning| Warning {
            words: texts(&warning["words"]),
            reason: warning["reason"].as_str().unwrap().to_owned(),
            softer: warning["softer"].as_str().map(str::to_owned),
        });
        if let Some(warning) = &warning {
            assert!(!warning.words.is_empty());
            for words in &warning.words {
                assert!(sentence.contains(words.as_str()), "{words}");
            }
            let mut known = figures(sentence);
            for node in &nodes {
                let passages = recorded["nodes"][node]["passages"].as_array().unwrap();
                for piece in passages
                    .iter()
                    .flat_map(|one| one["pieces"].as_array().unwrap())
                {
                    known.extend(figures(piece["text"].as_str().unwrap()));
                }
            }
            if let Some(softer) = &warning.softer {
                assert_ne!(softer, sentence);
                for figure in figures(softer).keys() {
                    assert!(known.contains_key(figure), "{figure}");
                }
            }
            warnings += 1;
        } else {
            fitting += 1;
        }
        let checked = Checked::Answer(Wording {
            warning,
            read: nodes,
        });
        // It has each key that the engine writes, and no other.
        assert_eq!(&serde_json::to_value(checked).unwrap(), answer);
    }
    assert!(warnings > 0 && fitting > 0);
}
