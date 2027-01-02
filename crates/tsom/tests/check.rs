//! Runs `tsom init` and `tsom check` on a small corpus, with a stand-in for yidam.
//!
//! The stand-in gives the report that a test writes. The real yidam is not in CI.
#![cfg(unix)]

use std::fs;
use std::path::Path;
use std::process::Command;

const PLANK: &str = "# A plank\n\n<!-- cite: gage/outlet.yml [verified] -->\n> The gage was moved.\n\nSo.\n\n<!-- cite: gage/outlet [inference] -->\n> It reads in feet.\n";

const TWO_PASS: &str = r#"{"format_version":"1","yidam":{"version":"0.0.1"},"derivations":[
    {"path":".tsom/derive/memo/plank/line-3.yml","findings":[]},
    {"path":".tsom/derive/memo/plank/line-8.yml","findings":[]}]}"#;

struct Repository(tempfile::TempDir);

struct Said {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Repository {
    /// A corpus with one plank, set up by `tsom init`, and a yidam that says both anchors pass.
    fn new() -> Self {
        let repository = Self(tempfile::tempdir().unwrap());
        let bin = repository.path().join(".yidam/bin");
        fs::create_dir_all(&bin).unwrap();
        // A link, and not a copy: a script that was just written can be busy when it starts.
        let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake-yidam.sh");
        std::os::unix::fs::symlink(fake, bin.join("yidam")).unwrap();
        repository.write("memo/plank.md", PLANK);
        repository.yidam_says(0, TWO_PASS);
        let init = repository.tsom(&["init", "memo"]);
        assert_eq!(init.code, Some(0), "{}", init.stderr);
        repository
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn yidam_says(&self, code: i32, report: &str) {
        self.write(".yidam/bin/code", &code.to_string());
        self.write(".yidam/bin/report.json", report);
    }

    fn tsom(&self, args: &[&str]) -> Said {
        let output = Command::new(env!("CARGO_BIN_EXE_tsom"))
            .args(args)
            .current_dir(self.path().join("memo"))
            .output()
            .unwrap();
        Said {
            code: output.status.code(),
            stdout: String::from_utf8(output.stdout).unwrap(),
            stderr: String::from_utf8(output.stderr).unwrap(),
        }
    }

    /// Runs a check that must not give a verdict, and returns the reason.
    fn refusal(&self) -> String {
        let said = self.tsom(&["check"]);
        assert_eq!(said.code, Some(2), "{}{}", said.stdout, said.stderr);
        assert!(said.stdout.is_empty(), "{}", said.stdout);
        said.stderr
    }
}

#[test]
fn a_manuscript_that_passes_exits_with_0() {
    let repository = Repository::new();
    let said = repository.tsom(&["check"]);
    assert_eq!(said.code, Some(0), "{}{}", said.stdout, said.stderr);
    assert_eq!(
        said.stdout,
        "2 claim(s) in 1 file(s), 0 failing. Checked by yidam 0.0.1.\n"
    );
    let args = fs::read_to_string(repository.path().join(".yidam/bin/args")).unwrap();
    let root = repository.path().canonicalize().unwrap();
    assert_eq!(
        args.trim(),
        format!("derive --root {} check --format json", root.display())
    );
}

#[test]
fn each_finding_of_yidam_is_put_back_at_its_line() {
    let repository = Repository::new();
    repository.yidam_says(
        1,
        r#"{"format_version":"1","yidam":{"version":"0.0.1"},"derivations":[
        {"path":"dossier/theirs.yml","findings":[
            {"check":"derive-no-reach","severity":"error","node":null,"message":"not the manuscript's"}]},
        {"path":".tsom/derive/memo/plank/line-8.yml","findings":[
            {"check":"derive-tag-drift","severity":"error","node":"gage/outlet","message":"tag"},
            {"check":"derive-beyond-reach","severity":"error","node":null,"message":"reach"}]},
        {"path":".tsom/derive/memo/plank/line-3.yml","findings":[
            {"check":"derive-refusal-candidate","severity":"info","node":"gage/outlet","message":"look"}]}]}"#,
    );
    let said = repository.tsom(&["check"]);
    assert_eq!(said.code, Some(1), "{}", said.stderr);
    assert_eq!(
        said.stdout,
        "memo/plank.md:3: info derive-refusal-candidate gage/outlet: look\n\
         memo/plank.md:8: error derive-tag-drift gage/outlet: tag\n\
         memo/plank.md:8: error derive-beyond-reach: reach\n\
         2 claim(s) in 1 file(s), 1 failing. Checked by yidam 0.0.1.\n"
    );
}

