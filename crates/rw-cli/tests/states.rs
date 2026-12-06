//! Awkward repository states, as a table (Testing RW itself → Harnesses →
//! "Repository states").
//!
//! Each row puts a repository into a state a real one gets into, runs `rw`,
//! and says what must come out: the paths git itself would report as changed,
//! or a failure that names the problem. Every row is also held to two rules
//! that no state may break:
//!
//! - `rw` leaves the repository byte for byte as it found it: index, HEAD,
//!   refs, config, `FETCH_HEAD` and every file in the working tree.
//! - `rw` leaves no scratch file behind.
//!
//! To cover a new state, add a row. The harness below should not need to change.

#[path = "../../rw-core/tests/support/mod.rs"]
mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use support::git;

/// What `rw hunks --json` must do in a state.
enum Expect {
    /// Succeed, listing exactly these paths as changed.
    Paths(&'static [&'static str]),
    /// As `Paths`, and one added line of the diff is exactly this.
    PathsAndAddedLine(&'static [&'static str], &'static str),
    /// As `Paths`, and the subject carries a note that contains this text.
    PathsAndNote(&'static [&'static str], &'static str),
    /// Fail with exit code 1 and a message that contains this text.
    Fails(&'static str),
}

struct State {
    name: &'static str,
    /// The fixture to start from, or `None` for the small repository `base()` builds.
    fixture: Option<(&'static str, &'static str)>,
    /// Puts the repository into the state. Returns false when this machine
    /// cannot get into it, and the row is then skipped.
    arrange: fn(&Path) -> bool,
    /// The subject, as on the command line. Empty for the working tree.
    subject: &'static [&'static str],
    expect: Expect,
}

