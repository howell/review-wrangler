//! `rw brain`: what a reviewer has accepted, from the shell.
//!
//! What a brain carries from one revision to the next is `rw-brain`'s
//! business and is tested there. These tests cover the commands: naming
//! hunks by ID, by chapter and all at once, what is printed, who the
//! reviewer is, and what is logged.

#[path = "../../rw-core/tests/support/mod.rs"]
mod support;

use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use support::{build, build_conformance, spec_dir};

const SUBJECT: &str = "spec-base..spec-head";

/// `rw`, cut off from this machine's own git and rw configuration.
fn rw(directory: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rw"));
    command.arg("-C").arg(directory);
    for (name, _) in std::env::vars() {
        if name.starts_with("RW_") || name.starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    let nowhere = directory.join("no-such-config-home");
    command
        .env("HOME", &nowhere)
        .env("XDG_CONFIG_HOME", &nowhere)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("RW_REVIEWER", "Ada");
    command
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn ok(command: &mut Command) -> String {
    let output = command.output().expect("rw runs");
    assert!(output.status.success(), "rw failed: {}", text(&output.stderr));
    text(&output.stdout)
}

fn status(command: &mut Command) -> Value {
    serde_json::from_str(&ok(command)).expect("the status is JSON")
}

fn failure(command: &mut Command) -> String {
    let output = command.output().expect("rw runs");
    assert_eq!(output.status.code(), Some(1), "expected rw to fail");
    assert!(output.stdout.is_empty());
    text(&output.stderr)
}

/// How many units of each hunk are accepted, in the diff's order.
fn accepted(status: &Value) -> Vec<u64> {
    status["hunks"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|hunk| hunk["accepted"].as_u64().expect("a count"))
        .collect()
}

#[test]
fn hunks_are_accepted_by_id_by_chapter_and_all_at_once() {
    let built = build_conformance();
    let repo = &built.root;
    let full = spec_dir().join("conformance/maps/full.json");
    ok(rw(repo).args(["map", "draft", SUBJECT, "--from"]).arg(&full));

    let empty = status(rw(repo).args(["brain", "status", SUBJECT, "--json"]));
    assert_eq!((&empty["reviewer"], &empty["accepted"]), (&json!("Ada"), &json!(0)));
    let totals: Vec<u64> = empty["hunks"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|hunk| hunk["total"].as_u64().expect("a count"))
        .collect();
    // In the diff's order: logo.bin, crlf.txt, docs/old.md, latin1.txt, the
    // file with the odd name, run.sh, two hunks of fetch.txt, the rename,
    // retry.txt, and the submodule.
    assert_eq!(totals, [1, 2, 3, 2, 2, 1, 2, 2, 2, 7, 1]);

    // By ID.
    let first = empty["hunks"][0]["id"].as_str().expect("an ID").to_owned();
    let now = status(rw(repo).args(["brain", "accept", SUBJECT, "--json", "--hunk", &first]));
    assert_eq!(accepted(&now), [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);

    // By sketch: "The call site" covers the first hunk of fetch.txt and retry.txt.
    let now = status(rw(repo).args([
        "brain",
        "accept",
        SUBJECT,
        "--json",
        "--chapter",
        "retry-call",
        "--scrutiny",
        "careful",
    ]));
    assert_eq!(accepted(&now), [1, 0, 0, 0, 0, 0, 2, 0, 0, 7, 0]);
    assert_eq!(now["hunks"][6]["scrutiny"], 3);
    // By chapter: "Retry logic" is both its sketches.
    let now = status(rw(repo).args(["brain", "accept", SUBJECT, "--json", "--chapter", "retry"]));
    assert_eq!(accepted(&now), [1, 0, 0, 0, 0, 0, 2, 2, 0, 7, 0]);
    // The hunks the map leaves unmapped.
    let now = status(rw(repo).args(["brain", "accept", SUBJECT, "--json", "--unmapped"]));
    assert_eq!(accepted(&now), [1, 0, 0, 0, 2, 0, 2, 2, 0, 7, 0]);

    // The status in words.
    let said = ok(rw(repo).args(["brain", "status", SUBJECT]));
    assert!(
        said.starts_with("spec-head (4b2939f) against its merge base 8d918a6, as read by Ada\n"),
        "{said}"
    );
    assert!(said.contains("Accepted at source: 14 of 25 (56%)"), "{said}");
    assert!(said.contains(&format!("read     {first}  1 of 1  `assets/logo.bin`")), "{said}");
    assert!(
        said.lines()
            .any(|line| line.starts_with("careful ")
                && line.contains("`src/fetch.txt`, lines 1 to 5")),
        "{said}"
    );
    assert!(
        said.lines()
            .any(|line| line.starts_with("unread  ")
                && line.contains("`run.sh`, mode 100644 to 100755")),
        "{said}"
    );

    // Everything, then forget one hunk: only forget removes an acceptance.
    let all = status(rw(repo).args(["brain", "accept", SUBJECT, "--json", "--all"]));
    assert_eq!((&all["accepted"], &all["total"]), (&json!(25), &json!(25)));
    let now = status(rw(repo).args(["brain", "forget", SUBJECT, "--json", "--hunk", &first]));
    assert_eq!(now["accepted"], 24);
    assert_eq!(accepted(&now)[0], 0);

    // Kept where the Bible says, under the reviewer's name, and nowhere else.
    assert!(repo.join(".git/rw/brains/Ada/branch-spec-head.json").is_file());
    let grace =
        status(rw(repo).env("RW_REVIEWER", "Grace").args(["brain", "status", SUBJECT, "--json"]));
    assert_eq!((&grace["reviewer"], &grace["accepted"]), (&json!("Grace"), &json!(0)));
}

#[test]
fn what_cannot_be_accepted_is_said_in_words() {
    let built = build_conformance();
    let repo = &built.root;
    let stranger = format!("h1_{}", "0".repeat(32));
    for (arguments, said) in [
        (&["brain", "accept", SUBJECT][..], "name what to accept or forget"),
        (&["brain", "accept", SUBJECT, "--hunk", "nonsense"], "is not a hunk ID"),
        (&["brain", "accept", SUBJECT, "--hunk", &stranger], "is not a hunk of this subject"),
        (
            &["brain", "forget", SUBJECT, "--chapter", "no-such-chapter"],
            "has no chapter with the id `no-such-chapter`",
        ),
        (&["brain", "status"], "the working tree has no map"),
        (&["brain", "accept", "--all"], "Record it with `rw snapshot`"),
    ] {
        let message = failure(rw(repo).args(arguments));
        assert!(message.contains(said), "{arguments:?}: {message}");
    }
    assert!(!repo.join(".git/rw/brains").exists(), "nothing was stored");
}

#[test]
fn the_reviewer_is_the_name_git_knows_when_none_is_set() {
    let built = build("subjects");
    let repo = built.root.join("work");
    support::git(&repo, &["config", "user.name", "Grace Hopper"]);
    let mut command = rw(&repo);
    command.env_remove("RW_REVIEWER");
    let now = status(command.args(["brain", "accept", "feature", "--all", "--json"]));
    assert_eq!(now["reviewer"], "Grace Hopper");
    assert_eq!(now["accepted"], now["total"]);
    assert!(repo.join(".git/rw/brains/Grace%20Hopper/branch-feature.json").is_file());
}

/// With the log on, accepting and forgetting are recorded as counts.
#[test]
fn accepting_is_logged_once_the_log_is_on() {
    let built = build_conformance();
    let repo = &built.root;
    ok(rw(repo).args(["brain", "accept", SUBJECT, "--all"]));
    assert!(!repo.join(".git/rw/log.jsonl").exists(), "the log is opt-in");

    ok(rw(repo).env("RW_LOG", "1").args(["brain", "forget", SUBJECT, "--all"]));
    ok(rw(repo).env("RW_LOG", "1").args([
        "brain",
        "accept",
        SUBJECT,
        "--all",
        "--scrutiny",
        "skim",
    ]));
    let log = std::fs::read_to_string(repo.join(".git/rw/log.jsonl")).expect("the log");
    let entries: Vec<Value> =
        log.lines().map(|line| serde_json::from_str(line).expect("JSON")).collect();
    assert_eq!(entries.len(), 2);
    assert_eq!(
        (&entries[0]["event"], &entries[0]["hunks"], &entries[0]["accepted"]),
        (&json!("brain.forget"), &json!(11), &json!(0))
    );
    assert_eq!(entries[0]["scrutiny"], Value::Null);
    assert_eq!(
        (&entries[1]["event"], &entries[1]["scrutiny"]),
        (&json!("brain.accept"), &json!(1))
    );
    assert_eq!((&entries[1]["accepted"], &entries[1]["total"]), (&json!(25), &json!(25)));
    // Counts only: no line of code is in the log.
    assert!(!log.contains("retry(") && !log.contains("fn fetch"));
}
