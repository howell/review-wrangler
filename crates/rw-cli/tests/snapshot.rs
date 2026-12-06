//! `rw snapshot`: the working tree recorded as a commit under
//! `refs/rw/snapshots/`, to be reviewed with a map before it is committed.
//!
//! What a snapshot subject compares, in the states a repository gets into,
//! is in the table in `states.rs`. These tests cover the command itself: what
//! it records, what it prints, and what it leaves alone.

#[path = "../../rw-core/tests/support/mod.rs"]
mod support;

use std::path::Path;
use std::process::Command;

use serde_json::Value;
use support::{build, git};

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

fn json(command: &mut Command) -> Value {
    serde_json::from_str(&ok(command)).expect("JSON")
}

/// Everything a snapshot may not touch: the index, HEAD, the user's own refs,
/// the config and the files of the working tree.
fn state_of(repo: &Path) -> Vec<(String, Vec<u8>)> {
    let refs = git(repo, &["for-each-ref", "--format=%(refname) %(objectname)"]);
    let own: Vec<&str> = refs.lines().filter(|line| !line.starts_with("refs/rw/")).collect();
    let mut state = vec![("refs".to_owned(), own.join("\n").into_bytes())];
    for name in ["index", "HEAD", "config", "FETCH_HEAD", "ORIG_HEAD"] {
        state.push((
            name.to_owned(),
            std::fs::read(repo.join(".git").join(name)).unwrap_or_default(),
        ));
    }
    state.push((
        "status".to_owned(),
        git(repo, &["status", "--porcelain=v2", "--ignored"]).into_bytes(),
    ));
    state
}

#[test]
fn a_snapshot_is_the_working_tree_as_a_commit_on_the_head_it_was_taken_from() {
    let built = build("worktree");
    let repo = &built.root;
    let before = state_of(repo);
    let head = git(repo, &["rev-parse", "HEAD"]);

    let output = rw(repo).arg("snapshot").output().expect("rw runs");
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "snapshot:1\n", "the name alone, for a script to use");
    assert!(text(&output.stderr).contains("recorded the working tree as snapshot:1"));
    assert_eq!(state_of(repo), before, "rw snapshot changed something of the user's");

    // Git keeps it: a commit under refs/rw/, whose parent is that HEAD.
    let commit = git(repo, &["rev-parse", "refs/rw/snapshots/1"]);
    assert_eq!(git(repo, &["rev-parse", "refs/rw/snapshots/1^"]), head);
    assert_eq!(
        git(repo, &["log", "-1", "--format=%an <%ae>", &commit]),
        "Review Wrangler <rw@review-wrangler.invalid>"
    );

    // It shows exactly what the working tree showed, hunk for hunk.
    let of_tree = json(rw(repo).args(["hunks", "--json"]));
    let of_snapshot = json(rw(repo).args(["hunks", "--json", "snapshot:1"]));
    assert_eq!(of_snapshot["hunks"], of_tree["hunks"]);
    assert!(!of_tree["hunks"].as_array().expect("a list").is_empty());
    assert_eq!(of_snapshot["subject"]["kind"], "snapshot");
    assert_eq!(of_snapshot["subject"]["snapshot"], 1);
    assert_eq!(of_snapshot["subject"]["head"]["id"], commit.as_str());
    assert_eq!(of_snapshot["subject"]["head"]["name"], "snapshot:1");
    assert_eq!(of_snapshot["subject"]["base"]["id"], head.as_str());
    assert!(of_snapshot["subject"].get("notes").is_none(), "nothing has changed since");
    // The same trees as the working tree, so a map written for one fits the other.
    assert_eq!(of_snapshot["subject"]["head"]["tree"], of_tree["subject"]["head"]["tree"]);
}

