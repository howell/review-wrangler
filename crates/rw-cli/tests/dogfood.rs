//! The pieces of dogfooding that are not RW itself: the draft-map skill an
//! agent follows, and the script that counts gate D1 from the log (the
//! Bible: M1 exit, and Dogfooding).

#[path = "../../rw-core/tests/support/mod.rs"]
mod support;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use support::{build_conformance, git, spec_dir};

const SUBJECT: &str = "spec-base..spec-head";

fn repository_root() -> PathBuf {
    spec_dir().join("..")
}

/// `rw`, cut off from this machine's own configuration, with the log on.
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
        .env("RW_LOG", "1")
        .env("RW_REVIEWER", "Ada");
    command
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn ok(command: &mut Command) -> String {
    let output = command.output().expect("the command runs");
    assert!(output.status.success(), "failed: {}{}", text(&output.stdout), text(&output.stderr));
    text(&output.stdout)
}

/// The words of every `rw …` command the skill names, in code spans and in
/// its code blocks.
fn commands_the_skill_names() -> Vec<Vec<String>> {
    let skill = std::fs::read_to_string(repository_root().join("skills/rw-draft-map/SKILL.md"))
        .expect("the skill");
    let mut found = Vec::new();
    for span in skill.split('`').skip(1).step_by(2) {
        if let Some(rest) = span.strip_prefix("rw ") {
            found.push(rest.split_whitespace().map(str::to_owned).collect());
        }
    }
    found
}

/// Every command and flag the skill tells an agent to use exists. A skill
/// that names a command RW no longer has would fail every draft.
#[test]
fn the_skill_names_only_commands_and_flags_rw_has() {
    let commands = commands_the_skill_names();
    assert!(commands.len() >= 12, "the skill's commands were found: {commands:?}");
    let scratch = tempfile::tempdir().expect("a temporary directory");
    for words in commands {
        // The subcommand path is the leading words that are not flags, subjects or placeholders.
        let path: Vec<&str> = words
            .iter()
            .map(String::as_str)
            .take_while(|word| word.chars().all(|c| c.is_ascii_lowercase()) && *word != "snapshot")
            .collect();
        let path = if words.first().map(String::as_str) == Some("snapshot") {
            vec!["snapshot"]
        } else {
            path
        };
        assert!(!path.is_empty(), "no command in `rw {}`", words.join(" "));
        let help = Command::new(env!("CARGO_BIN_EXE_rw"))
            .current_dir(scratch.path())
            .args(&path)
            .arg("--help")
            .output()
            .expect("rw runs");
        assert!(
            help.status.success(),
            "the skill names `rw {}`, which rw does not have",
            path.join(" ")
        );
        let help = text(&help.stdout);
        for flag in words.iter().filter(|word| word.starts_with("--")) {
            assert!(
                help.contains(flag.as_str()),
                "`rw {}` has no {flag}, which the skill uses",
                path.join(" ")
            );
        }
    }
}

/// The skill's steps, followed to the letter with nothing typed by hand,
/// give a map that passes the first time it is checked.
#[test]
fn the_skills_steps_give_a_map_that_passes_first_time() {
    let built = build_conformance();
    let repo = &built.root;
    let file = repo.parent().expect("a parent").join("map.json");

    // Step 1: the starting map, written outside the working tree.
    ok(rw(repo).args(["map", "init", SUBJECT, "--output"]).arg(&file));
    let mut map: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("written")).expect("JSON");
    // Steps 4 and 5: one chapter that covers everything, with a citation `rw map cite` printed.
    let cited = ok(rw(repo).args(["map", "cite", "--subject", SUBJECT, "src/retry.txt:1-7"]));
    let earlier = ok(rw(repo).args([
        "map",
        "cite",
        "--subject",
        SUBJECT,
        "src/fetch.txt:2",
        "--side",
        "base",
    ]));
    let citation = |line: &str| {
        serde_json::from_str::<Value>(line.trim()).expect("a citation is one line of JSON")
    };
    let hunks = map["unmapped"].take();
    map["unmapped"] = json!([]);
    map["root"]["title"] = json!("Retry failed fetches");
    map["root"]["body"] =
        json!([{ "prose": "A fetch is now tried three times before it fails [[c1]]." }]);
    map["root"]["cites"] = json!([citation(&cited)]);
    map["root"]["children"] = json!([{
        "id": "retry", "level": 1, "kind": "chapter", "title": "Retry logic", "risk": "high",
        "body": [{ "prose": "Fetching goes through `retry` [[c1]]. Before, it asked once [[c2]]." }],
        "cites": [citation(&cited), citation(&earlier)],
        "covers": hunks,
        "children": []
    }]);
    // Step 6: the agent adds itself after RW, and removes nothing.
    map["provenance"]["authors"]
        .as_array_mut()
        .expect("a list")
        .push(json!({ "kind": "agent", "model": "example-model", "name": "example-agent" }));
    std::fs::write(&file, serde_json::to_string_pretty(&map).expect("JSON")).expect("writable");

    // Steps 7 and 8: valid at the first check, and stored.
    let checked = ok(rw(repo).args(["map", "validate", SUBJECT, "--from"]).arg(&file));
    assert!(checked.contains("is a valid map"), "{checked}");
    let stored = ok(rw(repo).args(["map", "draft", SUBJECT, "--from"]).arg(&file));
    assert!(stored.contains("Stored as revision"), "{stored}");
    assert!(stored.contains("Coverage: 11 hunks, 11 in chapters, 0 unmapped"), "{stored}");
}

