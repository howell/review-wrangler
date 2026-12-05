//! Subject resolution against real repositories (Glossary: Subject, Base / head;
//! Specifications → CLI).

mod support;

use std::path::Path;

use rw_core::subject::{ResolveOptions, default_branch, resolve};
use rw_core::{Error, Git};
use rw_protocol::{FileStatus, RevisionKind, SubjectDiff, SubjectKind, SubjectSpec};
use support::{build, git};

fn branch(name: &str) -> SubjectSpec {
    SubjectSpec::Branch { name: name.into() }
}

fn range(base: &str, head: &str) -> SubjectSpec {
    SubjectSpec::Range { base: base.into(), head: head.into() }
}

/// The paths a diff touches, with their status.
fn paths(diff: &SubjectDiff) -> Vec<(FileStatus, &str)> {
    diff.files
        .iter()
        .map(|file| {
            (file.status, file.new_path.as_deref().or(file.old_path.as_deref()).expect("a path"))
        })
        .collect()
}

fn diff(repository: &Path, spec: &SubjectSpec) -> SubjectDiff {
    let git = Git::discover(repository).expect("a repository");
    rw_core::subject_diff(&git, spec, &ResolveOptions::default()).expect("the subject resolves")
}

#[test]
fn a_branch_is_compared_with_its_merge_base_not_the_default_branch_tip() {
    let built = build("subjects");
    let work = built.root.join("work");
    let fork = git(&work, &["rev-parse", "main~1"]);

    let diff = diff(&work, &branch("feature"));
    assert_eq!(diff.subject.kind, SubjectKind::Branch);
    assert_eq!(diff.subject.base.id, fork, "the base is where feature forked from main");
    assert_eq!(diff.subject.head.id, git(&work, &["rev-parse", "feature"]));
    assert_eq!(diff.subject.head.name.as_deref(), Some("feature"));
    assert_eq!(diff.subject.head.kind, RevisionKind::Commit);
    // main's later edit to shared.txt is not part of the subject.
    assert_eq!(
        paths(&diff),
        [(FileStatus::Modified, "app.txt"), (FileStatus::Added, "feature.txt")]
    );
}

#[test]
fn a_range_shows_only_what_its_commits_changed() {
    let built = build("subjects");
    let work = built.root.join("work");
    let fork = git(&work, &["rev-parse", "main~1"]);

    // The two ends have diverged; each direction shows one side's work.
    let forward = diff(&work, &range("main", "feature"));
    assert_eq!(forward.subject.kind, SubjectKind::Range);
    assert_eq!(forward.subject.base.id, fork);
    assert_eq!(
        paths(&forward),
        [(FileStatus::Modified, "app.txt"), (FileStatus::Added, "feature.txt")]
    );

    let backward = diff(&work, &range("feature", "main"));
    assert_eq!(backward.subject.base.id, fork);
    assert_eq!(paths(&backward), [(FileStatus::Modified, "shared.txt")]);

    // When the start is an ancestor of the end, it is the base itself.
    let linear = diff(&work, &range("main~1", "main"));
    assert_eq!(linear.subject.base.id, fork);
    assert_eq!(paths(&linear), [(FileStatus::Modified, "shared.txt")]);
}

#[test]
fn a_branch_at_the_default_branch_tip_has_no_changes() {
    let built = build("subjects");
    let diff = diff(&built.root.join("work"), &branch("main"));
    assert_eq!(diff.subject.base.id, diff.subject.head.id);
    assert!(diff.files.is_empty());
}

#[test]
fn base_overrides_the_default_branch() {
    let built = build("subjects");
    let work = built.root.join("work");
    let git_repo = Git::discover(&work).expect("a repository");
    let options = ResolveOptions { base: Some("feature".into()), ..ResolveOptions::default() };

    let subject = resolve(&git_repo, &branch("main"), &options).expect("resolves");
    assert_eq!(subject.base.id, git(&work, &["rev-parse", "main~1"]));
    assert_eq!(subject.head.id, git(&work, &["rev-parse", "main"]));

    // A range names its own base, and the working tree is always against HEAD.
    for spec in [range("main", "feature"), SubjectSpec::Worktree] {
        let error = resolve(&git_repo, &spec, &options).expect_err("--base does not apply");
        assert!(matches!(error, Error::InvalidSubject(_)), "{error}");
    }
}

