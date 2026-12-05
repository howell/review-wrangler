//! The golden corpus: hunks and hunk IDs for the scripted repositories under
//! `fixtures/`, stored in `fixtures/<name>/golden/`. The cases are listed in
//! `fixtures/corpus.json`, which every surface's tests share.
//!
//! The same golden files are checked on Linux and macOS, so a pass on both
//! proves identical hunk IDs across them (Testing RW itself → Golden diffs).
//!
//! A golden file changes only when the hunk format changes, which needs a
//! decision in the Bible first (D-12). To write the file for a new case, add
//! it to `fixtures/corpus.json`, run the tests once with `RW_UPDATE_GOLDEN=1`
//! and review what was written.

mod support;

use std::collections::HashSet;

use rw_core::Git;
use rw_core::subject::ResolveOptions;
use rw_protocol::SubjectSpec;

/// Builds `fixtures/<fixture>`, diffs `spec` in its `repository` subdirectory
/// ("" for the top) and compares the result with `golden/<label>.json`.
fn check(fixture: &str, repository: &str, label: &str, spec: SubjectSpec) -> Result<(), String> {
    let built = support::build(fixture);
    let git = Git::discover(built.root.join(repository)).expect("the fixture is a repository");
    let diff = rw_core::subject_diff(&git, &spec, &ResolveOptions::default())
        .map_err(|error| format!("cannot diff fixture {fixture}: {error}"))?;

    let ids: Vec<&str> =
        diff.files.iter().flat_map(|file| &file.hunks).map(|hunk| hunk.id.as_str()).collect();
    let unique: HashSet<&str> = ids.iter().copied().collect();
    if unique.len() != ids.len() {
        return Err(format!("hunk IDs repeat within {fixture}/{label}"));
    }
    if diff.files.iter().any(|file| file.hunks.is_empty()) {
        return Err(format!("a file has no hunk in {fixture}/{label}"));
    }

    let mut actual = serde_json::to_string_pretty(&diff).expect("a diff serializes");
    actual.push('\n');

    let path = support::fixtures_dir().join(fixture).join("golden").join(format!("{label}.json"));
    if std::env::var_os("RW_UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(path.parent().expect("golden files live in a directory"))
            .expect("the golden directory can be created");
        std::fs::write(&path, &actual).expect("the golden file can be written");
        return Ok(());
    }

    let expected = std::fs::read_to_string(&path).map_err(|error| {
        format!(
            "cannot read {}: {error}. Is this a new case? See the top of this file.",
            path.display()
        )
    })?;
    if actual != expected {
        let (line, (got, want)) = actual
            .lines()
            .zip(expected.lines())
            .enumerate()
            .find(|(_, (got, want))| got != want)
            .map(|(index, pair)| (index + 1, pair))
            .unwrap_or((actual.lines().count().min(expected.lines().count()) + 1, ("", "")));
        return Err(format!(
            "{fixture}/{label} no longer matches {}.\n  first difference at line {line}:\n    golden: {want}\n    now:    {got}\n\
             Hunks or hunk IDs changed. That is a new hunk format and needs a decision in the Bible (D-12).",
            path.display()
        ));
    }
    Ok(())
}

/// Every case in `fixtures/corpus.json` still gives its golden hunks and IDs.
#[test]
fn corpus() {
    let failures: Vec<String> = support::corpus()
        .iter()
        .filter_map(|case| check(&case.fixture, &case.repository, &case.golden, case.spec()).err())
        .collect();
    assert!(
        failures.is_empty(),
        "{} corpus case(s) failed:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}
