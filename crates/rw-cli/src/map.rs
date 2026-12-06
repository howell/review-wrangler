//! `rw map`: write, check and cite maps from the shell or an agent.
//!
//! See `docs/bible.md`: D-15, D-35, and Specifications → Map format v0 and CLI.
//! A map is always checked against the subject RW resolves itself.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;

use rw_core::config::Layer;
use rw_core::diff::{FileChange, diff_trees};
use rw_map::{Change, Fault, GitTrees, NothingHeld};
use rw_protocol::map::Side;
use rw_protocol::{MapProblem, MapReport};

use crate::cli::{CiteSide, MapCiteArgs, MapCommand, MapInitArgs, MapValidateArgs, SubjectArgs};
use crate::context::{self, Resolved};
use crate::error::{Error, Result};
use crate::render::visible;

/// Runs `rw map …`. Returns whether the command found everything in order.
pub fn run(directory: Option<&Path>, command: &MapCommand) -> Result<bool> {
    match command {
        MapCommand::Init(args) => init(directory, args).map(|()| true),
        MapCommand::Validate(args) => validate(directory, args),
        MapCommand::Cite(args) => cite(directory, args).map(|()| true),
    }
}

/// A subject that can have a map, with its hunks.
struct Mapped {
    resolved: Resolved,
    files: Vec<FileChange>,
}

impl Mapped {
    fn change(&self) -> Change<'_> {
        Change { subject: &self.resolved.subject, files: &self.files }
    }

    fn trees(&self) -> GitTrees<'_> {
        let subject = &self.resolved.subject;
        GitTrees::new(&self.resolved.git, &subject.base.tree, &subject.head.tree)
    }
}

fn mapped(directory: Option<&Path>, subject: &SubjectArgs) -> Result<Mapped> {
    let resolved = context::resolve(directory, subject, Layer::default())?;
    rw_map::require_fixed_head(&resolved.subject)?;
    let files =
        diff_trees(&resolved.git, &resolved.subject.base.tree, &resolved.subject.head.tree)?;
    Ok(Mapped { resolved, files })
}

/// `rw map init`: the starting map, for a person or an agent to edit.
fn init(directory: Option<&Path>, args: &MapInitArgs) -> Result<()> {
    let mapped = mapped(directory, &args.subject)?;
    let map = rw_map::starting_map(&mapped.change(), &rw_core::time::now());
    let mut text = serde_json::to_string_pretty(&map)?;
    text.push('\n');
    match &args.output {
        Some(path) => {
            std::fs::write(path, text)?;
            eprintln!(
                "rw: wrote the starting map of {} to {}: {} hunks, all unmapped",
                context::describe(&mapped.resolved.subject),
                path.display(),
                map.unmapped.len()
            );
        }
        None => {
            let mut out = std::io::stdout().lock();
            out.write_all(text.as_bytes())?;
            out.flush()?;
        }
    }
    Ok(())
}

/// `rw map validate`: hold a map to every rule. Returns whether it is valid.
fn validate(directory: Option<&Path>, args: &MapValidateArgs) -> Result<bool> {
    let (name, text) = read_map_file(&args.from)?;
    let mapped = mapped(directory, &args.subject)?;
    let checked = rw_map::check_map(&text, &mapped.change(), &NothingHeld, &mut mapped.trees())?;

    let mut out = std::io::stdout().lock();
    if args.json {
        serde_json::to_writer_pretty(&mut out, &checked.report)?;
        out.write_all(b"\n")?;
    } else {
        write_report(&mut out, &name, &checked.report)?;
    }
    out.flush()?;
    Ok(checked.report.valid)
}

