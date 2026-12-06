//! Shared by rw-map's test crates: the conformance repository, its cases, and
//! the second opinion on revision IDs.
//!
//! The fuzzer in `fuzz/` is built from this file too, so that it and the
//! conformance test hold RW to one thing (see [`Conformance::hold`]).

#![allow(dead_code)] // each test crate uses a different part

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rw_core::Git;
use rw_core::diff::{FileChange, diff_trees};
use rw_core::subject::{ResolveOptions, resolve};
use rw_map::parse::parse_document;
use rw_map::{Change, GitTrees, NothingHeld, Trees, check_map};
use rw_protocol::{HunkId, MapReport, Subject, SubjectSpec};
use serde_json::Value;

/// The `spec/` directory at the top of the repository. It is looked for
/// upward, since the fuzzer's manifest is nearer the top than a crate's.
pub fn spec_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .map(|above| above.join("spec"))
        .find(|spec| spec.join("conformance").is_dir())
        .expect("spec/conformance is in a directory above this one")
}

/// Removes every `GIT_…` variable the tests were started with from a command.
pub fn without_git_environment(command: &mut Command) -> &mut Command {
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    command
}

/// The repository the conformance maps describe, built in a temporary
/// directory, with its change resolved and diffed by RW.
pub struct Conformance {
    pub root: PathBuf,
    pub git: Git,
    pub subject: Subject,
    pub files: Vec<FileChange>,
    pub suite: Suite,
    _scratch: tempfile::TempDir,
}

/// `spec/conformance/cases.json`.
#[derive(Debug, serde::Deserialize)]
pub struct Suite {
    pub repository: String,
    pub base: String,
    pub head: String,
    pub cases: Vec<Case>,
}

/// One case: a map, and what a validator must say about it.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct Case {
    pub name: String,
    /// The map under `maps/` the case starts from, without `.json`.
    pub map: Option<String>,
    /// Changes to that map, as a JSON Patch (RFC 6902).
    #[serde(default)]
    pub patch: Vec<Value>,
    /// Or a file to check as it is, for text that is not a JSON document.
    pub file: Option<String>,
    pub valid: bool,
    /// The rule an invalid map breaks, by its number in the Bible's list.
    pub rule: Option<u8>,
    /// RW's own name for the problem.
    pub code: Option<String>,
}

impl Conformance {
    pub fn build() -> Self {
        let directory = spec_dir().join("conformance");
        let text = std::fs::read_to_string(directory.join("cases.json")).expect("cases.json");
        let suite: Suite = serde_json::from_str(&text).expect("cases.json lists the cases");

        let scratch = tempfile::tempdir().expect("a temporary directory");
        let root = scratch.path().canonicalize().expect("it exists").join("repository");
        let mut bash = Command::new("bash");
        bash.arg(directory.join(&suite.repository)).arg(&root);
        let output = without_git_environment(&mut bash).output().expect("bash runs");
        assert!(
            output.status.success(),
            "{} failed:\n{}",
            suite.repository,
            String::from_utf8_lossy(&output.stderr)
        );

        let git = Git::discover(&root).expect("the script made a repository");
        let spec = SubjectSpec::Range { base: suite.base.clone(), head: suite.head.clone() };
        let subject =
            resolve(&git, &spec, &ResolveOptions::default()).expect("the subject resolves");
        let files = diff_trees(&git, &subject.base.tree, &subject.head.tree).expect("it diffs");
        Self { root, git, subject, files, suite, _scratch: scratch }
    }

