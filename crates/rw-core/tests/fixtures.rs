//! The fixture scripts themselves: they must build the same repository
//! whatever git environment they are started in.

mod support;

use std::process::Command;

/// A git hook sets `GIT_DIR` and `GIT_INDEX_FILE`. A fixture built from inside
/// one must not write there, and must come out the same.
#[test]
fn a_fixture_ignores_the_callers_git_environment() {
    let plain = support::build("renames");
    let expected = support::git(&plain.root, &["rev-parse", "fixture-head"]);

    let scratch = tempfile::tempdir().expect("a temporary directory");
    let canary = scratch.path().join("someone-elses-index");
    std::fs::write(&canary, b"not an index").expect("writable");
    let decoy = scratch.path().join("someone-elses.git");
    std::fs::create_dir(&decoy).expect("creatable");

    let root = scratch.path().join("built");
    let output = Command::new("bash")
        .arg(support::fixtures_dir().join("renames/build.sh"))
        .arg(&root)
        .env("GIT_INDEX_FILE", &canary)
        .env("GIT_DIR", &decoy)
        .env("GIT_WORK_TREE", scratch.path())
        .env("GIT_OBJECT_DIRECTORY", decoy.join("objects"))
        .env("GIT_COMMON_DIR", &decoy)
        .env("GIT_NAMESPACE", "elsewhere")
        .output()
        .expect("bash runs");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));

    assert_eq!(std::fs::read(&canary).expect("readable"), b"not an index");
    assert_eq!(
        std::fs::read_dir(&decoy).expect("readable").count(),
        0,
        "nothing written to GIT_DIR"
    );
    assert_eq!(support::git(&root, &["rev-parse", "fixture-head"]), expected);
}
