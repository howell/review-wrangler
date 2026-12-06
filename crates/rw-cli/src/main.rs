//! The `rw` binary.
//!
//! See `docs/bible.md`, Specifications → CLI. Every command has a `--json`
//! form (D-29).

mod brain;
mod cli;
mod comments;
mod context;
mod doctor;
mod error;
mod map;
mod note;
mod render;
mod serve;
mod snapshot;

use std::io::Write;
use std::process::ExitCode;

use clap::Parser;
use rw_core::config::Layer;
use rw_core::diff::{diff_trees, to_subject_diff};

use cli::{Cli, Command, DiffArgs, HunksArgs};
use error::Result;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(code) => code,
        // The reader went away, as in `rw diff | head`. That is not a failure.
        Err(error::Error::Io(error)) if error.kind() == std::io::ErrorKind::BrokenPipe => {
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("rw: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: &Cli) -> Result<ExitCode> {
    let directory = cli.directory.as_deref();
    match &cli.command {
        Command::Diff(args) => diff(directory, args)?,
        Command::Hunks(args) => hunks(directory, args)?,
        Command::Review(args) => serve::review(directory, args)?,
        Command::Serve(args) => serve::run(directory, args)?,
        Command::Doctor(args) => {
            if !doctor::run(directory, args)? {
                return Ok(ExitCode::FAILURE);
            }
        }
        Command::Snapshot(args) => snapshot::run(directory, args)?,
        Command::Map(args) => {
            if !map::run(directory, &args.command)? {
                return Ok(ExitCode::FAILURE);
            }
        }
        Command::Brain(args) => brain::run(directory, &args.command)?,
        Command::Comments(args) => comments::run(directory, &args.command)?,
        Command::Note(args) => note::run(directory, args)?,
    }
    Ok(ExitCode::SUCCESS)
}

fn diff(directory: Option<&std::path::Path>, args: &DiffArgs) -> Result<()> {
    let resolved = context::resolve(directory, &args.subject, Layer::default())?;
    let changes =
        diff_trees(&resolved.git, &resolved.subject.base.tree, &resolved.subject.head.tree)?;
    let mut out = std::io::stdout().lock();
    if args.json {
        let diff = to_subject_diff(resolved.subject, &changes);
        serde_json::to_writer_pretty(&mut out, &diff)?;
        out.write_all(b"\n")?;
    } else {
        if changes.is_empty() {
            eprintln!("rw: no changes in {}", context::describe(&resolved.subject));
        }
        render::write_diff(&mut out, &changes)?;
    }
    out.flush()?;
    Ok(())
}

fn hunks(directory: Option<&std::path::Path>, args: &HunksArgs) -> Result<()> {
    let resolved = context::resolve(directory, &args.subject, Layer::default())?;
    let changes =
        diff_trees(&resolved.git, &resolved.subject.base.tree, &resolved.subject.head.tree)?;
    let mut out = std::io::stdout().lock();
    if args.json {
        let hunks = to_subject_diff(resolved.subject, &changes).summarize();
        serde_json::to_writer_pretty(&mut out, &hunks)?;
        out.write_all(b"\n")?;
    } else {
        if changes.is_empty() {
            eprintln!("rw: no changes in {}", context::describe(&resolved.subject));
        }
        render::write_hunk_list(&mut out, &changes)?;
    }
    out.flush()?;
    Ok(())
}