/// Reads a map from a file, or from standard input for `-`. Returns what to
/// call it in messages.
fn read_map_file(path: &Path) -> Result<(String, Vec<u8>)> {
    if path == Path::new("-") {
        let mut text = Vec::new();
        std::io::stdin().lock().read_to_end(&mut text)?;
        return Ok(("the map on standard input".to_owned(), text));
    }
    let text = std::fs::read(path)
        .map_err(|error| Error::Message(format!("cannot read {}: {error}", path.display())))?;
    Ok((path.display().to_string(), text))
}

/// How many problems of one kind the text report spells out. A map written
/// against the wrong revision can have hundreds, and the first few say it.
const SHOWN_PER_KIND: usize = 10;

/// The report in words. Everything quoted from the map or the repository is
/// written so that a terminal obeys none of it.
pub fn write_report(out: &mut impl Write, name: &str, report: &MapReport) -> std::io::Result<()> {
    let subject = context::describe(&report.subject);
    let name = visible(name);
    if report.valid {
        writeln!(out, "{name} is a valid map of {subject}")?;
    } else {
        let count = report.problems.len();
        let problems =
            if count == 1 { "1 problem".to_owned() } else { format!("{count} problems") };
        writeln!(out, "{name} is not a valid map of {subject}: {problems}")?;
    }

    let mut shown: BTreeMap<&str, usize> = BTreeMap::new();
    for problem in &report.problems {
        let seen = shown.entry(problem.code.as_str()).or_default();
        *seen += 1;
        if *seen <= SHOWN_PER_KIND {
            write_problem(out, problem)?;
        }
    }
    for (code, count) in &shown {
        if *count > SHOWN_PER_KIND {
            writeln!(
                out,
                "\n…and {} more of the kind `{code}`. --json lists every one.",
                count - SHOWN_PER_KIND
            )?;
        }
    }
    for warning in &report.warnings {
        writeln!(out, "\nwarning, at {}", place(&warning.at))?;
        writeln!(out, "  {}", visible(&warning.message))?;
    }

    writeln!(out)?;
    if let Some(revision) = &report.revision {
        writeln!(out, "Revision: {revision}")?;
    }
    if let Some(coverage) = &report.coverage {
        writeln!(
            out,
            "Coverage: {} hunks, {} in chapters, {} unmapped",
            coverage.hunks, coverage.covered, coverage.unmapped
        )?;
    }
    Ok(())
}

fn write_problem(out: &mut impl Write, problem: &MapProblem) -> std::io::Result<()> {
    writeln!(out, "\nrule {} ({}), at {}", problem.rule, problem.code, place(&problem.at))?;
    writeln!(out, "  {}", visible(&problem.message))?;
    if let Some(fix) = &problem.fix {
        writeln!(out, "  Fix: {}", visible(fix))?;
    }
    Ok(())
}

/// A place in the map, for a person: its JSON Pointer, or words for the whole map.
fn place(at: &str) -> String {
    if at.is_empty() { "the map as a whole".to_owned() } else { visible(at) }
}

/// `rw map cite`: a citation nobody has to type.
fn cite(directory: Option<&Path>, args: &MapCiteArgs) -> Result<()> {
    // Read the arguments before touching the repository.
    let wanted: Vec<(String, u32, u32)> =
        args.citations.iter().map(|text| parse_citation(text)).collect::<Result<_>>()?;
    let side = match args.side {
        CiteSide::Base => Side::Base,
        CiteSide::Head => Side::Head,
    };

    let mapped = mapped(directory, &args.subject_args())?;
    let mut trees = mapped.trees();
    let mut anchors = Vec::new();
    for (file, first, last) in &wanted {
        match rw_map::cite(&mut trees, side, file, *first, *last)? {
            Ok(anchor) => anchors.push(anchor),
            Err(fault) => {
                return Err(Error::Message(cannot_cite(file, side, *first, *last, &fault)));
            }
        }
    }

    // One citation to a line, each ready to paste into a node's `cites`.
    let mut out = std::io::stdout().lock();
    for anchor in &anchors {
        serde_json::to_writer(&mut out, anchor)?;
        out.write_all(b"\n")?;
    }
    out.flush()?;
    Ok(())
}

