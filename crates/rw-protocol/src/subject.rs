//! Subjects: what is being reviewed, and the two revisions it compares.
//!
//! See `docs/bible.md`: Glossary (Subject, Base / head) and Specifications → CLI.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What to review, before RW has looked anything up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SubjectSpec {
    /// The working tree against HEAD. Untracked files count unless they are ignored.
    Worktree,
    /// A branch, or any other revision, against its merge base with the default branch.
    Branch {
        /// The branch name or revision.
        name: String,
    },
    /// A commit range `base..head`: `head` against its merge base with `base`.
    Range {
        /// The revision the range starts from.
        base: String,
        /// The revision the range ends at.
        head: String,
    },
    /// A pull request by number. RW fetches `refs/pull/<number>/head` and writes nothing back.
    Pr {
        /// The pull request number.
        number: u64,
    },
    /// A snapshot `rw snapshot` recorded: the working tree as it was then,
    /// against the HEAD it was taken from.
    Snapshot {
        /// The snapshot's number, as `rw snapshot` printed it.
        number: u64,
    },
}

/// Which form of subject this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum SubjectKind {
    Worktree,
    Branch,
    Range,
    Pr,
    Snapshot,
}

/// A subject resolved to the two revisions it compares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Subject {
    pub kind: SubjectKind,
    /// The revision the change starts from. For a branch, range or pull request
    /// this is a merge base, not the tip of the target branch.
    pub base: Revision,
    /// The revision under review.
    pub head: Revision,
    /// The pull request number, when the subject is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<u64>,
    /// The snapshot's number, when the subject is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<u64>,
    /// Anything a reviewer should know about how RW arrived at this subject,
    /// in words: something it had to leave out, such as a directory in the
    /// working tree that git cannot record, or a setting it ignored. Every
    /// surface shows these, so nothing happens silently.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// One side of a subject.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Revision {
    /// The revision's ID: a commit ID, or a tree ID when `kind` is `tree`.
    pub id: String,
    pub kind: RevisionKind,
    /// The ID of the tree this revision compares. Equal to `id` when `kind` is `tree`.
    pub tree: String,
    /// The name this revision was resolved from, such as a branch, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// What a revision's ID names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum RevisionKind {
    /// A commit.
    Commit,
    /// A tree with no commit: a snapshot of the working tree, or the empty
    /// tree that stands in for the base of a repository with no commits.
    Tree,
}
