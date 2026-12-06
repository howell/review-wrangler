//! RW's local log of what happened in reviews: `.git/rw/log.jsonl`.
//!
//! The log is how dogfooding is measured (the Bible, Dogfooding → Measuring
//! it). It is opt-in, it stays on this machine, and nothing reads it but the
//! person who keeps it (D-05). Each line is one JSON object: when, what, the
//! RW that wrote it, and whatever that event carries.
//!
//! Recording is never a reason for a command to fail. A caller that cannot
//! write an entry says so and carries on.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::error::{Error, Result};
use crate::git::Git;

/// The name of the log file inside `.git/rw/`.
pub const LOG_FILE: &str = "log.jsonl";

/// The log of one repository.
#[derive(Debug, Clone)]
pub struct Log {
    path: PathBuf,
    enabled: bool,
}

impl Log {
    /// The log of a repository. `enabled` is the `log` setting.
    pub fn new(git: &Git, enabled: bool) -> Self {
        Self { path: git.state_dir().join(LOG_FILE), enabled }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Records something that happened, if the log is on. `fields` is an
    /// object whose members join the entry.
    pub fn record(&self, event: &str, fields: Value) -> Result<()> {
        if !self.enabled {
            return Ok(());
        }
        self.append(event, fields)
    }

    /// Records something the user asked to have written down, such as a note
    /// from `rw note`, whether or not the log is on: asking is opting in.
    pub fn record_always(&self, event: &str, fields: Value) -> Result<()> {
        self.append(event, fields)
    }

    fn append(&self, event: &str, fields: Value) -> Result<()> {
        let mut entry = Map::new();
        entry.insert("at".to_owned(), crate::time::now().into());
        entry.insert("event".to_owned(), event.into());
        entry.insert("rw".to_owned(), env!("CARGO_PKG_VERSION").into());
        if let Value::Object(fields) = fields {
            for (name, value) in fields {
                entry.entry(name).or_insert(value);
            }
        }
        let mut line = Value::Object(entry).to_string();
        line.push('\n');

        let failed = |error| Error::io(format!("cannot write to {}", self.path.display()), error);
        if let Some(directory) = self.path.parent() {
            std::fs::create_dir_all(directory).map_err(failed)?;
        }
        // One write per entry, appended, so that two commands running at once
        // each add a whole line.
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut file| file.write_all(line.as_bytes()))
            .map_err(failed)
    }
}