#[test]
fn taking_a_snapshot_twice_with_nothing_changed_gives_the_same_one() {
    let built = build("worktree");
    let repo = &built.root;
    assert_eq!(ok(rw(repo).arg("snapshot")), "snapshot:1\n");
    let again = rw(repo).arg("snapshot").output().expect("rw runs");
    assert_eq!(text(&again.stdout), "snapshot:1\n");
    assert!(text(&again.stderr).contains("has not changed since it was recorded as snapshot:1"));

    // An edit makes the next one new, and the first stays what it was.
    let first = json(rw(repo).args(["diff", "--json", "snapshot:1"]));
    std::fs::write(repo.join("brand-new.txt"), "later\n").expect("writable");
    let taken = json(rw(repo).args(["snapshot", "--json"]));
    assert_eq!(
        (&taken["name"], &taken["number"], &taken["reused"]),
        (&"snapshot:2".into(), &2.into(), &false.into())
    );
    assert_eq!(taken["parent"], git(repo, &["rev-parse", "HEAD"]).as_str());
    assert_eq!(json(rw(repo).args(["diff", "--json", "snapshot:1"]))["files"], first["files"]);
    let second = json(rw(repo).args(["hunks", "--json", "snapshot:2"]));
    let paths: Vec<&str> = second["hunks"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|hunk| hunk["newPath"].as_str())
        .collect();
    assert!(paths.contains(&"brand-new.txt"));
}

#[test]
fn a_snapshot_can_be_taken_before_the_first_commit() {
    let scratch = tempfile::tempdir().expect("a temporary directory");
    let repo = scratch.path().canonicalize().expect("exists").join("repo");
    std::fs::create_dir_all(&repo).expect("creatable");
    git(&repo, &["init", "--quiet", "--initial-branch=main"]);
    std::fs::write(repo.join("first.txt"), "the first file\n").expect("writable");

    assert_eq!(ok(rw(&repo).arg("snapshot")), "snapshot:1\n");
    let diff = json(rw(&repo).args(["diff", "--json", "snapshot:1"]));
    assert_eq!(diff["subject"]["base"]["kind"], "tree", "the base is the empty tree");
    assert_eq!(diff["files"][0]["newPath"], "first.txt");
    assert_eq!(diff["files"][0]["status"], "added");
    assert!(git(&repo, &["status", "--porcelain"]).contains("?? first.txt"), "nothing was staged");
}

/// The point of a snapshot: uncommitted work gets a map, and the map still
/// fits once the same work is committed, because maps are filed under trees.
#[test]
fn a_map_written_for_a_snapshot_fits_the_commit_of_the_same_work() {
    let built = build("worktree");
    let repo = &built.root;
    let scratch = repo.parent().expect("a parent");
    assert_eq!(ok(rw(repo).arg("snapshot")), "snapshot:1\n");

    // The working tree itself has no map. Its snapshot does.
    let refused = rw(repo).args(["map", "init"]).output().expect("rw runs");
    assert!(!refused.status.success());
    assert!(
        text(&refused.stderr).contains("Record it with `rw snapshot`"),
        "{}",
        text(&refused.stderr)
    );

    let mut map = json(rw(repo).args(["map", "init", "snapshot:1"]));
    assert_eq!(map["root"]["title"], "snapshot:1");
    map["provenance"]["authors"]
        .as_array_mut()
        .expect("a list")
        .push(serde_json::json!({ "kind": "person", "name": "Ada" }));
    let file = scratch.join("map.json");
    std::fs::write(&file, map.to_string()).expect("writable");
    let stored = ok(rw(repo).args(["map", "draft", "snapshot:1", "--from"]).arg(&file));
    assert!(stored.contains("is a valid map of snapshot:1"), "{stored}");
    let revision = stored
        .lines()
        .find_map(|line| line.strip_prefix("Revision: "))
        .expect("the report names the revision")
        .to_owned();

    // Commit the same work. The commit has the snapshot's two trees, so RW
    // already holds its map, and says the working tree has not moved on.
    git(repo, &["add", "--all"]);
    git(repo, &["commit", "--quiet", "-m", "the work"]);
    let shown = ok(rw(repo).args(["map", "show", "HEAD~1..HEAD"]));
    assert!(shown.contains(&format!("Revision {revision}, by RW, Ada")), "{shown}");
    let of_snapshot = json(rw(repo).args(["hunks", "--json", "snapshot:1"]));
    assert!(of_snapshot["subject"].get("notes").is_none(), "the tree is still what was recorded");
}
