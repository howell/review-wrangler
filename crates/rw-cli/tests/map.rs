//! `rw map init`, `rw map validate` and `rw map cite`, run as the built
//! binary against the repository of the map conformance suite.
//!
//! Whether a map is valid is decided by `rw-map` and tested there, case by
//! case. These tests cover what the commands add: reading a subject and a
//! file, exit codes, what is printed, storing revisions, the log, and leaving
//! the rest of the repository alone.

#[path = "../../rw-core/tests/support/mod.rs"]
mod support;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};
use support::{Built, build_conformance, git, spec_dir};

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
        .env("GIT_CONFIG_NOSYSTEM", "1");
    command
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A command that must succeed. Returns what it printed.
fn ok(command: &mut Command) -> String {
    let output = command.output().expect("rw runs");
    assert!(output.status.success(), "rw failed: {}", text(&output.stderr));
    text(&output.stdout)
}

/// A command that must fail with exit code 1.
fn fails(command: &mut Command) -> Output {
    let output = command.output().expect("rw runs");
    assert_eq!(output.status.code(), Some(1), "expected rw to fail: {}", text(&output.stdout));
    output
}

/// The fully valid map of the conformance suite.
fn full_map() -> Value {
    let path = spec_dir().join("conformance/maps/full.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("the map")).expect("JSON")
}

/// A map written to a file beside the repository, not inside it.
fn map_file(built: &Built, name: &str, map: &Value) -> PathBuf {
    let path = built.root.parent().expect("the repository has a parent").join(name);
    let mut text = serde_json::to_string_pretty(map).expect("JSON");
    text.push('\n');
    std::fs::write(&path, text).expect("writable");
    path
}

/// What a command may not change: every ref, the index, HEAD and the config.
fn state_of(repo: &Path) -> Vec<(String, Vec<u8>)> {
    let mut state = vec![("refs".to_owned(), git(repo, &["for-each-ref"]).into_bytes())];
    for name in ["index", "HEAD", "config", "FETCH_HEAD", "packed-refs"] {
        let bytes = std::fs::read(repo.join(".git").join(name)).unwrap_or_default();
        state.push((name.to_owned(), bytes));
    }
    state.push(("status".to_owned(), git(repo, &["status", "--porcelain=v2"]).into_bytes()));
    state
}

#[test]
fn init_prints_a_starting_map_with_every_hunk_unmapped() {
    let built = build_conformance();
    let before = state_of(&built.root);
    let printed = ok(rw(&built.root).args(["map", "init", SUBJECT]));
    let map: Value = serde_json::from_str(&printed).expect("the starting map is JSON");
    assert_eq!(map["format"], "rw-map/0");
    assert_eq!(map["provenance"]["authors"], json!([{ "kind": "rw" }]));
    assert_eq!(map["root"]["children"], json!([]));
    assert_eq!(map["unmapped"].as_array().expect("a list").len(), 11);
    assert_eq!(map["subject"]["baseTree"], git(&built.root, &["rev-parse", "spec-base^{tree}"]));
    assert_eq!(map["subject"]["headTree"], git(&built.root, &["rev-parse", "spec-head^{tree}"]));
    // Its hunks are the subject's, in the subject's order.
    let hunks: Value =
        serde_json::from_str(&ok(rw(&built.root).args(["hunks", "--json", SUBJECT])))
            .expect("JSON");
    let ids: Vec<&Value> =
        hunks["hunks"].as_array().expect("a list").iter().map(|h| &h["id"]).collect();
    assert_eq!(map["unmapped"].as_array().expect("a list").iter().collect::<Vec<_>>(), ids);
    assert_eq!(state_of(&built.root), before, "rw map init changed the repository");
}

#[test]
fn a_first_draft_is_the_starting_map_with_its_editor_named() {
    let built = build_conformance();
    let file = built.root.parent().expect("a parent").join("draft.json");
    let output = rw(&built.root)
        .args(["map", "init", SUBJECT, "--output"])
        .arg(&file)
        .output()
        .expect("rw runs");
    assert!(output.status.success());
    assert!(output.stdout.is_empty(), "with --output nothing is printed");
    assert!(text(&output.stderr).contains("11 hunks, all unmapped"), "{}", text(&output.stderr));

    // Handed straight back, it is refused: nobody has put their name to it.
    let refused = fails(rw(&built.root).args(["map", "validate", SUBJECT, "--from"]).arg(&file));
    assert!(
        text(&refused.stdout).contains("rule 7 (last-author-is-rw)"),
        "{}",
        text(&refused.stdout)
    );

    let mut map: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("written")).expect("JSON");
    map["provenance"]["authors"]
        .as_array_mut()
        .expect("a list")
        .push(json!({ "kind": "person", "name": "Ada" }));
    std::fs::write(&file, map.to_string()).expect("writable");
    let report = ok(rw(&built.root).args(["map", "validate", SUBJECT, "--from"]).arg(&file));
    assert!(report.contains("is a valid map of spec-head"), "{report}");
    assert!(report.contains("Coverage: 11 hunks, 0 in chapters, 11 unmapped"), "{report}");
}

