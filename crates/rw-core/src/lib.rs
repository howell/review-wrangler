//! Subjects, git access, the diff engine and hunks.
//!
//! See `docs/bible.md`: D-11, D-12, and Specifications → Hunk identity and CLI.

pub mod config;
pub mod diff;
pub mod error;
pub mod git;
pub mod subject;

pub use error::{Error, Result};
pub use git::Git;

use rw_protocol::{Subject, SubjectDiff, SubjectSpec};
use subject::ResolveOptions;

/// Resolves a subject and computes its diff: files, hunks, IDs and lines.
pub fn subject_diff(
    git: &Git,
    spec: &SubjectSpec,
    options: &ResolveOptions,
) -> Result<SubjectDiff> {
    let subject = subject::resolve(git, spec, options)?;
    diff_of(git, subject)
}

/// Computes the diff of a subject that is already resolved.
pub fn diff_of(git: &Git, subject: Subject) -> Result<SubjectDiff> {
    let changes = diff::diff_trees(git, &subject.base.tree, &subject.head.tree)?;
    Ok(diff::to_subject_diff(subject, &changes))
}
