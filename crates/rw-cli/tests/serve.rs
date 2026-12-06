//! `rw serve` and `rw review`, end to end: start the binary, sign in with the
//! link it prints, and fetch a diff or a map over HTTP (D-07, D-27; M0 exit:
//! "`rw serve` shows the working-tree diff").

#[path = "../../rw-core/tests/support/mod.rs"]
mod support;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// A running `rw serve`, stopped when dropped.
struct Serving {
    child: Child,
    /// `127.0.0.1:<port>`
    address: String,
    /// The path and query of the one-time link.
    link: String,
}

impl Drop for Serving {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Serving {
    /// Stops the server and returns what it wrote to standard error.
    fn stop(mut self) -> String {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let mut said = String::new();
        if let Some(mut stderr) = self.child.stderr.take() {
            let _ = stderr.read_to_string(&mut said);
        }
        said
    }
}

fn serve(directory: &Path, arguments: &[&str]) -> Serving {
    launch(directory, "serve", arguments, &[])
}

/// Starts `rw serve` or `rw review` and waits for the link it prints.
fn launch(
    directory: &Path,
    command_name: &str,
    arguments: &[&str],
    env: &[(&str, &str)],
) -> Serving {
    let nowhere = directory.join("no-such-config-home");
    let mut command = Command::new(env!("CARGO_BIN_EXE_rw"));
    for (name, _) in std::env::vars() {
        if name.starts_with("RW_") || name.starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    let mut child = command
        .arg("-C")
        .arg(directory)
        .arg(command_name)
        .args(arguments)
        .env("HOME", &nowhere)
        .env("XDG_CONFIG_HOME", &nowhere)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("rw starts");

    // The first line on stdout is the one-time link.
    let mut first_line = String::new();
    BufReader::new(child.stdout.take().expect("stdout is piped"))
        .read_line(&mut first_line)
        .expect("rw prints its link");
    let url = first_line.trim();
    let rest = url.strip_prefix("http://").unwrap_or_else(|| panic!("not a link: {url:?}"));
    let (address, path) = rest.split_once('/').expect("a path after the address");
    Serving { child, address: address.to_owned(), link: format!("/{path}") }
}

struct Reply {
    status: u16,
    head: String,
    body: String,
}

/// One HTTP/1.1 request over a fresh connection.
fn http(address: &str, request: &str) -> Reply {
    let mut stream = TcpStream::connect(address).expect("the server accepts connections");
    stream.set_read_timeout(Some(Duration::from_secs(30))).expect("a timeout can be set");
    stream.write_all(request.as_bytes()).expect("writable");
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).expect("readable");
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head.split(' ').nth(1).and_then(|code| code.parse().ok()).expect("a status line");
    Reply { status, head: head.to_ascii_lowercase(), body: body.to_owned() }
}

fn get(serving: &Serving, path: &str, cookie: Option<&str>) -> Reply {
    let cookie = cookie.map(|cookie| format!("Cookie: {cookie}\r\n")).unwrap_or_default();
    http(
        &serving.address,
        &format!(
            "GET {path} HTTP/1.1\r\nHost: {}\r\n{cookie}Connection: close\r\n\r\n",
            serving.address
        ),
    )
}

fn rpc(serving: &Serving, cookie: &str, body: &str) -> Reply {
    http(
        &serving.address,
        &format!(
            "POST /rpc HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nCookie: {cookie}\r\n\
             Content-Type: application/json\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}",
            host = serving.address,
            length = body.len(),
        ),
    )
}

/// Signs in with the one-time link and returns the session cookie.
fn sign_in(serving: &Serving) -> String {
    let reply = get(serving, &serving.link, None);
    assert_eq!(reply.status, 200, "{}", reply.head);
    reply
        .head
        .lines()
        .find_map(|line| line.strip_prefix("set-cookie: "))
        .expect("signing in sets a cookie")
        .split(';')
        .next()
        .expect("a name=value pair")
        .to_owned()
}

#[test]
fn serves_the_working_tree_diff_to_a_signed_in_browser() {
    let built = support::build("worktree");
    let serving = serve(&built.root, &[]);
    assert!(
        serving.address.starts_with("127.0.0.1:"),
        "D-27: loopback only, got {}",
        serving.address
    );

    // Nothing without signing in.
    assert_eq!(get(&serving, "/", None).status, 401);

    let cookie = sign_in(&serving);
    let port = serving.address.rsplit(':').next().expect("a port");
    assert!(cookie.starts_with(&format!("rw_session_{port}=")), "{cookie}");

    // The page.
    let page = get(&serving, "/", Some(&cookie));
    assert_eq!(page.status, 200);
    assert!(page.head.contains("content-type: text/html"));
    assert!(page.head.contains("content-security-policy: default-src 'none'"));

    // The diff the page asks for: the same document `rw diff --json` prints.
    let reply = rpc(&serving, &cookie, r#"{"jsonrpc":"2.0","id":1,"method":"subject.hunks"}"#);
    assert_eq!(reply.status, 200, "{}", reply.body);
    let response: serde_json::Value = serde_json::from_str(&reply.body).expect("JSON");
    let golden =
        std::fs::read_to_string(support::fixtures_dir().join("worktree/golden/worktree.json"))
            .expect("the golden file exists");
    let golden: serde_json::Value = serde_json::from_str(&golden).expect("JSON");
    assert_eq!(response["result"], golden);

    // The link is spent.
    assert_eq!(get(&serving, &serving.link, None).status, 403);
}

#[test]
fn each_request_sees_the_working_tree_as_it_is_now() {
    let built = support::build("worktree");
    let serving = serve(&built.root, &[]);
    let cookie = sign_in(&serving);
    let paths = || -> Vec<String> {
        let reply = rpc(&serving, &cookie, r#"{"jsonrpc":"2.0","id":1,"method":"subject.hunks"}"#);
        let response: serde_json::Value = serde_json::from_str(&reply.body).expect("JSON");
        response["result"]["files"]
            .as_array()
            .expect("files")
            .iter()
            .filter_map(|file| file["newPath"].as_str().map(str::to_owned))
            .collect()
    };

    assert!(!paths().contains(&"written-later.txt".to_owned()));
    std::fs::write(built.root.join("written-later.txt"), "new\n").expect("writable");
    assert!(paths().contains(&"written-later.txt".to_owned()), "a reload shows new work");
}

#[test]
fn serves_another_subject_on_a_chosen_port() {
    let built = support::build("subjects");
    let work = built.root.join("work");
    // Find a free port, then ask for it. Another process could take it in
    // between; that is rare enough for a test.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free port")
        .port();
    let serving = serve(&work, &["feature", "--port", &port.to_string(), "--no-open"]);
    assert_eq!(serving.address, format!("127.0.0.1:{port}"));

    let cookie = sign_in(&serving);
    let reply = rpc(&serving, &cookie, r#"{"jsonrpc":"2.0","id":1,"method":"subject.resolve"}"#);
    let response: serde_json::Value = serde_json::from_str(&reply.body).expect("JSON");
    assert_eq!(response["result"]["kind"], "branch");
    assert_eq!(response["result"]["head"]["name"], "feature");
}

#[test]
fn a_bad_subject_fails_before_the_server_starts() {
    let built = support::build("subjects");
    let output = Command::new(env!("CARGO_BIN_EXE_rw"))
        .arg("-C")
        .arg(built.root.join("work"))
        .args(["serve", "no-such-branch"])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("rw runs");
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "no link is printed");
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("no branch or revision named `no-such-branch`")
    );
}

/// One corpus, every surface: for each case in `fixtures/corpus.json`, the RPC
/// answers with exactly the document `rw diff --json` prints.
#[test]
fn the_rpc_gives_what_the_cli_prints_for_every_corpus_case() {
    let mut failures = Vec::new();
    for case in support::corpus() {
        let built = support::build(&case.fixture);
        let directory = built.root.join(&case.repository);

        let printed = rw_json(&directory, &case.subject);
        let subject: Vec<&str> = case.subject.iter().map(String::as_str).collect();
        let serving = serve(&directory, &subject);
        let cookie = sign_in(&serving);
        let reply = rpc(&serving, &cookie, r#"{"jsonrpc":"2.0","id":1,"method":"subject.hunks"}"#);
        let response: serde_json::Value = serde_json::from_str(&reply.body).expect("JSON");
        if response["result"] != printed {
            failures.push(case.name.clone());
        }
    }
    assert!(failures.is_empty(), "the RPC and `rw diff --json` disagree for: {failures:?}");
}

/// What `rw diff --json` prints for a subject.
fn rw_json(directory: &Path, subject: &[String]) -> serde_json::Value {
    let nowhere = directory.join("no-such-config-home");
    let mut command = Command::new(env!("CARGO_BIN_EXE_rw"));
    for (name, _) in std::env::vars() {
        if name.starts_with("RW_") || name.starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    let output = command
        .arg("-C")
        .arg(directory)
        .args(["diff", "--json"])
        .args(subject)
        .env("HOME", &nowhere)
        .env("XDG_CONFIG_HOME", &nowhere)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("rw runs");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).expect("JSON")
}

/// D-10: a pull request is someone else's change, so it is never resolved with
/// the working tree's settings, whichever surface asks. Here the checked-out
/// `.rw/config.toml` names another remote, where pull request 7 is different.
#[test]
fn a_pull_request_asked_for_over_rpc_ignores_the_working_trees_settings() {
    let built = support::build("subjects");
    let work = built.root.join("work");

    // A second remote whose pull request 7 holds something else.
    let decoy = built.root.join("decoy.git");
    support::git(&built.root, &["clone", "--quiet", "--bare", "origin.git", "decoy.git"]);
    let scratch = built.root.join("decoy-work");
    support::git(&built.root, &["clone", "--quiet", "decoy.git", "decoy-work"]);
    std::fs::write(scratch.join("substituted.txt"), "not the pull request\n").expect("writable");
    support::git(&scratch, &["add", "--all"]);
    support::git(&scratch, &["commit", "--quiet", "-m", "something else"]);
    support::git(&scratch, &["push", "--quiet", "--force", "origin", "HEAD:refs/pull/7/head"]);
    support::git(&work, &["remote", "add", "elsewhere", decoy.to_str().expect("UTF-8")]);

    std::fs::create_dir_all(work.join(".rw")).expect("creatable");
    std::fs::write(work.join(".rw/config.toml"), "remote = \"elsewhere\"\n").expect("writable");

    // Served on the working tree, as `rw serve` with no subject is.
    let serving = serve(&work, &[]);
    let cookie = sign_in(&serving);
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"subject.hunks","params":{"spec":{"kind":"pr","number":7}}}"#;
    let reply = rpc(&serving, &cookie, body);
    let response: serde_json::Value = serde_json::from_str(&reply.body).expect("JSON");

    let paths: Vec<&str> = response["result"]["files"]
        .as_array()
        .unwrap_or_else(|| panic!("no result: {}", reply.body))
        .iter()
        .filter_map(|file| file["newPath"].as_str())
        .collect();
    assert_eq!(paths, ["app.txt"], "the pull request from origin, not from `elsewhere`");
}

/// The `result` of a JSON-RPC call, which must not be an error.
fn result(serving: &Serving, cookie: &str, method: &str) -> serde_json::Value {
    let body = format!(r#"{{"jsonrpc":"2.0","id":1,"method":"{method}","params":{{}}}}"#);
    let reply = rpc(serving, cookie, &body);
    assert_eq!(reply.status, 200, "{}", reply.body);
    let response: serde_json::Value = serde_json::from_str(&reply.body).expect("JSON");
    assert!(response.get("error").is_none(), "{method}: {response}");
    response["result"].clone()
}

/// `rw review` finds the subject's map, says which map it is before the
/// browser opens, and serves it.
#[test]
fn review_finds_the_map_says_which_it_is_and_serves_it() {
    let built = support::build_conformance();
    let repo = &built.root;
    let subject = "spec-base..spec-head";
    let full = support::spec_dir().join("conformance/maps/full.json");
    let rw = |arguments: &[&str]| {
        let nowhere = repo.join("no-such-config-home");
        let output = Command::new(env!("CARGO_BIN_EXE_rw"))
            .arg("-C")
            .arg(repo)
            .args(arguments)
            .env("HOME", &nowhere)
            .env("XDG_CONFIG_HOME", &nowhere)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .expect("rw runs");
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    };

    // Nobody has written a map yet: the starting map, and RW says so.
    let serving = launch(repo, "review", &["--no-open", subject], &[]);
    let cookie = sign_in(&serving);
    let view = result(&serving, &cookie, "map.get");
    assert_eq!(view["source"], "starting");
    assert_eq!(view["map"]["unmapped"].as_array().expect("a list").len(), 11);
    let said = serving.stop();
    assert!(said.contains("rw: reviewing spec-head"), "{said}");
    assert!(said.contains("nobody has written a map of it yet"), "{said}");
    assert!(!repo.join(".git/rw/log.jsonl").exists(), "the log is opt-in");

    // Once one is stored, that is the map, and with the log on the review is recorded.
    rw(&["map", "draft", subject, "--from", full.to_str().expect("UTF-8")]);
    let serving = launch(repo, "review", &["--no-open", subject], &[("RW_LOG", "1")]);
    let cookie = sign_in(&serving);
    let view = result(&serving, &cookie, "map.get");
    assert_eq!(view["source"], "written");
    assert_eq!(view["revision"], "m1_5e5494f8efe6be0ec477cd5b4a42bfae");
    assert_eq!(view["report"]["valid"], true);
    // The diff comes from the same server, for the same two trees.
    let diff = result(&serving, &cookie, "subject.hunks");
    assert_eq!(diff["subject"]["head"]["tree"], view["map"]["subject"]["headTree"]);
    let said = serving.stop();
    assert!(
        said.contains("its map is revision m1_5e5494f8efe6be0ec477cd5b4a42bfae, by example-agent (example-model), Ada"),
        "{said}"
    );
    let log = std::fs::read_to_string(repo.join(".git/rw/log.jsonl")).expect("the log");
    let entry: serde_json::Value =
        serde_json::from_str(log.lines().last().expect("an entry")).expect("JSON");
    assert_eq!(entry["event"], "review.opened");
    assert_eq!(
        (&entry["map"], &entry["revision"]),
        (&"written".into(), &"m1_5e5494f8efe6be0ec477cd5b4a42bfae".into())
    );
}

/// The working tree has no map. `rw review` shows its diff and says how to
/// get one.
#[test]
fn review_of_the_working_tree_shows_its_diff_and_names_rw_snapshot() {
    let built = support::build("worktree");
    let serving = launch(&built.root, "review", &["--no-open"], &[]);
    let cookie = sign_in(&serving);
    let view = result(&serving, &cookie, "map.get");
    assert_eq!(view["source"], "none");
    let diff = result(&serving, &cookie, "subject.hunks");
    assert!(!diff["files"].as_array().expect("a list").is_empty());
    let said = serving.stop();
    assert!(said.contains("the working tree has no map"), "{said}");
    assert!(said.contains("`rw snapshot`"), "{said}");
}
