//! Snapshots: the working tree recorded as a commit, so that work can be
//! reviewed with a map before it is committed.
//!
//! A map, an acceptance and a comment each need a head that stays put, and
//! the working tree does not. `rw snapshot` records it under
//! `refs/rw/snapshots/<n>`, where git keeps it, without touching the index,
//! HEAD or any branch. The snapshot's parent is the HEAD it was taken from,
//! which is what it is compared against.
//!
//! See `docs/bible.md`: M1 scope, and Specifications → CLI and Storage.

use crate::error::{Error, Result};
use crate::git::Git;

/// Where snapshots are kept.
pub const SNAPSHOT_REFS: &str = "refs/rw/snapshots/";

/// What starts a line of a snapshot's commit message that holds one of its notes.
const NOTE: &str = "Note: ";

/// What starts the line that names the branch a snapshot was taken on.
const BRANCH: &str = "Branch: ";

/// A snapshot as a subject is named: `snapshot:3`. A branch name cannot hold
/// a colon, so this is never one.
pub fn name(number: u64) -> String {
    format!("snapshot:{number}")
}

/// The ref a snapshot is kept under.
pub fn ref_of(number: u64) -> String {
    format!("{SNAPSHOT_REFS}{number}")
}

/// A snapshot that was just taken, or found to be already taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    pub number: u64,
    pub commit: String,
    pub tree: String,
    /// The HEAD it was taken from. `None` in a repository with no commits.
    pub parent: Option<String>,
    /// What could not be recorded, in words.
    pub notes: Vec<String>,
    /// True when the newest snapshot already held exactly this working tree
    /// on this HEAD, so no new one was made.
    pub reused: bool,
}

/// Records the working tree as a snapshot.
///
/// It holds what `git add --all` would stage: tracked files as they are on
/// disk, plus untracked files that are not ignored. Taking one twice with
/// nothing changed in between gives the same snapshot.
pub fn take(git: &Git) -> Result<Taken> {
    let recorded = git.snapshot_work_tree()?;
    let parent = git.commit("HEAD")?;

    let existing = numbered(git)?;
    if let Some((number, commit)) = existing.last()
        && git.tree_of(commit)? == recorded.tree
        && git.parents_of(commit)?.first() == parent.as_ref()
    {
        return Ok(Taken {
            number: *number,
            commit: commit.clone(),
            tree: recorded.tree,
            parent,
            notes: recorded.notes,
            reused: true,
        });
    }

    let mut message = "The working tree, recorded by `rw snapshot`\n".to_owned();
    // The branch it was taken on, so that what is accepted on a snapshot is
    // still accepted when the same work is reviewed as that branch.
    if let Some(branch) = git.symbolic_ref("HEAD")? {
        message.push_str(&format!("\n{BRANCH}{branch}"));
    }
    for note in &recorded.notes {
        // One note to a line, so that it can be read back.
        message.push_str(&format!("\n{NOTE}{}", note.replace('\n', " ")));
    }
    let commit = git.commit_tree(&recorded.tree, parent.as_deref(), &message)?;
    // Another `rw snapshot` may be taking the same number. Whoever makes the
    // ref first has it; the other moves on to the next.
    let mut number = existing.last().map_or(1, |(number, _)| number + 1);
    for _ in 0..100 {
        if git.create_ref(&ref_of(number), &commit)? {
            return Ok(Taken {
                number,
                commit,
                tree: recorded.tree,
                parent,
                notes: recorded.notes,
                reused: false,
            });
        }
        number += 1;
    }
    Err(Error::Git {
        command: format!("update-ref {}", ref_of(number)),
        stderr: "could not find a free snapshot number".to_owned(),
    })
}

/// The snapshots there are, by number, lowest first, each with its commit.
pub fn numbered(git: &Git) -> Result<Vec<(u64, String)>> {
    let mut found: Vec<(u64, String)> = git
        .refs_under(SNAPSHOT_REFS)?
        .into_iter()
        .filter_map(|(name, commit)| {
            let number = name.strip_prefix(SNAPSHOT_REFS)?.parse().ok()?;
            Some((number, commit))
        })
        .collect();
    found.sort();
    Ok(found)
}

/// The branch a snapshot was taken on, read back from its commit. `None`
/// when HEAD was detached.
pub fn branch_of(git: &Git, commit: &str) -> Result<Option<String>> {
    Ok(git
        .message_of(commit)?
        .lines()
        .find_map(|line| line.strip_prefix(BRANCH))
        .map(str::to_owned))
}

/// The notes a snapshot was taken with, read back from its commit.
pub fn notes_of(git: &Git, commit: &str) -> Result<Vec<String>> {
    Ok(git
        .message_of(commit)?
        .lines()
        .filter_map(|line| line.strip_prefix(NOTE))
        .map(str::to_owned)
        .collect())
}
