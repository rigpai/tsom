//! Runs the built `tsom` command.

use std::process::{Command, Output};

fn tsom(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tsom"))
        .args(args)
        .output()
        .expect("the tsom command runs")
}

#[test]
fn version_flag_prints_the_engine_version() {
    let output = tsom(&["--version"]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).expect("the output is UTF-8");
    assert_eq!(stdout.trim(), format!("tsom {}", tsom_core::version()));
}

#[test]
fn a_command_that_is_not_built_exits_with_2_and_says_so() {
    let output = tsom(&["adopt"]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).expect("the output is UTF-8");
    assert!(stderr.contains("tsom adopt is not built yet"), "{stderr}");
    assert!(output.stdout.is_empty());
}

#[test]
fn an_unknown_command_exits_with_2() {
    let output = tsom(&["publish"]);
    assert_eq!(output.status.code(), Some(2));
}