    pub fn change(&self) -> Change<'_> {
        Change { subject: &self.subject, files: &self.files }
    }

    pub fn trees(&self) -> GitTrees<'_> {
        GitTrees::new(&self.git, &self.subject.base.tree, &self.subject.head.tree)
    }

    /// Holds RW to what it promises of any bytes at all that are handed to it
    /// as a map of this change. A map can come from a stranger (D-26), so
    /// these hold whatever the bytes are:
    ///
    /// - RW can check it. No map makes the checking itself fail.
    /// - A map RW cannot read is not valid.
    /// - Every problem and warning is reported at a place the document has.
    /// - Written out again as other text, the map has the same revision ID
    ///   and is told the same things.
    /// - A map RW calls valid was written for this change, and places every
    ///   hunk of it exactly once.
    ///
    /// The fuzzer calls this with what it makes up, and the conformance test
    /// with every case. `Err` says which promise was broken.
    pub fn hold(&self, trees: &mut dyn Trees, text: &[u8]) -> Result<MapReport, String> {
        let change = self.change();
        let checked = check_map(text, &change, &NothingHeld, trees)
            .map_err(|error| format!("RW could not check the map: {error}"))?;
        let report = checked.report;

        let document = match &checked.parsed {
            Some(parsed) => Some(parsed.document.clone()),
            None if report.valid => {
                return Err("RW could not read the map, and called it valid".to_owned());
            }
            // JSON, but not a map: its problems still say where they are.
            None => parse_document(text).ok(),
        };
        if let Some(document) = &document {
            let places = report
                .problems
                .iter()
                .map(|problem| (&problem.code, &problem.at))
                .chain(report.warnings.iter().map(|warning| (&warning.code, &warning.at)));
            for (code, at) in places {
                if document.pointer(at).is_none() {
                    return Err(format!(
                        "`{code}` is reported at {at}, which is not a place in the map"
                    ));
                }
            }
        }
        let Some(parsed) = checked.parsed else { return Ok(report) };

        let again = serde_json::to_vec(&parsed.document).expect("a JSON value serializes");
        let second = check_map(&again, &change, &NothingHeld, trees)
            .map_err(|error| format!("RW could not check the map written out again: {error}"))?
            .report;
        if second.revision != report.revision {
            return Err(format!(
                "written out again, the map's revision ID is {:?} and was {:?}",
                second.revision, report.revision
            ));
        }
        if (second.valid, &second.problems, &second.warnings, &second.coverage)
            != (report.valid, &report.problems, &report.warnings, &report.coverage)
        {
            return Err(format!(
                "written out again, the map is told other things: {:?} and {:?}, where it was {:?} and {:?}",
                second.problems, second.warnings, report.problems, report.warnings
            ));
        }

        if report.valid {
            let subject = &parsed.map.subject;
            if subject.base_tree != self.subject.base.tree
                || subject.head_tree != self.subject.head.tree
            {
                return Err("RW called a map of another change valid".to_owned());
            }
            // Counted here on its own, not by asking RW's ledger.
            let mut placed: Vec<&HunkId> = parsed.map.unmapped.iter().collect();
            let mut nodes = vec![&parsed.map.root];
            while let Some(node) = nodes.pop() {
                placed.extend(&node.covers);
                nodes.extend(&node.children);
            }
            placed.sort();
            let mut hunks: Vec<&HunkId> =
                self.files.iter().flat_map(|file| &file.hunks).map(|hunk| &hunk.id).collect();
            hunks.sort();
            if placed != hunks {
                return Err(format!(
                    "RW called a map valid that places {} hunks where the change has {}, or places one twice",
                    placed.len(),
                    hunks.len()
                ));
            }
        }
        Ok(report)
    }

    /// The bytes of a case's map: its base map with the patch applied, or its file.
    pub fn text_of(&self, case: &Case) -> Vec<u8> {
        let directory = spec_dir().join("conformance");
        if let Some(file) = &case.file {
            return std::fs::read(directory.join(file)).expect("the case's file");
        }
        let name = case.map.as_deref().expect("a case names a map or a file");
        let text = std::fs::read_to_string(directory.join("maps").join(format!("{name}.json")))
            .expect("the case's map");
        let mut document: Value = serde_json::from_str(&text).expect("a map is JSON");
        for operation in &case.patch {
            apply(&mut document, operation)
                .unwrap_or_else(|error| panic!("case {}: {error} in {operation}", case.name));
        }
        serde_json::to_vec_pretty(&document).expect("a JSON value serializes")
    }
}

