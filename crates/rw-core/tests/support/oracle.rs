//! Second opinions on a diff (Testing RW itself → Harnesses → "Second opinions").
//!
//! Each check holds RW's hunks against something that does not share RW's
//! code: a line-by-line application written here, `git apply`, and a second
//! implementation of the hunk-ID encoding in `scripts/hunk-id.mjs`.
//!
//! They take a subject's file changes as RW computed them, so the fixture
//! corpus, generated inputs and real pull requests all go through the same
//! three checks.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use rw_core::diff::{FileChange, Hunk};
use rw_protocol::LineKind;

use super::{fixtures_dir, without_git_environment};

const MODE_GITLINK: u32 = 0o160000;

/// Splits content into lines, each keeping its `\n`. Written out here and not
/// taken from RW, so that a mistake in RW's splitting shows up as a failure.
fn lines(content: &[u8]) -> Vec<&[u8]> {
    let mut found = Vec::new();
    let mut start = 0;
    for (index, byte) in content.iter().enumerate() {
        if *byte == b'\n' {
            found.push(&content[start..=index]);
            start = index + 1;
        }
    }
    if start < content.len() {
        found.push(&content[start..]);
    }
    found
}

/// Applies hunks to a file's old content, the way a patch tool would, and
/// returns the result. Fails if a hunk does not fit the old content.
pub fn apply(old: &[u8], hunks: &[Hunk]) -> Result<Vec<u8>, String> {
    let old = lines(old);
    let mut out = Vec::new();
    let mut cursor = 0usize;
    for hunk in hunks.iter().filter(|hunk| !hunk.lines.is_empty()) {
        // A hunk that spans no old lines is numbered by the line it follows.
        let start = if hunk.old_lines == 0 { hunk.old_start } else { hunk.old_start - 1 } as usize;
        if start < cursor || start > old.len() {
            return Err(format!("hunk {} starts at old line {start}, out of place", hunk.id));
        }
        for line in &old[cursor..start] {
            out.extend_from_slice(line);
        }
        cursor = start;
        let (mut old_seen, mut new_seen) = (0u32, 0u32);
        for line in &hunk.lines {
            if line.kind != LineKind::Added {
                match old.get(cursor) {
                    Some(present) if *present == line.content.as_slice() => {}
                    _ => {
                        return Err(format!(
                            "hunk {}: old line {} is not what the hunk says it is",
                            hunk.id,
                            cursor + 1
                        ));
                    }
                }
                if line.old_number != Some(cursor as u32 + 1) {
                    return Err(format!("hunk {}: an old line is misnumbered", hunk.id));
                }
                cursor += 1;
                old_seen += 1;
            }
            if line.kind != LineKind::Removed {
                out.extend_from_slice(&line.content);
                new_seen += 1;
            }
        }
        if (old_seen, new_seen) != (hunk.old_lines, hunk.new_lines) {
            return Err(format!("hunk {}: its line counts do not match its lines", hunk.id));
        }
    }
    for line in &old[cursor..] {
        out.extend_from_slice(line);
    }
    Ok(out)
}

/// A name for a file change in messages.
fn name(change: &FileChange) -> String {
    let side = change.new.as_ref().or(change.old.as_ref());
    side.map_or_else(String::new, |side| String::from_utf8_lossy(&side.path).into_owned())
}

/// Whether a change has content RW diffs line by line: not binary, not too
/// large, not a submodule.
fn is_text(change: &FileChange) -> bool {
    let gitlink = |side: &Option<rw_core::diff::FileSide>| {
        side.as_ref().is_some_and(|side| side.mode == MODE_GITLINK)
    };
    !change.binary && !change.too_large && !gitlink(&change.old) && !gitlink(&change.new)
}

/// Runs git in a repository and returns its raw standard output.
fn git_bytes(repo: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut git = Command::new("git");
    git.arg("-C").arg(repo).args(args);
    let output = without_git_environment(&mut git)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(output.stdout)
}

/// Invariant: applying a file's hunks to its old content gives its new
/// content, byte for byte. Returns one message per file where it does not.
pub fn check_hunks_apply(repo: &Path, changes: &[FileChange]) -> Vec<String> {
    let mut failures = Vec::new();
    for change in changes.iter().filter(|change| is_text(change)) {
        let content = |side: &Option<rw_core::diff::FileSide>| match side {
            Some(side) => git_bytes(repo, &["cat-file", "blob", &side.blob]),
            None => Ok(Vec::new()),
        };
        let (old, new) = match (content(&change.old), content(&change.new)) {
            (Ok(old), Ok(new)) => (old, new),
            (Err(error), _) | (_, Err(error)) => {
                failures.push(format!("{}: {error}", name(change)));
                continue;
            }
        };
        match apply(&old, &change.hunks) {
            Ok(result) if result == new => {}
            Ok(_) => failures.push(format!(
                "{}: its hunks applied to the old content do not give the new content",
                name(change)
            )),
            Err(error) => failures.push(format!("{}: {error}", name(change))),
        }
    }
    failures
}

