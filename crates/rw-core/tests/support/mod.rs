//! Builds the scripted repositories under `fixtures/` for tests.
//!
//! Shared by the test crates of rw-core and rw-cli, which include this file.

#![allow(dead_code)] // each test crate uses a different part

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
    let output = Command::new("bash")
        .arg(&script)
        .arg(&root)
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

/// Runs git in a directory and returns its standard output, trimmed.
/// Panics if git fails.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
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
