//! Subject resolution: from what the user asked to review to two revisions.
//!
//! See `docs/bible.md`: Glossary (Subject, Base / head) and Specifications → CLI.
//!
//! - No argument: the working tree against HEAD. Untracked files count unless
//!   they are ignored.
//! - `main..feature`: a range. The base is the merge base of its two ends, so a
//!   range shows only what the commits in it changed.
//! - A branch name, or any revision: that revision against its merge base with
//!   the default branch, local or remote-tracking, whichever gives the merge
//!   base nearer to it.
//! - A number: a pull request, fetched read-only from `refs/pull/<n>/head`
//!   together with the branch it targets. A number that is also the name of
//!   a branch or tag is refused: `--pr` and `--rev` say which is meant.
//! - `snapshot:<n>`: the working tree as `rw snapshot` recorded it, against
//!   the HEAD it was taken from.

use rw_protocol::{Revision, RevisionKind, Subject, SubjectKind, SubjectSpec};

use crate::error::{Error, Result};
use crate::git::Git;
use crate::snapshot;

/// Settings that steer resolution. They come from flags and config (D-10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveOptions {
    /// The name of the default branch. When absent RW works it out.
    pub default_branch: Option<String>,
    /// The remote pull requests are fetched from.
    pub remote: String,
    /// A branch or revision to compare against instead of the default branch.
    /// The base is the merge base with it.
    pub base: Option<String>,
}

impl Default for ResolveOptions {
    fn default() -> Self {
        Self { default_branch: None, remote: "origin".into(), base: None }
    }
}

/// Reads a subject from the command line: an optional positional argument and
/// an optional `--pr` number.
pub fn parse_subject(argument: Option<&str>, pull_request: Option<u64>) -> Result<SubjectSpec> {
    parse_subject_or_revision(argument, pull_request, None)
}

/// Reads a subject from the command line: an optional positional argument, an
/// optional `--pr` number and an optional `--rev` name. At most one is given.
///
/// `--rev` names a branch or revision outright. It is how to review one whose
/// name is all digits, which as a positional argument would be a pull request.
pub fn parse_subject_or_revision(
    argument: Option<&str>,
    pull_request: Option<u64>,
    revision: Option<&str>,
) -> Result<SubjectSpec> {
    let invalid = |message: String| Err(Error::InvalidSubject(message));
    match (argument, pull_request, revision) {
        (Some(argument), Some(_), _) => {
            invalid(format!("give either a subject (`{argument}`) or --pr, not both"))
        }
        (Some(argument), _, Some(_)) => {
            invalid(format!("give either a subject (`{argument}`) or --rev, not both"))
        }
        (None, Some(_), Some(_)) => invalid("give either --pr or --rev, not both".into()),
        (None, None, Some("")) => invalid("--rev needs the name of a branch or revision".into()),
        (None, None, Some(revision)) => Ok(SubjectSpec::Branch { name: revision.to_owned() }),
        (None, Some(number), None) => Ok(SubjectSpec::Pr { number }),
        (None, None, None) => Ok(SubjectSpec::Worktree),
        (Some(argument), None, None) => {
            if argument.is_empty() {
                return invalid("the subject is empty".into());
            }
            if argument.starts_with("http://") || argument.starts_with("https://") {
                return invalid(format!(
                    "`{argument}` is a URL; pull request URLs arrive with GitHub support. Use --pr <number> for now"
                ));
            }
            // A branch name cannot hold a colon, so this is never one.
            if let Some(number) = argument.strip_prefix("snapshot:") {
                return match number.parse() {
                    Ok(number) => Ok(SubjectSpec::Snapshot { number }),
                    Err(_) => invalid(format!(
                        "`{argument}` is not a snapshot. `rw snapshot` prints a snapshot's name, such as snapshot:3"
                    )),
                };
            }
            if argument.bytes().all(|byte| byte.is_ascii_digit()) {
                return match argument.parse() {
                    Ok(number) => Ok(SubjectSpec::Pr { number }),
                    Err(_) => {
                        invalid(format!("`{argument}` is too large to be a pull request number"))
                    }
                };
            }
            // `a...b` and `a..b` both mean b against its merge base with a.
            let range = argument.split_once("...").or_else(|| argument.split_once(".."));
            if let Some((base, head)) = range {
                let or_head = |side: &str| if side.is_empty() { "HEAD" } else { side }.to_owned();
                return Ok(SubjectSpec::Range { base: or_head(base), head: or_head(head) });
            }
            Ok(SubjectSpec::Branch { name: argument.to_owned() })
        }
    }
}

