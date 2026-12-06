//! Second opinions on the corpus (Testing RW itself → Harnesses).
//!
//! For every case in `fixtures/corpus.json`, RW's hunks are held against
//! three things that do not share its code: a plain application of the hunks
//! to the old content, `git apply`, and a second implementation of the
//! hunk-ID encoding. A golden file only says nothing changed; these say the
//! hunks are right.

mod support;

use rw_core::Git;
use rw_core::subject::ResolveOptions;
use support::oracle;

#[test]
fn the_corpus_holds_up_against_git_and_a_second_implementation() {
    let mut failures = Vec::new();
    let mut hunks = 0;
    for case in support::corpus() {
        let built = support::build(&case.fixture);
        let repo = built.root.join(&case.repository);
        let git = Git::discover(&repo).expect("the fixture is a repository");
        let subject = rw_core::subject::resolve(&git, &case.spec(), &ResolveOptions::default())
            .unwrap_or_else(|error| panic!("{}: {error}", case.name));
        let changes = rw_core::diff::diff_trees(&git, &subject.base.tree, &subject.head.tree)
            .unwrap_or_else(|error| panic!("{}: {error}", case.name));
        hunks += changes.iter().map(|change| change.hunks.len()).sum::<usize>();
        for failure in oracle::check_all(&repo, &changes) {
            failures.push(format!("{}: {failure}", case.name));
        }
    }
    assert!(hunks > 50, "the corpus was found and has hunks");
    assert!(failures.is_empty(), "{} failure(s):\n{}", failures.len(), failures.join("\n"));
}

/// The Bible's worked example, through the second implementation alone.
#[test]
fn the_second_implementation_gives_the_bibles_worked_example() {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let hex = |text: &str| text.bytes().map(|byte| format!("{byte:02x}")).collect::<String>();
    let input = serde_json::json!([{
        "oldPath": hex("src/a.txt"),
        "newPath": hex("src/a.txt"),
        "oldBlob": "1".repeat(40),
        "newBlob": "2".repeat(40),
        "hunks": [{ "removed": [hex("b\n")], "added": [hex("B\n"), hex("c\n")] }],
    }, {
        // The second example: a file made executable, its content unchanged.
        "oldPath": hex("run.sh"),
        "newPath": hex("run.sh"),
        "oldBlob": "1".repeat(40),
        "newBlob": "1".repeat(40),
        "hunks": [{ "oldMode": "100644", "newMode": "100755" }],
    }]);
    let mut child = Command::new("node")
        .arg(support::fixtures_dir().join("../scripts/hunk-id.mjs"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("node runs; it is pinned in mise.toml");
    child.stdin.take().expect("piped").write_all(input.to_string().as_bytes()).expect("writable");
    let output = child.wait_with_output().expect("node exits");
    let ids: Vec<Vec<String>> = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(
        ids,
        [["h1_fe719e5790a33335eae9e8c88b173eae"], ["h1_8a394a70a4dda61c8388e403a3cf274a"]]
    );
}

/// A check that cannot fail proves nothing. Each second opinion must object
/// when one of RW's hunks is quietly altered.
#[test]
fn each_second_opinion_notices_a_wrong_hunk() {
    let built = support::build("renames");
    let git = Git::discover(&built.root).expect("the fixture is a repository");
    let spec =
        rw_core::subject::parse_subject(Some("fixture-base..fixture-head"), None).expect("a range");
    let subject =
        rw_core::subject::resolve(&git, &spec, &ResolveOptions::default()).expect("resolves");
    let changes =
        rw_core::diff::diff_trees(&git, &subject.base.tree, &subject.head.tree).expect("diffs");
    assert!(oracle::check_all(&built.root, &changes).is_empty(), "sound before it is altered");

    // Change one added line of the first file that has one.
    let mut altered = changes.clone();
    let line = altered
        .iter_mut()
        .flat_map(|change| &mut change.hunks)
        .flat_map(|hunk| &mut hunk.lines)
        .find(|line| line.kind == rw_protocol::LineKind::Added)
        .expect("the fixture adds a line");
    line.content = b"not what the head holds\n".to_vec();

    assert!(!oracle::check_hunks_apply(&built.root, &altered).is_empty(), "applying the hunks");
    assert!(!oracle::check_git_apply(&built.root, &altered).is_empty(), "git apply");
    assert!(!oracle::check_hunk_ids(&altered).is_empty(), "the second ID implementation");
}

/// A change of mode is a hunk too. `git apply` must notice one that is
/// missing or that names the wrong modes, and the second implementation one
/// whose ID is for other modes.
#[test]
fn the_second_opinions_notice_a_wrong_mode_hunk() {
    let built = support::build("boundaries");
    let git = Git::discover(&built.root).expect("the fixture is a repository");
    let spec =
        rw_core::subject::parse_subject(Some("fixture-base..fixture-head"), None).expect("a range");
    let subject =
        rw_core::subject::resolve(&git, &spec, &ResolveOptions::default()).expect("resolves");
    let changes =
        rw_core::diff::diff_trees(&git, &subject.base.tree, &subject.head.tree).expect("diffs");
    assert!(oracle::check_all(&built.root, &changes).is_empty(), "sound before it is altered");

    // The hunk goes missing, from every file that has one.
    let mut missing = changes.clone();
    for change in &mut missing {
        change.hunks.retain(|hunk| hunk.mode_change.is_none());
    }
    assert_ne!(missing, changes, "the fixture changes a mode");
    assert!(!oracle::check_git_apply(&built.root, &missing).is_empty(), "a missing mode hunk");

    // The hunk names the modes the wrong way round.
    let mut reversed = changes.clone();
    for hunk in reversed.iter_mut().flat_map(|change| &mut change.hunks) {
        hunk.mode_change = hunk.mode_change.map(|(old, new)| (new, old));
    }
    assert!(!oracle::check_git_apply(&built.root, &reversed).is_empty(), "reversed modes");
    assert!(!oracle::check_hunk_ids(&reversed).is_empty(), "an ID for other modes");
}