#[test]
fn the_corpus_own_artifacts_do_not_fail_the_manuscript() {
    let repository = Repository::new();
    let theirs = r#""derivations":[{"path":"dossier/x.yml","findings":[
        {"check":"derive-no-reach","severity":"error","node":null,"message":"theirs"}]},"#;
    repository.yidam_says(1, &TWO_PASS.replace("\"derivations\":[", theirs));
    assert_eq!(repository.tsom(&["check"]).code, Some(0));
}

#[test]
fn a_fault_in_an_anchors_form_fails_the_check() {
    let repository = Repository::new();
    repository.write(
        "memo/plank.md",
        &format!("{PLANK}\n<!-- cite: outlet -->\n> Words.\n"),
    );
    let said = repository.tsom(&["check"]);
    assert_eq!(said.code, Some(1), "{}", said.stderr);
    assert!(
        said.stdout
            .starts_with("memo/plank.md:11: error anchor-unreadable: "),
        "{}",
        said.stdout
    );
    assert!(
        said.stdout.contains("3 claim(s) in 1 file(s), 1 failing."),
        "{}",
        said.stdout
    );
}

#[test]
fn what_yidam_says_beside_its_report_reaches_the_reader() {
    let repository = Repository::new();
    repository.write(
        ".yidam/bin/stderr",
        "this is not the yidam that the corpus pins\n",
    );
    let said = repository.tsom(&["check"]);
    assert_eq!(said.code, Some(0));
    assert!(
        said.stderr.contains("not the yidam that the corpus pins"),
        "{}",
        said.stderr
    );
}

#[test]
fn a_report_that_gives_no_verdict_is_refused() {
    let unknown = TWO_PASS.replacen(
        "\"findings\":[]",
        r#""findings":[{"check":"new","severity":"fatal","node":null,"message":"m"}]"#,
        1,
    );
    for (code, report, reason) in [
        (2, TWO_PASS, "could not check the anchors"),
        (0, "not json", "gave a report that does not load"),
        (0, "{\"format_version\":\"2\"}", "format version `2`"),
        (1, TWO_PASS, "no error that tsom can read"),
        (1, unknown.as_str(), "no error that tsom can read"),
        (
            0,
            r#"{"format_version":"1","yidam":{"version":"1"},"derivations":[]}"#,
            "did not report on .tsom/derive/memo/plank/line-3.yml",
        ),
    ] {
        let repository = Repository::new();
        repository.yidam_says(code, report);
        let refusal = repository.refusal();
        assert!(refusal.contains(reason), "{reason}: {refusal}");
    }
}

#[test]
fn a_tool_in_front_of_yidam_that_fails_gives_its_own_reason() {
    let repository = Repository::new();
    repository.yidam_says(1, "");
    repository.write(".yidam/bin/stderr", "mise: the config is not trusted\n");
    let refusal = repository.refusal();
    assert!(refusal.contains("the config is not trusted"), "{refusal}");
}

#[test]
fn a_form_that_is_not_built_gives_no_verdict() {
    for (file, text, reason) in [
        (
            "memo/a.md",
            "So.[^a]\n\n[^a]: source: acfr-2025, p. 94\n    > Words.\n",
            "memo/a.md:3: tsom cannot check a quotation of a source",
        ),
        (
            "memo/a.md",
            "So [@acfr-2025].\n",
            "memo/a.md:1: tsom cannot check a reference to a source",
        ),
        (
            "tsom.toml",
            "[work.m]\nfiles = [\"memo/plank.md\", \"memo/x.txt\"]\n",
            "memo/x.txt: tsom cannot check a file that is neither Markdown nor YAML",
        ),
    ] {
        let repository = Repository::new();
        repository.write("memo/x.txt", "claim: c\n");
        repository.write(file, text);
        let refusal = repository.refusal();
        assert!(refusal.contains(reason), "{reason}: {refusal}");
    }
}

#[test]
fn a_repository_without_its_parts_is_refused() {
    let repository = Repository::new();
    fs::remove_file(repository.path().join("tsom.toml")).unwrap();
    assert!(
        repository
            .refusal()
            .contains("Run `tsom init <folder>` first")
    );

    let repository = Repository::new();
    fs::write(repository.path().join("memo/plank.md"), b"\xff").unwrap();
    assert!(repository.refusal().contains("could not be read"));

    let repository = Repository::new();
    fs::remove_dir_all(repository.path().join(".yidam")).unwrap();
    assert!(repository.refusal().contains("holds no corpus"));
}

