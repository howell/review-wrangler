//! What every command needs first: the repository, the settings and the subject.

use std::path::{Path, PathBuf};

use rw_core::Git;
use rw_core::config::{self, Config, Layer, RepoConfigFrom};
use rw_core::subject::{self, ResolveOptions};
use rw_protocol::{RevisionKind, Subject, SubjectKind, SubjectSpec};

use crate::cli::SubjectArgs;
use crate::error::Result;

/// Looks up an environment variable.
pub fn env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// The directory rw runs in: `-C <dir>`, or the current directory.
pub fn start_directory(directory: Option<&Path>) -> Result<PathBuf> {
    match directory {
        Some(directory) => Ok(directory.to_path_buf()),
        None => Ok(std::env::current_dir()?),
    }
}

/// A subject, resolved, with the repository and settings it was resolved under.
#[derive(Debug)]
pub struct Resolved {
    pub git: Git,
    pub config: Config,
    pub spec: SubjectSpec,
    pub options: ResolveOptions,
    pub subject: Subject,
}

/// Finds the repository, loads the settings and resolves the subject.
///
/// `flags` holds the settings the command line gave, beyond those in `args`.
pub fn resolve(directory: Option<&Path>, args: &SubjectArgs, mut flags: Layer) -> Result<Resolved> {
    let git = Git::discover(start_directory(directory)?)?;
    let spec = subject::parse_subject(args.subject.as_deref(), args.pr)?;
    flags.remote = args.remote.clone();

    let (config, options, subject) = match spec {
        // A pull request is someone else's change. It is resolved with the
        // user's own settings only. The repository's settings then come from
        // its base, never from its head or the working tree (D-10).
        SubjectSpec::Pr { .. } => {
            let own = config::load(&flags, &env, None, &RepoConfigFrom::WorkTree)?.config;
            let options = own.resolve_options(args.base.clone());
            let subject = subject::resolve(&git, &spec, &options)?;
            let from_base = RepoConfigFrom::Revision(subject.base.id.clone());
            let config = config::load(&flags, &env, Some(&git), &from_base)?.config;
            (config, options, subject)
        }
        _ => {
            let config = config::load(&flags, &env, Some(&git), &RepoConfigFrom::WorkTree)?.config;
            let options = config.resolve_options(args.base.clone());
            let subject = subject::resolve(&git, &spec, &options)?;
            (config, options, subject)
        }
    };
    Ok(Resolved { git, config, spec, options, subject })
}

/// A subject in words, such as "feature (7e0a93f) against its merge base 3bea1cb".
pub fn describe(subject: &Subject) -> String {
    let short = |id: &str| id.chars().take(7).collect::<String>();
    let base = &subject.base;
    let head = &subject.head;
    let head_name = head.name.clone().unwrap_or_else(|| short(&head.id));
    match subject.kind {
        SubjectKind::Worktree => match base.kind {
            RevisionKind::Commit => format!(
                "the working tree against HEAD ({}, {})",
                base.name.as_deref().unwrap_or("detached"),
                short(&base.id)
            ),
            RevisionKind::Tree => "the working tree of a repository with no commits yet".to_owned(),
        },
        SubjectKind::Branch | SubjectKind::Range => {
            format!("{head_name} ({}) against its merge base {}", short(&head.id), short(&base.id))
        }
        SubjectKind::Pr => format!(
            "pull request {} ({}) against its merge base {}",
            subject.pr.map_or_else(|| "?".to_owned(), |number| number.to_string()),
            short(&head.id),
            short(&base.id)
        ),
    }
}