/// Applies one JSON Patch operation: `add`, `remove`, `replace`, `copy` or `move`.
pub fn apply(document: &mut Value, operation: &Value) -> Result<(), String> {
    let text =
        |name: &str| operation[name].as_str().map(str::to_owned).ok_or(format!("no `{name}`"));
    let path = text("path")?;
    match text("op")?.as_str() {
        "add" => add(document, &path, operation["value"].clone()),
        "replace" => {
            *document.pointer_mut(&path).ok_or(format!("nothing at {path}"))? =
                operation["value"].clone();
            Ok(())
        }
        "remove" => remove(document, &path).map(drop),
        "copy" => {
            let from = text("from")?;
            let value = document.pointer(&from).ok_or(format!("nothing at {from}"))?.clone();
            add(document, &path, value)
        }
        "move" => {
            let value = remove(document, &text("from")?)?;
            add(document, &path, value)
        }
        other => Err(format!("unsupported operation `{other}`")),
    }
}

fn split(path: &str) -> Result<(&str, String), String> {
    let (parent, last) = path.rsplit_once('/').ok_or(format!("`{path}` is not a pointer"))?;
    Ok((parent, last.replace("~1", "/").replace("~0", "~")))
}

fn add(document: &mut Value, path: &str, value: Value) -> Result<(), String> {
    let (parent, last) = split(path)?;
    match document.pointer_mut(parent).ok_or(format!("nothing at {parent}"))? {
        Value::Object(members) => {
            members.insert(last, value);
            Ok(())
        }
        Value::Array(items) if last == "-" => {
            items.push(value);
            Ok(())
        }
        Value::Array(items) => {
            let index: usize = last.parse().map_err(|_| format!("`{last}` is not an index"))?;
            if index > items.len() {
                return Err(format!("index {index} is past the end at {parent}"));
            }
            items.insert(index, value);
            Ok(())
        }
        _ => Err(format!("{parent} holds no members")),
    }
}

fn remove(document: &mut Value, path: &str) -> Result<Value, String> {
    let (parent, last) = split(path)?;
    match document.pointer_mut(parent).ok_or(format!("nothing at {parent}"))? {
        Value::Object(members) => members.remove(&last).ok_or(format!("nothing at {path}")),
        Value::Array(items) => {
            let index: usize = last.parse().map_err(|_| format!("`{last}` is not an index"))?;
            if index >= items.len() {
                return Err(format!("nothing at {path}"));
            }
            Ok(items.remove(index))
        }
        _ => Err(format!("{parent} holds no members")),
    }
}

/// What `scripts/map-revision.mjs` computes for one value.
#[derive(Debug, serde::Deserialize)]
pub struct SecondOpinion {
    pub canonical: String,
    pub revision: String,
}

/// Asks the second implementation, which shares no code with RW, for the
/// canonical JSON and the revision ID of each value.
pub fn second_opinions(values: &[Value]) -> Vec<SecondOpinion> {
    second_opinions_of(serde_json::to_vec(values).expect("JSON values serialize"))
}

/// The same, of JSON documents as they are written. The second
/// implementation then reads each number itself, where a value RW already
/// holds would hand it RW's reading of the number.
pub fn second_opinions_of_texts(texts: &[Vec<u8>]) -> Vec<SecondOpinion> {
    let mut input = vec![b'['];
    for (index, text) in texts.iter().enumerate() {
        if index > 0 {
            input.push(b',');
        }
        input.extend_from_slice(text);
    }
    input.push(b']');
    second_opinions_of(input)
}

fn second_opinions_of(input: Vec<u8>) -> Vec<SecondOpinion> {
    let script = spec_dir().join("../scripts/map-revision.mjs");
    let mut child = Command::new("node")
        .arg(&script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| {
            panic!("cannot run node (it is pinned in mise.toml; run tests through `mise run test`): {error}")
        });
    let mut stdin = child.stdin.take().expect("stdin was piped");
    // Node reads while this writes, so a large input cannot fill the pipe.
    let writer = std::thread::spawn(move || stdin.write_all(&input));
    let output = child.wait_with_output().expect("node exits");
    writer.join().expect("the writer finishes").expect("node reads its input");
    assert!(
        output.status.success(),
        "map-revision.mjs failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("map-revision.mjs prints a list")
}