#[test]
fn init_says_what_it_added_and_then_that_nothing_is_left() {
    let repository = Repository::new();
    let said = repository.tsom(&["init"]);
    assert_eq!(said.code, Some(0), "{}", said.stderr);
    assert_eq!(
        said.stdout,
        "Nothing to add. This repository is set up for tsom.\n"
    );
    fs::remove_file(repository.path().join(".yidam/config.toml")).unwrap();
    assert_eq!(
        repository.tsom(&["init"]).stdout,
        ".yidam/config.toml: added `memo` to `[object] paths`\n\
         .yidam/config.toml: added `.tsom/derive` to `[derive] paths`\n"
    );
    let said = repository.tsom(&["init", "memo"]);
    assert_eq!(said.code, Some(2));
    assert!(said.stderr.contains("takes no folder"), "{}", said.stderr);
}

/// Two sentences that share a footnote, and one that rests on two nodes and has a broken cite line.
const MEMO: &str = "It moved.[^a] It reads in feet.[^a]\n\nBoth hold.[^b]\n\n[^a]: cite: gage/outlet [verified]\n    > The gage was moved.\n\n[^b]: cite: gage/outlet\n    > The gage was moved.\n\n    cite: gage/weir\n    > It is steel.\n\n    cite: gage\n";

#[test]
fn a_finding_on_a_footnote_goes_to_its_cite_line_or_to_its_sentence() {
    let repository = Repository::new();
    repository.write("memo/plank.md", MEMO);
    let drift =
        r#"{"check":"derive-tag-drift","severity":"error","node":"gage/outlet","message":"tag"}"#;
    repository.yidam_says(
        1,
        &format!(
            r#"{{"format_version":"1","yidam":{{"version":"0.0.1"}},"derivations":[
            {{"path":".tsom/derive/memo/plank/a.yml","findings":[{drift}]}},
            {{"path":".tsom/derive/memo/plank/a.2.yml","findings":[{drift}]}},
            {{"path":".tsom/derive/memo/plank/b.yml","findings":[
                {{"check":"derive-span-drift","severity":"error","node":"gage/weir","message":"span"}},
                {{"check":"derive-beyond-reach","severity":"error","message":"reach"}}]}}]}}"#
        ),
    );
    let said = repository.tsom(&["check"]);
    assert_eq!(said.code, Some(1), "{}", said.stderr);
    let starts = [
        "memo/plank.md:3: error derive-beyond-reach: ",
        "memo/plank.md:5: error derive-tag-drift gage/outlet: ",
        "memo/plank.md:11: error derive-span-drift gage/weir: ",
        "memo/plank.md:14: error anchor-unreadable: ",
        "3 claim(s) in 1 file(s), 3 failing. Checked by yidam 0.0.1.",
    ];
    assert_eq!(said.stdout.lines().count(), starts.len(), "{}", said.stdout);
    for (line, start) in said.stdout.lines().zip(starts) {
        assert!(line.starts_with(start), "{line}");
    }
    let built =
        fs::read_to_string(repository.path().join(".tsom/derive/memo/plank/a.2.yml")).unwrap();
    assert!(
        built.contains("\"claim\": \"It reads in feet.\""),
        "{built}"
    );
}

