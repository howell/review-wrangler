//! Brain v0 on a real repository: what is accepted, what carries to the next
//! revision, and where it is kept.

#[path = "../../rw-core/tests/support/mod.rs"]
mod support;

use std::path::Path;

use rw_brain::{
    BrainStore, CAREFUL, READ, Reviewed, SKIM, accept, forget, status, stored_status, subject_of,
    update,
};
use rw_core::diff::{FileChange, diff_trees};
use rw_core::subject::{ResolveOptions, parse_subject, resolve};
use rw_core::{Git, snapshot};
use rw_protocol::brain::BrainSubject;
use rw_protocol::{HunkId, Subject};
use support::git;

/// A repository with a `main` and a `feature` branch that edits two files.
fn repository() -> (tempfile::TempDir, std::path::PathBuf, Git) {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let repo = scratch.path().canonicalize().expect("exists").join("fetcher");
    std::fs::create_dir_all(&repo).expect("creatable");
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    write(&repo, "src/fetch.txt", &lines(1, 30, "line"));
    write(&repo, "logo.bin", "BIN\0base");
    commit(&repo, "base");
    git(&repo, &["checkout", "--quiet", "-b", "feature"]);
    let mut text = lines(1, 30, "line");
    text = text
        .replace("line 5\n", "line five\n")
        .replace("line 25\n", "line twenty-five\nand one more\n");
    write(&repo, "src/fetch.txt", &text);
    write(&repo, "logo.bin", "BIN\0head");
    commit(&repo, "the change");
    let git = Git::discover(&repo).expect("a repository");
    (scratch, repo, git)
}

fn lines(first: u32, last: u32, word: &str) -> String {
    (first..=last).map(|n| format!("{word} {n}\n")).collect()
}

fn write(repo: &Path, path: &str, content: &str) {
    let file = repo.join(path);
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("creatable");
    std::fs::write(file, content).expect("writable");
}

fn commit(repo: &Path, message: &str) {
    git(repo, &["add", "--all"]);
    git(repo, &["commit", "--quiet", "-m", message]);
}

fn review(git: &Git, subject: &str) -> (Subject, Vec<FileChange>) {
    let spec = parse_subject(Some(subject), None).expect("a subject");
    let subject = resolve(git, &spec, &ResolveOptions::default()).expect("it resolves");
    let files = diff_trees(git, &subject.base.tree, &subject.head.tree).expect("it diffs");
    (subject, files)
}

fn ids(files: &[FileChange]) -> Vec<HunkId> {
    files.iter().flat_map(|file| file.hunks.iter().map(|hunk| hunk.id.clone())).collect()
}