const STATES: &[State] = &[
    State {
        name: "a file edited in the same second it was last staged",
        fixture: None,
        arrange: |repo| {
            // Git takes a file as unchanged when its size and timestamps match
            // the index, unless the file is as new as the index itself. So:
            // stage a file, then rewrite it at the same size within the same
            // second. `git status` still sees the edit. RW must too.
            for _ in 0..8 {
                write(repo, "racy.txt", "value = 1\n");
                git(repo, &["add", "racy.txt"]);
                git(repo, &["commit", "--quiet", "-m", "add racy.txt"]);
                let second = wait_for_a_fresh_second();
                std::thread::sleep(Duration::from_millis(250));
                write(repo, "racy.txt", "value = 2\n");
                git(repo, &["add", "racy.txt"]);
                write(repo, "racy.txt", "value = 3\n");
                if now_seconds() == second {
                    // Let the second pass, so that nothing RW writes now can
                    // be as old as the file.
                    std::thread::sleep(Duration::from_millis(1200));
                    return true;
                }
                git(repo, &["reset", "--quiet", "--hard", "HEAD~1"]);
            }
            false
        },
        subject: &[],
        expect: Expect::PathsAndAddedLine(&["racy.txt"], "value = 3\n"),
    },
    State {
        name: "an untracked directory holding a repository with no commits",
        fixture: None,
        arrange: |repo| {
            write(repo, "src/s.txt", "s, edited\n");
            std::fs::create_dir(repo.join("nested")).expect("creatable");
            git(&repo.join("nested"), &["init", "--quiet"]);
            write(repo, "nested/code.txt", "code\n");
            true
        },
        subject: &[],
        expect: Expect::PathsAndNote(
            &["src/s.txt"],
            "`nested` holds a git repository with no commits",
        ),
    },
    State {
        name: "an untracked directory holding a repository with a commit",
        fixture: None,
        arrange: |repo| {
            let nested = repo.join("nested");
            std::fs::create_dir(&nested).expect("creatable");
            git(&nested, &["init", "--quiet"]);
            write(repo, "nested/code.txt", "code\n");
            git(&nested, &["add", "--all"]);
            git(&nested, &["commit", "--quiet", "-m", "nested"]);
            true
        },
        subject: &[],
        // Git would add it as a submodule, so that is what the diff shows.
        expect: Expect::Paths(&["nested"]),
    },
    State {
        name: "a sparse checkout, with a new file outside its cone",
        fixture: None,
        arrange: |repo| {
            git(repo, &["sparse-checkout", "set", "--cone", "src"]);
            write(repo, "docs/stray.txt", "stray\n");
            true
        },
        subject: &[],
        // docs/d.txt is tracked and absent from the working tree because of
        // the sparse checkout. That is not a deletion.
        expect: Expect::Paths(&["docs/stray.txt"]),
    },
    State {
        name: "core.safecrlf refuses the file's line endings",
        fixture: None,
        arrange: |repo| {
            git(repo, &["config", "core.autocrlf", "input"]);
            git(repo, &["config", "core.safecrlf", "true"]);
            write(repo, "crlf.txt", "x\r\n");
            true
        },
        subject: &[],
        expect: Expect::Paths(&["crlf.txt"]),
    },
    State {
        name: "a file that cannot be read",
        fixture: None,
        arrange: |repo| {
            write(repo, "locked.txt", "secret\n");
            set_mode(&repo.join("locked.txt"), 0o000);
            // Root reads anything, and then there is no such state to test.
            std::fs::read(repo.join("locked.txt")).is_err()
        },
        subject: &[],
        expect: Expect::Fails("locked.txt"),
    },
    State {
        name: "a replace ref that swaps a blob for another",
        fixture: None,
        arrange: |repo| {
            let real = git(repo, &["rev-parse", "HEAD:src/s.txt"]);
            write(repo, "other.txt", "swapped in\n");
            let other = git(repo, &["hash-object", "-w", "other.txt"]);
            std::fs::remove_file(repo.join("other.txt")).expect("removable");
            git(repo, &["replace", &real, &other]);
            true
        },
        subject: &[],
        // Nothing changed. Under the replace ref HEAD's file would read
        // "swapped in", and the working tree's real content would look new.
        expect: Expect::Paths(&[]),
    },
    State {
        name: "another git holds the index lock",
        fixture: None,
        arrange: |repo| {
            write(repo, "src/s.txt", "s, edited\n");
            write(repo, ".git/index.lock", "");
            true
        },
        subject: &[],
        expect: Expect::Paths(&["src/s.txt"]),
    },
    State {
        name: "a scratch index left behind by an rw that was killed",
        fixture: None,
        arrange: |repo| {
            write(repo, "src/s.txt", "s, edited\n");
            let stale = repo.join(".git/rw/tmp/index-99999-0");
            std::fs::create_dir_all(stale.parent().expect("has a parent")).expect("creatable");
            std::fs::write(&stale, b"left behind").expect("writable");
            let two_hours_ago = SystemTime::now() - Duration::from_secs(7200);
            std::fs::File::options()
                .write(true)
                .open(&stale)
                .and_then(|file| file.set_modified(two_hours_ago))
                .expect("the timestamp can be set");
            true
        },
        subject: &[],
        expect: Expect::Paths(&["src/s.txt"]),
    },
    State {
        name: "a checked-out branch whose own config file names a base that hides its change",
        fixture: Some(("subjects", "work")),
        arrange: |repo| {
            // Compared against itself, the branch would show nothing at all.
            git(repo, &["checkout", "--quiet", "feature"]);
            write(
                repo,
                ".rw/config.toml",
                "default_branch = \"feature\"\nremote = \"elsewhere\"\n",
            );
            git(repo, &["add", ".rw/config.toml"]);
            git(repo, &["commit", "--quiet", "-m", "configure the reviewer's tool"]);
            true
        },
        subject: &["feature"],
        expect: Expect::PathsAndNote(
            &[".rw/config.toml", "app.txt", "feature.txt"],
            "sets `default_branch` and `remote`, which a repository's own config file cannot set",
        ),
    },
    State {
        name: "a pull request cut from a main that is newer than the last fetch",
        fixture: None,
        arrange: |repo| {
            // origin/main here is still where it was before someone else's
            // work was merged. The pull request holds only pr.txt.
            let upstream = an_origin_that_has_moved_on(repo);
            write(&upstream, "pr.txt", "the pull request\n");
            git(&upstream, &["add", "--all"]);
            git(&upstream, &["commit", "--quiet", "-m", "the pull request"]);
            git(&upstream, &["push", "--quiet", "origin", "HEAD:refs/pull/8/head"]);
            true
        },
        subject: &["8"],
        expect: Expect::Paths(&["pr.txt"]),
    },
    State {
        name: "a branch cut from origin/main while the local main lags behind",
        fixture: None,
        arrange: |repo| {
            an_origin_that_has_moved_on(repo);
            git(repo, &["fetch", "--quiet", "origin"]);
            git(repo, &["checkout", "--quiet", "-b", "mine", "origin/main"]);
            write(repo, "mine.txt", "mine\n");
            git(repo, &["add", "--all"]);
            git(repo, &["commit", "--quiet", "-m", "mine"]);
            git(repo, &["checkout", "--quiet", "main"]);
            true
        },
        subject: &["mine"],
        expect: Expect::Paths(&["mine.txt"]),
    },
    State {
        name: "a branch cut from the local main while origin/main lags behind",
        fixture: None,
        arrange: |repo| {
            an_origin_that_has_moved_on(repo);
            // Not fetched: origin/main is the older of the two here.
            write(repo, "local.txt", "committed here, not pushed\n");
            git(repo, &["add", "--all"]);
            git(repo, &["commit", "--quiet", "-m", "local work on main"]);
            git(repo, &["checkout", "--quiet", "-b", "mine"]);
            write(repo, "mine.txt", "mine\n");
            git(repo, &["add", "--all"]);
            git(repo, &["commit", "--quiet", "-m", "mine"]);
            git(repo, &["checkout", "--quiet", "main"]);
            true
        },
        subject: &["mine"],
        expect: Expect::Paths(&["mine.txt"]),
    },
    State {
        name: "a branch that builds on a local main and an origin/main that have diverged",
        fixture: None,
        arrange: |repo| {
            an_origin_that_has_moved_on(repo);
            git(repo, &["fetch", "--quiet", "origin"]);
            write(repo, "local.txt", "committed here, not pushed\n");
            git(repo, &["add", "--all"]);
            git(repo, &["commit", "--quiet", "-m", "local work on main"]);
            git(repo, &["checkout", "--quiet", "-b", "both"]);
            git(repo, &["merge", "--quiet", "--no-edit", "origin/main"]);
            write(repo, "both.txt", "both\n");
            git(repo, &["add", "--all"]);
            git(repo, &["commit", "--quiet", "-m", "both"]);
            git(repo, &["checkout", "--quiet", "main"]);
            true
        },
        subject: &["both"],
        // Neither merge base builds on the other, so RW keeps to the local
        // branch and says so. Against it, the merged upstream work shows.
        expect: Expect::PathsAndNote(
            &["both.txt", "upstream.txt"],
            "`main` and `origin/main` have diverged",
        ),
    },
    State {
        name: "a number that is a pull request and also a branch",
        fixture: None,
        arrange: |repo| {
            git(repo, &["checkout", "--quiet", "-b", "2024"]);
            write(repo, "plan.txt", "the plan for 2024\n");
            git(repo, &["add", "--all"]);
            git(repo, &["commit", "--quiet", "-m", "plan"]);
            git(repo, &["checkout", "--quiet", "main"]);
            true
        },
        subject: &["2024"],
        expect: Expect::Fails(
            "Say which: --pr 2024 for the pull request, or --rev 2024 for the branch",
        ),
    },
    State {
        name: "a number that is a pull request and also a tag",
        fixture: None,
        arrange: |repo| {
            git(repo, &["tag", "1984"]);
            true
        },
        subject: &["1984"],
        expect: Expect::Fails("or --rev 1984 for the tag"),
    },
    State {
        name: "a branch whose name is a number, named with --rev",
        fixture: None,
        arrange: |repo| {
            git(repo, &["checkout", "--quiet", "-b", "2024"]);
            write(repo, "plan.txt", "the plan for 2024\n");
            git(repo, &["add", "--all"]);
            git(repo, &["commit", "--quiet", "-m", "plan"]);
            git(repo, &["checkout", "--quiet", "main"]);
            true
        },
        subject: &["--rev", "2024"],
        expect: Expect::Paths(&["plan.txt"]),
    },
    State {
        name: "a pull request, in a repository with a FETCH_HEAD of its own",
        fixture: Some(("subjects", "work")),
        arrange: |repo| {
            git(repo, &["fetch", "--quiet", "origin"]);
            assert!(repo.join(".git/FETCH_HEAD").exists(), "the fetch wrote FETCH_HEAD");
            true
        },
        subject: &["7"],
        expect: Expect::Paths(&["app.txt"]),
    },
    State {
        name: "a snapshot of a working tree with edited, new and ignored files",
        fixture: None,
        arrange: |repo| {
            write(repo, ".gitignore", "*.log\n");
            write(repo, "src/s.txt", "s, edited\n");
            write(repo, "new.txt", "new\n");
            write(repo, "build.log", "ignored\n");
            snapshot(repo);
            true
        },
        subject: &["snapshot:1"],
        // What `git add --all` would stage: the ignored file is not part of it.
        expect: Expect::Paths(&[".gitignore", "new.txt", "src/s.txt"]),
    },
    State {
        name: "a snapshot, after the working tree has moved on",
        fixture: None,
        arrange: |repo| {
            write(repo, "src/s.txt", "s, as recorded\n");
            snapshot(repo);
            write(repo, "src/s.txt", "s, edited again\n");
            write(repo, "later.txt", "written after the snapshot\n");
            true
        },
        subject: &["snapshot:1"],
        // The snapshot stays what it was, and RW says the tree has changed.
        expect: Expect::PathsAndNote(
            &["src/s.txt"],
            "The working tree has changed since snapshot 1 was taken",
        ),
    },
    State {
        name: "a snapshot, after its work was committed and the branch moved on",
        fixture: None,
        arrange: |repo| {
            write(repo, "src/s.txt", "s, edited\n");
            snapshot(repo);
            git(repo, &["add", "--all"]);
            git(repo, &["commit", "--quiet", "-m", "the work"]);
            write(repo, "docs/d.txt", "d, edited later\n");
            git(repo, &["add", "--all"]);
            git(repo, &["commit", "--quiet", "-m", "more work"]);
            true
        },
        subject: &["snapshot:1"],
        // Still against the HEAD it was taken from, not today's.
        expect: Expect::PathsAndNote(&["src/s.txt"], "has changed since snapshot 1"),
    },
    State {
        name: "the second of two snapshots",
        fixture: None,
        arrange: |repo| {
            write(repo, "src/s.txt", "s, first\n");
            snapshot(repo);
            write(repo, "docs/d.txt", "d, second\n");
            snapshot(repo);
            true
        },
        subject: &["snapshot:2"],
        expect: Expect::Paths(&["docs/d.txt", "src/s.txt"]),
    },
    State {
        name: "a snapshot that was never taken",
        fixture: None,
        arrange: |repo| {
            write(repo, "src/s.txt", "s, edited\n");
            true
        },
        subject: &["snapshot:9"],
        expect: Expect::Fails("there is no snapshot 9"),
    },
    State {
        name: "a snapshot, with --base",
        fixture: None,
        arrange: |repo| {
            write(repo, "src/s.txt", "s, edited\n");
            snapshot(repo);
            true
        },
        subject: &["snapshot:1", "--base", "main"],
        expect: Expect::Fails("a snapshot is always compared against the HEAD it was taken from"),
    },
];

