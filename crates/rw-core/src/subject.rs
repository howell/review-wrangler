//! Subject resolution: from what the user asked to review to two revisions.
//!
//! See `docs/bible.md`: Glossary (Subject, Base / head) and Specifications → CLI.
//!
//! - No argument: the working tree against HEAD. Untracked files count unless
//!   they are ignored.
//! - `main..feature`: a range. The base is the merge base of its two ends, so a
//!   range shows only what the commits in it changed.
//! - A branch name, or any revision: that revision against its merge base with
//!   the default branch.
//! - A number: a pull request, fetched read-only from `refs/pull/<n>/head`.

use rw_protocol::{Revision, RevisionKind, Subject, SubjectKind, SubjectSpec};

use crate::error::{Error, Result};
use crate::git::Git;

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
    let invalid = |message: String| Err(Error::InvalidSubject(message));
    match (argument, pull_request) {
        (Some(argument), Some(_)) => {
            invalid(format!("give either a subject (`{argument}`) or --pr, not both"))
        }
        (None, Some(number)) => Ok(SubjectSpec::Pr { number }),
        (None, None) => Ok(SubjectSpec::Worktree),
        (Some(argument), None) => {
            if argument.is_empty() {
                return invalid("the subject is empty".into());
            }
            if argument.starts_with("http://") || argument.starts_with("https://") {
                return invalid(format!(
                    "`{argument}` is a URL; pull request URLs arrive with GitHub support. Use --pr <number> for now"
                ));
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
                notes: snapshot.notes,
            })
        }

        SubjectSpec::Branch { name } => {
            let head = existing_commit(git, name)?;
            let target = comparison_target(git, options, false)?;
            let base = merge_base(git, &target, name, &head)?;
            Ok(Subject {
                kind: SubjectKind::Branch,
                base: commit_revision(git, base, None)?,
                head: commit_revision(git, head, Some(name.clone()))?,
                pr: None,
                notes: Vec::new(),
            })
        }

        SubjectSpec::Range { base, head } => {
            if let Some(other) = &options.base {
                return Err(Error::InvalidSubject(format!(
                    "the range {base}..{head} already names its base, so --base {other} does not apply"
                )));
            }
            let start = Target { name: base.clone(), commit: existing_commit(git, base)? };
            let end = existing_commit(git, head)?;
            let merge = merge_base(git, &start, head, &end)?;
            Ok(Subject {
                kind: SubjectKind::Range,
                base: commit_revision(git, merge, None)?,
                head: commit_revision(git, end, Some(head.clone()))?,
                pr: None,
                notes: Vec::new(),
            })
        }

        SubjectSpec::Pr { number } => {
            let head = git.fetch_pull_request(&options.remote, *number)?;
            let name = format!("refs/rw/pr/{number}/head");
            // The forge knows a pull request's real target branch; until RW
            // asks it (M3), the default branch stands in.
            let target = comparison_target(git, options, true)?;
            let base = merge_base(git, &target, &name, &head)?;
            Ok(Subject {
                kind: SubjectKind::Pr,
                base: commit_revision(git, base, None)?,
                head: commit_revision(git, head, Some(name))?,
                pr: Some(*number),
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

/// Finds the default branch.
///
/// The name comes from `options.default_branch`, then from the remote's HEAD,
/// then from whichever of `main` and `master` exists. A local branch of that
/// name is preferred to the remote-tracking one, unless `prefer_remote` is set.
pub fn default_branch(git: &Git, options: &ResolveOptions, prefer_remote: bool) -> Result<Target> {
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
        let local = (format!("refs/heads/{name}"), name.clone());
        let tracking = (format!("refs/remotes/{remote}/{name}"), format!("{remote}/{name}"));
        let order = if prefer_remote { [tracking, local] } else { [local, tracking] };
        for (full, short) in order {
            if git.ref_exists(&full)?
                && let Some(commit) = git.commit(&full)?
            {
                return Ok(Target { name: short, commit });
            }
            tried.push(short);
        }
    }
    Err(Error::NoDefaultBranch { tried: tried.join(", ") })
}

fn comparison_target(git: &Git, options: &ResolveOptions, prefer_remote: bool) -> Result<Target> {
    match &options.base {
        Some(base) => Ok(Target { name: base.clone(), commit: existing_commit(git, base)? }),
        None => default_branch(git, options, prefer_remote),
    }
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
        assert!(message(Some("https://github.com/o/r/pull/3"), None).contains("--pr <number>"));
        assert!(message(Some(""), None).contains("empty"));
        assert!(message(Some("99999999999999999999999"), None).contains("too large"));
    }
}