#[test]
fn each_claim_of_a_document_has_its_verdict() {
    let repository = Repository::new();
    repository.write(
        "memo/plank.md",
        &format!("{MEMO}\n[^c]: cite: gage/weir\n    > It is steel.\n"),
    );
    let drift =
        r#"{"check":"derive-tag-drift","severity":"error","node":"gage/outlet","message":"tag"}"#;
    repository.yidam_says(
        1,
        &format!(
            r#"{{"format_version":"1","yidam":{{"version":"0.0.1"}},"derivations":[
            {{"path":".tsom/derive/memo/plank/a.yml","tier":"open","findings":[{drift}],
              "spans":[{{"node":"gage/outlet","span":"x","standing":"open"}}]}},
            {{"path":".tsom/derive/memo/plank/a.2.yml","tier":"odd","findings":[],
              "spans":[{{"node":"gage/weir","standing":"open"}}]}},
            {{"path":".tsom/derive/memo/plank/b.yml","findings":[],
              "spans":[{{"node":"gage/outlet","standing":"verified"}},{{"node":"gage/weir","standing":null}}]}}]}}"#
        ),
    );
    let report = tsom_core::check(repository.path()).unwrap();
    let document = tsom_core::read_document(repository.path(), "memo/plank.md").unwrap();
    let found: Vec<_> = report
        .verdicts
        .iter()
        .map(|verdict| {
            let claim = &document.claims[verdict.claim];
            assert_eq!(
                (claim.line, claim.anchors.len()),
                (verdict.line, verdict.standings.len())
            );
            let standings: Vec<_> = verdict
                .standings
                .iter()
                .map(|standing| standing.as_deref().unwrap_or("-"))
                .collect();
            (
                claim.text.as_str(),
                verdict.tier.as_deref(),
                standings.join(" "),
                verdict.failed,
                verdict.findings.len(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            ("It moved.", Some("open"), "open".to_owned(), true, 1),
            // yidam's spans are not this claim's anchors, so no standing is given to one.
            ("It reads in feet.", Some("odd"), "-".to_owned(), false, 0),
            // One of its cite lines has a fault.
            ("Both hold.", None, "verified -".to_owned(), true, 1),
            // No marker points to this footnote, so nothing is left to check.
            ("", None, String::new(), true, 1),
        ]
    );
    assert_eq!((report.claims, report.failing), (4, 3));
}

#[test]
fn an_answer_in_a_footnote_reaches_yidam_and_a_stale_one_goes_to_its_line() {
    let repository = Repository::new();
    repository.write(
        "memo/plank.md",
        "It moved.[^a]\n\n[^a]: cite: gage/outlet\n    > One.\n\n    refusal:\n    > Not why.\n\n    answer: It says when.\n",
    );
    repository.yidam_says(
        1,
        r#"{"format_version":"1","yidam":{"version":"0.0.1"},"derivations":[
        {"path":".tsom/derive/memo/plank/a.yml","findings":[
            {"check":"derive-stale-answer","severity":"error","node":"gage/outlet","message":"stale"}]}]}"#,
    );
    let said = repository.tsom(&["check"]);
    assert_eq!(said.code, Some(1), "{}", said.stderr);
    assert!(
        said.stdout
            .starts_with("memo/plank.md:6: error derive-stale-answer gage/outlet: stale\n"),
        "{}",
        said.stdout
    );
    let built =
        fs::read_to_string(repository.path().join(".tsom/derive/memo/plank/a.yml")).unwrap();
    let built: String = built.split_whitespace().collect::<Vec<_>>().join(" ");
    let answers = r#""answers": [ { "node": "gage/outlet", "refusal": "Not why.", "answer": "It says when." } ]"#;
    assert!(built.contains(answers), "{built}");
}

#[test]
fn a_finding_on_a_node_that_a_claim_quotes_twice_goes_to_the_sentence() {
    let repository = Repository::new();
    repository.write(
        "memo/plank.md",
        "It moved.[^a]\n\n[^a]: cite: gage/outlet\n    > One.\n\n    cite: gage/outlet\n    > Two.\n",
    );
    repository.yidam_says(
        1,
        r#"{"format_version":"1","yidam":{"version":"0.0.1"},"derivations":[
        {"path":".tsom/derive/memo/plank/a.yml","findings":[
            {"check":"derive-span-drift","severity":"error","node":"gage/outlet","message":"span"},
            {"check":"derive-span-drift","severity":"error","node":"gage/outlet","message":"span"}]}]}"#,
    );
    let said = repository.tsom(&["check"]);
    // Each of its two citations failed, so neither finding is a repeat.
    assert_eq!(
        said.stdout.matches("derive-span-drift").count(),
        2,
        "{}",
        said.stdout
    );
    assert!(
        said.stdout
            .starts_with("memo/plank.md:1: error derive-span-drift gage/outlet: "),
        "{}",
        said.stdout
    );
}

#[test]
fn a_claim_with_a_broken_cite_line_fails_even_when_its_other_anchor_passes() {
    let repository = Repository::new();
    repository.write(
        "memo/plank.md",
        "It moved.[^a]\n\n[^a]: cite: gage/outlet\n    > One.\n\n    cite: gage\n    > Two.\n",
    );
    repository.yidam_says(
        0,
        r#"{"format_version":"1","yidam":{"version":"0.0.1"},"derivations":[
        {"path":".tsom/derive/memo/plank/a.yml","findings":[]}]}"#,
    );
    let said = repository.tsom(&["check"]);
    assert_eq!(said.code, Some(1), "{}", said.stderr);
    assert!(
        said.stdout.contains("1 claim(s) in 1 file(s), 1 failing."),
        "{}",
        said.stdout
    );
}

