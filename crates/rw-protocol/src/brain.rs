//! Brains: one reviewer's record of what they have accepted on one subject.
//!
//! Review state is content, not pointers (principle 4): a brain stores the
//! lines a reviewer read, with their file and the lines around them, so that
//! no push, rebase or new map can lose it. A hunk with no lines, such as a
//! replaced binary file, is stored as a hunk.
//!
//! See `docs/bible.md`: D-20, D-21, D-36, and Specifications → Brain matching.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::diff::HunkId;
use crate::map::{MapRevision, UnknownFields};
use crate::subject::{Subject, SubjectSpec};

/// What one reviewer has accepted on one subject. It stays on this machine
/// unless the reviewer exports it (D-21).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReviewerBrain {
    pub reviewer: String,
    pub subject: BrainSubject,
    /// What was read, as content: one entry for each accepted line.
    pub accepted: Vec<AcceptedLine>,
    /// Accepted hunks that have no lines.
    pub accepted_hunks: Vec<AcceptedHunk>,
    /// The map the reviewer last had open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<SeenMap>,
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

/// The subject a brain belongs to. It names the line of work, not one
/// revision of it, so that the brain carries across pushes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BrainSubject {
    /// The repository, by the name of its directory.
    pub repo: String,
    /// The pull request, when the subject is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr: Option<u64>,
    /// The branch under review, or the revision it was named by when that is
    /// not a branch. A snapshot belongs to the branch it was taken on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

/// The map revision a reviewer last had open, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SeenMap {
    pub revision: MapRevision,
    pub seen_at: String,
}

/// Whether an accepted line was added or removed by the change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum AcceptedKind {
    Added,
    Removed,
}

/// The lines around an accepted line, on its own side of the change: up to
/// three before and three after, each without its line ending.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LineContext {
    pub before: Vec<String>,
    pub after: Vec<String>,
}

/// One added or removed line a reviewer has read at source level.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AcceptedLine {
    /// The file's path on the line's own side: at head for an added line, at
    /// base for a removed one.
    pub file: String,
    /// SHA-256 of the path's bytes, in hex, when the path is not valid UTF-8.
    /// Where it is present, matching compares it and not `file`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_hash: Option<String>,
    /// The enclosing function or class, once RW parses code (M2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    pub kind: AcceptedKind,
    /// The line, without its line ending.
    pub text: String,
    /// SHA-256 of the line's bytes, in hex, when the line is not valid UTF-8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_hash: Option<String>,
    pub context: LineContext,
    /// The base revision it was read against.
    pub base: String,
    /// The head revision it was read against.
    pub head: String,
    /// How closely it was read: 1 skim, 2 read, 3 careful.
    #[schemars(range(min = 1, max = 3))]
    pub scrutiny: u8,
    pub accepted_at: String,
    /// The exemplar, when it was accepted through a pattern chapter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub covered_by: Option<String>,
    /// The hunk it was accepted in. This is no part of what the line is: a
    /// line is matched by its content. It only settles which of several
    /// identical lines, with identical lines around them, an acceptance
    /// belongs to, for as long as that hunk exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hunk: Option<HunkId>,
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

/// An accepted hunk that has no lines: a binary file swapped, a submodule
/// moved, a pure rename or copy, a mode change, a file too large to diff.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AcceptedHunk {
    /// The path at base. Empty for a side the change does not have.
    pub old_file: String,
    /// The path at head.
    pub new_file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old_file_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_file_hash: Option<String>,
    /// The blob at base, or for a submodule the commit it points at.
    pub old_blob: String,
    pub new_blob: String,
    /// The mode at base, in octal. Empty for a side the change does not have.
    pub old_mode: String,
    pub new_mode: String,
    /// True for the hunk that is the file's change of mode, which a file with
    /// edits has beside its other hunks.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mode_change: bool,
    pub base: String,
    pub head: String,
    #[schemars(range(min = 1, max = 3))]
    pub scrutiny: u8,
    pub accepted_at: String,
    #[serde(flatten)]
    pub unknown: UnknownFields,
}

/// How much of a subject one reviewer has accepted: what `rw brain status
/// --json` prints, and `brain.status`, `brain.accept` and `brain.forget` return.
///
/// Progress counts only source: each changed line is one, and each hunk with
/// no lines is one (D-20).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BrainStatus {
    pub subject: Subject,
    pub reviewer: String,
    /// Every hunk of the subject, in the diff's order.
    pub hunks: Vec<HunkProgress>,
    /// How many lines and line-less hunks are accepted.
    pub accepted: u32,
    /// How many there are.
    pub total: u32,
    /// Accepted lines and hunks in the brain that match nothing in this
    /// revision: they were edited or taken back since.
    pub unmatched: u32,
}

/// How much of one hunk is accepted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HunkProgress {
    pub id: HunkId,
    /// Its changed lines, or 1 for a hunk with no lines.
    pub total: u32,
    pub accepted: u32,
    /// The least scrutiny among what is accepted: 1 skim, 2 read, 3 careful.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scrutiny: Option<u8>,
}

/// Params of `brain.accept` and `brain.forget`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BrainParams {
    /// The subject. When absent, the subject `rw serve` was started with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<SubjectSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The hunks to accept or forget, by ID.
    pub hunks: Vec<HunkId>,
    /// For `brain.accept`: 1 skim, 2 read, 3 careful. Read when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = 3))]
    pub scrutiny: Option<u8>,
}
