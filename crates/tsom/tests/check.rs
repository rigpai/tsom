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
            "[work.m]\nfiles = [\"memo/plank.md\", \"memo/x.yml\"]\n",
            "memo/x.yml: tsom cannot check a file that is not Markdown",
        ),
        (
            "tsom.toml",
            "[work.m]\nfiles = [\"memo/*.md\"]\n[destination.d]\nreach = \"public\"\nrequires = [\"limits\"]\n",
            "cannot check `requires`",
        ),
    ] {
        let repository = Repository::new();
        repository.write("memo/x.yml", "claim: c\n");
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
            {"check":"derive-span-drift","severity":"error","node":"gage/outlet","message":"span"}]}]}"#,
    );
    let said = repository.tsom(&["check"]);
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
