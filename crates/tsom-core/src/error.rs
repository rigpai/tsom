//! Why a command could not run.

use std::path::{Path, PathBuf};

/// A command could not run, so there is no verdict. The `tsom` command exits with 2.
///
/// A manuscript that fails its check is not an error. It is a [`crate::CheckReport`] that did not pass.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{} holds no corpus: there is no `.yidam` folder in it or above it", .0.display())]
    NoCorpus(PathBuf),

    #[error("there is no tsom.toml in {}. Run `tsom init <folder>` first", .0.display())]
    NoManifest(PathBuf),

    #[error("{} could not be read: {source}", path.display())]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("{} could not be written: {source}", path.display())]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("{} does not load: {message}", path.display())]
    Load { path: PathBuf, message: String },

    #[error("tsom.toml names no work, so there is nothing to check")]
    NoWork,

    #[error("no work in tsom.toml names `{0}`, so tsom does not open it")]
    NotInAWork(String),

    #[error("the work `{work}` names `{pattern}`, and {reason}")]
    Pattern {
        work: String,
        pattern: String,
        reason: &'static str,
    },

    #[error("the destination `{destination}` in tsom.toml cannot be right: {reason}")]
    Destination { destination: String, reason: String },

    #[error("`{folder}` cannot be a work: {reason}")]
    Folder {
        folder: String,
        reason: &'static str,
    },

    #[error(
        "tsom.toml exists, so `tsom init` takes no folder. Add the work to tsom.toml, then run `tsom init`"
    )]
    ManifestExists,

    #[error("name the folders that hold the manuscript: `tsom init <folder>`")]
    NoFolder,

    #[error("{place}: tsom cannot check {what} yet, so it gives no verdict")]
    NotBuilt { place: String, what: &'static str },

    #[error(
        "{place}: this is an older form of a claim. Run `tsom adopt`, which gives its keys their new names"
    )]
    Older { place: String },

    #[error("{place}: tsom cannot rewrite this file: {reason}. Nothing was written")]
    Adopt { place: String, reason: String },

    #[error("{place}: tsom cannot save this change: {reason}. Nothing was written")]
    Save { place: String, reason: String },

    #[error("`{0}` changed on disk after it was opened. Nothing was written. Open it again")]
    Changed(String),

    #[error("{} is a symbolic link. tsom empties its build folder, and it does not do that through a link", .0.display())]
    BuildFolderIsLink(PathBuf),

    #[error("no yidam was found in `.yidam/bin`, `YIDAM_BIN`, `PATH` or the mise shims")]
    NoYidam,

    #[error("{} did not start: {source}", path.display())]
    YidamStart {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("{} could not check the anchors ({status}):\n{stderr}", path.display())]
    YidamFailed {
        path: PathBuf,
        status: String,
        stderr: String,
    },

    #[error("{} gave a report that does not load: {message}", path.display())]
    YidamReport { path: PathBuf, message: String },

    #[error("yidam's report has format version `{0}`, and tsom reads version 1")]
    YidamFormat(String),

    #[error(
        "yidam did not report on {path}. Run `tsom init`, so that `[derive] paths` names the build folder"
    )]
    NotReported { path: String },

    #[error(
        "`suggestions = false` in tsom.toml turns suggestions off for this project, so nothing is sent"
    )]
    SuggestionsOff,

    #[error(
        "`.yidam/private-paths` keeps `{0}` private, so tsom sends no sentence of it to a model"
    )]
    PrivateManuscript(String),

    #[error(
        "`.yidam/private-paths` cannot be applied: {0}. Nothing is sent, because it may name this text"
    )]
    PrivatePaths(String),

    #[error(
        "you have not agreed that tsom sends anything of this project. Nothing was sent. Choose Suggestions to read what it sends"
    )]
    NotAgreed,

    #[error("the notice has no link {0}, and the app opens no other address")]
    NoLink(usize),

    #[error("{place} does not give tsom its key, or does not take one: {reason}")]
    KeyStore { place: &'static str, reason: String },

    /// What is wrong with the key, when the writer gave it or tested it, and asked for no suggestion.
    #[error("{0}")]
    Key(crate::NoAnswer),

    #[error("there is no suggestion: {0}")]
    NoSuggestion(#[from] crate::NoAnswer),

    #[error("the wording was not checked: {0}")]
    NotChecked(crate::NoAnswer),

    #[error("the sentence cites nothing, so there is nothing to hold its wording to")]
    NothingCited,

    #[error(
        "`.yidam/private-paths` keeps the node `{0}` private, or tsom cannot tell whether it does. Nothing was sent, because a warning needs every node that the sentence cites"
    )]
    PrivateNode(String),

    #[error(
        "tsom could not read any words of `{0}`. Nothing was sent, because a warning needs every node that the sentence cites"
    )]
    NodeNotRead(String),

    #[error(
        "the nodes that the sentence cites are too long to check: {0}. Nothing was sent, because a warning needs the whole of each"
    )]
    NodesTooLong(String),

    #[error("yidam says that the check failed, and its report holds no error that tsom can read")]
    Unexplained,
}

impl Error {
    pub(crate) fn read(path: &Path, source: std::io::Error) -> Self {
        Self::Read {
            path: path.to_path_buf(),
            source,
        }
    }

    pub(crate) fn write(path: &Path, source: std::io::Error) -> Self {
        Self::Write {
            path: path.to_path_buf(),
            source,
        }
    }

    pub(crate) fn load(path: &Path, message: impl ToString) -> Self {
        Self::Load {
            path: path.to_path_buf(),
            message: message.to_string().trim_end().to_owned(),
        }
    }
}
