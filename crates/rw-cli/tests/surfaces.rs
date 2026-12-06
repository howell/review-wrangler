//! One corpus, every surface: what `rw` prints as text, held against what it
//! prints as JSON, for every case in `fixtures/corpus.json` (Testing RW itself
//! → Harnesses).
//!
//! The page is checked the same way in a real browser, in `web/e2e/`, and the
//! RPC in `tests/serve.rs`.

#[path = "../../rw-core/tests/support/mod.rs"]
mod support;

use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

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

fn stdout(command: &mut Command) -> Vec<u8> {
    let output = command.output().expect("rw runs");
    assert!(output.status.success(), "rw failed: {}", String::from_utf8_lossy(&output.stderr));
    output.stdout
}

/// A piece of text as the terminal must show it (Specifications → Showing
/// unusual characters). Written from the specification, not shared with `rw`.
fn shown_in_terminal(text: &str) -> String {
    let mut out = String::new();
    for character in text.chars() {
        let code = u32::from(character);
        let named = || format!("<U+{code:04X}>");
        match code {
            0x09 => out.push(character),
            0x00..=0x1F => out.push(char::from_u32(0x2400 + code).expect("a control picture")),
            0x7F => out.push('\u{2421}'),
            0x80..=0x9F => out.push_str(&named()),
            0x061C | 0x200E | 0x200F | 0x200B | 0x2060 | 0xFEFF | 0x2028 | 0x2029 => {
                out.push_str(&named());
            }
            0x202A..=0x202E | 0x2066..=0x2069 => out.push_str(&named()),
            _ => out.push(character),
        }
    }
    out
}

/// Why some text must not reach a terminal as it is, if it must not.
fn unsafe_for_a_terminal(output: &[u8]) -> Option<String> {
    let Ok(text) = std::str::from_utf8(output) else {
        return Some("it is not UTF-8".into());
    };
    let characters: Vec<char> = text.chars().collect();
    for (index, character) in characters.iter().enumerate() {
        let code = u32::from(*character);
        let allowed = match code {
            0x09 | 0x0A => true,
            // A carriage return only as part of a line's CRLF terminator.
            0x0D => characters.get(index + 1) == Some(&'\n'),
            0x00..=0x1F | 0x7F..=0x9F => false,
            0x061C | 0x200E | 0x200F | 0x200B | 0x2060 | 0xFEFF | 0x2028 | 0x2029 => false,
            0x202A..=0x202E | 0x2066..=0x2069 => false,
            _ => true,
        };
        if !allowed {
            return Some(format!("it holds U+{code:04X} at character {index}"));
        }
    }
    None
}

