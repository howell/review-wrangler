//! Errors from git access, subject resolution and diffing.

use std::path::PathBuf;

/// What went wrong, in words a user can act on.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot run git ({0}). RW needs git 2.39 or later on the PATH")]
    GitNotFound(#[source] std::io::Error),

    #[error("`git {command}` failed: {stderr}")]
    Git { command: String, stderr: String },

    #[error("unexpected output from `git {command}`: {detail}")]
    UnexpectedGitOutput { command: String, detail: String },

    #[error("{} is not inside a git repository", path.display())]
    NotARepository { path: PathBuf },

    #[error("this repository has no working tree, so there is no working-tree subject to review")]
    NoWorkTree,

    #[error("no branch or revision named `{0}`")]
    UnknownRevision(String),

    #[error(
        "`{a}` and `{b}` have no common ancestor, so there is no merge base to compare against"
    )]
    NoMergeBase { a: String, b: String },

    #[error(
        "cannot tell which branch is the default (tried {tried}). Set `default_branch` in your own config file or in RW_DEFAULT_BRANCH, or pass --base"
    )]
    NoDefaultBranch { tried: String },

    #[error(
        "fetched pull request {number}, but `{remote}` has no `{target}` to compare it against. Name the branch with --base, or set `default_branch` in your own config file"
    )]
    NoPullRequestTarget { remote: String, target: String, number: u64 },

    #[error("{0}")]
    InvalidSubject(String),

    #[error(
        "`{number}` could be pull request {number} or the {kind} `{number}`. Say which: --pr {number} for the pull request, or --rev {number} for the {kind}"
    )]
    AmbiguousNumber { number: String, kind: &'static str },

    #[error(
        "the working tree has no map: a map needs a head that stays put. Record it with `rw snapshot` and name the snapshot, or commit the work and name the branch or a revision such as HEAD"
    )]
    WorkTreeHasNoMap,

    #[error(
        "there is no snapshot {number}. `rw snapshot` records the working tree and prints its name"
    )]
    NoSuchSnapshot { number: u64 },

    #[error("invalid configuration in {origin}: {message}")]
    Config { origin: String, message: String },

    #[error("object {id} is missing from the repository")]
    MissingObject { id: String },

    #[error("{context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn io(context: impl Into<String>, source: std::io::Error) -> Self {
        Self::Io { context: context.into(), source }
    }
}
