//! The golden corpus: hunks and hunk IDs for the scripted repositories under
//! `fixtures/`, stored in `fixtures/<name>/golden/`.
//!
//! The same golden files are checked on Linux and macOS, so a pass on both
//! proves identical hunk IDs across them (Testing RW itself → Golden diffs).
//!
//! A golden file changes only when the hunk format changes, which needs a
//! decision in the Bible first (D-12). To write the files for a new fixture,
//! run the tests once with `RW_UPDATE_GOLDEN=1` and review what was written.

mod support;

use std::collections::HashSet;

use rw_core::Git;
use rw_core::subject::ResolveOptions;
use rw_protocol::SubjectSpec;

/// The subject every tagged fixture is diffed over.
fn tagged() -> SubjectSpec {
    SubjectSpec::Range { base: "fixture-base".into(), head: "fixture-head".into() }
}

/// Builds `fixtures/<fixture>`, diffs `spec` in its `repository` subdirectory
/// ("" for the top) and compares the result with `golden/<label>.json`.
fn check(fixture: &str, repository: &str, label: &str, spec: SubjectSpec) {
    let built = support::build(fixture);
    let git = Git::discover(built.root.join(repository)).expect("the fixture is a repository");
    let diff = rw_core::subject_diff(&git, &spec, &ResolveOptions::default())
        .unwrap_or_else(|error| panic!("cannot diff fixture {fixture}: {error}"));

    let ids: Vec<&str> =
        diff.files.iter().flat_map(|file| &file.hunks).map(|hunk| hunk.id.as_str()).collect();
    let unique: HashSet<&str> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len(), "hunk IDs repeat within {fixture}/{label}");
    assert!(diff.files.iter().all(|file| !file.hunks.is_empty()), "a file has no hunk");

    let mut actual = serde_json::to_string_pretty(&diff).expect("a diff serializes");
    actual.push('\n');

    let path = support::fixtures_dir().join(fixture).join("golden").join(format!("{label}.json"));
    if std::env::var_os("RW_UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(path.parent().expect("golden files live in a directory"))
            .expect("the golden directory can be created");
        std::fs::write(&path, &actual).expect("the golden file can be written");
        return;
    }

    let expected = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "cannot read {}: {error}. Is this a new fixture? See the top of this file.",
            path.display()
        )
    });
    if actual != expected {
        let (line, (got, want)) = actual
            .lines()
            .zip(expected.lines())
            .enumerate()
            .find(|(_, (got, want))| got != want)
            .map(|(index, pair)| (index + 1, pair))
            .unwrap_or((actual.lines().count().min(expected.lines().count()) + 1, ("", "")));
        panic!(
            "{fixture}/{label} no longer matches {}.\n  first difference at line {line}:\n    golden: {want}\n    now:    {got}\n\
             Hunks or hunk IDs changed. That is a new hunk format and needs a decision in the Bible (D-12).",
            path.display()
        );
    }
}

#[test]
fn renames() {
    check("renames", "", "hunks", tagged());
}

#[test]
fn binary() {
    check("binary", "", "hunks", tagged());
}

#[test]
fn crlf() {
    check("crlf", "", "hunks", tagged());
}

#[test]
fn identical_hunks() {
    check("identical-hunks", "", "hunks", tagged());
}

#[test]
fn whitespace() {
    check("whitespace", "", "hunks", tagged());
}

#[test]
fn boundaries() {
    check("boundaries", "", "hunks", tagged());
}

#[test]
fn worktree() {
    check("worktree", "", "worktree", SubjectSpec::Worktree);
}

#[test]
fn subjects_branch() {
    check("subjects", "work", "branch", SubjectSpec::Branch { name: "feature".into() });
}

#[test]
fn subjects_range() {
    check(
        "subjects",
        "work",
        "range",
        SubjectSpec::Range { base: "feature".into(), head: "main".into() },
    );
}

#[test]
fn subjects_pull_request() {
    check("subjects", "work", "pr", SubjectSpec::Pr { number: 7 });
}
