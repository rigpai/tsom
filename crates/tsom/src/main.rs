//! The `tsom` command. It runs the engine without a window.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use tsom_core::{AdoptReport, CheckReport, Error};

/// The exit codes are yidam's. A gate ran, and the manuscript failed it.
const FAILED: u8 = 1;

/// The command could not run, so there is no verdict.
const COULD_NOT_RUN: u8 = 2;

/// A writing tool for prose that cites a yidam corpus.
#[derive(Parser)]
#[command(name = "tsom", version = tsom_core::version())]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct Root {
    /// A folder in the repository that holds the corpus. The default is the folder you are in.
    #[arg(long, value_name = "DIR", default_value = ".")]
    root: PathBuf,
}

#[derive(Subcommand)]
enum Command {
    /// Check every manuscript in tsom.toml against the corpus.
    ///
    /// Exits with 0 when every claim passes, 1 when one fails, and 2 when the check could not run.
    Check {
        #[command(flatten)]
        root: Root,
    },
    /// Set up a corpus's repository for tsom.
    ///
    /// Adds tsom.toml, and the lines that .yidam/config.toml lacks. It changes nothing else.
    Init {
        /// The folders that hold manuscripts. Each one becomes a work.
        folders: Vec<String>,
        #[command(flatten)]
        root: Root,
    },
    /// Rewrite the older forms of a claim in every manuscript in tsom.toml.
    ///
    /// `rests_on` becomes `cites`, `quote` becomes `span`, and `assertion` becomes `claim`. Nothing else changes. Code of
    /// your own that reads the older keys must change too.
    Adopt {
        /// Say what would change, and write nothing.
        #[arg(long)]
        dry_run: bool,
        #[command(flatten)]
        root: Root,
    },
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Check { root } => check(&root.root),
        Command::Init { folders, root } => init(&root.root, &folders),
        Command::Adopt { dry_run, root } => adopt(&root.root, dry_run),
    };
    result.unwrap_or_else(|error| {
        eprintln!("tsom: {error}");
        ExitCode::from(COULD_NOT_RUN)
    })
}

fn check(start: &Path) -> Result<ExitCode, Error> {
    let report = tsom_core::check(&tsom_core::find_root(start)?)?;
    if !report.notes.is_empty() {
        eprintln!("{}", report.notes);
    }
    print(&render(&report));
    Ok(if report.passed() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(FAILED)
    })
}

/// One line for each finding, which an editor can open, and then the count.
fn render(report: &CheckReport) -> String {
    let mut text = String::new();
    for finding in &report.findings {
        let node = finding
            .node
            .as_ref()
            .map(|node| format!(" {node}"))
            .unwrap_or_default();
        // Writing to a `String` cannot fail.
        let _ = writeln!(
            text,
            "{}:{}: {} {}{node}: {}",
            finding.file, finding.line, finding.severity, finding.check, finding.message
        );
    }
    let lacking = match report.lacking {
        0 => String::new(),
        files => format!(" {files} file(s) lack a required part."),
    };
    let _ = writeln!(
        text,
        "{} claim(s) in {} file(s), {} failing.{lacking} Checked by yidam {}.",
        report.claims, report.files, report.failing, report.yidam
    );
    text
}

fn init(start: &Path, folders: &[String]) -> Result<ExitCode, Error> {
    let report = tsom_core::init(&tsom_core::find_root(start)?, folders)?;
    if report.changes.is_empty() {
        print("Nothing to add. This repository is set up for tsom.\n");
    } else {
        print(&format!("{}\n", report.changes.join("\n")));
    }
    Ok(ExitCode::SUCCESS)
}

fn adopt(start: &Path, dry_run: bool) -> Result<ExitCode, Error> {
    let report = tsom_core::adopt(&tsom_core::find_root(start)?, dry_run)?;
    print(&render_adopted(&report, dry_run));
    Ok(ExitCode::SUCCESS)
}

/// One line for each file, and then what to do next.
fn render_adopted(report: &AdoptReport, dry_run: bool) -> String {
    if report.files.is_empty() {
        return "Nothing to rewrite. No file has an older form.\n".to_owned();
    }
    let mut text = String::new();
    for file in &report.files {
        let keys: Vec<String> = file
            .keys
            .iter()
            .map(|(old, new, count)| format!("{old} -> {new} ({count})"))
            .collect();
        // Writing to a `String` cannot fail.
        let _ = writeln!(text, "{}: {}", file.file, keys.join(", "));
    }
    let count = report.files.len();
    let _ = writeln!(
        text,
        "{count} file(s) {}. Code of your own that reads the older keys must change too.",
        if dry_run {
            "would change, and nothing was written"
        } else {
            "changed"
        }
    );
    text
}

/// Prints the answer. A reader that closes early, such as `head`, is not a fault.
fn print(text: &str) {
    let _ = std::io::stdout().write_all(text.as_bytes());
}