/// Two claims. The first answers a refusal, and the second rests on nothing.
const ENTRY: &str = "id: gage\nclaims:\n  - text: It moved.\n    cites:\n      - node: gage/outlet.yml\n        tag: verified\n        span: |\n          The gage\n          was moved.\n    answers:\n      - node: gage/outlet\n        refusal: Not why.\n        answer: It says when.\n  - text: So.\n    cites: []\n";

/// A corpus with the one YAML document `text`, in a work of its own.
fn entries(text: &str) -> Repository {
    let repository = Repository::new();
    fs::remove_file(repository.path().join("tsom.toml")).unwrap();
    repository.write("entries/gage.yml", text);
    let init = repository.tsom(&["init", "entries"]);
    assert_eq!(init.code, Some(0), "{}", init.stderr);
    repository
}

#[test]
fn a_yaml_document_is_compiled_and_each_finding_gets_its_line() {
    let repository = entries(ENTRY);
    repository.yidam_says(
        1,
        r#"{"format_version":"1","yidam":{"version":"0.0.1"},"derivations":[
        {"path":".tsom/derive/entries/gage/line-3.yml","findings":[
            {"check":"derive-tag-drift","severity":"error","node":"gage/outlet","message":"tag"},
            {"check":"derive-stale-answer","severity":"error","node":"gage/outlet","message":"stale"}]},
        {"path":".tsom/derive/entries/gage/line-14.yml","findings":[
            {"check":"derive-beyond-reach","severity":"error","message":"reach"}]}]}"#,
    );
    let said = repository.tsom(&["check"]);
    assert_eq!(said.code, Some(1), "{}", said.stderr);
    assert_eq!(
        said.stdout,
        "entries/gage.yml:5: error derive-tag-drift gage/outlet: tag\n\
         entries/gage.yml:11: error derive-stale-answer gage/outlet: stale\n\
         entries/gage.yml:14: error derive-beyond-reach: reach\n\
         2 claim(s) in 1 file(s), 2 failing. Checked by yidam 0.0.1.\n"
    );
    let built = |line: usize| {
        let path = format!(".tsom/derive/entries/gage/line-{line}.yml");
        let text = fs::read_to_string(repository.path().join(path)).unwrap();
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    assert_eq!(
        built(3),
        r#"{ "claim": "It moved.", "reach": "internal", "cites": [ { "node": "gage/outlet", "tag": "verified", "span": "The gage\nwas moved." } ], "answers": [ { "node": "gage/outlet", "refusal": "Not why.", "answer": "It says when." } ] }"#
    );
    assert_eq!(
        built(14),
        r#"{ "claim": "So.", "reach": "internal", "cites": [] }"#
    );
}

#[test]
fn the_stricter_reach_of_the_document_and_the_destination_is_used() {
    for (destination, document, used) in [
        ("internal", "public", "public"),
        ("public", "attributed", "public"),
    ] {
        let repository = entries(&format!("reach: {document}\n{ENTRY}"));
        repository.write(
            "tsom.toml",
            &format!("[work.entries]\nfiles = [\"entries/*.yml\"]\n[destination.site]\nreach = \"{destination}\"\n"),
        );
        // The report does not matter here. The artifact is written before yidam runs.
        repository.tsom(&["check"]);
        let path = repository
            .path()
            .join(".tsom/derive/entries/gage/line-4.yml");
        let built = fs::read_to_string(path).unwrap();
        assert!(built.contains(&format!("\"reach\": \"{used}\"")), "{built}");
    }
}

#[test]
fn a_yaml_document_with_no_claim_fails() {
    let repository = entries("examined: []\n");
    repository.yidam_says(
        0,
        r#"{"format_version":"1","yidam":{"version":"0.0.1"},"derivations":[]}"#,
    );
    let said = repository.tsom(&["check"]);
    assert_eq!(said.code, Some(1), "{}", said.stderr);
    assert!(
        said.stdout
            .starts_with("entries/gage.yml:1: error claim-missing: "),
        "{}",
        said.stdout
    );
}

#[test]
fn two_claims_on_one_line_keep_a_finding_each() {
    let repository = Repository::new();
    repository.write(
        "memo/plank.md",
        "It moved.[^a] So.[^a]\n\n[^a]: cite: gage/outlet\n    > One.\n",
    );
    let reach = r#"{"check":"derive-beyond-reach","severity":"error","message":"reach"}"#;
    repository.yidam_says(
        1,
        &format!(
            r#"{{"format_version":"1","yidam":{{"version":"0.0.1"}},"derivations":[
            {{"path":".tsom/derive/memo/plank/a.yml","findings":[{reach}]}},
            {{"path":".tsom/derive/memo/plank/a.2.yml","findings":[{reach}]}}]}}"#
        ),
    );
    let said = repository.tsom(&["check"]);
    assert_eq!(
        said.stdout.matches(":1: error derive-beyond-reach").count(),
        2,
        "{}",
        said.stdout
    );
    assert!(
        said.stdout.contains("2 claim(s) in 1 file(s), 2 failing."),
        "{}",
        said.stdout
    );
}