#[test]
fn validate_accepts_the_full_map_and_names_its_revision() {
    let built = build_conformance();
    let before = state_of(&built.root);
    let file = map_file(&built, "full.json", &full_map());

    let report = ok(rw(&built.root).args(["map", "validate", SUBJECT, "--from"]).arg(&file));
    assert!(report.contains("full.json is a valid map of spec-head"), "{report}");
    assert!(report.contains("Revision: m1_5e5494f8efe6be0ec477cd5b4a42bfae"), "{report}");
    assert!(report.contains("Coverage: 11 hunks, 10 in chapters, 1 unmapped"), "{report}");

    let json =
        ok(rw(&built.root).args(["map", "validate", SUBJECT, "--json", "--from"]).arg(&file));
    let report: Value = serde_json::from_str(&json).expect("the report is JSON");
    assert_eq!(report["valid"], true);
    assert_eq!(report["problems"], json!([]));
    assert_eq!(report["coverage"], json!({ "hunks": 11, "covered": 10, "unmapped": 1 }));
    assert_eq!(report["subject"]["head"]["name"], "spec-head");
    assert_eq!(state_of(&built.root), before, "rw map validate changed the repository");
}

#[test]
fn validate_reads_a_map_from_standard_input() {
    let built = build_conformance();
    let mut child = rw(&built.root)
        .args(["map", "validate", SUBJECT, "--from", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("rw starts");
    child
        .stdin
        .take()
        .expect("piped")
        .write_all(full_map().to_string().as_bytes())
        .expect("written");
    let output = child.wait_with_output().expect("rw exits");
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(text(&output.stdout).starts_with("the map on standard input is a valid map"));
}

/// The report for a map with several things wrong, as an agent reads it.
#[test]
fn validate_text_report_of_a_broken_map() {
    let built = build_conformance();
    let mut map = full_map();
    // A hunk left out, a quote that is not the file's text, a marker with no
    // citation, and a title a terminal must not obey.
    map["unmapped"] = json!([]);
    map["root"]["cites"][0]["quote"] = json!("let page = get(url)");
    map["root"]["children"][1]["body"][0] = json!({ "prose": "Files moved [[c3]]." });
    map["root"]["children"][2]["title"] =
        json!(format!("Housekeeping\u{1b}[2J\n{}", "x".repeat(80)));
    let file = map_file(&built, "broken.json", &map);

    let output = fails(rw(&built.root).args(["map", "validate", SUBJECT, "--from"]).arg(&file));
    assert!(output.stderr.is_empty(), "the report is the output: {}", text(&output.stderr));
    let report = text(&output.stdout);
    assert!(!report.contains('\u{1b}'), "an escape sequence reached the terminal");
    let scratch = file.parent().expect("a parent").display().to_string();
    insta::assert_snapshot!(report.replace(&scratch, "<scratch>"));

    let json =
        fails(rw(&built.root).args(["map", "validate", SUBJECT, "--json", "--from"]).arg(&file));
    let report: Value = serde_json::from_slice(&json.stdout).expect("the report is JSON");
    assert_eq!(report["valid"], false);
    let rules: Vec<u64> = report["problems"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|p| p["rule"].as_u64())
        .collect();
    assert_eq!(rules, [2, 3, 4]);
    // JSON carries the title as the map wrote it.
    assert!(report["warnings"][0]["message"].as_str().expect("text").contains("characters"));
}

#[test]
fn validate_checks_against_the_subject_rw_resolves_not_the_one_the_map_names() {
    let built = build_conformance();
    let file = map_file(&built, "full.json", &full_map());
    // The same map, held against the change the other way round.
    let output = fails(
        rw(&built.root).args(["map", "validate", "spec-head..spec-base", "--from"]).arg(&file),
    );
    let report = text(&output.stdout);
    assert!(report.contains("rule 2 (other-change)"), "{report}");
    assert!(report.contains("1 problem"), "{report}");
}

#[test]
fn validate_says_when_it_cannot_read_the_file() {
    let built = build_conformance();
    let output =
        fails(rw(&built.root).args(["map", "validate", SUBJECT, "--from", "no-such-map.json"]));
    assert!(output.stdout.is_empty());
    assert!(
        text(&output.stderr).contains("cannot read no-such-map.json"),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn cite_prints_citations_that_the_validator_accepts() {
    let built = build_conformance();
    let before = state_of(&built.root);
    let printed = ok(rw(&built.root).args([
        "map",
        "cite",
        "src/fetch.txt:2",
        "src/retry.txt:1-7",
        "crlf.txt:1-2",
        "--subject",
        SUBJECT,
    ]));
    let anchors: Vec<Value> = printed
        .lines()
        .map(|line| serde_json::from_str(line).expect("one citation to a line"))
        .collect();
    assert_eq!(anchors.len(), 3);
    let full = full_map();
    assert_eq!(anchors[0], full["root"]["cites"][0]);
    assert_eq!(anchors[1], full["root"]["children"][0]["cites"][0]);
    assert_eq!(anchors[2]["quote"], "first\r\nSECOND");

    let base = ok(rw(&built.root).args([
        "map",
        "cite",
        "docs/old.md:1-3",
        "--side",
        "base",
        "--subject",
        SUBJECT,
    ]));
    let anchor: Value = serde_json::from_str(base.trim()).expect("a citation");
    assert_eq!(anchor, full["root"]["children"][1]["cites"][0]);
    assert_eq!(state_of(&built.root), before, "rw map cite changed the repository");
}

#[test]
fn cite_says_what_cannot_be_cited_and_why() {
    let built = build_conformance();
    for (arguments, message) in [
        (&["docs/old.md:1"][..], "There is one at base: add --side base"),
        (&["src/retry.txt:1", "--side", "base"], "There is one at head: add --side head"),
        (&["src/missing.txt:1"], "there is no file `src/missing.txt` at head"),
        (&["src/retry.txt:7-9"], "`src/retry.txt` has 7 lines at head"),
        (&["assets/logo.bin:1"], "is a binary file at head"),
        (&["vendor/lib:1"], "is a submodule at head"),
        (&["src/retry.txt"], "is not `<file>:<line>` or `<file>:<first>-<last>`"),
        (&["src/retry.txt:0"], "is not `<file>:<line>`"),
        (&["src/retry.txt:5-2"], "is not `<file>:<line>`"),
    ] {
        let output =
            fails(rw(&built.root).args(["map", "cite", "--subject", SUBJECT]).args(arguments));
        assert!(output.stdout.is_empty(), "{arguments:?} printed a citation");
        assert!(text(&output.stderr).contains(message), "{arguments:?}: {}", text(&output.stderr));
    }
    // Several citations are all or nothing: one bad one prints none.
    let output = fails(rw(&built.root).args([
        "map",
        "cite",
        "src/fetch.txt:2",
        "src/missing.txt:1",
        "--subject",
        SUBJECT,
    ]));
    assert!(output.stdout.is_empty());
}

/// A map needs a head that stays put, so the working tree has none.
#[test]
fn the_working_tree_has_no_map() {
    let built = build_conformance();
    let file = map_file(&built, "full.json", &full_map());
    let file = file.to_str().expect("UTF-8");
    for arguments in [
        &["map", "init"][..],
        &["map", "validate", "--from", file],
        &["map", "cite", "README.md:1"],
    ] {
        let output = fails(rw(&built.root).args(arguments));
        assert!(output.stdout.is_empty());
        let message = text(&output.stderr);
        assert!(message.contains("the working tree has no map"), "{arguments:?}: {message}");
        assert!(message.contains("HEAD"), "it says what to name instead: {message}");
    }
    // A branch, a revision or HEAD has one.
    let printed = ok(rw(&built.root).args(["map", "init", "--rev", "HEAD", "--base", "spec-base"]));
    assert!(printed.contains("\"unmapped\""));
}

// --- Storing maps: rw map draft, show, log and export ------------------------

/// The lines of RW's log, as JSON. Empty when there is no log.
fn log_entries(repo: &Path) -> Vec<Value> {
    let Ok(text) = std::fs::read_to_string(repo.join(".git/rw/log.jsonl")) else {
        return Vec::new();
    };
    text.lines()
        .map(|line| serde_json::from_str(line).expect("each line of the log is JSON"))
        .collect()
}

/// The revisions `rw map log --json` lists, newest first.
fn revisions(repo: &Path) -> Vec<Value> {
    let listed: Value = serde_json::from_str(&ok(rw(repo).args(["map", "log", "--json", SUBJECT])))
        .expect("the log is JSON");
    listed["revisions"].as_array().expect("a list").clone()
}

/// A map goes from nothing, to a first draft, to a revision of it, and every
/// step of the way RW says which map is the map of the change.
#[test]
fn the_life_of_a_map() {
    let built = build_conformance();
    let repo = &built.root;
    let before = state_of(repo);
    assert!(revisions(repo).is_empty(), "RW holds no map yet");

    // Nobody has written one: RW shows its starting map, and keeps it.
    let shown = ok(rw(repo).args(["map", "show", SUBJECT]));
    assert!(shown.contains("This is the starting map"), "{shown}");
    assert!(shown.contains("Unmapped: 11 hunks"), "{shown}");
    let held = revisions(repo);
    assert_eq!(held.len(), 1);
    assert_eq!((&held[0]["canonical"], &held[0]["chapters"]), (&json!(true), &json!(0)));
    let starting = held[0]["revision"].as_str().expect("an ID").to_owned();

    // A first draft needs to name nothing: it replaces the starting map.
    let first = map_file(&built, "first.json", &full_map());
    let stored = ok(rw(repo).args(["map", "draft", SUBJECT, "--from"]).arg(&first));
    assert!(stored.contains("Stored as revision m1_5e5494f8efe6be0ec477cd5b4a42bfae"), "{stored}");
    let first_id = "m1_5e5494f8efe6be0ec477cd5b4a42bfae";

    // What RW shows is the file, byte for byte, ready to edit and hand back.
    let json = ok(rw(repo).args(["map", "show", "--json", SUBJECT]));
    assert!(
        json == std::fs::read_to_string(&first).expect("readable"),
        "the stored map differs from the file"
    );
    let shown = ok(rw(repo).args(["map", "show", SUBJECT]));
    assert!(shown.starts_with("Retry failed fetches\n"), "{shown}");
    assert!(shown.contains("by example-agent (example-model), Ada"), "{shown}");
    assert!(shown.contains("1.1. The call site"), "{shown}");
    assert!(shown.contains("Unmapped: 1 hunk"), "{shown}");

    // Handed over again, it is the same revision and nothing new is kept.
    let again = ok(rw(repo).args(["map", "draft", SUBJECT, "--from"]).arg(&first));
    assert!(again.contains("RW already holds this map"), "{again}");
    assert_eq!(revisions(repo).len(), 2);

    // An edit that does not say what it replaces is refused, and told how.
    let mut edited = full_map();
    edited["root"]["children"][2]["title"] = json!("Odds and ends");
    let unnamed = map_file(&built, "edited.json", &edited);
    let refused = fails(rw(repo).args(["map", "draft", SUBJECT, "--from"]).arg(&unnamed));
    let said = text(&refused.stdout);
    assert!(said.contains("rule 8 (replaces-nothing)"), "{said}");
    assert!(said.contains(&format!("set `provenance.replaces` to \"{first_id}\"")), "{said}");
    assert!(said.contains("Nothing was stored"), "{said}");
    assert_eq!(revisions(repo).len(), 2, "a refused draft is not kept");

    // Naming it makes the edit the map of the change.
    edited["provenance"]["replaces"] = json!(first_id);
    let named = map_file(&built, "edited.json", &edited);
    let report: Value = serde_json::from_str(&ok(rw(repo)
        .args(["map", "draft", SUBJECT, "--json", "--from"])
        .arg(&named)))
    .expect("the report is JSON");
    assert_eq!((&report["valid"], &report["stored"]), (&json!(true), &json!(true)));
    let second_id = report["revision"].as_str().expect("an ID").to_owned();

    // A draft made from the first revision is now out of date.
    let mut stale = full_map();
    stale["root"]["title"] = json!("Another edit of the first revision");
    stale["provenance"]["replaces"] = json!(first_id);
    let stale = map_file(&built, "stale.json", &stale);
    let refused = fails(rw(repo).args(["map", "draft", SUBJECT, "--from"]).arg(&stale));
    let said = text(&refused.stdout);
    assert!(said.contains("rule 8 (replaces-out-of-date)"), "{said}");
    assert!(said.contains(&second_id), "it names the revision to start from: {said}");
    // `rw map validate` says the same, and stores nothing either way.
    let refused = fails(rw(repo).args(["map", "validate", SUBJECT, "--from"]).arg(&stale));
    assert!(text(&refused.stdout).contains("rule 8 (replaces-out-of-date)"));

    // The log: the map's history, newest first, then the starting map.
    let held = revisions(repo);
    let listed: Vec<(&str, bool)> = held
        .iter()
        .map(|revision| {
            (revision["revision"].as_str().expect("an ID"), revision["canonical"] == true)
        })
        .collect();
    assert_eq!(listed, [(second_id.as_str(), true), (first_id, false), (starting.as_str(), false)]);
    assert_eq!(held[0]["replaces"], first_id);
    let lines = ok(rw(repo).args(["map", "log", SUBJECT]));
    assert_eq!(lines.lines().count(), 3);
    assert!(lines.lines().next().expect("a line").ends_with("(the map of this change)"), "{lines}");
    assert!(lines.lines().last().expect("a line").ends_with("(a starting map)"), "{lines}");

    // Earlier revisions are kept and can be read.
    let old = ok(rw(repo).args(["map", "show", SUBJECT, "--revision", first_id]));
    assert!(old.contains("3. Housekeeping"), "{old}");
    assert!(ok(rw(repo).args(["map", "show", SUBJECT])).contains("3. Odds and ends"));

    // With no file named, validate checks the map RW holds.
    let checked = ok(rw(repo).args(["map", "validate", SUBJECT]));
    assert!(checked.starts_with(&format!("revision {second_id} is a valid map")), "{checked}");

    // Starting again from scratch is flagged before the work is wasted.
    let output = rw(repo).args(["map", "init", SUBJECT]).output().expect("rw runs");
    assert!(
        text(&output.stderr).contains("this change already has a map"),
        "{}",
        text(&output.stderr)
    );

    // Everything RW wrote is under .git/rw. The log is off, so there is none.
    assert_eq!(state_of(repo), before, "storing maps changed the repository outside .git/rw");
    assert!(log_entries(repo).is_empty(), "the log is opt-in");
    let unknown =
        fails(rw(repo).args(["map", "show", SUBJECT, "--revision", &starting.replace('1', "2")]));
    assert!(
        text(&unknown.stderr).contains("RW holds no revision")
            || text(&unknown.stderr).contains("is not a map revision ID")
    );
}

/// A map is as deep as its change needs (D-19). The text numbers each
/// chapter within the one that holds it, and whatever takes a chapter takes
/// one at any level.
#[test]
fn a_map_three_levels_deep_is_shown_counted_accepted_and_commented_on() {
    let built = build_conformance();
    let repo = &built.root;
    let deep = spec_dir().join("conformance/maps/deep.json");
    let stored = ok(rw(repo).args(["map", "draft", SUBJECT, "--from"]).arg(&deep));
    assert!(stored.contains("Coverage: 11 hunks, 10 in chapters, 1 unmapped"), "{stored}");

    // Shown: 1, 1.1, 1.1.1, each a step further in, in map order.
    let shown = ok(rw(repo).args(["map", "show", SUBJECT]));
    let at = |wanted: &str| {
        shown
            .lines()
            .position(|line| line == wanted)
            .unwrap_or_else(|| panic!("no line {wanted:?} in\n{shown}"))
    };
    let headings = [
        "1. Retry logic (high risk)",
        "   1.1. The call site",
        "      1.1.1. The request",
        "      1.1.2. The helper",
        "   1.2. The limit",
        "2. Files moved and removed (low risk)",
    ];
    let places: Vec<usize> = headings.iter().map(|heading| at(heading)).collect();
    assert!(places.is_sorted(), "{places:?} in\n{shown}");
    // Only a leaf lists hunks: "The call site" holds chapters and none of its own.
    let call_site: Vec<&str> = shown.lines().skip(places[1]).take(places[2] - places[1]).collect();
    assert!(!call_site.iter().any(|line| line.contains("Covers")), "{call_site:?}");
    let request: Vec<&str> = shown.lines().skip(places[2]).take(places[3] - places[2]).collect();
    assert!(request.iter().any(|line| line.trim() == "Covers 1 hunk"), "{request:?}");

    // Counted: seven chapters, at three levels.
    assert_eq!(revisions(repo)[0]["chapters"], json!(7));

    // Accepted by a chapter at level 3, then by the one that holds it, then by the one above.
    let accepted =
        |chapter: &str| -> Vec<u64> {
            let status: Value = serde_json::from_str(&ok(rw(repo)
                .env("RW_REVIEWER", "Ada")
                .args(["brain", "accept", SUBJECT, "--json", "--chapter", chapter])))
            .expect("the status is JSON");
            status["hunks"]
                .as_array()
                .expect("a list")
                .iter()
                .map(|hunk| hunk["accepted"].as_u64().expect("a count"))
                .collect()
        };
    // In the diff's order, the two hunks of fetch.txt are the seventh and eighth, and retry.txt the tenth.
    assert_eq!(accepted("call-helper"), [0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0]);
    assert_eq!(accepted("retry-call"), [0, 0, 0, 0, 0, 0, 2, 0, 0, 7, 0]);
    assert_eq!(accepted("retry"), [0, 0, 0, 0, 0, 0, 2, 2, 0, 7, 0]);

    // Commented on at level 3.
    let comment = ok(rw(repo).env("RW_REVIEWER", "Ada").args([
        "comments",
        "add",
        SUBJECT,
        "--chapter",
        "call-helper",
        "--body",
        "Does it ever give up?",
    ]));
    assert!(comment.trim().starts_with("c_"), "{comment}");
}

/// A change with one purpose may be the overview alone (D-19): the root
/// covers the hunks itself, and is held to what a chapter is.
#[test]
fn a_map_may_be_the_overview_alone() {
    let built = build_conformance();
    let repo = &built.root;
    let starting = built.root.parent().expect("a parent").join("starting.json");
    ok(rw(repo).args(["map", "init", SUBJECT, "--output"]).arg(&starting));
    let mut map: Value =
        serde_json::from_str(&std::fs::read_to_string(&starting).expect("readable")).expect("JSON");
    map["root"]["title"] = json!("Retry failed fetches");
    map["root"]["covers"] = map["unmapped"].take();
    map["unmapped"] = json!([]);
    map["provenance"]["authors"]
        .as_array_mut()
        .expect("a list")
        .push(json!({"kind": "person", "name": "Ada"}));

    // With no citation it is refused, as a chapter would be.
    let bare = map_file(&built, "bare.json", &map);
    let refused = fails(rw(repo).args(["map", "validate", SUBJECT, "--from"]).arg(&bare));
    let said = text(&refused.stdout);
    assert!(said.contains("rule 4 (overview-without-citation), at /root/cites"), "{said}");

    let cite = ok(rw(repo).args(["map", "cite", "--subject", SUBJECT, "src/retry.txt:1-3"]));
    map["root"]["cites"] = json!([serde_json::from_str::<Value>(&cite).expect("a citation")]);
    map["root"]["body"] = json!([{ "prose": "A fetch is tried until it answers [[c1]]." }]);
    let alone = map_file(&built, "alone.json", &map);
    let stored = ok(rw(repo).args(["map", "draft", SUBJECT, "--from"]).arg(&alone));
    assert!(stored.contains("Coverage: 11 hunks, 11 in chapters, 0 unmapped"), "{stored}");
    assert_eq!(revisions(repo)[0]["chapters"], json!(0));

    // Shown: the overview's words, then the hunks it covers, and no chapter.
    let shown = ok(rw(repo).args(["map", "show", SUBJECT]));
    assert!(
        shown.contains("  A fetch is tried until it answers [[c1]].\n  Covers 11 hunks\n"),
        "{shown}"
    );
    assert!(!shown.contains("\n1. "), "{shown}");
    assert!(shown.ends_with("Unmapped: nothing\n"), "{shown}");
}

#[test]
fn a_draft_that_breaks_a_rule_is_not_stored() {
    let built = build_conformance();
    let mut map = full_map();
    map["unmapped"] = json!([]);
    let file = map_file(&built, "broken.json", &map);
    let output = fails(rw(&built.root).args(["map", "draft", SUBJECT, "--from"]).arg(&file));
    let said = text(&output.stdout);
    assert!(said.contains("rule 2 (hunk-not-placed)"), "{said}");
    assert!(said.contains("Nothing was stored"), "{said}");
    assert!(revisions(&built.root).is_empty());
    // And a file that cannot be read stores nothing and says so.
    let output =
        fails(rw(&built.root).args(["map", "draft", SUBJECT, "--from", "no-such-map.json"]));
    assert!(text(&output.stderr).contains("cannot read no-such-map.json"));
}

/// A map leaves this machine without the data of its private snippets, and
/// with the same revision ID.
#[test]
fn export_takes_out_the_data_of_private_snippets() {
    let built = build_conformance();
    let repo = &built.root;
    let file = map_file(&built, "full.json", &full_map());
    ok(rw(repo).args(["map", "draft", SUBJECT, "--from"]).arg(&file));

    let exported: Value =
        serde_json::from_str(&ok(rw(repo).args(["map", "export", SUBJECT]))).expect("JSON");
    let private = &exported["root"]["children"][1]["body"][1]["snippet"];
    assert_eq!(private["visibility"], "private");
    assert!(private.get("data").is_none(), "private data left the machine");
    assert_eq!(private["fallback"]["text"], "LIN-123: Fetches should retry");
    assert_eq!(private["source"]["ref"], "LIN-123");
    let shareable = &exported["root"]["children"][0]["children"][0]["body"][1]["snippet"];
    assert_eq!(shareable["data"]["text"], "fetch(\"https://example.com\")");

    // What was exported is the same revision, and a valid map of the change.
    let out = built.root.parent().expect("a parent").join("exported.json");
    let output =
        rw(repo).args(["map", "export", SUBJECT, "--output"]).arg(&out).output().expect("rw runs");
    assert!(output.status.success() && output.stdout.is_empty());
    let report: Value = serde_json::from_str(&ok(rw(repo)
        .args(["map", "validate", SUBJECT, "--json", "--from"])
        .arg(&out)))
    .expect("JSON");
    assert_eq!(report["valid"], true);
    assert_eq!(report["revision"], "m1_5e5494f8efe6be0ec477cd5b4a42bfae");
}

/// The log is opt-in. When it is on, every draft is recorded with whether it
/// passed, which is what gate D1 counts.
#[test]
fn the_log_records_every_draft_once_it_is_turned_on() {
    let built = build_conformance();
    let repo = &built.root;
    let good = map_file(&built, "full.json", &full_map());
    let mut broken = full_map();
    broken["root"]["cites"][0]["quote"] = json!("not the text");
    let bad = map_file(&built, "broken.json", &broken);

    // Off by default: nothing is written, whatever happens.
    fails(rw(repo).args(["map", "draft", SUBJECT, "--from"]).arg(&bad));
    assert!(log_entries(repo).is_empty());

    fails(rw(repo).env("RW_LOG", "1").args(["map", "draft", SUBJECT, "--from"]).arg(&bad));
    ok(rw(repo).env("RW_LOG", "1").args(["map", "draft", SUBJECT, "--from"]).arg(&good));
    // Checking is not drafting, and is not counted.
    ok(rw(repo).env("RW_LOG", "1").args(["map", "validate", SUBJECT, "--from"]).arg(&good));

    let entries = log_entries(repo);
    assert_eq!(entries.len(), 2, "{entries:?}");
    for entry in &entries {
        assert_eq!(entry["event"], "map.draft");
        assert!(entry["at"].as_str().expect("a time").ends_with('Z'));
        assert_eq!(entry["rw"], env!("CARGO_PKG_VERSION"));
        assert_eq!(entry["subject"]["head"]["name"], "spec-head");
        assert_eq!(entry["authors"][0]["kind"], "agent");
    }
    assert_eq!((&entries[0]["valid"], &entries[0]["stored"]), (&json!(false), &json!(false)));
    assert_eq!(entries[0]["problems"], json!([{ "rule": 3, "code": "other-text" }]));
    assert_eq!((&entries[1]["valid"], &entries[1]["stored"]), (&json!(true), &json!(true)));
    assert_eq!(entries[1]["revision"], "m1_5e5494f8efe6be0ec477cd5b4a42bfae");
    assert_eq!(entries[1]["coverage"], json!({ "hunks": 11, "covered": 10, "unmapped": 1 }));
    // The log holds what happened, never the map's own words.
    let log = std::fs::read_to_string(repo.join(".git/rw/log.jsonl")).expect("the log");
    assert!(!log.contains("Retry failed fetches") && !log.contains("not the text"));
}

/// A note is written whether or not the log is on: asking is opting in.
#[test]
fn note_writes_a_line_to_the_log() {
    let built = build_conformance();
    let repo = &built.root;
    let before = state_of(repo);
    let output = rw(repo)
        .args(["note", "  the citation error did not say which file  "])
        .output()
        .expect("rw runs");
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(output.stdout.is_empty());
    assert!(text(&output.stderr).contains("Nothing was sent anywhere"), "{}", text(&output.stderr));

    let entries = log_entries(repo);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["event"], "note");
    assert_eq!(entries[0]["text"], "the citation error did not say which file");
    assert_eq!(entries[0]["branch"], "main");
    assert_eq!(entries[0]["commit"], git(repo, &["rev-parse", "HEAD"]));
    assert_eq!(state_of(repo), before, "a note changed the repository outside .git/rw");

    let empty = fails(rw(repo).args(["note", "   "]));
    assert!(text(&empty.stderr).contains("the note is empty"));
    assert_eq!(log_entries(repo).len(), 1);
}
