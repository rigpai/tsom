//! The `tsom` command. It runs the engine without a window.

use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// The exit code of a command that is not built yet.
const NOT_BUILT: u8 = 1;

/// A writing tool for prose that cites a yidam corpus.
#[derive(Parser)]
#[command(name = "tsom", version = tsom_core::version())]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check a manuscript against its corpus. Not built yet.
    Check,
    /// Set up a corpus's repository for tsom. Not built yet.
    Init,
    /// Rewrite older citation forms. Not built yet.
    Adopt,
}

impl Command {
    const fn name(&self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Init => "init",
            Self::Adopt => "adopt",
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    eprintln!(
        "tsom {} is not built yet. tsom is at the design stage.",
        cli.command.name()
    );
    ExitCode::from(NOT_BUILT)
}