/// Runs the gate script on a log and returns what it prints.
fn gate_of(log: &Path) -> String {
    let script = repository_root().join("scripts/gate-d1.mjs");
    ok(Command::new("node").arg(script).arg(log))
}

/// Runs the gate script on a repository's log and returns what it prints.
fn gate(repo: &Path) -> String {
    gate_of(&repo.join(".git/rw/log.jsonl"))
}

/// Starts `rw review` on a subject and stops it once it has said where it
/// listens. By then it has logged that the review was opened.
fn open_review(repo: &Path, subject: &str) {
    let mut review = rw(repo)
        .args(["review", "--no-open", subject])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("rw starts");
    let mut link = String::new();
    BufReader::new(review.stdout.take().expect("piped"))
        .read_line(&mut link)
        .expect("rw prints its link");
    let _ = review.kill();
    let _ = review.wait();
}

/// The starting map of a subject with an agent named as its author, which is
/// the least an agent can hand to `rw map draft` and have stored.
fn starting_map_by_an_agent(repo: &Path, subject: &str, name: &str) -> (PathBuf, Value) {
    let file = repo.parent().expect("a parent").join(name);
    ok(rw(repo).args(["map", "init", subject, "--output"]).arg(&file));
    let mut map: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("the map")).expect("JSON");
    map["provenance"]["authors"]
        .as_array_mut()
        .expect("a list")
        .push(json!({ "kind": "agent", "model": "example-model", "name": "example-agent" }));
    std::fs::write(&file, map.to_string()).expect("writable");
    (file, map)
}

/// One change taken through the D1 loop: a draft that fails, a draft that
/// passes, a review, and every line accepted. The script reads it back from
/// the log.
#[test]
fn the_gate_script_counts_drafts_and_reviews_from_the_log() {
    let built = build_conformance();
    let repo = &built.root;
    let full = spec_dir().join("conformance/maps/full.json");
    // The agent-only version of the full map: the conformance map names a person too.
    let mut agent_only: Value =
        serde_json::from_str(&std::fs::read_to_string(&full).expect("the map")).expect("JSON");
    agent_only["provenance"]["authors"] =
        json!([{ "kind": "agent", "model": "example-model", "name": "example-agent" }]);
    let good = repo.parent().expect("a parent").join("good.json");
    std::fs::write(&good, agent_only.to_string()).expect("writable");
    let mut broken = agent_only.clone();
    broken["unmapped"] = json!([]);
    let bad = repo.parent().expect("a parent").join("bad.json");
    std::fs::write(&bad, broken.to_string()).expect("writable");

    // One failed draft, then one that passes.
    assert!(
        !rw(repo)
            .args(["map", "draft", SUBJECT, "--from"])
            .arg(&bad)
            .output()
            .expect("rw runs")
            .status
            .success()
    );
    ok(rw(repo).args(["map", "draft", SUBJECT, "--from"]).arg(&good));
    let said = gate(repo);
    assert!(
        said.contains("spec-head (4b2939f)  draft passed after 1 retry  not opened in rw review"),
        "{said}"
    );
    assert!(said.contains("reviewed in RW, every line accepted: 0"), "{said}");
    assert!(said.contains("draft passed within 2 retries, no hand edits: 1"), "{said}");

    // The review: opened, then everything accepted.
    open_review(repo, SUBJECT);
    ok(rw(repo).args(["brain", "accept", SUBJECT, "--all"]));
    ok(rw(repo).args(["note", "the report did not name the file"]));

    let said = gate(repo);
    assert!(said.contains("draft passed after 1 retry  accepted 25 of 25"), "{said}");
    assert!(said.contains("Of the last 1 change with a draft map:"), "{said}");
    assert!(said.contains("reviewed in RW, every line accepted: 1"), "{said}");
    assert!(said.contains("It is not met yet"), "one change is not ten: {said}");

    // A hand edit is counted against the draft, as the gate says.
    let mut edited: Value =
        serde_json::from_str(&std::fs::read_to_string(&full).expect("the map")).expect("JSON");
    edited["provenance"]["replaces"] = json!(
        ok(rw(repo).args(["map", "log", SUBJECT])).split_whitespace().next().expect("a revision")
    );
    let by_hand = repo.parent().expect("a parent").join("edited.json");
    std::fs::write(&by_hand, edited.to_string()).expect("writable");
    ok(rw(repo).args(["map", "draft", SUBJECT, "--from"]).arg(&by_hand));
    let said = gate(repo);
    assert!(said.contains("draft passed after 1 retry, edited by hand"), "{said}");
    assert!(said.contains("draft passed within 2 retries, no hand edits: 0"), "{said}");
}