#[test]
fn a_file_that_lacks_a_required_part_fails() {
    let repository = Repository::new();
    repository.write("memo/README.md", "# No claim here\n");
    repository.write(
        "tsom.toml",
        "[work.memo]\nfiles = [\"memo/*.md\"]\n\
         [destination.print]\nreach = \"internal\"\nrequires = [\"limits\"]\n\
         [destination.site]\nreach = \"internal\"\nrequires = [\"limits\", \"sources\"]\n",
    );
    // PLANK has neither part.
    let said = repository.tsom(&["check"]);
    assert_eq!(said.code, Some(1), "{}", said.stderr);
    assert_eq!(
        said.stdout,
        "memo/plank.md:1: error required-missing: the destinations `print` and `site` require `limits`, and this file has no such key or section\n\
         memo/plank.md:1: error required-missing: the destination `site` requires `sources`, and this file has no such key or section\n\
         2 claim(s) in 2 file(s), 0 failing. 1 file(s) lack a required part. Checked by yidam 0.0.1.\n"
    );

    repository.write(
        "memo/plank.md",
        &format!("{PLANK}\n## Limits\n\nSome.\n\n## Sources\n\n## Sources\n"),
    );
    let said = repository.tsom(&["check"]);
    assert_eq!(said.code, Some(1), "{}", said.stderr);
    assert!(
        said.stdout.starts_with("memo/plank.md:15: error required-empty: the destination `site` requires `sources`, and it is empty here\n2 claim(s)"),
        "{}",
        said.stdout
    );

    // One section of that name with words is enough.
    repository.write(
        "memo/plank.md",
        &format!("{PLANK}\n## Limits\n\nSome.\n\n## Sources\n\n## Sources\n\nOne.\n"),
    );
    let said = repository.tsom(&["check"]);
    assert_eq!(said.code, Some(0), "{}{}", said.stdout, said.stderr);
}

#[test]
fn each_work_is_held_to_its_own_destination() {
    let repository = entries("claim: So.\ncites: []\n");
    repository.write(
        "tsom.toml",
        "[work.memo]\nfiles = [\"memo/*.md\"]\n[work.entries]\nfiles = [\"entries/*.yml\"]\n\
         [destination.feed]\nreach = \"public\"\nrequires = [\"limits\"]\nworks = [\"entries\"]\n",
    );
    repository.yidam_says(
        0,
        &TWO_PASS.replace(
            "\"derivations\":[",
            "\"derivations\":[{\"path\":\".tsom/derive/entries/gage/line-1.yml\",\"findings\":[]},",
        ),
    );
    let said = repository.tsom(&["check"]);
    assert_eq!(said.code, Some(1), "{}", said.stderr);
    assert!(
        said.stdout.starts_with(
            "entries/gage.yml:1: error required-missing: the destination `feed` requires `limits`"
        ),
        "{}",
        said.stdout
    );
    assert_eq!(said.stdout.lines().count(), 2, "{}", said.stdout);
    let reach = |artifact: &str| {
        let path = repository.path().join(".tsom/derive").join(artifact);
        fs::read_to_string(path).unwrap()
    };
    assert!(reach("entries/gage/line-1.yml").contains("\"public\""));
    assert!(reach("memo/plank/line-3.yml").contains("\"internal\""));
}

#[test]
fn adopt_rewrites_an_older_form_and_check_then_reads_it() {
    let old = "assertion: So.\nrests_on:\n  - node: gage/outlet\n    quote: Words.\n";
    let repository = entries(old);
    let file = repository.path().join("entries/gage.yml");
    let refusal = repository.refusal();
    assert!(
        refusal.contains("entries/gage.yml:1: this is an older form")
            && refusal.contains("`tsom adopt`"),
        "{refusal}"
    );

    let keys =
        "entries/gage.yml: assertion -> claim (1), quote -> span (1), rests_on -> cites (1)\n";
    let must = "Code of your own that reads the older keys must change too.\n";
    let said = repository.tsom(&["adopt", "--dry-run"]);
    assert_eq!(
        said.stdout,
        format!("{keys}1 file(s) would change, and nothing was written. {must}")
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), old);

    let said = repository.tsom(&["adopt"]);
    assert_eq!(
        (said.code, said.stdout),
        (Some(0), format!("{keys}1 file(s) changed. {must}"))
    );
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "claim: So.\ncites:\n  - node: gage/outlet\n    span: Words.\n"
    );
    let said = repository.tsom(&["adopt"]);
    assert_eq!(
        said.stdout,
        "Nothing to rewrite. No file has an older form.\n"
    );

    repository.yidam_says(
        0,
        r#"{"format_version":"1","yidam":{"version":"0.0.1"},"derivations":[
        {"path":".tsom/derive/entries/gage/line-1.yml","findings":[]}]}"#,
    );
    let said = repository.tsom(&["check"]);
    assert_eq!(said.code, Some(0), "{}{}", said.stdout, said.stderr);
}

