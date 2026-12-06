//! `rw comments`: a reviewer's comments on a subject, from the shell, and the
//! markdown that carries them to the author's agent.

#[path = "../../rw-core/tests/support/mod.rs"]
mod support;

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use support::{build_conformance, git, spec_dir};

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

fn failure(command: &mut Command) -> String {
    let output = command.output().expect("rw runs");
    assert_eq!(output.status.code(), Some(1), "expected rw to fail");
    assert!(output.stdout.is_empty());
    text(&output.stderr)
}

/// Adds a comment and returns its ID, which is all the command prints.
fn add(repo: &Path, subject: &str, arguments: &[&str]) -> String {
    ok(rw(repo).args(["comments", "add", subject]).args(arguments)).trim().to_owned()
}

fn listed(repo: &Path, subject: &str, all: bool) -> Vec<Value> {
    let mut command = rw(repo);
    command.args(["comments", "list", subject, "--json"]);
    if all {
        command.arg("--all");
    }
    let comments: Value = serde_json::from_str(&ok(&mut command)).expect("JSON");
    comments["comments"].as_array().expect("a list").clone()
}

/// The export with what differs from run to run taken out: IDs carry the time.
fn stable(markdown: &str, ids: &[&str]) -> String {
    let mut out = markdown.to_owned();
    for (index, id) in ids.iter().enumerate() {
        out = out.replace(id, &format!("<comment {}>", index + 1));
    }
    out
}

