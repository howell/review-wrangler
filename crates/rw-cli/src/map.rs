//! `rw map`: write, check, store and read maps from the shell or an agent.
//!
//! See `docs/bible.md`: D-15, D-17, D-18, D-35, and Specifications → Map
//! format v0 and CLI. A map is always checked against the subject RW resolves
//! itself.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;

use rw_core::config::Layer;
use rw_core::diff::{FileChange, Hunk, diff_trees};
use rw_core::log::Log;
use rw_map::rules::describe_hunk;
use rw_map::store::{describe_authors, history, written_tip};
use rw_map::{Change, Fault, GitTrees, Store, Stored};
use rw_protocol::map::{BodyItem, MapNode, Risk, Side, SnippetAnchor, Trust};
use rw_protocol::{HunkId, MapProblem, MapReport, MapRevision, MapRevisionSummary, MapRevisions};
use serde_json::json;

use crate::cli::{
    CiteSide, MapCiteArgs, MapCommand, MapDraftArgs, MapExportArgs, MapInitArgs, MapLogArgs,
    MapShowArgs, MapValidateArgs, SubjectArgs,
};
use crate::context::{self, Resolved};
use crate::error::{Error, Result};
use crate::render::visible;

/// Runs `rw map …`. Returns whether the command found everything in order.
pub fn run(directory: Option<&Path>, command: &MapCommand) -> Result<bool> {
    match command {
        MapCommand::Init(args) => init(directory, args).map(|()| true),
        MapCommand::Validate(args) => validate(directory, args),
        MapCommand::Draft(args) => draft(directory, args),
        MapCommand::Cite(args) => cite(directory, args).map(|()| true),
        MapCommand::Show(args) => show(directory, args).map(|()| true),
        MapCommand::Log(args) => log(directory, args).map(|()| true),
        MapCommand::Export(args) => export(directory, args).map(|()| true),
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

    fn store(&self) -> Store {
        Store::open(&self.resolved.git)
    }

    /// Every revision RW holds for this change.
    fn revisions(&self) -> Result<Vec<Stored>> {
        let subject = &self.resolved.subject;
        Ok(self.store().of_change(&subject.base.tree, &subject.head.tree)?)
    }

    /// The map RW shows for this change: the one a person or an agent wrote,
    /// or the starting map, which is stored when it is first shown.
    fn canonical(&self) -> Result<Stored> {
        let revisions = self.revisions()?;
        match written_tip(&revisions) {
            Some(written) => Ok(written.clone()),
            None => Ok(self.store().starting(&self.change())?),
        }
    }

    /// The canonical map, or the revision named on the command line.
    fn revision(&self, named: Option<&str>) -> Result<Stored> {
        let Some(named) = named else { return self.canonical() };
        let id = MapRevision::new(named).map_err(|error| Error::Message(error.to_string()))?;
        self.revisions()?.into_iter().find(|held| held.revision == id).ok_or_else(|| {
            Error::Message(format!(
                "RW holds no revision {id} of the map of {}. `rw map log` lists the ones it holds",
                context::describe(&self.resolved.subject)
            ))
        })
    }

    /// Where each hunk of the subject is, by its ID.
    fn hunk<'a>(&'a self, id: &HunkId) -> Option<(&'a FileChange, &'a Hunk)> {
        self.files
            .iter()
            .find_map(|file| file.hunks.iter().find(|hunk| hunk.id == *id).map(|hunk| (file, hunk)))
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
    if let Some(written) = written_tip(&mapped.revisions()?) {
        eprintln!(
            "rw: note: this change already has a map, revision {} by {}. A draft made from the starting map will be refused; `rw map show --json` prints the map to start from.",
            written.revision,
            visible(&describe_authors(&written.map.provenance.authors))
        );
    }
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
///
/// Nothing is stored and nothing is logged: this is the check to run as often
/// as wanted before `rw map draft`.
fn validate(directory: Option<&Path>, args: &MapValidateArgs) -> Result<bool> {
    let given = args.from.as_deref().map(read_map_file).transpose()?;
    let mapped = mapped(directory, &args.subject)?;
    let (name, text) = match given {
        Some(given) => given,
        None => match written_tip(&mapped.revisions()?) {
            Some(written) => (format!("revision {}", written.revision), written.text.clone()),
            None => {
                return Err(Error::Message(format!(
                    "nobody has written a map of {} yet. Check one with --from <file>; `rw map init` writes the map to start from",
                    context::describe(&mapped.resolved.subject)
                )));
            }
        },
    };
    let store = mapped.store();
    let held = store.held_for(&mapped.change())?;
    let checked = rw_map::check_map(&text, &mapped.change(), &held, &mut mapped.trees())?;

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

/// `rw map draft`: check a map and, if it is valid, store it as a new
/// revision. Returns whether it was stored.
fn draft(directory: Option<&Path>, args: &MapDraftArgs) -> Result<bool> {
    let (name, text) = read_map_file(&args.from)?;
    let mapped = mapped(directory, &args.subject)?;
    let drafted = rw_map::draft(&text, &mapped.change(), &mapped.store(), &mut mapped.trees())?;
    let report = &drafted.report;

    // Gate D1 counts drafts and how many passed, so every attempt is logged.
    let log = Log::new(&mapped.resolved.git, mapped.resolved.config.log);
    let authors = serde_json::from_slice::<serde_json::Value>(&text)
        .ok()
        .and_then(|document| document.pointer("/provenance/authors").cloned());
    let recorded = log.record(
        "map.draft",
        json!({
            "subject": &report.subject,
            "valid": report.valid,
            "stored": report.stored,
            "alreadyHeld": drafted.already_held,
            "revision": &report.revision,
            "authors": authors,
            "problems": report.problems.iter().map(|problem| json!({ "rule": problem.rule, "code": problem.code })).collect::<Vec<_>>(),
            "coverage": &report.coverage,
        }),
    );
    if let Err(error) = recorded {
        eprintln!("rw: note: this draft was not logged: {error}");
    }

    let mut out = std::io::stdout().lock();
    if args.json {
        serde_json::to_writer_pretty(&mut out, report)?;
        out.write_all(b"\n")?;
    } else {
        write_report(&mut out, &name, report)?;
        match (report.stored, drafted.already_held, &report.revision) {
            (true, false, Some(revision)) => {
                writeln!(out, "Stored as revision {revision}. It is now the map of this change.")?
            }
            (true, true, Some(revision)) => {
                writeln!(out, "RW already holds this map, as revision {revision}.")?;
            }
            _ => writeln!(out, "Nothing was stored. Fix the map and run `rw map draft` again.")?,
        }
    }
    out.flush()?;
    Ok(report.stored)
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

/// `rw map show`: the map RW shows for the subject, in words or as JSON.
fn show(directory: Option<&Path>, args: &MapShowArgs) -> Result<()> {
    let mapped = mapped(directory, &args.subject)?;
    let held = mapped.revision(args.revision.as_deref())?;
    let mut out = std::io::stdout().lock();
    if args.json {
        // The map as it was stored, byte for byte: edit it and hand it back.
        out.write_all(&held.text)?;
        if !held.text.ends_with(b"\n") {
            out.write_all(b"\n")?;
        }
    } else {
        write_map(&mut out, &mapped, &held)?;
    }
    out.flush()?;
    Ok(())
}

/// A map as an outline. Everything in it was written by someone else, so
/// none of it reaches the terminal as a control character.
fn write_map(out: &mut impl Write, mapped: &Mapped, held: &Stored) -> std::io::Result<()> {
    let map = &held.map;
    writeln!(out, "{}", visible(&map.root.title))?;
    writeln!(out, "Map of {}", context::describe(&mapped.resolved.subject))?;
    write!(
        out,
        "Revision {}, by {}",
        held.revision,
        visible(&describe_authors(&map.provenance.authors))
    )?;
    match &map.provenance.replaces {
        Some(earlier) => writeln!(out, ", replacing {earlier}")?,
        None => writeln!(out)?,
    }
    if !held.is_written() {
        writeln!(
            out,
            "This is the starting map: RW computed it from the diff, and nobody has written one."
        )?;
    }
    if !map.root.body.is_empty() {
        writeln!(out)?;
    }
    write_body(out, &map.root, "  ")?;

    for (index, chapter) in map.root.children.iter().enumerate() {
        let number = (index + 1).to_string();
        write_node(out, mapped, chapter, &number, "")?;
        for (index, sketch) in chapter.children.iter().enumerate() {
            write_node(out, mapped, sketch, &format!("{number}.{}", index + 1), "   ")?;
        }
    }

    writeln!(out)?;
    if map.unmapped.is_empty() {
        writeln!(out, "Unmapped: nothing")?;
    } else {
        writeln!(out, "Unmapped: {}", count(map.unmapped.len(), "hunk"))?;
        write_hunks(out, mapped, &map.unmapped, "  ")?;
    }
    Ok(())
}

fn count(number: usize, noun: &str) -> String {
    if number == 1 { format!("1 {noun}") } else { format!("{number} {noun}s") }
}

fn write_node(
    out: &mut impl Write,
    mapped: &Mapped,
    node: &MapNode,
    number: &str,
    indent: &str,
) -> std::io::Result<()> {
    let risk = match node.risk {
        Some(Risk::Low) => " (low risk)",
        Some(Risk::Medium) => " (medium risk)",
        Some(Risk::High) => " (high risk)",
        None => "",
    };
    writeln!(out, "\n{indent}{number}. {}{risk}", visible(&node.title))?;
    let inner = format!("{indent}   ");
    write_body(out, node, &inner)?;
    for (index, anchor) in node.cites.iter().enumerate() {
        let (first, last) = anchor.range;
        let lines = if first == last { first.to_string() } else { format!("{first}-{last}") };
        let side = match anchor.side {
            Side::Base => "base",
            Side::Head => "head",
        };
        writeln!(out, "{inner}[c{}] {}:{lines} at {side}", index + 1, visible(&anchor.file))?;
    }
    if node.children.is_empty() {
        writeln!(out, "{inner}Covers {}", count(node.covers.len(), "hunk"))?;
        write_hunks(out, mapped, &node.covers, &format!("{inner}  "))?;
    }
    Ok(())
}

/// A node's prose, and the fallback of each of its snippets.
fn write_body(out: &mut impl Write, node: &MapNode, indent: &str) -> std::io::Result<()> {
    for item in &node.body {
        match item {
            BodyItem::Prose(prose) => {
                for line in prose.lines() {
                    writeln!(out, "{indent}{}", visible(line))?;
                }
            }
            BodyItem::Diagram(diagram) => {
                writeln!(out, "{indent}[a diagram, in {}]", visible(&diagram.format))?;
            }
            BodyItem::Snippet(snippet) => {
                let trust = match snippet.trust {
                    Trust::Executed => "executed",
                    Trust::Derived => "derived",
                    Trust::Illustrative => "illustrative",
                    Trust::Reported => "reported",
                };
                let about_code = snippet
                    .anchors
                    .iter()
                    .filter_map(|anchor| match anchor {
                        SnippetAnchor::Code(anchor) => Some(visible(&anchor.file)),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                let about = if about_code.is_empty() {
                    String::new()
                } else {
                    format!(", on {}", about_code.join(", "))
                };
                writeln!(out, "{indent}[{}, {trust}{about}]", visible(&snippet.kind))?;
                for line in snippet.fallback.text.lines() {
                    writeln!(out, "{indent}  {}", visible(line))?;
                }
            }
        }
    }
    Ok(())
}

fn write_hunks(
    out: &mut impl Write,
    mapped: &Mapped,
    ids: &[HunkId],
    indent: &str,
) -> std::io::Result<()> {
    for id in ids {
        match mapped.hunk(id) {
            Some((file, hunk)) => {
                writeln!(out, "{indent}{id}  {}", visible(&describe_hunk(file, hunk)))?;
            }
            None => writeln!(out, "{indent}{id}  not a hunk of this subject")?,
        }
    }
    Ok(())
}

/// `rw map log`: the revisions RW holds for the subject's map.
fn log(directory: Option<&Path>, args: &MapLogArgs) -> Result<()> {
    let mapped = mapped(directory, &args.subject)?;
    let revisions = mapped.revisions()?;
    let canonical = written_tip(&revisions);

    // The canonical map's history, newest first, then whatever else is held.
    let mut ordered: Vec<&Stored> =
        canonical.map(|tip| history(tip, &revisions)).unwrap_or_default();
    for held in &revisions {
        if !ordered.iter().any(|listed| listed.revision == held.revision) {
            ordered.push(held);
        }
    }
    // With no written map, the starting map RW would show is the canonical one.
    let shown = match canonical {
        Some(tip) => Some(tip.revision.clone()),
        None => ordered.iter().find(|held| !held.is_written()).map(|held| held.revision.clone()),
    };
    let summaries: Vec<MapRevisionSummary> = ordered
        .iter()
        .map(|held| {
            let chapters = held.map.root.children.iter().map(|chapter| 1 + chapter.children.len());
            MapRevisionSummary {
                revision: held.revision.clone(),
                replaces: held.map.provenance.replaces.clone(),
                created_at: held.map.provenance.created_at.clone(),
                authors: held.map.provenance.authors.clone(),
                canonical: shown.as_ref() == Some(&held.revision),
                chapters: chapters.sum::<usize>() as u32,
                unmapped: held.map.unmapped.len() as u32,
            }
        })
        .collect();

    let mut out = std::io::stdout().lock();
    if args.json {
        let listed =
            MapRevisions { subject: mapped.resolved.subject.clone(), revisions: summaries };
        serde_json::to_writer_pretty(&mut out, &listed)?;
        out.write_all(b"\n")?;
    } else if summaries.is_empty() {
        eprintln!("rw: RW holds no map of {} yet", context::describe(&mapped.resolved.subject));
    } else {
        for summary in &summaries {
            let what = match (summary.canonical, summary.chapters) {
                (true, _) => "  (the map of this change)",
                (false, 0) => "  (a starting map)",
                (false, _) => "",
            };
            writeln!(
                out,
                "{}  {}  {} chapters, {} unmapped  by {}{what}",
                summary.revision,
                visible(&summary.created_at),
                summary.chapters,
                summary.unmapped,
                visible(&describe_authors(&summary.authors)),
            )?;
        }
    }
    out.flush()?;
    Ok(())
}

/// `rw map export`: the map as it may leave this machine. The data of every
/// snippet marked private is taken out; its fallback and its reference stay.
fn export(directory: Option<&Path>, args: &MapExportArgs) -> Result<()> {
    let mapped = mapped(directory, &args.subject)?;
    let held = mapped.revision(args.revision.as_deref())?;
    let mut shared = held.document.clone();
    if let Some(root) = shared.get_mut("root") {
        rw_map::canonical::strip_private_data(root);
    }
    let mut text = serde_json::to_string_pretty(&shared)?;
    text.push('\n');
    match &args.output {
        Some(path) => {
            std::fs::write(path, text)?;
            eprintln!("rw: wrote revision {} to {}", held.revision, path.display());
        }
        None => {
            let mut out = std::io::stdout().lock();
            out.write_all(text.as_bytes())?;
            out.flush()?;
        }
    }
    Ok(())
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
