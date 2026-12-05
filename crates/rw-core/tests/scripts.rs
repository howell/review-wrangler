//! `scripts/dco-check.sh`, which CI runs on every pull request (D-03).

mod support;

use std::path::Path;
use std::process::{Command, Output};

use support::git;

fn dco_check(repo: &Path, range: &str) -> Output {
    let script = support::fixtures_dir().join("../scripts/dco-check.sh");
    let mut command = Command::new("bash");
    command.arg(script).arg(range).current_dir(repo);
    support::without_git_environment(&mut command)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("bash runs")
}

fn commit(repo: &Path, file: &str, message: &str, signed: bool) {
    std::fs::write(repo.join(file), message).expect("writable");
    git(repo, &["add", "--all"]);
    let mut arguments = vec!["commit", "--quiet", "-m", message];
    if signed {
        arguments.push("--signoff");
    }
    git(repo, &arguments);
}

#[test]
fn the_sign_off_check_covers_merges_that_carry_changes_of_their_own() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let repo = scratch.path();
    git(repo, &["init", "--quiet", "--initial-branch=main"]);
    commit(repo, "base.txt", "base", true);
    git(repo, &["tag", "start"]);

    // Signed commits pass.
    commit(repo, "a.txt", "signed", true);
    let output = dco_check(repo, "start..HEAD");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));

    // A range with nothing in it is an error, not a pass.
    assert_eq!(dco_check(repo, "HEAD..HEAD").status.code(), Some(2));

    // A merge that adds nothing of its own needs no sign-off.
    git(repo, &["switch", "--quiet", "-c", "side", "start"]);
    commit(repo, "side.txt", "signed on a side branch", true);
    git(repo, &["switch", "--quiet", "main"]);
    git(repo, &["merge", "--quiet", "--no-ff", "--no-edit", "side"]);
    let output = dco_check(repo, "start..HEAD");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    git(repo, &["tag", "clean-merge"]);

    // A merge that slips in a file neither parent has is checked like any commit.
    git(repo, &["switch", "--quiet", "-c", "other", "start"]);
    commit(repo, "other.txt", "signed on another branch", true);
    git(repo, &["switch", "--quiet", "main"]);
    git(repo, &["merge", "--quiet", "--no-ff", "--no-commit", "other"]);
    std::fs::write(repo.join("slipped-in.txt"), "not in either parent").expect("writable");
    git(repo, &["add", "--all"]);
    git(repo, &["commit", "--quiet", "-m", "merge, with something extra"]);
    let output = dco_check(repo, "clean-merge..HEAD");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("merge, with something extra"));

    // And so is an ordinary commit with no sign-off.
    git(repo, &["reset", "--quiet", "--hard", "clean-merge"]);
    commit(repo, "b.txt", "not signed", false);
    let output = dco_check(repo, "clean-merge..HEAD");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("not signed"));
}