#[test]
fn accepting_hunks_counts_lines_and_whole_hunks() {
    let (_scratch, _repo, git) = repository();
    let (subject, files) = review(&git, "feature");
    let reviewed = Reviewed { subject: &subject, files: &files };
    let all = ids(&files);
    assert_eq!(all.len(), 3, "the binary file, and two hunks of text");

    // Nothing accepted yet: each changed line counts one, the binary file one.
    let empty = stored_status(&git, "Ada", &reviewed).expect("readable");
    assert_eq!((empty.accepted, empty.total, empty.unmatched), (0, 6, 0));
    assert_eq!(empty.hunks.iter().map(|hunk| hunk.total).collect::<Vec<_>>(), [1, 2, 3]);

    // Accept the binary file and the first text hunk.
    let now = update(&git, "Ada", &reviewed, |brain| {
        accept(brain, &reviewed, &all[..2], READ, "2026-12-05T00:00:00Z")
    })
    .expect("storable");
    assert_eq!((now.accepted, now.total), (3, 6));
    assert_eq!(now.hunks.iter().map(|hunk| hunk.accepted).collect::<Vec<_>>(), [1, 2, 0]);
    assert_eq!(now.hunks[1].scrutiny, Some(READ));
    assert_eq!(now.hunks[2].scrutiny, None);

    // It is kept, per reviewer: another reviewer has accepted nothing.
    assert_eq!(stored_status(&git, "Ada", &reviewed).expect("readable"), now);
    assert_eq!(stored_status(&git, "Grace", &reviewed).expect("readable").accepted, 0);

    // What is stored is the content: the line, its file and the lines around it.
    let brain = BrainStore::open(&git)
        .load("Ada", &subject_of(&git, &subject).expect("a subject"))
        .expect("readable");
    let added =
        brain.accepted.iter().find(|line| line.text == "line five").expect("the added line");
    assert_eq!(added.file, "src/fetch.txt");
    assert_eq!(added.context.before, ["line 2", "line 3", "line 4"]);
    assert_eq!(added.context.after, ["line 6", "line 7", "line 8"]);
    assert_eq!((added.head.as_str(), added.scrutiny), (subject.head.id.as_str(), READ));
    assert_eq!(brain.accepted_hunks[0].new_file, "logo.bin");
    assert_ne!(brain.accepted_hunks[0].old_blob, brain.accepted_hunks[0].new_blob);

    // Reading more closely raises scrutiny; reading less closely does not lower it.
    let raised =
        update(&git, "Ada", &reviewed, |brain| accept(brain, &reviewed, &all[1..2], CAREFUL, "t"))
            .expect("storable");
    assert_eq!(raised.hunks[1].scrutiny, Some(CAREFUL));
    let skimmed =
        update(&git, "Ada", &reviewed, |brain| accept(brain, &reviewed, &all[1..2], SKIM, "t"))
            .expect("storable");
    assert_eq!(skimmed.hunks[1].scrutiny, Some(CAREFUL));

    // Forgetting is the one thing that removes an acceptance.
    let forgotten = update(&git, "Ada", &reviewed, |brain| forget(brain, &reviewed, &all[..1]))
        .expect("storable");
    assert_eq!(forgotten.hunks.iter().map(|hunk| hunk.accepted).collect::<Vec<_>>(), [0, 2, 0]);
}

#[test]
fn a_new_commit_keeps_what_did_not_change_and_asks_for_what_did() {
    let (_scratch, repo, git) = repository();
    let (subject, files) = review(&git, "feature");
    let reviewed = Reviewed { subject: &subject, files: &files };
    let full =
        update(&git, "Ada", &reviewed, |brain| accept(brain, &reviewed, &ids(&files), READ, "t"))
            .expect("storable");
    assert_eq!((full.accepted, full.total), (6, 6));

    // The author pushes a fix: one accepted line is edited, far from the others.
    let text = std::fs::read_to_string(repo.join("src/fetch.txt")).expect("readable");
    write(&repo, "src/fetch.txt", &text.replace("and one more\n", "and one more, fixed\n"));
    write(&repo, "notes.txt", "a new file\n");
    commit(&repo, "a fix");

    let (subject, files) = review(&git, "feature");
    let reviewed = Reviewed { subject: &subject, files: &files };
    let after = stored_status(&git, "Ada", &reviewed).expect("readable");
    // Still accepted: the binary file, both lines of the first hunk, and in
    // the second hunk the removed line. Its two added lines are not: one was
    // edited, and the other now has an edited line beside it. Exact matching
    // asks for both again; M2's tiers carry the second and mark it.
    assert_eq!(after.total, 7);
    assert_eq!(after.accepted, 4);
    assert_eq!(
        after.unmatched, 2,
        "the two accepted lines this revision no longer has as they were"
    );
    let by_total: Vec<(u32, u32)> =
        after.hunks.iter().map(|hunk| (hunk.accepted, hunk.total)).collect();
    assert_eq!(by_total, [(1, 1), (0, 1), (2, 2), (1, 3)]);
}