#[test]
fn every_state_gives_what_git_would_or_a_clear_failure_and_leaves_the_repository_alone() {
    let mut failures = Vec::new();
    for state in STATES {
        match check(state) {
            Ok(Outcome::Checked) => {}
            Ok(Outcome::Skipped) => eprintln!("skipped on this machine: {}", state.name),
            Err(problem) => failures.push(format!("{}:\n    {problem}", state.name)),
        }
    }
    assert!(
        failures.is_empty(),
        "{} state(s) failed:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

enum Outcome {
    Checked,
    Skipped,
}

fn check(state: &State) -> Result<Outcome, String> {
    let (_keep, repo) = match state.fixture {
        Some((fixture, repository)) => {
            let built = support::build(fixture);
            let repo = built.root.join(repository);
            (Keep::Fixture(built), repo)
        }
        None => {
            let scratch = tempfile::tempdir().expect("a temporary directory");
            let repo = scratch.path().canonicalize().expect("exists").join("repo");
            base(&repo);
            (Keep::Scratch(scratch), repo)
        }
    };
    if !(state.arrange)(&repo) {
        restore_modes(&repo);
        return Ok(Outcome::Skipped);
    }

    let before = fingerprint(&repo);
    let output = rw(&repo).args(["hunks", "--json"]).args(state.subject).output().expect("rw runs");
    let after = fingerprint(&repo);
    restore_modes(&repo);

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut problems = Vec::new();

    match &state.expect {
        Expect::Fails(text) => {
            if output.status.code() != Some(1) {
                problems.push(format!("expected exit code 1, got {:?}", output.status.code()));
            }
            if !stderr.contains(text) {
                problems.push(format!("the message does not mention `{text}`: {stderr}"));
            }
        }
        Expect::Paths(paths)
        | Expect::PathsAndAddedLine(paths, _)
        | Expect::PathsAndNote(paths, _) => {
            if !output.status.success() {
                return Err(format!("rw failed: {stderr}"));
            }
            let listed: serde_json::Value =
                serde_json::from_str(&stdout).map_err(|e| format!("not JSON: {e}: {stdout}"))?;
            let mut got: Vec<String> = listed["hunks"]
                .as_array()
                .ok_or("no `hunks`")?
                .iter()
                .filter_map(|hunk| hunk["newPath"].as_str().or(hunk["oldPath"].as_str()))
                .map(str::to_owned)
                .collect();
            got.sort();
            got.dedup();
            let mut want: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
            want.sort();
            if got != want {
                problems.push(format!("changed paths: expected {want:?}, got {got:?}"));
            }
            if let Expect::PathsAndNote(_, text) = &state.expect {
                let notes = listed["subject"]["notes"].to_string();
                if !notes.contains(text) {
                    problems.push(format!("no note containing `{text}`; notes: {notes}"));
                }
                if !stderr.contains(text) {
                    problems.push(format!("the note is not on stderr: {stderr}"));
                }
            }
            if let Expect::PathsAndAddedLine(_, line) = &state.expect {
                let diff = rw(&repo)
                    .args(["diff", "--json"])
                    .args(state.subject)
                    .output()
                    .expect("rw runs");
                let diff: serde_json::Value =
                    serde_json::from_slice(&diff.stdout).map_err(|e| format!("not JSON: {e}"))?;
                let added: Vec<&str> = diff["files"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|file| file["hunks"].as_array().into_iter().flatten())
                    .flat_map(|hunk| hunk["lines"].as_array().into_iter().flatten())
                    .filter(|line| line["kind"] == "added")
                    .filter_map(|line| line["text"].as_str())
                    .collect();
                if !added.contains(line) {
                    problems.push(format!("expected an added line {line:?}, got {added:?}"));
                }
            }
        }
    }

    for (what, was) in &before {
        match after.get(what) {
            Some(is) if is == was => {}
            Some(_) => problems.push(format!("rw changed {what}")),
            None => problems.push(format!("rw removed {what}")),
        }
    }
    for what in after.keys().filter(|what| !before.contains_key(*what)) {
        problems.push(format!("rw created {what}"));
    }
    let scratch = repo.join(".git/rw/tmp");
    let left: Vec<String> = std::fs::read_dir(&scratch)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    if !left.is_empty() {
        problems.push(format!("scratch files left in .git/rw/tmp: {left:?}"));
    }

    if problems.is_empty() { Ok(Outcome::Checked) } else { Err(problems.join("\n    ")) }
}

/// Keeps a repository's directory alive for the length of a check.
enum Keep {
    Fixture(#[allow(dead_code)] support::Built),
    Scratch(#[allow(dead_code)] tempfile::TempDir),
}

/// Gives `repo` a remote, `origin`, that has been fetched once and has since
/// gained a commit on `main` adding `upstream.txt`: someone else's merged
/// work. `repo` has not fetched it. Returns a second clone, at that commit,
/// to push more from.
fn an_origin_that_has_moved_on(repo: &Path) -> PathBuf {
    let root = repo.parent().expect("has a parent");
    git(root, &["init", "--quiet", "--bare", "--initial-branch=main", "origin.git"]);
    git(repo, &["remote", "add", "origin", "../origin.git"]);
    git(repo, &["push", "--quiet", "origin", "main"]);
    git(repo, &["fetch", "--quiet", "origin"]);

    git(root, &["clone", "--quiet", "origin.git", "upstream"]);
    let upstream = root.join("upstream");
    write(&upstream, "upstream.txt", "someone else's merged work\n");
    git(&upstream, &["add", "--all"]);
    git(&upstream, &["commit", "--quiet", "-m", "someone else's merged work"]);
    git(&upstream, &["push", "--quiet", "origin", "main"]);
    upstream
}

/// A small repository with one commit: `src/s.txt` and `docs/d.txt`.
fn base(repo: &Path) {
    std::fs::create_dir_all(repo).expect("creatable");
    git(repo, &["init", "--quiet", "--initial-branch=main"]);
    git(repo, &["config", "core.autocrlf", "false"]);
    git(repo, &["config", "gc.auto", "0"]);
    write(repo, "src/s.txt", "s\n");
    write(repo, "docs/d.txt", "d\n");
    git(repo, &["add", "--all"]);
    git(repo, &["commit", "--quiet", "-m", "base"]);
}

/// Runs `rw snapshot`, which must succeed.
fn snapshot(repo: &Path) {
    let output = rw(repo).arg("snapshot").output().expect("rw runs");
    assert!(
        output.status.success(),
        "rw snapshot failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn write(repo: &Path, path: &str, content: &str) {
    let path = repo.join(path);
    std::fs::create_dir_all(path.parent().expect("has a parent")).expect("creatable");
    std::fs::write(path, content).expect("writable");
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("settable");
}

/// Makes every file readable again, so the temporary directory can be read and removed.
fn restore_modes(repo: &Path) {
    let locked = repo.join("locked.txt");
    if locked.exists() {
        set_mode(&locked, 0o644);
    }
}

fn now_seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).expect("after 1970").as_secs()
}

/// Returns once the clock has just ticked over to a new second, and which one.
fn wait_for_a_fresh_second() -> u64 {
    let start = now_seconds();
    while now_seconds() == start {
        std::thread::sleep(Duration::from_millis(2));
    }
    start + 1
}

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

/// Everything about a repository that `rw` must not change, by name.
///
/// Refs under `refs/rw/` are RW's own (D-09) and are left out, as is the
/// `.git/rw/` directory. Files that cannot be read are recorded as such.
fn fingerprint(repo: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let git_dir = repo.join(".git");
    for name in ["index", "index.lock", "HEAD", "FETCH_HEAD", "ORIG_HEAD", "config", "packed-refs"]
    {
        if let Ok(bytes) = std::fs::read(git_dir.join(name)) {
            found.insert(format!(".git/{name}"), bytes);
        }
    }
    let refs = git(repo, &["for-each-ref", "--format=%(refname) %(objectname)"]);
    let refs: Vec<&str> = refs.lines().filter(|line| !line.starts_with("refs/rw/")).collect();
    found.insert("the refs".into(), refs.join("\n").into_bytes());

    let mut pending: Vec<PathBuf> = vec![repo.to_path_buf()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).expect("readable").flatten() {
            let path = entry.path();
            let name = path.strip_prefix(repo).expect("inside").to_string_lossy().into_owned();
            if name == ".git" || name.ends_with("/.git") {
                continue;
            }
            let kind = entry.file_type().expect("has a type");
            if kind.is_dir() {
                pending.push(path);
            } else {
                let bytes = std::fs::read(&path).unwrap_or_else(|_| b"<unreadable>".to_vec());
                found.insert(format!("the file {name}"), bytes);
            }
        }
    }
    found
}
