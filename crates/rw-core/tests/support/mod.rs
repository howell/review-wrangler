//! Builds the scripted repositories under `fixtures/` for tests.
//!
//! Shared by the test crates of rw-core and rw-cli, which include this file.

#![allow(dead_code)] // each test crate uses a different part

pub mod oracle;

use std::path::{Path, PathBuf};
use std::process::Command;

/// The `fixtures/` directory at the top of the repository.
pub fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

/// A fixture built into a temporary directory, removed when dropped.
pub struct Built {
    /// What the fixture's `build.sh` created.
    pub root: PathBuf,
    _scratch: tempfile::TempDir,
}

/// Runs `fixtures/<name>/build.sh` into a fresh temporary directory.
pub fn build(name: &str) -> Built {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    // Resolve symlinks (macOS's /var is one), so paths compare equal to git's.
    let root = scratch.path().canonicalize().expect("the temporary directory exists").join(name);
    let script = fixtures_dir().join(name).join("build.sh");
    let mut bash = Command::new("bash");
    bash.arg(&script).arg(&root);
    let output = without_git_environment(&mut bash)
        .output()
        .unwrap_or_else(|error| panic!("cannot run bash {}: {error}", script.display()));
    assert!(
        output.status.success(),
        "{} failed:\n{}",
        script.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    Built { root, _scratch: scratch }
}

/// Builds the repository the map conformance suite describes
/// (`spec/conformance/repository.sh`). The change under review is
/// `spec-base..spec-head`.
pub fn build_conformance() -> Built {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let root = scratch.path().canonicalize().expect("it exists").join("conformance");
    let script = spec_dir().join("conformance/repository.sh");
    let mut bash = Command::new("bash");
    bash.arg(&script).arg(&root);
    let output = without_git_environment(&mut bash)
        .output()
        .unwrap_or_else(|error| panic!("cannot run bash {}: {error}", script.display()));
    assert!(
        output.status.success(),
        "{} failed:\n{}",
        script.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    Built { root, _scratch: scratch }
}

/// The `spec/` directory at the top of the repository.
pub fn spec_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec")
}

/// Removes every `GIT_…` variable the tests were started with from a command.
///
/// Tests are sometimes run from a git hook, which sets `GIT_DIR` and
/// `GIT_INDEX_FILE`. A helper that inherited them would build its repository
/// inside the caller's.
pub fn without_git_environment(command: &mut Command) -> &mut Command {
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    command
}

/// Runs git in a directory and returns its standard output, trimmed.
/// Panics if git fails.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let mut git = Command::new("git");
    git.arg("-C").arg(dir).args(args);
    let output = without_git_environment(&mut git)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        // A committer for the few tests that commit.
        .env("GIT_AUTHOR_NAME", "RW Test")
        .env("GIT_AUTHOR_EMAIL", "test@review-wrangler.invalid")
        .env("GIT_COMMITTER_NAME", "RW Test")
        .env("GIT_COMMITTER_EMAIL", "test@review-wrangler.invalid")
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {} failed in {}:\n{}",
        args.join(" "),
        dir.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// Runs git in a directory and returns its standard output, trimmed, or what
/// git said went wrong.
pub fn try_git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut git = Command::new("git");
    git.arg("-C").arg(dir).args(args);
    let output = without_git_environment(&mut git)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// One case of the corpus in `fixtures/corpus.json`: a subject in a fixture's
/// repository. Every surface's tests run over the same list, so adding a case
/// there adds it everywhere (Testing RW itself → Harnesses).
#[derive(Debug, Clone, serde::Deserialize)]
pub struct CorpusCase {
    /// A unique name for messages.
    pub name: String,
    /// The directory under `fixtures/` whose `build.sh` builds the repository.
    pub fixture: String,
    /// The repository inside what was built: a subdirectory, or "" for the top.
    pub repository: String,
    /// The subject as `rw` takes it on the command line; empty for the working tree.
    pub subject: Vec<String>,
    /// The golden file's name under `fixtures/<fixture>/golden/`, without `.json`.
    pub golden: String,
}

impl CorpusCase {
    /// The subject as a spec.
    pub fn spec(&self) -> rw_protocol::SubjectSpec {
        let subject = match self.subject.as_slice() {
            [] => None,
            [one] => Some(one.as_str()),
            more => panic!("corpus case {}: one subject argument at most, got {more:?}", self.name),
        };
        rw_core::subject::parse_subject(subject, None)
            .unwrap_or_else(|error| panic!("corpus case {}: {error}", self.name))
    }

    /// The path of this case's golden file.
    pub fn golden_path(&self) -> PathBuf {
        fixtures_dir().join(&self.fixture).join("golden").join(format!("{}.json", self.golden))
    }
}

/// The cases in `fixtures/corpus.json`.
pub fn corpus() -> Vec<CorpusCase> {
    let path = fixtures_dir().join("corpus.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    let cases: Vec<CorpusCase> = serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("{} is not a list of cases: {error}", path.display()));
    let mut names: Vec<&str> = cases.iter().map(|case| case.name.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), cases.len(), "corpus case names must be unique");
    cases
}