/// Second opinion: `git apply` accepts RW's hunks as a patch, and applying
/// them to each file's old blob yields its new blob and its new mode.
///
/// Every text file with changed lines, and every file with a hunk for a
/// change of mode, goes into one patch under a stand-in path. The patch is
/// applied to a scratch index that holds the old blobs. A mode reaches the
/// patch only from RW's mode hunk, so a missing or wrong one shows up here.
pub fn check_git_apply(repo: &Path, changes: &[FileChange]) -> Vec<String> {
    let has_lines = |change: &FileChange| {
        is_text(change) && change.hunks.iter().any(|hunk| !hunk.lines.is_empty())
    };
    let mode_change = |change: &FileChange| change.hunks.iter().find_map(|hunk| hunk.mode_change);
    // Whether git's own listing of the two trees says the mode differs.
    let mode_differs = |change: &FileChange| match (&change.old, &change.new) {
        (Some(old), Some(new)) => old.mode != new.mode,
        _ => false,
    };
    let patched: Vec<&FileChange> =
        changes.iter().filter(|change| has_lines(change) || mode_differs(change)).collect();
    if patched.is_empty() {
        return Vec::new();
    }

    let scratch = tempfile::tempdir().expect("a temporary directory");
    let index = scratch.path().join("index");
    let mut entries = Vec::new();
    let mut patch = Vec::new();
    for (number, change) in patched.iter().enumerate() {
        let path = format!("f{number}");
        if let Some(old) = &change.old {
            entries
                .extend_from_slice(format!("{:06o} {}\t{path}\n", old.mode, old.blob).as_bytes());
        }
        writeln!(patch, "diff --git a/{path} b/{path}").expect("writable");
        match (&change.old, &change.new, mode_change(change)) {
            (None, Some(new), _) => writeln!(patch, "new file mode {:06o}", new.mode),
            (Some(old), None, _) => writeln!(patch, "deleted file mode {:06o}", old.mode),
            (Some(_), Some(_), Some((old_mode, new_mode))) => {
                writeln!(patch, "old mode {old_mode:06o}\nnew mode {new_mode:06o}")
            }
            _ => Ok(()),
        }
        .expect("writable");
        if !has_lines(change) {
            // A change of mode alone: the patch ends with its header.
            continue;
        }
        let side = |present: bool, prefix: &str| {
            if present { format!("{prefix}/{path}") } else { "/dev/null".to_owned() }
        };
        writeln!(patch, "--- {}", side(change.old.is_some(), "a")).expect("writable");
        writeln!(patch, "+++ {}", side(change.new.is_some(), "b")).expect("writable");
        for hunk in change.hunks.iter().filter(|hunk| !hunk.lines.is_empty()) {
            let range = |start: u32, count: u32| {
                if count == 1 { start.to_string() } else { format!("{start},{count}") }
            };
            writeln!(
                patch,
                "@@ -{} +{} @@",
                range(hunk.old_start, hunk.old_lines),
                range(hunk.new_start, hunk.new_lines)
            )
            .expect("writable");
            for line in &hunk.lines {
                patch.push(match line.kind {
                    LineKind::Context => b' ',
                    LineKind::Removed => b'-',
                    LineKind::Added => b'+',
                });
                patch.extend_from_slice(&line.content);
                if !line.content.ends_with(b"\n") {
                    patch.extend_from_slice(b"\n\\ No newline at end of file\n");
                }
            }
        }
    }

    // What git said on standard error, even when it succeeded.
    let said = std::cell::RefCell::new(String::new());
    let run = |args: &[&str], input: &[u8]| -> Result<Vec<u8>, String> {
        let mut git = Command::new("git");
        git.arg("-C").arg(repo).args(args);
        let mut child = without_git_environment(&mut git)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_INDEX_FILE", &index)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("cannot run git: {error}"))?;
        // git may stop reading early when it rejects the patch.
        let _ = child.stdin.take().expect("piped").write_all(input);
        let output = child.wait_with_output().map_err(|error| error.to_string())?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !stderr.trim().is_empty() {
            said.borrow_mut().push_str(&format!("[git {}] {} ", args[0], stderr.trim()));
        }
        Ok(output.stdout)
    };

    if let Err(error) = run(&["update-index", "--index-info"], &entries) {
        return vec![format!("cannot stage the old blobs: {error}")];
    }
    // `--cached` applies to the index alone. Whitespace is never RW's business.
    if let Err(error) = run(&["apply", "--cached", "--whitespace=nowarn", "-p1", "-"], &patch) {
        let hint = error.lines().take(4).collect::<Vec<_>>().join(" | ");
        return vec![format!("git apply refuses RW's hunks: {hint}")];
    }
    let listed = match run(&["ls-files", "--stage", "-z"], b"") {
        Ok(listed) => listed,
        Err(error) => return vec![format!("cannot list the result: {error}")],
    };
    // Each record is "<mode> <blob> <stage>\t<path>".
    let result: BTreeMap<String, (String, String)> = listed
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
        .filter_map(|record| {
            let record = String::from_utf8_lossy(record).into_owned();
            let (meta, path) = record.split_once('\t')?;
            let mut meta = meta.split(' ');
            Some((path.to_owned(), (meta.next()?.to_owned(), meta.next()?.to_owned())))
        })
        .collect();

    let mut failures = Vec::new();
    for (number, change) in patched.iter().enumerate() {
        let got = result.get(&format!("f{number}"));
        let want =
            change.new.as_ref().map(|side| (format!("{:06o}", side.mode), side.blob.clone()));
        // A binary file that also changed mode is in the patch for its mode
        // alone: a patch of lines cannot carry its new content.
        let content_patched = has_lines(change)
            || change.old.as_ref().map(|side| &side.blob)
                == change.new.as_ref().map(|side| &side.blob);
        let agrees = match (got, &want) {
            (Some(got), Some(want)) if !content_patched => got.0 == want.0,
            (got, want) => got == want.as_ref(),
        };
        if !agrees {
            failures.push(format!(
                "{}: git apply gives mode and blob {got:?}, the head has {want:?}",
                name(change)
            ));
        }
    }
    if !failures.is_empty() {
        // Enough to tell a wrong hunk from a git that did something else.
        let version = run(&["--version"], b"").unwrap_or_default();
        let shown: String = String::from_utf8_lossy(&listed).chars().take(160).collect();
        failures.push(format!(
            "(for the above: {}; {} entries staged, {} listed after the patch, starting {:?}; git said: {:?})",
            String::from_utf8_lossy(&version).trim(),
            entries.iter().filter(|byte| **byte == b'\n').count(),
            result.len(),
            shown.replace('\0', "|"),
            said.borrow().trim()
        ));
    }
    failures
}