#[test]
fn a_pull_request_is_fetched_read_only() {
    let built = build("subjects");
    let work = built.root.join("work");
    let origin = built.root.join("origin.git");
    let refs_before = git(&origin, &["for-each-ref"]);

    let diff = diff(&work, &SubjectSpec::Pr { number: 7 });
    assert_eq!(diff.subject.kind, SubjectKind::Pr);
    assert_eq!(diff.subject.pr, Some(7));
    assert_eq!(diff.subject.head.id, git(&origin, &["rev-parse", "refs/pull/7/head"]));
    assert_eq!(diff.subject.head.name.as_deref(), Some("refs/rw/pr/7/head"));
    assert_eq!(diff.subject.base.id, git(&work, &["rev-parse", "main~1"]));
    assert_eq!(paths(&diff), [(FileStatus::Modified, "app.txt")]);

    // The head is kept under refs/rw/, and the remote is untouched.
    assert_eq!(git(&work, &["rev-parse", "refs/rw/pr/7/head"]), diff.subject.head.id);
    assert_eq!(git(&origin, &["for-each-ref"]), refs_before);
}

#[test]
fn a_missing_pull_request_is_an_error() {
    let built = build("subjects");
    let git_repo = Git::discover(built.root.join("work")).expect("a repository");
    let result = resolve(&git_repo, &SubjectSpec::Pr { number: 999 }, &ResolveOptions::default());
    assert!(matches!(result, Err(Error::Git { .. })), "{result:?}");
}

#[test]
fn the_default_branch_comes_from_the_remote_head_then_main_or_master() {
    let built = build("subjects");
    let work = built.root.join("work");
    let git_repo = Git::discover(&work).expect("a repository");
    let options = ResolveOptions::default();

    // Both forms of it are found: the local branch and the remote-tracking one.
    let found = default_branch(&git_repo, &options).expect("found");
    assert_eq!(found.local.as_ref().map(|target| target.name.as_str()), Some("main"));
    assert_eq!(found.tracking.as_ref().map(|target| target.name.as_str()), Some("origin/main"));
    assert_eq!(found.preferred().name, "main");
    let name = |options: &ResolveOptions| {
        default_branch(&git_repo, options).expect("found").preferred().name.clone()
    };

    // The remote's HEAD wins over the names RW would guess.
    git(&work, &["branch", "--quiet", "master", "feature"]);
    git(&work, &["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/feature"]);
    assert_eq!(name(&options), "feature");

    // With no remote, main is tried before master.
    git(&work, &["remote", "remove", "origin"]);
    assert_eq!(name(&options), "main");
    assert_eq!(default_branch(&git_repo, &options).expect("found").tracking, None);
    git(&work, &["checkout", "--quiet", "feature"]);
    git(&work, &["branch", "--quiet", "-D", "main"]);
    assert_eq!(name(&options), "master");

    // A configured name is used as given, and reported when it does not exist.
    let configured =
        ResolveOptions { default_branch: Some("trunk".into()), ..ResolveOptions::default() };
    let error = default_branch(&git_repo, &configured).expect_err("no such branch");
    assert!(
        matches!(&error, Error::NoDefaultBranch { tried } if tried.contains("trunk")),
        "{error}"
    );
}

#[test]
fn unknown_revisions_and_unrelated_histories_are_errors() {
    let built = build("subjects");
    let work = built.root.join("work");
    let git_repo = Git::discover(&work).expect("a repository");
    let options = ResolveOptions::default();

    let error = resolve(&git_repo, &branch("no-such-branch"), &options).expect_err("unknown");
    assert!(matches!(&error, Error::UnknownRevision(name) if name == "no-such-branch"), "{error}");

    git(&work, &["checkout", "--quiet", "--orphan", "island"]);
    git(&work, &["commit", "--quiet", "--allow-empty", "-m", "unrelated"]);
    let error = resolve(&git_repo, &branch("island"), &options).expect_err("no merge base");
    assert!(matches!(error, Error::NoMergeBase { .. }), "{error}");
}

