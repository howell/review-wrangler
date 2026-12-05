//! End-to-end tests that run the built `rw` binary against the scripted
//! repositories under `fixtures/`.
//!
//! JSON output is pinned with insta snapshots (Testing RW itself → Snapshots).
//! Review a changed snapshot with `cargo insta review`.

#[path = "../../rw-core/tests/support/mod.rs"]
mod support;

use std::path::Path;
use std::process::{Command, Output};

use support::build;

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

fn run(command: &mut Command) -> Output {
    command.output().expect("rw runs")
}

/// Standard output of a command that must succeed.
fn stdout(command: &mut Command) -> String {
    let output = run(command);
    assert!(output.status.success(), "rw failed: {}", String::from_utf8_lossy(&output.stderr));
    // Human output carries the repository's exact bytes; make them printable.
    String::from_utf8_lossy(&output.stdout).replace('\r', "␍")
}

/// Standard error of a command that must fail with exit code 1.
fn failure(command: &mut Command) -> String {
    let output = run(command);
    assert_eq!(output.status.code(), Some(1), "expected rw to fail");
    assert!(output.stdout.is_empty(), "a failed command prints nothing to stdout");
    String::from_utf8_lossy(&output.stderr).into_owned()
}

const TAGGED: &str = "fixture-base..fixture-head";

#[test]
fn prints_its_version() {
    let output = run(Command::new(env!("CARGO_BIN_EXE_rw")).arg("--version"));
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        format!("rw {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn with_no_command_it_prints_help_and_fails() {
    let output = run(&mut Command::new(env!("CARGO_BIN_EXE_rw")));
    assert_eq!(output.status.code(), Some(2));
    let help = String::from_utf8_lossy(&output.stderr);
    for command in ["diff", "hunks", "doctor"] {
        assert!(help.contains(command), "help lists `{command}`:\n{help}");
    }
}

#[test]
fn diff_json_identical_hunks() {
    let built = build("identical-hunks");
    insta::assert_snapshot!(stdout(rw(&built.root).args(["diff", "--json", TAGGED])));
}

#[test]
fn diff_json_of_the_working_tree() {
    let built = build("worktree");
    insta::assert_snapshot!(stdout(rw(&built.root).args(["diff", "--json"])));
}

#[test]
fn hunks_json_renames() {
    let built = build("renames");
    insta::assert_snapshot!(stdout(rw(&built.root).args(["hunks", "--json", TAGGED])));
}

#[test]
fn diff_text_renames() {
    let built = build("renames");
    insta::assert_snapshot!(stdout(rw(&built.root).args(["diff", TAGGED])));
}

#[test]
fn diff_text_binary() {
    let built = build("binary");
    // The one text file here is 900 lines of padding; its tail is enough.
    let output = stdout(rw(&built.root).args(["diff", TAGGED]));
    insta::assert_snapshot!(output.replace('\0', "␀"));
}

#[test]
fn diff_text_line_endings() {
    let built = build("crlf");
    insta::assert_snapshot!(stdout(rw(&built.root).args(["diff", TAGGED])));
}

#[test]
fn hunks_text_boundaries() {
    let built = build("boundaries");
    insta::assert_snapshot!(stdout(rw(&built.root).args(["hunks", TAGGED])));
}

#[test]
fn diff_and_hunks_agree_on_ids() {
    let built = build("boundaries");
    let diff: serde_json::Value =
        serde_json::from_str(&stdout(rw(&built.root).args(["diff", "--json", TAGGED])))
            .expect("JSON");
    let hunks: serde_json::Value =
        serde_json::from_str(&stdout(rw(&built.root).args(["hunks", "--json", TAGGED])))
            .expect("JSON");

    let from_diff: Vec<&str> = diff["files"]
        .as_array()
        .expect("files")
        .iter()
        .flat_map(|file| file["hunks"].as_array().expect("hunks"))
        .map(|hunk| hunk["id"].as_str().expect("an ID"))
        .collect();
    let from_hunks: Vec<&str> = hunks["hunks"]
        .as_array()
        .expect("hunks")
        .iter()
        .map(|hunk| hunk["id"].as_str().expect("an ID"))
        .collect();
    assert!(!from_diff.is_empty());
    assert_eq!(from_diff, from_hunks);
    assert_eq!(diff["hunkFormat"], "h1");
    assert_eq!(diff["subject"], hunks["subject"]);

    // The text form carries the same IDs, one per `@@` line.
    let text = stdout(rw(&built.root).args(["diff", TAGGED]));
    let from_text: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("@@ "))
        .map(|line| line.split(' ').nth(4).expect("an ID after the header"))
        .collect();
    assert_eq!(from_text, from_diff);
}