/// A branch that is drafted again after more commits, or folded into
/// another, leaves a draft behind that nobody was asked to review as it
/// stood. The script lists it and does not count it. A change stacked on
/// another, and a change somebody opened, are counted as before.
#[test]
fn the_gate_script_leaves_out_a_draft_replaced_before_anyone_opened_it() {
    let built = build_conformance();
    let repo = &built.root;
    let scratch = repo.parent().expect("a parent");

    // The first change: a draft that is refused, since it accounts for no
    // hunk, and then one that is stored. Nobody opens it.
    let (first, map) = starting_map_by_an_agent(repo, SUBJECT, "first.json");
    let mut broken = map;
    broken["unmapped"] = json!([]);
    let bad = scratch.join("bad.json");
    std::fs::write(&bad, broken.to_string()).expect("writable");
    assert!(
        !rw(repo)
            .args(["map", "draft", SUBJECT, "--from"])
            .arg(&bad)
            .output()
            .expect("rw runs")
            .status
            .success()
    );
    ok(rw(repo).args(["map", "draft", SUBJECT, "--from"]).arg(&first));

    // One more commit on top of it.
    git(repo, &["checkout", "-q", "-b", "more", "spec-head"]);
    std::fs::write(repo.join("more.txt"), "one more line\n").expect("writable");
    git(repo, &["add", "more.txt"]);
    git(repo, &["commit", "-q", "-m", "One more commit"]);
    let more = git(repo, &["rev-parse", "--short=7", "more"]);

    // A change stacked on the first starts where the first ends. It does not
    // replace it.
    let stacked = "spec-head..more";
    let (file, _) = starting_map_by_an_agent(repo, stacked, "stacked.json");
    ok(rw(repo).args(["map", "draft", stacked, "--from"]).arg(&file));
    let said = gate(repo);
    assert!(!said.contains("replaced by"), "{said}");
    assert!(said.contains("Of the last 2 changes with a draft map:"), "{said}");
    // Somebody opens the stacked change.
    open_review(repo, stacked);

    // The first change again, with the new commit: it holds every commit of
    // the first, and of the stacked one.
    let whole = "spec-base..more";
    let (file, _) = starting_map_by_an_agent(repo, whole, "whole.json");
    ok(rw(repo).args(["map", "draft", whole, "--from"]).arg(&file));
    let said = gate(repo);
    // The first is listed, and not counted.
    assert!(
        said.contains(&format!(
            "spec-head (4b2939f)  replaced by more ({more}) before it was opened: not counted"
        )),
        "{said}"
    );
    // The stacked one was opened, so it is counted though the whole holds it.
    assert!(
        said.contains(&format!("more ({more})  draft passed first time  opened, nothing accepted")),
        "{said}"
    );
    // The try the first change's draft took is counted with what replaced it.
    assert!(
        said.contains(&format!(
            "more ({more})  draft passed after 1 retry  not opened in rw review"
        )),
        "{said}"
    );
    assert!(said.contains("Of the last 2 changes with a draft map:"), "{said}");
    assert!(said.contains("draft passed within 2 retries, no hand edits: 2"), "{said}");

    // A log copied away from its repository: git has no answer, so nothing
    // is taken to be replaced.
    let copy = scratch.join("copied/rw/log.jsonl");
    std::fs::create_dir_all(copy.parent().expect("a parent")).expect("writable");
    std::fs::copy(repo.join(".git/rw/log.jsonl"), &copy).expect("copied");
    let said = gate_of(&copy);
    assert!(!said.contains("replaced by"), "{said}");
    assert!(said.contains("Of the last 3 changes with a draft map:"), "{said}");
}

#[test]
fn the_gate_script_says_when_there_is_no_log() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let output = Command::new("node")
        .arg(repository_root().join("scripts/gate-d1.mjs"))
        .arg(scratch.path().join("no-log.jsonl"))
        .output()
        .expect("node runs");
    assert_eq!(output.status.code(), Some(1));
    assert!(
        text(&output.stderr).contains("RW keeps one only when it is turned on"),
        "{}",
        text(&output.stderr)
    );
}
