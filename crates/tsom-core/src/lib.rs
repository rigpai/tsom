//! The tsom engine.
//!
//! The `tsom` command and the desktop app both call this crate.
//! `docs/rfcs/0001-a-manuscript-cites-the-corpus-by-span.md` holds the design.
//!
//! [`init`] sets up a corpus's repository, [`adopt`] rewrites the older forms of a claim, and [`check`]
//! holds its manuscripts to yidam's check. The app
//! starts with [`open_project`], [`read_document`] gives it one file as a tree, [`save()`] puts the blocks that the
//! writer changed back into the file, and [`evidence`] gives it what stands around an anchor's words.
//! [`Suggester`] asks a model which words of the corpus support a sentence, once the writer has agreed. [`Asker`] is the
//! part of it that sends, and knows nothing of the writer's consent. Only the measure uses it by itself. It also checks
//! the wording of a sentence, which the app cannot ask for yet.

mod adopt;
mod anchor;
mod build;
mod check;
mod consent;
mod corpus;
mod document;
mod error;
mod evidence;
mod figures;
mod init;
mod inline;
mod key;
mod manifest;
mod parts;
mod private;
mod project;
mod save;
mod suggest;
mod wording;
mod yaml;
mod yidam;

use std::path::{Path, PathBuf};

pub use adopt::{AdoptReport, AdoptedFile, adopt};
pub use anchor::{Anchor, Answer, Claim};
pub use check::{Admission, CheckReport, Finder, Finding, Verdict, check};
pub use consent::{Link, Notice, Setup, Suggester, address_of, notice};
pub use corpus::{Hit, NodeText, Passage, Piece, Search, node_file, read_node, search};
pub use document::{AsIs, Block, Content, Document, Mark, Note, Run, Sentence, read_document};
pub use error::Error;
pub use evidence::{Evidence, evidence};
pub use figures::figures;
pub use init::{InitReport, init};
pub use manifest::Reach;
pub use project::{ListedFile, Project, WorkFiles, open_project};
pub use save::{Change, Draft, save};
pub use suggest::{Asker, Model, NoAnswer, Spent, Suggested, Suggestions, candidates};
pub use wording::{Checked, Cited, Warning, Wording, node_parts};

/// Returns the engine's version.
#[must_use]
pub const fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// The repository that holds the corpus: `start`, or the nearest folder above it that has a `.yidam` folder.
///
/// # Errors
///
/// Returns an error when there is none.
pub fn find_root(start: &Path) -> Result<PathBuf, Error> {
    let full = start
        .canonicalize()
        .map_err(|source| Error::read(start, source))?;
    full.ancestors()
        .find(|folder| folder.join(".yidam").is_dir())
        .map(Path::to_path_buf)
        .ok_or_else(|| Error::NoCorpus(full.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_has_three_numbers() {
        let parts: Vec<&str> = version().split('.').collect();
        assert_eq!(parts.len(), 3, "not a three-part version: {}", version());
        for part in parts {
            assert!(part.parse::<u64>().is_ok(), "not a number: {part}");
        }
    }

    #[test]
    fn the_root_is_the_nearest_folder_with_a_corpus() {
        let outer = tempfile::tempdir().unwrap();
        let inner = outer.path().join("corpus/platform/deep");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::create_dir(outer.path().join("corpus/.yidam")).unwrap();
        let root = outer.path().join("corpus").canonicalize().unwrap();
        assert_eq!(find_root(&inner).unwrap(), root);
        let error = find_root(outer.path()).unwrap_err().to_string();
        assert!(error.contains("holds no corpus"), "{error}");
    }
}