#[test]
fn adopt_that_cannot_run_exits_with_2() {
    let repository = entries("claim: x\nrests_on: [\n");
    let said = repository.tsom(&["adopt"]);
    assert_eq!(said.code, Some(2), "{}", said.stdout);
    assert!(
        said.stderr
            .contains("entries/gage.yml:2: tsom cannot rewrite this file")
            && said.stdout.is_empty(),
        "{}",
        said.stderr
    );
}

#[test]
fn each_destination_says_whether_it_admits_the_claim() {
    let repository = Repository::new();
    repository.write("memo/plank.md", &PLANK[..PLANK.find("So.").unwrap()]);
    repository.write(
        "tsom.toml",
        "[work.memo]\nfiles = [\"memo/*.md\"]\n[destination.draft]\nreach = \"internal\"\n[destination.site]\nreach = \"public\"\n[destination.press]\nreach = \"public\"\n[destination.elsewhere]\nreach = \"attributed\"\nworks = [\"other\"]\n[work.other]\nfiles = [\"memo/plank.md\"]\n",
    );
    let beyond = r#"[{"check":"derive-beyond-reach","severity":"error","message":"reach"}]"#;
    let report = |internal: &str| {
        format!(
            r#"{{"format_version":"1","yidam":{{"version":"0.0.1"}},"derivations":[
            {{"path":".tsom/derive/memo/plank/line-3.yml","findings":{beyond}}},
            {{"path":".tsom/derive/memo/plank/line-3.attributed.yml","findings":{beyond}}}{internal}]}}"#
        )
    };
    let internal =
        r#",{"path":".tsom/derive/memo/plank/line-3.internal.yml","tier":"open","findings":[]}"#;
    repository.yidam_says(1, &report(internal));
    let checked = tsom_core::check(repository.path()).unwrap();
    let said: Vec<_> = checked.verdicts[0]
        .destinations
        .iter()
        .map(|said| (said.destination.as_str(), said.admits))
        .collect();
    assert_eq!(
        said,
        [
            ("draft", Some(true)),
            ("elsewhere", Some(false)),
            ("press", Some(false)),
            ("site", Some(false))
        ]
    );
    // The question is not a claim, and what yidam says of it is no finding.
    assert_eq!(
        (
            checked.claims,
            checked.findings.len(),
            checked.verdicts[0].findings.len()
        ),
        (1, 1, 1)
    );
    let built = |name: &str| {
        fs::read_to_string(
            repository
                .path()
                .join(format!(".tsom/derive/memo/plank/line-3{name}.yml")),
        )
        .unwrap()
    };
    assert!(built("").contains("\"public\"") && built(".internal").contains("\"internal\""));
    assert_eq!(built("").replace("public", "internal"), built(".internal"));

    // With no tier, yidam weighed nothing.
    repository.yidam_says(1, &report(&internal.replace(r#""tier":"open","#, "")));
    let checked = tsom_core::check(repository.path()).unwrap();
    assert_eq!(checked.verdicts[0].destinations[0].admits, None);

    repository.yidam_says(1, &report(""));
    let refusal = repository.refusal();
    assert!(refusal.contains("line-3.internal.yml"), "{refusal}");
}

#[test]
fn the_evidence_of_an_anchor_is_read_through_yidam() {
    let repository = Repository::new();
    repository.write(
        ".yidam/bin/show.json",
        r#"{"format_version":"1","label":"The outlet gage","content":"description: |\n  One.\n\n  The gage\n  was moved. Twice.\n"}"#,
    );
    repository.write(
        ".yidam/bin/claims.json",
        r#"{"format_version":"1","claims":[{"sources":[".yidam/catalog/usgs.md","elsewhere.md",".yidam/catalog/usgs.md"]},{}]}"#,
    );
    repository.yidam_says(0, "");
    let root = repository.path();
    let found = tsom_core::evidence(root, "--version", "gage was").unwrap();
    assert_eq!(found.label.as_deref(), Some("The outlet gage"));
    assert_eq!(
        found.passage.as_deref(),
        Some("The gage\nwas moved. Twice.")
    );
    assert_eq!(found.sources, ["usgs", "elsewhere"]);
    // A name from a manuscript is never an option.
    let args = |command: &str| {
        fs::read_to_string(root.join(".yidam/bin").join(format!("{command}.args"))).unwrap()
    };
    assert!(
        args("show").trim().ends_with("-- --version"),
        "{}",
        args("show")
    );
    assert!(
        args("claims").trim().ends_with("--node=--version"),
        "{}",
        args("claims")
    );

    repository.write(".yidam/bin/stderr", "Error: unknown-node");
    repository.yidam_says(2, "");
    let error = tsom_core::evidence(root, "gage/none", "x")
        .unwrap_err()
        .to_string();
    assert!(error.contains("unknown-node"), "{error}");
}

#[test]
fn a_search_of_the_corpus_is_what_yidam_found() {
    let repository = Repository::new();
    let root = repository.path();
    let say = |json: &str| repository.write(".yidam/bin/retrieve.json", json);
    repository.yidam_says(0, "");
    say(
        r#"{"format_version":"1","absence":null,"degraded":true,"results":[{"id":"gage/b","label":"B","text":"It\n\n fell.","score":2},{"id":"gage/a","label":null,"text":""}]}"#,
    );
    let found = tsom_core::search(root, "--k\n 99").unwrap();
    let hits: Vec<[&str; 3]> = found
        .hits
        .iter()
        .map(|hit| [&*hit.node, &*hit.label, &*hit.snippet])
        .collect();
    assert_eq!(
        hits,
        [["gage/b", "B", "It fell."], ["gage/a", "gage/a", ""]]
    );
    assert!(found.by_words && found.absence.is_none());
    // What the writer looks for is never an option.
    let args = fs::read_to_string(root.join(".yidam/bin/retrieve.args")).unwrap();
    assert!(args.trim().ends_with("--k 10 -- --k 99"), "{args}");

    say(
        r#"{"format_version":"1","absence":{"code":"no-term-match","message":"none"},"results":[]}"#,
    );
    let found = tsom_core::search(root, "x").unwrap();
    assert_eq!(found.absence.as_deref(), Some("none"));
    assert!(!found.by_words && found.hits.is_empty());

    repository.write(".yidam/bin/stderr", "Error: no corpus");
    repository.yidam_says(2, "");
    let error = tsom_core::search(root, "x").unwrap_err();
    assert!(error.to_string().contains("no corpus"), "{error}");
}

#[test]
fn a_node_is_read_in_the_pieces_that_a_writer_can_quote() {
    let repository = Repository::new();
    let root = repository.path();
    repository.write(
        ".yidam/bin/show.json",
        r#"{"format_version":"1","label":"The gage","content":"description: |\n  It fell. [verified] It does not\n  say why.\n\n  It rose.\nproperties:\n  kind: river\n  note: It is old.\nrefuses:\n  - span: It does not say why.\n"}"#,
    );
    repository.write(
        ".yidam/bin/claims.json",
        r#"{"format_version":"1","claims":[]}"#,
    );
    repository.yidam_says(0, "");
    let found = tsom_core::read_node(root, "gage/a").unwrap();
    assert_eq!(found.label.as_deref(), Some("The gage"));
    let passages: Vec<(&str, Vec<&str>, usize)> = found
        .passages
        .iter()
        .map(|passage| {
            let sentences = passage.pieces.iter().filter(|piece| piece.is_sentence);
            let sentences = sentences.map(|piece| piece.text.as_str()).collect();
            (passage.key.as_str(), sentences, passage.refusals.len())
        })
        .collect();
    assert_eq!(
        passages,
        [
            ("description", vec!["It fell.", "It does not\nsay why."], 1),
            ("description", vec!["It rose."], 0),
            ("note", vec!["It is old."], 0),
        ]
    );
    // The evidence of an anchor names the refusals of its own paragraph, and of no other.
    let refusals = |span: &str| {
        let found = tsom_core::evidence(root, "gage/a", span).unwrap();
        found.refusals
    };
    assert_eq!(refusals("It fell."), ["It does not say why."]);
    assert!(refusals("It rose.").is_empty());
    assert!(refusals("Nowhere.").is_empty());
}