#[test]
fn text_output_never_passes_a_control_character_through() {
    let mut failures = Vec::new();
    for case in support::corpus() {
        let built = support::build(&case.fixture);
        let directory = built.root.join(&case.repository);
        for command in ["diff", "hunks"] {
            let output = stdout(rw(&directory).arg(command).args(&case.subject));
            if let Some(why) = unsafe_for_a_terminal(&output) {
                failures.push(format!("rw {command} for {}: {why}", case.name));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn text_output_shows_every_hunk_and_line_of_the_json() {
    let mut failures = Vec::new();
    for case in support::corpus() {
        let built = support::build(&case.fixture);
        let directory = built.root.join(&case.repository);
        let json: Value = serde_json::from_slice(&stdout(
            rw(&directory).args(["diff", "--json"]).args(&case.subject),
        ))
        .expect("JSON");
        let diff = String::from_utf8(stdout(rw(&directory).arg("diff").args(&case.subject)))
            .expect("text output is UTF-8");
        let list = String::from_utf8(stdout(rw(&directory).arg("hunks").args(&case.subject)))
            .expect("text output is UTF-8");

        // Walk the text forwards: every hunk header, then each of its lines, in order.
        let mut lines = diff.lines();
        let mut find = |wanted: &str| lines.by_ref().any(|line| line == wanted);
        for file in json["files"].as_array().expect("files") {
            for hunk in file["hunks"].as_array().expect("hunks") {
                let id = hunk["id"].as_str().expect("an ID");
                // A file too large to diff says so where its hunk is printed.
                if file["tooLarge"] == true
                    && hunk.get("modeChange").is_none()
                    && !diff
                        .lines()
                        .any(|line| line.contains(id) && line.ends_with("(too large to diff)"))
                {
                    failures.push(format!(
                        "{}: rw diff does not say hunk {id} is of a file too large to diff",
                        case.name
                    ));
                }
                if diff.matches(id).count() != 1 || list.matches(id).count() != 1 {
                    failures.push(format!("{}: hunk {id} is not printed exactly once", case.name));
                }
                // A hunk that is a change of mode says so, with both modes,
                // wherever it is printed.
                if let Some(mode) = hunk.get("modeChange") {
                    let wanted = format!(
                        "(mode {} to {})",
                        mode["old"].as_str().expect("a mode"),
                        mode["new"].as_str().expect("a mode")
                    );
                    for (command, text) in [("diff", &diff), ("hunks", &list)] {
                        let stated = text
                            .lines()
                            .any(|line| line.contains(id) && line.ends_with(wanted.as_str()));
                        if !stated {
                            failures.push(format!(
                                "{}: rw {command} does not say {wanted} for hunk {id}",
                                case.name
                            ));
                        }
                    }
                }
                for line in hunk["lines"].as_array().expect("lines") {
                    // A line that is not valid UTF-8 is shown byte for byte in
                    // text and with replacement characters in JSON; the two
                    // cannot be compared here.
                    if line["lossy"] == true {
                        continue;
                    }
                    let sign = match line["kind"].as_str() {
                        Some("added") => '+',
                        Some("removed") => '-',
                        _ => ' ',
                    };
                    let text = line["text"].as_str().expect("text");
                    let body = text.strip_suffix('\n').unwrap_or(text);
                    let body = body.strip_suffix('\r').unwrap_or(body);
                    let wanted = format!("{sign}{}", shown_in_terminal(body));
                    if !find(&wanted) {
                        failures.push(format!("{}: {id} lacks the line {wanted:?}", case.name));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// `rw … | head`: a reader that goes away ends the command quietly, whatever
/// it was printing.
#[test]
fn a_reader_that_goes_away_is_not_a_failure() {
    let built = support::build("renames");
    for arguments in [
        &["diff", "fixture-base..fixture-head"][..],
        &["diff", "--json", "fixture-base..fixture-head"],
        &["hunks", "--json", "fixture-base..fixture-head"],
        &["doctor"],
        &["doctor", "--json"],
    ] {
        let mut child = rw(&built.root)
            .args(arguments)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("rw starts");
        // Close the reading end before rw has written anything.
        drop(child.stdout.take());
        let output = child.wait_with_output().expect("rw exits");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "rw {arguments:?} failed: {stderr}");
        assert!(!stderr.contains("panicked"), "rw {arguments:?}: {stderr}");
        assert!(!stderr.contains("Broken pipe"), "rw {arguments:?}: {stderr}");
    }
}

/// D-05: a diagnostic bundle holds versions and paths, never file contents,
/// even when a settings file is what is wrong.
#[test]
fn a_doctor_bundle_quotes_nothing_from_a_settings_file() {
    let built = support::build("renames");
    let home = built.root.join("home");
    std::fs::create_dir_all(home.join(".config/rw")).expect("creatable");
    let bundle = built.root.join("bundle.json");
    let secret = "s3cr3t-token";

    // A file that does not parse; a file with an unknown key; a remote that is a URL.
    for settings in [
        format!("internal_mirror = \"https://deploy:{secret}@git.example/x\n"),
        format!("\"{secret}\" = true\n"),
        format!("remote = \"https://deploy:{secret}@git.example/x\"\n"),
    ] {
        std::fs::write(home.join(".config/rw/config.toml"), &settings).expect("writable");
        let output = rw(&built.root)
            .args(["doctor", "--bundle"])
            .arg(&bundle)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .output()
            .expect("rw runs");
        let written = std::fs::read_to_string(&bundle).expect("the bundle was written");
        assert!(!written.contains(secret), "the bundle quotes the settings file:\n{written}");
        // The terminal still says what is wrong: it is the user's own.
        let printed = String::from_utf8_lossy(&output.stdout);
        assert!(printed.contains(secret), "the terminal should say what is wrong:\n{printed}");
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(message.contains("no file contents"), "{message}");
    }
}
