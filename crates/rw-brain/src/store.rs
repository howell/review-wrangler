//! Where brains are kept: `.git/rw/brains/<reviewer>/<subject>.json` (D-09).
//!
//! A brain belongs to one reviewer and one line of work, and stays on this
//! machine (D-21).

use std::path::PathBuf;

use rw_core::kept::{self, Held};
use rw_core::{Error, Git, Result, snapshot};
use rw_protocol::brain::{BrainSubject, ReviewerBrain};
use rw_protocol::map::UnknownFields;
use rw_protocol::{Subject, SubjectKind};

/// The brains of one repository.
#[derive(Debug, Clone)]
pub struct BrainStore {
    root: PathBuf,
    locks: PathBuf,
}

impl BrainStore {
    pub fn open(git: &Git) -> Self {
        let state = git.state_dir();
        Self { root: state.join("brains"), locks: kept::locks_in(&state) }
    }

    fn path(&self, reviewer: &str, subject: &BrainSubject) -> PathBuf {
        self.root.join(file_name(reviewer)).join(format!("{}.json", subject_key(subject)))
    }

    /// The reviewer's brain for a subject. One that was never stored is empty.
    pub fn load(&self, reviewer: &str, subject: &BrainSubject) -> Result<ReviewerBrain> {
        let path = self.path(reviewer, subject);
        let text = match std::fs::read(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(ReviewerBrain {
                    reviewer: reviewer.to_owned(),
                    subject: subject.clone(),
                    accepted: Vec::new(),
                    accepted_hunks: Vec::new(),
                    map: None,
                    unknown: UnknownFields::new(),
                });
            }
            Err(error) => {
                return Err(Error::Io {
                    context: format!("cannot read {}", path.display()),
                    source: error,
                });
            }
        };
        // A brain that cannot be read is never taken for an empty one: that
        // would lose what was accepted the next time it is stored.
        serde_json::from_slice(&text).map_err(|error| Error::Io {
            context: format!("{} is not a brain RW can read", path.display()),
            source: error.into(),
        })
    }

    /// Holds a reviewer's brain while it is read, changed and stored, so that
    /// a second change waits for the first and is made to what it stored.
    pub fn hold(&self, reviewer: &str, subject: &BrainSubject) -> Result<Held> {
        let name = format!("brains/{}/{}", file_name(reviewer), subject_key(subject));
        kept::hold(&self.locks, &name).map_err(|error| Error::Io {
            context: format!("cannot hold {} to change it", self.path(reviewer, subject).display()),
            source: error,
        })
    }

    pub fn save(&self, brain: &ReviewerBrain) -> Result<()> {
        let path = self.path(&brain.reviewer, &brain.subject);
        let failed = |error| Error::Io {
            context: format!("cannot store {}", path.display()),
            source: error,
        };
        let mut text = serde_json::to_vec_pretty(brain).map_err(|error| failed(error.into()))?;
        text.push(b'\n');
        kept::write_whole(&path, &text).map_err(failed)
    }
}

/// A line of work as one file or directory name: `pr-<number>`, or
/// `branch-<name>`. Brains and comments are both kept under it.
pub fn subject_key(subject: &BrainSubject) -> String {
    match (&subject.pr, &subject.branch) {
        (Some(number), _) => format!("pr-{number}"),
        (None, Some(branch)) => format!("branch-{}", file_name(branch)),
        (None, None) => "subject".to_owned(),
    }
}

/// A name as a file name: letters, digits, `.`, `_` and `-` as they are, and
/// every other byte as `%xx`. A branch such as `fix/login` is one file.
pub fn file_name(name: &str) -> String {
    let mut out = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(byte, b'_' | b'-')
            || (byte == b'.' && !out.is_empty())
        {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02x}"));
        }
    }
    if out.is_empty() { "%".to_owned() } else { out }
}

/// The line of work a subject belongs to, which is what a brain is kept for.
///
/// A pull request is itself. A branch, or a range that ends at one, is that
/// branch, whatever revision it is at today. A snapshot belongs to the branch
/// it was taken on, so that work reviewed before it is committed is not
/// reviewed again after. The working tree has no brain.
pub fn subject_of(git: &Git, subject: &Subject) -> Result<BrainSubject> {
    let repo = git
        .work_tree()
        .or_else(|| git.common_dir().parent())
        .and_then(|path| path.file_name())
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let head = subject.head.name.clone().unwrap_or_else(|| subject.head.id.clone());
    let branch = match subject.kind {
        SubjectKind::Worktree => return Err(Error::WorkTreeHasNoMap),
        SubjectKind::Pr => None,
        SubjectKind::Snapshot => Some(snapshot::branch_of(git, &subject.head.id)?.unwrap_or(head)),
        SubjectKind::Branch | SubjectKind::Range => {
            // `HEAD` is whatever branch is checked out.
            if head == "HEAD" { git.symbolic_ref("HEAD")?.or(Some(head)) } else { Some(head) }
        }
    };
    Ok(BrainSubject { repo, pr: subject.pr, branch })
}

/// Who is reviewing: the `reviewer` setting, or the name git knows them by,
/// or `reviewer` when git knows none.
pub fn reviewer_name(git: &Git, configured: Option<&str>) -> Result<String> {
    if let Some(name) = configured.map(str::trim).filter(|name| !name.is_empty()) {
        return Ok(name.to_owned());
    }
    Ok(git.config_value("user.name")?.unwrap_or_else(|| "reviewer".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_becomes_one_safe_file_name() {
        assert_eq!(file_name("feature"), "feature");
        assert_eq!(file_name("fix/login-2.0"), "fix%2flogin-2.0");
        assert_eq!(file_name("Ada Lovelace"), "Ada%20Lovelace");
        assert_eq!(file_name(".."), "%2e.");
        assert_eq!(file_name(""), "%");
        assert_eq!(file_name("snapshot:3"), "snapshot%3a3");
    }
}
