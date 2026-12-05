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

/// A subject, resolved, with the settings it was resolved under.
#[derive(Debug, Clone)]
pub struct Review {
    pub config: config::Config,
    pub options: ResolveOptions,
    pub subject: Subject,
}

/// Resolves a subject under the settings that apply to it (D-10).
///
/// A pull request is someone else's change. It is resolved with the user's own
/// settings only, and the repository's settings then come from its base, never
/// from its head or the working tree. Every caller goes through here, the CLI
/// and the server alike, so the rule cannot hold in one and not the other.
pub fn resolve_under_settings(
    git: &Git,
    spec: &SubjectSpec,
    sources: &config::Sources,
    base: Option<String>,
) -> Result<Review> {
    use config::RepoConfigFrom;
    let variable = |name: &str| sources.variable(name);
    match spec {
        SubjectSpec::Pr { .. } => {
            let own = config::load(&sources.flags, &variable, None, &RepoConfigFrom::WorkTree)?;
            let options = own.config.resolve_options(base);
            let subject = subject::resolve(git, spec, &options)?;
            let from_base = RepoConfigFrom::Revision(subject.base.id.clone());
            let config = config::load(&sources.flags, &variable, Some(git), &from_base)?.config;
            Ok(Review { config, options, subject })
        }
        _ => {
            let config =
                config::load(&sources.flags, &variable, Some(git), &RepoConfigFrom::WorkTree)?
                    .config;
            let options = config.resolve_options(base);
            let subject = subject::resolve(git, spec, &options)?;
            Ok(Review { config, options, subject })
        }
    }
}

/// Computes the diff of a subject that is already resolved.
pub fn diff_of(git: &Git, subject: Subject) -> Result<SubjectDiff> {
    let changes = diff::diff_trees(git, &subject.base.tree, &subject.head.tree)?;
    Ok(diff::to_subject_diff(subject, &changes))
}