#[test]
fn the_working_tree_includes_untracked_files_and_leaves_the_index_alone() {
    let built = build("worktree");
    let repository = &built.root;
    let index = repository.join(".git/index");
    let index_before = std::fs::read(&index).expect("the index exists");
    let status_before = git(repository, &["status", "--porcelain=v1", "--ignored"]);
    let refs_before = git(repository, &["for-each-ref"]);

    let diff = diff(repository, &SubjectSpec::Worktree);
    assert_eq!(diff.subject.kind, SubjectKind::Worktree);
    assert_eq!(diff.subject.base.id, git(repository, &["rev-parse", "HEAD"]));
    assert_eq!(diff.subject.base.name.as_deref(), Some("main"));
    assert_eq!(diff.subject.head.kind, RevisionKind::Tree);
    assert_eq!(diff.subject.head.id, diff.subject.head.tree);
    assert_eq!(
        paths(&diff),
        [
            (FileStatus::Modified, "both.txt"),
            (FileStatus::Added, "new/staged.txt"),
            (FileStatus::Deleted, "removed.txt"),
            (FileStatus::Modified, "staged.txt"),
            (FileStatus::Modified, "tracked.txt"),
            (FileStatus::Added, "untracked.txt"),
        ],
        "ignored files are left out"
    );
    // The working tree's content counts, not what was staged earlier.
    let both = &diff.files[0].hunks[0];
    assert!(both.lines.iter().any(|line| line.text == "both, as on disk\n"));

    // Nothing the user can see has changed.
    assert_eq!(std::fs::read(&index).expect("the index exists"), index_before);
    assert_eq!(git(repository, &["status", "--porcelain=v1", "--ignored"]), status_before);
    assert_eq!(git(repository, &["for-each-ref"]), refs_before);
    let scratch = repository.join(".git/rw/tmp");
    let leftovers: Vec<_> = std::fs::read_dir(&scratch).expect("the scratch directory").collect();
    assert!(leftovers.is_empty(), "temporary index files are removed: {leftovers:?}");

    // The snapshot is a real tree, so its blobs can be read back later.
    assert_eq!(git(repository, &["cat-file", "-t", &diff.subject.head.id]), "tree");
    // The same working tree gives the same head.
    assert_eq!(
        diff.subject.head.id,
        self::diff(repository, &SubjectSpec::Worktree).subject.head.id
    );
}

#[test]
fn a_repository_with_no_commits_compares_against_the_empty_tree() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let repository = scratch.path();
    git(repository, &["init", "--quiet", "--initial-branch=main", "."]);
    std::fs::write(repository.join("first.txt"), "hello\n").expect("writable");

    let diff = diff(repository, &SubjectSpec::Worktree);
    assert_eq!(diff.subject.base.kind, RevisionKind::Tree);
    assert_eq!(diff.subject.base.id, git(repository, &["hash-object", "-t", "tree", "/dev/null"]));
    assert_eq!(paths(&diff), [(FileStatus::Added, "first.txt")]);
}

#[test]
fn a_bare_repository_has_no_working_tree_subject() {
    let built = build("subjects");
    let origin = Git::discover(built.root.join("origin.git")).expect("a repository");
    assert!(origin.work_tree().is_none());
    let result = resolve(&origin, &SubjectSpec::Worktree, &ResolveOptions::default());
    assert!(matches!(result, Err(Error::NoWorkTree)), "{result:?}");

    // Subjects that need no working tree still resolve.
    let options = ResolveOptions::default();
    let subject =
        resolve(&origin, &branch("feature"), &options).expect("resolves in a bare repository");
    assert_eq!(subject.kind, SubjectKind::Branch);
}

#[test]
fn every_working_tree_of_a_clone_shares_one_state_directory() {
    let built = build("subjects");
    let work = built.root.join("work");
    let linked = built.root.join("linked");
    git(&work, &["worktree", "add", "--quiet", linked.to_str().expect("UTF-8 path"), "feature"]);

    let main_tree = Git::discover(&work).expect("a repository");
    let linked_tree = Git::discover(&linked).expect("a repository");
    assert_eq!(main_tree.state_dir(), work.join(".git/rw"));
    assert_eq!(
        linked_tree.state_dir(),
        main_tree.state_dir(),
        "D-09: state is found through the common dir"
    );
    assert_ne!(linked_tree.git_dir(), main_tree.git_dir());

    // The linked tree's own changes are what its working-tree subject shows.
    std::fs::write(linked.join("feature.txt"), "the feature, edited\n").expect("writable");
    let diff = diff(&linked, &SubjectSpec::Worktree);
    assert_eq!(paths(&diff), [(FileStatus::Modified, "feature.txt")]);
}

#[test]
fn a_directory_outside_any_repository_is_reported() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let result = Git::discover(scratch.path());
    assert!(matches!(result, Err(Error::NotARepository { .. })), "{result:?}");
}
