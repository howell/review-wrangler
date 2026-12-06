//! `rw brain`: see and change what you have accepted on a subject.
//!
//! See `docs/bible.md`: D-20, D-21, D-29, and Specifications → Brain matching.
//! Accepting is done at source level, by the hunk: `--chapter` and `--all`
//! are ways of naming hunks.

use std::io::Write;
use std::path::Path;

use rw_brain::{CAREFUL, READ, Reviewed, SKIM};
use rw_core::config::Layer;
use rw_core::diff::{FileChange, diff_trees};
use rw_core::log::Log;
use rw_map::rules::describe_hunk;
use rw_protocol::{BrainStatus, HunkId};
use serde_json::json;

use crate::cli::{BrainCommand, BrainStatusArgs, BrainTargetArgs, Scrutiny, SubjectArgs};
use crate::context::{self, Resolved};
use crate::error::{Error, Result};
use crate::render::visible;

pub fn run(directory: Option<&Path>, command: &BrainCommand) -> Result<()> {
    match command {
        BrainCommand::Status(args) => status(directory, args),
        BrainCommand::Accept(args) => change(directory, args, true),
        BrainCommand::Forget(args) => change(directory, args, false),
    }
}

/// A subject that can have a brain, with its hunks and who is reviewing it.
struct Reviewing {
    resolved: Resolved,
    files: Vec<FileChange>,
    reviewer: String,
}

impl Reviewing {
    fn reviewed(&self) -> Reviewed<'_> {
        Reviewed { subject: &self.resolved.subject, files: &self.files }
    }
}

fn reviewing(directory: Option<&Path>, subject: &SubjectArgs) -> Result<Reviewing> {
    let resolved = context::resolve(directory, subject, Layer::default())?;
    rw_map::require_fixed_head(&resolved.subject)?;
    let files =
        diff_trees(&resolved.git, &resolved.subject.base.tree, &resolved.subject.head.tree)?;
    let reviewer = rw_brain::reviewer_name(&resolved.git, resolved.config.reviewer.as_deref())?;
    Ok(Reviewing { resolved, files, reviewer })
}

fn status(directory: Option<&Path>, args: &BrainStatusArgs) -> Result<()> {
    let reviewing = reviewing(directory, &args.subject)?;
    let status = rw_brain::stored_status(
        &reviewing.resolved.git,
        &reviewing.reviewer,
        &reviewing.reviewed(),
    )?;
    print(&reviewing, &status, args.json)
}

/// `rw brain accept` and `rw brain forget`.
fn change(directory: Option<&Path>, args: &BrainTargetArgs, accept: bool) -> Result<()> {
    let reviewing = reviewing(directory, &args.subject)?;
    let hunks = targets(&reviewing, args)?;
    let scrutiny = match args.scrutiny {
        Scrutiny::Skim => SKIM,
        Scrutiny::Read => READ,
        Scrutiny::Careful => CAREFUL,
    };
    let reviewed = reviewing.reviewed();
    let git = &reviewing.resolved.git;
    let status = rw_brain::update(git, &reviewing.reviewer, &reviewed, |brain| {
        if accept {
            rw_brain::accept(brain, &reviewed, &hunks, scrutiny, &rw_core::time::now())
        } else {
            rw_brain::forget(brain, &reviewed, &hunks)
        }
    })?;
    let recorded = Log::new(git, reviewing.resolved.config.log).record(
        if accept { "brain.accept" } else { "brain.forget" },
        json!({
            "subject": &status.subject,
            "hunks": hunks.len(),
            "scrutiny": accept.then_some(scrutiny),
            "accepted": status.accepted,
            "total": status.total,
        }),
    );
    if let Err(error) = recorded {
        eprintln!("rw: note: this was not logged: {error}");
    }
    print(&reviewing, &status, args.json)
}

