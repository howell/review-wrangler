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

/// A `git` that fails its first `fetch` as GitHub once made it fail, and is
/// the real one from then on. Returns the directory to put first on `PATH`.
fn git_that_fails_its_first_fetch(root: &Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let real = Command::new("sh").args(["-c", "command -v git"]).output().expect("sh runs");
    let real = String::from_utf8(real.stdout).expect("a path").trim().to_owned();
    assert!(!real.is_empty(), "git is on PATH");
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).expect("creatable");
    let script = format!(
        "#!/usr/bin/env bash\n\
         for word in \"$@\"; do\n\
         \x20 if [ \"$word\" = fetch ] && [ ! -e '{mark}' ]; then\n\
         \x20   : > '{mark}'\n\
         \x20   echo \"fatal: could not read Username for 'https://github.com': terminal prompts disabled\" >&2\n\
         \x20   exit 128\n\
         \x20 fi\n\
         done\n\
         exec '{real}' \"$@\"\n",
        mark = root.join("failed-once").display(),
    );
    let git = bin.join("git");
    std::fs::write(&git, script).expect("writable");
    std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).expect("settable");
    bin
}

#[test]
fn the_corpus_download_is_tried_again_when_it_fails_for_a_moment() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let root = scratch.path();
    let source = root.join("source");
    std::fs::create_dir_all(&source).expect("creatable");
    git(&source, &["init", "--quiet", "--initial-branch=main"]);
    commit(&source, "a.txt", "one", false);
    git(&source, &["tag", "project/1/head"]);
    let pinned = git(&source, &["rev-parse", "HEAD"]);
    let manifest = |mirror: &Path| {
        let path = root.join("manifest.json");
        let text = format!(
            "{{\n  \"mirror\": \"{}\",\n  \"cases\": [{{ \"head\": \"{pinned}\" }}]\n}}\n",
            mirror.display()
        );
        std::fs::write(&path, text).expect("writable");
        path
    };
    let fetch = |manifest: &Path, corpus: &Path, path: Option<&Path>| {
        let script = support::fixtures_dir().join("../scripts/corpus-fetch.sh");
        let mut command = Command::new("bash");
        command.arg(script).current_dir(root);
        support::without_git_environment(&mut command)
            .env("RW_CORPUS_MANIFEST", manifest)
            .env("RW_CORPUS_DIR", corpus)
            .env("RW_CORPUS_RETRY_WAIT", "0");
        if let Some(first) = path {
            let rest = std::env::var_os("PATH").expect("a PATH");
            let mut all = vec![first.to_path_buf()];
            all.extend(std::env::split_paths(&rest));
            command.env("PATH", std::env::join_paths(all).expect("joinable"));
        }
        command.output().expect("bash runs")
    };

    // The first try fails, the second is answered, and the corpus is whole.
    let bin = git_that_fails_its_first_fetch(root);
    let corpus = root.join("corpus.git");
    let output = fetch(&manifest(&source), &corpus, Some(&bin));
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "{said}");
    assert!(root.join("failed-once").exists(), "the first try was the one that failed");
    assert_eq!(said.matches("Trying again").count(), 1, "{said}");
    let corpus_arg = format!("--git-dir={}", corpus.display());
    assert_eq!(git(root, &[&corpus_arg, "tag"]), "project/1/head");

    // A mirror that is never there is given up on, and the script says so.
    let output = fetch(&manifest(&root.join("no-such-mirror")), &root.join("other.git"), None);
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert_eq!(said.matches("Trying again").count(), 2, "{said}");
    assert!(said.contains("in 3 tries"), "{said}");
}
