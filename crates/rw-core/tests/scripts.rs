//! The scripts CI depends on: `scripts/dco-check.sh`, which it runs on every
//! pull request (D-03), and `scripts/corpus-fetch.sh`, which downloads the real
//! pull requests the tests run over.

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

/// The corpus download, given a directory that exists and is not a
/// repository, must make it one and fetch into it.
///
/// It once handed such a directory to git as it was. A restored build cache
/// had left it empty, so git used the repository around it: the tags of other
/// projects were fetched into RW's own checkout, the script reported success,
/// and the tests then ran against the wrong repository.
#[test]
fn the_corpus_download_never_fetches_into_the_repository_around_it() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let root = scratch.path();

    // A small stand-in for the mirror, with one tagged commit.
    let source = root.join("source");
    std::fs::create_dir_all(&source).expect("creatable");
    git(&source, &["init", "--quiet", "--initial-branch=main"]);
    commit(&source, "a.txt", "one", false);
    git(&source, &["tag", "project/1/head"]);
    let pinned = git(&source, &["rev-parse", "HEAD"]);
    let manifest = root.join("manifest.json");
    let text = format!(
        "{{\n  \"mirror\": \"{}\",\n  \"cases\": [{{ \"head\": \"{pinned}\" }}]\n}}\n",
        source.display()
    );
    std::fs::write(&manifest, text).expect("writable");

    // A repository of the developer's own, with an empty directory where the
    // corpus goes.
    let outer = root.join("outer");
    std::fs::create_dir_all(&outer).expect("creatable");
    git(&outer, &["init", "--quiet", "--initial-branch=main"]);
    commit(&outer, "mine.txt", "mine", false);
    let corpus = outer.join("target/corpus/mirror.git");
    std::fs::create_dir_all(&corpus).expect("creatable");

    let fetch = || {
        let script = support::fixtures_dir().join("../scripts/corpus-fetch.sh");
        let mut command = Command::new("bash");
        command.arg(script).current_dir(&outer);
        support::without_git_environment(&mut command)
            .env("RW_CORPUS_MANIFEST", &manifest)
            .env("RW_CORPUS_DIR", &corpus)
            .output()
            .expect("bash runs")
    };
    let output = fetch();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));

    // The corpus holds the tag, and the repository around it holds nothing new.
    let corpus_arg = format!("--git-dir={}", corpus.display());
    assert_eq!(git(root, &[&corpus_arg, "tag"]), "project/1/head");
    assert_eq!(git(&outer, &["tag"]), "", "nothing was fetched into the repository around it");
    assert_eq!(git(&outer, &["rev-list", "--all", "--count"]), "1");

    // Running it again changes nothing, and a commit the mirror lacks is an error.
    assert!(fetch().status.success());
    let absent = "0123456789abcdef0123456789abcdef01234567";
    std::fs::write(
        &manifest,
        std::fs::read_to_string(&manifest).expect("readable").replace(&pinned, absent),
    )
    .expect("writable");
    let output = fetch();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains(absent));
}