#[test]
fn a_brain_belongs_to_a_line_of_work_not_to_one_revision() {
    let (_scratch, repo, git) = repository();
    let key = |subject: &str| subject_of(&git, &review(&git, subject).0).expect("a subject");
    let feature =
        BrainSubject { repo: "fetcher".to_owned(), pr: None, branch: Some("feature".to_owned()) };
    assert_eq!(key("feature"), feature);
    assert_eq!(key("main..feature"), feature, "a range ending at the branch is the same work");
    assert_eq!(key("HEAD"), feature, "HEAD is the branch that is checked out");
    let by_id = key(&super_short(&git));
    assert_eq!(
        by_id.branch.as_deref(),
        Some(super_short(&git).as_str()),
        "a revision is named as it was"
    );

    // A snapshot belongs to the branch it was taken on.
    write(&repo, "src/fetch.txt", "rewritten\n");
    let taken = snapshot::take(&git).expect("recordable");
    assert_eq!(key(&snapshot::name(taken.number)), feature);

    // What was accepted on the snapshot is accepted on the branch once the work is committed.
    let (subject, files) = review(&git, &snapshot::name(taken.number));
    let reviewed = Reviewed { subject: &subject, files: &files };
    update(&git, "Ada", &reviewed, |brain| accept(brain, &reviewed, &ids(&files), READ, "t"))
        .expect("storable");
    commit(&repo, "the rewrite");
    let (subject, files) = review(&git, "HEAD~1..HEAD");
    let committed = stored_status(&git, "Ada", &Reviewed { subject: &subject, files: &files })
        .expect("readable");
    assert_eq!(committed.accepted, committed.total);
    assert!(committed.total > 0);

    // The working tree has no brain.
    let (worktree, _) = review_worktree(&git);
    assert!(subject_of(&git, &worktree).is_err());
}

fn super_short(git: &Git) -> String {
    git.commit("feature").expect("git runs").expect("a commit")[..12].to_owned()
}

fn review_worktree(git: &Git) -> (Subject, Vec<FileChange>) {
    let subject = resolve(git, &rw_protocol::SubjectSpec::Worktree, &ResolveOptions::default())
        .expect("it resolves");
    (subject, Vec::new())
}

#[test]
fn a_brain_that_cannot_be_read_is_an_error_never_an_empty_brain() {
    let (_scratch, _repo, git) = repository();
    let (subject, files) = review(&git, "feature");
    let reviewed = Reviewed { subject: &subject, files: &files };
    update(&git, "Ada", &reviewed, |brain| accept(brain, &reviewed, &ids(&files), READ, "t"))
        .expect("storable");
    let path = git.state_dir().join("brains/Ada/branch-feature.json");
    assert!(path.is_file(), "the brain is kept where the Bible says");
    std::fs::write(&path, "{ not a brain").expect("writable");
    let error = stored_status(&git, "Ada", &reviewed).expect_err("unreadable");
    assert!(error.to_string().contains("is not a brain RW can read"), "{error}");
    // And nothing overwrites it.
    assert!(
        update(&git, "Ada", &reviewed, |brain| forget(brain, &reviewed, &ids(&files))).is_err()
    );
    assert_eq!(std::fs::read_to_string(&path).expect("readable"), "{ not a brain");
    let _ = status;
}

#[test]
fn accepting_names_only_hunks_of_the_subject() {
    let (_scratch, _repo, git) = repository();
    let (subject, files) = review(&git, "feature");
    let reviewed = Reviewed { subject: &subject, files: &files };
    let stranger = HunkId::new(format!("h1_{}", "0".repeat(32))).expect("an ID");
    let error =
        update(&git, "Ada", &reviewed, |brain| accept(brain, &reviewed, &[stranger], READ, "t"))
            .expect_err("not a hunk of this subject");
    assert!(error.to_string().contains("is not a hunk of this subject"), "{error}");
    let error =
        update(&git, "Ada", &reviewed, |brain| accept(brain, &reviewed, &ids(&files), 7, "t"))
            .expect_err("not a scrutiny");
    assert!(error.to_string().contains("1 (skim), 2 (read) or 3 (careful)"), "{error}");
    assert_eq!(stored_status(&git, "Ada", &reviewed).expect("readable").accepted, 0);
}

