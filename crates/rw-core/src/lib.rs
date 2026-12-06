//! Subjects, git access, the diff engine and hunks.
//!
//! See `docs/bible.md`: D-11, D-12, and Specifications → Hunk identity and CLI.

pub mod config;
pub mod diff;
pub mod error;
pub mod git;
pub mod kept;
pub mod log;
pub mod snapshot;
pub mod subject;
pub mod time;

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

/// A subject, resolved, with the settings it was resolved under.
#[derive(Debug, Clone)]
pub struct Review {
    pub config: config::Config,
    pub options: ResolveOptions,
    pub subject: Subject,
}

/// Resolves a subject under the settings that apply to it (D-10).
///
/// What is compared, and where a pull request is fetched from, is decided by
/// the user's own settings alone: flags, the environment and their own file.
/// The repository's file has no say in it, so a branch cannot choose its own
/// base. That file is read afterwards, for the settings a project may make:
/// from the working tree for the user's own work, and from the subject's base
/// for a pull request, which is someone else's change. Any key in it that a
/// repository may not set becomes a note on the subject.
///
/// Every caller goes through here, the CLI and the server alike, so the rule
/// cannot hold in one and not the other.
pub fn resolve_under_settings(
    git: &Git,
    spec: &SubjectSpec,
    sources: &config::Sources,
    base: Option<String>,
) -> Result<Review> {
    use config::RepoConfigFrom;
    let variable = |name: &str| sources.variable(name);

    let own = config::load(&sources.flags, &variable, None, &RepoConfigFrom::WorkTree)?;
    let options = own.config.resolve_options(base);
    let mut subject = subject::resolve(git, spec, &options)?;

    let repository_file = match spec {
        SubjectSpec::Pr { .. } => RepoConfigFrom::Revision(subject.base.id.clone()),
        _ => RepoConfigFrom::WorkTree,
    };
    let loaded = config::load(&sources.flags, &variable, Some(git), &repository_file)?;
    subject.notes.extend(loaded.repo_file.as_ref().and_then(config::FileReport::refused_note));
    Ok(Review { config: loaded.config, options, subject })
}

/// Computes the diff of a subject that is already resolved.
pub fn diff_of(git: &Git, subject: Subject) -> Result<SubjectDiff> {
    let changes = diff::diff_trees(git, &subject.base.tree, &subject.head.tree)?;
    Ok(diff::to_subject_diff(subject, &changes))
}