/// Refuses a bare number that is also the exact name of a branch or tag.
///
/// On the command line a number means a pull request. A branch named `2024`
/// would then be out of reach, and the user would be shown pull request 2024
/// with nothing to say it was not what they asked for. So RW stops and names
/// both spellings. A commit ID that happens to be all digits is not looked
/// for: nearly any number is the start of some object's ID in a large
/// repository. `--rev` names such a commit.
pub fn refuse_ambiguous_number(git: &Git, argument: &str) -> Result<()> {
    if argument.is_empty() || !argument.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(());
    }
    for (prefix, kind) in [("refs/heads/", "branch"), ("refs/tags/", "tag")] {
        if git.ref_exists(&format!("{prefix}{argument}"))? {
            return Err(Error::AmbiguousNumber { number: argument.to_owned(), kind });
        }
    }
    Ok(())
}

/// Resolves a subject to its base and head.
pub fn resolve(git: &Git, spec: &SubjectSpec, options: &ResolveOptions) -> Result<Subject> {
    match spec {
        SubjectSpec::Worktree => {
            if let Some(base) = &options.base {
                return Err(Error::InvalidSubject(format!(
                    "the working tree is always compared against HEAD, so --base {base} does not apply. To review a branch against {base}, name the branch"
                )));
            }
            let snapshot = git.snapshot_work_tree()?;
            let base = match git.commit("HEAD")? {
                Some(commit) => {
                    let name = git.symbolic_ref("HEAD")?.unwrap_or_else(|| "HEAD".into());
                    commit_revision(git, commit, Some(name))?
                }
                // A repository with no commits: everything in the working tree is new.
                None => tree_revision(git.empty_tree()?),
            };
            Ok(Subject {
                kind: SubjectKind::Worktree,
                base,
                head: tree_revision(snapshot.tree),
                pr: None,
                snapshot: None,
                notes: snapshot.notes,
            })
        }

        SubjectSpec::Snapshot { number } => {
            if let Some(base) = &options.base {
                return Err(Error::InvalidSubject(format!(
                    "a snapshot is always compared against the HEAD it was taken from, so --base {base} does not apply"
                )));
            }
            let commit = git
                .commit(&snapshot::ref_of(*number))?
                .ok_or(Error::NoSuchSnapshot { number: *number })?;
            let base = match git.parents_of(&commit)?.into_iter().next() {
                Some(parent) => commit_revision(git, parent, None)?,
                // Taken in a repository with no commits: everything is new.
                None => tree_revision(git.empty_tree()?),
            };
            let head = commit_revision(git, commit, Some(snapshot::name(*number)))?;

            let mut notes = snapshot::notes_of(git, &head.id)?;
            // A snapshot does not follow later edits. Say when there are some,
            // so that nobody takes it for the working tree as it is now. If
            // the working tree cannot be read just now, the snapshot is still
            // what it was, and there is nothing to add.
            if git.work_tree().is_some()
                && let Ok(now) = git.snapshot_work_tree()
                && now.tree != head.tree
            {
                notes.push(format!(
                    "The working tree has changed since snapshot {number} was taken. This is the snapshot, not the working tree as it is now. `rw snapshot` records it again."
                ));
            }
            Ok(Subject {
                kind: SubjectKind::Snapshot,
                base,
                head,
                pr: None,
                snapshot: Some(*number),
                notes,
            })
        }

        SubjectSpec::Branch { name } => {
            let head = existing_commit(git, name)?;
            let (target, note) = match &options.base {
                Some(base) => (named_target(git, base)?, None),
                None => nearest_default_branch(git, options, name, &head)?,
            };
            let base = merge_base(git, &target, name, &head)?;
            Ok(Subject {
                kind: SubjectKind::Branch,
                base: commit_revision(git, base, None)?,
                head: commit_revision(git, head, Some(name.clone()))?,
                pr: None,
                snapshot: None,
                notes: note.into_iter().collect(),
            })
        }

        SubjectSpec::Range { base, head } => {
            if let Some(other) = &options.base {
                return Err(Error::InvalidSubject(format!(
                    "the range {base}..{head} already names its base, so --base {other} does not apply"
                )));
            }
            let start = named_target(git, base)?;
            let end = existing_commit(git, head)?;
            let merge = merge_base(git, &start, head, &end)?;
            Ok(Subject {
                kind: SubjectKind::Range,
                base: commit_revision(git, merge, None)?,
                head: commit_revision(git, end, Some(head.clone()))?,
                pr: None,
                snapshot: None,
                notes: Vec::new(),
            })
        }

        SubjectSpec::Pr { number } => {
            let remote = &options.remote;
            let name = format!("refs/rw/pr/{number}/head");
            let (head, target) = match &options.base {
                // The user named what to compare against, so nothing else is fetched.
                Some(base) => {
                    let fetched = git.fetch_pull_request(remote, *number, None)?;
                    (fetched.head, named_target(git, base)?)
                }
                // The forge knows a pull request's real target branch; until
                // RW asks it (M3), the remote's default branch stands in. It
                // is fetched with the head, so that it is never older than
                // the point the pull request branched from.
                None => {
                    let (source, called) = match &options.default_branch {
                        Some(branch) => {
                            (format!("refs/heads/{branch}"), format!("{remote}/{branch}"))
                        }
                        None => ("HEAD".to_owned(), format!("the default branch of `{remote}`")),
                    };
                    let fetched = git.fetch_pull_request(remote, *number, Some(&source))?;
                    let commit = fetched.target.ok_or_else(|| Error::NoPullRequestTarget {
                        remote: remote.clone(),
                        target: source,
                        number: *number,
                    })?;
                    (fetched.head, Target { name: called, commit })
                }
            };
            let base = merge_base(git, &target, &name, &head)?;
            Ok(Subject {
                kind: SubjectKind::Pr,
                base: commit_revision(git, base, None)?,
                head: commit_revision(git, head, Some(name))?,
                pr: Some(*number),
                snapshot: None,
                notes: Vec::new(),
            })
        }
    }
}