/// The same edit made twice in one file, with the same lines around it: the
/// two hunks are different hunks, and their lines are the very same lines.
/// Found by the generated cases in `invariants.rs`.
#[test]
fn forgetting_one_of_two_identical_hunks_forgets_that_one() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let repo = scratch.path().canonicalize().expect("exists").join("twice");
    std::fs::create_dir_all(&repo).expect("creatable");
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    let block = |value: &str| format!("fn limit() {{\n    let n = {value}\n    return n\n}}\n");
    let file = |value: &str| format!("{}{}{}", block(value), lines(1, 12, "filler"), block(value));
    write(&repo, "limits.txt", &file("1"));
    commit(&repo, "base");
    git(&repo, &["checkout", "--quiet", "-b", "feature"]);
    write(&repo, "limits.txt", &file("3"));
    commit(&repo, "raise both limits");
    let git = Git::discover(&repo).expect("a repository");

    let (subject, files) = review(&git, "feature");
    let reviewed = Reviewed { subject: &subject, files: &files };
    let both = ids(&files);
    assert_eq!(both.len(), 2, "two hunks, far enough apart not to merge");
    let accepted = |status: &rw_protocol::BrainStatus| -> Vec<u32> {
        status.hunks.iter().map(|hunk| hunk.accepted).collect()
    };

    let all = update(&git, "Ada", &reviewed, |brain| accept(brain, &reviewed, &both, READ, "t"))
        .expect("storable");
    assert_eq!(accepted(&all), [2, 2]);
    // Forget the first: the first is forgotten, not the second.
    let now = update(&git, "Ada", &reviewed, |brain| forget(brain, &reviewed, &both[..1]))
        .expect("storable");
    assert_eq!(accepted(&now), [0, 2]);
    // Accept it again: it is accepted again.
    let now =
        update(&git, "Ada", &reviewed, |brain| accept(brain, &reviewed, &both[..1], READ, "t"))
            .expect("storable");
    assert_eq!(accepted(&now), [2, 2]);
    // And the other way round.
    let now = update(&git, "Ada", &reviewed, |brain| forget(brain, &reviewed, &both[1..]))
        .expect("storable");
    assert_eq!(accepted(&now), [2, 0]);
    // Starting from nothing, accepting only the second accepts only the second.
    update(&git, "Ada", &reviewed, |brain| forget(brain, &reviewed, &both)).expect("storable");
    let now =
        update(&git, "Ada", &reviewed, |brain| accept(brain, &reviewed, &both[1..], READ, "t"))
            .expect("storable");
    assert_eq!(accepted(&now), [0, 2]);
}

/// The Bible's invariant, "nothing but forget removes an acceptance", when
/// changes arrive together. The page sends one request for each part of a
/// place when `a` is pressed, and two terminals can each run `rw brain
/// accept`. Before a brain was held from its read to its write, each such
/// change stored its own copy and the later dropped what the earlier added.
#[test]
fn changes_made_at_the_same_moment_are_all_kept() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let repo = scratch.path().canonicalize().expect("exists").join("many");
    std::fs::create_dir_all(&repo).expect("creatable");
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    for file in 0..24 {
        write(&repo, &format!("src/{file:02}.txt"), &lines(1, 6, "line"));
    }
    commit(&repo, "base");
    git(&repo, &["checkout", "--quiet", "-b", "feature"]);
    for file in 0..24 {
        write(
            &repo,
            &format!("src/{file:02}.txt"),
            &lines(1, 6, "line").replace("line 3\n", "line three\n"),
        );
    }
    commit(&repo, "the change");
    let git = Git::discover(&repo).expect("a repository");
    let (subject, files) = review(&git, "feature");
    let reviewed = Reviewed { subject: &subject, files: &files };
    let all = ids(&files);
    assert_eq!(all.len(), 24, "one hunk to a file");

    // Each hunk is accepted by a change of its own, all at once.
    std::thread::scope(|scope| {
        for hunk in &all {
            let (git, reviewed) = (&git, &reviewed);
            scope.spawn(move || {
                update(git, "Ada", reviewed, |brain| {
                    accept(
                        brain,
                        reviewed,
                        std::slice::from_ref(hunk),
                        READ,
                        "2026-12-06T00:00:00Z",
                    )
                })
                .expect("each change is stored");
            });
        }
    });

    let stored = stored_status(&git, "Ada", &reviewed).expect("the brain is still one RW can read");
    assert_eq!(
        (stored.accepted, stored.total),
        (48, 48),
        "every line each change accepted is still accepted"
    );
}
