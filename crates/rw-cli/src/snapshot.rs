//! `rw snapshot`: record the working tree so that it can be reviewed with a
//! map before it is committed (M1 scope; Specifications → CLI).

use std::io::Write;
use std::path::Path;

use rw_core::{Git, snapshot};
use serde::Serialize;

use crate::cli::SnapshotArgs;
use crate::context::start_directory;
use crate::error::Result;

/// What `rw snapshot --json` prints.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Report<'a> {
    /// The snapshot as a subject: what to hand to any other command.
    name: String,
    number: u64,
    commit: &'a str,
    tree: &'a str,
    /// The HEAD it was taken from. Absent in a repository with no commits.
    #[serde(skip_serializing_if = "Option::is_none")]
    parent: Option<&'a str>,
    /// True when the newest snapshot already held this working tree.
    reused: bool,
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    notes: &'a [String],
}

pub fn run(directory: Option<&Path>, args: &SnapshotArgs) -> Result<()> {
    let git = Git::discover(start_directory(directory)?)?;
    let taken = snapshot::take(&git)?;
    let name = snapshot::name(taken.number);
    for note in &taken.notes {
        eprintln!("rw: note: {note}");
    }

    let mut out = std::io::stdout().lock();
    if args.json {
        let report = Report {
            name: name.clone(),
            number: taken.number,
            commit: &taken.commit,
            tree: &taken.tree,
            parent: taken.parent.as_deref(),
            reused: taken.reused,
            notes: &taken.notes,
        };
        serde_json::to_writer_pretty(&mut out, &report)?;
        out.write_all(b"\n")?;
    } else {
        // The name alone goes to stdout, so that a script can use it:
        // `rw diff "$(rw snapshot)"`.
        writeln!(out, "{name}")?;
    }
    out.flush()?;

    let what = if taken.reused {
        "the working tree has not changed since it was recorded as"
    } else {
        "recorded the working tree as"
    };
    eprintln!(
        "rw: {what} {name}. It does not follow later edits. Name it as a subject: `rw diff {name}`, `rw map init {name}`."
    );
    Ok(())
}