/// Second opinion: every hunk ID, recomputed from the Bible's encoding by
/// `scripts/hunk-id.mjs`, which shares no code with RW. The script works out
/// each hunk's occurrence index itself, so that rule is checked too.
pub fn check_hunk_ids(changes: &[FileChange]) -> Vec<String> {
    let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    let files: Vec<serde_json::Value> = changes
        .iter()
        .map(|change| {
            let path = |side: &Option<rw_core::diff::FileSide>| {
                side.as_ref().map_or_else(String::new, |side| hex(&side.path))
            };
            let blob = |side: &Option<rw_core::diff::FileSide>| {
                side.as_ref().map_or_else(String::new, |side| side.blob.clone())
            };
            let hunks: Vec<serde_json::Value> = change
                .hunks
                .iter()
                .map(|hunk| {
                    if let Some((old_mode, new_mode)) = hunk.mode_change {
                        return serde_json::json!({
                            "oldMode": format!("{old_mode:06o}"),
                            "newMode": format!("{new_mode:06o}"),
                        });
                    }
                    let of = |kind: LineKind| -> Vec<String> {
                        hunk.lines
                            .iter()
                            .filter(|line| line.kind == kind)
                            .map(|line| hex(&line.content))
                            .collect()
                    };
                    serde_json::json!({ "removed": of(LineKind::Removed), "added": of(LineKind::Added) })
                })
                .collect();
            serde_json::json!({
                "oldPath": path(&change.old),
                "newPath": path(&change.new),
                "oldBlob": blob(&change.old),
                "newBlob": blob(&change.new),
                "hunks": hunks,
            })
        })
        .collect();

    let script = fixtures_dir().join("../scripts/hunk-id.mjs");
    let mut child = match Command::new("node")
        .arg(&script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            return vec![format!(
                "cannot run node (it is pinned in mise.toml; run tests through `mise run test`): {error}"
            )];
        }
    };
    let input = serde_json::to_vec(&files).expect("serializable");
    let _ = child.stdin.take().expect("piped").write_all(&input);
    let output = child.wait_with_output().expect("node exits");
    if !output.status.success() {
        return vec![format!("hunk-id.mjs failed: {}", String::from_utf8_lossy(&output.stderr))];
    }
    let recomputed: Vec<Vec<String>> = match serde_json::from_slice(&output.stdout) {
        Ok(ids) => ids,
        Err(error) => return vec![format!("hunk-id.mjs printed something else: {error}")],
    };

    let mut failures = Vec::new();
    for (change, ids) in changes.iter().zip(&recomputed) {
        let ours: Vec<&str> = change.hunks.iter().map(|hunk| hunk.id.as_str()).collect();
        if ours != ids.iter().map(String::as_str).collect::<Vec<_>>() {
            failures.push(format!(
                "{}: RW gives {ours:?}, the second implementation gives {ids:?}",
                name(change)
            ));
        }
    }
    if recomputed.len() != changes.len() {
        failures.push("the second implementation answered for a different number of files".into());
    }
    failures
}

/// All three checks on one subject's changes.
pub fn check_all(repo: &Path, changes: &[FileChange]) -> Vec<String> {
    let mut failures = check_hunks_apply(repo, changes);
    failures.extend(check_git_apply(repo, changes));
    failures.extend(check_hunk_ids(changes));
    failures
}