/// A branch or revision a subject is compared against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// What the user or RW called it, such as `main` or `origin/main`.
    pub name: String,
    pub commit: String,
}

/// The default branch as this repository holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultBranch {
    /// The local branch of that name, when there is one.
    pub local: Option<Target>,
    /// The branch as the remote had it at the last fetch, when that is known.
    pub tracking: Option<Target>,
}

impl DefaultBranch {
    /// The local branch if there is one, otherwise the remote-tracking one.
    pub fn preferred(&self) -> &Target {
        self.local.as_ref().or(self.tracking.as_ref()).expect("a default branch has one of the two")
    }
}

/// Finds the default branch.
///
/// The name comes from `options.default_branch`, then from the remote's HEAD,
/// then from whichever of `main` and `master` exists, locally or as a
/// remote-tracking branch.
pub fn default_branch(git: &Git, options: &ResolveOptions) -> Result<DefaultBranch> {
    let remote = &options.remote;
    let mut names: Vec<String> = Vec::new();
    if let Some(name) = &options.default_branch {
        names.push(name.clone());
    } else {
        let remote_head = git.symbolic_ref(&format!("refs/remotes/{remote}/HEAD"))?;
        if let Some(name) =
            remote_head.as_deref().and_then(|short| short.strip_prefix(&format!("{remote}/")))
        {
            names.push(name.to_owned());
        }
        for fallback in ["main", "master"] {
            if !names.iter().any(|name| name == fallback) {
                names.push(fallback.to_owned());
            }
        }
    }

    let mut tried = Vec::new();
    for name in &names {
        let mut find = |full: String, short: String| -> Result<Option<Target>> {
            if git.ref_exists(&full)?
                && let Some(commit) = git.commit(&full)?
            {
                return Ok(Some(Target { name: short, commit }));
            }
            tried.push(short);
            Ok(None)
        };
        let local = find(format!("refs/heads/{name}"), name.clone())?;
        let tracking = find(format!("refs/remotes/{remote}/{name}"), format!("{remote}/{name}"))?;
        if local.is_some() || tracking.is_some() {
            return Ok(DefaultBranch { local, tracking });
        }
    }
    Err(Error::NoDefaultBranch { tried: tried.join(", ") })
}