#[test]
fn a_subject_can_be_a_branch_a_range_or_a_pull_request() {
    let built = build("subjects");
    let work = built.root.join("work");
    let paths = |arguments: &[&str]| -> Vec<String> {
        let json: serde_json::Value =
            serde_json::from_str(&stdout(rw(&work).arg("hunks").arg("--json").args(arguments)))
                .expect("JSON");
        json["hunks"]
            .as_array()
            .expect("hunks")
            .iter()
            .map(|hunk| hunk["newPath"].as_str().expect("a path").to_owned())
            .collect()
    };

    assert_eq!(paths(&["feature"]), ["app.txt", "feature.txt"]);
    assert_eq!(paths(&["main..feature"]), ["app.txt", "feature.txt"]);
    assert_eq!(paths(&["feature..main"]), ["shared.txt"]);
    assert_eq!(paths(&["--pr", "7"]), ["app.txt"]);
    assert_eq!(paths(&["7"]), ["app.txt"], "a bare number is a pull request");
    assert_eq!(paths(&["main", "--base", "feature"]), ["shared.txt"]);
    assert!(paths(&["main"]).is_empty());
}

#[test]
fn settings_come_from_flags_then_environment_then_files() {
    let built = build("subjects");
    let work = built.root.join("work");
    let base_with = |command: &mut Command, flags: &[&str]| -> String {
        let text = stdout(command.args(["hunks", "--json", "main"]).args(flags));
        let json: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        json["subject"]["base"]["id"].as_str().expect("an ID").to_owned()
    };
    let base = |command: &mut Command| base_with(command, &[]);
    let main = support::git(&work, &["rev-parse", "main"]);
    let fork = support::git(&work, &["rev-parse", "main~1"]);

    // By default main is compared with itself.
    assert_eq!(base(&mut rw(&work)), main);

    // The user's file names another default branch.
    let config_home = built.root.join("config-home");
    std::fs::create_dir_all(config_home.join("rw")).expect("writable");
    std::fs::write(config_home.join("rw/config.toml"), "default_branch = \"feature\"\n")
        .expect("writable");
    let with_user_file = || {
        let mut command = rw(&work);
        command.env("XDG_CONFIG_HOME", &config_home);
        command
    };
    assert_eq!(base(&mut with_user_file()), fork);

    // The repository's file cannot choose what is compared (D-10): the
    // user's setting stands, and rw says what it ignored.
    std::fs::create_dir_all(work.join(".rw")).expect("writable");
    std::fs::write(work.join(".rw/config.toml"), "default_branch = \"main\"\n").expect("writable");
    assert_eq!(base(&mut with_user_file()), fork);
    let output = run(with_user_file().args(["hunks", "--json", "main"]));
    let note = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(note.contains("rw: note:") && note.contains("sets `default_branch`"), "{note}");

    // The environment beats both files.
    assert_eq!(base(with_user_file().env("RW_DEFAULT_BRANCH", "feature")), fork);

    // A flag beats the environment.
    let flagged =
        base_with(with_user_file().env("RW_DEFAULT_BRANCH", "feature"), &["--base", "main"]);
    assert_eq!(flagged, main);
}

#[test]
fn mistakes_are_reported_on_stderr_with_exit_code_1() {
    let built = build("subjects");
    let work = built.root.join("work");

    let message = failure(rw(&work).args(["diff", "no-such-branch"]));
    assert_eq!(message.trim(), "rw: no branch or revision named `no-such-branch`");

    let message = failure(rw(&work).args(["diff", "feature", "--pr", "7"]));
    assert!(message.contains("not both"), "{message}");

    let message = failure(rw(&work).args(["hunks", "--base", "main"]));
    assert!(message.contains("always compared against HEAD"), "{message}");

    let outside = tempfile::tempdir().expect("a temporary directory");
    let message = failure(rw(outside.path()).arg("diff"));
    assert!(message.contains("is not inside a git repository"), "{message}");

    std::fs::create_dir_all(work.join(".rw")).expect("writable");
    std::fs::write(work.join(".rw/config.toml"), "remote = [\n").expect("writable");
    let message = failure(rw(&work).arg("diff"));
    assert!(
        message.contains("invalid configuration") && message.contains(".rw/config.toml"),
        "{message}"
    );
}