#[test]
fn comments_are_written_answered_resolved_and_exported() {
    let built = build_conformance();
    let repo = &built.root;
    ok(rw(repo)
        .args(["map", "draft", SUBJECT, "--from"])
        .arg(spec_dir().join("conformance/maps/full.json")));
    assert!(listed(repo, SUBJECT, true).is_empty());

    // About lines after the change, lines before it, and a chapter of the map.
    let on_head =
        add(repo, SUBJECT, &["--at", "src/fetch.txt:2", "--body", "Why three? Make it a setting."]);
    let on_base = add(
        repo,
        SUBJECT,
        &[
            "--at",
            "docs/old.md:1-3",
            "--side",
            "base",
            "--body",
            "Were these notes moved anywhere?",
        ],
    );
    let on_chapter = add(
        repo,
        SUBJECT,
        &["--chapter", "retry", "--body", "Say what happens when every try fails."],
    );
    assert!(on_head.starts_with("c_") && on_head.len() == 18, "{on_head}");

    // A longer comment comes from standard input.
    let mut child = rw(repo)
        .args(["comments", "reply", &on_head, SUBJECT, "--body", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("rw starts");
    child
        .stdin
        .take()
        .expect("piped")
        .write_all(b"Agreed.\nMoving it to `limits`.\n")
        .expect("written");
    let reply = text(&child.wait_with_output().expect("rw exits").stdout).trim().to_owned();
    ok(rw(repo).args([
        "comments",
        "edit",
        &on_base,
        SUBJECT,
        "--body",
        "Were these notes moved somewhere?",
    ]));

    let comments = listed(repo, SUBJECT, false);
    let ids: Vec<&str> =
        comments.iter().map(|placed| placed["comment"]["id"].as_str().expect("an ID")).collect();
    assert_eq!(ids.len(), 4);
    assert_eq!(
        ids[ids.iter().position(|id| *id == reply).expect("listed") - 1],
        on_head,
        "a reply follows what it answers"
    );
    let comment = |id: &str| {
        comments.iter().find(|placed| placed["comment"]["id"] == id).expect("listed")["comment"]
            .clone()
    };
    assert_eq!(comment(&on_head)["anchors"][0]["quote"], "    let page = retry(3, || get(url))");
    assert_eq!(comment(&on_base)["anchors"][0]["side"], "base");
    assert_eq!(comment(&on_base)["body"], "Were these notes moved somewhere?");
    assert_eq!(comment(&on_chapter)["anchors"][0]["map"], "m1_5e5494f8efe6be0ec477cd5b4a42bfae");
    assert_eq!(
        (&comment(&reply)["replyTo"], &comment(&reply)["body"]),
        (&json!(on_head), &json!("Agreed.\nMoving it to `limits`."))
    );
    assert!(
        comments
            .iter()
            .all(|placed| placed["placed"] == true && placed["comment"]["author"] == "Ada")
    );

    // In words.
    let said = ok(rw(repo).args(["comments", "list", SUBJECT]));
    assert!(said.contains(&format!("{on_head}  src/fetch.txt:2 at head  by Ada")), "{said}");
    assert!(said.contains(&format!("    {reply}  a reply  by Ada")), "{said}");
    assert!(said.contains(&format!("{on_chapter}  chapter retry  by Ada")), "{said}");

    // The markdown an agent is handed: every open comment, with the code it is about.
    let order = [on_head.as_str(), reply.as_str(), on_base.as_str(), on_chapter.as_str()];
    insta::assert_snapshot!(stable(
        &ok(rw(repo).args(["comments", "export", SUBJECT, "--format", "md"])),
        &order
    ));

    // A resolved comment leaves the list and the export, and comes back with --all.
    ok(rw(repo).args(["comments", "resolve", &on_head, SUBJECT]));
    assert_eq!(listed(repo, SUBJECT, false).len(), 2, "the comment and its reply are gone");
    assert_eq!(listed(repo, SUBJECT, true).len(), 4);
    let export = ok(rw(repo).args(["comments", "export", SUBJECT]));
    assert!(!export.contains("Why three?") && export.contains("2 comments to answer"), "{export}");
    assert!(ok(rw(repo).args(["comments", "export", SUBJECT, "--all"])).contains("Resolved."));
    ok(rw(repo).args(["comments", "resolve", &on_head, SUBJECT, "--reopen"]));
    assert_eq!(listed(repo, SUBJECT, false).len(), 4);

    // Kept where the Bible says, one file to a comment.
    assert!(repo.join(format!(".git/rw/comments/branch-spec-head/{on_head}.json")).is_file());
}

/// A comment is never dropped. When the lines it was written about change,
/// it is still listed and still exported, and says it is about an earlier
/// revision.
#[test]
fn a_comment_outlives_the_lines_it_was_written_about() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let repo = scratch.path().canonicalize().expect("exists").join("fetcher");
    std::fs::create_dir_all(&repo).expect("creatable");
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    std::fs::write(repo.join("fetch.txt"), "one\ntwo\nthree\n").expect("writable");
    git(&repo, &["add", "--all"]);
    git(&repo, &["commit", "--quiet", "-m", "base"]);
    git(&repo, &["checkout", "--quiet", "-b", "feature"]);
    std::fs::write(repo.join("fetch.txt"), "one\ntwo, changed\nthree\n").expect("writable");
    std::fs::write(repo.join("other.txt"), "untouched later\n").expect("writable");
    git(&repo, &["add", "--all"]);
    git(&repo, &["commit", "--quiet", "-m", "the change"]);

    let on_change = add(&repo, "feature", &["--at", "fetch.txt:2", "--body", "Changed how?"]);
    let elsewhere = add(&repo, "feature", &["--at", "other.txt:1", "--body", "Is this needed?"]);

    // The author answers with a new commit that rewrites the commented line.
    std::fs::write(repo.join("fetch.txt"), "one\ntwo, changed for the better\nthree\n")
        .expect("writable");
    git(&repo, &["add", "--all"]);
    git(&repo, &["commit", "--quiet", "-m", "an answer"]);

    let comments = listed(&repo, "feature", false);
    let placed = |id: &str| {
        comments.iter().find(|placed| placed["comment"]["id"] == id).expect("still listed")["placed"].clone()
    };
    assert_eq!(placed(&on_change), false, "its lines are no longer that file's lines");
    assert_eq!(placed(&elsewhere), true, "a comment on an untouched file stays where it was");

    let said = ok(rw(&repo).args(["comments", "list", "feature"]));
    assert!(
        said.contains(&format!("{on_change}  fetch.txt:2 at head  by Ada"))
            && said.contains("about an earlier revision"),
        "{said}"
    );
    let export = ok(rw(&repo).args(["comments", "export", "feature"]));
    assert!(export.contains("This was written about an earlier revision"), "{export}");
    // The code as it was when the comment was written is still what is quoted.
    assert!(export.contains("```\ntwo, changed\n```"), "{export}");
}

#[test]
fn what_cannot_be_commented_on_is_said_in_words() {
    let built = build_conformance();
    let repo = &built.root;
    for (arguments, said) in [
        (&["comments", "add", SUBJECT, "--body", "x"][..], "say what the comment is about"),
        (
            &["comments", "add", SUBJECT, "--at", "src/missing.txt:1", "--body", "x"],
            "there is no file `src/missing.txt` at head",
        ),
        (
            &["comments", "add", SUBJECT, "--at", "src/fetch.txt:99", "--body", "x"],
            "has 27 lines at head",
        ),
        (
            &["comments", "add", SUBJECT, "--at", "assets/logo.bin:1", "--body", "x"],
            "is a binary file",
        ),
        (
            &["comments", "add", SUBJECT, "--chapter", "nowhere", "--body", "x"],
            "has no chapter with the id `nowhere`",
        ),
        (
            &["comments", "add", SUBJECT, "--at", "src/fetch.txt:2", "--body", "  "],
            "the comment is empty",
        ),
        (
            &["comments", "reply", "c_0000000000000000", SUBJECT, "--body", "x"],
            "there is no comment `c_0000000000000000`",
        ),
        (&["comments", "resolve", "../../../HEAD", SUBJECT], "there is no comment"),
        (&["comments", "list"], "the working tree has no map"),
        (
            &["comments", "add", "--at", "README.md:1", "--body", "x"],
            "Record it with `rw snapshot`",
        ),
    ] {
        let message = failure(rw(repo).args(arguments));
        assert!(message.contains(said), "{arguments:?}: {message}");
    }
    assert!(!repo.join(".git/rw/comments").exists(), "nothing was stored");
}

/// With the log on, what happened to a comment is recorded, never what it says.
#[test]
fn comments_are_logged_as_events_not_as_text() {
    let built = build_conformance();
    let repo = &built.root;
    let quiet = add(repo, SUBJECT, &["--at", "src/fetch.txt:2", "--body", "a secret thought"]);
    assert!(!repo.join(".git/rw/log.jsonl").exists(), "the log is opt-in");

    let logged = |arguments: &[&str]| ok(rw(repo).env("RW_LOG", "1").args(arguments));
    logged(&["comments", "reply", &quiet, SUBJECT, "--body", "another secret thought"]);
    logged(&["comments", "resolve", &quiet, SUBJECT]);
    let log = std::fs::read_to_string(repo.join(".git/rw/log.jsonl")).expect("the log");
    let entries: Vec<Value> =
        log.lines().map(|line| serde_json::from_str(line).expect("JSON")).collect();
    let events: Vec<(&str, &str)> = entries
        .iter()
        .map(|entry| {
            (entry["event"].as_str().expect("an event"), entry["about"].as_str().expect("what"))
        })
        .collect();
    assert_eq!(events, [("comment.reply", "reply"), ("comment.resolve", "code")]);
    assert!(!log.contains("secret"), "the log holds a comment's words");
}