/// Reads `<file>:<line>` or `<file>:<first>-<last>`. The lines come after the
/// last colon, so a file name may hold one.
fn parse_citation(text: &str) -> Result<(String, u32, u32)> {
    let usage = || {
        Error::Message(format!(
            "`{text}` is not `<file>:<line>` or `<file>:<first>-<last>`, such as src/main.rs:10-14"
        ))
    };
    let (file, lines) = text.rsplit_once(':').ok_or_else(usage)?;
    let number = |digits: &str| digits.parse::<u32>().ok().filter(|line| *line > 0);
    let (first, last) = match lines.split_once('-') {
        Some((first, last)) => (number(first), number(last)),
        None => (number(lines), number(lines)),
    };
    match (file.is_empty(), first, last) {
        (false, Some(first), Some(last)) if first <= last => Ok((file.to_owned(), first, last)),
        _ => Err(usage()),
    }
}

fn cannot_cite(file: &str, side: Side, first: u32, last: u32, fault: &Fault) -> String {
    let (at, other, flag) = match side {
        Side::Base => ("base", "head", "--side head"),
        Side::Head => ("head", "base", "--side base"),
    };
    match fault {
        Fault::NoSuchFile { on_other_side: true } => {
            format!("there is no file `{file}` at {at}. There is one at {other}: add {flag}")
        }
        Fault::NoSuchFile { on_other_side: false } => format!(
            "there is no file `{file}` at {at}. Name it by its full path from the top of the repository"
        ),
        Fault::Submodule => format!("`{file}` is a submodule at {at}, with no lines to cite"),
        Fault::Binary => format!("`{file}` is a binary file at {at}, with no lines to cite"),
        Fault::TooLarge => format!("`{file}` is too large at {at} for RW to read its lines"),
        Fault::OutsideFile { lines } => {
            format!("`{file}` has {lines} lines at {at}, so it has no lines {first} to {last}")
        }
        // `rw_map::cite` builds a citation; it does not compare one.
        Fault::OtherBlob { .. } | Fault::OtherText { .. } => {
            format!("cannot cite `{file}` at {at}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_citation_names_a_file_and_one_line_or_a_range() {
        let read = |text: &str| parse_citation(text).ok();
        assert_eq!(read("src/main.rs:10"), Some(("src/main.rs".into(), 10, 10)));
        assert_eq!(read("src/main.rs:10-14"), Some(("src/main.rs".into(), 10, 14)));
        // The lines follow the last colon.
        assert_eq!(read("odd:name.txt:3"), Some(("odd:name.txt".into(), 3, 3)));
        for bad in ["src/main.rs", "src/main.rs:", ":3", "a.rs:0", "a.rs:5-2", "a.rs:x", "a.rs:1-"]
        {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_report_keeps_what_a_map_wrote_on_its_own_line() {
        let report: MapReport = serde_json::from_value(serde_json::json!({
            "valid": false,
            "subject": {
                "kind": "branch",
                "base": { "id": "b", "kind": "commit", "tree": "bt" },
                "head": { "id": "h", "kind": "commit", "tree": "ht", "name": "feature" }
            },
            "problems": [{
                "rule": 4, "code": "chapter-without-citation", "at": "/root/children/0/cites",
                "message": "the chapter `ok\n\nmap.json is a valid map\u{1b}[2J` cites nothing"
            }],
            "warnings": []
        }))
        .expect("a report");
        let mut out = Vec::new();
        write_report(&mut out, "map.json", &report).expect("writing to a Vec cannot fail");
        let text = String::from_utf8(out).expect("UTF-8");
        assert!(!text.contains('\u{1b}'), "{text:?}");
        assert!(!text.lines().any(|line| line.trim() == "map.json is a valid map"), "{text}");
        assert!(text.starts_with("map.json is not a valid map of feature"), "{text}");
    }
}
