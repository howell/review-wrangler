//! What every command needs first: the repository, the settings and the subject.

use std::path::{Path, PathBuf};

use rw_core::config::{Config, Layer, Sources};
use rw_core::subject::{self, ResolveOptions};
use rw_core::{Git, Review};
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
    /// The command line's settings and the environment's, for resolving again.
    pub sources: Sources,
}

/// Finds the repository, loads the settings and resolves the subject.
///
/// `flags` holds the settings the command line gave, beyond those in `args`.
pub fn resolve(directory: Option<&Path>, args: &SubjectArgs, mut flags: Layer) -> Result<Resolved> {
    let git = Git::discover(start_directory(directory)?)?;
    let spec =
        subject::parse_subject_or_revision(args.subject.as_deref(), args.pr, args.rev.as_deref())?;
    // A bare number means a pull request, unless a branch or tag has that name.
    if let Some(argument) = &args.subject {
        subject::refuse_ambiguous_number(&git, argument)?;
    }
    flags.remote = args.remote.clone();

    let sources = Sources::from_process(flags);
    let Review { config, options, subject } =
        rw_core::resolve_under_settings(&git, &spec, &sources, args.base.clone())?;
    // What RW had to leave out. JSON output carries the same notes.
    for note in &subject.notes {
        eprintln!("rw: note: {note}");
    }
    Ok(Resolved { git, config, spec, options, subject, sources })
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
        SubjectKind::Snapshot => match base.kind {
            RevisionKind::Commit => format!(
                "{head_name} ({}) against the HEAD it was taken from ({})",
                short(&head.id),
                short(&base.id)
            ),
            RevisionKind::Tree => {
                format!("{head_name} ({}), taken before the first commit", short(&head.id))
            }
        },
    }
}