#[test]
fn an_empty_subject_prints_nothing_and_says_so_on_stderr() {
    let built = build("subjects");
    let output = run(rw(&built.root.join("work")).args(["diff", "main"]));
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("no changes"));

    // JSON output is still a complete document.
    let json: serde_json::Value = serde_json::from_str(&stdout(
        rw(&built.root.join("work")).args(["diff", "--json", "main"]),
    ))
    .expect("JSON");
    assert_eq!(json["files"], serde_json::json!([]));
}

#[test]
fn doctor_reports_each_check() {
    let built = build("subjects");
    let work = built.root.join("work");

    let report: serde_json::Value =
        serde_json::from_str(&stdout(rw(&work).args(["doctor", "--json"]))).expect("JSON");
    assert_eq!(report["hunkFormat"], "h1");
    assert_eq!(report["rwVersion"], env!("CARGO_PKG_VERSION"));
    let status = |name: &str| -> String {
        let check = report["checks"]
            .as_array()
            .expect("checks")
            .iter()
            .find(|check| check["name"] == name)
            .unwrap_or_else(|| panic!("doctor has no `{name}` check"));
        format!(
            "{}: {}",
            check["status"].as_str().expect("a status"),
            check["detail"].as_str().expect("a detail")
        )
    };
    assert!(status("git").starts_with("ok: version "), "{}", status("git"));
    assert!(status("repository").starts_with("ok: working tree at "));
    assert!(status("user config").starts_with("ok: none at "));
    assert!(status("repository config").starts_with("ok: none at "));
    assert_eq!(status("environment"), "ok: none set");
    assert_eq!(
        status("HEAD"),
        format!("ok: main at {}", &support::git(&work, &["rev-parse", "main"])[..7])
    );
    assert_eq!(status("default branch"), "ok: main");
    assert_eq!(status("remote"), "ok: origin");

    // The text form lists the same checks.
    let text = stdout(rw(&work).arg("doctor"));
    assert!(
        text.starts_with(&format!("rw {} (hunk format h1, ", env!("CARGO_PKG_VERSION"))),
        "{text}"
    );
    assert!(text.contains("default branch"), "{text}");
}

#[test]
fn doctor_warns_without_failing_and_fails_on_a_problem() {
    let built = build("subjects");
    let work = built.root.join("work");
    std::fs::create_dir_all(work.join(".rw")).expect("writable");

    // An unknown key is worth a warning; rw still works.
    std::fs::write(work.join(".rw/config.toml"), "reviewer = \"sam\"\n").expect("writable");
    let text = stdout(rw(&work).arg("doctor"));
    assert!(text.contains("warning  repository config"), "{text}");
    assert!(text.contains("reviewer"), "{text}");

    // A file that does not parse stops every command, so doctor fails too.
    std::fs::write(work.join(".rw/config.toml"), "remote = [\n").expect("writable");
    let output = run(rw(&work).arg("doctor"));
    assert_eq!(output.status.code(), Some(1));
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("PROBLEM  config"), "{text}");

    // Outside a repository doctor still runs.
    let outside = tempfile::tempdir().expect("a temporary directory");
    let text = stdout(rw(outside.path()).arg("doctor"));
    assert!(text.contains("warning  repository"), "{text}");
}

#[test]
fn doctor_writes_a_bundle_only_when_asked() {
    let built = build("subjects");
    let work = built.root.join("work");
    let bundle = built.root.join("bundle.json");

    let output = run(rw(&work).args(["doctor", "--json", "--bundle"]).arg(&bundle));
    assert!(output.status.success());
    let printed: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("stdout stays JSON");
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&bundle).expect("the bundle exists"))
            .expect("JSON");
    assert_eq!(printed, written);
    let note = String::from_utf8_lossy(&output.stderr);
    assert!(note.contains("Nothing was sent anywhere"), "{note}");
}