/// Picks what a branch is compared against: the local default branch or its
/// remote-tracking branch, whichever gives the merge base nearer to the branch.
///
/// A branch cut from `origin/main` while the local `main` lags behind would
/// otherwise show everything merged in between as its own work, and the same
/// the other way round. One merge base is nearer than the other when it
/// builds on it. When neither builds on the other, the two have diverged and
/// the branch holds both; RW then keeps to the local branch and returns a
/// note saying so.
fn nearest_default_branch(
    git: &Git,
    options: &ResolveOptions,
    head_name: &str,
    head: &str,
) -> Result<(Target, Option<String>)> {
    let default = default_branch(git, options)?;
    let (local, tracking) = match (default.local, default.tracking) {
        (Some(local), Some(tracking)) => (local, tracking),
        (Some(only), None) | (None, Some(only)) => return Ok((only, None)),
        (None, None) => unreachable!("default_branch returns at least one"),
    };
    let from_local = git.merge_base(&local.commit, head)?;
    let from_tracking = git.merge_base(&tracking.commit, head)?;
    Ok(match (from_local, from_tracking) {
        (Some(near_local), Some(near_tracking)) if near_local != near_tracking => {
            if git.is_ancestor(&near_local, &near_tracking)? {
                (tracking, None)
            } else if git.is_ancestor(&near_tracking, &near_local)? {
                (local, None)
            } else {
                let note = format!(
                    "`{}` and `{}` have diverged, and `{head_name}` builds on both. RW compared it against `{}`. To compare against the other, pass --base {}.",
                    local.name, tracking.name, local.name, tracking.name
                );
                (local, Some(note))
            }
        }
        (None, Some(_)) => (tracking, None),
        _ => (local, None),
    })
}

fn named_target(git: &Git, name: &str) -> Result<Target> {
    Ok(Target { name: name.to_owned(), commit: existing_commit(git, name)? })
}

fn existing_commit(git: &Git, revision: &str) -> Result<String> {
    git.commit(revision)?.ok_or_else(|| Error::UnknownRevision(revision.to_owned()))
}

fn merge_base(git: &Git, target: &Target, head_name: &str, head: &str) -> Result<String> {
    git.merge_base(&target.commit, head)?
        .ok_or_else(|| Error::NoMergeBase { a: target.name.clone(), b: head_name.to_owned() })
}

fn commit_revision(git: &Git, commit: String, name: Option<String>) -> Result<Revision> {
    let tree = git.tree_of(&commit)?;
    Ok(Revision { id: commit, kind: RevisionKind::Commit, tree, name })
}