/// The hunks the command line names: by ID, by chapter, the unmapped ones, or all.
fn targets(reviewing: &Reviewing, args: &BrainTargetArgs) -> Result<Vec<HunkId>> {
    let every: Vec<HunkId> = reviewing
        .files
        .iter()
        .flat_map(|file| file.hunks.iter().map(|hunk| hunk.id.clone()))
        .collect();
    if args.all {
        return Ok(every);
    }
    let mut hunks = Vec::new();
    for id in &args.hunk {
        hunks.push(HunkId::new(id.clone()).map_err(|error| Error::Message(error.to_string()))?);
    }
    if !args.chapter.is_empty() || args.unmapped {
        // A chapter is a way of naming hunks: the ones the map RW shows puts in it.
        let subject = &reviewing.resolved.subject;
        let change = rw_map::Change { subject, files: &reviewing.files };
        let map =
            rw_map::view::canonical(&rw_map::Store::open(&reviewing.resolved.git), &change)?.map;
        if args.unmapped {
            hunks.extend(map.unmapped.iter().cloned());
        }
        for id in &args.chapter {
            let chapter = map
                .root
                .children
                .iter()
                .flat_map(|chapter| std::iter::once(chapter).chain(&chapter.children))
                .find(|node| node.id == *id)
                .ok_or_else(|| {
                    Error::Message(format!(
                        "the map of {} has no chapter with the id `{id}`. `rw map show --json` prints the map",
                        context::describe(subject)
                    ))
                })?;
            hunks.extend(chapter.covers.iter().cloned());
            hunks.extend(chapter.children.iter().flat_map(|sketch| sketch.covers.iter().cloned()));
        }
    }
    // A map may name a hunk the subject no longer has. Only the subject's count.
    hunks.retain(|id| every.contains(id) || args.hunk.iter().any(|named| named == id.as_str()));
    if hunks.is_empty() {
        return Err(Error::Message(
            "name what to accept or forget: --hunk <id>, --chapter <id>, --unmapped or --all"
                .to_owned(),
        ));
    }
    Ok(hunks)
}

fn print(reviewing: &Reviewing, status: &BrainStatus, json: bool) -> Result<()> {
    let mut out = std::io::stdout().lock();
    if json {
        serde_json::to_writer_pretty(&mut out, status)?;
        out.write_all(b"\n")?;
        out.flush()?;
        return Ok(());
    }
    writeln!(
        out,
        "{}, as read by {}",
        context::describe(&status.subject),
        visible(&status.reviewer)
    )?;
    // A subject with nothing to accept is all accepted.
    let percent = (status.accepted * 100).checked_div(status.total).unwrap_or(100);
    writeln!(
        out,
        "Accepted at source: {} of {} ({percent}%). Each changed line counts one, and each hunk with no lines.",
        status.accepted, status.total
    )?;
    for progress in &status.hunks {
        let found = reviewing.files.iter().find_map(|file| {
            file.hunks.iter().find(|hunk| hunk.id == progress.id).map(|hunk| (file, hunk))
        });
        let what =
            found.map_or_else(String::new, |(file, hunk)| visible(&describe_hunk(file, hunk)));
        let state = if progress.accepted == progress.total {
            match progress.scrutiny {
                Some(SKIM) => "skimmed ",
                Some(CAREFUL) => "careful ",
                _ => "read    ",
            }
        } else if progress.accepted == 0 {
            "unread  "
        } else {
            "part    "
        };
        writeln!(
            out,
            "{state} {}  {} of {}  {what}",
            progress.id, progress.accepted, progress.total
        )?;
    }
    if status.unmatched > 0 {
        writeln!(
            out,
            "{} accepted {} not in this revision as you read {}: edited or taken back since.",
            status.unmatched,
            if status.unmatched == 1 { "line or hunk is" } else { "lines or hunks are" },
            if status.unmatched == 1 { "it" } else { "them" },
        )?;
    }
    out.flush()?;
    Ok(())
}
