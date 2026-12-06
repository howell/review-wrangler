//! `rw note`: write something down in RW's local log.
//!
//! The log is how dogfooding is measured (the Bible, Dogfooding → Measuring
//! it). A note is the one entry a person writes by hand: something that got
//! in the way, to look at when the week's top fix is chosen.

use std::path::Path;

use rw_core::Git;
use rw_core::log::Log;
use serde_json::json;

use crate::cli::NoteArgs;
use crate::context::start_directory;
use crate::error::{Error, Result};

pub fn run(directory: Option<&Path>, args: &NoteArgs) -> Result<()> {
    let text = args.text.trim();
    if text.is_empty() {
        return Err(Error::Message("the note is empty".to_owned()));
    }
    let git = Git::discover(start_directory(directory)?)?;
    // Where the note was written from, so that it can be read in context later.
    let branch = git.symbolic_ref("HEAD")?;
    let commit = git.commit("HEAD")?;
    // Asking for a note is opting in to it, whatever the `log` setting says.
    let log = Log::new(&git, true);
    log.record_always("note", json!({ "text": text, "branch": branch, "commit": commit }))?;
    eprintln!("rw: noted in {}. Nothing was sent anywhere.", log.path().display());
    Ok(())
}