fn tree_revision(tree: String) -> Revision {
    Revision { id: tree.clone(), kind: RevisionKind::Tree, tree, name: None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(argument: &str) -> SubjectSpec {
        parse_subject(Some(argument), None).expect("a valid subject")
    }

    #[test]
    fn no_argument_is_the_working_tree() {
        assert_eq!(parse_subject(None, None).expect("valid"), SubjectSpec::Worktree);
    }

    #[test]
    fn a_number_is_a_pull_request() {
        assert_eq!(parsed("42"), SubjectSpec::Pr { number: 42 });
        assert_eq!(parse_subject(None, Some(7)).expect("valid"), SubjectSpec::Pr { number: 7 });
    }

    #[test]
    fn a_revision_named_outright_is_never_a_pull_request() {
        let named = |name: &str| parse_subject_or_revision(None, None, Some(name)).expect("valid");
        assert_eq!(named("2024"), SubjectSpec::Branch { name: "2024".into() });
        assert_eq!(named("7044104"), SubjectSpec::Branch { name: "7044104".into() });
        assert_eq!(named("feature"), SubjectSpec::Branch { name: "feature".into() });
        // It names one revision: dots are part of the name, not a range.
        assert_eq!(named("v1.0..v1.1"), SubjectSpec::Branch { name: "v1.0..v1.1".into() });
    }

    #[test]
    fn a_snapshot_is_named_as_rw_snapshot_prints_it() {
        assert_eq!(parsed("snapshot:3"), SubjectSpec::Snapshot { number: 3 });
        let message = |argument: &str| {
            parse_subject(Some(argument), None).expect_err("not a snapshot").to_string()
        };
        assert!(message("snapshot:").contains("snapshot:3"));
        assert!(message("snapshot:three").contains("is not a snapshot"));
        assert!(message("snapshot:1..2").contains("is not a snapshot"));
        // Named outright with --rev, it is a revision like any other name.
        let named = parse_subject_or_revision(None, None, Some("snapshot")).expect("valid");
        assert_eq!(named, SubjectSpec::Branch { name: "snapshot".into() });
    }

    #[test]
    fn two_or_three_dots_make_a_range() {
        let range =
            |base: &str, head: &str| SubjectSpec::Range { base: base.into(), head: head.into() };
        assert_eq!(parsed("main..feature"), range("main", "feature"));
        assert_eq!(parsed("main...feature"), range("main", "feature"));
        assert_eq!(parsed("HEAD~3.."), range("HEAD~3", "HEAD"));
        assert_eq!(parsed("..feature"), range("HEAD", "feature"));
        assert_eq!(parsed("v1.0..v1.1"), range("v1.0", "v1.1"));
    }

    #[test]
    fn anything_else_is_a_branch_or_revision() {
        let branch = |name: &str| SubjectSpec::Branch { name: name.into() };
        assert_eq!(parsed("feature"), branch("feature"));
        assert_eq!(parsed("fix/issue-12"), branch("fix/issue-12"));
        assert_eq!(parsed("v1.0"), branch("v1.0"));
        assert_eq!(parsed("abc1234"), branch("abc1234"));
    }

    #[test]
    fn mistakes_are_explained() {
        let message = |argument: Option<&str>, pr| {
            parse_subject(argument, pr).expect_err("an invalid subject").to_string()
        };
        assert!(message(Some("feature"), Some(3)).contains("not both"));
        let both = |argument, pr, rev| {
            parse_subject_or_revision(argument, pr, rev).expect_err("invalid").to_string()
        };
        assert!(both(Some("feature"), None, Some("2024")).contains("--rev, not both"));
        assert!(both(None, Some(3), Some("2024")).contains("--pr or --rev"));
        assert!(both(None, None, Some("")).contains("needs the name"));
        assert!(message(Some("https://github.com/o/r/pull/3"), None).contains("--pr <number>"));
        assert!(message(Some(""), None).contains("empty"));
        assert!(message(Some("99999999999999999999999"), None).contains("too large"));
    }
}
